// SPDX-License-Identifier: MIT
//! Arcs inside the loops of a Convert Mesh section (mitcad#5013). A rounded
//! corner between two straight edges, or the round end of a slot, comes in
//! a mesh as a run of short chords. A run of consecutive corners on one
//! circle, at least three chords, each at most 30 degrees and within the
//! tolerance of the arc, all turning the same way, becomes one arc edge of
//! the loop, so the extrusion makes one cylindrical side face of it instead
//! of a planar face per chord; the loop's other edges stay straight. The
//! arc's circle passes through the run's first, middle and last corners,
//! so it meets the edges before and after it exactly at their corners.
//!
//! Here too, for such loops: their area, length and point test, their
//! orientation, and the distances between loops of lines and arcs with
//! which `prism::certify_nesting` refuses a fitted arc that reaches across
//! another loop.

use std::f64::consts::{PI, TAU};

type P2 = [f64; 2];

/// The fewest chords a run of corners needs to be an arc: three corners
/// always lie on one circle, a fourth on the same circle is a finding.
const MIN_CHORDS: usize = 3;
/// The widest chord of an arc, as of a whole circle (`prism::fit_loop`).
const MAX_CHORD_ANGLE: f64 = PI / 6.0;
/// The corner checks fitting the arcs of one loop may take; beyond them the
/// loop stays a polygon.
const MAX_WORK: usize = 4_000_000;

/// An arc edge of a section loop: its circle and the angle it turns through
/// about the centre from the edge's start to its end (radians,
/// counter-clockwise positive, less than a whole turn either way).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionArc {
    pub center: P2,
    pub radius: f64,
    pub sweep: f64,
}

/// An edge of a section loop of lines and arcs: from `start` to the next
/// edge's start, straight or along `arc`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutlineEdge {
    pub start: P2,
    pub arc: Option<SectionArc>,
}

/// The loop's corners (in order, without corners in a line) with each run
/// on one circle made an arc; None when no run is one (the loop stays a
/// polygon) or fitting exceeds its work budget.
pub(super) fn fit_arcs(corners: &[P2], tolerance: f64, epsilon: f64) -> Option<Vec<OutlineEdge>> {
    let m = corners.len();
    if m <= MIN_CHORDS {
        return None;
    }
    let at = |i: usize| corners[i % m];
    // No arc runs through a corner whose two chords lie on no arc: the
    // runs start there, so that none is cut in two at the loop's start.
    let start = (0..m)
        .find(|&k| arc_of(&[at(k + m - 1), at(k), at(k + 1)], tolerance, epsilon).is_none())
        .unwrap_or(0);
    let end = start + m;
    // The corners twice over: a run from corner i is a slice from i.
    let twice: Vec<P2> = corners.iter().chain(corners).copied().collect();
    let mut work = 0usize;
    let mut edges = Vec::with_capacity(m);
    let mut arcs = 0usize;
    let mut i = start;
    while i < end {
        // An arc leaves at least one other edge in the loop.
        let last = end.min(i + m - 1);
        let window = twice.get(i..=last)?;
        match longest_arc(window, tolerance, epsilon, &mut work) {
            Some((chords, arc)) => {
                edges.push(OutlineEdge {
                    start: at(i),
                    arc: Some(arc),
                });
                arcs += 1;
                i += chords;
            }
            None => {
                edges.push(OutlineEdge {
                    start: at(i),
                    arc: None,
                });
                i += 1;
            }
        }
        if work > MAX_WORK {
            return None;
        }
    }
    (arcs > 0).then_some(edges)
}

/// The longest run from the window's first corner that is one arc: its
/// number of chords and the arc. Runs grow by doubling, then the first one
/// that is no arc is narrowed down by halving.
fn longest_arc(
    window: &[P2],
    tolerance: f64,
    epsilon: f64,
    work: &mut usize,
) -> Option<(usize, SectionArc)> {
    let most = window.len().checked_sub(1)?;
    if most < MIN_CHORDS {
        return None;
    }
    let mut fits = |chords: usize| {
        *work += chords + 1;
        window
            .get(..=chords)
            .and_then(|run| arc_of(run, tolerance, epsilon))
    };
    let mut best = (MIN_CHORDS, fits(MIN_CHORDS)?);
    let mut step = 1;
    let mut failed = None;
    while best.0 < most {
        let next = (best.0 + step).min(most);
        match fits(next) {
            Some(arc) => {
                best = (next, arc);
                step *= 2;
            }
            None => {
                failed = Some(next);
                break;
            }
        }
    }
    if let Some(mut high) = failed {
        let mut low = best.0;
        while high - low > 1 {
            let middle = (low + high) / 2;
            match fits(middle) {
                Some(arc) => {
                    best = (middle, arc);
                    low = middle;
                }
                None => high = middle,
            }
        }
    }
    Some(best)
}

/// The arc through the run's corners: the circle through its first, middle
/// and last corner, every corner within three epsilons or a hundredth of
/// the tolerance of it (the larger), every chord at most 30 degrees, within
/// the tolerance of the arc and turning the same way, less than a whole
/// turn in all.
fn arc_of(run: &[P2], tolerance: f64, epsilon: f64) -> Option<SectionArc> {
    let n = run.len();
    if n < 3 {
        return None;
    }
    let center = circumcenter(run[0], run[n / 2], run[n - 1], epsilon)?;
    let radius = dist(center, run[0]);
    if !radius.is_finite() || radius <= epsilon {
        return None;
    }
    // How far a corner may lie off the circle: the coordinates of a mesh
    // stored in single precision move a short run's circle by more than
    // the conversion's epsilon. It counts against the tolerance below.
    let off = (epsilon * 3.0).max(tolerance * 0.01);
    let mut sweep = 0.0_f64;
    for (k, &p) in run.iter().enumerate() {
        if (dist(center, p) - radius).abs() > off {
            return None;
        }
        let Some(&q) = run.get(k + 1) else {
            break;
        };
        let (u, v) = (sub(p, center), sub(q, center));
        let angle = cross(u, v).atan2(dot(u, v));
        if angle == 0.0 || (sweep != 0.0 && angle.signum() != sweep.signum()) {
            return None;
        }
        let size = angle.abs();
        if size > MAX_CHORD_ANGLE + 1e-8
            || radius * (1.0 - (size * 0.5).cos()) + off + epsilon * 10.0 > tolerance
        {
            return None;
        }
        sweep += angle;
    }
    (sweep.abs() < TAU - 1e-7).then_some(SectionArc {
        center,
        radius,
        sweep,
    })
}

/// The centre of the circle through three corners; None when they lie
/// (nearly) in a line.
fn circumcenter(a: P2, b: P2, c: P2, epsilon: f64) -> Option<P2> {
    let (u, v) = (sub(b, a), sub(c, a));
    let d = 2.0 * cross(u, v);
    if d.is_nan() || d.abs() <= epsilon * epsilon {
        return None;
    }
    let (uu, vv) = (dot(u, u), dot(v, v));
    let center = [
        a[0] + (v[1] * uu - u[1] * vv) / d,
        a[1] + (u[0] * vv - v[0] * uu) / d,
    ];
    (center[0].is_finite() && center[1].is_finite()).then_some(center)
}

/// The edge's end: the next edge's start.
fn end_of(edges: &[OutlineEdge], k: usize) -> P2 {
    edges[(k + 1) % edges.len()].start
}

/// The signed area inside the loop (positive counter-clockwise): the
/// polygon of its corners and, for each arc, the segment between its chord
/// and the arc.
pub(super) fn signed_area(edges: &[OutlineEdge]) -> f64 {
    (0..edges.len())
        .map(|k| {
            let (a, b) = (edges[k].start, end_of(edges, k));
            let segment = edges[k].arc.map_or(0.0, |arc| {
                arc.radius * arc.radius * (arc.sweep - arc.sweep.sin())
            });
            0.5 * (cross(a, b) + segment)
        })
        .sum()
}

/// The loop's length.
pub(super) fn length(edges: &[OutlineEdge]) -> f64 {
    (0..edges.len())
        .map(|k| match edges[k].arc {
            Some(arc) => arc.radius * arc.sweep.abs(),
            None => dist(edges[k].start, end_of(edges, k)),
        })
        .sum()
}

/// Whether the point lies inside the loop (even-odd): inside the polygon
/// of its corners, or in the segment of an arc between its chord and the
/// arc, an odd number of times.
pub(super) fn contains(edges: &[OutlineEdge], q: P2) -> bool {
    let n = edges.len();
    let mut inside = false;
    if n >= 3 {
        let mut b = edges[n - 1].start;
        for edge in edges {
            let a = edge.start;
            if (a[1] > q[1]) != (b[1] > q[1]) {
                let x = a[0] + (q[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
                if q[0] < x {
                    inside = !inside;
                }
            }
            b = a;
        }
    }
    for (k, edge) in edges.iter().enumerate() {
        let Some(arc) = edge.arc else {
            continue;
        };
        let (a, b) = (edge.start, end_of(edges, k));
        if dist(arc.center, q) >= arc.radius {
            continue;
        }
        // The segment is the part of the disc on the arc's side of the
        // chord: the side of the arc's middle.
        let from = angle_of(sub(a, arc.center));
        let middle = on_circle(arc.center, arc.radius, from + arc.sweep * 0.5);
        let side = |p: P2| cross(sub(b, a), sub(p, a));
        if side(q) * side(middle) > 0.0 {
            inside = !inside;
        }
    }
    inside
}

/// The loop counter-clockwise (or clockwise) from its lowest corner (the
/// smallest x, then y).
pub(super) fn oriented(edges: &[OutlineEdge], counter_clockwise: bool) -> Vec<OutlineEdge> {
    let n = edges.len();
    let mut edges = if (signed_area(edges) > 0.0) != counter_clockwise {
        // Edge k of the reversed loop runs backwards along edge n-1-k.
        (0..n)
            .map(|k| OutlineEdge {
                start: edges[(n - k) % n].start,
                arc: edges[n - 1 - k].arc.map(|arc| SectionArc {
                    sweep: -arc.sweep,
                    ..arc
                }),
            })
            .collect()
    } else {
        edges.to_vec()
    };
    let first = (0..n)
        .min_by(|&i, &j| {
            let (p, q) = (edges[i].start, edges[j].start);
            p[0].total_cmp(&q[0]).then(p[1].total_cmp(&q[1]))
        })
        .unwrap_or(0);
    edges.rotate_left(first);
    edges
}

/// An arc for the distances between loops: from the angle `from`
/// counter-clockwise through `sweep` (a whole circle sweeps a whole turn).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Turn {
    center: P2,
    radius: f64,
    from: f64,
    sweep: f64,
}

impl Turn {
    /// Whether the direction from the centre at `angle` lies on the arc.
    fn holds(&self, angle: f64) -> bool {
        self.sweep >= TAU || (angle - self.from).rem_euclid(TAU) <= self.sweep + 1e-12
    }

    /// Whether the point's direction from the centre lies on the arc.
    fn faces(&self, p: P2) -> bool {
        self.holds(angle_of(sub(p, self.center)))
    }

    /// The arc's two ends.
    fn ends(&self) -> [P2; 2] {
        [
            on_circle(self.center, self.radius, self.from),
            on_circle(self.center, self.radius, self.from + self.sweep),
        ]
    }

    /// The distance from a point to the arc.
    fn distance(&self, p: P2) -> f64 {
        let d = dist(p, self.center);
        if d <= 0.0 {
            return self.radius;
        }
        if self.faces(p) {
            return (d - self.radius).abs();
        }
        let [e0, e1] = self.ends();
        dist(p, e0).min(dist(p, e1))
    }
}

/// A curve of a fitted loop, for the distances between loops.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Curve {
    Segment(P2, P2),
    Arc(Turn),
}

impl Curve {
    /// A whole circle.
    pub(super) fn circle(center: P2, radius: f64) -> Self {
        Self::Arc(Turn {
            center,
            radius,
            from: 0.0,
            sweep: TAU,
        })
    }

    /// A box around the curve (a whole circle's for an arc).
    fn bounds(&self) -> (P2, P2) {
        match *self {
            Self::Segment(a, b) => (
                [a[0].min(b[0]), a[1].min(b[1])],
                [a[0].max(b[0]), a[1].max(b[1])],
            ),
            Self::Arc(Turn { center, radius, .. }) => (
                [center[0] - radius, center[1] - radius],
                [center[0] + radius, center[1] + radius],
            ),
        }
    }
}

/// The curves of a polygon's edges.
pub(super) fn polygon_curves(points: &[P2]) -> Vec<Curve> {
    let n = points.len();
    (0..n)
        .map(|i| Curve::Segment(points[i], points[(i + 1) % n]))
        .collect()
}

/// The curves of a loop of lines and arcs.
pub(super) fn outline_curves(edges: &[OutlineEdge]) -> Vec<Curve> {
    (0..edges.len())
        .map(|k| {
            let (a, b) = (edges[k].start, end_of(edges, k));
            match edges[k].arc {
                None => Curve::Segment(a, b),
                Some(arc) => {
                    // Counter-clockwise from whichever end it starts.
                    let from = if arc.sweep > 0.0 { a } else { b };
                    Curve::Arc(Turn {
                        center: arc.center,
                        radius: arc.radius,
                        from: angle_of(sub(from, arc.center)),
                        sweep: arc.sweep.abs(),
                    })
                }
            }
        })
        .collect()
}

/// Whether a curve of one loop comes within epsilon of a curve of the
/// other.
pub(super) fn curves_meet(a: &[Curve], b: &[Curve], epsilon: f64) -> bool {
    let apart = |(lo, hi): (P2, P2), (lo2, hi2): (P2, P2)| {
        lo[0] - hi2[0] >= epsilon
            || lo2[0] - hi[0] >= epsilon
            || lo[1] - hi2[1] >= epsilon
            || lo2[1] - hi[1] >= epsilon
    };
    a.iter().any(|x| {
        let bx = x.bounds();
        b.iter()
            .any(|y| !apart(bx, y.bounds()) && curve_distance(x, y) < epsilon)
    })
}

/// The distance between two curves (0 where they cross).
fn curve_distance(a: &Curve, b: &Curve) -> f64 {
    match (a, b) {
        (Curve::Segment(p, q), Curve::Segment(r, s)) => segments_distance(*p, *q, *r, *s),
        (Curve::Segment(p, q), Curve::Arc(arc)) | (Curve::Arc(arc), Curve::Segment(p, q)) => {
            segment_arc_distance(*p, *q, arc)
        }
        (Curve::Arc(x), Curve::Arc(y)) => arc_arc_distance(x, y),
    }
}

/// The distance between a segment and an arc: the nearest of their ends to
/// the other, the arc's point nearest the segment's foot from the centre,
/// and 0 where the segment crosses the arc.
fn segment_arc_distance(a: P2, b: P2, arc: &Turn) -> f64 {
    let [e0, e1] = arc.ends();
    let mut best = arc
        .distance(a)
        .min(arc.distance(b))
        .min(segment_distance(e0, a, b))
        .min(segment_distance(e1, a, b));
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    if l2 <= 0.0 {
        return best;
    }
    let t = dot(sub(arc.center, a), ab) / l2;
    let foot = [a[0] + ab[0] * t, a[1] + ab[1] * t];
    let d = dist(foot, arc.center);
    if (0.0..=1.0).contains(&t) && d > 0.0 && arc.faces(foot) {
        best = best.min((d - arc.radius).abs());
    }
    if d < arc.radius {
        let half = (arc.radius * arc.radius - d * d).sqrt() / l2.sqrt();
        for s in [t - half, t + half] {
            let crossing = [a[0] + ab[0] * s, a[1] + ab[1] * s];
            if (0.0..=1.0).contains(&s) && arc.faces(crossing) {
                return 0.0;
            }
        }
    }
    best
}

/// The distance between two arcs: the nearest of their ends to the other,
/// their points on the line through both centres (or, about one centre, the
/// difference of the radii where their turns overlap), and 0 where they
/// cross.
fn arc_arc_distance(x: &Turn, y: &Turn) -> f64 {
    let (ends_x, ends_y) = (x.ends(), y.ends());
    let mut best = ends_x
        .iter()
        .map(|&p| y.distance(p))
        .chain(ends_y.iter().map(|&p| x.distance(p)))
        .fold(f64::INFINITY, f64::min);
    let d = dist(x.center, y.center);
    if d <= 0.0 {
        // About one centre: the radii's difference where the turns overlap
        // (an end of one on the other's turn).
        let overlap = ends_x.iter().any(|&p| y.faces(p)) || ends_y.iter().any(|&p| x.faces(p));
        if overlap {
            best = best.min((x.radius - y.radius).abs());
        }
        return best;
    }
    let u = [
        (y.center[0] - x.center[0]) / d,
        (y.center[1] - x.center[1]) / d,
    ];
    let along = |c: P2, r: f64| [c[0] + u[0] * r, c[1] + u[1] * r];
    for s in [1.0, -1.0] {
        let p = along(x.center, x.radius * s);
        if !x.faces(p) {
            continue;
        }
        for t in [1.0, -1.0] {
            let q = along(y.center, y.radius * t);
            if y.faces(q) {
                best = best.min(dist(p, q));
            }
        }
    }
    let (r1, r2) = (x.radius, y.radius);
    if d <= r1 + r2 && d >= (r1 - r2).abs() {
        let a = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
        let h = (r1 * r1 - a * a).max(0.0).sqrt();
        let base = along(x.center, a);
        for s in [1.0, -1.0] {
            let p = [base[0] - u[1] * h * s, base[1] + u[0] * h * s];
            if x.faces(p) && y.faces(p) {
                return 0.0;
            }
        }
    }
    best
}

/// The distance from `p` to the segment from `a` to `b`.
fn segment_distance(p: P2, a: P2, b: P2) -> f64 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 > 0.0 {
        (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist(p, [a[0] + ab[0] * t, a[1] + ab[1] * t])
}

/// The distance between two segments (0 where they cross).
fn segments_distance(a: P2, b: P2, c: P2, d: P2) -> f64 {
    let o1 = cross(sub(b, a), sub(c, a));
    let o2 = cross(sub(b, a), sub(d, a));
    let o3 = cross(sub(d, c), sub(a, c));
    let o4 = cross(sub(d, c), sub(b, c));
    if o1 * o2 < 0.0 && o3 * o4 < 0.0 {
        return 0.0;
    }
    segment_distance(a, c, d)
        .min(segment_distance(b, c, d))
        .min(segment_distance(c, a, b))
        .min(segment_distance(d, a, b))
}

fn angle_of(v: P2) -> f64 {
    v[1].atan2(v[0])
}

fn on_circle(center: P2, radius: f64, angle: f64) -> P2 {
    [
        center[0] + radius * angle.cos(),
        center[1] + radius * angle.sin(),
    ]
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dist(a: P2, b: P2) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}
