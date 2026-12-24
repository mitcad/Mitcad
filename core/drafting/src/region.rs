// SPDX-License-Identifier: MIT
//! Regions (mitcad#5218): areas bounded by closed loops of curves, made by
//! Boundary from a picked point, by Region from closed objects, and
//! combined by Union, Subtract and Intersect.
//!
//! - A region's loops ([`RegionLoop`]) are edges end to end, as a hatch's
//!   edges are kept (lines, arcs, elliptical arcs, splines), each loop with
//!   the area on its left: an outer loop counter-clockwise, a hole
//!   clockwise. Its area and perimeter are integrated along them
//!   ([`Region::area`], [`Region::perimeter`]).
//! - **Boundary** ([`boundary_at`]): Hatch's boundary search around a
//!   picked point ([`crate::hatch::boundary::loops_at`]) with the
//!   outermost islands; each loop becomes a closed polyline (arcs as
//!   bulges, an elliptical or spline piece as arcs within 0.01 mm,
//!   [`loop_polyline`]) or a region of its own.
//! - **Region** ([`make_regions`]): each closed polyline, circle, full
//!   ellipse and closed spline selected, and each chain of lines, arcs,
//!   open polylines, elliptical arcs and open splines meeting end to end
//!   that closes, becomes a region; the objects used are erased, what
//!   forms no loop is counted.
//! - **The booleans** ([`combine`], [`region_boolean`]): the regions'
//!   curves are cut where they meet into a graph of pieces (the hatch
//!   boundary's [`crate::hatch::boundary::Graph`], pieces lying on each
//!   other made one), each half piece told whether the result lies on its
//!   left (a region's own edge by its direction, any other piece by whether
//!   its middle lies inside the region), and the half pieces with the
//!   result on their left only are walked into the result's loops. Regions
//!   touching or overlapping along edges combine so; an empty result is
//!   refused in words.
//! - **Files** ([`sat`]): the body a file keeps (the modeller's text form in
//!   groups 1 and 3, a newer file's binary form) read into loops, and a
//!   region made or changed in MitCad written with a body of its loops.

pub mod sat;
#[cfg(test)]
mod tests;
// Regions' bodies in the data storage section of R2013 and later
// (mitcad#5251).
#[cfg(test)]
mod data_storage_tests;
// Regions MitCad could not read left out of the versions that keep bodies
// in the other place; the strict reader's drawings of regions alone
// (mitcad#6171).
#[cfg(test)]
mod stored_6171_tests;
// The entity and the data storage section as a strict writer's files of
// R2013 and R2018 have them (mitcad#6288).
#[cfg(test)]
mod strict_layout_6288_tests;

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use mitcad_geom2d::bulge::{arc_center, bulge_of};
use mitcad_geom2d::geometry::{
    Curve2, Nurbs, P2, add, cross, dist, dot, norm, polygon_contains, scale, sub,
};

use crate::entity::{Boundary, EntityKind, HatchEdge, HatchLoop, Polyline, Vertex};
use crate::handle::Handle;
use crate::hatch::boundary::{Graph, Islands, NOT_CLOSED, edge_of, loops_at, reversed};
pub use crate::kinds::{Region, RegionLoop};
use crate::outline::{edge_curve, ellipse_curve, spline_curve};
use crate::space::{Drafting, SpaceId};

/// How far a polyline Boundary makes may lie from an elliptical or spline
/// piece it takes as arcs, in millimetres (the import's geometric
/// tolerance, mitcad#224).
pub const ARC_TOLERANCE_MM: f64 = 0.01;

/// Why a space has no regions to work on.
pub const NO_SPACE: &str = "The drawing has no such space.";
/// Why Region made nothing.
pub const NO_LOOP: &str = "The selected objects form no closed loop.";
/// Why a boolean takes no other entity.
pub const ONLY_REGIONS: &str = "Only regions can be combined";
/// Why a region whose body was not read is not combined.
pub const UNREAD: &str = "A region whose shape MitCad cannot read cannot be combined.";

/// What Boundary makes of each loop (its *Object type*).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundaryObject {
    /// A closed polyline.
    #[default]
    Polyline,
    /// A region.
    Region,
}

/// A boolean of regions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionOp {
    /// The area of any of them.
    Union,
    /// The area of the regions kept outside those taken away.
    Subtract,
    /// The area all of them have.
    Intersect,
}

impl RegionOp {
    /// Its name as the UI shows it.
    pub fn name(self) -> &'static str {
        match self {
            RegionOp::Union => "Union",
            RegionOp::Subtract => "Subtract",
            RegionOp::Intersect => "Intersect",
        }
    }

    /// Why its result is empty, in words.
    fn empty(self) -> &'static str {
        match self {
            RegionOp::Union => "The regions have no area: nothing is left.",
            RegionOp::Subtract => {
                "Nothing is left: the regions taken away cover the regions to subtract from."
            }
            RegionOp::Intersect => "The regions have no area in common: nothing is left.",
        }
    }
}

// --- Loops --------------------------------------------------------------------------

/// The curve a loop's edge lies on and whether the edge runs forward along
/// it (geom2d's arcs and ellipses run counter-clockwise).
pub(crate) fn directed(edge: &HatchEdge) -> Option<(Curve2, bool)> {
    let forward = match edge {
        HatchEdge::Line { .. } | HatchEdge::Spline { .. } => true,
        HatchEdge::Arc { ccw, .. } | HatchEdge::Ellipse { ccw, .. } => *ccw,
    };
    edge_curve(edge).map(|c| (c, forward))
}

/// Where an edge starts and ends, in its run.
pub(crate) fn edge_ends(edge: &HatchEdge) -> Option<(P2, P2)> {
    let (c, forward) = directed(edge)?;
    let (t0, t1) = c.domain();
    let (a, b) = (c.point(t0), c.point(t1));
    Some(if forward { (a, b) } else { (b, a) })
}

/// The same edge run the other way.
pub fn reverse_edge(edge: &mut HatchEdge) {
    match edge {
        HatchEdge::Line { start, end } => std::mem::swap(start, end),
        HatchEdge::Arc {
            start_angle,
            end_angle,
            ccw,
            ..
        } => {
            std::mem::swap(start_angle, end_angle);
            *ccw = !*ccw;
        }
        HatchEdge::Ellipse {
            start, end, ccw, ..
        } => {
            std::mem::swap(start, end);
            *ccw = !*ccw;
        }
        HatchEdge::Spline {
            degree,
            knots,
            control,
            weights,
        } => {
            let n = reversed(&Nurbs {
                degree: *degree as usize,
                control: std::mem::take(control),
                weights: std::mem::take(weights),
                knots: std::mem::take(knots),
            });
            *control = n.control;
            *weights = n.weights;
            *knots = n.knots;
        }
    }
}

/// The same loop run the other way: its area on the other side.
pub fn reverse_loop(l: &mut RegionLoop) {
    l.edges.reverse();
    for e in &mut l.edges {
        reverse_edge(e);
    }
}

/// The points along a loop in its run, for a polygon.
pub(crate) fn ring(l: &RegionLoop) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::new();
    for e in &l.edges {
        let Some((c, forward)) = directed(e) else {
            continue;
        };
        let (t0, t1) = c.domain();
        let mut points = c.sample(t0, t1);
        if !forward {
            points.reverse();
        }
        for p in points {
            if out.last() != Some(&p) {
                out.push(p);
            }
        }
    }
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

/// Gauss–Legendre nodes and weights of five points on [-1, 1].
const GAUSS: [(f64, f64); 5] = [
    (0.0, 0.568_888_888_888_888_9),
    (-0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
    (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
    (0.906_179_845_938_664, 0.236_926_885_056_189_1),
];

/// The integral of `f(point, derivative)` along a curve's whole domain,
/// forward, by quadrature over its sample spans.
fn integrate(c: &Curve2, f: impl Fn(P2, P2) -> f64) -> f64 {
    let (t0, t1) = c.domain();
    let params = c.sample_params(t0, t1);
    let mut sum = 0.0;
    for w in params.windows(2) {
        let (half, middle) = ((w[1] - w[0]) / 2.0, (w[0] + w[1]) / 2.0);
        for (x, weight) in GAUSS {
            let [p, d, _] = c.eval(middle + half * x);
            sum += weight * half * f(p, d);
        }
    }
    sum
}

/// A loop's signed area: positive counter-clockwise.
pub fn loop_area(l: &RegionLoop) -> f64 {
    l.edges
        .iter()
        .filter_map(directed)
        .map(|(c, forward)| {
            let a = integrate(&c, |p, d| (p[0] * d[1] - p[1] * d[0]) / 2.0);
            if forward { a } else { -a }
        })
        .sum()
}

/// A loop's length.
pub fn loop_length(l: &RegionLoop) -> f64 {
    l.edges
        .iter()
        .filter_map(directed)
        .map(|(c, _)| integrate(&c, |_, d| norm(d)))
        .sum()
}

impl Region {
    /// Its area: its outer loops' less its holes'.
    pub fn area(&self) -> f64 {
        self.loops.iter().map(loop_area).sum::<f64>().abs()
    }

    /// The length around it: every loop's.
    pub fn perimeter(&self) -> f64 {
        self.loops.iter().map(loop_length).sum()
    }

    /// Whether a point lies inside it (even-odd over its loops).
    pub fn contains(&self, p: P2) -> bool {
        Shape::of(self).contains(p)
    }
}

/// A region's loops as rings and directed curves, for the booleans.
struct Shape {
    rings: Vec<Vec<P2>>,
    curves: Vec<(Curve2, bool)>,
}

impl Shape {
    fn of(r: &Region) -> Shape {
        Shape {
            rings: r.loops.iter().map(ring).filter(|r| r.len() >= 3).collect(),
            curves: r
                .loops
                .iter()
                .flat_map(|l| l.edges.iter())
                .filter_map(directed)
                .collect(),
        }
    }

    fn contains(&self, p: P2) -> bool {
        self.rings
            .iter()
            .filter(|ring| polygon_contains(ring, p))
            .count()
            % 2
            == 1
    }

    /// Whether a point with a direction lies on one of its edges: Some
    /// with whether the direction runs as the edge does (the region then
    /// lies on its left); None off its edges.
    fn along(&self, p: P2, direction: P2, within: f64) -> Option<bool> {
        for (c, forward) in &self.curves {
            let (t, d) = c.closest(p);
            if d > within {
                continue;
            }
            let tangent = c.eval(t)[1];
            let s = dot(tangent, direction);
            if s == 0.0 {
                continue;
            }
            return Some((s > 0.0) == *forward);
        }
        None
    }
}

/// A hatch's loop as a region's loop, as found (no orientation changed).
pub(crate) fn loop_of_hatch(l: &HatchLoop) -> Option<RegionLoop> {
    let edges = match &l.boundary {
        Boundary::Edges { edges } => edges.clone(),
        Boundary::Polyline { vertices, closed } => polyline_edges(vertices, *closed),
    };
    (!edges.is_empty()).then_some(RegionLoop { edges })
}

/// A polyline's segments as edges: lines, and arcs by their bulges.
fn polyline_edges(vertices: &[Vertex], closed: bool) -> Vec<HatchEdge> {
    let n = vertices.len();
    if n < 2 {
        return Vec::new();
    }
    let segments = if closed { n } else { n - 1 };
    let mut out = Vec::with_capacity(segments);
    for i in 0..segments {
        let (v, w) = (&vertices[i], &vertices[(i + 1) % n]);
        if dist(v.at, w.at) <= 0.0 {
            continue;
        }
        if !v.bulge.is_finite() || v.bulge.abs() < 1e-12 {
            out.push(HatchEdge::Line {
                start: v.at,
                end: w.at,
            });
            continue;
        }
        let (center, radius) = arc_center(v.at, w.at, v.bulge);
        let angle = |p: P2| (p[1] - center[1]).atan2(p[0] - center[0]);
        out.push(HatchEdge::Arc {
            center,
            radius,
            start_angle: angle(v.at),
            end_angle: angle(w.at),
            ccw: v.bulge > 0.0,
        });
    }
    out
}

/// A loop turned counter-clockwise (its area on its left); None when it
/// has no area.
fn counter_clockwise(mut l: RegionLoop) -> Option<RegionLoop> {
    let area = loop_area(&l);
    if !area.is_finite() || area.abs() <= 1e-300 {
        return None;
    }
    if area < 0.0 {
        reverse_loop(&mut l);
    }
    Some(l)
}

/// The loop of a closed object: a closed polyline (or one whose ends
/// meet), a circle, a full ellipse, a closed spline; None for anything
/// else.
pub(crate) fn closed_loop(kind: &EntityKind) -> Option<RegionLoop> {
    let edges = match kind {
        EntityKind::Circle(c) => vec![HatchEdge::Arc {
            center: c.center,
            radius: c.radius,
            start_angle: 0.0,
            end_angle: TAU,
            ccw: true,
        }],
        EntityKind::Ellipse(e) => match ellipse_curve(e) {
            Curve2::Ellipse { .. } => vec![HatchEdge::Ellipse {
                center: e.center,
                major_axis: e.major_axis,
                ratio: e.ratio,
                start: 0.0,
                end: TAU,
                ccw: true,
            }],
            _ => return None,
        },
        EntityKind::Polyline(p) if p.vertices.len() >= 2 => {
            let n = p.vertices.len();
            let ends_meet = n >= 3 && dist(p.vertices[0].at, p.vertices[n - 1].at) <= 1e-12;
            if p.closed {
                polyline_edges(&p.vertices, true)
            } else if ends_meet {
                polyline_edges(&p.vertices, false)
            } else {
                return None;
            }
        }
        EntityKind::Spline(s) => {
            let c = spline_curve(s.degree, &s.knots, &s.control, &s.weights)?;
            let (t0, t1) = c.domain();
            if dist(c.point(t0), c.point(t1)) > 1e-9 * (1.0 + norm(c.point(t0))) {
                return None;
            }
            vec![HatchEdge::Spline {
                degree: s.degree,
                knots: s.knots.clone(),
                control: s.control.clone(),
                weights: s.weights.clone(),
            }]
        }
        _ => return None,
    };
    if edges.is_empty() {
        return None;
    }
    counter_clockwise(RegionLoop { edges })
}

/// The edges of an open object a loop can be chained of: a line, an arc,
/// an open polyline, an elliptical arc, an open spline.
fn open_edges(kind: &EntityKind) -> Option<Vec<HatchEdge>> {
    Some(match kind {
        EntityKind::Line(l) if dist(l.start, l.end) > 0.0 => vec![HatchEdge::Line {
            start: l.start,
            end: l.end,
        }],
        EntityKind::Arc(a) => vec![HatchEdge::Arc {
            center: a.center,
            radius: a.radius,
            start_angle: a.start_angle,
            end_angle: a.end_angle,
            ccw: true,
        }],
        EntityKind::Polyline(p) if !p.closed && p.vertices.len() >= 2 => {
            polyline_edges(&p.vertices, false)
        }
        EntityKind::Ellipse(e) => match ellipse_curve(e) {
            Curve2::EllipticalArc { .. } => vec![HatchEdge::Ellipse {
                center: e.center,
                major_axis: e.major_axis,
                ratio: e.ratio,
                start: e.start,
                end: e.end,
                ccw: true,
            }],
            _ => return None,
        },
        EntityKind::Spline(s) => {
            spline_curve(s.degree, &s.knots, &s.control, &s.weights)?;
            vec![HatchEdge::Spline {
                degree: s.degree,
                knots: s.knots.clone(),
                control: s.control.clone(),
                weights: s.weights.clone(),
            }]
        }
        _ => return None,
    })
}

/// An open object's edges with where they start and end.
struct Open {
    handle: Handle,
    edges: Vec<HatchEdge>,
    start: P2,
    end: P2,
}

impl Open {
    fn reverse(&mut self) {
        let mut l = RegionLoop {
            edges: std::mem::take(&mut self.edges),
        };
        reverse_loop(&mut l);
        self.edges = l.edges;
        std::mem::swap(&mut self.start, &mut self.end);
    }
}

/// Open objects chained end to end into closed loops, each with the
/// objects it took; the objects of chains that do not close are returned
/// apart.
fn chain(mut pool: Vec<Open>, within: f64) -> (Vec<(Vec<Handle>, RegionLoop)>, Vec<Handle>) {
    let mut loops = Vec::new();
    let mut open = Vec::new();
    pool.reverse();
    while let Some(first) = pool.pop() {
        let start = first.start;
        let mut end = first.end;
        let mut handles = vec![first.handle];
        let mut edges = first.edges;
        let mut closed = dist(start, end) <= within;
        while !closed {
            let next = pool
                .iter()
                .position(|o| dist(o.start, end) <= within || dist(o.end, end) <= within);
            let Some(i) = next else {
                break;
            };
            let mut o = pool.remove(i);
            if dist(o.start, end) > within {
                o.reverse();
            }
            end = o.end;
            handles.push(o.handle);
            edges.extend(o.edges);
            closed = dist(start, end) <= within;
        }
        match counter_clockwise(RegionLoop { edges }).filter(|_| closed) {
            Some(l) => loops.push((handles, l)),
            None => open.extend(handles),
        }
    }
    (loops, open)
}

// --- Region and Boundary ------------------------------------------------------------

/// What Region made: the regions, the objects it erased and how many of
/// the selected objects form no closed loop.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionsMade {
    pub regions: Vec<Handle>,
    pub erased: Vec<Handle>,
    pub not_closed: usize,
}

/// Region: each closed object and each closed chain of open objects among
/// `handles` becomes a region with the current layer and properties; the
/// objects used are erased. Refused when nothing closes.
pub fn make_regions(
    d: &mut Drafting,
    space: &SpaceId,
    handles: &[Handle],
) -> Result<RegionsMade, String> {
    let store = d.space(space).ok_or_else(|| NO_SPACE.to_string())?;
    let mut loops: Vec<(Vec<Handle>, RegionLoop)> = Vec::new();
    let mut pool = Vec::new();
    let mut not_closed = 0;
    let mut seen = std::collections::HashSet::new();
    for h in handles {
        if !seen.insert(*h) {
            continue;
        }
        let Some(e) = store.get(*h) else {
            continue;
        };
        if let Some(l) = closed_loop(&e.kind) {
            loops.push((vec![*h], l));
            continue;
        }
        match open_edges(&e.kind)
            .filter(|edges| !edges.is_empty())
            .and_then(|edges| {
                let start = edge_ends(edges.first()?)?.0;
                let end = edge_ends(edges.last()?)?.1;
                Some(Open {
                    handle: *h,
                    edges,
                    start,
                    end,
                })
            }) {
            Some(o) => pool.push(o),
            None => not_closed += 1,
        }
    }
    let size = store
        .bounds()
        .map_or(1.0, |b| b.size().max(b.min[0].abs()).max(b.min[1].abs()));
    let (chained, open) = chain(pool, 1e-9 * size.max(1.0));
    not_closed += open.len();
    loops.extend(chained);
    if loops.is_empty() {
        return Err(NO_LOOP.to_string());
    }
    let mut made = RegionsMade {
        not_closed,
        ..RegionsMade::default()
    };
    for (sources, l) in loops {
        let common = d.new_common();
        let h = d
            .add(space, common, EntityKind::Region(Region::of_loops(vec![l])))
            .ok_or_else(|| NO_SPACE.to_string())?;
        made.regions.push(h);
        made.erased.extend(sources);
    }
    let store = d.space_mut(space).ok_or_else(|| NO_SPACE.to_string())?;
    store.remove_many(&made.erased);
    Ok(made)
}

/// Boundary: the area around a point closed by curves, and with `islands`
/// the outermost islands in it, each loop made a closed polyline or a
/// region of its own with the current layer and properties. Refused in
/// words (as Hatch refuses it) for a point outside every closed area.
pub fn boundary_at(
    d: &mut Drafting,
    space: &SpaceId,
    at: P2,
    object: BoundaryObject,
    islands: bool,
) -> Result<Vec<Handle>, String> {
    let found = loops_at(
        d,
        space,
        at,
        if islands {
            Islands::Outer
        } else {
            Islands::Ignore
        },
    )?;
    let tolerance = ARC_TOLERANCE_MM / d.mm_per_unit(space);
    let mut made = Vec::new();
    for l in found
        .iter()
        .filter_map(loop_of_hatch)
        .filter_map(counter_clockwise)
    {
        let kind = match object {
            BoundaryObject::Polyline => EntityKind::Polyline(loop_polyline(&l, tolerance)),
            BoundaryObject::Region => EntityKind::Region(Region::of_loops(vec![l])),
        };
        let common = d.new_common();
        made.push(
            d.add(space, common, kind)
                .ok_or_else(|| NO_SPACE.to_string())?,
        );
    }
    if made.is_empty() {
        return Err(NOT_CLOSED.to_string());
    }
    Ok(made)
}

/// A loop as a closed polyline: lines as straight segments, arcs by their
/// bulges (a whole circle in two), elliptical and spline pieces as arcs no
/// farther than `tolerance` from them.
pub fn loop_polyline(l: &RegionLoop, tolerance: f64) -> Polyline {
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut push = |at: P2, bulge: f64| {
        vertices.push(Vertex {
            at,
            bulge,
            start_width: 0.0,
            end_width: 0.0,
        })
    };
    for e in &l.edges {
        match e {
            HatchEdge::Line { start, .. } => push(*start, 0.0),
            HatchEdge::Arc {
                center,
                radius,
                start_angle,
                end_angle,
                ccw,
            } => {
                let raw = if *ccw {
                    end_angle - start_angle
                } else {
                    start_angle - end_angle
                };
                let amount = if raw.abs() >= TAU - 1e-9 {
                    TAU
                } else {
                    raw.rem_euclid(TAU)
                };
                let sweep = if *ccw { amount } else { -amount };
                // A bulge holds less than a whole turn: pieces of at most
                // a half turn.
                let n = ((amount / PI) - 1e-9).ceil().max(1.0) as usize;
                for k in 0..n {
                    let a = start_angle + sweep * k as f64 / n as f64;
                    push(
                        add(*center, scale([a.cos(), a.sin()], *radius)),
                        bulge_of(sweep / n as f64),
                    );
                }
            }
            HatchEdge::Ellipse { .. } | HatchEdge::Spline { .. } => {
                let Some((c, forward)) = directed(e) else {
                    continue;
                };
                let (t0, t1) = c.domain();
                let mut params = c.sample_params(t0, t1);
                if !forward {
                    params.reverse();
                }
                let mut pieces = Vec::new();
                for w in params.windows(2) {
                    arcs_of(&c, w[0], w[1], tolerance, 0, &mut pieces);
                }
                for (at, bulge) in pieces {
                    push(at, bulge);
                }
            }
        }
    }
    Polyline {
        vertices,
        closed: true,
        width: 0.0,
        linetype_gen: false,
        curve: None,
    }
}

/// The bulge of the arc from `p` through `m` to `q` (0 when they lie on a
/// line) and how far a point lies from that arc.
fn arc_through(p: P2, m: P2, q: P2) -> (f64, Option<(P2, f64)>) {
    let turn = cross(sub(m, p), sub(q, m));
    let (pm, mq) = (sub(m, p), sub(q, m));
    let scale_len = norm(pm).max(norm(mq)).max(f64::MIN_POSITIVE);
    if turn.abs() <= 1e-12 * scale_len * scale_len {
        return (0.0, None);
    }
    // The circle's center: where the two chords' bisectors meet.
    let (b1, b2) = (scale(add(p, m), 0.5), scale(add(m, q), 0.5));
    let (n1, n2) = ([-pm[1], pm[0]], [-mq[1], mq[0]]);
    let denominator = cross(n1, n2);
    if denominator.abs() <= f64::MIN_POSITIVE {
        return (0.0, None);
    }
    let s = cross(sub(b2, b1), n2) / denominator;
    let center = add(b1, scale(n1, s));
    let radius = dist(center, p);
    let angle = |x: P2| (x[1] - center[1]).atan2(x[0] - center[0]);
    let (a0, a1) = (angle(p), angle(q));
    let sweep = if turn > 0.0 {
        (a1 - a0).rem_euclid(TAU)
    } else {
        -(a0 - a1).rem_euclid(TAU)
    };
    (bulge_of(sweep), Some((center, radius)))
}

/// A curve piece from `u0` to `u1` as arcs (each its start and bulge),
/// halved until every arc lies within `tolerance` of it.
fn arcs_of(c: &Curve2, u0: f64, u1: f64, tolerance: f64, depth: u32, out: &mut Vec<(P2, f64)>) {
    let (p, m, q) = (c.point(u0), c.point((u0 + u1) / 2.0), c.point(u1));
    let (bulge, circle) = arc_through(p, m, q);
    let off = |x: P2| match circle {
        Some((center, radius)) => (dist(center, x) - radius).abs(),
        None => {
            let d = sub(q, p);
            let len = norm(d);
            if len <= f64::MIN_POSITIVE {
                dist(x, p)
            } else {
                cross(d, sub(x, p)).abs() / len
            }
        }
    };
    let fits = depth >= 16
        || [0.125, 0.25, 0.375, 0.625, 0.75, 0.875]
            .iter()
            .all(|f| off(c.point(u0 + (u1 - u0) * f)) <= tolerance);
    if fits {
        out.push((p, bulge));
        return;
    }
    let half = (u0 + u1) / 2.0;
    arcs_of(c, u0, half, tolerance, depth + 1, out);
    arcs_of(c, half, u1, tolerance, depth + 1, out);
}

// --- The booleans -------------------------------------------------------------------

/// Whether the result lies at a place inside the given regions (the kept
/// ones first).
fn kept(op: RegionOp, keep: usize, inside: &[bool]) -> bool {
    let (kept, taken) = inside.split_at(keep.min(inside.len()));
    match op {
        RegionOp::Union => inside.iter().any(|i| *i),
        RegionOp::Intersect => !inside.is_empty() && inside.iter().all(|i| *i),
        RegionOp::Subtract => kept.iter().any(|i| *i) && !taken.iter().any(|i| *i),
    }
}

/// A stretch of a graph's curve a result loop runs along.
#[derive(Clone, Copy, Debug)]
struct Run {
    source: usize,
    t0: f64,
    t1: f64,
    forward: bool,
}

impl Run {
    /// The run followed by `next` as one, when they go on along one curve.
    fn joined(&self, next: &Run, curves: &[(Handle, Curve2)]) -> Option<Run> {
        if self.source != next.source || self.forward != next.forward {
            return None;
        }
        let c = &curves[self.source].1;
        let period = if c.is_periodic() { TAU } else { 0.0 };
        let meets = |a: f64, b: f64| {
            let d = a - b;
            d.abs() <= 1e-12 * (1.0 + a.abs())
                || (period > 0.0 && ((d.abs() - period).abs() <= 1e-9))
        };
        if self.forward && meets(self.t1, next.t0) {
            let t1 = if next.t1 < self.t1 {
                next.t1 + period
            } else {
                next.t1
            };
            Some(Run { t1, ..*self })
        } else if !self.forward && meets(self.t0, next.t1) {
            let t0 = if next.t0 > self.t0 {
                next.t0 - period
            } else {
                next.t0
            };
            Some(Run { t0, ..*self })
        } else {
            None
        }
    }
}

/// The loops of a boolean of regions: `keep` and, for Subtract, `take`
/// (Union and Intersect take `keep` alone). Refused in words when the
/// result is empty or a region's body was not read.
pub fn combine(
    op: RegionOp,
    keep: &[&Region],
    take: &[&Region],
) -> Result<Vec<RegionLoop>, String> {
    let all: Vec<&Region> = keep.iter().chain(take.iter()).copied().collect();
    if all.iter().any(|r| r.loops.is_empty()) {
        return Err(UNREAD.to_string());
    }
    let mut curves: Vec<(Handle, Curve2)> = Vec::new();
    for (i, r) in all.iter().enumerate() {
        for l in &r.loops {
            for e in &l.edges {
                if let Some((c, _)) = directed(e) {
                    curves.push((Handle(i as u64), c));
                }
            }
        }
    }
    let size = curves
        .iter()
        .flat_map(|(_, c)| {
            let (a, b) = c.bounds();
            [a[0], a[1], b[0], b[1]]
        })
        .filter(|v| v.is_finite())
        .fold(1.0f64, |m, v| m.max(v.abs()));
    let within = 1e-7 * size;
    let shapes: Vec<Shape> = all.iter().map(|r| Shape::of(r)).collect();
    let graph = Graph::new(&curves);
    let n = graph.pieces.len();
    // Whether the result lies on the left of each half piece.
    let mut left = vec![false; 2 * n];
    for (k, p) in graph.pieces.iter().enumerate() {
        if !p.alive {
            continue;
        }
        let c = &graph.curves[p.source].1;
        let [middle, direction, _] = c.eval((p.t0 + p.t1) / 2.0);
        let mut forward = Vec::with_capacity(shapes.len());
        let mut back = Vec::with_capacity(shapes.len());
        for s in &shapes {
            match s.along(middle, direction, within) {
                Some(same) => {
                    forward.push(same);
                    back.push(!same);
                }
                None => {
                    let inside = s.contains(middle);
                    forward.push(inside);
                    back.push(inside);
                }
            }
        }
        left[2 * k] = kept(op, keep.len(), &forward);
        left[2 * k + 1] = kept(op, keep.len(), &back);
    }
    let edge = |h: usize| graph.pieces[h / 2].alive && left[h] && !left[h ^ 1];
    let mut used = vec![false; 2 * n];
    let mut loops = Vec::new();
    for first in 0..2 * n {
        if used[first] || !edge(first) {
            continue;
        }
        let mut halves = Vec::new();
        let mut h = first;
        let mut closed = false;
        for _ in 0..=2 * n {
            used[h] = true;
            halves.push(h);
            // Around the end of `h`, past the pieces with the result on
            // both sides, to the next with it on one side only.
            let mut g = graph.next(h);
            let mut turns = 0;
            while !edge(g) && turns <= 2 * n {
                g = graph.next(g ^ 1);
                turns += 1;
            }
            if g == first {
                closed = true;
                break;
            }
            if used[g] || !edge(g) {
                break;
            }
            h = g;
        }
        if !closed {
            continue;
        }
        let mut runs: Vec<Run> = Vec::new();
        for h in halves {
            let p = &graph.pieces[h / 2];
            let run = Run {
                source: p.source,
                t0: p.t0,
                t1: p.t1,
                forward: h & 1 == 0,
            };
            if let Some(last) = runs.last_mut()
                && let Some(joined) = last.joined(&run, &curves)
            {
                *last = joined;
            } else {
                runs.push(run);
            }
        }
        if runs.len() > 1
            && let (Some(last), Some(first)) = (runs.last(), runs.first())
            && let Some(joined) = last.joined(first, &curves)
        {
            runs[0] = joined;
            runs.pop();
        }
        let edges: Vec<HatchEdge> = runs
            .iter()
            .filter_map(|r| edge_of(&curves[r.source].1, r.t0, r.t1, r.forward))
            .collect();
        let l = RegionLoop { edges };
        if loop_area(&l).abs() > 1e-300 {
            loops.push(l);
        }
    }
    if !loops.iter().any(|l| loop_area(l) > 0.0) {
        return Err(op.empty().to_string());
    }
    Ok(loops)
}

/// A boolean of regions in a space: the result goes into the first region
/// kept (its handle, properties and place in the draw order), the others
/// are erased. Union and Intersect take two regions or more in `keep`;
/// Subtract takes the regions to subtract from in `keep` and those to
/// take away in `take`. Refused in words, nothing changed, for another
/// entity, a region whose body was not read and an empty result.
pub fn region_boolean(
    d: &mut Drafting,
    space: &SpaceId,
    op: RegionOp,
    keep: &[Handle],
    take: &[Handle],
) -> Result<Handle, String> {
    let mut keep_handles: Vec<Handle> = Vec::new();
    for h in keep {
        if !keep_handles.contains(h) {
            keep_handles.push(*h);
        }
    }
    let mut take_handles: Vec<Handle> = Vec::new();
    for h in take {
        if !keep_handles.contains(h) && !take_handles.contains(h) {
            take_handles.push(*h);
        }
    }
    match op {
        RegionOp::Union | RegionOp::Intersect => {
            keep_handles.append(&mut take_handles);
            if keep_handles.len() < 2 {
                return Err(format!("{} needs two regions or more.", op.name()));
            }
        }
        RegionOp::Subtract => {
            if keep_handles.is_empty() {
                return Err("Select the regions to subtract from.".to_string());
            }
            if take_handles.is_empty() {
                return Err("Select the regions to subtract.".to_string());
            }
        }
    }
    let store = d.space(space).ok_or_else(|| NO_SPACE.to_string())?;
    let region = |h: &Handle| -> Result<Region, String> {
        match store.get(*h).map(|e| &e.kind) {
            Some(EntityKind::Region(r)) => Ok(r.clone()),
            Some(_) => Err(format!("{ONLY_REGIONS}.")),
            None => Err("A region selected is not in this space.".to_string()),
        }
    };
    let kept_regions = keep_handles
        .iter()
        .map(region)
        .collect::<Result<Vec<Region>, String>>()?;
    let taken_regions = take_handles
        .iter()
        .map(region)
        .collect::<Result<Vec<Region>, String>>()?;
    let kept_refs: Vec<&Region> = kept_regions.iter().collect();
    let taken_refs: Vec<&Region> = taken_regions.iter().collect();
    let loops = combine(op, &kept_refs, &taken_refs)?;
    let target = keep_handles[0];
    let mut e = (**store
        .get(target)
        .ok_or_else(|| "A region selected is not in this space.".to_string())?)
    .clone();
    e.kind = EntityKind::Region(Region::of_loops(loops));
    d.place(&mut e);
    let store = d.space_mut(space).ok_or_else(|| NO_SPACE.to_string())?;
    store.replace(e);
    let gone: Vec<Handle> = keep_handles[1..]
        .iter()
        .chain(take_handles.iter())
        .copied()
        .collect();
    store.remove_many(&gone);
    Ok(target)
}

/// The curves a region is exploded into: each loop's edges as lines,
/// arcs, circles, elliptical arcs and splines.
pub fn exploded_curves(r: &Region) -> Vec<Curve2> {
    r.curves()
}
