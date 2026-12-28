// SPDX-License-Identifier: MIT
//! Drawing conventions applied to a view's projected lines (mitcad#1112),
//! all in Rust on what the kernel projected, so that they work alike on
//! the exact and the triangulated projections:
//!
//! - **Details smaller than the pen** ([`simplified`]): ISO 128-20 keeps
//!   parallel lines at least twice the visible line's width apart; closer
//!   lines merge into a blot. A fillet or chamfer whose size on the sheet
//!   is below that ([`detail_size`]) is drawn as a sharp corner: its arc
//!   (or the polyline or the short lines a triangulation made of it, or a
//!   chamfer's short line) is left out with the tangent edges that end at
//!   it and reach no farther (seen end on), and the edges on either side
//!   are extended to meet; tangent edges running on from it stay
//!   (mitcad#3344), drawn once where they lie that close to other tangent
//!   edges all along, and run on to the corner (mitcad#3454). Tangent edges
//!   that lie that close to other edges all along are left out, whole (all
//!   the pieces a projection made of one) and only by edges drawn before
//!   them (a hidden line never takes a seen tangent edge's place,
//!   mitcad#2976), and so is any edge shorter than its pen is wide (the
//!   round caps of the lines it joins cover the gap it leaves) unless it
//!   and the short edges it joins end to end are longer together.
//!   `compose::render` draws what is left, at the view's scale.
//! - **Coincident lines once** ([`simplified`], mitcad#2772): lines of a
//!   dashed pen (hidden lines, and the chain and phantom lines the drawing
//!   adds) that lie on one another within [`COINCIDENT`] on the sheet are
//!   drawn as one, so that their dash patterns, each from its own start,
//!   do not fill each other's gaps: overlapping or meeting straight ones
//!   as one line, arcs of one circle as one arc. Polylines and splines
//!   count as lines or arcs where they are straight or round, and other
//!   ones lying on one another within [`PATH_COINCIDENT`] are drawn once
//!   (mitcad#2780). By ISO 128's order for coinciding lines, a hidden
//!   line is left out where it lies on a visible one (mitcad#2780).
//! - **Threads by ISO 6410** ([`with_threads`]): a thread (one the
//!   `threads` query lists: modelled, or cosmetic, a hole or a shaft with a
//!   thread's designation and no flanks) is drawn by convention instead of
//!   its geometry. In a view across its axis: the crests (an external
//!   thread's major diameter, an internal one's minor) with the visible
//!   pen, the roots with the thin one, the thread's end with a visible
//!   line across the major diameter where no face ends it; looking along
//!   its axis: the crest circle, and the root circle as a thin three-quarter
//!   arc. The thread's own lines (crests, helices, flanks, the curves where
//!   the end chamfers cut them) are left out, and only those: what else of
//!   the threaded body its outline covers (a cross hole, a socket, a flat,
//!   a narrower bore below a tapped hole) stays (mitcad#1145). Each part takes the
//!   visibility of the lines it replaces along the axis, as the kernel's
//!   hidden-line removal gave it, so where a nut or a wall hides a thread
//!   its lines are hidden (dashed, or left out when the view shows no
//!   hidden edges). A pictorial view (at an angle to the axis) draws the
//!   thread on its cylinder the same way: ISO 6410 has no pictorial
//!   representation, and this is the simplified one ISO 128 allows there.
//!   A taper pipe thread's crest and root lines follow its taper. A thread
//!   whose face does not fit it (a bore of 36 tapped M40x3, whose crests
//!   lie at 36.75) has no lines to replace and is not drawn; the view's
//!   lines that show the misfit are noted ([`ThreadMiss`], mitcad#4628).

use std::collections::{HashMap, HashSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mitcad_model::datum::Vec3;
use mitcad_vec3::vec2::{self, cross as cross2, perp};
use mitcad_vec3::vec2::{add as add2, dot as dot2, norm as len2, scale as mul2, sub as sub2};
use mitcad_vec3::{add, cross, dot, norm, scale, sub, unit_div as unit};

use super::compose::edge_pen;
use super::sheet::{LineWidths, Pen};
use super::{P2, ViewCurve, ViewEdge, ViewEdgeKind, ViewProjection, ViewSpec, ViewSpline};

/// A fillet or chamfer smaller than this many visible pen widths on the
/// sheet is drawn as a sharp corner.
pub const DETAIL_PENS: f64 = 2.0;

/// The size on the sheet (mm) below which a fillet or chamfer is drawn as
/// a sharp corner: twice the visible pen's width, ISO 128-20's least
/// distance between parallel lines.
pub fn detail_size() -> f64 {
    detail_size_with(&LineWidths::ISO_128)
}

/// [`detail_size`] with a drawing's Line Widths (mitcad#4683): twice its
/// wide line.
pub fn detail_size_with(widths: &LineWidths) -> f64 {
    DETAIL_PENS * Pen::Thick.width_in(widths)
}

// --- Curves --------------------------------------------------------------

fn arc_point(center: P2, radius: f64, angle: f64) -> P2 {
    [
        center[0] + radius * angle.cos(),
        center[1] + radius * angle.sin(),
    ]
}

fn is_full(start: f64, end: f64) -> bool {
    end - start >= TAU - 1e-9
}

/// A curve's two ends; none for a closed one.
fn ends_of(curve: &ViewCurve) -> Option<[P2; 2]> {
    match curve {
        ViewCurve::Line(a, b) => Some([*a, *b]),
        ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        } => (!is_full(*start, *end)).then(|| {
            [
                arc_point(*center, *radius, *start),
                arc_point(*center, *radius, *end),
            ]
        }),
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
            let (first, last) = (*points.first()?, *points.last()?);
            (points.len() >= 2 && vec2::distance(first, last) > 1e-12).then_some([first, last])
        }
    }
}

/// Points along a curve, its ends among them.
fn points_of(curve: &ViewCurve) -> Vec<P2> {
    match curve {
        ViewCurve::Line(a, b) => vec![*a, *b],
        ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let steps = ((end - start).abs() / (PI / 16.0)).ceil().max(2.0) as usize;
            (0..=steps)
                .map(|k| {
                    arc_point(
                        *center,
                        *radius,
                        start + (end - start) * k as f64 / steps as f64,
                    )
                })
                .collect()
        }
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
            points.clone()
        }
    }
}

/// The diagonal of the box of some points.
fn extent(points: &[P2]) -> f64 {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in points {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    if lo[0] > hi[0] {
        return 0.0;
    }
    len2(sub2(hi, lo))
}

/// The longer side of the box of some points: the size a detail is measured
/// by, so that a quarter arc of radius r is as big as a chamfer of r (its
/// diagonal would be r·√2).
fn span(points: &[P2]) -> f64 {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for p in points {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    if lo[0] > hi[0] {
        return 0.0;
    }
    (hi[0] - lo[0]).max(hi[1] - lo[1])
}

/// The unit direction of a curve at one of its ends, pointing into it.
fn inward(curve: &ViewCurve, at_start: bool) -> Option<P2> {
    match curve {
        ViewCurve::Line(a, b) => vec2::unit(if at_start { sub2(*b, *a) } else { sub2(*a, *b) }),
        ViewCurve::Arc { start, end, .. } => Some(if at_start {
            [-start.sin(), start.cos()]
        } else {
            [end.sin(), -end.cos()]
        }),
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
            let n = points.len();
            if at_start {
                (1..n).find_map(|i| vec2::unit(sub2(points[i], points[0])))
            } else {
                (0..n.saturating_sub(1))
                    .rev()
                    .find_map(|i| vec2::unit(sub2(points[i], points[n - 1])))
            }
        }
    }
}

/// How far a point is from a segment.
fn segment_distance(p: P2, a: P2, b: P2) -> f64 {
    let d = sub2(b, a);
    let length = dot2(d, d);
    let t = if length > 1e-24 {
        (dot2(sub2(p, a), d) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    vec2::distance(p, add2(a, mul2(d, t)))
}

/// How far a point is from a curve.
fn curve_distance(p: P2, curve: &ViewCurve) -> f64 {
    match curve {
        ViewCurve::Line(a, b) => segment_distance(p, *a, *b),
        ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let angle = (p[1] - center[1]).atan2(p[0] - center[0]);
            let t = (angle - start).rem_euclid(TAU);
            if t <= end - start + 1e-12 {
                (vec2::distance(p, *center) - radius).abs()
            } else {
                vec2::distance(p, arc_point(*center, *radius, *start))
                    .min(vec2::distance(p, arc_point(*center, *radius, *end)))
            }
        }
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => points
            .windows(2)
            .map(|w| segment_distance(p, w[0], w[1]))
            .fold(f64::INFINITY, f64::min),
    }
}

/// Points along a curve no further apart than `step` (at most `limit`).
fn dense_points(curve: &ViewCurve, step: f64, limit: usize) -> Vec<P2> {
    let coarse = points_of(curve);
    let mut out = Vec::new();
    for w in coarse.windows(2) {
        let pieces = (vec2::distance(w[0], w[1]) / step)
            .ceil()
            .clamp(1.0, limit as f64) as usize;
        for k in 0..pieces {
            out.push(vec2::lerp(w[0], w[1], k as f64 / pieces as f64));
        }
    }
    out.extend(coarse.last());
    out
}

// --- Details smaller than the pen ----------------------------------------

/// The grid cell `dx`, `dy` beside a cell. The cell of a point too far away
/// to count its cells is the last one, which has none beyond it
/// (mitcad#6948).
fn cell_beside((x, y): (i64, i64), dx: i64, dy: i64) -> (i64, i64) {
    (x.saturating_add(dx), y.saturating_add(dy))
}

/// Points within a tolerance of each other as one node.
struct Nodes {
    eps: f64,
    cell: f64,
    points: Vec<P2>,
    grid: HashMap<(i64, i64), Vec<usize>>,
}

impl Nodes {
    fn new(eps: f64) -> Self {
        Self {
            eps,
            cell: (2.0 * eps).max(1e-12),
            points: Vec::new(),
            grid: HashMap::new(),
        }
    }

    fn key(&self, p: P2) -> (i64, i64) {
        (
            (p[0] / self.cell).floor() as i64,
            (p[1] / self.cell).floor() as i64,
        )
    }

    fn of(&mut self, p: P2) -> usize {
        let (kx, ky) = self.key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(list) = self.grid.get(&cell_beside((kx, ky), dx, dy)) {
                    for &i in list {
                        if vec2::distance(self.points[i], p) <= self.eps {
                            return i;
                        }
                    }
                }
            }
        }
        self.points.push(p);
        let i = self.points.len() - 1;
        self.grid.entry((kx, ky)).or_default().push(i);
        i
    }
}

/// Edges by the cells their points fall in, for "which edges come near
/// this point".
struct EdgeGrid {
    cell: f64,
    cells: HashMap<(i64, i64), Vec<usize>>,
}

impl EdgeGrid {
    fn new(cell: f64) -> Self {
        Self {
            cell: cell.max(1e-12),
            cells: HashMap::new(),
        }
    }

    fn key(&self, p: P2) -> (i64, i64) {
        (
            (p[0] / self.cell).floor() as i64,
            (p[1] / self.cell).floor() as i64,
        )
    }

    fn insert(&mut self, edge: usize, curve: &ViewCurve) {
        self.insert_points(edge, &dense_points(curve, self.cell / 2.0, 100_000));
    }

    /// An edge by points along it, no further apart than half a cell.
    fn insert_points(&mut self, edge: usize, points: &[P2]) {
        let mut last = None;
        for &p in points {
            let k = self.key(p);
            if last != Some(k) {
                let list = self.cells.entry(k).or_default();
                if list.last() != Some(&edge) {
                    list.push(edge);
                }
                last = Some(k);
            }
        }
    }

    /// The edges with a point in the cells about `p` (within a cell).
    fn near(&self, p: P2) -> HashSet<usize> {
        let (kx, ky) = self.key(p);
        let mut out = HashSet::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(list) = self.cells.get(&cell_beside((kx, ky), dx, dy)) {
                    out.extend(list.iter().copied());
                }
            }
        }
        out
    }
}

/// The cells of an [`EdgeGrid`] of a view's lines: at least `least`, and
/// large enough that the grid holds at most a few hundred thousand entries
/// however long the lines are against it.
fn grid_cell(work: &[Option<ViewEdge>], least: f64) -> f64 {
    let total: f64 = work
        .iter()
        .flatten()
        .map(|e| {
            points_of(&e.curve)
                .windows(2)
                .map(|w| vec2::distance(w[0], w[1]))
                .sum::<f64>()
        })
        .sum();
    least.max(total / 200_000.0)
}

/// A neighbour of a detail at one of its ends: the edge, the end of it
/// there (none: a line passing through), and its direction away from the
/// detail.
struct Neighbour {
    edge: usize,
    end: Option<usize>,
    direction: P2,
}

/// The lines a view draws with its details smaller than the pen
/// simplified (see the module's text), at `scale` sheet millimetres per
/// view millimetre.
pub fn simplified(edges: &[ViewEdge], scale: f64) -> Vec<ViewEdge> {
    simplified_with(edges, scale, &LineWidths::ISO_128)
}

/// [`simplified`] with a drawing's Line Widths (mitcad#4683): details and
/// short edges measured by the pens it draws them with.
pub fn simplified_with(edges: &[ViewEdge], scale: f64, widths: &LineWidths) -> Vec<ViewEdge> {
    if !(scale > 0.0 && scale.is_finite()) || edges.is_empty() {
        return edges.to_vec();
    }
    let detail = detail_size_with(widths) / scale;
    let mut work: Vec<Option<ViewEdge>> = edges.iter().cloned().map(Some).collect();
    let mut protected = vec![false; work.len()];
    let ran_on = sharp_corners(&mut work, &mut protected, detail);
    close_tangent_edges(&mut work, &protected, detail);
    tangent_edges_drawn_once(&mut work, &protected, &ran_on.pieces, detail);
    tangent_edges_to_corners(&mut work, &ran_on.to_corner, detail);
    // Coincident lines of a dashed pen drawn once (mitcad#2772), hidden
    // ones left out under visible ones (mitcad#2780).
    coincident_lines(
        &mut work,
        &mut protected,
        COINCIDENT / scale,
        PATH_COINCIDENT / scale,
    );
    short_edges(&mut work, &protected, scale, detail, widths);
    work.into_iter().flatten().collect()
}

/// Edges shorter than their pen is wide are left out where the round caps
/// of the lines they join cover the gap they leave: alone, or with the
/// short edges of their visibility they join end to end, together no
/// longer than the widest of their pens. A run of short pieces longer than
/// that stays whole (mitcad#2976): the outer contour over a fillet, which
/// the projection drew in pieces of a few tenths of a millimetre where it
/// runs from a tube onto the fillet, lost every piece and was drawn with a
/// gap of over a millimetre in an isometric view at 1:2.
fn short_edges(
    work: &mut [Option<ViewEdge>],
    protected: &[bool],
    scale: f64,
    detail: f64,
    widths: &LineWidths,
) {
    let width = |e: &ViewEdge| edge_pen(e.visible, e.kind).width_in(widths) / scale;
    let short: Vec<bool> = work
        .iter()
        .enumerate()
        .map(|(i, e)| {
            !protected.get(i).copied().unwrap_or(false)
                && e.as_ref()
                    .is_some_and(|e| extent(&points_of(&e.curve)) < width(e))
        })
        .collect();
    if !short.contains(&true) {
        return;
    }
    // The runs: short edges of one visibility joined where they end.
    let mut parent: Vec<usize> = (0..work.len()).collect();
    let mut nodes = Nodes::new(detail * 0.02);
    let mut first_at: HashMap<(usize, bool), usize> = HashMap::new();
    for (i, e) in work.iter().enumerate() {
        let Some(e) = e else { continue };
        if !short[i] {
            continue;
        }
        let Some(ends) = ends_of(&e.curve) else {
            continue;
        };
        for p in ends {
            let first = *first_at.entry((nodes.of(p), e.visible)).or_insert(i);
            join(&mut parent, first, i);
        }
    }
    // Each run's points and its widest pen.
    let mut runs: HashMap<usize, (Vec<P2>, f64)> = HashMap::new();
    for (i, e) in work.iter().enumerate() {
        let Some(e) = e else { continue };
        if !short[i] {
            continue;
        }
        let run = runs.entry(set_of(&mut parent, i)).or_default();
        run.0.extend(points_of(&e.curve));
        run.1 = run.1.max(width(e));
    }
    for (i, edge) in work.iter_mut().enumerate() {
        if short[i]
            && runs
                .get(&set_of(&mut parent, i))
                .is_some_and(|(points, pen)| extent(points) < *pen)
        {
            *edge = None;
        }
    }
}

fn is_smooth(e: &ViewEdge) -> bool {
    e.kind == ViewEdgeKind::Smooth
}

/// Whether an edge is small enough to be a detail: a line shorter than
/// `detail`, an arc of a smaller radius, a polyline within a box of that
/// size ([`span`]).
fn is_small(curve: &ViewCurve, detail: f64) -> bool {
    match curve {
        ViewCurve::Line(a, b) => vec2::distance(*a, *b) < detail,
        ViewCurve::Arc {
            radius, start, end, ..
        } => *radius < detail && !is_full(*start, *end),
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
            span(points) < detail
        }
    }
}

/// Fillets and chamfers smaller than `detail` drawn as sharp corners: each
/// chain of small edges between two other edges is left out, the tangent
/// edges that end at it and reach no farther than the detail too, and its
/// neighbours are extended to where they meet. The neighbours changed and
/// the lines added are `protected` from the later steps. Returns the
/// tangent edges that end at such a detail and run on from it.
fn sharp_corners(
    work: &mut Vec<Option<ViewEdge>>,
    protected: &mut Vec<bool>,
    detail: f64,
) -> RanOn {
    let mut ran_on = RanOn::default();
    let count = work.len();
    let small: Vec<bool> = work
        .iter()
        .map(|e| {
            e.as_ref().is_some_and(|e| {
                !is_smooth(e)
                    && ends_of(&e.curve).is_some()
                    && is_small(&e.curve, detail)
                    // An edge seen end on (a point) goes with the short ones.
                    && extent(&points_of(&e.curve)) > 1e-12
            })
        })
        .collect();
    if !small.iter().any(|s| *s) {
        return ran_on;
    }
    let eps = detail * 0.02;
    let mut nodes = Nodes::new(eps);
    let mut edge_nodes: Vec<Option<[usize; 2]>> = vec![None; count];
    let mut at_node: Vec<Vec<(usize, usize)>> = Vec::new();
    for (i, e) in work.iter().enumerate() {
        let Some(ends) = e.as_ref().and_then(|e| ends_of(&e.curve)) else {
            continue;
        };
        let pair = [nodes.of(ends[0]), nodes.of(ends[1])];
        at_node.resize(nodes.points.len(), Vec::new());
        at_node[pair[0]].push((i, 0));
        at_node[pair[1]].push((i, 1));
        edge_nodes[i] = Some(pair);
    }
    // Lines by where they run, for the neighbours a detail ends on midway.
    let mut lines = EdgeGrid::new(grid_cell(work, detail));
    for (i, e) in work.iter().enumerate() {
        if let Some(e) = e
            && matches!(e.curve, ViewCurve::Line(..))
            && !is_smooth(e)
            && !small[i]
        {
            lines.insert(i, &e.curve);
        }
    }
    let visible = |work: &[Option<ViewEdge>], i: usize| work[i].as_ref().is_some_and(|e| e.visible);
    let sharp_at = |work: &[Option<ViewEdge>], node: usize| -> Vec<(usize, usize)> {
        at_node[node]
            .iter()
            .copied()
            .filter(|(e, _)| work[*e].as_ref().is_some_and(|e| !is_smooth(e)))
            .collect()
    };
    let mut visited = vec![false; count];
    for first in 0..count {
        if !small[first] || visited[first] || work[first].is_none() {
            continue;
        }
        let Some(first_nodes) = edge_nodes[first] else {
            continue;
        };
        let seen = visible(&work[..], first);
        // The chain: small edges of one visibility joined end to end where
        // no other edge meets them.
        let mut chain = vec![first];
        visited[first] = true;
        let mut tips = [(first, 0usize), (first, 1usize)];
        let mut closed = false;
        for (side, tip) in tips.iter_mut().enumerate() {
            let (mut edge, mut end) = (first, side);
            loop {
                let node = edge_nodes[edge].map_or(first_nodes[side], |n| n[end]);
                let here = sharp_at(&work[..], node);
                if here.len() != 2 {
                    break;
                }
                let Some(&(next, next_end)) = here.iter().find(|(e, _)| *e != edge) else {
                    break;
                };
                if next == first {
                    closed = true;
                    break;
                }
                if !small[next] || visited[next] || visible(&work[..], next) != seen {
                    break;
                }
                visited[next] = true;
                chain.push(next);
                edge = next;
                end = 1 - next_end;
            }
            *tip = (edge, end);
        }
        if closed {
            continue;
        }
        let points: Vec<P2> = chain
            .iter()
            .filter_map(|e| work[*e].as_ref())
            .flat_map(|e| points_of(&e.curve))
            .collect();
        if span(&points) >= detail {
            continue;
        }
        let in_chain = |e: usize| chain.contains(&e);
        // The neighbour at each tip: the other edge there of the same
        // visibility that continues the detail's direction best.
        let neighbour =
            |work: &[Option<ViewEdge>], (edge, end): (usize, usize)| -> Option<Neighbour> {
                let node = edge_nodes[edge]?[end];
                let at = nodes.points[node];
                let curve = &work[edge].as_ref()?.curve;
                let out = mul2(inward(curve, end == 0)?, -1.0);
                let mut best: Option<(f64, Neighbour)> = None;
                let mut offer = |score: f64, n: Neighbour| {
                    if best.as_ref().is_none_or(|(s, _)| score > *s) {
                        best = Some((score, n));
                    }
                };
                for &(e, e_end) in &at_node[node] {
                    let Some(other) = work[e].as_ref() else {
                        continue;
                    };
                    if in_chain(e) || small[e] || is_smooth(other) || other.visible != seen {
                        continue;
                    }
                    if let Some(direction) = inward(&other.curve, e_end == 0) {
                        offer(
                            dot2(direction, out),
                            Neighbour {
                                edge: e,
                                end: Some(e_end),
                                direction,
                            },
                        );
                    }
                }
                let mut passing: Vec<usize> = lines.near(at).into_iter().collect();
                passing.sort_unstable();
                for e in passing {
                    let Some(other) = work[e].as_ref() else {
                        continue;
                    };
                    let ViewCurve::Line(a, b) = other.curve else {
                        continue;
                    };
                    if in_chain(e) || other.visible != seen {
                        continue;
                    }
                    if vec2::distance(at, a) <= eps || vec2::distance(at, b) <= eps {
                        continue; // ends there: above
                    }
                    if segment_distance(at, a, b) > eps {
                        continue;
                    }
                    let Some(d) = vec2::unit(sub2(b, a)) else {
                        continue;
                    };
                    let direction = if dot2(d, out) >= 0.0 {
                        d
                    } else {
                        mul2(d, -1.0)
                    };
                    offer(
                        dot2(direction, out),
                        Neighbour {
                            edge: e,
                            end: None,
                            direction,
                        },
                    );
                }
                best.map(|(_, n)| n)
            };
        let (Some(n0), Some(n1)) = (neighbour(&work[..], tips[0]), neighbour(&work[..], tips[1]))
        else {
            continue;
        };
        if n0.edge == n1.edge {
            continue;
        }
        let tip_point =
            |(edge, end): (usize, usize)| edge_nodes[edge].map(|n| nodes.points[n[end]]);
        let (Some(p0), Some(p1)) = (tip_point(tips[0]), tip_point(tips[1])) else {
            continue;
        };
        // Where the neighbours' lines meet.
        let den = cross2(n0.direction, n1.direction);
        if den.abs() < (5.0f64).to_radians().sin() {
            continue;
        }
        let w = sub2(p1, p0);
        let s0 = cross2(w, n1.direction) / den;
        let s1 = cross2(w, n0.direction) / den;
        let corner = add2(p0, mul2(n0.direction, s0));
        let behind = |n: &Neighbour, s: f64| n.end.is_none() || s <= eps;
        if !behind(&n0, s0)
            || !behind(&n1, s1)
            || vec2::distance(corner, p0) > 3.0 * detail
            || vec2::distance(corner, p1) > 3.0 * detail
        {
            continue;
        }
        // The detail goes, and the tangent edges that end at it and go no
        // further than it does (seen end on or nearly so). A tangent edge
        // that runs on from the detail along the view stays (mitcad#3344:
        // a tube's rounded corners at its end drawn as sharp corners took
        // with them the tangent edges along the whole tube in an oblique
        // view at 1:20); close_tangent_edges leaves it out where it lies
        // that close to other edges all along. One of the detail's
        // visibility is run on to the corner after that (mitcad#3454).
        let mut chain_nodes: Vec<usize> = Vec::new();
        for &e in &chain {
            if let Some(n) = edge_nodes[e] {
                chain_nodes.extend(n);
            }
            work[e] = None;
        }
        for node in chain_nodes {
            for &(e, end) in &at_node[node] {
                let stub = work[e].as_ref().is_some_and(|edge| {
                    is_smooth(edge)
                        && extent(&points_of(&edge.curve)) < detail
                        && !edge_nodes[e].is_some_and(|n| {
                            at_node[n[1 - end]].iter().any(|&(o, _)| {
                                o != e
                                    && work[o]
                                        .as_ref()
                                        .is_some_and(|o| is_smooth(o) && o.visible == edge.visible)
                            })
                        })
                });
                if stub {
                    work[e] = None;
                } else if let Some(edge) = work[e].as_ref().filter(|edge| is_smooth(edge)) {
                    ran_on.pieces.push(e);
                    if edge.visible == seen {
                        ran_on.to_corner.push((e, end, corner));
                    }
                }
            }
        }
        // The neighbours reach the corner.
        for (n, from) in [(&n0, p0), (&n1, p1)] {
            let Some(other) = work[n.edge].as_mut() else {
                continue;
            };
            let (visible, kind, source) = (other.visible, other.kind, other.source);
            let ViewCurve::Line(a, b) = &mut other.curve else {
                // A curve: a line on from its end to the corner.
                work.push(Some(ViewEdge {
                    visible,
                    kind,
                    curve: ViewCurve::Line(from, corner),
                    source,
                }));
                protected.push(true);
                continue;
            };
            match n.end {
                Some(0) => *a = corner,
                Some(_) => *b = corner,
                None => {
                    // A line the detail ends on midway: on to the corner
                    // when that lies beyond its ends.
                    let d = sub2(*b, *a);
                    let t = dot2(sub2(corner, *a), d) / dot2(d, d).max(1e-300);
                    if t < 0.0 {
                        *a = corner;
                    } else if t > 1.0 {
                        *b = corner;
                    }
                }
            }
            protected[n.edge] = true;
        }
    }
    ran_on
}

/// The tangent edges that end at a detail [`sharp_corners`] drew as a sharp
/// corner and run on from it.
#[derive(Default)]
struct RanOn {
    /// The pieces that end there (mitcad#3344), for
    /// [`tangent_edges_drawn_once`].
    pieces: Vec<usize>,
    /// Those of the detail's visibility: the piece, its end there and the
    /// corner the detail is drawn as, for [`tangent_edges_to_corners`].
    to_corner: Vec<(usize, usize, P2)>,
}

/// The tangent edges kept that run on from a detail drawn as a sharp corner
/// reach that corner (mitcad#3454): the detail's arc is left out and its
/// neighbours meet at the corner, and a tangent line starting where the arc
/// ended stopped short of it (about 0.3 mm on the sheet for a frame's
/// rounded tubes seen from an angle at 1:20), as if the rounding were still
/// there. The tangent edge, all its pieces joined end to end (as
/// [`tangent_edge_sets`] joins them), is moved at that end onto the corner
/// and by less the farther along it a point lies, down to nothing at its
/// other end: a straight line stays straight, from the corner to where it
/// ended before; a line running on from a detail at each end reaches both
/// corners. A run of pieces stops before an arc, which stays as it is.
fn tangent_edges_to_corners(
    work: &mut [Option<ViewEdge>],
    to_corner: &[(usize, usize, P2)],
    detail: f64,
) {
    if to_corner.is_empty() {
        return;
    }
    // The tangent edges' ends, as tangent_edge_sets finds them.
    let mut nodes = Nodes::new(detail * 0.02);
    let mut piece_nodes: HashMap<usize, [usize; 2]> = HashMap::new();
    let mut ends_at: HashMap<(usize, bool), Vec<usize>> = HashMap::new();
    for (i, e) in work.iter().enumerate() {
        let Some(e) = e else { continue };
        if !is_smooth(e) {
            continue;
        }
        let Some(ends) = ends_of(&e.curve) else {
            continue;
        };
        let pair = [nodes.of(ends[0]), nodes.of(ends[1])];
        for node in pair {
            ends_at.entry((node, e.visible)).or_default().push(i);
        }
        piece_nodes.insert(i, pair);
    }
    let mut done: HashSet<(usize, usize)> = HashSet::new();
    for &(first, end, corner) in to_corner {
        if !done.insert((first, end)) {
            continue;
        }
        let Some(edge) = work[first].as_ref() else {
            continue;
        };
        let visible = edge.visible;
        let Some(ends) = ends_of(&edge.curve) else {
            continue;
        };
        let offset = sub2(corner, ends[end]);
        if len2(offset) <= 1e-12 {
            continue;
        }
        // The run: the pieces from this end on, each with its end that
        // comes first, up to where the tangent edge ends, forks or turns
        // into an arc.
        let mut run: Vec<(usize, usize)> = Vec::new();
        let (mut piece, mut near) = (first, end);
        loop {
            if run.iter().any(|(p, _)| *p == piece)
                || work[piece]
                    .as_ref()
                    .is_none_or(|e| matches!(e.curve, ViewCurve::Arc { .. }))
            {
                break;
            }
            run.push((piece, near));
            let Some(far) = piece_nodes.get(&piece).map(|n| n[1 - near]) else {
                break;
            };
            let Some(pieces) = ends_at.get(&(far, visible)) else {
                break;
            };
            let [a, b] = pieces[..] else {
                break;
            };
            let next = if a == piece { b } else { a };
            let Some(next_nodes) = piece_nodes.get(&next) else {
                break;
            };
            near = usize::from(next_nodes[0] != far);
            piece = next;
        }
        let lengths: Vec<f64> = run
            .iter()
            .map(|(p, _)| work[*p].as_ref().map_or(0.0, |e| path_length(&e.curve)))
            .collect();
        let total: f64 = lengths.iter().sum();
        if total <= 1e-12 {
            continue;
        }
        // The far end of the run stays where it is: a line would collapse
        // onto the corner.
        let Some(last_end) = run.last().and_then(|&(p, near)| {
            work[p]
                .as_ref()
                .and_then(|e| ends_of(&e.curve))
                .map(|ends| ends[1 - near])
        }) else {
            continue;
        };
        if vec2::distance(last_end, corner) <= detail * 0.02 {
            continue;
        }
        let mut along = 0.0;
        for (&(p, near), length) in run.iter().zip(&lengths) {
            let weight_near = 1.0 - along / total;
            along += length;
            let weight_far = 1.0 - along / total;
            if let Some(e) = work[p].as_mut() {
                shift_curve(&mut e.curve, near == 0, offset, weight_near, weight_far);
            }
        }
    }
}

/// The length of a curve's path (its points joined).
fn path_length(curve: &ViewCurve) -> f64 {
    points_of(curve)
        .windows(2)
        .map(|w| vec2::distance(w[0], w[1]))
        .sum()
}

/// A line, a polyline or a spline moved by `offset` times a weight that
/// runs from `weight_near` at its near end (its start when `near_at_start`)
/// to `weight_far` at its other end, by the length along it; a spline's
/// poles likewise along its control polygon. An arc is left as it is.
fn shift_curve(
    curve: &mut ViewCurve,
    near_at_start: bool,
    offset: P2,
    weight_near: f64,
    weight_far: f64,
) {
    let shift = |points: &mut [P2]| {
        let along: Vec<f64> = std::iter::once(0.0)
            .chain(points.windows(2).scan(0.0, |walked, w| {
                *walked += vec2::distance(w[0], w[1]);
                Some(*walked)
            }))
            .collect();
        let total = along.last().copied().unwrap_or(0.0);
        for (p, s) in points.iter_mut().zip(&along) {
            let from_start = if total > 1e-12 { s / total } else { 0.0 };
            let from_near = if near_at_start {
                from_start
            } else {
                1.0 - from_start
            };
            let weight = weight_near + (weight_far - weight_near) * from_near;
            *p = add2(*p, mul2(offset, weight));
        }
    };
    match curve {
        ViewCurve::Line(a, b) => {
            let mut points = [*a, *b];
            shift(&mut points);
            *a = points[0];
            *b = points[1];
        }
        ViewCurve::Polyline(points) => shift(points),
        ViewCurve::Spline(spline) => {
            shift(&mut spline.points);
            shift(&mut spline.poles);
        }
        ViewCurve::Arc { .. } => {}
    }
}

/// Tangent edges that lie within `detail` of other edges all along are
/// left out: they would merge with them. Only an edge drawn before a
/// tangent edge by ISO 128's order of coinciding lines covers it: a seen
/// sharp edge or outline a seen tangent edge, any sharp edge or outline a
/// hidden one; a hidden line never covers a seen tangent edge. A tangent
/// edge goes whole or not at all: the pieces a projection made of it (the
/// lines and arcs fitted to a triangulation's chords), joined end to end,
/// go only when every one of them is covered (mitcad#2976: in a reported
/// view with Hidden Edges, a fillet's seen tangent edges were drawn in
/// pieces where they passed within the pen of a hidden circle behind them,
/// and in its isometric view a tangent edge running into the outline lost
/// its last pieces, those within the pen of the outline).
fn close_tangent_edges(work: &mut [Option<ViewEdge>], protected: &[bool], detail: f64) {
    if !work.iter().flatten().any(is_smooth) {
        return;
    }
    let cell = grid_cell(work, detail);
    let mut seen_lines = EdgeGrid::new(cell);
    let mut all_lines = EdgeGrid::new(cell);
    for (i, e) in work.iter().enumerate() {
        if let Some(e) = e
            && !is_smooth(e)
        {
            all_lines.insert(i, &e.curve);
            if e.visible {
                seen_lines.insert(i, &e.curve);
            }
        }
    }
    // Each piece: whether it is covered all along.
    let mut covered = vec![false; work.len()];
    for (i, e) in work.iter().enumerate() {
        let Some(e) = e else { continue };
        if !is_smooth(e) || protected.get(i).copied().unwrap_or(false) {
            continue;
        }
        let grid = if e.visible { &seen_lines } else { &all_lines };
        covered[i] = covered_by(work, i, grid, detail);
    }
    if !covered.contains(&true) {
        return;
    }
    // A tangent edge goes when all its pieces are covered.
    let mut parent = tangent_edge_sets(work, detail);
    let mut whole: HashMap<usize, bool> = HashMap::new();
    for (i, e) in work.iter().enumerate() {
        if e.as_ref().is_some_and(is_smooth) {
            let all = whole.entry(set_of(&mut parent, i)).or_insert(true);
            *all = *all && covered[i];
        }
    }
    for (i, e) in work.iter_mut().enumerate() {
        if e.as_ref().is_some_and(is_smooth) && whole.get(&set_of(&mut parent, i)) == Some(&true) {
            *e = None;
        }
    }
}

/// Whether the line `i` lies within `detail` of the lines in `grid` all
/// along (each of its points within `detail` of one of them).
fn covered_by(work: &[Option<ViewEdge>], i: usize, grid: &EdgeGrid, detail: f64) -> bool {
    let Some(e) = work[i].as_ref() else {
        return false;
    };
    let step = (extent(&points_of(&e.curve)) / 8.0).max(detail / 4.0);
    dense_points(&e.curve, step, 64).into_iter().all(|p| {
        grid.near(p).into_iter().any(|o| {
            o != i
                && work[o]
                    .as_ref()
                    .is_some_and(|o| curve_distance(p, &o.curve) <= detail)
        })
    })
}

/// The tangent edges as a union-find forest over the view's lines: their
/// pieces of one visibility joined where exactly two of them end, and
/// where more end at one point, those that run on into each other there
/// ([`join_runs_on`]).
fn tangent_edge_sets(work: &[Option<ViewEdge>], detail: f64) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..work.len()).collect();
    let mut nodes = Nodes::new(detail * 0.02);
    let mut ends_at: HashMap<(usize, bool), Vec<(usize, usize)>> = HashMap::new();
    for (i, e) in work.iter().enumerate() {
        let Some(e) = e else { continue };
        if !is_smooth(e) {
            continue;
        }
        let Some(ends) = ends_of(&e.curve) else {
            continue;
        };
        for (end, p) in ends.into_iter().enumerate() {
            ends_at
                .entry((nodes.of(p), e.visible))
                .or_default()
                .push((i, end));
        }
    }
    for pieces in ends_at.values() {
        match pieces[..] {
            [(a, _), (b, _)] => join(&mut parent, a, b),
            [_, _, _, ..] => join_runs_on(work, &mut parent, pieces),
            _ => {}
        }
    }
    parent
}

/// How much a tangent edge may turn on the sheet where it runs on from one
/// piece to the next at a point where other pieces end too
/// ([`join_runs_on`]): the lines and arcs a projection fits to a curve
/// meet at a few degrees; the tangent edges that branch off there, at a
/// rounding's corner, turn by far more.
const RUN_ON_TURN_DEGREES: f64 = 30.0;

/// Where more than two pieces of tangent edges end at one point (`ends`:
/// each piece with its end there), the pieces that run on into each other
/// are joined: pairs by the least turn, each end in one pair at most, a
/// turn of up to [`RUN_ON_TURN_DEGREES`]. Before (mitcad#5396), no piece
/// was joined there: a rounding's tangent edge running through the point
/// where another tangent edge ends on it fell apart, and its last piece,
/// running into the outline in an isometric view at 1:2, lay within the
/// pen of it all along and was left out alone, a gap of 0.7 mm in the
/// tangent edge (the reported view of mitcad#2976, once a rounding's
/// pieces were joined into one face).
fn join_runs_on(work: &[Option<ViewEdge>], parent: &mut [usize], ends: &[(usize, usize)]) {
    let into: Vec<Option<P2>> = ends
        .iter()
        .map(|&(i, end)| work[i].as_ref().and_then(|e| inward(&e.curve, end == 0)))
        .collect();
    let least = RUN_ON_TURN_DEGREES.to_radians().cos();
    // Each pair that runs on: how straight (the cosine of its turn).
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for a in 0..ends.len() {
        for b in a + 1..ends.len() {
            if ends[a].0 == ends[b].0 {
                continue;
            }
            let (Some(da), Some(db)) = (into[a], into[b]) else {
                continue;
            };
            // Running on, the two point away from each other.
            let straight = -dot2(da, db);
            if straight >= least {
                pairs.push((straight, a, b));
            }
        }
    }
    pairs.sort_by(|p, q| q.0.total_cmp(&p.0).then(p.1.cmp(&q.1)).then(p.2.cmp(&q.2)));
    let mut paired = vec![false; ends.len()];
    for (_, a, b) in pairs {
        if paired[a] || paired[b] {
            continue;
        }
        paired[a] = true;
        paired[b] = true;
        join(parent, ends[a].0, ends[b].0);
    }
}

/// The tangent edges that run on from a detail drawn as a sharp corner
/// (`ran_on`, from [`sharp_corners`]) drawn once where they lie within
/// `detail` of other tangent edges all along (mitcad#3344): the two tangent
/// edges of a rounding smaller than the pen, seen from an angle, would
/// merge into one blot of two thin lines. Before, such tangent edges went
/// with the detail, all of them; now only those of them that lie that
/// close to tangent edges drawn go. Every other tangent edge is kept as it
/// is (a fillet's two tangent edges where it runs out to a point, close
/// together for a few millimetres in an isometric view at 1:2, are both
/// drawn: mitcad#2976); of the ones from details the longest are kept
/// first. One goes, whole, where every piece of it lies that close to
/// tangent edges kept before it, by ISO 128's order of coinciding lines: a
/// seen tangent edge by seen ones only, a hidden one by any. The tangent
/// edges of a rounded tube's corner facing the eye in an oblique view at
/// 1:20 are one thin line along the tube; at a scale that parts them, two.
fn tangent_edges_drawn_once(
    work: &mut [Option<ViewEdge>],
    protected: &[bool],
    ran_on: &[usize],
    detail: f64,
) {
    if ran_on.is_empty() {
        return;
    }
    let ran_on: HashSet<usize> = ran_on.iter().copied().collect();
    let mut parent = tangent_edge_sets(work, detail);
    let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, e) in work.iter().enumerate() {
        if e.as_ref().is_some_and(is_smooth) {
            members.entry(set_of(&mut parent, i)).or_default().push(i);
        }
    }
    if members.len() < 2 {
        return;
    }
    // Which tangent edges may go: those with a piece that runs on from a
    // detail, none of them protected.
    let candidate = |pieces: &[usize]| -> bool {
        pieces.iter().any(|i| ran_on.contains(i))
            && !pieces
                .iter()
                .any(|&i| protected.get(i).copied().unwrap_or(false))
    };
    let size = |pieces: &[usize]| -> f64 {
        pieces
            .iter()
            .filter_map(|&i| work[i].as_ref())
            .map(|e| extent(&points_of(&e.curve)))
            .sum()
    };
    // The others first (all kept), then the candidates, the longest first.
    let mut order: Vec<(bool, f64, usize)> = members
        .iter()
        .map(|(root, pieces)| (candidate(pieces), size(pieces), *root))
        .collect();
    order.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)));
    let cell = grid_cell(work, detail);
    let mut kept_seen = EdgeGrid::new(cell);
    let mut kept_all = EdgeGrid::new(cell);
    for (may_go, _, root) in order {
        let pieces = &members[&root];
        let Some(visible) = work[pieces[0]].as_ref().map(|e| e.visible) else {
            continue;
        };
        let grid = if visible { &kept_seen } else { &kept_all };
        if may_go && pieces.iter().all(|&i| covered_by(work, i, grid, detail)) {
            for &i in pieces {
                work[i] = None;
            }
            continue;
        }
        for &i in pieces {
            if let Some(e) = work[i].as_ref() {
                kept_all.insert(i, &e.curve);
                if visible {
                    kept_seen.insert(i, &e.curve);
                }
            }
        }
    }
}

// --- Coincident lines drawn once (mitcad#2772) ---------------------------

/// How far apart on the sheet (mm) two lines of a dashed pen may lie and
/// still be drawn as one: far below the narrow pen's width, so that they
/// would print as one line anyway.
pub const COINCIDENT: f64 = 0.01;

/// How far apart on the sheet (mm) two polylines (or the polylines of two
/// splines) may lie and still count as on one another (mitcad#2780): each
/// lies within 0.02 mm of its curve on the sheet (the quick path's
/// `SHEET_DEVIATION`; the exact path's splines are finer), so two of one
/// curve within twice that, still far below the narrow pen's width.
pub const PATH_COINCIDENT: f64 = 0.04;

/// The angular cells (radians) straight lines are sorted into to find the
/// ones on a common line.
const DIRECTION_CELL: f64 = 1e-5;

/// What a line of a view is, for finding the ones on one another
/// (mitcad#2780): straight (a line, or a polyline or a spline whose points
/// all lie on the line between its ends) with its start, its unit
/// direction and its length, or round (an arc, or a polyline or a spline
/// whose points all lie on one circle and go round it one way) with its
/// circle, where it starts and how far it turns counter-clockwise.
#[derive(Debug, Clone, Copy)]
enum Shape {
    Straight {
        a: P2,
        d: P2,
        length: f64,
    },
    Round {
        center: P2,
        radius: f64,
        start: f64,
        sweep: f64,
    },
}

/// A line's [`Shape`] within `tol`; none for a curve that is neither
/// straight nor round (a polyline or a spline along a free-form curve), or
/// one too small to tell.
fn shape_of(curve: &ViewCurve, tol: f64) -> Option<Shape> {
    match curve {
        ViewCurve::Line(a, b) => {
            let length = vec2::distance(*a, *b);
            let d = vec2::unit(sub2(*b, *a))?;
            (length > tol).then_some(Shape::Straight { a: *a, d, length })
        }
        ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        } => (*radius > tol && end > start).then_some(Shape::Round {
            center: *center,
            radius: *radius,
            start: *start,
            sweep: (end - start).min(TAU),
        }),
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
            path_shape(points, tol)
        }
    }
}

/// The [`Shape`] of the points of a polyline or a spline, if they make one
/// within `tol`.
fn path_shape(points: &[P2], tol: f64) -> Option<Shape> {
    let (&first, &last) = (points.first()?, points.last()?);
    if points.len() < 2 {
        return None;
    }
    // Straight: every point on the line between its ends.
    let length = vec2::distance(first, last);
    if let Some(d) = vec2::unit(sub2(last, first))
        && length > tol
        && points.iter().all(|p| {
            let q = sub2(*p, first);
            let t = dot2(q, d);
            cross2(d, q).abs() <= tol && (-tol..=length + tol).contains(&t)
        })
    {
        return Some(Shape::Straight {
            a: first,
            d,
            length,
        });
    }
    // Round: every point on one circle, going round it one way.
    let (center, radius, _) = fitted_circle(points, tol)?;
    if radius <= tol {
        return None;
    }
    let steps: Vec<f64> = points
        .windows(2)
        .map(|w| {
            let (a, b) = (sub2(w[0], center), sub2(w[1], center));
            cross2(a, b).atan2(dot2(a, b))
        })
        .collect();
    let turn: f64 = steps.iter().sum();
    let travel: f64 = steps.iter().map(|s| s.abs()).sum();
    if travel - turn.abs() > 1e-9 || turn.abs() * radius <= tol {
        return None;
    }
    let from = if turn > 0.0 { first } else { last };
    let start = (from[1] - center[1])
        .atan2(from[0] - center[0])
        .rem_euclid(TAU);
    Some(Shape::Round {
        center,
        radius,
        start,
        sweep: turn.abs().min(TAU),
    })
}

/// Whether two straight lines lie on one line within `tol` (the ends of the
/// shorter on the longer's line), wherever along it they are.
fn on_one_line(p: (P2, P2, f64), q: (P2, P2, f64), tol: f64) -> bool {
    let ((la, ld, _), (sa, sd, sl)) = if p.2 >= q.2 { (p, q) } else { (q, p) };
    let off = |x: P2| cross2(ld, sub2(x, la)).abs();
    off(sa) <= tol && off(add2(sa, mul2(sd, sl))) <= tol
}

/// The pen of a line whose pen only its visibility and kind decide, when
/// that pen is dashed: a hidden line, or a visible one the drawing adds
/// (`compose::LinePens::pen` gives other pens only to visible edges of a
/// known shape). None for a continuous pen.
fn dashed_pen(e: &ViewEdge) -> Option<Pen> {
    if e.visible && e.source.is_some() {
        return None;
    }
    let pen = edge_pen(e.visible, e.kind);
    (!pen.dashes().is_empty()).then_some(pen)
}

/// The set of a union-find forest `i` belongs to.
fn set_of(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

fn join(parent: &mut [usize], a: usize, b: usize) {
    let (a, b) = (set_of(parent, a), set_of(parent, b));
    if a != b {
        parent[a.max(b)] = a.min(b);
    }
}

/// The sets of a union-find forest with more than one member, each in the
/// order of its members.
fn sets_of(parent: &mut [usize]) -> Vec<Vec<usize>> {
    let mut sets: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..parent.len() {
        let s = set_of(parent, i);
        sets.entry(s).or_default().push(i);
    }
    let mut out: Vec<Vec<usize>> = sets.into_values().filter(|s| s.len() > 1).collect();
    out.sort_by_key(|s| s[0]);
    out
}

/// A straight line of a dashed pen: its slot among the view's lines, its
/// pen, its start, its unit direction and its length.
struct Straight {
    slot: usize,
    pen: Pen,
    a: P2,
    d: P2,
    length: f64,
}

impl Straight {
    fn b(&self) -> P2 {
        add2(self.a, mul2(self.d, self.length))
    }

    /// Its direction turned into `[0, pi)` and its signed distance from the
    /// origin along that direction's normal.
    fn line_key(&self) -> (f64, f64) {
        let mut d = self.d;
        let mut angle = d[1].atan2(d[0]);
        if angle < 0.0 {
            angle += PI;
            d = mul2(d, -1.0);
        }
        if angle >= PI {
            angle -= PI;
            d = mul2(d, -1.0);
        }
        (angle, cross2(d, self.a))
    }
}

/// Whether two straight lines of a pen lie on one line within `tol` and
/// overlap or meet along it.
fn one_run(p: &Straight, q: &Straight, tol: f64) -> bool {
    let (long, short) = if p.length >= q.length { (p, q) } else { (q, p) };
    let off = |x: P2| cross2(long.d, sub2(x, long.a)).abs();
    let (a, b) = (short.a, short.b());
    if off(a) > tol || off(b) > tol {
        return false;
    }
    let t0 = dot2(sub2(a, long.a), long.d);
    let t1 = dot2(sub2(b, long.a), long.d);
    t0.max(t1) >= -tol && t0.min(t1) <= long.length + tol
}

/// An arc (or a whole circle) of a dashed pen: its slot among the view's
/// lines, its pen, its circle, and where it starts and how far it turns
/// counter-clockwise (radians).
struct Bow {
    slot: usize,
    pen: Pen,
    center: P2,
    radius: f64,
    start: f64,
    sweep: f64,
}

/// Whether two arcs of a pen lie on one circle within `tol` and overlap or
/// meet along it.
fn one_bow(p: &Bow, q: &Bow, tol: f64) -> bool {
    if vec2::distance(p.center, q.center) > tol || (p.radius - q.radius).abs() > tol {
        return false;
    }
    let gap = tol / p.radius.min(q.radius);
    let qs = q.start - p.start;
    (-1..=1).any(|k| {
        let s = qs + f64::from(k) * TAU;
        s <= p.sweep + gap && s + q.sweep >= -gap
    })
}

/// The lines a set of coincident ones is drawn as: the reference's
/// visibility and kind (their pen is the set's), the members' shape when
/// they share one.
fn drawn_as(
    work: &[Option<ViewEdge>],
    members: &[usize],
    reference: usize,
    curve: ViewCurve,
) -> ViewEdge {
    let first = work[members[0]].as_ref().and_then(|e| e.source);
    let shared = members
        .iter()
        .all(|&m| work[m].as_ref().and_then(|e| e.source) == first);
    let r = work[reference].as_ref();
    ViewEdge {
        visible: r.is_some_and(|e| e.visible),
        kind: r.map_or(ViewEdgeKind::Sharp, |e| e.kind),
        curve,
        source: if shared { first } else { None },
    }
}

/// Puts the runs a set of coincident lines makes into the set's slots (the
/// first ones; the rest are left out); each slot kept from the later steps
/// when one of the set was.
fn replace_set(
    work: &mut [Option<ViewEdge>],
    protected: &mut [bool],
    slots: &[usize],
    drawn: Vec<ViewEdge>,
) {
    let keep = slots
        .iter()
        .any(|&s| protected.get(s).copied().unwrap_or(false));
    let mut drawn = drawn.into_iter();
    for &slot in slots {
        work[slot] = drawn.next();
        if work[slot].is_some()
            && let Some(p) = protected.get_mut(slot)
        {
            *p = keep;
        }
    }
}

/// Lines of a dashed pen that lie on one another (within `tol`, view
/// millimetres) drawn as one: ISO 128 draws coinciding lines of a type
/// once, and two dashed lines over one another, each with its pattern from
/// its own start, fill each other's gaps and read as a continuous line
/// (mitcad#2772: a hollow part's inner edges at its front and its back, one
/// over the other in a front view). Straight ones that overlap or meet
/// along a line become one line from end to end, arcs on one circle one
/// arc (or the whole circle); polylines and splines that are straight or
/// round count as lines or arcs (mitcad#2780: a spline edge of a shelled or
/// filleted body that runs straight in the view, a triangulated arc), and
/// the other ones lying on one another (within `path_tol`) are drawn once
/// ([`coincident_paths`]). Then hidden lines are left out where they lie
/// on a visible one ([`hidden_under_visible`]). Lines of continuous pens
/// are left as they are.
fn coincident_lines(
    work: &mut Vec<Option<ViewEdge>>,
    protected: &mut Vec<bool>,
    tol: f64,
    path_tol: f64,
) {
    if !(tol > 0.0 && tol.is_finite() && path_tol >= tol && path_tol.is_finite()) {
        return;
    }
    let mut straights = Vec::new();
    let mut bows = Vec::new();
    for (slot, e) in work.iter().enumerate() {
        let Some(e) = e else { continue };
        let Some(pen) = dashed_pen(e) else { continue };
        match shape_of(&e.curve, tol) {
            Some(Shape::Straight { a, d, length }) => straights.push(Straight {
                slot,
                pen,
                a,
                d,
                length,
            }),
            Some(Shape::Round {
                center,
                radius,
                start,
                sweep,
            }) => bows.push(Bow {
                slot,
                pen,
                center,
                radius,
                start,
                sweep,
            }),
            None => {}
        }
    }
    coincident_straights(work, protected, &straights, tol);
    coincident_bows(work, protected, &bows, tol);
    coincident_paths(work, protected, tol, path_tol);
    hidden_under_visible(work, protected, tol, path_tol);
}

/// Puts the pieces left of a line into its slot (the first) and after the
/// view's lines (the others, kept from the later steps when it was); none
/// left: the line is left out.
fn replace_with_pieces(
    work: &mut Vec<Option<ViewEdge>>,
    protected: &mut Vec<bool>,
    slot: usize,
    pieces: Vec<ViewEdge>,
) {
    let keep = protected.get(slot).copied().unwrap_or(false);
    let mut pieces = pieces.into_iter();
    work[slot] = pieces.next();
    for piece in pieces {
        work.push(Some(piece));
        protected.push(keep);
    }
}

/// An edge like `e` along `curve`.
fn piece_of(e: &ViewEdge, curve: ViewCurve) -> ViewEdge {
    ViewEdge {
        visible: e.visible,
        kind: e.kind,
        curve,
        source: e.source,
    }
}

/// The stretches of a polyline's points left when the segments `gone`
/// marks are taken out, each of at least one segment.
fn kept_stretches(points: &[P2], gone: &[bool]) -> Vec<Vec<P2>> {
    let mut out: Vec<Vec<P2>> = Vec::new();
    let mut open = false;
    for (i, w) in points.windows(2).enumerate() {
        if gone[i] {
            open = false;
            continue;
        }
        if !open {
            out.push(vec![w[0]]);
            open = true;
        }
        if let Some(stretch) = out.last_mut() {
            stretch.push(w[1]);
        }
    }
    out
}

/// Which segments of a polyline lie on `curve` within `tol` (their ends
/// and their middle).
fn segments_on(points: &[P2], curve: &ViewCurve, tol: f64) -> Vec<bool> {
    let on: Vec<bool> = points
        .iter()
        .map(|p| curve_distance(*p, curve) <= tol)
        .collect();
    points
        .windows(2)
        .zip(on.windows(2))
        .map(|(w, o)| o[0] && o[1] && curve_distance(vec2::lerp(w[0], w[1], 0.5), curve) <= tol)
        .collect()
}

/// Points along a curve no further apart than `step` (at most `limit`
/// pieces), on an arc on the arc itself (so that its chords stay within an
/// eighth of `step` of it where the radius is at least `step`).
fn fine_points(curve: &ViewCurve, step: f64, limit: usize) -> Vec<P2> {
    match curve {
        ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let sweep = (end - start).clamp(0.0, TAU);
            let n = (radius * sweep / step).ceil().clamp(1.0, limit as f64) as usize;
            (0..=n)
                .map(|k| arc_point(*center, *radius, start + sweep * k as f64 / n as f64))
                .collect()
        }
        _ => dense_points(curve, step, limit),
    }
}

/// An [`EdgeGrid`] of some of a view's lines, its cells at least `least`.
fn grid_of(work: &[Option<ViewEdge>], slots: &[usize], least: f64) -> EdgeGrid {
    let mut grid = EdgeGrid::new(grid_cell(work, least));
    for &slot in slots {
        if let Some(e) = &work[slot] {
            let points = fine_points(&e.curve, grid.cell / 2.0, 100_000);
            grid.insert_points(slot, &points);
        }
    }
    grid
}

/// The lines whose points come near a curve's, by an [`EdgeGrid`] of
/// them, but `slot` itself.
fn near_curve(grid: &EdgeGrid, curve: &ViewCurve, slot: usize) -> Vec<usize> {
    // Each cell about the curve looked up once (mitcad#6056): its points lie
    // half a cell apart, so asking the grid about each of them collected the
    // lines of most cells several times over.
    let mut cells = Vec::new();
    let mut last = None;
    for p in fine_points(curve, grid.cell / 2.0, 100_000) {
        let (kx, ky) = grid.key(p);
        if last == Some((kx, ky)) {
            continue;
        }
        last = Some((kx, ky));
        for dx in -1..=1 {
            for dy in -1..=1 {
                cells.push(cell_beside((kx, ky), dx, dy));
            }
        }
    }
    cells.sort_unstable();
    cells.dedup();
    let mut near: Vec<usize> = cells
        .iter()
        .filter_map(|k| grid.cells.get(k))
        .flatten()
        .copied()
        .filter(|&edge| edge != slot)
        .collect();
    near.sort_unstable();
    near.dedup();
    near
}

/// Polylines and splines of a dashed pen that are neither straight nor
/// round ([`shape_of`]) drawn once where they lie on another line of
/// their pen within `path_tol` (mitcad#2780: the front and back edges of
/// a free-form or triangulated face, one over the other): their segments
/// on it are left out, so that one of two such lines is left out whole and
/// of two that overlap in part the one keeps its stretch beyond the other.
fn coincident_paths(
    work: &mut Vec<Option<ViewEdge>>,
    protected: &mut Vec<bool>,
    tol: f64,
    path_tol: f64,
) {
    let mut paths = Vec::new();
    let mut dashed = Vec::new();
    for (slot, e) in work.iter().enumerate() {
        let Some(e) = e else { continue };
        let Some(pen) = dashed_pen(e) else { continue };
        dashed.push(slot);
        if matches!(e.curve, ViewCurve::Polyline(_) | ViewCurve::Spline(_))
            && shape_of(&e.curve, tol).is_none()
        {
            paths.push((slot, pen));
        }
    }
    if paths.is_empty() || dashed.len() < 2 {
        return;
    }
    let grid = grid_of(work, &dashed, 4.0 * path_tol);
    for (slot, pen) in paths {
        let Some(e) = work[slot].clone() else {
            continue;
        };
        let (ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. })) = &e.curve
        else {
            continue;
        };
        if points.len() < 2 {
            continue;
        }
        let mut gone = vec![false; points.len() - 1];
        for other in near_curve(&grid, &e.curve, slot) {
            let Some(o) = &work[other] else { continue };
            if dashed_pen(o) != Some(pen) {
                continue;
            }
            for (g, on) in gone.iter_mut().zip(segments_on(points, &o.curve, path_tol)) {
                *g |= on;
            }
        }
        if !gone.iter().any(|g| *g) {
            continue;
        }
        let pieces = kept_stretches(points, &gone)
            .into_iter()
            .map(|p| piece_of(&e, ViewCurve::Polyline(p)))
            .collect();
        replace_with_pieces(work, protected, slot, pieces);
    }
}

/// Hidden lines left out where they lie on a visible line (mitcad#2780):
/// ISO 128 draws coinciding lines once, a visible outline before a hidden
/// one, and a hidden line's dashes over a visible line make it read as
/// neither. A straight hidden line loses the stretches visible straight
/// lines on its line cover, a round one those of visible arcs on its
/// circle, a polyline or a spline its segments on a visible line, all
/// within `path_tol` (a visible line is far wider; a triangulated view's
/// lines lie up to half that from their edges); `tol` tells what is
/// straight or round.
fn hidden_under_visible(
    work: &mut Vec<Option<ViewEdge>>,
    protected: &mut Vec<bool>,
    tol: f64,
    path_tol: f64,
) {
    let mut hidden = Vec::new();
    let mut seen = Vec::new();
    for (slot, e) in work.iter().enumerate() {
        let Some(e) = e else { continue };
        let pen = edge_pen(e.visible, e.kind);
        if !e.visible && pen == Pen::Hidden {
            hidden.push(slot);
        } else if e.visible && pen.dashes().is_empty() {
            seen.push(slot);
        }
    }
    if hidden.is_empty() || seen.is_empty() {
        return;
    }
    let grid = grid_of(work, &seen, 4.0 * path_tol);
    // The visible lines with their shapes, each told once (mitcad#6056);
    // the loop changes hidden lines only.
    let seen: HashMap<usize, (ViewCurve, Option<Shape>)> = seen
        .into_iter()
        .filter_map(|slot| {
            let curve = work[slot].as_ref()?.curve.clone();
            let shape = shape_of(&curve, tol);
            Some((slot, (curve, shape)))
        })
        .collect();
    for slot in hidden {
        let Some(e) = work[slot].clone() else {
            continue;
        };
        let covers: Vec<&(ViewCurve, Option<Shape>)> = near_curve(&grid, &e.curve, slot)
            .into_iter()
            .filter_map(|o| seen.get(&o))
            .collect();
        if covers.is_empty() {
            continue;
        }
        let pieces = match shape_of(&e.curve, tol) {
            Some(Shape::Straight { a, d, length }) => {
                let spans: Vec<[f64; 2]> = covers
                    .iter()
                    .filter_map(|(_, shape)| match (*shape)? {
                        Shape::Straight {
                            a: ca,
                            d: cd,
                            length: cl,
                        } if on_one_line((a, d, length), (ca, cd, cl), path_tol) => {
                            let t0 = dot2(sub2(ca, a), d);
                            let t1 = dot2(sub2(add2(ca, mul2(cd, cl)), a), d);
                            let span = [t0.min(t1).max(0.0), t0.max(t1).min(length)];
                            (span[1] > span[0]).then_some(span)
                        }
                        _ => None,
                    })
                    .collect();
                if spans.is_empty() {
                    continue;
                }
                let at = |t: f64| add2(a, mul2(d, t));
                without(&[[0.0, length]], &merged(spans, tol))
                    .into_iter()
                    .filter(|s| s[1] - s[0] > tol)
                    .map(|s| piece_of(&e, ViewCurve::Line(at(s[0]), at(s[1]))))
                    .collect()
            }
            Some(Shape::Round {
                center,
                radius,
                start,
                sweep,
            }) => {
                let gap = tol / radius;
                let mut spans = Vec::new();
                for (_, shape) in &covers {
                    let Some(Shape::Round {
                        center: cc,
                        radius: cr,
                        start: cs,
                        sweep: cw,
                    }) = *shape
                    else {
                        continue;
                    };
                    if vec2::distance(center, cc) > path_tol || (radius - cr).abs() > path_tol {
                        continue;
                    }
                    let s = (cs - start).rem_euclid(TAU);
                    for from in [s - TAU, s] {
                        let span = [from.max(0.0), (from + cw).min(sweep)];
                        if span[1] > span[0] {
                            spans.push(span);
                        }
                    }
                }
                if spans.is_empty() {
                    continue;
                }
                let mut left = without(&[[0.0, sweep]], &merged(spans, gap));
                // A whole circle's pieces either side of its start as one.
                if sweep + gap >= TAU && left.len() >= 2 {
                    let (first, last) = (left[0], left[left.len() - 1]);
                    if first[0] <= gap && last[1] + gap >= sweep {
                        left[0] = [last[0] - TAU, first[1]];
                        left.pop();
                    }
                }
                left.into_iter()
                    .filter(|s| (s[1] - s[0]) * radius > tol)
                    .map(|s| {
                        piece_of(
                            &e,
                            ViewCurve::Arc {
                                center,
                                radius,
                                start: start + s[0],
                                end: start + s[1],
                            },
                        )
                    })
                    .collect()
            }
            None => {
                let (ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. })) =
                    &e.curve
                else {
                    continue;
                };
                if points.len() < 2 {
                    continue;
                }
                let mut gone = vec![false; points.len() - 1];
                for (c, _) in &covers {
                    for (g, on) in gone.iter_mut().zip(segments_on(points, c, path_tol)) {
                        *g |= on;
                    }
                }
                if !gone.iter().any(|g| *g) {
                    continue;
                }
                kept_stretches(points, &gone)
                    .into_iter()
                    .map(|p| piece_of(&e, ViewCurve::Polyline(p)))
                    .collect()
            }
        };
        replace_with_pieces(work, protected, slot, pieces);
    }
}

fn coincident_straights(
    work: &mut [Option<ViewEdge>],
    protected: &mut [bool],
    straights: &[Straight],
    tol: f64,
) {
    if straights.len() < 2 {
        return;
    }
    // By pen, direction and distance from the origin; a line's neighbours
    // in the cells about it, across the turn from pi back to 0 with the
    // distance's sign turned.
    let cell = 4.0 * tol;
    let turns = (PI / DIRECTION_CELL).ceil() as i64;
    let mut cells: HashMap<(&'static str, i64, i64), Vec<usize>> = HashMap::new();
    let keys: Vec<(f64, f64)> = straights.iter().map(Straight::line_key).collect();
    for (i, (s, (angle, offset))) in straights.iter().zip(&keys).enumerate() {
        let k = (angle / DIRECTION_CELL).floor() as i64;
        cells
            .entry((
                s.pen.name(),
                k.clamp(0, turns - 1),
                (offset / cell).floor() as i64,
            ))
            .or_default()
            .push(i);
    }
    let mut parent: Vec<usize> = (0..straights.len()).collect();
    for (i, (s, (angle, offset))) in straights.iter().zip(&keys).enumerate() {
        let k = ((angle / DIRECTION_CELL).floor() as i64).clamp(0, turns - 1);
        for dk in -1..=1 {
            let mut turn = k + dk;
            let mut offset = *offset;
            if !(0..turns).contains(&turn) {
                turn = turn.rem_euclid(turns);
                offset = -offset;
            }
            let ko = (offset / cell).floor() as i64;
            for dko in -1..=1 {
                let Some(list) = cells.get(&(s.pen.name(), turn, ko.saturating_add(dko))) else {
                    continue;
                };
                for &j in list {
                    if j > i && one_run(s, &straights[j], tol) {
                        join(&mut parent, i, j);
                    }
                }
            }
        }
    }
    for set in sets_of(&mut parent) {
        // Along the longest of them.
        let Some(&r) = set
            .iter()
            .max_by(|&&p, &&q| straights[p].length.total_cmp(&straights[q].length))
        else {
            continue;
        };
        let reference = &straights[r];
        let along = |p: P2| dot2(sub2(p, reference.a), reference.d);
        let spans: Vec<[f64; 2]> = set
            .iter()
            .map(|&m| {
                let (t0, t1) = (along(straights[m].a), along(straights[m].b()));
                [t0.min(t1), t0.max(t1)]
            })
            .collect();
        let runs = merged(spans, tol);
        if runs.len() >= set.len() {
            continue;
        }
        let slots: Vec<usize> = set.iter().map(|&m| straights[m].slot).collect();
        let at = |t: f64| add2(reference.a, mul2(reference.d, t));
        let view: &[Option<ViewEdge>] = work;
        let drawn = runs
            .iter()
            .map(|run| {
                drawn_as(
                    view,
                    &slots,
                    reference.slot,
                    ViewCurve::Line(at(run[0]), at(run[1])),
                )
            })
            .collect();
        replace_set(work, protected, &slots, drawn);
    }
}

fn coincident_bows(work: &mut [Option<ViewEdge>], protected: &mut [bool], bows: &[Bow], tol: f64) {
    if bows.len() < 2 {
        return;
    }
    let cell = 4.0 * tol;
    let key = |p: P2| ((p[0] / cell).floor() as i64, (p[1] / cell).floor() as i64);
    let mut cells: HashMap<(&'static str, i64, i64), Vec<usize>> = HashMap::new();
    for (i, b) in bows.iter().enumerate() {
        let (kx, ky) = key(b.center);
        cells.entry((b.pen.name(), kx, ky)).or_default().push(i);
    }
    let mut parent: Vec<usize> = (0..bows.len()).collect();
    for (i, b) in bows.iter().enumerate() {
        let (kx, ky) = key(b.center);
        for dx in -1..=1 {
            for dy in -1..=1 {
                let (x, y) = cell_beside((kx, ky), dx, dy);
                let Some(list) = cells.get(&(b.pen.name(), x, y)) else {
                    continue;
                };
                for &j in list {
                    if j > i && one_bow(b, &bows[j], tol) {
                        join(&mut parent, i, j);
                    }
                }
            }
        }
    }
    for set in sets_of(&mut parent) {
        // From the start of the one that turns farthest.
        let Some(&r) = set
            .iter()
            .max_by(|&&p, &&q| bows[p].sweep.total_cmp(&bows[q].sweep))
        else {
            continue;
        };
        let reference = &bows[r];
        let gap = tol / reference.radius;
        let spans: Vec<[f64; 2]> = set
            .iter()
            .map(|&m| {
                let s = (bows[m].start - reference.start).rem_euclid(TAU);
                [s, s + bows[m].sweep]
            })
            .collect();
        let mut runs = merged(spans, gap);
        // The last run reaching round to the first: one from before the
        // reference's start.
        if runs.len() >= 2 {
            let (first, last) = (runs[0], runs[runs.len() - 1]);
            if last[1] + gap >= first[0] + TAU {
                runs[0] = [last[0] - TAU, first[1]];
                runs.pop();
            }
        }
        if runs.len() >= set.len() {
            continue;
        }
        let slots: Vec<usize> = set.iter().map(|&m| bows[m].slot).collect();
        let view: &[Option<ViewEdge>] = work;
        let drawn = runs
            .iter()
            .map(|run| {
                let (start, end) = if run[1] - run[0] + gap >= TAU {
                    (0.0, TAU)
                } else {
                    (reference.start + run[0], reference.start + run[1])
                };
                drawn_as(
                    view,
                    &slots,
                    reference.slot,
                    ViewCurve::Arc {
                        center: reference.center,
                        radius: reference.radius,
                        start,
                        end,
                    },
                )
            })
            .collect();
        replace_set(work, protected, &slots, drawn);
    }
}

// --- Threads by ISO 6410 -------------------------------------------------

/// Where a thread's root circle seen end on runs, degrees counter-clockwise
/// in the view from its start to its end: about three quarters of a
/// circle, open at the upper right and clear of the centre lines. A
/// dimension's click finds the root's line there (mitcad#4573).
pub const ROOT_ARC_DEGREES: [f64; 2] = [95.0, 355.0];

/// A thread to draw by convention, in the coordinates of the view's
/// model: its axis from where it starts to where it ends (the `threads`
/// query's `start` and `end`, placed), its major and minor diameters,
/// whether it is internal (a hole's), and a taper pipe thread's taper.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadInput {
    pub start: Vec3,
    pub end: Vec3,
    pub major: f64,
    pub minor: f64,
    pub internal: bool,
    /// The diameters' change per length along the axis (1/16 for a taper
    /// pipe thread, mitcad#733), 0 for a straight thread. The diameters
    /// above are those where the thread starts, at its free end: an
    /// external thread grows from there, an internal one narrows.
    pub taper: f64,
    /// The shape the thread is on: its index among those projected (the
    /// edges' `source`). Only its lines are left out and replaced; every
    /// other body's stay as the kernel drew them. None: any line.
    pub source: Option<usize>,
    /// A taper pipe thread known to start at `start` (the `threads`
    /// query's `taper_from_end`, mitcad#5546): the convention starts it
    /// there unless the radii of its cut cone show the other way, and
    /// does not take the end a face ends instead. False: where it starts
    /// is taken from the view's lines.
    pub start_known: bool,
}

impl ThreadInput {
    /// Whether an edge may be one of the thread's: of its shape, or of
    /// a shape not known.
    fn owns(&self, edge: &ViewEdge) -> bool {
        self.source.is_none() || edge.source.is_none() || edge.source == self.source
    }

    /// The `source` of a line the convention draws for it (mitcad#4573):
    /// its crests and its end are the threaded body's visible lines, and
    /// take the pen a view's line style gives that body's lines (an extra
    /// wide body drew them wide among its extra wide lines, the end line
    /// reading as a thin one); its roots are thin whatever the body's pen,
    /// as ISO 6410 draws them, and name no body.
    fn pen_source(&self, kind: ViewEdgeKind) -> Option<usize> {
        match kind {
            ViewEdgeKind::ThreadRoot => None,
            _ => self.source,
        }
    }
}

/// A view's projection with its threads drawn by ISO 6410 (see the
/// module's text): before a detail's circle or a break cuts it. The lines
/// one thread draws are not taken for another's.
pub fn with_threads(
    projection: &ViewProjection,
    spec: &ViewSpec,
    threads: &[ThreadInput],
) -> ViewProjection {
    with_threads_noted(projection, spec, threads).0
}

/// A thread the convention leaves out of a view because the face it is on
/// does not fit it (mitcad#4628): none of the view's lines lie on its crest
/// or root, and lines of its body run along its axis over at least half its
/// length at another diameter, near its crest (within a thread's depth on
/// the material's side, or between its crest and its root). A thread the
/// view does not draw for any other reason (hidden where the view shows no
/// hidden lines, behind a section's plane, along no line at all) is no
/// miss: nothing shows that its face does not fit it.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadMiss {
    /// Its index among the threads given.
    pub thread: usize,
    /// The diameter of the face's lines the view draws (model mm).
    pub measured: f64,
    /// The diameter they would lie on to fit: an internal thread's minor
    /// one (its crests, the bore of a tapped hole), an external one's
    /// major one.
    pub expected: f64,
    /// Those lines, as the view draws them: a detail's circle or a break
    /// that leaves none of them leaves the miss out of sight too.
    pub lines: Vec<ViewEdge>,
}

/// What shows that a thread's face does not fit it: the diameter of the
/// lines that show it, and those lines.
struct Misfit {
    measured: f64,
    lines: Vec<ViewEdge>,
}

/// A thread's crest and root radii where it starts: an internal thread's
/// crest is its minor diameter, an external one's its major one.
fn crest_and_root(thread: &ThreadInput) -> (f64, f64) {
    if thread.internal {
        (thread.minor / 2.0, thread.major / 2.0)
    } else {
        (thread.major / 2.0, thread.minor / 2.0)
    }
}

/// Whether a radius lies where a face that does not fit a thread would
/// (mitcad#4628): off its crest and its root by more than `tol`, from a
/// thread's depth beyond its crest (on the material's side) to its root.
/// Not for a taper pipe thread, whose diameters change along it.
fn misfit_radius(thread: &ThreadInput, r: f64, tol: f64) -> bool {
    let (crest, root) = crest_and_root(thread);
    let depth = (thread.major - thread.minor) / 2.0;
    if thread.taper > 0.0 || (r - crest).abs() <= tol || (r - root).abs() <= tol {
        return false;
    }
    if thread.internal {
        r >= crest - depth && r < root
    } else {
        r > root && r <= crest + depth
    }
}

/// Of the lines off a thread's radii found along its axis (`off`: each one's
/// radius, what of the thread's length it runs over and the line), those
/// that show its face does not fit it: of one radius (within `tol`), the
/// one nearest the crest that runs over at least half its `length`.
fn misfit_along(
    thread: &ThreadInput,
    mut off: Vec<(f64, [f64; 2], ViewEdge)>,
    length: f64,
    tol: f64,
) -> Option<Misfit> {
    off.retain(|(r, _, _)| misfit_radius(thread, *r, tol));
    let (crest, _) = crest_and_root(thread);
    off.sort_by(|a, b| (a.0 - crest).abs().total_cmp(&(b.0 - crest).abs()));
    let mut done = vec![false; off.len()];
    for i in 0..off.len() {
        if done[i] {
            continue;
        }
        let members: Vec<usize> = (i..off.len())
            .filter(|&k| !done[k] && (off[k].0 - off[i].0).abs() <= tol)
            .collect();
        for &k in &members {
            done[k] = true;
        }
        let covered: f64 = merged(members.iter().map(|&k| off[k].1).collect(), tol)
            .iter()
            .map(|s| s[1] - s[0])
            .sum();
        if covered >= 0.5 * length {
            let measured =
                2.0 * members.iter().map(|&k| off[k].0).sum::<f64>() / members.len() as f64;
            return Some(Misfit {
                measured,
                lines: members.iter().map(|&k| off[k].2.clone()).collect(),
            });
        }
    }
    None
}

/// [`with_threads`], with the threads it leaves out because their faces do
/// not fit them ([`ThreadMiss`], mitcad#4628).
pub fn with_threads_noted(
    projection: &ViewProjection,
    spec: &ViewSpec,
    threads: &[ThreadInput],
) -> (ViewProjection, Vec<ThreadMiss>) {
    let mut edges = projection.edges.clone();
    let mut added = Vec::new();
    let mut misses = Vec::new();
    for (index, thread) in threads.iter().enumerate() {
        if !(thread.major > thread.minor && thread.minor > 0.0) {
            continue;
        }
        let Some(axis) = unit(sub(thread.end, thread.start)) else {
            continue;
        };
        let length = norm(sub(thread.end, thread.start));
        let along = dot(axis, spec.toward_eye);
        let s = spec.project(thread.start);
        let mut missed = |misfit: Option<Misfit>| {
            if let Some(m) = misfit {
                misses.push(ThreadMiss {
                    thread: index,
                    measured: m.measured,
                    expected: 2.0 * crest_and_root(thread).0,
                    lines: m.lines,
                });
            }
        };
        if along.abs() > 1.0 - 1e-6 {
            missed(end_on(&mut edges, &mut added, s, thread, length));
            continue;
        }
        let Some(u) = vec2::unit(sub2(spec.project(thread.end), s)) else {
            continue;
        };
        let frame = Axial {
            s,
            u,
            n: perp(u),
            along: along.abs(),
            per_length: (1.0 - along * along).max(0.0).sqrt(),
            length,
            start: thread.start,
            axis,
            toward_eye: spec.toward_eye,
        };
        missed(across(
            &mut edges,
            &mut added,
            &frame,
            thread,
            spec,
            projection.polygonal,
        ));
    }
    edges.extend(added);
    (
        ViewProjection {
            edges,
            cuts: projection.cuts.clone(),
            cut_sources: projection.cut_sources.clone(),
            polygonal: projection.polygonal,
        },
        misses,
    )
}

/// A thread's axis in a view that does not look along it: from `s` along
/// `u` (`n` across), `per_length` view millimetres per millimetre of the
/// axis; `along` how far the axis turns towards the eye (0 square to the
/// view, a view across the axis; else a pictorial view), and the axis in
/// the model.
struct Axial {
    s: P2,
    u: P2,
    n: P2,
    along: f64,
    per_length: f64,
    length: f64,
    start: Vec3,
    axis: Vec3,
    toward_eye: Vec3,
}

impl Axial {
    /// A view point in the axis' coordinates: along (view millimetres),
    /// across.
    fn local(&self, p: P2) -> [f64; 2] {
        let d = sub2(p, self.s);
        [dot2(d, self.u), dot2(d, self.n)]
    }

    /// The view point `v` across the axis at `t` along it (model
    /// millimetres from the start).
    fn at(&self, t: f64, v: f64) -> P2 {
        add2(
            add2(self.s, mul2(self.u, self.per_length * t)),
            mul2(self.n, v),
        )
    }

    /// Where along the axis (model millimetres) a view point lies.
    fn t_of(&self, q: [f64; 2]) -> f64 {
        q[0] / self.per_length.max(1e-9)
    }

    fn pictorial(&self) -> bool {
        self.along > 1e-4
    }

    /// Of a curve's view points, when they run straight along the axis on
    /// one side of it (within `tol` of one distance across, one way along
    /// it over more than `tol`): its first and its last (mitcad#4628: a
    /// bore's or a shaft's outline the kernel gives as a polyline or a
    /// spline, no helix).
    fn straight_along(&self, points: &[P2], tol: f64) -> Option<(P2, P2)> {
        let (&first, &last) = (points.first()?, points.last()?);
        let local: Vec<[f64; 2]> = points.iter().map(|p| self.local(*p)).collect();
        let (lo, hi) = local
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), q| {
                (lo.min(q[1]), hi.max(q[1]))
            });
        let along: Vec<f64> = local.iter().map(|q| q[0]).collect();
        let reach = (along[along.len() - 1] - along[0]).abs();
        let lengthwise =
            vec2::unit(sub2(last, first)).is_some_and(|d| dot2(d, self.u).abs() > 0.99);
        (points.len() >= 2
            && lo * hi > 0.0
            && hi - lo <= tol
            && lengthwise
            && reach > tol * self.per_length
            && one_way(&along, tol * self.per_length))
        .then_some((first, last))
    }

    /// Of a curve's view points, in a view across the axis: when they all
    /// lie within `tol` of one place along the axis and reach more than
    /// `tol` across it (a face's edge square to the axis seen edge on: a
    /// hole's mouth, an end face, a shoulder, given as a polyline or a
    /// spline), the two that lie farthest apart across it.
    fn square_ends(&self, points: &[P2], tol: f64) -> Option<(P2, P2)> {
        if self.pictorial() || points.len() < 2 {
            return None;
        }
        let local: Vec<[f64; 2]> = points.iter().map(|p| self.local(*p)).collect();
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut first, mut last) = (0, 0);
        for (i, q) in local.iter().enumerate() {
            lo = lo.min(q[0]);
            hi = hi.max(q[0]);
            if q[1] < local[first][1] {
                first = i;
            }
            if q[1] > local[last][1] {
                last = i;
            }
        }
        let wide = local[last][1] - local[first][1] > tol;
        (hi - lo <= tol * self.per_length && wide).then(|| (points[first], points[last]))
    }

    /// Whether a point (in the axis' coordinates) lies on the cylinder of
    /// radius `half` from `-ext` to `length + ext` as the view sees it: the
    /// end circles' ellipses and what lies between them.
    fn inside(&self, q: [f64; 2], half: f64, ext: f64) -> bool {
        if q[1].abs() > half {
            return false;
        }
        let w = self.along * (half * half - q[1] * q[1]).max(0.0).sqrt();
        q[0] >= -ext * self.per_length - w && q[0] <= (self.length + ext) * self.per_length + w
    }

    /// Where along the axis the circle about it lies that the points
    /// (in the axis' coordinates) follow, within `tol`: a face's edge
    /// square to the axis, which a pictorial view shows as an ellipse.
    fn circle_at(&self, points: &[[f64; 2]], tol: f64) -> Option<f64> {
        if points.len() < 5 || !self.pictorial() {
            return None;
        }
        // b² + ((a - c)/al)² = r²: y = b² + a²/al² is linear in a.
        let al2 = self.along * self.along;
        let n = points.len() as f64;
        let (mut sa, mut sy, mut saa, mut say) = (0.0, 0.0, 0.0, 0.0);
        for q in points {
            let y = q[1] * q[1] + q[0] * q[0] / al2;
            sa += q[0];
            sy += y;
            saa += q[0] * q[0];
            say += q[0] * y;
        }
        let den = n * saa - sa * sa;
        if den.abs() < 1e-18 {
            return None;
        }
        let slope = (n * say - sa * sy) / den;
        let center = slope * al2 / 2.0;
        let r2: Vec<f64> = points
            .iter()
            .map(|q| q[1] * q[1] + (q[0] - center) * (q[0] - center) / al2)
            .collect();
        let radius = (r2.iter().sum::<f64>() / n).max(0.0).sqrt();
        let spread = extent(points);
        let fits = r2
            .iter()
            .all(|r| (r.max(0.0).sqrt() - radius).abs() <= tol / self.along.min(1.0));
        (fits && radius > tol && spread > radius).then(|| center / self.per_length.max(1e-9))
    }
}

/// Spans along an axis, joined where they overlap or lie within `gap`.
fn merged(mut spans: Vec<[f64; 2]>, gap: f64) -> Vec<[f64; 2]> {
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out: Vec<[f64; 2]> = Vec::new();
    for s in spans {
        match out.last_mut() {
            Some(last) if s[0] <= last[1] + gap => last[1] = last[1].max(s[1]),
            _ => out.push(s),
        }
    }
    out
}

/// What of `spans` the spans of `minus` leave.
fn without(spans: &[[f64; 2]], minus: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for s in spans {
        let mut pieces = vec![*s];
        for m in minus {
            pieces = pieces
                .into_iter()
                .flat_map(|p| {
                    let mut left = Vec::new();
                    if m[0] > p[0] {
                        left.push([p[0], m[0].min(p[1])]);
                    }
                    if m[1] < p[1] {
                        left.push([m[1].max(p[0]), p[1]]);
                    }
                    left.into_iter().filter(|q| q[1] > q[0])
                })
                .collect();
        }
        out.extend(pieces);
    }
    out
}

/// What becomes of one of the threaded body's lines in a view that does
/// not look along the thread's axis.
enum Fate {
    /// It stays as the kernel drew it.
    Kept,
    /// One of the thread's own lines: left out.
    Gone,
    /// A curve within the thread's outline (its points in the axis'
    /// coordinates): the thread's when it runs like a helix, unless it
    /// lies on a circle with others (a cross hole's edge).
    Within(Vec<[f64; 2]>),
    /// A straight piece within the thread's outline, neither on a crest's
    /// or root's radius nor along the axis, in a triangulated view: the
    /// thread's when it continues the thread's lines.
    Piece,
}

/// Curves that lie on one circle, and how far round it they go together.
struct Round {
    center: P2,
    radius: f64,
    angle: f64,
    members: Vec<usize>,
}

/// A thread in a view across its axis or at an angle to it (pictorial).
///
/// Only the threaded body's own lines (by their `source`) are looked at;
/// every other body's stay as the kernel drew them. Of those, only what
/// lies on the thread's own surface is left out (mitcad#1145), not all
/// that its outline covers, so that a cross hole, a socket, a flat or a
/// bore of the same body stays:
///
/// - a straight line within the thread's outline whose two ends lie on a
///   crest's or a root's radius on one side of the axis (a cosmetic
///   thread's cylinder outline, a flank's outline);
/// - a curve within the outline (and up to twice the thread's depth beyond
///   its ends, where its end chamfers cut the flanks) that runs like a
///   helix: wherever it turns back across the axis it does so on the
///   thread's outline, at a radius from the root's to the crest's (a curve
///   on a cylinder turns back in the view only where the line of sight
///   touches the cylinder, at its radius; a hole's edge turns back inside
///   it), and across the axis it runs one way along it. Curves that lie
///   on one circle going a quarter of the way round or more together are a
///   hole's or a slot's edge, which the thread's faces cut into pieces;
///   they stay;
/// - in a triangulated view, which gives a helix as straight pieces and
///   arcs: a straight piece that starts on a crest's or root's radius or
///   continues one of the thread's lines.
///
/// Kept besides: across the axis, straight lines square to it that end
/// the thread (an end face, a shoulder, a hole's mouth) or that run right
/// across it (a groove's face), whether the kernel gives them as lines or
/// as polylines or splines that run straight (mitcad#4240: a section
/// through a tapped hole lost the hole's mouths, and the block's outline
/// over the hole with them); in a pictorial view, the circles about the
/// axis (faces' edges square to it). The convention's lines then follow the visibility of what they
/// replace along the axis, which the kernel's hidden-line removal gave:
/// where a nut or a wall hides the thread, its lines are hidden (dashed
/// when the view shows hidden edges, else left out).
///
/// ISO 6410 draws threads only in views square to their axis. In a
/// pictorial view the thread is drawn the same way on its cylinder (a
/// simplified representation as ISO 128 allows for pictorial views): the
/// crests' outlines wide, the roots' narrow, and where no face ends it,
/// the thread's end as the half of its crest circle the eye sees, wide.
///
/// A straight curve along the axis off the crest's and the root's radii
/// (a bore's or a shaft's outline the kernel gives as a polyline or a
/// spline) stays, as a line there does: it is no helix (mitcad#4628).
/// When nothing of the thread is drawn, the lines along its axis off its
/// radii tell whether its face does not fit it ([`misfit_along`]).
fn across(
    edges: &mut Vec<ViewEdge>,
    added: &mut Vec<ViewEdge>,
    f: &Axial,
    thread: &ThreadInput,
    spec: &ViewSpec,
    polygonal: bool,
) -> Option<Misfit> {
    let length = f.length;
    let depth = (thread.major - thread.minor) / 2.0;
    let tol = 0.1 * depth + 1e-6;
    let reach = 2.0 * depth;
    // How much a radius changes over the thread.
    let change = thread.taper.max(0.0) * length / 2.0;
    let widest = thread.major / 2.0 + if thread.internal { 0.0 } else { change };
    let narrowest = thread.minor / 2.0 - if thread.internal { change } else { 0.0 };
    let half = widest + tol;
    // Whether a distance across the axis is a crest's or a root's radius
    // (on a taper pipe thread, anywhere along its taper).
    let on_radius = |v: f64| {
        [thread.major / 2.0, thread.minor / 2.0]
            .into_iter()
            .any(|r| {
                let (lo, hi) = if thread.internal {
                    (r - change, r)
                } else {
                    (r, r + change)
                };
                (lo - tol..=hi + tol).contains(&v.abs())
            })
    };
    // Whether a curve within the thread's outline runs like a helix on it.
    let helical = |points: &[[f64; 2]]| {
        let along: Vec<f64> = points.iter().map(|q| q[0]).collect();
        (f.pictorial() || one_way(&along, tol * f.per_length))
            && turning_points(points).into_iter().all(|(at, v)| {
                // An external thread's end chamfer cuts its flanks down to
                // a thread's depth inside the minor diameter.
                let t = f.t_of([at, 0.0]);
                let chamfer = !thread.internal && (t <= reach || t >= length - reach);
                let low = narrowest - tol - if chamfer { depth } else { 0.0 };
                (low..=half).contains(&v.abs())
            })
    };
    let mut spans: [Vec<[f64; 2]>; 2] = [Vec::new(), Vec::new()];
    let mut ended = [false; 2];
    // Radii of what is left out, by where along the axis: the taper's way.
    let mut radii: Vec<(f64, f64)> = Vec::new();
    // The body's lines along the axis off the crest's and the root's
    // radii: each one's radius, what of the thread it runs over, and the
    // line (mitcad#4628).
    let mut off: Vec<(f64, [f64; 2], ViewEdge)> = Vec::new();
    let mut off_radius = |a: [f64; 2], b: [f64; 2], edge: &ViewEdge| {
        let (ta, tb) = (f.t_of(a), f.t_of(b));
        let (lo, hi) = (ta.min(tb).max(0.0), ta.max(tb).min(length));
        if a[1] * b[1] > 0.0
            && (a[1].abs() - b[1].abs()).abs() <= tol
            && !on_radius(a[1])
            && !on_radius(b[1])
            && hi - lo > tol
        {
            off.push(((a[1].abs() + b[1].abs()) / 2.0, [lo, hi], edge.clone()));
        }
    };
    let all = std::mem::take(edges);
    let mut fates: Vec<Fate> = Vec::with_capacity(all.len());
    for edge in &all {
        // Another body's lines stay as the kernel drew them, and say
        // nothing of the thread.
        if !thread.owns(edge) {
            fates.push(Fate::Kept);
            continue;
        }
        let seen = usize::from(edge.visible);
        let points = match &edge.curve {
            ViewCurve::Line(..) => Vec::new(),
            curve => points_of(curve),
        };
        // A line, or a curve straight and square to the axis (a face's
        // edge square to it seen edge on, such as a hole's mouth, which
        // the kernel may give as a polyline or a spline, mitcad#4240):
        // its ends, and whether it is known to be square to the axis. A
        // curve straight along the axis (a bore's or a shaft's outline as a
        // polyline or a spline) is taken as a line there is (mitcad#4628):
        // no helix runs so.
        let segment = match &edge.curve {
            ViewCurve::Line(a, b) => Some((*a, *b, false)),
            _ => f
                .square_ends(&points, tol)
                .map(|(a, b)| (a, b, true))
                .or_else(|| f.straight_along(&points, tol).map(|(a, b)| (a, b, false))),
        };
        let fate = match segment {
            Some((a, b, square_curve)) => {
                let (la, lb) = (f.local(a), f.local(b));
                let direction = vec2::unit(sub2(b, a));
                let square = square_curve
                    || (!f.pictorial() && direction.is_some_and(|d| dot2(d, f.u).abs() < 0.05));
                let (low, high) = (la[1].min(lb[1]), la[1].max(lb[1]));
                let crosses = low < widest && high > -widest;
                let right_across = low <= -0.9 * narrowest && high >= 0.9 * narrowest;
                let t = f.t_of([(la[0] + lb[0]) / 2.0, 0.0]);
                if square && crosses && (-reach..=tol).contains(&t) {
                    // A face that ends the thread where it starts.
                    ended[0] = true;
                    Fate::Kept
                } else if square && crosses && (length - tol..=length + reach).contains(&t) {
                    ended[1] = true;
                    Fate::Kept
                } else if square && right_across {
                    Fate::Kept
                } else {
                    let inside = f.inside(la, half, tol) && f.inside(lb, half, tol);
                    let lengthwise = direction.is_some_and(|d| dot2(d, f.u).abs() > 0.99);
                    if lengthwise {
                        off_radius(la, lb, edge);
                    }
                    // Both ends on a crest's or a root's radius, on one
                    // side of the axis: on the thread's surface.
                    let on_surface = la[1] * lb[1] > 0.0 && on_radius(la[1]) && on_radius(lb[1]);
                    if inside && on_surface {
                        Fate::Gone
                    } else {
                        if !inside && lengthwise && on_surface {
                            // A cylinder's outline that runs on beyond the
                            // thread: what of it runs over the thread.
                            if let Some(span) =
                                clipped_span([f.t_of(la), la[1]], [f.t_of(lb), lb[1]], length, half)
                            {
                                spans[seen].push(span);
                            }
                        }
                        if inside && !lengthwise && polygonal {
                            Fate::Piece
                        } else {
                            Fate::Kept
                        }
                    }
                }
            }
            None => {
                let points: Vec<[f64; 2]> = points.into_iter().map(|p| f.local(p)).collect();
                if let Some(t) = f.circle_at(&points, tol) {
                    if (-reach..=tol).contains(&t) {
                        ended[0] = true;
                    } else if (length - tol..=length + reach).contains(&t) {
                        ended[1] = true;
                    }
                    Fate::Kept
                } else if points.iter().all(|q| f.inside(*q, half, reach)) {
                    Fate::Within(points)
                } else {
                    Fate::Kept
                }
            }
        };
        fates.push(fate);
    }
    // Curves on one circle that go a quarter of the way round or more
    // together: a hole's or a slot's edge, in pieces where the thread's
    // faces cut it. A helix's pieces lie on no common circle that wide
    // (where it turns, it bends far tighter than half the thread's depth).
    let mut rounds: Vec<Round> = Vec::new();
    for (i, (edge, fate)) in all.iter().zip(&fates).enumerate() {
        if !matches!(fate, Fate::Within(_)) {
            continue;
        }
        let Some((center, radius, angle)) = circle_of(&edge.curve, tol) else {
            continue;
        };
        if radius < depth / 2.0 {
            continue;
        }
        match rounds
            .iter_mut()
            .find(|r| vec2::distance(r.center, center) <= tol && (r.radius - radius).abs() <= tol)
        {
            Some(round) => {
                round.angle += angle;
                round.members.push(i);
            }
            None => rounds.push(Round {
                center,
                radius,
                angle,
                members: vec![i],
            }),
        }
    }
    for round in rounds.iter().filter(|r| r.angle >= FRAC_PI_2 - 1e-9) {
        for &i in &round.members {
            fates[i] = Fate::Kept;
        }
    }
    for fate in &mut fates {
        if let Fate::Within(points) = fate {
            let gone = helical(points.as_slice());
            *fate = if gone { Fate::Gone } else { Fate::Kept };
        }
    }
    if fates.iter().any(|x| matches!(x, Fate::Piece)) {
        joined_pieces(&all, &mut fates, |p| on_radius(f.local(p)[1]), 0.1 * tol);
    }
    let mut kept = Vec::with_capacity(all.len());
    for (edge, fate) in all.into_iter().zip(fates) {
        if !matches!(fate, Fate::Gone) {
            kept.push(edge);
            continue;
        }
        let seen = usize::from(edge.visible);
        let ts: Vec<f64> = points_of(&edge.curve)
            .into_iter()
            .map(|p| {
                let q = f.local(p);
                radii.push((f.t_of(q), q[1].abs()));
                f.t_of(q).clamp(0.0, length)
            })
            .collect();
        let lo = ts.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = ts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if lo <= hi {
            spans[seen].push([lo, hi]);
        }
    }
    *edges = kept;
    let visible = merged(std::mem::take(&mut spans[1]), reach);
    let hidden = without(&merged(std::mem::take(&mut spans[0]), reach), &visible);
    if visible.is_empty() && hidden.is_empty() {
        // Nothing of the thread drawn: whether its face does not fit it.
        return misfit_along(thread, off, length, tol);
    }
    // A taper pipe thread starts at its narrow end when external, at its
    // wide end when internal: which end that is, from what was left out
    // (its crests are widest at the wide end), else the axis' start when
    // the model says it starts there (mitcad#5546), else the one a face
    // ends (the free end), else the axis' start.
    let starts_at_0 = {
        let widest_near = |from: f64, to: f64| {
            radii
                .iter()
                .filter(|(t, _)| *t >= from && *t <= to)
                .map(|(_, r)| *r)
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let (r0, r1) = (
            widest_near(-reach, 0.25 * length),
            widest_near(0.75 * length, length + reach),
        );
        if change > 0.0 && r0.is_finite() && r1.is_finite() && (r0 - r1).abs() > 0.6 * change {
            (r0 > r1) == thread.internal
        } else if thread.start_known {
            true
        } else if ended[0] != ended[1] {
            ended[0]
        } else {
            true
        }
    };
    let sign = if thread.internal { -1.0 } else { 1.0 };
    let grown = |t: f64| {
        let from_start = if starts_at_0 { t } else { length - t };
        sign * thread.taper.max(0.0) / 2.0 * from_start
    };
    let (crest0, root0) = if thread.internal {
        (thread.minor / 2.0, thread.major / 2.0)
    } else {
        (thread.major / 2.0, thread.minor / 2.0)
    };
    // The crests and the end are the threaded body's lines, drawn with its
    // pen ([`ThreadInput::pen_source`]); the roots stay thin.
    let line = |visible: bool, kind: ViewEdgeKind, a: P2, b: P2| ViewEdge {
        visible,
        kind,
        curve: ViewCurve::Line(a, b),
        source: thread.pen_source(kind),
    };
    for (seen, list) in [(true, &visible), (false, &hidden)] {
        for span in list {
            if span[1] - span[0] <= tol {
                continue;
            }
            let (t0, t1) = (span[0], span[1]);
            for side in [-1.0, 1.0] {
                added.push(line(
                    seen,
                    ViewEdgeKind::Sharp,
                    f.at(t0, side * (crest0 + grown(t0))),
                    f.at(t1, side * (crest0 + grown(t1))),
                ));
                added.push(line(
                    seen,
                    ViewEdgeKind::ThreadRoot,
                    f.at(t0, side * (root0 + grown(t0))),
                    f.at(t1, side * (root0 + grown(t1))),
                ));
            }
        }
    }
    // The thread's end, where no face ends it.
    for (k, t) in [(0usize, 0.0), (1, length)] {
        if ended[k] {
            continue;
        }
        let within = |list: &[[f64; 2]]| {
            list.iter()
                .any(|sp| t >= sp[0] - reach && t <= sp[1] + reach && sp[1] - sp[0] > tol)
        };
        let seen = if within(&visible[..]) {
            true
        } else if within(&hidden[..]) {
            false
        } else {
            continue;
        };
        let outer = thread.major / 2.0 + grown(t);
        if !f.pictorial() {
            // Across the major diameter.
            added.push(line(
                seen,
                ViewEdgeKind::Sharp,
                f.at(t, -outer),
                f.at(t, outer),
            ));
            continue;
        }
        // The half of the crest circle the eye sees: towards it on a
        // shaft, the far half inside a hole.
        let crest = crest0 + grown(t);
        let e1 = unit(cross(f.axis, f.toward_eye)).unwrap_or([0.0, 0.0, 0.0]);
        let e2 = cross(f.axis, e1);
        let facing = dot(e2, f.toward_eye) >= 0.0;
        let from = if facing != thread.internal { 0.0 } else { PI };
        let center = add(f.start, scale(f.axis, t));
        let points: Vec<P2> = (0..=24)
            .map(|i| {
                let phi = from + PI * f64::from(i) / 24.0;
                let radial = add(scale(e1, phi.cos()), scale(e2, phi.sin()));
                spec.project(add(center, scale(radial, crest)))
            })
            .collect();
        added.push(ViewEdge {
            visible: seen,
            kind: ViewEdgeKind::Sharp,
            curve: ViewCurve::Polyline(points),
            source: thread.pen_source(ViewEdgeKind::Sharp),
        });
    }
    None
}

/// The span along the axis of what of a line (in the thread's own
/// coordinates: along, across) lies over the thread: from 0 to `length`
/// along, within `half` across.
fn clipped_span(a: [f64; 2], b: [f64; 2], length: f64, half: f64) -> Option<[f64; 2]> {
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for (k, min, max) in [(0usize, 0.0, length), (1, -half, half)] {
        let d = b[k] - a[k];
        if d.abs() < 1e-15 {
            if a[k] < min || a[k] > max {
                return None;
            }
            continue;
        }
        let (r0, r1) = ((min - a[k]) / d, (max - a[k]) / d);
        lo = lo.max(r0.min(r1));
        hi = hi.min(r0.max(r1));
    }
    if hi <= lo {
        return None;
    }
    let t0 = a[0] + (b[0] - a[0]) * lo;
    let t1 = a[0] + (b[0] - a[0]) * hi;
    Some([t0.min(t1), t0.max(t1)])
}

/// Whether values run one way (the way from the first to the last), never
/// turning back by more than `tol`.
fn one_way(values: &[f64], tol: f64) -> bool {
    let (Some(&first), Some(&last)) = (values.first(), values.last()) else {
        return true;
    };
    let rising = last >= first;
    let mut best = first;
    for &x in values {
        let back = if rising { best - x } else { x - best };
        if back > tol {
            return false;
        }
        best = if rising { best.max(x) } else { best.min(x) };
    }
    true
}

/// Where a curve (its points in a thread's axis' coordinates: along,
/// across) turns back across the axis between its ends: each turning
/// point's place along the axis and its distance across, refined by the
/// parabola through it and the points either side (a curve's points need
/// not fall on its turning point).
fn turning_points(points: &[[f64; 2]]) -> Vec<(f64, f64)> {
    // The length along the curve to each point.
    let s: Vec<f64> = std::iter::once(0.0)
        .chain(points.windows(2).scan(0.0, |run, w| {
            *run += len2(sub2(w[1], w[0]));
            Some(*run)
        }))
        .collect();
    // The points where the distance across changes; of a run of points at
    // one distance, the first.
    let mut moved: Vec<usize> = Vec::new();
    for (i, q) in points.iter().enumerate() {
        if moved
            .last()
            .is_none_or(|&k| (q[1] - points[k][1]).abs() > 1e-9)
        {
            moved.push(i);
        }
    }
    moved
        .windows(3)
        .filter_map(|w| {
            let (a, b, c) = (w[0], w[1], w[2]);
            let (y0, y1, y2) = (points[a][1], points[b][1], points[c][1]);
            if (y1 - y0) * (y2 - y1) >= 0.0 {
                return None;
            }
            // y = y1 + m·x + k·x² through the three, x from b along the
            // curve: its vertex, where it lies between a and c.
            let (h0, h2) = (s[a] - s[b], s[c] - s[b]);
            let mut at = y1;
            if h0 < 0.0 && h2 > 0.0 {
                let k = ((y2 - y1) / h2 - (y0 - y1) / h0) / (h2 - h0);
                let m = (y0 - y1) / h0 - k * h0;
                if k.abs() > 1e-300 && (h0..=h2).contains(&(-m / (2.0 * k))) {
                    at = y1 - m * m / (4.0 * k);
                }
            }
            Some((points[b][0], at))
        })
        .collect()
}

/// The circle a curve lies on: its centre, its radius and the angle the
/// curve goes round it. A polyline's or a spline's when all its points lie
/// within `tol` of the circle that fits them best; none for a line.
fn circle_of(curve: &ViewCurve, tol: f64) -> Option<(P2, f64, f64)> {
    match curve {
        ViewCurve::Line(..) => None,
        ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        } => Some((*center, *radius, (end - start).abs().min(TAU))),
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
            fitted_circle(points, tol)
        }
    }
}

/// The circle that fits points best (least squares on the circle's
/// equation), if they all lie within `tol` of it: its centre, its radius
/// and the angle the points go round it.
pub(crate) fn fitted_circle(points: &[P2], tol: f64) -> Option<(P2, f64, f64)> {
    if points.len() < 3 {
        return None;
    }
    let n = points.len() as f64;
    let mean = mul2(points.iter().fold([0.0, 0.0], |m, p| add2(m, *p)), 1.0 / n);
    let (mut suu, mut suv, mut svv, mut ru, mut rv) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in points {
        let [u, v] = sub2(*p, mean);
        let rr = u * u + v * v;
        suu += u * u;
        suv += u * v;
        svv += v * v;
        ru += u * rr;
        rv += v * rr;
    }
    let det = suu * svv - suv * suv;
    // Points on a line (or all at one place) fit no circle.
    if det.is_nan() || det <= 1e-12 * suu * svv {
        return None;
    }
    let uc = 0.5 * (ru * svv - rv * suv) / det;
    let vc = 0.5 * (rv * suu - ru * suv) / det;
    let center = add2(mean, [uc, vc]);
    let radius = (uc * uc + vc * vc + (suu + svv) / n).sqrt();
    if points
        .iter()
        .any(|p| (vec2::distance(*p, center) - radius).abs() > tol)
    {
        return None;
    }
    let angle: f64 = points
        .windows(2)
        .map(|w| {
            let (a, b) = (sub2(w[0], center), sub2(w[1], center));
            cross2(a, b).atan2(dot2(a, b)).abs()
        })
        .sum();
    Some((center, radius, angle.min(TAU)))
}

/// In a triangulated view, which gives a helix as straight pieces and
/// arcs: the straight pieces within a thread's outline (`Fate::Piece`)
/// that carry on its lines are left out with them, the others stay. A
/// piece carries them on when it starts on a crest's or a root's radius
/// (`on_radius`) or meets, end to end within `eps`, a line left out or
/// another such piece.
fn joined_pieces(all: &[ViewEdge], fates: &mut [Fate], on_radius: impl Fn(P2) -> bool, eps: f64) {
    let mut nodes = Nodes::new(eps);
    let mut pieces_at: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut ends: Vec<Option<[usize; 2]>> = vec![None; all.len()];
    let mut queue: Vec<usize> = Vec::new();
    for (i, edge) in all.iter().enumerate() {
        let piece = match fates[i] {
            Fate::Gone => false,
            Fate::Piece => true,
            _ => continue,
        };
        let Some([a, b]) = ends_of(&edge.curve) else {
            continue;
        };
        let ids = [nodes.of(a), nodes.of(b)];
        if !piece {
            queue.extend(ids);
            continue;
        }
        ends[i] = Some(ids);
        for id in ids {
            pieces_at.entry(id).or_default().push(i);
        }
        if on_radius(a) || on_radius(b) {
            fates[i] = Fate::Gone;
            queue.extend(ids);
        }
    }
    while let Some(node) = queue.pop() {
        for &i in pieces_at.get(&node).into_iter().flatten() {
            if matches!(fates[i], Fate::Piece) {
                fates[i] = Fate::Gone;
                queue.extend(ends[i].into_iter().flatten());
            }
        }
    }
    for fate in fates.iter_mut() {
        if matches!(fate, Fate::Piece) {
            *fate = Fate::Kept;
        }
    }
}

/// A thread in a view along its axis, about `center`: the diameters where
/// it starts (a taper pipe thread's change over its `length` widens what
/// is left out). When nothing of it is drawn, the circles of its body about
/// its axis tell whether its face does not fit it ([`misfit_end_on`]).
fn end_on(
    edges: &mut Vec<ViewEdge>,
    added: &mut Vec<ViewEdge>,
    center: P2,
    thread: &ThreadInput,
    length: f64,
) -> Option<Misfit> {
    let outer = thread.major / 2.0;
    let inner = thread.minor / 2.0;
    let depth = outer - inner;
    let tol = 0.1 * depth + 1e-6;
    let change = thread.taper.max(0.0) * length / 2.0;
    // The thread's circles lie from its root's radius to its crest's (its
    // helices seen end on). Below an external thread's minor diameter,
    // down to a thread's depth inside it, lies its end chamfer's circle,
    // which the convention leaves out too; inside an internal thread's
    // crests (its minor diameter) the material ends, so what lies there (a
    // narrower bore below a tapped hole) is no line of the thread's and
    // stays (mitcad#1145).
    let from = if thread.internal {
        inner - change - tol
    } else {
        inner - depth - change
    }
    .max(0.0);
    let to = outer + change + tol;
    let radius = |p: &P2| vec2::distance(*p, center);
    let (crest, root) = if thread.internal {
        (inner, outer)
    } else {
        (outer, inner)
    };
    // The visibility of what is left out, near a radius and all told.
    let mut near: [Option<bool>; 2] = [None, None];
    let mut seen: Option<bool> = None;
    let mut kept = Vec::with_capacity(edges.len());
    for edge in edges.drain(..) {
        // Another body's lines stay as the kernel drew them (a nut's
        // bore), and say nothing of the thread.
        if !thread.owns(&edge) {
            kept.push(edge);
            continue;
        }
        let points = dense_points(&edge.curve, depth.max(1e-6), 64);
        // A circle about the axis or a spiral (where the end chamfer cuts
        // the flanks) between those radii: its radius runs one way. A flat's
        // chord across the crest circle dips inside it and stays.
        let radii: Vec<f64> = points.iter().map(radius).collect();
        let inside = radii.iter().all(|r| (from..=to).contains(r)) && one_way(&radii, tol);
        if !inside {
            kept.push(edge);
            continue;
        }
        seen = Some(seen.unwrap_or(false) || edge.visible);
        for (k, at) in [crest, root].into_iter().enumerate() {
            if points.iter().any(|p| (radius(p) - at).abs() <= depth / 2.0) {
                near[k] = Some(near[k].unwrap_or(false) || edge.visible);
            }
        }
    }
    *edges = kept;
    let Some(seen) = seen else {
        return misfit_end_on(edges, center, thread, tol, from..=to);
    };
    // Each circle as what it stands for is seen: behind a nut's face the
    // crests are hidden while its bore shows the bolt's end.
    let crest_seen = near[0].unwrap_or(seen);
    let root_seen = near[1].unwrap_or(crest_seen);
    added.push(ViewEdge {
        visible: crest_seen,
        kind: ViewEdgeKind::Sharp,
        curve: ViewCurve::Arc {
            center,
            radius: crest,
            start: 0.0,
            end: TAU,
        },
        source: thread.pen_source(ViewEdgeKind::Sharp),
    });
    // About three quarters of a circle, open at the upper right and clear
    // of the centre lines.
    added.push(ViewEdge {
        visible: root_seen,
        kind: ViewEdgeKind::ThreadRoot,
        curve: ViewCurve::Arc {
            center,
            radius: root,
            start: ROOT_ARC_DEGREES[0].to_radians(),
            end: ROOT_ARC_DEGREES[1].to_radians(),
        },
        source: thread.pen_source(ViewEdgeKind::ThreadRoot),
    });
    None
}

/// Of a view along a thread's axis that draws nothing of it, what shows
/// that its face does not fit it (mitcad#4628): its body's circles about
/// the axis (within `tol` of `center`) of one radius off the thread's radii
/// that [`end_on`] takes for none of its lines (outside `drawn`), going
/// half the way round or more together; of those, the radius nearest the
/// crest.
fn misfit_end_on(
    edges: &[ViewEdge],
    center: P2,
    thread: &ThreadInput,
    tol: f64,
    drawn: std::ops::RangeInclusive<f64>,
) -> Option<Misfit> {
    let (crest, _) = crest_and_root(thread);
    let mut found: Vec<(f64, f64, &ViewEdge)> = edges
        .iter()
        .filter(|e| thread.owns(e))
        .filter_map(|e| {
            let (c, r, angle) = circle_of(&e.curve, tol)?;
            (vec2::distance(c, center) <= tol
                && !drawn.contains(&r)
                && misfit_radius(thread, r, tol))
            .then_some((r, angle, e))
        })
        .collect();
    found.sort_by(|a, b| (a.0 - crest).abs().total_cmp(&(b.0 - crest).abs()));
    let first = found.first()?.0;
    let group: Vec<&(f64, f64, &ViewEdge)> = found
        .iter()
        .filter(|(r, _, _)| (r - first).abs() <= tol)
        .collect();
    let angle: f64 = group.iter().map(|(_, a, _)| a).sum();
    (angle >= PI - 1e-9).then(|| Misfit {
        measured: 2.0 * group.iter().map(|(r, _, _)| r).sum::<f64>() / group.len() as f64,
        lines: group.iter().map(|(_, _, e)| (*e).clone()).collect(),
    })
}

#[cfg(test)]
#[path = "convention_tests.rs"]
mod tests;
