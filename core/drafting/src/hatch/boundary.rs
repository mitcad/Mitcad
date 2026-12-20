// SPDX-License-Identifier: MIT
//! A hatch's boundary loops (mitcad#4746), found on geom2d's curves: around
//! a point picked inside an area ([`loops_at`]), with the islands in it, or
//! from selected objects ([`loops_of`]).
//!
//! The curves of the entities (lines, arcs, circles, polylines, ellipses,
//! splines, construction lines within the search) are cut where they meet
//! ([`mitcad_geom2d::intersect`]) into pieces between points; pieces with
//! a loose end are dropped, and the faces of what is left are traced, each
//! with its area on its left (bounded faces counter-clockwise, the outside
//! of each connected group of curves clockwise). The boundary around a
//! point is the smallest bounded face holding it; its islands are the
//! outsides of the groups of curves within it: all of them (normal island
//! detection, nested islands alternating), those not within another
//! (outer), or none (ignore).
//!
//! A point's search looks at the entities near it first, in a square
//! grown four times over until the face found lies in it (an entity
//! outside the square cannot cut a face inside it), never walking every
//! entity of a big drawing.
//!
//! A loop's edges are the pieces as lines, arcs, elliptical arcs and
//! splines, each with the entities it came from ([`HatchLoop::sources`]),
//! which an associative hatch follows ([`super::follow`]).

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mitcad_geom2d::geometry::{
    Curve2, Nurbs, P2, add, dist, polygon_area, polygon_contains, scale,
};
use mitcad_geom2d::intersect::intersections;

use crate::entity::{Boundary, Entity, HatchEdge, HatchLoop};
use crate::handle::Handle;
use crate::outline::Outline;
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};
use crate::store::Store;
use crate::tables::Tables;

/// DXF 92: an external loop.
pub const LOOP_EXTERNAL: u32 = 1;
/// DXF 92: a loop found from a picked point.
pub const LOOP_DERIVED: u32 = 4;
/// DXF 92: an outermost loop.
pub const LOOP_OUTERMOST: u32 = 16;

/// The most entities a point's search looks at.
pub const MAX_CANDIDATES: usize = 5000;

/// Why a point gives no boundary.
pub const NOT_CLOSED: &str = "The point is not inside an area closed by lines, arcs, circles, \
     polylines, ellipses or splines.";
/// Why a point's search stops.
pub const TOO_MANY: &str = "Too many objects lie around the point to find its boundary: \
     select the objects that bound the area instead.";
/// Why selected objects give no boundary.
pub const NOTHING_CLOSED: &str = "The selected objects close no area.";
/// Why a space has no boundary.
pub const NO_SPACE: &str = "The drawing has no such space.";

/// Which islands a hatch takes inside its outer boundary (DXF 75).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Islands {
    /// Every island, nested ones alternating (DXF 75 = 0).
    #[default]
    Normal,
    /// Only the outermost islands (1).
    Outer,
    /// None: the whole area (2).
    Ignore,
}

impl Islands {
    /// Its DXF 75 value.
    pub fn style(self) -> u8 {
        match self {
            Islands::Normal => 0,
            Islands::Outer => 1,
            Islands::Ignore => 2,
        }
    }

    pub fn of_style(style: u8) -> Islands {
        match style {
            1 => Islands::Outer,
            2 => Islands::Ignore,
            _ => Islands::Normal,
        }
    }
}

/// The loops of a hatch around a point of a space: the smallest area
/// closed by curves that holds it, with its islands.
pub fn loops_at(
    drafting: &Drafting,
    space: &SpaceId,
    at: P2,
    islands: Islands,
) -> Result<Vec<HatchLoop>, String> {
    let store = drafting.space(space).ok_or_else(|| NO_SPACE.to_string())?;
    let Some(all) = store.bounds() else {
        return Err(NOT_CLOSED.to_string());
    };
    let whole = all.union(&Rect::around(at, 0.0));
    let mut radius = (whole.size() / 64.0).max(1e-6);
    loop {
        let rect = Rect::around(at, radius);
        let covers = rect.contains_rect(&whole);
        let handles = store.crossing(&rect);
        if handles.len() > MAX_CANDIDATES {
            return Err(TOO_MANY.to_string());
        }
        let clip = rect.inflate(rect.size());
        let curves = gather(store, &drafting.tables, &handles, &clip, true);
        let graph = Graph::new(&curves);
        let faces = graph.faces();
        if let Some(found) = smallest_around(&faces, at) {
            let fits = covers
                || Rect::of_points(faces[found].ring.iter().copied())
                    .is_some_and(|b| rect.contains_rect(&b));
            if fits {
                return Ok(graph.loops_around(&faces, found, islands));
            }
        }
        if covers {
            return Err(NOT_CLOSED.to_string());
        }
        radius *= 4.0;
    }
}

/// The loops of a hatch of selected objects: the outside of each group of
/// curves that closes an area, those within another as islands.
pub fn loops_of(
    drafting: &Drafting,
    space: &SpaceId,
    handles: &[Handle],
    islands: Islands,
) -> Result<Vec<HatchLoop>, String> {
    let store = drafting.space(space).ok_or_else(|| NO_SPACE.to_string())?;
    let clip = store
        .bounds()
        .map(|b| b.inflate(b.size().max(1.0)))
        .unwrap_or_else(|| Rect::around([0.0, 0.0], 1.0));
    let curves = gather(store, &drafting.tables, handles, &clip, false);
    let graph = Graph::new(&curves);
    let faces = graph.faces();
    let outsides: Vec<&Face> = faces.iter().filter(|f| f.area < 0.0).collect();
    if outsides.is_empty() {
        return Err(NOTHING_CLOSED.to_string());
    }
    let depth = |f: &Face| {
        let p = f.ring[0];
        outsides
            .iter()
            .filter(|g| !std::ptr::eq(**g, f) && polygon_contains(&g.ring, p))
            .count()
    };
    let mut out = Vec::new();
    for f in &outsides {
        let d = depth(f);
        let taken = match islands {
            Islands::Normal => true,
            Islands::Outer => d <= 1,
            Islands::Ignore => d == 0,
        };
        if !taken {
            continue;
        }
        let (edges, sources) = graph.edges(f);
        out.push(HatchLoop {
            flags: if d == 0 {
                LOOP_EXTERNAL | LOOP_OUTERMOST
            } else {
                0
            },
            boundary: Boundary::Edges { edges },
            sources,
        });
    }
    Ok(out)
}

/// The curves an entity bounds an area with: lines, arcs, circles,
/// polylines, ellipses and splines; a construction line's or a ray's piece
/// within `clip`. None of texts, hatches, points and block references;
/// with `shown_only`, none of an entity hidden or on a layer turned off
/// or frozen.
pub fn entity_curves(
    entity: &Entity,
    tables: &Tables,
    clip: &Rect,
    shown_only: bool,
) -> Vec<Curve2> {
    if shown_only {
        let hidden_layer = tables
            .layers
            .get(entity.common.layer)
            .is_some_and(|l| l.off || l.frozen);
        if !entity.common.visible || hidden_layer {
            return Vec::new();
        }
    }
    match entity.outline() {
        Outline::Curves { curves, .. } => curves,
        Outline::Infinite {
            base,
            direction,
            ray,
        } => clip_line(base, direction, ray, clip).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// The curves of entities by handle, each with its entity's handle.
pub(crate) fn gather(
    store: &Store<Entity>,
    tables: &Tables,
    handles: &[Handle],
    clip: &Rect,
    shown_only: bool,
) -> Vec<(Handle, Curve2)> {
    let mut out = Vec::new();
    for h in handles {
        if let Some(e) = store.get(*h) {
            for c in entity_curves(e, tables, clip, shown_only) {
                out.push((*h, c));
            }
        }
    }
    out
}

/// A line's (or a ray's) piece within a rectangle.
fn clip_line(base: P2, direction: P2, ray: bool, r: &Rect) -> Option<Curve2> {
    let mut lo = if ray { 0.0 } else { f64::NEG_INFINITY };
    let mut hi = f64::INFINITY;
    for (b, d, min, max) in [
        (base[0], direction[0], r.min[0], r.max[0]),
        (base[1], direction[1], r.min[1], r.max[1]),
    ] {
        if d.abs() < 1e-300 {
            if b < min || b > max {
                return None;
            }
        } else {
            let (t0, t1) = ((min - b) / d, (max - b) / d);
            lo = lo.max(t0.min(t1));
            hi = hi.min(t0.max(t1));
        }
    }
    (lo.is_finite() && hi.is_finite() && lo < hi).then(|| Curve2::Line {
        a: add(base, scale(direction, lo)),
        b: add(base, scale(direction, hi)),
    })
}

/// The face holding a point with the smallest area, of those with an area
/// on the left (bounded).
pub(crate) fn smallest_around(faces: &[Face], at: P2) -> Option<usize> {
    faces
        .iter()
        .enumerate()
        .filter(|(_, f)| f.area > 0.0 && polygon_contains(&f.ring, at))
        .min_by(|a, b| a.1.area.total_cmp(&b.1.area))
        .map(|(i, _)| i)
}

/// A piece of a curve between two parameters, from one point of the
/// graph to another.
pub(crate) struct Piece {
    /// Its curve, by place in the graph's curves.
    pub(crate) source: usize,
    pub(crate) t0: f64,
    pub(crate) t1: f64,
    pub(crate) from: usize,
    pub(crate) to: usize,
    pub(crate) alive: bool,
}

/// A face of the graph: its half pieces in turn (piece `h / 2`, forward
/// when `h` is even), the points along it, its signed area (positive
/// counter-clockwise: a bounded face) and its group of connected curves.
pub(crate) struct Face {
    pub halves: Vec<usize>,
    pub ring: Vec<P2>,
    pub area: f64,
    pub component: usize,
}

/// The curves cut where they meet, as a graph of pieces between points.
pub(crate) struct Graph<'a> {
    pub(crate) curves: &'a [(Handle, Curve2)],
    /// Its pieces; half piece `h` is piece `h / 2`, forward along its
    /// curve when `h` is even (the region booleans walk them,
    /// [`crate::region`]).
    pub(crate) pieces: Vec<Piece>,
    points: Vec<P2>,
    /// Each point's half pieces leaving it, counter-clockwise.
    around: Vec<Vec<usize>>,
    /// Each half piece's place in its point's list.
    slot: Vec<usize>,
}

/// Points within a tolerance are one.
struct Grid {
    cell: f64,
    tol: f64,
    cells: HashMap<(i64, i64), Vec<usize>>,
}

impl Grid {
    fn vertex(&mut self, p: P2, points: &mut Vec<P2>) -> usize {
        let cell = self.cell;
        let key = |x: f64| (x / cell).floor() as i64;
        let (cx, cy) = (key(p[0]), key(p[1]));
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(list) = self.cells.get(&(cx + dx, cy + dy)) {
                    for &v in list {
                        if dist(points[v], p) <= self.tol {
                            return v;
                        }
                    }
                }
            }
        }
        let v = points.len();
        points.push(p);
        self.cells.entry((cx, cy)).or_default().push(v);
        v
    }
}

/// How near points are one: a billionth of the coordinates' size.
fn tolerance(curves: &[(Handle, Curve2)]) -> f64 {
    let mut size = 0.0f64;
    for (_, c) in curves {
        let (a, b) = c.bounds();
        for v in [a[0], a[1], b[0], b[1]] {
            if v.is_finite() {
                size = size.max(v.abs());
            }
        }
    }
    (size * 1e-9).max(1e-9)
}

impl<'a> Graph<'a> {
    pub(crate) fn new(curves: &'a [(Handle, Curve2)]) -> Graph<'a> {
        let tol = tolerance(curves);
        let vtol = 10.0 * tol;
        let bounds: Vec<Rect> = curves
            .iter()
            .map(|(_, c)| {
                let (a, b) = c.bounds();
                Rect::new(a, b).inflate(vtol)
            })
            .collect();
        // Where each curve meets the others, swept along x.
        let mut params: Vec<Vec<f64>> = vec![Vec::new(); curves.len()];
        let mut order: Vec<usize> = (0..curves.len()).collect();
        order.sort_by(|a, b| bounds[*a].min[0].total_cmp(&bounds[*b].min[0]));
        for (k, &i) in order.iter().enumerate() {
            for &j in &order[k + 1..] {
                if bounds[j].min[0] > bounds[i].max[0] {
                    break;
                }
                if !bounds[i].intersects(&bounds[j]) {
                    continue;
                }
                for hit in intersections(&curves[i].1, &curves[j].1, tol) {
                    params[i].push(hit.ta);
                    params[j].push(hit.tb);
                }
            }
        }
        let mut grid = Grid {
            cell: 4.0 * vtol,
            tol: vtol,
            cells: HashMap::new(),
        };
        let mut points: Vec<P2> = Vec::new();
        let mut pieces: Vec<Piece> = Vec::new();
        for (i, (_, c)) in curves.iter().enumerate() {
            let (lo, hi) = c.domain();
            let periodic = c.is_periodic();
            let mut ts: Vec<f64> = params[i]
                .iter()
                .filter(|t| t.is_finite())
                .map(|t| {
                    if periodic {
                        c.wrap(*t)
                    } else {
                        t.clamp(lo, hi)
                    }
                })
                .collect();
            if !periodic {
                ts.push(lo);
                ts.push(hi);
            }
            ts.sort_by(f64::total_cmp);
            // Parameters next to each other are one; an end wins.
            let span = (hi - lo).abs().max(f64::MIN_POSITIVE);
            let mut kept: Vec<f64> = Vec::new();
            for t in ts {
                match kept.last_mut() {
                    Some(k) if t - *k <= span * 1e-9 => {
                        if !periodic && t == hi {
                            *k = hi;
                        }
                    }
                    _ => kept.push(t),
                }
            }
            let spans: Vec<(f64, f64)> = if periodic {
                let n = kept.len();
                if n == 0 {
                    vec![(lo, hi)]
                } else {
                    (0..n)
                        .map(|k| {
                            let end = if k + 1 < n {
                                kept[k + 1]
                            } else {
                                kept[0] + TAU
                            };
                            (kept[k], end)
                        })
                        .collect()
                }
            } else {
                kept.windows(2).map(|w| (w[0], w[1])).collect()
            };
            for (t0, t1) in spans {
                let (a, b, m) = (c.point(t0), c.point(t1), c.point((t0 + t1) / 2.0));
                if dist(a, b) <= vtol && dist(a, m) <= vtol {
                    continue;
                }
                let from = grid.vertex(a, &mut points);
                let to = grid.vertex(b, &mut points);
                pieces.push(Piece {
                    source: i,
                    t0,
                    t1,
                    from,
                    to,
                    alive: true,
                });
            }
        }
        // Pieces lying on each other (overlapping curves) are one.
        let mut seen: HashMap<(usize, usize), Vec<P2>> = HashMap::new();
        for p in &mut pieces {
            let key = (p.from.min(p.to), p.from.max(p.to));
            let mid = curves[p.source].1.point((p.t0 + p.t1) / 2.0);
            let list = seen.entry(key).or_default();
            if list.iter().any(|q| dist(*q, mid) <= vtol) {
                p.alive = false;
            } else {
                list.push(mid);
            }
        }
        // Pieces with a loose end bound nothing: dropped, and those they
        // leave loose after them.
        let mut degree = vec![0usize; points.len()];
        let mut at: Vec<Vec<usize>> = vec![Vec::new(); points.len()];
        for (k, p) in pieces.iter().enumerate() {
            if p.alive {
                degree[p.from] += 1;
                degree[p.to] += 1;
                at[p.from].push(k);
                if p.to != p.from {
                    at[p.to].push(k);
                }
            }
        }
        let mut stack: Vec<usize> = (0..points.len()).filter(|v| degree[*v] == 1).collect();
        while let Some(v) = stack.pop() {
            if degree[v] != 1 {
                continue;
            }
            let Some(k) = at[v].iter().copied().find(|k| pieces[*k].alive) else {
                continue;
            };
            pieces[k].alive = false;
            let (a, b) = (pieces[k].from, pieces[k].to);
            degree[a] -= 1;
            degree[b] -= 1;
            let other = if a == v { b } else { a };
            if degree[other] == 1 {
                stack.push(other);
            }
        }
        // The half pieces leaving each point, counter-clockwise.
        let mut around: Vec<Vec<(f64, usize)>> = vec![Vec::new(); points.len()];
        for (k, p) in pieces.iter().enumerate() {
            if !p.alive {
                continue;
            }
            let c = &curves[p.source].1;
            around[p.from].push((leaving(c, p.t0, p.t1, true), 2 * k));
            around[p.to].push((leaving(c, p.t0, p.t1, false), 2 * k + 1));
        }
        let mut slot = vec![0usize; 2 * pieces.len()];
        let around: Vec<Vec<usize>> = around
            .into_iter()
            .map(|mut list| {
                list.sort_by(|a, b| a.0.total_cmp(&b.0));
                list.into_iter().map(|(_, h)| h).collect::<Vec<usize>>()
            })
            .collect();
        for list in &around {
            for (i, h) in list.iter().enumerate() {
                slot[*h] = i;
            }
        }
        Graph {
            curves,
            pieces,
            points,
            around,
            slot,
        }
    }

    fn half_from(&self, h: usize) -> usize {
        let p = &self.pieces[h / 2];
        if h & 1 == 0 { p.from } else { p.to }
    }

    fn half_to(&self, h: usize) -> usize {
        let p = &self.pieces[h / 2];
        if h & 1 == 0 { p.to } else { p.from }
    }

    /// The half piece after `h` along its face: at its end, the next
    /// leaving clockwise after the way back.
    pub(crate) fn next(&self, h: usize) -> usize {
        let list = &self.around[self.half_to(h)];
        let i = self.slot[h ^ 1];
        list[(i + list.len() - 1) % list.len()]
    }

    /// The points along a half piece.
    fn samples(&self, h: usize) -> Vec<P2> {
        let p = &self.pieces[h / 2];
        let mut out = self.curves[p.source].1.sample(p.t0, p.t1);
        if h & 1 == 1 {
            out.reverse();
        }
        out
    }

    /// Each point's group of connected pieces.
    fn components(&self) -> Vec<usize> {
        let mut parent: Vec<usize> = (0..self.points.len()).collect();
        fn root(parent: &mut [usize], mut v: usize) -> usize {
            while parent[v] != v {
                parent[v] = parent[parent[v]];
                v = parent[v];
            }
            v
        }
        for p in self.pieces.iter().filter(|p| p.alive) {
            let (a, b) = (root(&mut parent, p.from), root(&mut parent, p.to));
            if a != b {
                parent[a] = b;
            }
        }
        (0..self.points.len())
            .map(|v| root(&mut parent, v))
            .collect()
    }

    /// The faces: bounded ones counter-clockwise (positive area), each
    /// group's outside clockwise (negative).
    pub(crate) fn faces(&self) -> Vec<Face> {
        let n = 2 * self.pieces.len();
        let component = self.components();
        let mut seen = vec![false; n];
        let mut out = Vec::new();
        for start in 0..n {
            if seen[start] || !self.pieces[start / 2].alive {
                continue;
            }
            let mut halves = Vec::new();
            let mut h = start;
            let mut closed = false;
            loop {
                seen[h] = true;
                halves.push(h);
                h = self.next(h);
                if h == start {
                    closed = true;
                    break;
                }
                if seen[h] {
                    break;
                }
            }
            if !closed {
                continue;
            }
            let mut ring: Vec<P2> = Vec::new();
            for &h in &halves {
                for p in self.samples(h) {
                    if ring.last() != Some(&p) {
                        ring.push(p);
                    }
                }
            }
            if ring.len() > 1 && ring.first() == ring.last() {
                ring.pop();
            }
            if ring.len() < 3 {
                continue;
            }
            let area = polygon_area(&ring);
            if area == 0.0 || !area.is_finite() {
                continue;
            }
            out.push(Face {
                component: component[self.half_from(halves[0])],
                halves,
                ring,
                area,
            });
        }
        out
    }

    /// A face's edges and the entities they came from.
    pub(crate) fn edges(&self, face: &Face) -> (Vec<HatchEdge>, Vec<Handle>) {
        let mut edges = Vec::with_capacity(face.halves.len());
        let mut sources: Vec<Handle> = Vec::new();
        for &h in &face.halves {
            let p = &self.pieces[h / 2];
            let (handle, curve) = &self.curves[p.source];
            if let Some(e) = edge_of(curve, p.t0, p.t1, h & 1 == 0) {
                edges.push(e);
            }
            if !sources.contains(handle) {
                sources.push(*handle);
            }
        }
        (edges, sources)
    }

    /// The loops of a hatch in a bounded face: the face, and the outsides
    /// of the groups of curves within it as islands.
    fn loops_around(&self, faces: &[Face], found: usize, islands: Islands) -> Vec<HatchLoop> {
        let outer = &faces[found];
        let (edges, sources) = self.edges(outer);
        let mut out = vec![HatchLoop {
            flags: LOOP_EXTERNAL | LOOP_DERIVED | LOOP_OUTERMOST,
            boundary: Boundary::Edges { edges },
            sources,
        }];
        if islands == Islands::Ignore {
            return out;
        }
        let inner: Vec<&Face> = faces
            .iter()
            .filter(|f| {
                f.area < 0.0
                    && f.component != outer.component
                    && polygon_contains(&outer.ring, f.ring[0])
            })
            .collect();
        for f in &inner {
            let nested = inner
                .iter()
                .any(|g| !std::ptr::eq(*g, *f) && polygon_contains(&g.ring, f.ring[0]));
            if islands == Islands::Outer && nested {
                continue;
            }
            let (edges, sources) = self.edges(f);
            out.push(HatchLoop {
                flags: if nested {
                    LOOP_DERIVED
                } else {
                    LOOP_DERIVED | LOOP_OUTERMOST
                },
                boundary: Boundary::Edges { edges },
                sources,
            });
        }
        out
    }
}

/// The direction a half piece leaves its point in, as an angle: its
/// tangent's, a millionth turned towards where it bends, so that curves
/// leaving along one tangent (a line touching a circle) are told apart.
fn leaving(c: &Curve2, t0: f64, t1: f64, forward: bool) -> f64 {
    let (t, toward, sign) = if forward {
        (t0, t0 + (t1 - t0) * 1e-3, 1.0)
    } else {
        (t1, t1 - (t1 - t0) * 1e-3, -1.0)
    };
    let from = c.point(t);
    let q = c.point(toward);
    let secant = (q[1] - from[1]).atan2(q[0] - from[0]);
    let d = c.eval(t)[1];
    if d[0].hypot(d[1]) <= 1e-300 {
        return secant;
    }
    let tangent = (sign * d[1]).atan2(sign * d[0]);
    let mut turn = secant - tangent;
    if turn > PI {
        turn -= TAU;
    } else if turn < -PI {
        turn += TAU;
    }
    tangent + 1e-6 * turn
}

/// A piece of a curve as a hatch edge, running from `t0` to `t1`
/// (`forward`) or back; None for a spline's piece of no extent.
pub(crate) fn edge_of(c: &Curve2, t0: f64, t1: f64, forward: bool) -> Option<HatchEdge> {
    Some(match c {
        Curve2::Line { .. } => {
            let (a, b) = (c.point(t0), c.point(t1));
            if forward {
                HatchEdge::Line { start: a, end: b }
            } else {
                HatchEdge::Line { start: b, end: a }
            }
        }
        Curve2::Circle { center, radius, .. } | Curve2::Arc { center, radius, .. } => {
            // A clockwise edge keeps its own start and end angles.
            let (start_angle, end_angle) = if forward { (t0, t1) } else { (t1, t0) };
            HatchEdge::Arc {
                center: *center,
                radius: *radius,
                start_angle,
                end_angle,
                ccw: forward,
            }
        }
        Curve2::Ellipse {
            center,
            major,
            minor,
            rotation,
        }
        | Curve2::EllipticalArc {
            center,
            major,
            minor,
            rotation,
            ..
        } => {
            if *major <= 0.0 || *minor <= 0.0 {
                return None;
            }
            let (s, c) = rotation.sin_cos();
            // DXF's major axis is the longer one: the second axis a quarter
            // turn on, its parameter a quarter turn back.
            let (major_axis, ratio, shift) = if major >= minor {
                ([major * c, major * s], minor / major, 0.0)
            } else {
                ([-minor * s, minor * c], major / minor, FRAC_PI_2)
            };
            let (a, b) = (t0 - shift, t1 - shift);
            let (start, end) = if forward { (a, b) } else { (b, a) };
            HatchEdge::Ellipse {
                center: *center,
                major_axis,
                ratio,
                start,
                end,
                ccw: forward,
            }
        }
        Curve2::Nurbs(n) => {
            let (lo, hi) = n.domain();
            let piece = if t0 <= lo && t1 >= hi {
                n.clone()
            } else {
                n.piece(t0, t1)?
            };
            let piece = if forward { piece } else { reversed(&piece) };
            HatchEdge::Spline {
                degree: u32::try_from(piece.degree).ok()?,
                knots: piece.knots,
                control: piece.control,
                weights: piece.weights,
            }
        }
    })
}

/// The same spline run the other way.
pub(crate) fn reversed(n: &Nurbs) -> Nurbs {
    let lo = n.knots.first().copied().unwrap_or(0.0);
    let hi = n.knots.last().copied().unwrap_or(0.0);
    Nurbs {
        degree: n.degree,
        control: n.control.iter().rev().copied().collect(),
        weights: n.weights.iter().rev().copied().collect(),
        knots: n.knots.iter().rev().map(|k| lo + hi - k).collect(),
    }
}
