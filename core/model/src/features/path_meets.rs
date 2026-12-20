// SPDX-License-Identifier: MIT
//! A path that meets itself, or passes closer to itself than a sweep's
//! profile or a pipe's section is wide, anywhere along it (mitcad#5639):
//! the pieces of a 3D sketch's, a planar sketch's or a chain of edges'
//! path checked against each other away from their joints, and each piece
//! against itself, as [`super::path::refuse_crossing`] and the Sweep's and
//! Pipe's near passes check a 3D Equation Curve's piece (mitcad#3513,
//! mitcad#3579). Chain Selection may add curves joined end to end to the
//! picked one that make a closed loop touching itself where the picked
//! curve runs through their corners; the kernel's sweep along such a path
//! gave an invalid shape without saying why.
//!
//! The path is measured along one polyline through all its pieces: a
//! line's ends (and, for the near pass, points between them no further
//! apart than half the width), a curve's points close enough that the
//! polyline stays within half of [`PATH_TOLERANCE`] of it. Two segments of
//! it count only when the path between them (both ways round a closed
//! path) is longer than the reach of the check: segments near each other
//! along the path are near in space. A piece made from a 3D Equation Curve
//! is checked against itself by the curve's own checks, with its own
//! tolerance, and a helix's turns by the Pipe's turns check (mitcad#1788):
//! neither is checked against itself here, both are against the other
//! pieces.

use mitcad_model_base::curves::JOIN_SHARE_LIMIT;
use mitcad_vec3::{add, distance, dot, norm, scale, sub};

use super::equation_curve::{NearPass, segment_nearest};
use super::path::{EquationSource, SweptPart, bspline_point, conic_point, helix_point, is_closed};
use crate::kernel::Curve3;
use crate::sweeps::PathCurve;

type V3 = [f64; 3];

/// How close (mm) two parts of a path that does not come from a 3D
/// Equation Curve may come before they meet: the import's geometric
/// tolerance (mitcad#224), which joins a path's ends too.
pub(crate) const PATH_TOLERANCE: f64 = JOIN_SHARE_LIMIT;

/// The parts of a curve [`sampled`] splits each span into before it
/// refines them, so that an S between two samples is not missed.
const FIRST_PARTS: usize = 8;
/// How often [`sampled`] halves a part at most.
const DEPTH: u32 = 10;
/// The most parts a line is split into for the near pass.
const MAX_LINE_PARTS: usize = 256;
/// The near pass's polyline has at most about this many points along the
/// path: its spacing grows with a long path and a narrow profile.
const NEAR_PASS_POINTS: f64 = 4096.0;

/// How each piece of a path is checked: against itself (`own`), and with
/// which tolerance.
#[derive(Debug, Clone)]
pub(crate) struct Checked {
    own: Vec<bool>,
    tolerance: Vec<f64>,
}

impl Checked {
    /// The pieces of `path` with their 3D Equation Curves (`sources`, in
    /// the order of `path`, [`super::path::equation_sources`]): such a
    /// piece and a helix not against itself, a curve's tolerance where it
    /// is larger than [`PATH_TOLERANCE`].
    pub(crate) fn new(path: &[PathCurve], sources: &[Option<EquationSource>]) -> Self {
        let source = |k: usize| sources.get(k).copied().flatten();
        Self {
            own: path
                .iter()
                .enumerate()
                .map(|(k, piece)| {
                    source(k).is_none() && !matches!(piece.curve, Curve3::Helix { .. })
                })
                .collect(),
            tolerance: (0..path.len())
                .map(|k| source(k).map_or(PATH_TOLERANCE, |s| s.tolerance.max(PATH_TOLERANCE)))
                .collect(),
        }
    }

    fn own(&self, piece: usize) -> bool {
        self.own.get(piece).copied().unwrap_or(true)
    }

    fn tolerance(&self, piece: usize) -> f64 {
        self.tolerance.get(piece).copied().unwrap_or(PATH_TOLERANCE)
    }

    fn largest_tolerance(&self) -> f64 {
        self.tolerance
            .iter()
            .copied()
            .fold(PATH_TOLERANCE, f64::max)
    }
}

/// Where a path meets itself ([`crossing`]): the point midway between
/// the two nearest points, and the pieces (indices into the path) the two
/// parts lie on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Meeting {
    pub at: V3,
    pub pieces: [usize; 2],
}

/// Where a path passes closer to itself than a width ([`near_pass`]), and
/// the pieces the two parts lie on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Passing {
    pub near: NearPass,
    pub pieces: [usize; 2],
}

/// The polyline of a path: its points, the piece each segment (from a
/// point to the next) lies on, and the length along it to each point.
#[derive(Debug, Clone, Default)]
struct Line {
    points: Vec<V3>,
    piece: Vec<usize>,
    along: Vec<f64>,
}

impl Line {
    fn total(&self) -> f64 {
        self.along.last().copied().unwrap_or(0.0)
    }

    fn segments(&self) -> usize {
        self.points.len().saturating_sub(1)
    }

    fn push(&mut self, p: V3, piece: usize) {
        if let Some(last) = self.points.last() {
            let length = self.total() + distance(*last, p);
            self.piece.push(piece);
            self.along.push(length);
        } else {
            self.along.push(0.0);
        }
        self.points.push(p);
    }
}

/// The distance of `p` from the line through `a` and `b` (from `a` when
/// they are one point).
fn off_chord(p: V3, a: V3, b: V3) -> f64 {
    let chord = sub(b, a);
    let length2 = dot(chord, chord);
    if length2 <= 0.0 {
        return distance(p, a);
    }
    let f = dot(sub(p, a), chord) / length2;
    distance(p, add(a, scale(chord, f)))
}

/// Points along a curve (`on` of its parameter) from the first of `breaks`
/// to the last: each span between two breaks in [`FIRST_PARTS`], each part
/// halved while the curve at its middle lies further than `sag` from its
/// chord or the chord is longer than `step` (at most [`DEPTH`] times).
fn sampled(on: &dyn Fn(f64) -> V3, breaks: &[f64], sag: f64, step: f64) -> Vec<V3> {
    fn refine(
        on: &dyn Fn(f64) -> V3,
        (a, b): (f64, f64),
        (pa, pb): (V3, V3),
        sag: f64,
        step: f64,
        depth: u32,
        out: &mut Vec<V3>,
    ) {
        if depth > 0 {
            let m = 0.5 * (a + b);
            let pm = on(m);
            if off_chord(pm, pa, pb) > sag || distance(pa, pb) > step {
                refine(on, (a, m), (pa, pm), sag, step, depth - 1, out);
                refine(on, (m, b), (pm, pb), sag, step, depth - 1, out);
                return;
            }
        }
        out.push(pb);
    }
    let Some(first) = breaks.first() else {
        return Vec::new();
    };
    let mut points = vec![on(*first)];
    for w in breaks.windows(2) {
        let mut pa = on(w[0]);
        for k in 0..FIRST_PARTS {
            let a = w[0] + (w[1] - w[0]) * k as f64 / FIRST_PARTS as f64;
            let b = w[0] + (w[1] - w[0]) * (k + 1) as f64 / FIRST_PARTS as f64;
            let pb = on(b);
            refine(on, (a, b), (pa, pb), sag, step, DEPTH, &mut points);
            pa = pb;
        }
    }
    points
}

/// The points of a piece's curve, from its start to its end (see
/// [`sampled`]); a line's ends, and points between them no further apart
/// than `step`.
fn piece_points(curve: &Curve3, sag: f64, step: f64) -> Vec<V3> {
    match curve {
        Curve3::Point(p) => vec![*p],
        Curve3::Line { start, end } => {
            let length = distance(*start, *end);
            let parts = if step.is_finite() && step > 0.0 {
                ((length / step).ceil() as usize).clamp(1, MAX_LINE_PARTS)
            } else {
                1
            };
            (0..=parts)
                .map(|k| {
                    let f = k as f64 / parts as f64;
                    add(*start, scale(sub(*end, *start), f))
                })
                .collect()
        }
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            ..
        } => sampled(
            &|t| conic_point(*center, *normal, *x_axis, (*major, *minor), t),
            &[*start, *end],
            sag,
            step,
        ),
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => {
            // A span a quarter turn long at most.
            let turns = ((end - start).abs() / (0.5 * std::f64::consts::PI)).ceil();
            let spans = (turns as usize).clamp(1, 4096);
            let breaks: Vec<f64> = (0..=spans)
                .map(|k| start + (end - start) * k as f64 / spans as f64)
                .collect();
            sampled(
                &|t| helix_point(*center, *axis, *x_axis, (*radius, *pitch), t),
                &breaks,
                sag,
                step,
            )
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let degree = *degree as usize;
            if degree == 0 || poles.len() <= degree || knots.len() < poles.len() + degree + 1 {
                return Vec::new();
            }
            let mut breaks: Vec<f64> = Vec::new();
            for k in &knots[degree..knots.len() - degree] {
                if breaks.last().is_none_or(|last| k > last) {
                    breaks.push(*k);
                }
            }
            if breaks.len() < 2 {
                return Vec::new();
            }
            sampled(
                &|u| bspline_point(degree, poles, weights, knots, u),
                &breaks,
                sag,
                step,
            )
        }
    }
}

/// The polyline through all pieces of `path` in order ([`piece_points`]
/// with `step`), each piece's first point left out after the first piece
/// (it is where the one before ends).
fn path_line(path: &[PathCurve], step: f64) -> Line {
    let sag = 0.5 * PATH_TOLERANCE;
    let mut line = Line::default();
    for (k, piece) in path.iter().enumerate() {
        let points = piece_points(&piece.curve, sag, step);
        let skip = usize::from(!line.points.is_empty());
        for p in points.into_iter().skip(skip) {
            line.push(p, k);
        }
    }
    line
}

/// The pairs of segments of `line` whose boxes, each grown by `reach` on
/// every side, overlap: sorted by their boxes' lowest x, each with those
/// after it that start before it ends there. `visit` gets each pair once,
/// the smaller index first.
fn near_pairs(line: &Line, reach: f64, mut visit: impl FnMut(usize, usize)) {
    let n = line.segments();
    let boxes: Vec<(V3, V3)> = (0..n)
        .map(|i| {
            let (a, b) = (line.points[i], line.points[i + 1]);
            (
                std::array::from_fn(|k| a[k].min(b[k]) - reach),
                std::array::from_fn(|k| a[k].max(b[k]) + reach),
            )
        })
        .collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| boxes[*a].0[0].total_cmp(&boxes[*b].0[0]));
    for (k, &a) in order.iter().enumerate() {
        for &b in &order[k + 1..] {
            if boxes[b].0[0] > boxes[a].1[0] {
                break;
            }
            let (lo, hi) = (boxes[a], boxes[b]);
            if (1..3).any(|c| lo.1[c] < hi.0[c] || hi.1[c] < lo.0[c]) {
                continue;
            }
            visit(a.min(b), a.max(b));
        }
    }
}

/// The length along `line` between segments `i` and `j` (`i < j`) both
/// ways: from the end of `i` to the start of `j`, and round the rest of a
/// closed line (infinite on an open one).
fn apart(line: &Line, i: usize, j: usize, closed: bool) -> (f64, f64) {
    let between = line.along[j] - line.along[i + 1];
    let around = if closed {
        line.total() - line.along[j + 1] + line.along[i]
    } else {
        f64::INFINITY
    };
    (between, around)
}

/// Whether the pieces of segments `i` and `j` are checked against each
/// other: other pieces always, one piece when it is checked against
/// itself.
fn paired(line: &Line, checked: &Checked, i: usize, j: usize) -> bool {
    let (a, b) = (line.piece[i], line.piece[j]);
    a != b || checked.own(a)
}

/// Where `path` crosses or touches itself (mitcad#5639): two parts of it
/// apart along it (both ways round a closed path) by more than twice the
/// tolerance come within the tolerance of each other (the larger of their
/// pieces' [`Checked`] tolerances); the first such place along the path,
/// None when there is none.
pub(crate) fn crossing(path: &[PathCurve], checked: &Checked) -> Option<Meeting> {
    let line = path_line(path, f64::INFINITY);
    if line.segments() < 3 {
        return None;
    }
    let closed = is_closed(path);
    let mut found: Option<(usize, usize, V3)> = None;
    near_pairs(&line, checked.largest_tolerance(), |i, j| {
        if j < i + 2 || !paired(&line, checked, i, j) {
            return;
        }
        if found.is_some_and(|(fi, fj, _)| (fi, fj) <= (i, j)) {
            return;
        }
        let tolerance = checked
            .tolerance(line.piece[i])
            .max(checked.tolerance(line.piece[j]));
        let (between, around) = apart(&line, i, j, closed);
        if between <= 2.0 * tolerance || around <= 2.0 * tolerance {
            return;
        }
        let (p, q) = segment_nearest(
            line.points[i],
            line.points[i + 1],
            line.points[j],
            line.points[j + 1],
        );
        if distance(p, q) <= tolerance {
            found = Some((i, j, scale(add(p, q), 0.5)));
        }
    });
    found.map(|(i, j, at)| Meeting {
        at,
        pieces: [line.piece[i], line.piece[j]],
    })
}

/// The part of `line` from `start` to `end` along it, as an open line:
/// the points between and the two ends on their segments, each segment on
/// the piece of the segment it is part of.
fn line_part(line: &Line, start: f64, end: f64) -> Line {
    let mut part = Line::default();
    let n = line.segments();
    if end <= start || n == 0 {
        return part;
    }
    let segment_at =
        |s: f64| -> usize { (0..n).find(|&i| s <= line.along[i + 1]).unwrap_or(n - 1) };
    let point_at = |i: usize, s: f64| -> V3 {
        let (s0, s1) = (line.along[i], line.along[i + 1]);
        let f = if s1 > s0 {
            ((s - s0) / (s1 - s0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        add(
            line.points[i],
            scale(sub(line.points[i + 1], line.points[i]), f),
        )
    };
    let first = segment_at(start);
    let last = segment_at(end);
    part.push(point_at(first, start), line.piece[first]);
    for i in first..last {
        part.push(line.points[i + 1], line.piece[i]);
    }
    part.push(point_at(last, end), line.piece[last]);
    part
}

/// The part of `line` a sweep or a pipe covers (`part` in lengths along
/// `path` as [`super::path::piece_lengths`] measures it, scaled to the
/// line's length), shortened by `tolerance` at each end, as an open line;
/// the whole line (closed when `closed`) when None or once round it.
fn covered(
    line: Line,
    path: &[PathCurve],
    part: Option<SweptPart>,
    closed: bool,
    tolerance: f64,
) -> (Line, bool) {
    let Some(part) = part.filter(|part| !part.around) else {
        return (line, closed);
    };
    let total = line.total();
    let measured: f64 = super::path::piece_lengths(path).iter().sum();
    if !(total > 0.0 && measured > 0.0 && measured.is_finite()) {
        return (Line::default(), false);
    }
    let ratio = total / measured;
    let (a, b) = (part.from * ratio + tolerance, part.to * ratio - tolerance);
    if b <= a {
        return (Line::default(), false);
    }
    let spans = if closed && a < 0.0 {
        vec![(a + total, total), (0.0, b)]
    } else if closed && b > total {
        vec![(a, total), (0.0, b - total)]
    } else {
        vec![(a.max(0.0), b.min(total))]
    };
    let mut joined = Line::default();
    for (start, end) in spans {
        let cut = line_part(&line, start, end);
        // Across a closed path's start: its end and its start are one
        // point.
        let skip = usize::from(!joined.points.is_empty());
        for (k, p) in cut.points.iter().enumerate().skip(skip) {
            let piece = if k == 0 { 0 } else { cut.piece[k - 1] };
            joined.push(*p, piece);
        }
    }
    (joined, false)
}

/// The direction of the first segment of `line` with a length from segment
/// `k` on, stepping forward or back (round a closed line, at most once);
/// None past an open line's end.
fn segment_direction(line: &Line, k: usize, forward: bool, closed: bool) -> Option<V3> {
    let n = line.segments();
    let mut k = k as isize;
    for _ in 0..n {
        if k < 0 || k >= n as isize {
            if !closed {
                return None;
            }
            k = k.rem_euclid(n as isize);
        }
        let i = k as usize;
        let d = sub(line.points[i + 1], line.points[i]);
        if dot(d, d) > 0.0 {
            return Some(d);
        }
        k += if forward { 1 } else { -1 };
    }
    None
}

/// Whether `p`, the point of segment `i` nearest `q`, is also nearest `q`
/// along `line` on both sides of it (mitcad#5639): moving on from it
/// either way, at a corner of the line along either segment beside it,
/// leads no closer to `q`. Two parts of a path come back to each other only
/// where each is nearest the other so (a double normal); where two parts
/// draw together towards a sharp corner or round a tight bend, the nearest
/// points slide on to the corner or the bend, so these are no near pass.
fn locally_nearest(line: &Line, i: usize, p: V3, q: V3, closed: bool) -> bool {
    let (a, b) = (line.points[i], line.points[i + 1]);
    let d = sub(q, p);
    let slack = 1e-6 * norm(d);
    let at = 1e-9 * (1.0 + distance(a, b));
    let n = line.segments();
    let (before, after) = if distance(p, a) <= at {
        let previous = if i > 0 {
            Some(i - 1)
        } else if closed {
            Some(n - 1)
        } else {
            None
        };
        (
            previous.and_then(|k| segment_direction(line, k, false, closed)),
            segment_direction(line, i, true, closed),
        )
    } else if distance(p, b) <= at {
        let next = if i + 1 < n {
            Some(i + 1)
        } else if closed {
            Some(0)
        } else {
            None
        };
        (
            segment_direction(line, i, false, closed),
            next.and_then(|k| segment_direction(line, k, true, closed)),
        )
    } else {
        let u = sub(b, a);
        (Some(u), Some(u))
    };
    let along = |u: V3| dot(d, u) / norm(u);
    // Moving on along `after` comes closer when it leads towards `q`,
    // moving back along `before` when it leads away from it.
    after.is_none_or(|u| along(u) <= slack) && before.is_none_or(|u| along(u) >= -slack)
}

/// Where the part of `path` a sweep or a pipe covers (`part`, the whole
/// path when None or once round it, [`super::path::swept_part`]) comes
/// closer to itself than `width` away from where it runs (mitcad#5639), as
/// [`super::equation_curve::spline_near_pass`] measures a 3D Equation
/// Curve: two parts of it count when the path between them (both ways round
/// a closed path) leaves the ball of `width` about the middle of their
/// nearest points, so a bend, however tight, is no near pass; only passes
/// closer than `width` less twice the tolerance of their pieces. The least
/// such gap, its two points and their pieces; None when there is none.
pub(crate) fn near_pass(
    path: &[PathCurve],
    checked: &Checked,
    width: f64,
    part: Option<SweptPart>,
) -> Option<Passing> {
    let largest = checked.largest_tolerance();
    if !(width.is_finite() && width - 2.0 * PATH_TOLERANCE > 0.0) {
        return None;
    }
    let measured: f64 = super::path::piece_lengths(path).iter().sum();
    let step = (0.5 * width).max(measured / NEAR_PASS_POINTS);
    let (line, closed) = covered(path_line(path, step), path, part, is_closed(path), largest);
    let n = line.segments();
    if n < 3 {
        return None;
    }
    // Whether one of the points `ks` lies further than `width` from `m`.
    let leaves = |ks: &mut dyn Iterator<Item = usize>, m: V3| {
        for k in ks {
            if distance(line.points[k], m) > width {
                return true;
            }
        }
        false
    };
    let mut best: Option<(usize, usize, NearPass)> = None;
    near_pairs(&line, 0.5 * width, |i, j| {
        if j < i + 2 || !paired(&line, checked, i, j) {
            return;
        }
        let tolerance = checked
            .tolerance(line.piece[i])
            .max(checked.tolerance(line.piece[j]));
        let limit = width - 2.0 * tolerance;
        if limit <= 0.0 {
            return;
        }
        // Every point of a part no longer than `width` between the two lies
        // within `width` of their middle: it cannot leave.
        let (between, around) = apart(&line, i, j, closed);
        if between <= width || around <= width {
            return;
        }
        let (p, q) = segment_nearest(
            line.points[i],
            line.points[i + 1],
            line.points[j],
            line.points[j + 1],
        );
        let gap = distance(p, q);
        if gap >= limit {
            return;
        }
        if let Some((bi, bj, b)) = &best
            && (gap > b.gap || (gap == b.gap && (*bi, *bj) <= (i, j)))
        {
            return;
        }
        if !locally_nearest(&line, i, p, q, closed) || !locally_nearest(&line, j, q, p, closed) {
            return;
        }
        let m = scale(add(p, q), 0.5);
        if !leaves(&mut (i + 1..=j), m) {
            return;
        }
        if closed && !leaves(&mut (j + 1..=n).chain(0..=i), m) {
            return;
        }
        best = Some((i, j, NearPass { gap, near: [p, q] }));
    });
    best.map(|(i, j, near)| Passing {
        near,
        pieces: [line.piece[i], line.piece[j]],
    })
}

#[cfg(test)]
#[path = "path_meets_tests.rs"]
mod tests;
