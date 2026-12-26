// SPDX-License-Identifier: MIT
//! Traced paths fitted into sketch curves (mitcad#2674, Sketch › Trace
//! Image): the paths an image's tracing found (`mitcad-image-trace`),
//! already in the sketch's coordinates, become lines, arcs, circles and
//! splines within a tolerance, joined end to end, with the relations the
//! result makes evident.
//!
//! - Corners: where a path turns by more than the corner angle within a
//!   short stretch (the larger of two pixels and the tolerance on each
//!   side) and the turn is gathered at one place (it turns little more
//!   over twice the stretch, unlike a round bend), it is cut. A corner is
//!   kept sharp: two lines meeting there end where they cross.
//! - Between corners: a closed path whose points all lie within the
//!   tolerance of one circle is that circle. Otherwise each stretch is cut
//!   into runs from its start on, each as long as a straight line between
//!   its ends or an arc through its ends (its centre on their bisector,
//!   fitted to the points between) stays within the tolerance of every
//!   point; the arc is taken where it reaches clearly further. A line is
//!   the best line through its points (total least squares), its ends
//!   moved onto it. Where a line and an arc join smoothly they end where
//!   the line touches the arc's circle (a run reaches up to about the root
//!   of eight times the radius and the tolerance past it); arcs meet arcs
//!   at the run's own point. An arc's centre is the better of its circle's
//!   centre moved onto its ends' bisector and the centre fitted on that
//!   bisector, judged by the points within its sweep.
//! - Splines (with `splines`): a stretch between corners whose lines and
//!   arcs have three arcs in a row (a freeform curve that arcs only
//!   approximate) becomes one cubic spline fitted by least squares within
//!   the tolerance (`point_fit`): freeform curves become splines, a slot
//!   or a fillet stays lines and arcs.
//! - Relations (with `constraints`): neighbouring curves share their end
//!   points; a line within three degrees and the tolerance of horizontal
//!   or vertical is constrained so; a smooth join of an arc or a spline
//!   with its neighbour (no corner, the tangents within ten degrees) is
//!   tangent; a closed spline is smooth where it closes.
//!
//! Our own routine: the sketch's curves are fitted in Rust without the
//! kernel.

use crate::edit::SketchEdit;
use crate::geometry::P2;
use crate::ids::EntityUid;
use crate::point_fit::{self, Ends, MAX_CONTROL};
use crate::{ConstraintKind, EntityKind};

/// How lines within this many degrees of the axes are constrained.
const AXIS_DEGREES: f64 = 3.0;
/// The largest angle between the tangents of a smooth join that is made
/// tangent, degrees.
const TANGENT_DEGREES: f64 = 10.0;

/// How paths are fitted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitOptions {
    /// The largest distance of a path's point from its curves (mm).
    pub tolerance: f64,
    /// Where a path turns more sharply than this, a corner is kept
    /// (degrees).
    pub corner_angle: f64,
    /// Splines where lines and arcs would take many pieces.
    pub splines: bool,
    /// The size of the image's pixel (mm): the tolerance is at least half
    /// of it, and corners are looked for over at least two.
    pub pixel: f64,
    /// Horizontal, vertical and tangent relations.
    pub constraints: bool,
}

/// A fitted curve in the sketch's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Line {
        start: P2,
        end: P2,
    },
    /// From `start` to `end` round `center`, counter-clockwise when `ccw`.
    Arc {
        center: P2,
        start: P2,
        end: P2,
        ccw: bool,
    },
    Circle {
        center: P2,
        radius: f64,
    },
    /// A cubic B-spline; closed when its first and last control points
    /// are one.
    Spline {
        control: Vec<P2>,
        knots: Vec<f64>,
        closed: bool,
    },
}

impl Piece {
    fn start(&self) -> P2 {
        match self {
            Self::Line { start, .. } | Self::Arc { start, .. } => *start,
            Self::Circle { center, radius } => [center[0] + radius, center[1]],
            Self::Spline { control, .. } => control[0],
        }
    }

    fn end(&self) -> P2 {
        match self {
            Self::Line { end, .. } | Self::Arc { end, .. } => *end,
            Self::Circle { .. } => self.start(),
            Self::Spline { control, .. } => control[control.len() - 1],
        }
    }

    /// The unit tangent at the start (`at_end` false) or the end, in the
    /// way the path runs.
    fn tangent(&self, at_end: bool) -> Option<P2> {
        let d = match self {
            Self::Line { start, end } => sub(*end, *start),
            Self::Arc {
                center, start, end, ..
            } => {
                let p = if at_end { *end } else { *start };
                let r = sub(p, *center);
                let ccw = matches!(self, Self::Arc { ccw: true, .. });
                if ccw { [-r[1], r[0]] } else { [r[1], -r[0]] }
            }
            Self::Circle { .. } => return None,
            Self::Spline { control, .. } => {
                let n = control.len();
                if at_end {
                    sub(control[n - 1], control[n - 2])
                } else {
                    sub(control[1], control[0])
                }
            }
        };
        unit(d)
    }

    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Line { .. } => "line",
            Self::Arc { .. } => "arc",
            Self::Circle { .. } => "circle",
            Self::Spline { .. } => "spline",
        }
    }
}

/// One path's curves, end to end.
#[derive(Debug, Clone, PartialEq)]
pub struct FittedPath {
    pub pieces: Vec<Piece>,
    pub closed: bool,
    /// For each piece, whether the join before it is smooth (no corner);
    /// the first piece's is the join across a closed path's start.
    pub smooth: Vec<bool>,
}

/// A relation the fit found evident.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    /// A line (path, piece) horizontal.
    Horizontal(usize, usize),
    Vertical(usize, usize),
    /// Two pieces of a path (the second follows the first, or a closed
    /// spline with itself) tangent where they join.
    Tangent(usize, usize, usize),
}

/// The paths fitted.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TracePlan {
    pub paths: Vec<FittedPath>,
    pub relations: Vec<Relation>,
    /// The largest distance of a path's point from its curves (mm).
    pub deviation: f64,
    /// The tolerance used (mm).
    pub tolerance: f64,
}

impl TracePlan {
    /// How many pieces of each kind: lines, arcs, circles, splines.
    pub fn counts(&self) -> [usize; 4] {
        let mut counts = [0; 4];
        for piece in self.paths.iter().flat_map(|p| &p.pieces) {
            counts[match piece {
                Piece::Line { .. } => 0,
                Piece::Arc { .. } => 1,
                Piece::Circle { .. } => 2,
                Piece::Spline { .. } => 3,
            }] += 1;
        }
        counts
    }
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn norm(a: P2) -> f64 {
    a[0].hypot(a[1])
}

fn dist(a: P2, b: P2) -> f64 {
    norm(sub(a, b))
}

fn unit(a: P2) -> Option<P2> {
    let n = norm(a);
    (n > 1e-12).then(|| scale(a, 1.0 / n))
}

/// The distance of `p` from the segment `a`–`b`.
fn segment_distance(p: P2, a: P2, b: P2) -> f64 {
    let d = sub(b, a);
    let len2 = dot(d, d);
    let t = if len2 > 0.0 {
        (dot(sub(p, a), d) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist(p, add(a, scale(d, t)))
}

/// Fits the paths (each its points in the sketch's coordinates and
/// whether it is closed).
pub fn plan(paths: &[(Vec<P2>, bool)], options: &FitOptions) -> TracePlan {
    let tolerance = options.tolerance.max(0.5 * options.pixel).max(1e-6);
    let mut fitted = TracePlan {
        tolerance,
        ..TracePlan::default()
    };
    for (points, closed) in paths {
        let points = without_repeats(points, *closed, 1e-9);
        if points.len() < 2 || (*closed && points.len() < 3) {
            continue;
        }
        let (path, deviation) = fit_path(&points, *closed, tolerance, options);
        if path.pieces.is_empty() {
            continue;
        }
        fitted.deviation = fitted.deviation.max(deviation);
        fitted.paths.push(path);
    }
    if options.constraints {
        fitted.relations = relations(&fitted.paths, tolerance);
    }
    fitted
}

fn without_repeats(points: &[P2], closed: bool, gap: f64) -> Vec<P2> {
    let mut kept: Vec<P2> = Vec::with_capacity(points.len());
    for p in points {
        if kept.last().is_none_or(|q| dist(*q, *p) > gap) {
            kept.push(*p);
        }
    }
    if closed && kept.len() > 1 && dist(kept[0], kept[kept.len() - 1]) <= gap {
        kept.pop();
    }
    kept
}

/// Arc lengths along the points (the closing piece not counted).
fn arc_lengths(points: &[P2]) -> Vec<f64> {
    let mut s = Vec::with_capacity(points.len());
    let mut total = 0.0;
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            total += dist(points[i - 1], *p);
        }
        s.push(total);
    }
    s
}

/// The point at arc length `at` of an open polyline (clamped), with its
/// lengths `s`.
fn point_at(points: &[P2], s: &[f64], at: f64) -> P2 {
    let at = at.clamp(0.0, s[s.len() - 1]);
    let k = s.partition_point(|v| *v < at).clamp(1, points.len() - 1);
    let span = s[k] - s[k - 1];
    let t = if span > 0.0 {
        (at - s[k - 1]) / span
    } else {
        0.0
    };
    add(points[k - 1], scale(sub(points[k], points[k - 1]), t))
}

/// The corners of a path: indices where it turns by more than the corner
/// angle over `window` on each side, gathered at one place.
fn corners(points: &[P2], closed: bool, window: f64, angle: f64) -> Vec<usize> {
    let n = points.len();
    // A closed path is looked at through three copies, so that its every
    // point has points on both sides.
    let (line, offset) = if closed {
        let mut line = Vec::with_capacity(3 * n + 1);
        for _ in 0..3 {
            line.extend_from_slice(points);
        }
        line.push(points[0]);
        (line, n)
    } else {
        (points.to_vec(), 0)
    };
    let s = arc_lengths(&line);
    let total = s[s.len() - 1];
    let turn_at = |i: usize, w: f64| -> Option<f64> {
        let at = s[i];
        if at - w < 0.0 || at + w > total {
            return None;
        }
        let back = point_at(&line, &s, at - w);
        let ahead = point_at(&line, &s, at + w);
        let a = unit(sub(line[i], back))?;
        let b = unit(sub(ahead, line[i]))?;
        Some(cross(a, b).atan2(dot(a, b)).abs())
    };
    let threshold = angle.to_radians();
    let turns: Vec<f64> = (0..n)
        .map(|k| {
            let i = k + offset;
            match (turn_at(i, window), turn_at(i, 2.0 * window)) {
                (Some(t), Some(wide)) if t >= threshold && t >= 0.7 * wide => t,
                (Some(t), None) if t >= threshold => t,
                _ => 0.0,
            }
        })
        .collect();
    // The sharpest point of each cluster: no sharper candidate within the
    // window.
    let candidates: Vec<usize> = (0..n).filter(|&i| turns[i] > 0.0).collect();
    let path_s = arc_lengths(points);
    let around = path_s[n - 1] + dist(points[n - 1], points[0]);
    candidates
        .iter()
        .copied()
        .filter(|&i| {
            !candidates.iter().any(|&j| {
                let d = (path_s[j] - path_s[i]).abs();
                let d = if closed { d.min(around - d) } else { d };
                d <= window && (turns[j] > turns[i] || (turns[j] == turns[i] && j < i))
            })
        })
        .collect()
}

/// The straight line through the points by total least squares: a point
/// on it and its unit direction.
fn line_through(points: &[P2]) -> Option<(P2, P2)> {
    let n = points.len() as f64;
    if points.len() < 2 {
        return None;
    }
    let c = scale(points.iter().fold([0.0, 0.0], |a, p| add(a, *p)), 1.0 / n);
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for p in points {
        let d = sub(*p, c);
        sxx += d[0] * d[0];
        sxy += d[0] * d[1];
        syy += d[1] * d[1];
    }
    let theta = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    Some((c, [theta.cos(), theta.sin()]))
}

fn project(p: P2, line: (P2, P2)) -> P2 {
    let (c, d) = line;
    add(c, scale(d, dot(sub(p, c), d)))
}

/// Where two lines cross; None when they are parallel.
fn crossing(a: (P2, P2), b: (P2, P2)) -> Option<P2> {
    let denominator = cross(a.1, b.1);
    if denominator.abs() < 1e-9 {
        return None;
    }
    let t = cross(sub(b.0, a.0), b.1) / denominator;
    Some(add(a.0, scale(a.1, t)))
}

/// Where the line crosses the circle, the crossing nearest `at`; None when
/// it misses.
fn line_circle(line: (P2, P2), circle: (P2, f64), at: P2) -> Option<P2> {
    let foot = project(circle.0, line);
    let h = dist(foot, circle.0);
    if h > circle.1 {
        return None;
    }
    let half = (circle.1 * circle.1 - h * h).sqrt();
    let a = add(foot, scale(line.1, half));
    let b = add(foot, scale(line.1, -half));
    Some(if dist(a, at) <= dist(b, at) { a } else { b })
}

/// The circle nearest the points (Kasa's algebraic fit, refined by
/// Gauss-Newton on the distances); None for points in a line.
fn fit_circle(points: &[P2]) -> Option<(P2, f64)> {
    let n = points.len() as f64;
    if points.len() < 3 {
        return None;
    }
    let c = scale(points.iter().fold([0.0, 0.0], |a, p| add(a, *p)), 1.0 / n);
    let (mut suu, mut suv, mut svv, mut suuu, mut svvv, mut suvv, mut svuu) =
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in points {
        let [u, v] = sub(*p, c);
        suu += u * u;
        suv += u * v;
        svv += v * v;
        suuu += u * u * u;
        svvv += v * v * v;
        suvv += u * v * v;
        svuu += v * u * u;
    }
    let det = suu * svv - suv * suv;
    if det.abs() < 1e-18 {
        return None;
    }
    let b1 = 0.5 * (suuu + suvv);
    let b2 = 0.5 * (svvv + svuu);
    let uc = (b1 * svv - b2 * suv) / det;
    let vc = (suu * b2 - suv * b1) / det;
    let mut center = add(c, [uc, vc]);
    let mut radius = (uc * uc + vc * vc + (suu + svv) / n).sqrt();
    for _ in 0..10 {
        // Normal equations of r_i = |p_i - c| - R in (cx, cy, R).
        let mut a = [[0.0f64; 3]; 3];
        let mut g = [0.0f64; 3];
        for p in points {
            let d = sub(*p, center);
            let l = norm(d);
            if l < 1e-12 {
                continue;
            }
            let j = [-d[0] / l, -d[1] / l, -1.0];
            let r = l - radius;
            for row in 0..3 {
                for col in 0..3 {
                    a[row][col] += j[row] * j[col];
                }
                g[row] += j[row] * r;
            }
        }
        let step = solve3(a, [-g[0], -g[1], -g[2]])?;
        center = add(center, [step[0], step[1]]);
        radius += step[2];
        if step.iter().all(|s| s.abs() < 1e-12) {
            break;
        }
    }
    (radius.is_finite() && radius > 0.0).then_some((center, radius))
}

/// `a x = b` for a 3 × 3 system (Cramer's rule); None when singular.
fn solve3(a: [[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(a);
    if d.abs() < 1e-18 {
        return None;
    }
    let mut x = [0.0; 3];
    for (k, xk) in x.iter_mut().enumerate() {
        let mut m = a;
        for row in 0..3 {
            m[row][k] = b[row];
        }
        *xk = det(m) / d;
    }
    Some(x)
}

/// The centre of the arc from `points[0]` to the last point through the
/// points between, its centre on the ends' bisector (least squares on the
/// distances); None when they lie in a line.
fn arc_center(points: &[P2]) -> Option<P2> {
    let (a, b) = (points[0], points[points.len() - 1]);
    let m = scale(add(a, b), 0.5);
    let n = unit(sub(b, a)).map(|d| [-d[1], d[0]])?;
    let half = dist(a, b) / 2.0;
    // From the circle through the ends and the middle point.
    let mid = points[points.len() / 2];
    let h = dot(sub(mid, m), n);
    if h.abs() < 1e-12 {
        return None;
    }
    // The centre at m + t n: the circle through a, b and mid.
    let along = dot(sub(mid, m), unit(sub(b, a))?);
    let mut t = (along * along + h * h - half * half) / (2.0 * h);
    // Gauss-Newton on sum (|p - c(t)| - R(t))^2.
    for _ in 0..12 {
        let c = add(m, scale(n, t));
        let radius = (half * half + t * t).sqrt();
        let dr = t / radius;
        let (mut jj, mut jr) = (0.0, 0.0);
        for p in &points[1..points.len() - 1] {
            let d = sub(*p, c);
            let l = norm(d);
            if l < 1e-12 {
                continue;
            }
            let r = l - radius;
            let j = -dot(d, n) / l - dr;
            jj += j * j;
            jr += j * r;
        }
        if jj < 1e-18 {
            break;
        }
        let step = -jr / jj;
        t += step;
        if step.abs() < 1e-12 * (1.0 + t.abs()) {
            break;
        }
    }
    let c = add(m, scale(n, t));
    c.iter().all(|v| v.is_finite()).then_some(c)
}

/// Whether the points run counter-clockwise round `center` from the
/// first to the last, and the angle they sweep (radians, positive).
fn sweep(points: &[P2], center: P2) -> (bool, f64) {
    let mut total = 0.0;
    for w in points.windows(2) {
        let a = sub(w[0], center);
        let b = sub(w[1], center);
        total += cross(a, b).atan2(dot(a, b));
    }
    (total >= 0.0, total.abs())
}

/// The centre of the arc through the first and last point when every point
/// lies within `tolerance` of it, they turn one way, sweep less than a full
/// turn and bulge from the chord; None otherwise.
fn arc_fits(points: &[P2], tolerance: f64) -> Option<P2> {
    let center = arc_shape(points, tolerance)?;
    // A line would do as well: no bulge.
    let (a, b) = (points[0], points[points.len() - 1]);
    let bulge = points
        .iter()
        .map(|p| segment_distance(*p, a, b))
        .fold(0.0, f64::max);
    (bulge >= 0.5 * tolerance).then_some(center)
}

/// Whether a run can still grow into an arc: its points lie within the
/// tolerance of a straight line (a short run of an arc, which shows no
/// bend yet) or of an arc ([`arc_shape`]). The search for the farthest arc
/// grows a run by this, so that it does not stop at its first few points.
fn arc_within(points: &[P2], tolerance: f64) -> bool {
    line_fits(points, tolerance) || arc_shape(points, tolerance).is_some()
}

/// The centre of the arc through the first and last point when every
/// point lies within `tolerance` of it, they turn one way and sweep less
/// than a full turn, bulging from the chord or not; None otherwise.
fn arc_shape(points: &[P2], tolerance: f64) -> Option<P2> {
    if points.len() < 3 {
        return None;
    }
    let center = arc_center(points)?;
    let radius = dist(points[0], center);
    if !radius.is_finite() || radius <= 0.0 {
        return None;
    }
    let (ccw, swept) = sweep(points, center);
    if swept > 2.0 * std::f64::consts::PI - 0.1 {
        return None;
    }
    let mut previous = sub(points[0], center);
    for p in points {
        if (dist(*p, center) - radius).abs() > tolerance {
            return None;
        }
        // Each step turns the same way (a step back within the tolerance
        // is noise).
        let r = sub(*p, center);
        let turn = cross(previous, r);
        if (turn < 0.0) == ccw && turn.abs() > tolerance * radius {
            return None;
        }
        previous = r;
    }
    Some(center)
}

fn line_fits(points: &[P2], tolerance: f64) -> bool {
    let (a, b) = (points[0], points[points.len() - 1]);
    points
        .iter()
        .all(|p| segment_distance(*p, a, b) <= tolerance)
}

/// The farthest `j` from `i` (at least `i + least`, at most `last`) for
/// which `fits(i, j)`, by doubling then halving; None when even the
/// shortest does not fit.
fn farthest(
    i: usize,
    least: usize,
    last: usize,
    fits: &dyn Fn(usize, usize) -> bool,
) -> Option<usize> {
    let first = i + least;
    if first > last || !fits(i, first) {
        return None;
    }
    let mut good = first;
    let mut step = 1;
    // The first end found that does not fit.
    let mut bad = loop {
        let next = good + step;
        if next > last {
            if fits(i, last) {
                return Some(last);
            }
            break last;
        }
        if fits(i, next) {
            good = next;
            step *= 2;
        } else {
            break next;
        }
    };
    while bad - good > 1 {
        let mid = (good + bad) / 2;
        if fits(i, mid) {
            good = mid;
        } else {
            bad = mid;
        }
    }
    Some(good)
}

/// A stretch's pieces as point ranges: `(from, to, centre)`, a line when
/// the centre is None.
fn segment(points: &[P2], tolerance: f64) -> Vec<(usize, usize, Option<P2>)> {
    let last = points.len() - 1;
    let mut pieces = Vec::new();
    let mut i = 0;
    while i < last {
        let line =
            farthest(i, 1, last, &|a, b| line_fits(&points[a..=b], tolerance)).unwrap_or(i + 1);
        // The run grows while it can still be an arc; the arc taken must
        // bulge from its chord, and reach clearly further than the line.
        let arc = farthest(i, 2, last, &|a, b| arc_within(&points[a..=b], tolerance))
            .filter(|&j| (j - i) as f64 >= 1.3 * (line - i) as f64 && j > line)
            .and_then(|j| Some((j, arc_fits(&points[i..=j], tolerance)?)));
        match arc {
            Some((j, center)) => {
                pieces.push((i, j, Some(center)));
                i = j;
            }
            _ => {
                pieces.push((i, line, None));
                i = line;
            }
        }
    }
    pieces
}

/// How far the points between an arc's ends (`points`, its first and last
/// the ends) lie from the arc round `center` through the ends, counting
/// only those within its sweep: a run reaches a little past where its arc
/// meets a line, and those points lie on the line.
fn arc_error(center: P2, points: &[P2]) -> f64 {
    let (start, end) = (points[0], points[points.len() - 1]);
    let (ccw, _) = sweep(points, center);
    let (from, to) = if ccw { (start, end) } else { (end, start) };
    let angle = |q: P2| {
        let d = sub(q, center);
        d[1].atan2(d[0])
    };
    let tau = 2.0 * std::f64::consts::PI;
    let span = (angle(to) - angle(from)).rem_euclid(tau);
    let radius = dist(start, center);
    points
        .iter()
        .filter(|p| (angle(**p) - angle(from)).rem_euclid(tau) <= span)
        .map(|p| (dist(*p, center) - radius).abs())
        .fold(0.0, f64::max)
}

/// The distance of `p` from a piece; None for a spline (its fit measures
/// it).
fn piece_distance(piece: &Piece, p: P2) -> Option<f64> {
    Some(match piece {
        Piece::Line { start, end } => segment_distance(p, *start, *end),
        Piece::Circle { center, radius } => (dist(p, *center) - radius).abs(),
        Piece::Arc {
            center,
            start,
            end,
            ccw,
        } => {
            let (from, to) = if *ccw { (*start, *end) } else { (*end, *start) };
            let angle = |q: P2| {
                let d = sub(q, *center);
                d[1].atan2(d[0])
            };
            let tau = 2.0 * std::f64::consts::PI;
            let span = (angle(to) - angle(from)).rem_euclid(tau);
            let at = (angle(p) - angle(from)).rem_euclid(tau);
            if at <= span {
                (dist(p, *center) - dist(*start, *center)).abs()
            } else {
                dist(p, *start).min(dist(p, *end))
            }
        }
        Piece::Spline { .. } => return None,
    })
}

/// One stretch's fit before its ends are settled: its pieces' point
/// ranges and kinds, or one spline (closed for a round stretch).
enum Draft {
    Line(std::ops::RangeInclusive<usize>),
    Arc(std::ops::RangeInclusive<usize>),
    Spline(point_fit::CurveFit, bool),
}

/// Fits one path; its pieces and the largest deviation.
fn fit_path(
    points: &[P2],
    closed: bool,
    tolerance: f64,
    options: &FitOptions,
) -> (FittedPath, f64) {
    let window = (2.0 * options.pixel).max(tolerance);
    let found = corners(points, closed, window, options.corner_angle);
    let mut deviation: f64 = 0.0;
    // A closed path without corners: a circle, or one stretch round from
    // its sharpest bend.
    if closed
        && found.is_empty()
        && let Some((center, radius)) = fit_circle(points)
    {
        let off = points
            .iter()
            .map(|p| (dist(*p, center) - radius).abs())
            .fold(0.0, f64::max);
        if off <= tolerance {
            let path = FittedPath {
                pieces: vec![Piece::Circle { center, radius }],
                closed: true,
                smooth: vec![false],
            };
            return (path, off);
        }
    }
    // The stretches between corners, as point lists (a closed path's
    // last runs back to its first corner).
    let n = points.len();
    let mut stretches: Vec<Vec<P2>> = Vec::new();
    if closed {
        let cuts: Vec<usize> = if found.is_empty() {
            vec![sharpest_bend(points)]
        } else {
            found.clone()
        };
        for (k, &from) in cuts.iter().enumerate() {
            let to = cuts[(k + 1) % cuts.len()];
            let mut stretch = Vec::new();
            let mut i = from;
            loop {
                stretch.push(points[i]);
                i = (i + 1) % n;
                if i == to {
                    stretch.push(points[i]);
                    break;
                }
            }
            stretches.push(stretch);
        }
    } else {
        let mut cuts = vec![0];
        cuts.extend(found.iter().copied().filter(|&c| c > 0 && c < n - 1));
        cuts.push(n - 1);
        for w in cuts.windows(2) {
            stretches.push(points[w[0]..=w[1]].to_vec());
        }
    }
    let round = closed && found.is_empty();
    // Each stretch's drafts.
    let mut drafts: Vec<(usize, Draft)> = Vec::new();
    for (k, stretch) in stretches.iter_mut().enumerate() {
        let mut ranges = segment(stretch, tolerance);
        // A round stretch that starts inside a line or an arc: started
        // again where its last piece starts, so that the piece is one.
        if round && ranges.len() >= 2 {
            let first = ranges[0];
            let last = ranges[ranges.len() - 1];
            let mut joined: Vec<P2> = stretch[last.0..].to_vec();
            joined.extend_from_slice(&stretch[1..=first.1]);
            let fits = match (first.2, last.2) {
                (None, None) => line_fits(&joined, tolerance),
                (Some(_), Some(_)) => arc_fits(&joined, tolerance).is_some(),
                _ => false,
            };
            if fits {
                let mut rotated: Vec<P2> = stretch[last.0..].to_vec();
                rotated.extend_from_slice(&stretch[1..=last.0]);
                *stretch = rotated;
                ranges = segment(stretch, tolerance);
            }
        }
        let stretch = &*stretch;
        let mut stretch_drafts: Vec<Draft> = ranges
            .iter()
            .map(|&(a, b, center)| match center {
                Some(_) => Draft::Arc(a..=b),
                None => Draft::Line(a..=b),
            })
            .collect();
        // Three arcs in a row: a freeform curve that arcs only
        // approximate (a fillet or a slot joins lines and arcs).
        let arc_chain = stretch_drafts
            .windows(3)
            .any(|w| w.iter().all(|d| matches!(d, Draft::Arc(_))));
        if options.splines && arc_chain && stretch.len() >= 4 {
            let ends = if round { Ends::Closed } else { Ends::Open };
            if let Ok(fit) = point_fit::fit(stretch, tolerance, MAX_CONTROL, ends)
                && fit.within
            {
                deviation = deviation.max(fit.deviation);
                stretch_drafts = vec![Draft::Spline(fit, round)];
            }
        }
        drafts.extend(stretch_drafts.into_iter().map(|d| (k, d)));
    }
    // The joins: between consecutive drafts, and the path's ends.
    let count = drafts.len();
    let joins_count = if closed { count } else { count + 1 };
    let draft_points = |d: &(usize, Draft)| -> Vec<P2> {
        let stretch = &stretches[d.0];
        match &d.1 {
            Draft::Line(r) | Draft::Arc(r) => stretch[r.clone()].to_vec(),
            Draft::Spline(..) => stretch.clone(),
        }
    };
    // Whether the join before draft k is smooth (inside a stretch, or
    // across a round path's start).
    let smooth_before = |k: usize| -> bool {
        if k == 0 {
            round
        } else {
            drafts[k - 1].0 == drafts[k].0
        }
    };
    // The draft before and after k across a smooth join.
    let smooth_neighbours = |k: usize| -> Vec<usize> {
        let mut found = Vec::new();
        if smooth_before(k) {
            found.push(if k == 0 { count - 1 } else { k - 1 });
        }
        let next = if k + 1 < count {
            Some(k + 1)
        } else if closed {
            Some(0)
        } else {
            None
        };
        if let Some(next) = next
            && smooth_before(next)
            && next != k
        {
            found.push(next);
        }
        found
    };
    // The lines' and arcs' own lines and circles, first from all their
    // points, then (once) without the points that lie nearer a smooth
    // neighbour: a run reaches a little past where a line turns into an
    // arc, and those points would tilt the line and widen the arc.
    let mut lines: Vec<Option<(P2, P2)>> = drafts
        .iter()
        .map(|d| match d.1 {
            Draft::Line(_) => line_through(&draft_points(d)),
            _ => None,
        })
        .collect();
    let mut circles: Vec<Option<(P2, f64)>> = drafts
        .iter()
        .map(|d| match d.1 {
            Draft::Arc(_) => fit_circle(&draft_points(d)),
            _ => None,
        })
        .collect();
    let line_distance = |p: P2, l: (P2, P2)| dist(p, project(p, l));
    let circle_distance = |p: P2, c: (P2, f64)| (dist(p, c.0) - c.1).abs();
    let (first_lines, first_circles) = (lines.clone(), circles.clone());
    for k in 0..count {
        let neighbours = smooth_neighbours(k);
        let pts = draft_points(&drafts[k]);
        match drafts[k].1 {
            Draft::Line(_) => {
                let Some(own) = first_lines[k] else { continue };
                let kept: Vec<P2> = pts
                    .iter()
                    .copied()
                    .filter(|p| {
                        neighbours.iter().all(|&m| {
                            first_circles[m]
                                .is_none_or(|c| line_distance(*p, own) <= circle_distance(*p, c))
                        })
                    })
                    .collect();
                if kept.len() >= 2 && kept.len() < pts.len() {
                    lines[k] = line_through(&kept).or(lines[k]);
                }
            }
            Draft::Arc(_) => {
                let Some(own) = first_circles[k] else {
                    continue;
                };
                let kept: Vec<P2> = pts
                    .iter()
                    .copied()
                    .filter(|p| {
                        neighbours.iter().all(|&m| {
                            first_lines[m]
                                .is_none_or(|l| circle_distance(*p, own) <= line_distance(*p, l))
                        })
                    })
                    .collect();
                if kept.len() >= 3 && kept.len() < pts.len() {
                    circles[k] = fit_circle(&kept).or(circles[k]);
                }
            }
            Draft::Spline(..) => {}
        }
    }
    let mut joins: Vec<P2> = Vec::with_capacity(joins_count);
    for j in 0..joins_count {
        // Join j is the start of draft j (the end of draft j - 1).
        let after = if j < count { Some(j) } else { None };
        let before = if j > 0 {
            Some(j - 1)
        } else if closed {
            Some(count - 1)
        } else {
            None
        };
        let at = match after {
            Some(a) => draft_points(&drafts[a])[0],
            None => *draft_points(&drafts[count - 1]).last().expect("points"),
        };
        let is_spline =
            |k: Option<usize>| k.is_some_and(|k| matches!(drafts[k].1, Draft::Spline(..)));
        let line = |k: Option<usize>| k.and_then(|k| lines[k]);
        let circle = |k: Option<usize>| k.and_then(|k| circles[k]);
        let smooth = after.is_some_and(|a| before.is_some() && smooth_before(a));
        let near = |x: &P2| dist(*x, at) <= 3.0 * tolerance;
        let place = if is_spline(before) || is_spline(after) {
            at
        } else {
            match (line(before), line(after), circle(before), circle(after)) {
                (Some(a), Some(b), _, _) => crossing(a, b)
                    .filter(near)
                    .unwrap_or_else(|| scale(add(project(at, a), project(at, b)), 0.5)),
                (Some(l), None, _, Some(c)) | (None, Some(l), Some(c), _) => {
                    let foot = project(c.0, l);
                    // A run reaches past where its line touches its arc by
                    // about the root of twice the radius times the
                    // tolerance (the deviation grows with the square of
                    // the length), so the touching point is looked for
                    // that far from the run's end.
                    let reach = (8.0 * c.1 * tolerance).sqrt() + 3.0 * tolerance;
                    if smooth
                        && (dist(foot, c.0) - c.1).abs() <= 2.0 * tolerance
                        && dist(foot, at) <= reach
                    {
                        // Where the line touches the arc.
                        foot
                    } else {
                        // Where the line crosses the arc (a corner), else
                        // the run's own point, which both fitted within
                        // the tolerance.
                        line_circle(l, c, at).filter(near).unwrap_or(at)
                    }
                }
                (Some(l), None, _, None) | (None, Some(l), None, _) => project(at, l),
                // Between arcs and at an arc's free end: the run's point,
                // which the arcs were fitted through.
                (None, None, _, _) => at,
            }
        };
        joins.push(place);
    }
    // The pieces between their joins.
    let mut pieces: Vec<Piece> = Vec::with_capacity(count);
    let mut smooth: Vec<bool> = Vec::with_capacity(count);
    for (k, d) in drafts.iter().enumerate() {
        let start = joins[k];
        let end = joins[(k + 1) % joins.len()];
        let pts = draft_points(d);
        // A join inside a stretch is smooth; a stretch's start is a
        // corner, unless the path is one round stretch.
        let first_of_stretch = k == 0 || drafts[k - 1].0 != d.0;
        smooth.push(!first_of_stretch || (round && k == 0));
        let piece = match &d.1 {
            Draft::Line(_) => Piece::Line { start, end },
            Draft::Arc(_) => {
                let mut ends = pts.clone();
                ends[0] = start;
                let last = ends.len() - 1;
                ends[last] = end;
                // Two centres on the ends' bisector, so that the arc runs
                // through both: its circle's centre moved there (a fillet
                // between its lines' touching points), and the one fitted
                // on the bisector to its points. The one whose arc lies
                // nearer its points is taken.
                let on_bisector = circles[k].and_then(|(c, r)| {
                    let d = unit(sub(end, start))?;
                    let m = scale(add(start, end), 0.5);
                    let moved = add(c, scale(d, dot(sub(m, c), d)));
                    // Its ends lie on the circle, so the centre hardly
                    // moves.
                    (dist(moved, c) <= 2.0 * tolerance
                        && (dist(start, moved) - r).abs() <= 2.0 * tolerance)
                        .then_some(moved)
                });
                let best = [on_bisector, arc_center(&ends)]
                    .into_iter()
                    .flatten()
                    .map(|center| (arc_error(center, &ends), center))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, center)| center);
                match best {
                    Some(center) => {
                        let (ccw, _) = sweep(&ends, center);
                        Piece::Arc {
                            center,
                            start,
                            end,
                            ccw,
                        }
                    }
                    None => Piece::Line { start, end },
                }
            }
            Draft::Spline(fit, closed_spline) => Piece::Spline {
                control: fit.control.clone(),
                knots: fit.knots.clone(),
                closed: *closed_spline,
            },
        };
        pieces.push(piece);
    }
    // Each point of the lines' and arcs' runs from the nearest curve (a
    // run reaches a little past its curve's end, onto its neighbour).
    for d in &drafts {
        if matches!(d.1, Draft::Spline(..)) {
            continue;
        }
        for p in draft_points(d) {
            let nearest = pieces
                .iter()
                .filter_map(|piece| piece_distance(piece, p))
                .fold(f64::INFINITY, f64::min);
            if nearest.is_finite() {
                deviation = deviation.max(nearest);
            }
        }
    }
    // Lines that shrank to nothing (two corners closer than the
    // tolerance) are left out: their ends are one place, where their
    // neighbours meet.
    let mut kept_pieces = Vec::with_capacity(pieces.len());
    let mut kept_smooth = Vec::with_capacity(pieces.len());
    for (piece, s) in pieces.into_iter().zip(smooth) {
        if matches!(&piece, Piece::Line { start, end } if dist(*start, *end) < 1e-6) {
            continue;
        }
        kept_pieces.push(piece);
        kept_smooth.push(s);
    }
    (
        FittedPath {
            pieces: kept_pieces,
            closed,
            smooth: kept_smooth,
        },
        deviation,
    )
}

/// The point of a closed path where it turns most from one point to the
/// next: where a round stretch starts.
fn sharpest_bend(points: &[P2]) -> usize {
    let n = points.len();
    let mut best = (0.0, 0);
    for i in 0..n {
        let back = points[(i + n - 1) % n];
        let ahead = points[(i + 1) % n];
        let (Some(a), Some(b)) = (unit(sub(points[i], back)), unit(sub(ahead, points[i]))) else {
            continue;
        };
        let turn = cross(a, b).atan2(dot(a, b)).abs();
        if turn > best.0 {
            best = (turn, i);
        }
    }
    best.1
}

/// The evident relations of the fitted paths.
fn relations(paths: &[FittedPath], tolerance: f64) -> Vec<Relation> {
    let mut found = Vec::new();
    let axis = AXIS_DEGREES.to_radians();
    let tangent = TANGENT_DEGREES.to_radians();
    for (p, path) in paths.iter().enumerate() {
        for (k, piece) in path.pieces.iter().enumerate() {
            if let Piece::Line { start, end } = piece {
                let d = sub(*end, *start);
                let angle = d[1].atan2(d[0]).abs();
                let off_horizontal = angle.min(std::f64::consts::PI - angle);
                let off_vertical = (angle - std::f64::consts::FRAC_PI_2).abs();
                if off_horizontal <= axis && d[1].abs() <= tolerance {
                    found.push(Relation::Horizontal(p, k));
                } else if off_vertical <= axis && d[0].abs() <= tolerance {
                    found.push(Relation::Vertical(p, k));
                }
            }
        }
        let n = path.pieces.len();
        for k in 0..n {
            if !path.smooth[k] {
                continue;
            }
            let before = if k > 0 {
                k - 1
            } else if path.closed {
                n - 1
            } else {
                continue;
            };
            let (a, b) = (&path.pieces[before], &path.pieces[k]);
            let curved = |x: &Piece| matches!(x, Piece::Arc { .. } | Piece::Spline { .. });
            if !(curved(a) || curved(b)) {
                continue;
            }
            if before == k {
                // A closed spline, smooth where it closes.
                if matches!(a, Piece::Spline { closed: true, .. }) {
                    found.push(Relation::Tangent(p, k, k));
                }
                continue;
            }
            let (Some(ta), Some(tb)) = (a.tangent(true), b.tangent(false)) else {
                continue;
            };
            if cross(ta, tb).atan2(dot(ta, tb)).abs() <= tangent {
                found.push(Relation::Tangent(p, before, k));
            }
        }
    }
    found
}

/// What [`insert`] made.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TraceInsert {
    /// The curves, path by path, piece by piece.
    pub curves: Vec<EntityUid>,
    /// Path by path, the points an open path's first curve starts and its
    /// last ends at (one point where they meet); None for a closed one.
    pub ends: Vec<Option<(EntityUid, EntityUid)>>,
    pub points: usize,
    pub constraints: usize,
    /// The relations left out because the sketch did not solve with them.
    pub relations_dropped: bool,
}

/// Adds the plan's curves to the sketch being edited: neighbouring pieces
/// share their end points, open paths' ends that meet (branches of middle
/// lines) share one point; then the relations, which are all left out when
/// the sketch does not solve with them (a warning says so).
pub fn insert(edit: &mut SketchEdit<'_>, plan: &TracePlan) -> Result<TraceInsert, String> {
    let mut made = TraceInsert::default();
    // Open paths' end points by place, shared where they meet.
    let mut ends: Vec<(P2, EntityUid)> = Vec::new();
    let mut curve_ids: Vec<Vec<EntityUid>> = Vec::new();
    // Each piece's start point id (for tangent relations).
    let mut start_ids: Vec<Vec<EntityUid>> = Vec::new();
    for path in &plan.paths {
        let mut ids = Vec::new();
        let n = path.pieces.len();
        // The join points: piece k starts at join k.
        let mut joins: Vec<EntityUid> = Vec::with_capacity(n + 1);
        let mut end_point = |edit: &mut SketchEdit<'_>, made: &mut TraceInsert, at: P2| {
            if let Some((_, id)) = ends.iter().find(|(q, _)| dist(*q, at) <= 1e-9) {
                return *id;
            }
            let id = edit.add_point(at);
            made.points += 1;
            ends.push((at, id));
            id
        };
        let only_circle = matches!(path.pieces.as_slice(), [Piece::Circle { .. }]);
        let closed_spline = matches!(path.pieces.as_slice(), [Piece::Spline { closed: true, .. }]);
        if !only_circle {
            for k in 0..n {
                let at = path.pieces[k].start();
                let id = if !path.closed && k == 0 {
                    end_point(edit, &mut made, at)
                } else {
                    made.points += 1;
                    edit.add_point(at)
                };
                joins.push(id);
            }
            if path.closed || closed_spline {
                joins.push(joins[0]);
            } else {
                let at = path.pieces[n - 1].end();
                joins.push(end_point(edit, &mut made, at));
            }
        }
        for (k, piece) in path.pieces.iter().enumerate() {
            let kind = match piece {
                Piece::Line { .. } => EntityKind::Line {
                    start: joins[k],
                    end: joins[k + 1],
                    centerline: false,
                },
                Piece::Arc { center, ccw, .. } => {
                    let c = edit.add_point(*center);
                    made.points += 1;
                    let (start, end) = if *ccw {
                        (joins[k], joins[k + 1])
                    } else {
                        (joins[k + 1], joins[k])
                    };
                    EntityKind::Arc {
                        center: c,
                        start,
                        end,
                    }
                }
                Piece::Circle { center, radius } => {
                    let c = edit.add_point(*center);
                    made.points += 1;
                    EntityKind::Circle {
                        center: c,
                        radius: *radius,
                        start: 0.0,
                    }
                }
                Piece::Spline { control, knots, .. } => {
                    let mut control_ids = Vec::with_capacity(control.len());
                    for (i, p) in control.iter().enumerate() {
                        let id = if i == 0 {
                            joins[k]
                        } else if i + 1 == control.len() {
                            joins[k + 1]
                        } else {
                            made.points += 1;
                            edit.add_point(*p)
                        };
                        control_ids.push(id);
                    }
                    EntityKind::Spline {
                        degree: crate::bspline::DEGREE as u32,
                        control: control_ids,
                        weights: Vec::new(),
                        knots: knots.clone(),
                    }
                }
            };
            ids.push(edit.add_curve(kind));
        }
        made.curves.extend(ids.iter().copied());
        curve_ids.push(ids);
        made.ends.push(if path.closed || closed_spline {
            None
        } else {
            joins.first().copied().zip(joins.last().copied())
        });
        start_ids.push(joins);
    }
    if plan.relations.is_empty() {
        return Ok(made);
    }
    let before = edit.def.constraints.len();
    let reported = edit.report.constraints.len();
    for relation in &plan.relations {
        let kind = match *relation {
            Relation::Horizontal(p, k) => ConstraintKind::Horizontal {
                line: curve_ids[p][k],
            },
            Relation::Vertical(p, k) => ConstraintKind::Vertical {
                line: curve_ids[p][k],
            },
            Relation::Tangent(p, a, b) => ConstraintKind::Tangent {
                a: curve_ids[p][a],
                b: curve_ids[p][b],
                at: Some(start_ids[p][b]),
            },
        };
        edit.add_constraint(kind);
        made.constraints += 1;
    }
    if edit.check_solves().is_err() {
        edit.def.constraints.truncate(before);
        edit.report.constraints.truncate(reported);
        made.constraints = 0;
        made.relations_dropped = true;
    }
    Ok(made)
}
