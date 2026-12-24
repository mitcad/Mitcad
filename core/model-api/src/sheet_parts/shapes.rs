// SPDX-License-Identifier: MIT
//! The geometry of Insert Sheet Parts (mitcad#5795) that needs no document:
//! a drawing's duplicate curves removed and its small gaps closed before it
//! goes into the source sketch, the open ends left, a region's loops as
//! drawing entities for a part's own sketch, and whether two parts have the
//! same shape (turned, moved and, when allowed, mirrored) within
//! [`SAME_SHAPE`].

use std::collections::{HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, TAU};

use mitcad_dxf::{Drawing, Geometry, Point2, Spline};
use mitcad_model::profile::{ProfileRegion, SegmentGeometry};
use mitcad_model::sketch::dxf::DxfRole;

pub(super) type P2 = [f64; 2];

/// How far apart two parts' outlines may lie and still be the same shape,
/// mm (the import's geometric tolerance, mitcad#224).
pub(super) const SAME_SHAPE: f64 = 0.01;

/// Curve ends closer than this (mm) are joined, as the sketch's DXF import
/// joins them (`core/sketch/src/dxf.rs`, `TOLERANCE`).
const TOUCH: f64 = 1e-6;

fn point(p: Point2) -> P2 {
    [p.x, p.y]
}

fn distance(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

// --- Gaps, duplicates and open ends --------------------------------------

/// The two ends of an open curve of the drawing; None for a closed one (a
/// circle, a whole ellipse, a closed spline), a text or a point.
fn curve_ends(geometry: &Geometry) -> Option<[P2; 2]> {
    let ends = match geometry {
        Geometry::Line { start, end } => [point(*start), point(*end)],
        Geometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } if end_angle - start_angle < TAU - 1e-12 => {
            let on = |a: f64| [center.x + radius * a.cos(), center.y + radius * a.sin()];
            [on(*start_angle), on(*end_angle)]
        }
        Geometry::Ellipse {
            center,
            major_axis,
            ratio,
            start_param,
            end_param,
        } if !geometry.is_full_ellipse() => {
            let minor = major_axis.perp() * *ratio;
            let on = |t: f64| {
                let p = *major_axis * t.cos() + minor * t.sin();
                [center.x + p.x, center.y + p.y]
            };
            [on(*start_param), on(*end_param)]
        }
        Geometry::Spline(spline) => spline_ends(spline)?,
        _ => return None,
    };
    (distance(ends[0], ends[1]) > TOUCH).then_some(ends)
}

fn spline_ends(spline: &Spline) -> Option<[P2; 2]> {
    if spline.closed {
        return None;
    }
    if let Some((a, b)) = spline.domain() {
        return Some([point(spline.point_at(a)?), point(spline.point_at(b)?)]);
    }
    match (spline.fit_points.first(), spline.fit_points.last()) {
        (Some(a), Some(b)) if spline.fit_points.len() >= 2 => Some([point(*a), point(*b)]),
        _ => None,
    }
}

/// A key equal for curves drawn twice (a line either way round, a circle,
/// an arc), to a nanometre; None for other entities.
fn duplicate_key(geometry: &Geometry) -> Option<String> {
    let r = |v: f64| (v / 1e-6).round() as i64;
    let p = |q: &Point2| (r(q.x), r(q.y));
    match geometry {
        Geometry::Line { start, end } => {
            let (a, b) = (p(start), p(end));
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            Some(format!("L{a:?}{b:?}"))
        }
        Geometry::Circle { center, radius } => Some(format!("C{:?}{}", p(center), r(*radius))),
        Geometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => Some(format!(
            "A{:?}{}:{}:{}",
            p(center),
            r(*radius),
            (start_angle * 1e9).round() as i64,
            (end_angle * 1e9).round() as i64
        )),
        _ => None,
    }
}

/// Removes the curves drawn twice (the later ones), keeping `roles` in
/// step with the entities; how many went.
pub(super) fn remove_duplicates(drawing: &mut Drawing, roles: &mut Vec<DxfRole>) -> usize {
    let mut seen: HashSet<String> = HashSet::new();
    let mut keep = Vec::with_capacity(drawing.entities.len());
    for entity in &drawing.entities {
        keep.push(match duplicate_key(&entity.geometry) {
            Some(key) => seen.insert(key),
            None => true,
        });
    }
    let removed = keep.iter().filter(|k| !**k).count();
    if removed > 0 {
        let mut flags = keep.iter();
        drawing.entities.retain(|_| *flags.next().unwrap_or(&true));
        let mut flags = keep.iter();
        roles.retain(|_| *flags.next().unwrap_or(&true));
    }
    removed
}

/// An end of one of the drawing's open profile curves.
#[derive(Debug, Clone, Copy)]
struct End {
    entity: usize,
    /// 0 its start, 1 its end.
    which: usize,
    at: P2,
    line: bool,
}

/// The ends of the open profile curves (construction geometry and bend
/// lines left out).
fn profile_ends(drawing: &Drawing, roles: &[DxfRole]) -> Vec<End> {
    let mut ends = Vec::new();
    for (entity, e) in drawing.entities.iter().enumerate() {
        if roles.get(entity).copied().unwrap_or_default() != DxfRole::Profile {
            continue;
        }
        if let Some(both) = curve_ends(&e.geometry) {
            let line = matches!(e.geometry, Geometry::Line { .. });
            for (which, at) in both.into_iter().enumerate() {
                ends.push(End {
                    entity,
                    which,
                    at,
                    line,
                });
            }
        }
    }
    ends
}

/// The ends no other end meets (within [`TOUCH`]), by their index in
/// `ends`.
fn loose(ends: &[End]) -> Vec<usize> {
    let cell = 1e-4;
    let key = |p: P2| ((p[0] / cell).floor() as i64, (p[1] / cell).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, end) in ends.iter().enumerate() {
        grid.entry(key(end.at)).or_default().push(i);
    }
    (0..ends.len())
        .filter(|&i| {
            let (cx, cy) = key(ends[i].at);
            !(-1..=1).any(|dx| {
                (-1..=1).any(|dy| {
                    grid.get(&(cx + dx, cy + dy)).is_some_and(|cell| {
                        cell.iter()
                            .any(|&j| j != i && distance(ends[i].at, ends[j].at) <= TOUCH)
                    })
                })
            })
        })
        .collect()
}

/// The nearest other loose end of `i` among `candidates` that it may be
/// joined to (not the other end of the same line), with its distance.
fn nearest_loose(ends: &[End], candidates: &[usize], i: usize) -> Option<(usize, f64)> {
    candidates
        .iter()
        .filter(|&&j| j != i && !(ends[j].entity == ends[i].entity && ends[i].line))
        .map(|&j| (j, distance(ends[i].at, ends[j].at)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Closes the gaps between loose ends of profile curves up to `tolerance`
/// (mm): two loose ends each the other's nearest, within it, are joined, a
/// line's end moved onto the other curve's end, or, between two curves
/// that are no lines, a short line put across the gap (on the first one's
/// layer). How many gaps were closed.
pub(super) fn close_gaps(drawing: &mut Drawing, roles: &mut Vec<DxfRole>, tolerance: f64) -> usize {
    if !(tolerance.is_finite() && tolerance > TOUCH) {
        return 0;
    }
    let ends = profile_ends(drawing, roles);
    let free = loose(&ends);
    let mut closed = 0;
    let mut bridges: Vec<(String, P2, P2)> = Vec::new();
    for &i in &free {
        let Some((j, gap)) = nearest_loose(&ends, &free, i) else {
            continue;
        };
        if j < i || gap > tolerance || nearest_loose(&ends, &free, j).map(|(k, _)| k) != Some(i) {
            continue;
        }
        let (a, b) = (ends[i], ends[j]);
        // A line long enough to keep its length moves its end.
        let movable = |end: End, to: P2| -> bool {
            match &drawing.entities[end.entity].geometry {
                Geometry::Line { start, end: stop } => {
                    let other = if end.which == 0 {
                        point(*stop)
                    } else {
                        point(*start)
                    };
                    distance(other, to) > TOUCH
                }
                _ => false,
            }
        };
        let moved = if a.line && movable(a, b.at) {
            Some((a, b.at))
        } else if b.line && movable(b, a.at) {
            Some((b, a.at))
        } else {
            None
        };
        match moved {
            Some((end, to)) => {
                if let Geometry::Line { start, end: stop } =
                    &mut drawing.entities[end.entity].geometry
                {
                    let target = Point2::new(to[0], to[1]);
                    if end.which == 0 {
                        *start = target;
                    } else {
                        *stop = target;
                    }
                }
            }
            None => bridges.push((drawing.entities[a.entity].layer.clone(), a.at, b.at)),
        }
        closed += 1;
    }
    for (layer, a, b) in bridges {
        drawing.push(
            layer,
            Geometry::Line {
                start: Point2::new(a[0], a[1]),
                end: Point2::new(b[0], b[1]),
            },
        );
        roles.push(DxfRole::Profile);
    }
    closed
}

/// An end of a profile curve no other curve meets.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct OpenEnd {
    /// The entity's index in the drawing.
    pub entity: usize,
    pub at: P2,
    /// How far the nearest other loose end is (mm); None when there is no
    /// other.
    pub nearest: Option<f64>,
}

/// The ends of profile curves that no other curve meets: where an outline
/// does not close.
pub(super) fn open_ends(drawing: &Drawing, roles: &[DxfRole]) -> Vec<OpenEnd> {
    let ends = profile_ends(drawing, roles);
    let free = loose(&ends);
    free.iter()
        .map(|&i| OpenEnd {
            entity: ends[i].entity,
            at: ends[i].at,
            nearest: nearest_loose(&ends, &free, i).map(|(_, d)| d),
        })
        .collect()
}

// --- Polygons --------------------------------------------------------------

/// Whether `p` lies inside the closed polygon (even-odd).
pub(super) fn inside(p: P2, polygon: &[P2]) -> bool {
    let n = polygon.len();
    if n < 3 {
        return false;
    }
    let mut odd = false;
    let mut j = n - 1;
    for (i, &a) in polygon.iter().enumerate() {
        let b = polygon[j];
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x {
                odd = !odd;
            }
        }
        j = i;
    }
    odd
}

/// The box of the points: lower left, upper right.
pub(super) fn bounds<'a>(points: impl IntoIterator<Item = &'a P2>) -> (P2, P2) {
    points.into_iter().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            )
        },
    )
}

// --- Segments ----------------------------------------------------------------

/// A non-periodic B-spline's flat knot vector; None for a periodic one.
fn flat_knots(knots: &[f64], multiplicities: &[u32], periodic: bool) -> Option<Vec<f64>> {
    if periodic || knots.len() != multiplicities.len() {
        return None;
    }
    let mut flat = Vec::new();
    for (k, m) in knots.iter().zip(multiplicities) {
        flat.extend(std::iter::repeat_n(*k, *m as usize));
    }
    Some(flat)
}

/// A point of a B-spline (de Boor, rational when weighted).
fn spline_point(degree: usize, poles: &[P2], weights: &[f64], knots: &[f64], t: f64) -> Option<P2> {
    let n = poles.len();
    if n == 0 || knots.len() != n + degree + 1 {
        return None;
    }
    let (lo, hi) = (knots[degree], knots[n]);
    let t = t.clamp(lo, hi);
    let mut span = degree;
    while span + 1 < n && knots[span + 1] <= t {
        span += 1;
    }
    let w = |i: usize| weights.get(i).copied().unwrap_or(1.0);
    let mut d: Vec<[f64; 3]> = (0..=degree)
        .map(|j| {
            let i = span - degree + j;
            [poles[i][0] * w(i), poles[i][1] * w(i), w(i)]
        })
        .collect();
    for r in 1..=degree {
        for j in (r..=degree).rev() {
            let i = span - degree + j;
            let denominator = knots[i + degree + 1 - r] - knots[i];
            let alpha = if denominator.abs() < 1e-300 {
                0.0
            } else {
                (t - knots[i]) / denominator
            };
            let before = d[j - 1];
            for (value, earlier) in d[j].iter_mut().zip(before) {
                *value = (1.0 - alpha) * earlier + alpha * *value;
            }
        }
    }
    let [x, y, w] = d[degree];
    (w.abs() > 1e-300).then(|| [x / w, y / w])
}

/// `n + 1` points along a segment from its start to its end; empty for a
/// periodic spline.
pub(super) fn sample(segment: &SegmentGeometry, n: usize) -> Vec<P2> {
    let n = n.max(1);
    let along = |a: f64, b: f64| (0..=n).map(move |i| a + (b - a) * i as f64 / n as f64);
    let on_ellipse = |c: P2, a: f64, b: f64, rotation: f64, t: f64| {
        let (x, y) = (a * t.cos(), b * t.sin());
        let (s, k) = rotation.sin_cos();
        [c[0] + x * k - y * s, c[1] + x * s + y * k]
    };
    let ccw = |start: f64, end: f64| if end <= start { end + TAU } else { end };
    match segment {
        SegmentGeometry::Line { start, end } => along(0.0, 1.0)
            .map(|t| {
                [
                    start[0] + (end[0] - start[0]) * t,
                    start[1] + (end[1] - start[1]) * t,
                ]
            })
            .collect(),
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => along(*start_angle, ccw(*start_angle, *end_angle))
            .map(|t| on_ellipse(*center, *radius, *radius, 0.0, t))
            .collect(),
        SegmentGeometry::Circle {
            center,
            radius,
            start,
        } => along(*start, start + TAU)
            .map(|t| on_ellipse(*center, *radius, *radius, 0.0, t))
            .collect(),
        SegmentGeometry::Ellipse {
            center,
            major_radius,
            minor_radius,
            rotation,
        } => along(0.0, TAU)
            .map(|t| on_ellipse(*center, *major_radius, *minor_radius, *rotation, t))
            .collect(),
        SegmentGeometry::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => along(*start_angle, ccw(*start_angle, *end_angle))
            .map(|t| on_ellipse(*center, *major_radius, *minor_radius, *rotation, t))
            .collect(),
        SegmentGeometry::BSpline {
            degree,
            poles,
            weights,
            knots,
            multiplicities,
            periodic,
        } => {
            let Some(flat) = flat_knots(knots, multiplicities, *periodic) else {
                return Vec::new();
            };
            let degree = *degree as usize;
            if poles.len() <= degree || flat.len() != poles.len() + degree + 1 {
                return Vec::new();
            }
            let (lo, hi) = (flat[degree], flat[poles.len()]);
            along(lo, hi)
                .filter_map(|t| spline_point(degree, poles, weights, &flat, t))
                .collect()
        }
    }
}

fn segment_distance(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    distance(p, [a[0] + t * dx, a[1] + t * dy])
}

/// How far a point is from a segment: exact for lines, arcs and circles,
/// from a dense polyline for ellipses and splines.
fn distance_to(p: P2, segment: &SegmentGeometry) -> f64 {
    match segment {
        SegmentGeometry::Line { start, end } => segment_distance(p, *start, *end),
        SegmentGeometry::Circle { center, radius, .. } => (distance(p, *center) - radius).abs(),
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => {
            let angle = (p[1] - center[1]).atan2(p[0] - center[0]);
            let span = (end_angle - start_angle).rem_euclid(TAU);
            let span = if span == 0.0 { TAU } else { span };
            if (angle - start_angle).rem_euclid(TAU) <= span {
                (distance(p, *center) - radius).abs()
            } else {
                let on = |a: f64| [center[0] + radius * a.cos(), center[1] + radius * a.sin()];
                distance(p, on(*start_angle)).min(distance(p, on(*end_angle)))
            }
        }
        _ => {
            let points = sample(segment, 1024);
            points
                .windows(2)
                .map(|w| segment_distance(p, w[0], w[1]))
                .fold(f64::INFINITY, f64::min)
        }
    }
}

// --- Same shapes ---------------------------------------------------------------

/// Where a part lies against another of the same shape: its points
/// mirrored across the x axis first when `mirrored`, then turned by
/// `rotation` (radians, counter-clockwise) about the origin, then moved by
/// `translation`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Placement2 {
    pub rotation: f64,
    pub mirrored: bool,
    pub translation: P2,
}

impl Placement2 {
    pub(super) fn apply(&self, p: P2) -> P2 {
        let q = if self.mirrored { [p[0], -p[1]] } else { p };
        let (s, c) = self.rotation.sin_cos();
        [
            c * q[0] - s * q[1] + self.translation[0],
            s * q[0] + c * q[1] + self.translation[1],
        ]
    }

    fn invert(&self, p: P2) -> P2 {
        let q = [p[0] - self.translation[0], p[1] - self.translation[1]];
        let (s, c) = self.rotation.sin_cos();
        let r = [c * q[0] + s * q[1], -s * q[0] + c * q[1]];
        if self.mirrored { [r[0], -r[1]] } else { r }
    }
}

/// The points that fix a region's turn: the ends of its open segments and
/// the centres of its circles and ellipses.
fn anchors(region: &ProfileRegion) -> Vec<P2> {
    let mut out = Vec::new();
    for segment in region.loops.iter().flat_map(|l| &l.segments) {
        match &segment.geometry {
            SegmentGeometry::Circle { center, .. } | SegmentGeometry::Ellipse { center, .. } => {
                out.push(*center);
            }
            other => {
                let points = sample(other, 1);
                if let (Some(a), Some(b)) = (points.first(), points.last()) {
                    out.push(*a);
                    out.push(*b);
                }
            }
        }
    }
    out
}

/// Points along each of the region's segments.
fn samples(region: &ProfileRegion) -> Option<Vec<P2>> {
    let mut out = Vec::new();
    for segment in region.loops.iter().flat_map(|l| &l.segments) {
        let points = sample(&segment.geometry, 16);
        if points.is_empty() {
            return None;
        }
        out.extend(points);
    }
    Some(out)
}

/// Whether every one of `points` lies within `tolerance` of the region's
/// boundary.
fn all_on(points: &[P2], region: &ProfileRegion, tolerance: f64) -> bool {
    points.iter().all(|p| {
        region
            .loops
            .iter()
            .flat_map(|l| &l.segments)
            .any(|s| distance_to(*p, &s.geometry) <= tolerance)
    })
}

/// The length of the region's boundary, from its samples.
fn perimeter(region: &ProfileRegion) -> f64 {
    region
        .loops
        .iter()
        .flat_map(|l| &l.segments)
        .map(|s| {
            sample(&s.geometry, 64)
                .windows(2)
                .map(|w| distance(w[0], w[1]))
                .sum::<f64>()
        })
        .sum()
}

/// Where `a` lies on `b` when both are the same shape within `tolerance`:
/// the same number of loops and segments, the same area, and every point
/// of each boundary on the other's once `a` is turned and moved (mirrored
/// too when `mirror` allows it, tried after the plain turns). None when
/// they differ.
pub(super) fn same_shape(
    a: &ProfileRegion,
    b: &ProfileRegion,
    mirror: bool,
    tolerance: f64,
) -> Option<Placement2> {
    let count = |r: &ProfileRegion| r.loops.iter().map(|l| l.segments.len()).sum::<usize>();
    if a.loops.len() != b.loops.len() || count(a) != count(b) {
        return None;
    }
    let (area_a, centre_a) = a.area_and_centre();
    let (area_b, centre_b) = b.area_and_centre();
    if (area_a.abs() - area_b.abs()).abs() > tolerance * perimeter(a).max(1.0) {
        return None;
    }
    let points_a = samples(a)?;
    let points_b = samples(b)?;
    let anchors_a = anchors(a);
    let anchors_b = anchors(b);
    let far = anchors_a
        .iter()
        .copied()
        .max_by(|p, q| distance(*p, centre_a).total_cmp(&distance(*q, centre_a)));
    let reach = far.map_or(0.0, |p| distance(p, centre_a));
    for mirrored in [false, true] {
        if mirrored && !mirror {
            break;
        }
        let flip = |p: P2| if mirrored { [p[0], -p[1]] } else { p };
        let (ca, fa) = (flip(centre_a), far.map(flip));
        // The turns that put the farthest anchor on one of b's as far out.
        let mut turns: Vec<f64> = Vec::new();
        match fa {
            Some(fa) if reach > tolerance => {
                let from = (fa[1] - ca[1]).atan2(fa[0] - ca[0]);
                for q in &anchors_b {
                    if (distance(*q, centre_b) - reach).abs() <= tolerance {
                        turns.push((q[1] - centre_b[1]).atan2(q[0] - centre_b[0]) - from);
                    }
                }
            }
            _ => turns.push(0.0),
        }
        for rotation in turns {
            let (s, c) = rotation.sin_cos();
            let turned = [c * ca[0] - s * ca[1], s * ca[0] + c * ca[1]];
            let placement = Placement2 {
                rotation,
                mirrored,
                translation: [centre_b[0] - turned[0], centre_b[1] - turned[1]],
            };
            let moved: Vec<P2> = points_a.iter().map(|p| placement.apply(*p)).collect();
            if !all_on(&moved, b, tolerance) {
                continue;
            }
            let back: Vec<P2> = points_b.iter().map(|p| placement.invert(*p)).collect();
            if all_on(&back, a, tolerance) {
                return Some(placement);
            }
        }
    }
    None
}

// --- A region's loops as drawing entities ----------------------------------------

/// The region's loops as drawing entities moved by `-offset`, for a sheet
/// part's own sketch. Refused for a periodic spline (in the outline or a
/// hole), which the drawing cannot carry.
pub(super) fn loops_as_entities(
    region: &ProfileRegion,
    offset: P2,
) -> Result<Vec<Geometry>, String> {
    let at = |p: P2| Point2::new(p[0] - offset[0], p[1] - offset[1]);
    let mut out = Vec::new();
    for segment in region.loops.iter().flat_map(|l| &l.segments) {
        out.push(match &segment.geometry {
            SegmentGeometry::Line { start, end } => Geometry::Line {
                start: at(*start),
                end: at(*end),
            },
            SegmentGeometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => Geometry::arc(at(*center), *radius, *start_angle, *end_angle),
            SegmentGeometry::Circle { center, radius, .. } => Geometry::Circle {
                center: at(*center),
                radius: *radius,
            },
            SegmentGeometry::Ellipse {
                center,
                major_radius,
                minor_radius,
                rotation,
            } => ellipse(
                at(*center),
                *major_radius,
                *minor_radius,
                *rotation,
                0.0,
                TAU,
            ),
            SegmentGeometry::EllipseArc {
                center,
                major_radius,
                minor_radius,
                rotation,
                start_angle,
                end_angle,
            } => {
                let end = if end_angle <= start_angle {
                    end_angle + TAU
                } else {
                    *end_angle
                };
                ellipse(
                    at(*center),
                    *major_radius,
                    *minor_radius,
                    *rotation,
                    *start_angle,
                    end,
                )
            }
            SegmentGeometry::BSpline {
                degree,
                poles,
                weights,
                knots,
                multiplicities,
                periodic,
            } => {
                let knots = flat_knots(knots, multiplicities, *periodic).ok_or_else(|| {
                    "A chosen profile has a closed spline, which its sheet part's own sketch cannot take yet."
                        .to_owned()
                })?;
                Geometry::Spline(Spline {
                    degree: *degree,
                    control_points: poles.iter().map(|p| at(*p)).collect(),
                    knots,
                    weights: weights.clone(),
                    fit_points: Vec::new(),
                    closed: false,
                    periodic: false,
                })
            }
        });
    }
    Ok(out)
}

/// An ellipse or elliptical arc as the drawing has it: its major axis the
/// longer one (the axes swapped, and the parameters with them, when the
/// minor radius is the larger).
fn ellipse(
    center: Point2,
    major: f64,
    minor: f64,
    rotation: f64,
    start: f64,
    end: f64,
) -> Geometry {
    if minor > major {
        return Geometry::Ellipse {
            center,
            major_axis: Point2::polar(rotation + FRAC_PI_2) * minor,
            ratio: major / minor,
            start_param: start - FRAC_PI_2,
            end_param: end - FRAC_PI_2,
        };
    }
    Geometry::Ellipse {
        center,
        major_axis: Point2::polar(rotation) * major,
        ratio: if major > 0.0 { minor / major } else { 1.0 },
        start_param: start,
        end_param: end,
    }
}

#[cfg(test)]
#[path = "shapes_tests.rs"]
mod tests;
