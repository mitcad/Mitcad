// SPDX-License-Identifier: MIT
//! A flange on several straight edges, its walls mitred where the edges
//! meet (mitcad#1872, GitHub mitcad/Mitcad#337; reference/sheet-metal.md, "A flange on
//! several edges"). Edges that meet none of the others (mitcad#4051) make
//! groups of their own: each chain, loop or lone edge gets its walls, their
//! free ends as a single flange's, in the one feature.
//!
//! Each edge gets one bend and one wall, as a single flange does (bend and
//! wall slot `k` for the `k`-th edge, curves `100 k` on). Where two edges
//! meet, the corner gives each flange a half-space its material keeps to
//! ([`Keep`]): the plane bisecting the corner, half the corner gap off it,
//! or for a wall that runs past the other, the other wall's surfaces. A
//! sheet's walls are cut normal to their surfaces (as a laser cuts), so a
//! wall is cut on the straight line where the half-space's plane meets the
//! one of its two surfaces that reaches further, and a bend ends square
//! where all its material clears the plane. The panel beside a bend that a
//! corner shortens is cut back to the bend's tangent line up to the edge's
//! end (a corner relief of the setback's depth; across a bend there, as a
//! flange's trim goes on through it, mitcad#211); the wall runs past the
//! bend's end to the corner's line (or as far as the corner lets it past
//! the edge's end), its root there free.
//!
//! A free end that meets an existing flange of the sheet across a bend
//! keeps the corner gap short of that flange's wall, which is never cut
//! (mitcad#1877, [`existing_walls`]). The refusals at a corner say what is
//! wrong in words; their places are the walls of the edges that meet there
//! (as the input sheet has them) and the corner, painted on hover
//! (`docs/ui-conventions.md`, "What a message says").
//!
//! Where the rules relieve flange corners (mitcad#2342) a touching corner
//! of two edges of one panel is opened instead (mitcad#2411, [`Opened`]):
//! each bend runs on to the other bend's tangent line, as far as its wall's
//! root covers it, rather than ending where it clears the bisecting plane;
//! the two bends meet at the inner corner of their tangent lines (a Tear),
//! and the rules' Rectangular or Round relief is cut from there
//! (`relief::flange_corner_reliefs`). The walls are mitred as before.
//!
//! Two edge ends that face each other across a corner gap the sheet
//! records ([`crate::sheet::SheetGap`]: a rip of Convert to Sheet Metal,
//! or the gap between two walls of an earlier flange on several edges) are
//! one corner too (mitcad#2098), its point where the two edges' lines come
//! closest; the walls are mitred there exactly as at a touching corner.
//! Each flange on several edges records the gap at each of its corners.
//!
//! A Contour Flange's cross-section of several lines (mitcad#3380) runs
//! along the edges the same way: each edge gets a bend and a wall for each
//! line (bend and wall slot `k + n s` for step `s` of the `k`-th of `n`
//! edges, so the first step keeps a flange's slots). Every later wall and
//! bend keeps to its corner's half-spaces as the first ones do: the same
//! section on both edges of a corner of one face meets on the plane
//! bisecting the corner, so that plane cuts each step (the step's own
//! walls' root lines give its point, which lies on it). A later bend also
//! keeps to the walls on either side of it, so that both cover it; the
//! wall before it carries it on the part of its far end the bend covers
//! (curve `51`), the rest of that end free (`54` before it, `57` after it).
//! Walls of a later step that lie in one plane (the outward lips of a hat
//! section) meet only on the bisecting plane: there a corner whose walls
//! run past each other or end short for a weld bisects them. Trim to Bend
//! and the rules' corner relief open the first bends, at the face.
//!
//! Edges that go on from each other in a line (mitcad#5746, [`runs`]): two
//! picked edges next to each other in a loop of one panel, the second
//! starting where the first ends and running on in its line (a straight
//! side of the sheet split in two, as by a Face joined in the panel's plane
//! whose side continues the panel's), make no corner. They are one edge of
//! the flange: one bend and one wall along all of them, as a flange along a
//! run of boundaries is (mitcad#2117), with no miter and no corner gap
//! between them. The run takes the bend and wall slot of its edge first in
//! the flange's list; the slots of its other edges stay unused.
//!
//! Flat and open hems (mitcad#7348, [`hems`]) meet their own way at an
//! outside corner of one face: each bend runs on to where the two tangent
//! lines cross, and only the legs are cut on the bisecting plane.

use std::f64::consts::{PI, TAU};

use mitcad_vec3::{add, cross, dot, norm, scale, sub};

use super::bends::{
    BendMetrics, Construction, FlangeStep, PortFrame, add_bend_strip, boundary_loop, construction,
    coverage, cut_back, flange_steps, free, kept_span, outline_overreach, outline_overreach_of,
    port_frame, port_frame_between, side, wall_end_frame,
};
use super::*;
use crate::features::sheet_folded::*;
use crate::notice::{FeatureError, NoticePlace, PLACED_TAIL};
use crate::sketch::geometry as g2;

type V3 = [f64; 3];

/// Ends of two edges this close (mm) are one corner.
const MEET: f64 = 1e-3;

/// Where a clipped wall's vertices count as on a line (mm).
const CLIP: f64 = 1e-9;

/// The wall polygon's label of its root line before it is split into the
/// bend's port and the free root beside it.
const ROOT: u32 = u32::MAX;

/// The label of a wall's far end before it is split into the next bend's
/// port and the free end beside it (a cross-section's walls, mitcad#3380).
const FAR: u32 = u32::MAX - 1;

/// A half-space `normal . p >= offset` that the material of one flange's
/// bend or wall keeps to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Keep {
    pub(super) normal: V3,
    pub(super) offset: f64,
}

impl Keep {
    fn flipped(normal: V3, point: V3, gap: f64) -> [Keep; 2] {
        [
            Keep {
                normal,
                offset: dot(normal, point) + gap / 2.0,
            },
            Keep {
                normal: scale(normal, -1.0),
                offset: -dot(normal, point) + gap / 2.0,
            },
        ]
    }
}

/// What one end of an edge's flange keeps to: none at a free end.
#[derive(Debug, Clone, Default)]
struct EndRule {
    /// The end's point (the edge's end on its face's front surface, as the
    /// input sheet has it).
    at: V3,
    mitred: bool,
    bend: Vec<Keep>,
    wall: Vec<Keep>,
    /// At a corner the rules' corner relief opens (mitcad#2411): the
    /// bend's keep of the bisecting plane, which it keeps to unless it may
    /// run further to the other bend's tangent line ([`Opened`]).
    opened: Option<Opened>,
    /// At a Diagonal corner (mitcad#3520, [`Diagonal`]).
    diagonal: Option<Diagonal>,
    /// At a corner of two hems (mitcad#7348): the other bend's side of its
    /// tangent line, which this bend's tangent line keeps to; the leg keeps
    /// `wall`, so its root may end inside the bend.
    folded: Option<Keep>,
    /// Where a refusal about this end paints: the walls that meet there
    /// and the corner (mitcad#1877).
    places: Vec<NoticePlace>,
}

/// An end at a Diagonal corner (mitcad#3520; reference/sheet-metal.md, "Diagonal
/// corners"): the wall ends square to the edge where all of it keeps to
/// `mitre`, and the bend ends on the straight line, in its developed
/// strip, from where its tangent line on the panel ends (keeping to
/// `tangent`, as far as the panel's boundary goes) to the wall's end.
///
/// Walls in one plane (`flat`: lips on the top edges of a tray's walls,
/// mitcad#3560) meet on the bisecting plane, half the gap off it, as such
/// walls always do; the bend then ends where the wall's root does. Across a
/// corner gap (`across`: the lips' edges lie on two walls that keep the
/// gap) the bend also ends, at each angle, where its whole cross-section
/// keeps to `mitre`, where the straight line would carry it further (a lip
/// turned outward, whose bends would pass into each other at the corner).
#[derive(Debug, Clone, Copy)]
struct Diagonal {
    /// The bisecting plane's keep, half the corner gap off it.
    mitre: Keep,
    /// The other bend's side of its tangent line.
    tangent: Keep,
    flat: bool,
    across: bool,
}

/// The bend's end at a corner that the rules' corner relief opens
/// (mitcad#2411; reference/sheet-metal.md, "Corner relief at flange corners"): the bend
/// runs on to the other bend's tangent line, as a flange on the next edge's
/// bend does, rather than ending where all its material clears the
/// bisecting plane; the relief is then cut from there.
#[derive(Debug, Clone, Copy)]
struct Opened {
    /// The bisecting plane's keep, half the corner gap off it.
    mitre: Keep,
    /// The other bend's side of its tangent line, which this bend keeps
    /// out of: the plane through that line square to the panel.
    tangent: Keep,
}

/// The wall of a flange's edge in the input sheet (the side face the edge
/// was picked by): a corner refusal's place.
fn edge_place(edge: &BoundaryRef) -> NoticePlace {
    NoticePlace::face(crate::sheet::pick::wall_name(edge.panel, &edge.curve))
}

/// The front face of a panel or a bend of the input sheet: the wall of an
/// existing flange that a refusal is about.
fn domain_place(domain: SheetDomainRef) -> NoticePlace {
    crate::sheet::wall_place(domain)
}

/// A refusal at a corner (mitcad#1877): `message` in words, `places` (the
/// walls that meet there, the corner) painted on hover.
fn at_corner(message: &str, places: &[NoticePlace]) -> String {
    FeatureError::new(message)
        .with_places(places.iter().cloned())
        .text()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Start,
    End,
}

impl End {
    fn index(self) -> usize {
        match self {
            End::Start => 0,
            End::End => 1,
        }
    }
}

/// An edge's flange as the input sheet places it: the edge along its
/// canonical axial direction `e` from `origin`, and its wall's plane.
struct EdgeGeometry {
    origin: V3,
    e: V3,
    width: f64,
    /// The wall's front frame where the bend starts at the edge's start.
    wall_origin: V3,
    /// The wall's normal from its back surface to its front (`x × y`).
    wall_normal: V3,
    /// Along the wall away from its root (its chart's `x`).
    wall_x: V3,
    thickness: f64,
    /// A point of the bend's tangent line on the panel (front surface) and
    /// the direction across it into the bend, in the panel's plane
    /// (mitcad#2411).
    tangent_line: V3,
    into_bend: V3,
    /// The flange's bend where it starts at the edge's start (none for an
    /// existing wall, [`flat_wall`]): with the wall, the section
    /// [`walls_beside`] carries along the edge (mitcad#2445).
    bend: Option<CylinderEmbedding>,
}

/// The bends and walls of a flange's steps on the edge whose frame is
/// `frame`, as if each ran along the whole edge from its start: step `s`'s
/// bend and wall (its moving embedding), its axial coordinate the edge's
/// from the edge's start. The first bend's tangent line lies `tangent` off
/// the edge; each later bend starts at the far end of the wall before it,
/// `walls[s - 1]` long.
pub(super) fn section_chain(
    frame: &PortFrame,
    tangent: f64,
    metrics: &[BendMetrics],
    walls: &[f64],
) -> Result<Vec<Construction>, String> {
    let mut out: Vec<Construction> = Vec::with_capacity(metrics.len());
    for (s, m) in metrics.iter().enumerate() {
        let built = match out.last() {
            None => construction(frame, tangent, 0.0, m),
            Some(before) => {
                let far = wall_end_frame(&before.moving, walls[s - 1], frame.width)?;
                construction(&far, 0.0, 0.0, m)
            }
        };
        out.push(built);
    }
    Ok(out)
}

impl EdgeGeometry {
    fn new(
        state: &SheetState,
        edge: &BoundaryRef,
        tangent: f64,
        metrics: &BendMetrics,
    ) -> Result<Self, String> {
        let mut chain = Self::chain(state, edge, tangent, std::slice::from_ref(metrics), &[0.0])?;
        Ok(chain.remove(0))
    }
    /// The geometry of each step of a flange's section on `edge`
    /// (mitcad#3380): step `s`'s bend and wall where they start at the
    /// edge's start ([`section_chain`]). The tangent line and the direction
    /// into the bend are the first bend's on the panel (a later step's are
    /// those of its bend on the wall before it; only the first's are
    /// asked).
    fn chain(
        state: &SheetState,
        edge: &BoundaryRef,
        tangent: f64,
        metrics: &[BendMetrics],
        walls: &[f64],
    ) -> Result<Vec<Self>, String> {
        let frame = port_frame(state, edge)?;
        Self::chain_on(&frame, tangent, metrics, walls)
    }
    /// [`Self::chain`] on the edge whose port frame is `frame` (a straight
    /// run of edges, mitcad#5746).
    fn chain_on(
        frame: &PortFrame,
        tangent: f64,
        metrics: &[BendMetrics],
        walls: &[f64],
    ) -> Result<Vec<Self>, String> {
        let built = section_chain(frame, tangent, metrics, walls)?;
        let mut out = Vec::with_capacity(built.len());
        for (s, step) in built.iter().enumerate() {
            let SheetEmbedding::Plane { front_frame, .. } = &step.moving else {
                return Err("a flange's wall is not planar".into());
            };
            let (tangent_line, into_bend) = if s == 0 {
                (add(frame.origin, scale(frame.m, tangent)), frame.m)
            } else {
                let far = wall_end_frame(&built[s - 1].moving, walls[s - 1], frame.width)?;
                (far.origin, far.m)
            };
            out.push(Self {
                origin: frame.origin,
                e: frame.e,
                width: frame.width,
                wall_origin: front_frame.origin,
                wall_normal: cross(front_frame.x_axis, front_frame.y_axis),
                wall_x: front_frame.x_axis,
                thickness: metrics[s].thickness,
                tangent_line,
                into_bend,
                bend: Some(step.cylinder.clone()),
            });
        }
        Ok(out)
    }
    /// Points of the flange's cross-section at the edge's end `end`, on
    /// both surfaces and in the middle of the thickness: across its bend,
    /// and along its wall of `length` (mitcad#2445).
    fn section(&self, end: End, length: f64) -> Vec<V3> {
        let shift = match end {
            End::Start => [0.0; 3],
            End::End => scale(self.e, self.width),
        };
        let t = self.thickness;
        let mut points = Vec::new();
        if let Some(c) = &self.bend {
            for i in 0..=8 {
                let theta = c.angle_extent * f64::from(i) / 8.0;
                let radial = add(
                    scale(c.radial_start, theta.cos()),
                    scale(c.angular_direction, theta.sin()),
                );
                for depth in [0.0, 0.5, 1.0] {
                    points.push(add(c.centre, scale(radial, c.inside_radius + depth * t)));
                }
            }
        }
        for i in 0..=4 {
            let along = add(
                self.wall_origin,
                scale(self.wall_x, length * f64::from(i) / 4.0),
            );
            for depth in [0.0, 0.5, 1.0] {
                points.push(sub(along, scale(self.wall_normal, depth * t)));
            }
        }
        points.into_iter().map(|p| add(p, shift)).collect()
    }
    /// The keep of another edge's bend that stays out of this one's: on
    /// the panel's side of the plane through this bend's tangent line,
    /// square to the panel (mitcad#2411). A bend of up to a half turn
    /// lies wholly on the other side.
    fn tangent_keep(&self) -> Keep {
        Keep {
            normal: scale(self.into_bend, -1.0),
            offset: -dot(self.into_bend, self.tangent_line),
        }
    }
    fn point(&self, end: End) -> V3 {
        match end {
            End::Start => self.origin,
            End::End => add(self.origin, scale(self.e, self.width)),
        }
    }
    /// Along the edge away from its end `end`.
    fn away(&self, end: End) -> V3 {
        match end {
            End::Start => self.e,
            End::End => scale(self.e, -1.0),
        }
    }
    /// A point of the wall's root line in the middle of its thickness.
    fn root(&self) -> V3 {
        sub(
            self.wall_origin,
            scale(self.wall_normal, self.thickness / 2.0),
        )
    }
    /// The wall's slab along `s` (± its normal): its least and greatest
    /// `s . p`.
    fn slab(&self, s: V3) -> [f64; 2] {
        let middle = dot(s, self.root());
        [middle - self.thickness / 2.0, middle + self.thickness / 2.0]
    }
}

/// Two edges whose ends meet: edge `edges[0]` at its end `ends[0]` and so on.
#[derive(Debug, Clone, Copy)]
struct Corner {
    edges: [usize; 2],
    ends: [End; 2],
    /// Whether the ends face each other across a recorded corner gap
    /// (mitcad#2098) rather than touch.
    gap: bool,
}

/// An edge of a flange as [`corners`] reads it: its panel, its two ends
/// and its direction.
#[derive(Debug, Clone, Copy)]
struct EdgeEnds {
    panel: PanelId,
    points: [V3; 2],
    e: V3,
}

impl EdgeEnds {
    /// The ends of one edge (the flange itself reads its edges by run,
    /// [`Self::of_run`]).
    #[cfg(test)]
    fn of(state: &SheetState, edge: &BoundaryRef) -> Result<Self, String> {
        let frame = port_frame(state, edge)?;
        Ok(Self {
            panel: edge.panel,
            points: [frame.origin, add(frame.origin, scale(frame.e, frame.width))],
            e: frame.e,
        })
    }
    /// [`Self::of`] the flange's edge made of `members` ([`runs`],
    /// mitcad#5746): one edge, or a straight run of edges.
    fn of_run(state: &SheetState, members: &[&BoundaryRef]) -> Result<Self, String> {
        let [first, ..] = members else {
            return Err("a flange's edge has no boundary".into());
        };
        let frame = edge_frame(state, members)?;
        Ok(Self {
            panel: first.panel,
            points: [frame.origin, add(frame.origin, scale(frame.e, frame.width))],
            e: frame.e,
        })
    }
}

/// Whether the edge `b` goes on from the edge `a` in a line (mitcad#5746):
/// both of one panel, `b` next after `a` in one loop of it, starting where
/// `a` ends and running on in `a`'s direction on its line.
fn goes_on(state: &SheetState, a: &BoundaryRef, b: &BoundaryRef) -> bool {
    if a.panel != b.panel {
        return false;
    }
    let (Ok((edges, i)), Ok((others, j))) = (boundary_loop(state, a), boundary_loop(state, b))
    else {
        return false;
    };
    let n = edges.len();
    std::ptr::eq(edges.as_ptr(), others.as_ptr())
        && n > 1
        && j == (i + 1) % n
        && super::sides::continues(&edges[i], &edges[j]).is_some()
}

/// The flange's edges grouped by the straight runs they make (mitcad#5746):
/// edges that go on from each other in a line ([`goes_on`]) are one group,
/// in their order along the line; every other edge is a group of its own.
/// The groups come in the order of their first edge in `edges`, so each
/// group's smallest index is the bend and wall slot of its flange.
fn runs(state: &SheetState, edges: &[&BoundaryRef]) -> Vec<Vec<usize>> {
    let n = edges.len();
    let next: Vec<Option<usize>> = (0..n)
        .map(|i| (0..n).find(|&j| j != i && goes_on(state, edges[i], edges[j])))
        .collect();
    let mut taken = vec![false; n];
    let mut groups = Vec::new();
    for i in 0..n {
        if taken[i] {
            continue;
        }
        // Back to the run's first edge, then along the run.
        let mut first = i;
        for _ in 0..n {
            match (0..n).find(|&b| next[b] == Some(first)) {
                Some(b) if b != i && !taken[b] => first = b,
                _ => break,
            }
        }
        let mut group = Vec::new();
        let mut at = Some(first);
        while let Some(k) = at {
            if taken[k] {
                break;
            }
            taken[k] = true;
            group.push(k);
            at = next[k];
        }
        groups.push(group);
    }
    groups
}

/// What [`grouped`] gives.
type Grouped<'a> = (Vec<Vec<&'a BoundaryRef>>, Vec<usize>, Vec<usize>);

/// The flange's edges by run ([`runs`], mitcad#5746): each group's
/// boundaries, each group's slot (its smallest index in `edges`), and the
/// group of each of `edges`.
fn grouped<'a>(state: &SheetState, edges: &[&'a BoundaryRef]) -> Grouped<'a> {
    let groups = runs(state, edges);
    let members = groups
        .iter()
        .map(|g| g.iter().map(|&i| edges[i]).collect())
        .collect();
    let slots = groups
        .iter()
        .map(|g| g.iter().copied().min().unwrap_or(0))
        .collect();
    let mut group_of = vec![0; edges.len()];
    for (k, g) in groups.iter().enumerate() {
        for &i in g {
            group_of[i] = k;
        }
    }
    (members, slots, group_of)
}

/// The port frame of the flange's edge made of `members` (mitcad#5746):
/// one edge's, or that of the straight run of edges that go on from each
/// other in a line ([`runs`]), from where the run starts to where it ends
/// as the sheet now has them, in the first edge's direction.
fn edge_frame(state: &SheetState, members: &[&BoundaryRef]) -> Result<PortFrame, String> {
    let [first, rest @ ..] = members else {
        return Err("a flange's edge has no boundary".into());
    };
    if rest.is_empty() {
        return port_frame(state, first);
    }
    let (a, b) = line(boundary(state, first)?)?;
    let dir = g2::unit(g2::sub(b, a));
    let (mut lo, mut hi) = ((0.0, a), (g2::dot(g2::sub(b, a), dir), b));
    for member in rest {
        // (A member an earlier corner of the flange cut away adds nothing.)
        let Ok((p, q)) = boundary(state, member).and_then(line) else {
            continue;
        };
        for x in [p, q] {
            let t = g2::dot(g2::sub(x, a), dir);
            if t < lo.0 {
                lo = (t, x);
            }
            if t > hi.0 {
                hi = (t, x);
            }
        }
    }
    port_frame_between(state, first, lo.1, hi.1)
}

/// [`outline_overreach`] at the ends of the flange's edge made of
/// `members`: one edge's, or its straight run's (mitcad#5746).
fn edge_overreach(
    state: &SheetState,
    members: &[&BoundaryRef],
    frame: &PortFrame,
    tangent: f64,
) -> Result<(f64, f64), String> {
    let [first, rest @ ..] = members else {
        return Ok((0.0, 0.0));
    };
    if rest.is_empty() {
        return outline_overreach(state, first, frame, tangent);
    }
    let positions: Vec<usize> = members
        .iter()
        .filter_map(|m| boundary_loop(state, m).ok().map(|(_, at)| at))
        .collect();
    outline_overreach_of(state, first, frame, tangent, &positions)
}

/// `d` with its corners' own miters naming the flange's edges by group
/// (`group_of` each listed edge's, [`grouped`], mitcad#5746). A miter
/// between two edges of one run names no corner and is left out; one that
/// names an edge the flange does not have keeps naming none.
fn by_runs(d: &SheetFlangeDef<f64>, group_of: &[usize]) -> SheetFlangeDef<f64> {
    let mut out = d.clone();
    let group = |e: u32| {
        group_of
            .get(e as usize)
            .and_then(|&k| u32::try_from(k).ok())
            .unwrap_or(u32::MAX)
    };
    out.corner_miters = d
        .corner_miters
        .iter()
        .filter_map(|c| {
            let edges = c.edges.map(group);
            (edges[0] != edges[1] || edges[0] == u32::MAX)
                .then_some(SheetMiterCorner { edges, ..*c })
        })
        .collect();
    out
}

/// Where a point lies on a bend's tangent line: its axial coordinate and
/// whether on the moving line.
struct SeamPoint {
    v: f64,
    moving: bool,
}

/// The point on one of a bend's two tangent lines (either surface), or none.
fn on_seam(c: &CylinderEmbedding, thickness: f64, p: V3) -> Option<SeamPoint> {
    let d = sub(p, c.centre);
    let v = dot(d, c.axis);
    let w = sub(d, scale(c.axis, v));
    let rho = norm(w);
    if rho < c.inside_radius - MEET || rho > c.inside_radius + thickness + MEET {
        return None;
    }
    let theta = dot(w, c.angular_direction).atan2(dot(w, c.radial_start));
    let theta = if theta < 0.0 { theta + TAU } else { theta };
    let tolerance = MEET / rho.max(MEET);
    let stationary = theta <= tolerance || theta >= TAU - tolerance;
    let moving = (theta - c.angle_extent).abs() <= tolerance;
    (stationary != moving).then_some(SeamPoint { v, moving })
}

/// Whether two edge ends meet: at one point, or across the side of a bend
/// between their faces (one on each tangent line, at the same place along
/// the bend).
fn meet(state: &SheetState, thickness: f64, p: V3, q: V3) -> bool {
    if norm(sub(p, q)) <= MEET {
        return true;
    }
    state.bends.iter().any(|b| {
        match (
            on_seam(&b.folded_embedding, thickness, p),
            on_seam(&b.folded_embedding, thickness, q),
        ) {
            (Some(a), Some(c)) => a.moving != c.moving && (a.v - c.v).abs() <= MEET,
            _ => false,
        }
    })
}

/// Whether the end `p` of an edge on panel `a` and the end `q` of an edge
/// on panel `b` face each other across a corner gap the sheet records
/// (mitcad#2098): the two panels are the gap's, and both ends lie at the
/// same place of the gap's corner line, each no further from it than the
/// gap and the sheet's thickness twice over (an end on a panel cut at the
/// gap lies on its cut, on either surface). The gap itself is never
/// guessed from the ends' distance.
fn across_gap(
    state: &SheetState,
    thickness: f64,
    (a, p): (PanelId, V3),
    (b, q): (PanelId, V3),
) -> bool {
    a != b
        && state.gaps.iter().any(|gap| {
            if gap.panels != [a, b] && gap.panels != [b, a] {
                return false;
            }
            let [start, end] = gap.line;
            let along = sub(end, start);
            let length = norm(along);
            if length <= MEET {
                return false;
            }
            let u = scale(along, 1.0 / length);
            let bound = gap.width.max(0.0) + 2.0 * thickness + MEET;
            let at = |x: V3| {
                let d = sub(x, start);
                let v = dot(d, u);
                let off = norm(sub(d, scale(u, v)));
                (v >= -bound && v <= length + bound && off <= bound).then_some(v)
            };
            match (at(p), at(q)) {
                (Some(v), Some(w)) => (v - w).abs() <= bound,
                _ => false,
            }
        })
}

/// The middle of the shortest segment between two lines, or none when
/// they are parallel.
fn closest(p: V3, d: V3, q: V3, f: V3) -> Option<V3> {
    let w = sub(p, q);
    let b = dot(d, f);
    let denominator = 1.0 - b * b;
    if denominator < 1e-12 {
        return None;
    }
    let (dd, ff) = (dot(d, w), dot(f, w));
    let s = (b * ff - dd) / denominator;
    let t = (ff - b * dd) / denominator;
    Some(scale(add(add(p, scale(d, s)), add(q, scale(f, t))), 0.5))
}

/// The corners of the flange's edges, each given by its two ends (by the
/// edge's start and end, [`End`]): each pair of ends that meet, or that
/// face each other across a recorded corner gap (mitcad#2098). Each end
/// meets at most one other; more refuse the set in words, with the walls of
/// `edges` that meet there and the corner as its places. Edges that meet
/// none of the others are not refused (mitcad#4051): each chain, loop or
/// lone edge gets walls of its own, its free ends as a single flange's.
fn corners(
    state: &SheetState,
    thickness: f64,
    ends: &[EdgeEnds],
    edges: &[&BoundaryRef],
) -> Result<Vec<Corner>, String> {
    let mut found = Vec::new();
    for i in 0..ends.len() {
        for j in i + 1..ends.len() {
            for a in [End::Start, End::End] {
                for b in [End::Start, End::End] {
                    let (p, q) = (ends[i].points[a.index()], ends[j].points[b.index()]);
                    let touching = meet(state, thickness, p, q);
                    if touching
                        || across_gap(state, thickness, (ends[i].panel, p), (ends[j].panel, q))
                    {
                        found.push(Corner {
                            edges: [i, j],
                            ends: [a, b],
                            gap: !touching,
                        });
                    }
                }
            }
        }
    }
    let mut used = vec![[0_usize; 2]; ends.len()];
    for c in &found {
        for (edge, end) in c.edges.iter().zip(c.ends) {
            used[*edge][end.index()] += 1;
        }
    }
    let crowded = used.iter().enumerate().find_map(|(edge, counts)| {
        [End::Start, End::End]
            .into_iter()
            .find(|end| counts[end.index()] > 1)
            .map(|end| (edge, end))
    });
    if let Some((edge, end)) = crowded {
        // The edges whose ends meet there, and the corner.
        let mut at: Vec<usize> = vec![edge];
        for c in &found {
            for (k, side) in [(0, 1), (1, 0)] {
                if c.edges[k] == edge && c.ends[k] == end && !at.contains(&c.edges[side]) {
                    at.push(c.edges[side]);
                }
            }
        }
        let mut places: Vec<NoticePlace> = at
            .iter()
            .filter_map(|k| edges.get(*k).copied())
            .map(edge_place)
            .collect();
        places.push(NoticePlace::point(ends[edge].points[end.index()]));
        return Err(at_corner(
            "More than two of the flange's edges meet at one corner; at a corner two walls meet, \
             so leave out the edges that would make a third.",
            &places,
        ));
    }
    Ok(found)
}

/// Whether the edges make several groups that meet none of each other
/// (mitcad#4051): chains, loops or lone edges, each with walls of its own.
fn apart(count: usize, found: &[Corner]) -> bool {
    if count < 2 {
        return false;
    }
    let mut reached = vec![false; count];
    reached[0] = true;
    let mut grew = true;
    while grew {
        grew = false;
        for c in found {
            let [a, b] = c.edges;
            if reached[a] != reached[b] {
                reached[a] = true;
                reached[b] = true;
                grew = true;
            }
        }
    }
    reached.contains(&false)
}

/// Where the corner `c` of the edges `ends` is: the middle of their two
/// ends (on the front surface, as the sheet has them); across a corner gap
/// (mitcad#2098) where the two edges' lines come closest, the gap's corner.
fn corner_point(ends: &[EdgeEnds], c: &Corner) -> V3 {
    let [i, j] = c.edges;
    let (p, q) = (
        ends[i].points[c.ends[0].index()],
        ends[j].points[c.ends[1].index()],
    );
    let middle = scale(add(p, q), 0.5);
    if !c.gap {
        return middle;
    }
    closest(p, ends[i].e, q, ends[j].e).unwrap_or(middle)
}

/// The corners a flange on `edges` of the sheet `state` would have (the
/// `sheet_flange_corners` query, mitcad#1877: the Flange panel's Corners
/// map a picked corner to its two edges): each pair of edges that meet, by
/// their indices in `edges`, and where ([`corner_point`]). Edges that go on
/// from each other in a line make no corner (mitcad#5746): their run is
/// one edge, named by its first index in `edges`.
pub(crate) fn edge_corners(
    state: &SheetState,
    thickness: f64,
    edges: &[BoundaryRef],
) -> Result<Vec<([usize; 2], V3)>, String> {
    let all: Vec<&BoundaryRef> = edges.iter().collect();
    let (members, slots, _) = grouped(state, &all);
    let ends = members
        .iter()
        .map(|m| EdgeEnds::of_run(state, m))
        .collect::<Result<Vec<_>, String>>()?;
    let refs: Vec<&BoundaryRef> = members.iter().map(|m| m[0]).collect();
    Ok(corners(state, thickness, &ends, &refs)?
        .into_iter()
        .map(|c| (c.edges.map(|k| slots[k]), corner_point(&ends, &c)))
        .collect())
}

/// The miter of the corner between edges `a` and `b`.
fn miter_of(d: &SheetFlangeDef<f64>, a: usize, b: usize) -> SheetMiter {
    d.corner_miters
        .iter()
        .find(|c| {
            let [x, y] = c.edges.map(|e| e as usize);
            (x, y) == (a, b) || (x, y) == (b, a)
        })
        .map_or(d.miter.unwrap_or_default(), |c| c.miter)
}

/// The shape of the corner between edges `a` and `b` (mitcad#3125).
fn shape_of(d: &SheetFlangeDef<f64>, a: usize, b: usize) -> SheetCornerShape {
    d.corner_miters
        .iter()
        .find(|c| {
            let [x, y] = c.edges.map(|e| e as usize);
            (x, y) == (a, b) || (x, y) == (b, a)
        })
        .and_then(|c| c.shape)
        .unwrap_or(d.corner_shape.unwrap_or_default())
}

/// Whether two walls lie in one plane (their slabs coincide).
fn coplanar(a: &EdgeGeometry, b: &EdgeGeometry) -> bool {
    norm(cross(a.wall_normal, b.wall_normal)) < 1e-9
        && dot(a.wall_normal, sub(b.root(), a.root())).abs() < 1e-6
}

/// The keep of a wall that ends `gap` short of the wall `other`'s surface
/// it comes to, moving `along` (towards the corner), or none when the
/// wall runs beside the other.
fn short_of(other: &EdgeGeometry, along: V3, gap: f64) -> Option<Keep> {
    let n = other.wall_normal;
    let s = dot(n, along);
    if s.abs() < 1e-6 {
        return None;
    }
    let s = if s > 0.0 { n } else { scale(n, -1.0) };
    let near = other.slab(s)[0];
    Some(Keep {
        normal: scale(s, -1.0),
        offset: -(near - gap),
    })
}

/// The point of a corner's bisecting plane: where the two walls' root
/// lines come closest, or across from `vertex` on them when they are
/// parallel.
fn mitre_point(gi: &EdgeGeometry, gj: &EdgeGeometry, vertex: V3) -> V3 {
    closest(gi.root(), gi.e, gj.root(), gj.e).unwrap_or_else(|| {
        let on = |g: &EdgeGeometry| add(g.root(), scale(g.e, dot(sub(vertex, g.root()), g.e)));
        scale(add(on(gi), on(gj)), 0.5)
    })
}

/// The corner gap a flange records between the walls of the edges
/// `c.edges` (mitcad#2098): its line in the bisecting plane, along the
/// walls from where their roots meet, as far as a wall reaches (`reach`).
fn corner_gap(
    uid: FeatureUid,
    geometry: &[EdgeGeometry],
    ends: &[EdgeEnds],
    c: &Corner,
    (gap, reach): (f64, f64),
) -> Option<crate::sheet::SheetGap> {
    let [i, j] = c.edges;
    let line = gap_line(
        (&geometry[i], c.ends[0]),
        (&geometry[j], c.ends[1]),
        corner_point(ends, c),
        reach,
    )?;
    Some(crate::sheet::SheetGap {
        panels: c.edges.map(|k| PanelId {
            feature: uid,
            slot: k as u32,
        }),
        line,
        width: gap,
    })
}

/// The line of the gap between two walls that meet at `vertex`, each given
/// by its edge and the end it meets the other at ([`corner_gap`]).
fn gap_line(
    (gi, end_i): (&EdgeGeometry, End),
    (gj, end_j): (&EdgeGeometry, End),
    vertex: V3,
    reach: f64,
) -> Option<[V3; 2]> {
    let difference = sub(gi.away(end_i), gj.away(end_j));
    let length = norm(difference);
    if length < 1e-9 {
        return None;
    }
    let n = scale(difference, 1.0 / length);
    let point = mitre_point(gi, gj, vertex);
    // In the bisecting plane and in the wall's plane (where the two walls
    // lie in one plane, the line between them).
    let mut along = cross(n, gi.wall_normal);
    let size = norm(along);
    along = if size < 1e-9 {
        gi.wall_x
    } else {
        scale(along, 1.0 / size)
    };
    if dot(along, gi.wall_x) < 0.0 {
        along = scale(along, -1.0);
    }
    Some([point, add(point, scale(along, reach))])
}

/// Whether two bends of one panel leave it on either side of the corner
/// their edges meet at: an outside corner, which the panel fills.
fn outside_corner((gi, end_i): (&EdgeGeometry, End), (gj, end_j): (&EdgeGeometry, End)) -> bool {
    let toward = |g: &EdgeGeometry, end: End| scale(g.away(end), -1.0);
    dot(gj.into_bend, toward(gi, end_i)) > 1e-6 && dot(gi.into_bend, toward(gj, end_j)) > 1e-6
}

/// The keeps of each edge's two ends from the corners between the edges
/// (`edges` the flange's edges, for the places of a refusal); `opened` says
/// of each corner whether the rules' corner relief opens it (mitcad#2411),
/// `folded` whether two hems meet there (mitcad#7348).
/// `geometry` is one step of the section on each edge: the first, or a
/// `later` one (mitcad#3380), whose walls in one plane are bisected
/// whatever the corner's miter and shape.
#[allow(clippy::too_many_arguments)]
fn corner_rules(
    d: &SheetFlangeDef<f64>,
    edges: &[&BoundaryRef],
    geometry: &[EdgeGeometry],
    ends: &[EdgeEnds],
    corners: &[Corner],
    opened: &[bool],
    folded: &[bool],
    gap: f64,
    rules: &mut [[EndRule; 2]],
    later: bool,
) -> Result<(), String> {
    for ((c, &open), &hem) in corners.iter().zip(opened).zip(folded) {
        let [i, j] = c.edges;
        let (gi, gj) = (&geometry[i], &geometry[j]);
        let (ui, uj) = (gi.away(c.ends[0]), gj.away(c.ends[1]));
        // The corner's place: across a gap, the gap's corner (mitcad#2098).
        let vertex = corner_point(ends, c);
        // Where a refusal about this corner paints: both walls, the corner.
        let places = vec![
            edge_place(edges[i]),
            edge_place(edges[j]),
            NoticePlace::point(vertex),
        ];
        let difference = sub(ui, uj);
        let length = norm(difference);
        if length < 1e-9 {
            return Err(at_corner(
                "Two of the flange's edges meet running the same way from their corner; a corner \
                 joins edges that leave it in different directions.",
                &places,
            ));
        }
        let n = scale(difference, 1.0 / length);
        let point = mitre_point(gi, gj, vertex);
        let [keep_i, keep_j] = Keep::flipped(n, point, gap);
        let flat = coplanar(gi, gj);
        let (ri, rj) = (c.ends[0].index(), c.ends[1].index());
        rules[i][ri].mitred = true;
        rules[j][rj].mitred = true;
        rules[i][ri].places.extend(places.iter().cloned());
        rules[j][rj].places.extend(places.iter().cloned());
        // Two hems (mitcad#7348): each bend's tangent line runs on to the
        // other's, and the legs are cut on the bisecting plane.
        if hem {
            if shape_of(d, i, j) != SheetCornerShape::Miter
                || miter_of(d, i, j) != SheetMiter::Bisect
            {
                return Err(at_corner(
                    "Two hems that meet at a corner are mitered on the line that halves it; choose \
                     Bisect as the Miter and Miter as the Corner Shape.",
                    &places,
                ));
            }
            if gap <= TOLERANCE {
                return Err(at_corner(hems::NEEDS_GAP, &places));
            }
            rules[i][ri].wall.push(keep_i);
            rules[j][rj].wall.push(keep_j);
            rules[i][ri].folded = Some(gj.tangent_keep());
            rules[j][rj].folded = Some(gi.tangent_keep());
            continue;
        }
        // A Diagonal corner (mitcad#3520): each wall ends square where all
        // of it clears the bisecting plane, half the gap off it, and each
        // bend ends on the straight line in its strip from where its
        // tangent line ends to its wall's end (`edge_flange`).
        if !(later && flat) && shape_of(d, i, j) == SheetCornerShape::Diagonal {
            if later {
                return Err(at_corner(
                    "A Diagonal corner is for a flange with one bend on each edge; choose another \
                     shape for that corner.",
                    &places,
                ));
            }
            if gap <= TOLERANCE {
                return Err(at_corner(
                    "A Diagonal corner needs a Corner Gap above 0; at 0 the walls would touch \
                     along a line.",
                    &places,
                ));
            }
            // Walls in one plane meet on the bisecting plane (mitcad#3560).
            if flat {
                rules[i][ri].wall.push(keep_i);
                rules[j][rj].wall.push(keep_j);
            }
            rules[i][ri].diagonal = Some(Diagonal {
                mitre: keep_i,
                tangent: gj.tangent_keep(),
                flat,
                across: c.gap,
            });
            rules[j][rj].diagonal = Some(Diagonal {
                mitre: keep_j,
                tangent: gi.tangent_keep(),
                flat,
                across: c.gap,
            });
            continue;
        }
        // A Trim Walls to Bend corner (mitcad#4385): each wall and its bend
        // keep to the panel's side of the plane through the other bend's
        // tangent line, square to the panel; nothing is mitred (`mitred`
        // checks that the corner opens so).
        if shape_of(d, i, j) == SheetCornerShape::TrimWallsToBend {
            if later {
                return Err(at_corner(
                    "A Trim Walls to Bend corner is for a flange with one bend on each edge; \
                     choose another shape for that corner.",
                    &places,
                ));
            }
            let (to_j, to_i) = (gj.tangent_keep(), gi.tangent_keep());
            rules[i][ri].wall.push(to_j);
            rules[i][ri].bend.push(to_j);
            rules[j][rj].wall.push(to_i);
            rules[j][rj].bend.push(to_i);
            continue;
        }
        // The bends clear the bisecting plane; where the rules' corner
        // relief opens the corner, each may run on to the other's tangent
        // line instead (mitcad#2411).
        if open {
            rules[i][ri].opened = Some(Opened {
                mitre: keep_i,
                tangent: gj.tangent_keep(),
            });
            rules[j][rj].opened = Some(Opened {
                mitre: keep_j,
                tangent: gi.tangent_keep(),
            });
        } else {
            rules[i][ri].bend.push(keep_i);
            rules[j][rj].bend.push(keep_j);
        }
        // A later step's walls in one plane meet only on the bisecting
        // plane (mitcad#3380).
        let (miter, shape) = if later && flat {
            (SheetMiter::Bisect, SheetCornerShape::Miter)
        } else {
            (miter_of(d, i, j), shape_of(d, i, j))
        };
        // A weld gap corner (mitcad#3125): each wall, and its bend, ends
        // the corner gap short of the other wall's inner surface; the outer
        // corner stays open for a weld.
        if shape == SheetCornerShape::WeldGap {
            if flat {
                return Err(at_corner(
                    "Walls of the flange that lie in one plane leave no corner to weld; choose \
                     another shape for that corner.",
                    &places,
                ));
            }
            if gap <= TOLERANCE {
                return Err(at_corner(
                    "A Weld Gap corner needs a Corner Gap above 0; at 0 the walls would touch \
                     along a line.",
                    &places,
                ));
            }
            let beside = || {
                at_corner(
                    "These two walls of the flange run side by side at their corner, so they \
                     leave no gap to weld; choose another shape for that corner.",
                    &places,
                )
            };
            let short_i = short_of(gj, scale(ui, -1.0), gap).ok_or_else(beside)?;
            let short_j = short_of(gi, scale(uj, -1.0), gap).ok_or_else(beside)?;
            rules[i][ri].wall.push(short_i);
            rules[i][ri].bend.push(short_i);
            rules[j][rj].wall.push(short_j);
            rules[j][rj].bend.push(short_j);
            continue;
        }
        if miter == SheetMiter::Bisect {
            if flat && gap <= TOLERANCE {
                return Err(at_corner(
                    "Walls of the flange that lie in one plane need a Corner Gap above 0 where they \
                     meet; at 0 they would touch over their cut faces.",
                    &places,
                ));
            }
            rules[i][ri].wall.push(keep_i);
            rules[j][rj].wall.push(keep_j);
            continue;
        }
        if flat {
            return Err(at_corner(
                "Walls of the flange that lie in one plane meet only by a bisecting miter; choose \
                 Bisect for that corner.",
                &places,
            ));
        }
        if gap <= TOLERANCE {
            return Err(at_corner(
                "A corner where one wall runs past the other needs a Corner Gap above 0; walls that \
                 touch over a face cannot make one sound body.",
                &places,
            ));
        }
        // The passing wall `p` runs on to the far surface of the other
        // wall `q`; `q` ends the gap short of `p`'s near surface.
        let (p, q) = if miter == SheetMiter::EarlierRunsPast {
            ((i, ri, ui), (j, rj, uj))
        } else {
            ((j, rj, uj), (i, ri, ui))
        };
        let beside = || {
            at_corner(
                "These two walls of the flange run side by side at their corner, so neither can \
                 run past the other; choose Bisect for that corner.",
                &places,
            )
        };
        let far = short_of(&geometry[q.0], scale(p.2, -1.0), 0.0).ok_or_else(beside)?;
        // (`short_of` gives the near surface; the far one is a thickness on.)
        let far = Keep {
            normal: far.normal,
            offset: far.offset - geometry[q.0].thickness,
        };
        let short = short_of(&geometry[p.0], scale(q.2, -1.0), gap).ok_or_else(beside)?;
        rules[p.0][p.1].wall.push(far);
        rules[q.0][q.1].wall.push(short);
        rules[q.0][q.1].bend.push(short);
    }
    Ok(())
}

/// A flat wall of the sheet as an edge's flange would place it (for
/// [`short_of`]), with its chart; none when it is not flat.
fn flat_wall(
    state: &SheetState,
    wall: PanelId,
    thickness: f64,
) -> Option<(EdgeGeometry, &SheetPatch)> {
    let patch = state
        .charts
        .iter()
        .find(|p| p.domain == SheetDomainRef::Panel(wall))?;
    let (frame, parity) = plane(patch).ok()?;
    let normal = frame.normal();
    let geometry = EdgeGeometry {
        origin: frame.origin,
        e: frame.x_axis,
        width: 0.0,
        // The front surface, the back a thickness along `-normal`.
        wall_origin: frame.origin,
        wall_normal: scale(normal, -parity.sign()),
        wall_x: frame.y_axis,
        thickness,
        // (No bend of this flange: never asked.)
        tangent_line: frame.origin,
        into_bend: [0.0; 3],
        bend: None,
    };
    Some((geometry, patch))
}

/// The keeps of the free end `end` of the flange's edge `edge` (on the
/// panel `panel`) where the flange would pass into a flat wall of the sheet
/// that stands across the edge's line beside the end, no bend between
/// them (mitcad#2445): a lip on the top edge of a tray's wall, folded in
/// over the tray, meets the walls at the tray's ends. The flange's
/// cross-section at the end ([`EdgeGeometry::section`]), carried along the
/// edge towards the end, comes to the other wall's near surface inside its
/// material (not on its outline) before it has gone on past the end, or
/// already lies past that surface by no more than the bend and two
/// thicknesses: the flange then ends `gap` short of that surface, as an end
/// that meets an existing flange across a bend does ([`existing_walls`]).
/// Walls the flange stays clear of, by however little, are left as they
/// are; the other wall is never cut. Walls of the flange itself and the
/// edge's own panel are not asked. `steps` are the section's steps on the
/// edge (`edge` the first) with their walls' lengths: a cross-section's
/// every bend and wall (mitcad#3380).
#[allow(clippy::too_many_arguments)]
fn walls_beside(
    state: &SheetState,
    feature: FeatureUid,
    panel: PanelId,
    thickness: f64,
    edge: &EdgeGeometry,
    end: End,
    gap: f64,
    steps: &[(&EdgeGeometry, f64)],
) -> Vec<(Keep, NoticePlace, bool)> {
    let toward = scale(edge.away(end), -1.0);
    let section: Vec<V3> = steps
        .iter()
        .flat_map(|(step, length)| step.section(end, *length))
        .collect();
    let behind = edge.bend.as_ref().map_or(0.0, |c| c.inside_radius) + 2.0 * thickness + gap;
    let mut found = Vec::new();
    for patch in &state.charts {
        let SheetDomainRef::Panel(wall) = patch.domain else {
            continue;
        };
        if wall == panel || wall.feature == feature {
            continue;
        }
        let Some((other, _)) = flat_wall(state, wall, thickness) else {
            continue;
        };
        let across = dot(other.wall_normal, toward);
        if across.abs() < 1e-6 {
            continue;
        }
        let s = if across > 0.0 {
            other.wall_normal
        } else {
            scale(other.wall_normal, -1.0)
        };
        let near = other.slab(s)[0];
        let Ok((frame, _)) = plane(patch) else {
            continue;
        };
        // Inside the wall's material by more than `MEET` (a wall the
        // flange only touches along a line is no wall in its way).
        let inside = |x: V3| {
            let d = sub(x, frame.origin);
            let (u, v) = (dot(d, frame.x_axis), dot(d, frame.y_axis));
            [
                [0.0, 0.0],
                [MEET, 0.0],
                [-MEET, 0.0],
                [0.0, MEET],
                [0.0, -MEET],
            ]
            .iter()
            .all(|o| {
                let uv = [u + o[0], v + o[1]];
                patch
                    .regions
                    .iter()
                    .any(|region| crate::sheet::flat::contains(region, uv))
            })
        };
        let enters = section.iter().any(|q| {
            let lambda = (near - dot(s, *q)) / across.abs();
            lambda < MEET && lambda > -behind && inside(add(*q, scale(toward, lambda)))
        });
        if enters && let Some(keep) = short_of(&other, toward, gap) {
            found.push((keep, domain_place(patch.domain), false));
        }
    }
    found
}

/// Whether the plain flange `d` on one edge would pass into a wall of the
/// sheet beside an end of its edge that meets no existing flange across a
/// bend ([`walls_beside`], mitcad#2445): such a flange is built as a
/// flange with a corner gap is ([`flange_edges`]), its end the gap short
/// of that wall. A flange that does not (or that the gap's way does not
/// build: a hem, a profile, offsets or a width, a half open corner joint,
/// a run, At Edge) is built as before, and so is one this cannot place
/// (the single flange's own refusal then says why).
pub(super) fn meets_wall_beside<K: Kernel>(
    d: &SheetFlangeDef<f64>,
    ctx: &EvalContext<'_, K>,
    state: &SheetState,
    rules: &SheetRulesDef<f64>,
) -> bool {
    wall_beside(d, ctx, state, rules).unwrap_or(false)
}

fn wall_beside<K: Kernel>(
    d: &SheetFlangeDef<f64>,
    ctx: &EvalContext<'_, K>,
    state: &SheetState,
    rules: &SheetRulesDef<f64>,
) -> Result<bool, String> {
    let plain = d.boundaries.is_empty()
        && d.corner_gap.is_none()
        && d.profile.is_none()
        && d.hem.is_none()
        && d.offsets.is_none()
        && d.width.is_none()
        && !d.run
        && !d.relieve_ends
        && d.position != SheetPosition::Edge
        && matches!(d.corner, None | Some(SheetFlangeCorner::Open));
    if !plain {
        return Ok(false);
    }
    let metrics = BendMetrics::past_half_turn(d.angle, d.radius, rules)?;
    let steps = flange_steps(d, rules)?;
    if steps.len() != 1 || steps[0].wall <= 0.0 {
        return Ok(false);
    }
    let tangent = metrics.offset(d.position)?;
    let thickness = rules.thickness;
    let gap = thickness;
    let edge = EdgeGeometry::new(state, &d.boundary, tangent, &metrics)?;
    let is_flange = |uid: FeatureUid| {
        ctx.feature_entry(uid)
            .is_ok_and(|entry| matches!(entry.def, crate::features::FeatureDef::SheetFlange(_)))
    };
    Ok([End::Start, End::End].into_iter().any(|end| {
        existing_walls(state, ctx.uid, &is_flange, thickness, &edge, end, gap).is_empty()
            && !walls_beside(
                state,
                ctx.uid,
                d.boundary.panel,
                thickness,
                &edge,
                end,
                gap,
                &[(&edge, steps[0].wall)],
            )
            .is_empty()
    }))
}

/// The keeps of the free end `end` of the flange's edge `edge` that meets
/// existing flanges of the sheet across a bend (mitcad#1872, mitcad#1877),
/// each with the face of the existing wall it keeps short of. The end lies
/// at an end of a bend's tangent line, on either side of the bend; across
/// the bend lies another panel of the sheet:
///
/// - that panel is a wall of another flange (the end lies where that
///   flange's bend starts, or on the far side of a bend from a flange's
///   wall): the existing wall runs past, and this flange ends the gap short
///   of its surface;
/// - another flange stands on the edge of that panel that meets this end
///   across the bend (its bend ends where the bend across ends, beside the
///   end; the bend across cut back by that flange's trim): this flange ends
///   the gap short of that flange's wall, short of its side where the two
///   walls lie in one plane (or touch face to face).
///
/// The existing flanges are never cut: only this flange's walls and bends
/// keep to the keeps.
fn existing_walls(
    state: &SheetState,
    feature: FeatureUid,
    is_flange: &dyn Fn(FeatureUid) -> bool,
    thickness: f64,
    edge: &EdgeGeometry,
    end: End,
    gap: f64,
) -> Vec<(Keep, NoticePlace, bool)> {
    let point = edge.point(end);
    let toward = scale(edge.away(end), -1.0);
    let theirs = |wall: PanelId| wall.feature != feature && is_flange(wall.feature);
    let mut found = Vec::new();
    for b in &state.bends {
        let Some(seam) = on_seam(&b.folded_embedding, thickness, point) else {
            continue;
        };
        let interval = [b.axial_interval.first, b.axial_interval.last];
        let across = if seam.moving {
            b.stationary.domain
        } else {
            b.moving.domain
        };
        let SheetDomainRef::Panel(panel) = across else {
            continue;
        };
        // The panel across is another flange's wall, the end at an end of
        // the bend.
        if interval.iter().any(|v| (v - seam.v).abs() <= MEET)
            && theirs(panel)
            && let Some((other, _)) = flat_wall(state, panel, thickness)
            && let Some(keep) = short_of(&other, toward, gap)
        {
            found.push((keep, domain_place(across), false));
        }
        // A flange on the panel across, its bend ending across from this
        // end.
        for e in &state.bends {
            if e.id == b.id || e.stationary.domain != across {
                continue;
            }
            let SheetDomainRef::Panel(wall) = e.moving.domain else {
                continue;
            };
            if !theirs(wall) {
                continue;
            }
            let c = &e.folded_embedding;
            // How far this end may lie past the bend across's end: the
            // other flange's trim beside its bend, at most its setback.
            let reach = (c.inside_radius + thickness)
                * (c.angle_extent.min(3.0) / 2.0).tan().max(1.0)
                + MEET;
            let middle = c.inside_radius + thickness / 2.0;
            let meets = [e.axial_interval.first, e.axial_interval.last]
                .iter()
                .any(|v| {
                    // The ends of its bend's tangent lines at `v`, in the
                    // middle of the thickness: on the panel across, and
                    // on its wall.
                    let on_axis = add(c.centre, scale(c.axis, *v));
                    let q = add(on_axis, scale(c.radial_start, middle));
                    let turned = add(
                        scale(c.radial_start, c.angle_extent.cos()),
                        scale(c.angular_direction, c.angle_extent.sin()),
                    );
                    let q_wall = add(on_axis, scale(turned, middle));
                    let Some(there) = on_seam(&b.folded_embedding, thickness, q) else {
                        return false;
                    };
                    let offset = seam.v - there.v;
                    if there.moving == seam.moving || offset.abs() > reach {
                        return false;
                    }
                    // This end lies on the side of the other flange's
                    // tangent line where its bend and wall are (the
                    // other flange's trim beside them), or across from
                    // the line itself.
                    let wall_side = dot(b.folded_embedding.axis, sub(q_wall, q));
                    offset.abs() <= MEET || offset * wall_side > 0.0
                });
            if !meets {
                continue;
            }
            let Some((other, patch)) = flat_wall(state, wall, thickness) else {
                continue;
            };
            let parallel = norm(cross(edge.wall_normal, other.wall_normal)) < 1e-6;
            let keep = if parallel {
                if dot(edge.wall_normal, sub(other.root(), edge.root())).abs() > thickness + 1e-6 {
                    // Walls side by side, apart: they never meet.
                    continue;
                }
                // Walls in one plane: short of the other wall's side, as
                // far as it and its bend reach along their edge.
                let along = dot(c.axis, edge.away(end));
                if along.abs() < 1e-6 {
                    continue;
                }
                let n = scale(c.axis, along.signum());
                let Ok((min, max)) = bounds(patch) else {
                    continue;
                };
                let Ok((frame, _)) = plane(patch) else {
                    continue;
                };
                let chart_corners = [min, [min[0], max[1]], max, [max[0], min[1]]];
                let wall_reach = chart_corners
                    .iter()
                    .map(|p| dot(n, frame.point(*p)))
                    .fold(f64::NEG_INFINITY, f64::max);
                let bend_reach = [e.axial_interval.first, e.axial_interval.last]
                    .iter()
                    .map(|v| dot(n, add(c.centre, scale(c.axis, *v))))
                    .fold(f64::NEG_INFINITY, f64::max);
                Keep {
                    normal: n,
                    offset: wall_reach.max(bend_reach) + gap,
                }
            } else {
                match short_of(&other, toward, gap) {
                    Some(keep) => keep,
                    None => continue,
                }
            };
            found.push((keep, domain_place(e.moving.domain), parallel));
        }
    }
    found
}

/// Where a bend that keeps to `keep` may lie along its axis.
pub(super) enum Limit {
    Lower(f64),
    Upper(f64),
    Free,
    Never,
}

/// The axial limit of a bend on `c` (its axial coordinate from the centre)
/// whose whole cross-section, radii `r` to `r + t` over its angle, keeps
/// to `keep`.
pub(super) fn bend_limit(c: &CylinderEmbedding, thickness: f64, keep: &Keep) -> Limit {
    let n = keep.normal;
    let (a, b) = (dot(n, c.radial_start), dot(n, c.angular_direction));
    // The least of a cos(theta) + b sin(theta) over the bend's angle.
    let mut least = a.min(a * c.angle_extent.cos() + b * c.angle_extent.sin());
    let lowest = (b.atan2(a) + PI).rem_euclid(TAU);
    if lowest <= c.angle_extent {
        least = least.min(-a.hypot(b));
    }
    axial_limit(c, thickness, keep, least)
}

/// The axial limit (along the edge from `frame`'s origin) of the points of
/// a bend's stationary tangent line on its panel, `tangent` off the edge,
/// that keep to `keep` (a Diagonal corner's, mitcad#3520).
fn tangent_line_limit(frame: &PortFrame, tangent: f64, keep: &Keep) -> Limit {
    let p = add(frame.origin, scale(frame.m, tangent));
    linear_limit(keep.offset - dot(keep.normal, p), dot(keep.normal, frame.e))
}

/// The axial limit (along `e` from the origin of `front`, the wall's front
/// frame where it starts at the edge's start) of a wall `length` long that
/// ends square to its edge where all of it, on both surfaces, keeps to
/// `keep` (a Diagonal corner's, mitcad#3520): as `wall_cuts` cuts it.
fn square_limit(front: &SketchFrame, e: V3, length: f64, thickness: f64, keep: &Keep) -> Limit {
    let (o, x, y) = (front.origin, front.x_axis, front.y_axis);
    let n = keep.normal;
    let need = keep.offset - dot(n, o) + (thickness * dot(n, cross(x, y))).max(0.0)
        - (dot(n, x) * length).min(0.0);
    linear_limit(need, dot(n, e))
}

/// The axial limit of a bend on `c` whose cross-section at the angle
/// `theta` from its stationary tangent line, radii `r` to `r + t`, keeps to
/// `keep` (a Diagonal corner across a gap, mitcad#3560).
fn angle_limit(c: &CylinderEmbedding, thickness: f64, keep: &Keep, theta: f64) -> Limit {
    let n = keep.normal;
    let least = dot(n, c.radial_start) * theta.cos() + dot(n, c.angular_direction) * theta.sin();
    axial_limit(c, thickness, keep, least)
}

/// Stations a Diagonal bend's end across a gap is laid through
/// ([`diagonal_end`]), besides its kinks.
const END_STATIONS: usize = 16;

/// The end of a Diagonal corner's bend across a corner gap (mitcad#3560)
/// in the bend strip's chart: `u` across the strip (0 on the panel,
/// `allowance` on the wall's root; the angle `u` over the neutral radius),
/// `v` the edge's axial coordinate less `shift`. The straight line from
/// `ends[0]` (at `u = 0`) to `ends[1]` (at `u = allowance`), but nowhere
/// past where the bend's whole cross-section at the angle of `u` keeps to
/// `keep` ([`angle_limit`]): for the end at the edge's start (`lower`, the
/// bend lies above it) the greater of the two, else the lesser. A line
/// where the straight line keeps to `keep` throughout; else a cubic
/// B-spline through the end's points at even stations and at its kinks
/// (where the two cross, where the cross-section's point nearest the plane
/// passes to the other surface), straight where the line governs, within
/// micrometres of the keep's curve where it does.
fn diagonal_end(
    c: &CylinderEmbedding,
    thickness: f64,
    keep: &Keep,
    allowance: f64,
    ends: [f64; 2],
    lower: bool,
    shift: f64,
) -> SegmentGeometry {
    let line = SegmentGeometry::Line {
        start: [0.0, ends[0] - shift],
        end: [allowance, ends[1] - shift],
    };
    let n = keep.normal;
    let along = dot(n, c.axis);
    // (A keep square to the axis, or one that limits the bend from its
    // other side, gives this end nothing.)
    if allowance <= TOLERANCE || along.abs() < 1e-9 || (along > 0.0) != lower {
        return line;
    }
    let (a, b) = (dot(n, c.radial_start), dot(n, c.angular_direction));
    let neutral = c.neutral_radius;
    let angle = |u: f64| (u / neutral).clamp(0.0, c.angle_extent);
    let least = |theta: f64| a * theta.cos() + b * theta.sin();
    // The surface of the cross-section's point nearest the plane.
    let rho = |l: f64| {
        if l < 0.0 {
            c.inside_radius + thickness
        } else {
            c.inside_radius
        }
    };
    let base = keep.offset - dot(n, c.centre);
    let mitre = |u: f64| {
        let l = least(angle(u));
        (base - rho(l) * l) / along
    };
    // Its slope at `u` with the nearest point on the surface `r`.
    let mitre_slope = |u: f64, r: f64| {
        let theta = u / neutral;
        if !(0.0..=c.angle_extent).contains(&theta) {
            return 0.0;
        }
        -r * (b * theta.cos() - a * theta.sin()) / (along * neutral)
    };
    let slope = (ends[1] - ends[0]) / allowance;
    let straight = |u: f64| ends[0] + slope * u;
    // How far the keep's limit lies past the straight line, into the bend.
    let past = |u: f64| {
        if lower {
            mitre(u) - straight(u)
        } else {
            straight(u) - mitre(u)
        }
    };
    let sign = if lower { 1.0 } else { -1.0 };
    let end = |u: f64| straight(u) + sign * past(u).max(0.0);
    let mut stations: Vec<f64> = (0..=END_STATIONS)
        .map(|k| allowance * k as f64 / END_STATIONS as f64)
        .collect();
    // Where the nearest point passes to the other surface: `least` (a
    // cosine of the angle less its phase) is 0.
    let phase = b.atan2(a);
    for k in [-3, -1, 1, 3, 5] {
        let theta = phase + f64::from(k) * PI / 2.0;
        if theta > 0.0 && theta < c.angle_extent && theta * neutral < allowance {
            stations.push(theta * neutral);
        }
    }
    // Where the keep's limit and the straight line cross.
    let fine = 8 * END_STATIONS;
    let at = |i: usize| allowance * i as f64 / fine as f64;
    let beyond = |u: f64| past(u) > 1e-12;
    for i in 0..fine {
        let (mut x, mut y) = (at(i), at(i + 1));
        if beyond(x) == beyond(y) {
            continue;
        }
        let side = beyond(x);
        for _ in 0..64 {
            let m = 0.5 * (x + y);
            if beyond(m) == side {
                x = m;
            } else {
                y = m;
            }
        }
        stations.push(0.5 * (x + y));
    }
    stations.sort_by(f64::total_cmp);
    stations.dedup_by(|x, y| (*x - *y).abs() <= 1e-9);
    // (A crossing at an end, where the two meet, is that end.)
    let last = stations.len() - 1;
    stations[0] = 0.0;
    stations[last] = allowance;
    let middles: Vec<f64> = stations.windows(2).map(|w| 0.5 * (w[0] + w[1])).collect();
    if stations.iter().chain(&middles).all(|u| past(*u) <= 1e-9) {
        return line;
    }
    // A cubic span between each two stations (its parameter `u`) through
    // the end's points with the slopes of the one that governs it: a
    // double knot where the slopes on either side agree (the curve is C1
    // there), a triple one at a kink.
    let point = |k: usize| {
        let u = stations[k];
        let v = match k {
            0 => ends[0],
            k if k == last => ends[1],
            _ => end(u),
        };
        [u, v - shift]
    };
    // Each span's slopes at its two ends.
    let slopes: Vec<[f64; 2]> = middles
        .iter()
        .enumerate()
        .map(|(k, middle)| {
            if past(*middle) > 0.0 {
                let r = rho(least(angle(*middle)));
                [mitre_slope(stations[k], r), mitre_slope(stations[k + 1], r)]
            } else {
                [slope, slope]
            }
        })
        .collect();
    let along_span = |k: usize, from: [f64; 2], d: f64, sign: f64| {
        let third = sign * (stations[k + 1] - stations[k]) / 3.0;
        [from[0] + third, from[1] + third * d]
    };
    let mut poles = vec![point(0), along_span(0, point(0), slopes[0][0], 1.0)];
    let mut knots = vec![stations[0]];
    let mut multiplicities = vec![4];
    for k in 1..last {
        let p = point(k);
        let (incoming, outgoing) = (slopes[k - 1][1], slopes[k][0]);
        poles.push(along_span(k - 1, p, incoming, -1.0));
        let smooth = (incoming - outgoing).abs() <= 1e-9;
        if !smooth {
            poles.push(p);
        }
        poles.push(along_span(k, p, outgoing, 1.0));
        knots.push(stations[k]);
        multiplicities.push(if smooth { 2 } else { 3 });
    }
    poles.push(along_span(last - 1, point(last), slopes[last - 1][1], -1.0));
    poles.push(point(last));
    knots.push(stations[last]);
    multiplicities.push(4);
    SegmentGeometry::BSpline {
        degree: 3,
        poles,
        weights: Vec::new(),
        knots,
        multiplicities,
        periodic: false,
    }
}

/// Where `along * v >= need` holds for the axial coordinate `v`.
fn linear_limit(need: f64, along: f64) -> Limit {
    if along > 1e-9 {
        Limit::Lower(need / along)
    } else if along < -1e-9 {
        Limit::Upper(need / along)
    } else if need <= TOLERANCE {
        Limit::Free
    } else {
        Limit::Never
    }
}

/// The axial limit of a bend on `c` whose moving tangent line, where its
/// wall's root lies, keeps to `keep` (mitcad#2411): the wall keeps `keep`,
/// so its root covers the bend only so far.
fn root_limit(c: &CylinderEmbedding, thickness: f64, keep: &Keep) -> Limit {
    let n = keep.normal;
    let least = dot(n, c.radial_start) * c.angle_extent.cos()
        + dot(n, c.angular_direction) * c.angle_extent.sin();
    axial_limit(c, thickness, keep, least)
}

/// The limit of a bend end at a corner the rules' corner relief opens
/// (mitcad#2411, [`Opened`]): on to the other bend's tangent line where
/// that lies further along the bend than the bisecting plane's limit, but
/// no further than the wall's root reaches (the wall keeps `walls`); a bend
/// past a half turn, or a corner where the tangent line gives no further
/// limit (a reflex corner, a cap of another kind), keeps the bisecting
/// plane's.
fn opened_limit(c: &CylinderEmbedding, thickness: f64, open: &Opened, walls: &[Keep]) -> Limit {
    let mitre = bend_limit(c, thickness, &open.mitre);
    if c.angle_extent > PI + 1e-9 {
        return mitre;
    }
    let roots: Vec<Limit> = walls
        .iter()
        .map(|keep| root_limit(c, thickness, keep))
        .collect();
    match (mitre, bend_limit(c, thickness, &open.tangent)) {
        (Limit::Upper(m), Limit::Upper(t)) if t > m => {
            let mut v = t;
            for root in roots {
                match root {
                    Limit::Upper(r) => v = v.min(r),
                    Limit::Free => {}
                    _ => return Limit::Upper(m),
                }
            }
            Limit::Upper(v.max(m))
        }
        (Limit::Lower(m), Limit::Lower(t)) if t < m => {
            let mut v = t;
            for root in roots {
                match root {
                    Limit::Lower(r) => v = v.max(r),
                    Limit::Free => {}
                    _ => return Limit::Lower(m),
                }
            }
            Limit::Lower(v.min(m))
        }
        (mitre, _) => mitre,
    }
}

/// The axial limit where `keep` holds for a bend on `c` whose material
/// reaches least along `keep`'s normal at `least` (per unit radius).
fn axial_limit(c: &CylinderEmbedding, thickness: f64, keep: &Keep, least: f64) -> Limit {
    let n = keep.normal;
    let reach = if least < 0.0 {
        (c.inside_radius + thickness) * least
    } else {
        c.inside_radius * least
    };
    let need = keep.offset - dot(n, c.centre) - reach;
    let along = dot(n, c.axis);
    if along > 1e-9 {
        Limit::Lower(need / along)
    } else if along < -1e-9 {
        Limit::Upper(need / along)
    } else if need <= TOLERANCE {
        Limit::Free
    } else {
        Limit::Never
    }
}

/// A wall polygon vertex and the label of the edge that starts at it.
type Vertex = ([f64; 2], u32);

/// The convex polygon `polygon` cut by the half-plane `a x + b y >= c`
/// (`(a, b)` a unit vector), the edges along its line labelled `label`.
fn clip(polygon: &[Vertex], [a, b, c]: [f64; 3], label: u32) -> Vec<Vertex> {
    let h = |p: [f64; 2]| a * p[0] + b * p[1] - c;
    let mut out = Vec::new();
    for (i, &(p, l)) in polygon.iter().enumerate() {
        let q = polygon[(i + 1) % polygon.len()].0;
        let (hp, hq) = (h(p), h(q));
        let crossing = || {
            let s = hp / (hp - hq);
            [p[0] + s * (q[0] - p[0]), p[1] + s * (q[1] - p[1])]
        };
        match (hp >= -CLIP, hq >= -CLIP) {
            (true, true) => out.push((p, l)),
            (true, false) => {
                out.push((p, l));
                out.push((crossing(), label));
            }
            (false, true) => out.push((crossing(), l)),
            (false, false) => {}
        }
    }
    // Edges of no length: the vertex after them keeps its label.
    loop {
        let n = out.len();
        if n < 3 {
            break;
        }
        let Some(i) = (0..n).find(|&i| {
            let (p, q) = (out[i].0, out[(i + 1) % n].0);
            (p[0] - q[0]).hypot(p[1] - q[1]) <= TOLERANCE
        }) else {
            break;
        };
        out.remove(i);
    }
    out
}

/// A wall of `length` whose bend covers `0..width` along its root, from
/// `from` to `to` along it before the keeps `cuts` (each the half-plane in
/// the wall's chart and its label): the bend's port on the root the curve
/// `53`, the free root past the bend's ends `55` and `56`, the sides `50`
/// and `52`, the far end `51` and the corners' lines `58` and `59` (each
/// plus `base`). Where the next bend of a cross-section starts at the far
/// end (`far`: the part of the end it covers along the root, mitcad#3380)
/// that part is the curve `51`, the rest of the end free, `54` below it
/// and `57` above it. A refusal paints `places` (the wall's corners).
/// Where `short` says so (at the start, at the end: a hem's leg at a corner
/// with another hem, mitcad#7348) the root may end inside the bend. Returns
/// also the part of the bend the root covers, `[0, width]` when all of it.
#[allow(clippy::too_many_arguments)]
fn wall_polygon(
    feature: FeatureUid,
    base: u32,
    length: f64,
    width: f64,
    (from, to): (f64, f64),
    cuts: &[([f64; 3], u32)],
    far: Option<(f64, f64)>,
    short: (bool, bool),
    places: &[NoticePlace],
) -> Result<(MaterialRegion, [f64; 2]), String> {
    let mut polygon: Vec<Vertex> = vec![
        ([0.0, from], 50),
        ([length, from], if far.is_some() { FAR } else { 51 }),
        ([length, to], 52),
        ([0.0, to], ROOT),
    ];
    for (line, label) in cuts {
        polygon = clip(&polygon, *line, *label);
        if polygon.len() < 3 {
            return Err(at_corner(
                "At a corner the flange's wall would be cut away whole; make the Corner Gap \
                 smaller or the wall longer.",
                places,
            ));
        }
    }
    // The root's ends where the bend's ends are, within the tolerance; the
    // far end's where the next bend's are.
    for (p, _) in &mut polygon {
        if p[0].abs() <= TOLERANCE {
            p[0] = 0.0;
            for at in [0.0, width] {
                if (p[1] - at).abs() <= 1e-6 {
                    p[1] = at;
                }
            }
        }
        if let Some((lo, hi)) = far
            && (p[0] - length).abs() <= TOLERANCE
        {
            p[0] = length;
            for at in [lo, hi] {
                if (p[1] - at).abs() <= 1e-6 {
                    p[1] = at;
                }
            }
        }
    }
    let line = |slot: u32, start: [f64; 2], end: [f64; 2]| SheetSegment {
        id: SheetCurveId::Generated {
            feature,
            slot: base + slot,
        },
        geometry: SegmentGeometry::Line { start, end },
    };
    let mut segments = Vec::new();
    let mut port = None;
    let mut far_port = far.is_none();
    for (i, &(p, label)) in polygon.iter().enumerate() {
        let q = polygon[(i + 1) % polygon.len()].0;
        if label == FAR {
            // The far end runs from `from` up to `to`; the next bend covers
            // `lo` to `hi` of it.
            let (lo, hi) = far.unwrap_or((p[1], q[1]));
            let (bottom, top) = (p[1], q[1]);
            if bottom > lo || top < hi {
                return Err(at_corner(
                    "At a corner a wall of the flange would not cover the whole of the bend after \
                     it; make the Corner Gap smaller.",
                    places,
                ));
            }
            let mut start = p;
            if lo - bottom > TOLERANCE {
                start = [length, lo];
                segments.push(line(54, p, start));
            }
            if top - hi > TOLERANCE {
                segments.push(line(51, start, [length, hi]));
                segments.push(line(57, [length, hi], q));
            } else {
                segments.push(line(51, start, q));
            }
            far_port = true;
            continue;
        }
        if label != ROOT {
            segments.push(line(label, p, q));
            continue;
        }
        // The root runs from the wall's end at `to` back to `from`.
        let (top, bottom) = (p[1], q[1]);
        let covered = [
            if short.0 { bottom.max(0.0) } else { 0.0 },
            if short.1 { top.min(width) } else { width },
        ];
        if top < covered[1] || bottom > covered[0] || covered[1] - covered[0] <= TOLERANCE {
            return Err(at_corner(
                "At a corner the flange's wall would not cover the whole of its bend; make the \
                 Corner Gap smaller.",
                places,
            ));
        }
        if top > width + TOLERANCE {
            segments.push(line(56, [0.0, top], [0.0, width]));
        }
        segments.push(line(53, [0.0, covered[1]], [0.0, covered[0]]));
        if bottom < -TOLERANCE {
            segments.push(line(55, [0.0, 0.0], [0.0, bottom]));
        }
        port = Some(covered);
    }
    let Some(covered) = port else {
        return Err(at_corner(
            "At a corner the flange's wall would be cut off its bend; make the Corner Gap smaller.",
            places,
        ));
    };
    if !far_port {
        return Err(at_corner(
            "At a corner a wall of the flange would be cut off the bend after it; make the Corner \
             Gap smaller.",
            places,
        ));
    }
    let region = MaterialRegion::from_legacy(&SheetRegion {
        loops: vec![SheetLoop { segments }],
    })?;
    Ok((region, covered))
}

/// An edge's two end rules in the order the edge now runs: as the input
/// sheet had them (`along`), or the other way round.
fn by_edge(rules: &[EndRule; 2], along: bool) -> (&EndRule, &EndRule) {
    if along {
        (&rules[0], &rules[1])
    } else {
        (&rules[1], &rules[0])
    }
}

/// The cuts of a wall whose front frame is `front` by the keeps of its
/// first and last ends (labels `58` and `59`), each a half-plane of its
/// chart where the keep holds on both surfaces.
fn wall_cuts(
    front: &SketchFrame,
    thickness: f64,
    length: f64,
    first: &EndRule,
    last: &EndRule,
) -> Result<Vec<([f64; 3], u32)>, String> {
    // The wall's chart: `x` along the wall, `y` along the edge from the
    // bend's start; its back a thickness along `-(x × y)`. A keep holds on
    // both surfaces: a half-plane of the chart.
    let (o, x, y) = (front.origin, front.x_axis, front.y_axis);
    let normal = cross(x, y);
    let mut cuts = Vec::new();
    for (rule, label) in [(first, 58), (last, 59)] {
        for keep in &rule.wall {
            let n = keep.normal;
            let (a, b) = (dot(n, x), dot(n, y));
            let c = keep.offset - dot(n, o) + (thickness * dot(n, normal)).max(0.0);
            let size = a.hypot(b);
            if size < 1e-12 {
                if c > TOLERANCE {
                    return Err(at_corner(
                        "At a corner the flange's wall would lie wholly past the corner; make the \
                         Corner Gap smaller.",
                        &rule.places,
                    ));
                }
                continue;
            }
            cuts.push(([a / size, b / size, c / size], label));
        }
        // A Diagonal corner's end (mitcad#3520): square to the edge, where
        // the whole wall, `length` long, keeps to the bisecting plane's keep
        // (walls in one plane are cut on that plane, `rule.wall`).
        if let Some(diagonal) = &rule.diagonal
            && !diagonal.flat
        {
            let keep = diagonal.mitre;
            let n = keep.normal;
            let (a, b) = (dot(n, x), dot(n, y));
            let c = keep.offset - dot(n, o) + (thickness * dot(n, normal)).max(0.0)
                - (a * length).min(0.0);
            if b.abs() < 1e-12 {
                if c > TOLERANCE {
                    return Err(at_corner(
                        "At a corner the flange's wall would lie wholly past the corner; make the \
                         Corner Gap smaller.",
                        &rule.places,
                    ));
                }
                continue;
            }
            cuts.push(([0.0, b.signum(), c / b.abs()], label));
        }
    }
    Ok(cuts)
}

/// The flange on one edge `k` of `edges` (its bend and wall slot `k`,
/// curves from `100 k`; a cross-section's later step `s` slot `k + edges
/// s`, mitcad#3380): cut back, then each step's bend and wall, as the
/// corners `rules` (each step's, by the input sheet's start and end of the
/// edge) let them. `metrics` and `walls` are the steps' bends and walls'
/// lengths. With `sizes` (the flange's own Angle and Length, on its first
/// edge) it records where the panel draws them (mitcad#4727). The edge is
/// `members`: one boundary, or a straight run of them that go on from each
/// other in a line (mitcad#5746), the bend and wall along all of it. With
/// `keep_width` the walls keep the edge's own width at a free end beside a
/// side of the panel that leans outward (mitcad#6439).
#[allow(clippy::too_many_arguments)]
fn edge_flange<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &mut SheetState,
    members: &[&BoundaryRef],
    (k, edges): (usize, usize),
    metrics: &[BendMetrics],
    walls: &[f64],
    tangent: f64,
    gap: f64,
    rules: &[&[EndRule; 2]],
    sizes: Option<&SheetFlangeDef<f64>>,
    keep_width: bool,
) -> Result<(), String> {
    let [reference, ..] = members else {
        return Err("a flange's edge has no boundary".into());
    };
    let reference: &BoundaryRef = reference;
    let thickness = metrics[0].thickness;
    let frame: PortFrame = edge_frame(state, members)?;
    let w = frame.width;
    // The input's ends of the edge as the edge now runs (an earlier edge's
    // corner may have shortened it).
    let ends = [frame.origin, add(frame.origin, scale(frame.e, w))];
    let straight = norm(sub(rules[0][0].at, ends[0])) + norm(sub(rules[0][1].at, ends[1]));
    let crossed = norm(sub(rules[0][0].at, ends[1])) + norm(sub(rules[0][1].at, ends[0]));
    let along = straight <= crossed;
    let (first, last) = by_edge(rules[0], along);
    // Where a refusal about both ends paints (mitcad#1877).
    let both: Vec<NoticePlace> = first.places.iter().chain(&last.places).cloned().collect();
    // Each step's bend and wall as if along the whole edge (the axial
    // coordinate the edge's).
    let chain = section_chain(&frame, tangent, metrics, walls)?;
    // The bend's span along the edge: all of it as far as the corners let.
    let at_start = &chain[0];
    let (mut lo, mut hi) = (0.0_f64, w);
    for rule in [first, last] {
        let opened = rule
            .opened
            .map(|open| opened_limit(&at_start.cylinder, thickness, &open, &rule.wall));
        // A Diagonal corner's bend starts on the panel where its tangent
        // line ends at the other bend's (mitcad#3520); across a corner gap
        // no further than its cross-section there keeps to the bisecting
        // plane's keep (mitcad#3560).
        let diagonal = rule
            .diagonal
            .map(|diagonal| tangent_line_limit(&frame, tangent, &diagonal.tangent));
        let across = rule
            .diagonal
            .filter(|diagonal| diagonal.across)
            .map(|diagonal| angle_limit(&at_start.cylinder, thickness, &diagonal.mitre, 0.0));
        // A hem's bend ends square where its tangent line meets the other
        // hem's (mitcad#7348).
        let folded = rule
            .folded
            .map(|keep| tangent_line_limit(&frame, tangent, &keep));
        let limits = rule
            .bend
            .iter()
            .map(|keep| bend_limit(&at_start.cylinder, thickness, keep))
            .chain(opened)
            .chain(diagonal)
            .chain(across)
            .chain(folded);
        for limit in limits {
            match limit {
                Limit::Lower(v) => lo = lo.max(v),
                Limit::Upper(v) => hi = hi.min(v),
                Limit::Free => {}
                Limit::Never => {
                    return Err(at_corner(
                        "At a corner the flange's bend would lie wholly past the corner; make the \
                         Corner Gap smaller.",
                        &rule.places,
                    ));
                }
            }
        }
    }
    if hi - lo <= TOLERANCE {
        return Err(at_corner(
            "At a corner the Corner Gap leaves no room for the bend on one of the flange's \
             edges; make the gap smaller or the edges longer.",
            &both,
        ));
    }
    // A free end follows the panel's side on to the setback line
    // (mitcad#1576), as a single flange's whole edge does.
    // (At Edge, a hem's, there is no setback: the edge is the bend's.)
    let at_edge = tangent.abs() <= TOLERANCE;
    let reach = if at_edge {
        (0.0, 0.0)
    } else {
        edge_overreach(state, members, &frame, tangent)?
    };
    let cut_lo = if first.mitred { lo } else { lo - reach.0 };
    let cut_hi = if last.mitred { hi } else { hi + reach.1 };
    let slot = 100 * k as u32;
    let tangent_piece = cut_back(
        ctx,
        state,
        thickness,
        reference,
        &frame,
        tangent,
        (cut_lo, w - cut_hi),
        |_| Ok(Vec::new()),
        at_edge,
        None,
        "the flange's trim",
        10 + slot,
    )?;
    let port = coverage(&side(
        chart(state, reference.panel)?,
        &tangent_piece,
        frame.to_operation,
    )?);
    let start = if first.mitred { lo } else { port[0] };
    let end = if last.mitred { w - hi } else { w - port[1] };
    // The panel beside a bend that a corner shortened, cut back to the
    // tangent line up to the edge's end.
    if first.mitred && start > TOLERANCE {
        cut_back(
            ctx,
            state,
            thickness,
            reference,
            &frame,
            tangent,
            (0.0, w - start),
            |_| Ok(Vec::new()),
            false,
            None,
            "the flange's corner",
            70 + slot,
        )?;
    }
    if last.mitred && end > TOLERANCE {
        cut_back(
            ctx,
            state,
            thickness,
            reference,
            &frame,
            tangent,
            (w - end, 0.0),
            |_| Ok(Vec::new()),
            false,
            None,
            "the flange's corner",
            80 + slot,
        )?;
    }
    // Where the walls' roots end at a free end: where the bend does, or
    // beside a side that leans outward at the edge's own end (mitcad#6439).
    let kept = (
        keep_width && !first.mitred && reach.0 > TOLERANCE,
        keep_width && !last.mitred && reach.1 > TOLERANCE,
    );
    let root = kept_span([start, w - end], w, kept);
    let slanted = root != [start, w - end];
    // Past a mitred end the walls may run on beyond the edge's end, as far
    // as the corner lets them: the bounds along the edge of every wall.
    let past = walls
        .iter()
        .zip(metrics)
        .map(|(wall, m)| wall + m.radius + 2.0 * thickness)
        .sum::<f64>()
        + gap;
    let bounds = (
        if first.mitred { -past } else { root[0] },
        if last.mitred { w + past } else { root[1] },
    );
    // At a Diagonal corner (mitcad#3520) the wall's root, and the bend's
    // moving tangent line with it, ends where the wall's square end is; the
    // bend's end runs from there to its stationary end (`start`, `w - end`)
    // straight across its strip, as it does at a kept width's end.
    let SheetEmbedding::Plane {
        front_frame: wall_front,
        ..
    } = &at_start.moving
    else {
        return Err("a flange's wall is not planar".into());
    };
    // (Walls in one plane, cut on the bisecting plane, end their root
    // where the root keeps to it, mitcad#3560.)
    let moving_end = |rule: &EndRule, stationary: f64| -> Result<f64, String> {
        let Some(diagonal) = &rule.diagonal else {
            return Ok(stationary);
        };
        let limit = if diagonal.flat {
            root_limit(&at_start.cylinder, thickness, &diagonal.mitre)
        } else {
            square_limit(wall_front, frame.e, walls[0], thickness, &diagonal.mitre)
        };
        match limit {
            Limit::Lower(v) | Limit::Upper(v) => Ok(v),
            Limit::Free => Ok(stationary),
            Limit::Never => Err(at_corner(
                "At a corner the flange's wall would lie wholly past the corner; make the Corner \
                 Gap smaller.",
                &rule.places,
            )),
        }
    };
    let (moving_start, moving_stop) = (moving_end(first, root[0])?, moving_end(last, root[1])?);
    if moving_stop - moving_start <= TOLERANCE {
        return Err(at_corner(
            "At a corner the Corner Gap leaves no room for the bend on one of the flange's \
             edges; make the gap smaller or the edges longer.",
            &both,
        ));
    }
    // Where the panel draws the flange's Angle and Length (mitcad#4727):
    // on its first edge, as one Angle and one Length apply to every edge;
    // the bend from where its wall's root starts to where it ends. (Its
    // offsets and own relief are a flange on one edge's, mitcad#3717.)
    if let Some(d) = sizes {
        ctx.flange_sizes = Some(super::flange_sizes::flange_sizes(
            d,
            &super::flange_sizes::FlangePlace {
                frame: &frame,
                metrics: &metrics[0],
                tangent,
                span: (moving_start, w - moving_stop),
                wall: Some(walls[0]),
                relief: None,
            },
        ));
    }
    let diagonal = first.diagonal.is_some() || last.diagonal.is_some() || slanted;
    // Each step's bend along the edge: the first's from `start` to `w -
    // end` (on its moving tangent line, a Diagonal corner's ends); a later
    // one's at a free end where the first ends, at a corner as far as its
    // own keeps, the walls' on either side of it, let it (mitcad#3380).
    let mut spans = vec![(moving_start, moving_stop)];
    for s in 1..walls.len() {
        let (f, l) = by_edge(rules[s], along);
        let (fb, lb) = by_edge(rules[s - 1], along);
        let (mut lo, mut hi) = bounds;
        for (rule, before) in [(f, fb), (l, lb)] {
            let keeps = rule.bend.iter().chain(&rule.wall).chain(&before.wall);
            for keep in keeps {
                match bend_limit(&chain[s].cylinder, thickness, keep) {
                    Limit::Lower(v) => lo = lo.max(v),
                    Limit::Upper(v) => hi = hi.min(v),
                    Limit::Free => {}
                    Limit::Never => {
                        return Err(at_corner(
                            "At a corner a further bend of the flange would lie wholly past the \
                             corner; make the Corner Gap smaller.",
                            &rule.places,
                        ));
                    }
                }
            }
        }
        if hi - lo <= TOLERANCE {
            return Err(at_corner(
                "At a corner the Corner Gap leaves no room for a further bend on one of the \
                 flange's edges; make the gap smaller or the edges longer.",
                &both,
            ));
        }
        spans.push((lo, hi));
    }
    let mut axial = frame.to_operation;
    axial.origin[1] -= moving_start;
    let mut stationary = vec![side(chart(state, reference.panel)?, &tangent_piece, axial)?];
    for (s, &(lo, hi)) in spans.iter().enumerate() {
        let (f, l) = by_edge(rules[s], along);
        let step_slot = (k + edges * s) as u32;
        let base = 100 * step_slot;
        let width = hi - lo;
        // The first bend at the edge's tangent line; a later one at the far
        // end of the wall before it, from `lo` along the edge.
        let built = if s == 0 {
            construction(&frame, tangent, moving_start, &metrics[0])
        } else {
            let far = wall_end_frame(&chain[s - 1].moving, walls[s - 1], w)?;
            construction(&far, 0.0, lo, &metrics[s])
        };
        let SheetEmbedding::Plane { front_frame, .. } = &built.moving else {
            return Err("a flange's wall is not planar".into());
        };
        let cuts = wall_cuts(front_frame, thickness, walls[s], f, l)?;
        // The wall's chart runs along the edge from the bend's start `lo`;
        // the next bend covers its far end from `next.0` to `next.1`.
        let next = spans.get(s + 1).map(|&(a, b)| (a - lo, b - lo));
        let (region, covered) = wall_polygon(
            ctx.uid,
            base,
            walls[s],
            width,
            (bounds.0 - lo, bounds.1 - lo),
            &cuts,
            next,
            (f.folded.is_some(), l.folded.is_some()),
            &both,
        )?;
        let moving = SheetPatch {
            domain: SheetDomainRef::Panel(PanelId {
                feature: ctx.uid,
                slot: step_slot,
            }),
            regions: vec![region],
            embedding: built.moving.clone(),
        };
        let moving_side = side(&moving, &generated(ctx.uid, 53 + base), Isometry2::IDENTITY)?;
        // The next bend's port on the far end, its axial coordinate from
        // that bend's start.
        let far = match next {
            Some((from, _)) => vec![side(
                &moving,
                &generated(ctx.uid, 51 + base),
                Isometry2 {
                    origin: [0.0, -from],
                    x_axis: [1.0, 0.0],
                    y_axis: [0.0, 1.0],
                },
            )?],
            None => Vec::new(),
        };
        // A Diagonal corner's bend (mitcad#3520), or one beside a wall that
        // keeps the edge's width (mitcad#6439): its strip from the
        // stationary span on the panel to the moving one on the wall's root,
        // its ends straight across it (curves 40 and 42, as a rectangular
        // strip's).
        // Across a corner gap each end is no further than where the bend's
        // cross-section at each angle keeps to the bisecting plane's keep
        // (mitcad#3560, [`diagonal_end`]).
        // A hem's bend its leg's root covers only in part (mitcad#7348).
        let strip = if covered[0] > 0.0 || covered[1] < width {
            Some(vec![hems::run_on_strip(
                ctx.uid,
                base,
                metrics[s].allowance,
                [start - lo, w - end - lo],
                width,
                covered,
            )?])
        } else if s == 0 && diagonal {
            let allowance = metrics[0].allowance;
            let end_of = |rule: &EndRule, ends: [f64; 2], lower: bool| match rule.diagonal {
                Some(d) if d.across => diagonal_end(
                    &at_start.cylinder,
                    thickness,
                    &d.mitre,
                    allowance,
                    ends,
                    lower,
                    lo,
                ),
                _ => SegmentGeometry::Line {
                    start: [0.0, ends[0] - lo],
                    end: [allowance, ends[1] - lo],
                },
            };
            Some(vec![super::region(
                ctx.uid,
                40 + base,
                vec![
                    end_of(f, [start, lo], true),
                    SegmentGeometry::Line {
                        start: [allowance, 0.0],
                        end: [allowance, width],
                    },
                    end_of(l, [w - end, hi], false),
                    SegmentGeometry::Line {
                        start: [0.0, w - end - lo],
                        end: [0.0, start - lo],
                    },
                ],
            )?])
        } else {
            None
        };
        add_bend_strip(
            ctx,
            state,
            &metrics[s],
            built.cylinder.clone(),
            stationary,
            vec![moving_side],
            width,
            strip,
            step_slot,
        )?;
        state.charts.push(moving);
        stationary = far;
    }
    Ok(())
}

/// A flange on its `boundary` and further `boundaries`, mitred where they
/// meet (and a gap short of an existing flange's wall a free end meets).
/// A refusal's places are faces of the flange's body as it was before.
pub(crate) fn flange_edges<K: Kernel>(
    d: &SheetFlangeDef<f64>,
    ctx: &mut EvalContext<'_, K>,
) -> Result<FeatureOutput<K::Shape>, String> {
    mitred(d, ctx, None).map_err(|e| in_body(d, e))
}

/// A flange on several edges whose bends and walls are `steps` rather than
/// its angle and length's (a Contour Flange's cross-section of several
/// lines, mitcad#3380): each edge gets every step, each step mitred at the
/// corners as the first is.
pub(super) fn flange_edges_section<K: Kernel>(
    d: &SheetFlangeDef<f64>,
    ctx: &mut EvalContext<'_, K>,
    steps: Vec<FlangeStep>,
) -> Result<FeatureOutput<K::Shape>, String> {
    mitred(d, ctx, Some(steps)).map_err(|e| in_body(d, e))
}

/// A refusal's places in the flange's body.
fn in_body(d: &SheetFlangeDef<f64>, e: String) -> String {
    if e.contains(PLACED_TAIL) {
        FeatureError::from_text(&e)
            .in_body(&d.body.to_string())
            .text()
    } else {
        e
    }
}

/// The flange of [`flange_edges`] (its steps `given`, or its angle and
/// length's), its refusals' places of no body yet.
fn mitred<K: Kernel>(
    d: &SheetFlangeDef<f64>,
    ctx: &mut EvalContext<'_, K>,
    given: Option<Vec<FlangeStep>>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let (mut state, rules) = read(ctx, d.body)?;
    let rules = rules.with_fold_allowance(d.allowance.as_ref());
    // (An open corner joint on one edge is its Inner Length alone, as a
    // lip that keeps short of a wall beside its end may have it,
    // mitcad#2445.)
    let open_corner = d.boundaries.is_empty() && d.corner == Some(SheetFlangeCorner::Open);
    // Hems folded flat back over the face (mitcad#7348).
    let hem = given.is_none() && hems::folds_back(d);
    if d.hem.is_some() && !hem {
        return Err(
            "A hem on several edges, or with a corner gap, is Flat or Open; a Teardrop, Rope, \
             Double or Rolled hem goes on one edge."
                .into(),
        );
    }
    if d.profile.is_some()
        || (d.corner.is_some() && !open_corner)
        || d.offsets.is_some()
        || d.width.is_some()
    {
        return Err(
            "A flange on several edges, or with a corner gap, covers each edge whole with a plain \
             wall; it takes no profile, corner joint, offsets or width."
                .into(),
        );
    }
    if d.position == SheetPosition::Edge && !hem {
        return Err(
            "A flange on several edges, or with a corner gap, cannot be At Edge: its corners need \
             the face cut back beside the bends. Choose another Position."
                .into(),
        );
    }
    let gap = d.corner_gap.unwrap_or(rules.thickness);
    if !gap.is_finite() || gap < 0.0 {
        return Err("The Corner Gap must not be negative.".into());
    }
    let all = d.edges();
    for edge in &all {
        free(&state, edge)?;
    }
    // Edges that go on from each other in a line are one edge of the
    // flange, one bend and one wall along the run (mitcad#5746): from here
    // on an edge `k` is a run (`members[k]`, its boundaries; `edges[k]`, the
    // first of them, where a refusal paints), its bend and wall slot
    // `slots[k]`, and `count` the slots of each step.
    let (members, slots, group_of) = grouped(&state, &all);
    let edges: Vec<&BoundaryRef> = members.iter().map(|m| m[0]).collect();
    let count = all.len();
    let by_group = by_runs(d, &group_of);
    let d = &by_group;
    // Its own Angle and Length, not a cross-section's steps (whose angles
    // and lengths are the section sketch's dimensions, mitcad#4052).
    let own_steps = given.is_none();
    // Each step's bend and the length of its wall: the flange's one, or a
    // cross-section's each (mitcad#3380).
    let (metrics, walls) = match given {
        None => {
            let steps = flange_steps(d, &rules)?;
            // (A hem's bend follows from its gap.)
            let metrics = match steps.first() {
                Some(step) if d.hem.is_some() => {
                    BendMetrics::past_half_turn(step.angle, Some(step.radius), &rules)?
                }
                _ => BendMetrics::past_half_turn(d.angle, d.radius, &rules)?,
            };
            if steps.len() != 1 || steps[0].wall <= 0.0 {
                return Err(
                    "A flange on several edges needs a wall on each edge: a length longer than \
                     its setback."
                        .into(),
                );
            }
            (vec![metrics], vec![steps[0].wall])
        }
        Some(steps) => {
            if steps.is_empty() || steps.iter().any(|s| s.wall <= TOLERANCE) {
                return Err(
                    "A flange on several edges needs a wall after each of its bends.".into(),
                );
            }
            let metrics = steps
                .iter()
                .map(|s| BendMetrics::past_half_turn(s.angle, Some(s.radius), &rules))
                .collect::<Result<Vec<_>, String>>()?;
            (metrics, steps.iter().map(|s| s.wall).collect::<Vec<_>>())
        }
    };
    let tangent = metrics[0].offset(d.position)?;
    let thickness = rules.thickness;
    // Each step's geometry on each edge, `[step][edge]`.
    let chains = members
        .iter()
        .map(|m| EdgeGeometry::chain_on(&edge_frame(&state, m)?, tangent, &metrics, &walls))
        .collect::<Result<Vec<_>, String>>()?;
    let mut steps_geometry: Vec<Vec<EdgeGeometry>> = (0..walls.len()).map(|_| Vec::new()).collect();
    for chain in chains {
        for (s, g) in chain.into_iter().enumerate() {
            steps_geometry[s].push(g);
        }
    }
    let geometry = &steps_geometry[0];
    let ends_of: Vec<EdgeEnds> = geometry
        .iter()
        .zip(&edges)
        .map(|(g, edge)| EdgeEnds {
            panel: edge.panel,
            points: [g.point(End::Start), g.point(End::End)],
            e: g.e,
        })
        .collect();
    let found = corners(&state, thickness, &ends_of, &edges)?;
    for c in &d.corner_miters {
        let [a, b] = c.edges.map(|e| e as usize);
        if !found.iter().any(|f| f.edges == [a, b] || f.edges == [b, a]) {
            let named: Vec<NoticePlace> = [a, b]
                .iter()
                .filter_map(|k| edges.get(*k).copied())
                .map(edge_place)
                .collect();
            return Err(at_corner(
                "A corner's miter names two edges of the flange that do not meet.",
                &named,
            ));
        }
    }
    // Each step's end rules on each edge, `[step][edge]`.
    let mut ends: Vec<Vec<[EndRule; 2]>> = (0..walls.len())
        .map(|_| {
            geometry
                .iter()
                .map(|g| {
                    [End::Start, End::End].map(|end| EndRule {
                        at: g.point(end),
                        ..EndRule::default()
                    })
                })
                .collect()
        })
        .collect();
    // The corners the rules' corner relief opens (mitcad#2411): touching
    // corners of two edges of one panel that turn the panel's outline
    // outward (the bends leave it on either side of the corner), unless a
    // Corner Relief feature relieves the corner instead. A flange with a
    // relief of its own keeps its corners as they are.
    let relieving = d.relief.is_none() && rules.relieves_flange_corners();
    let named = if relieving {
        super::relief::named_corners(ctx)
    } else {
        Vec::new()
    };
    let flange = ctx.uid;
    let own = |k: usize| BendId {
        feature: flange,
        slot: slots[k] as u32,
    };
    // A touching corner of two edges of one panel whose bends leave it on
    // either side of the corner: one the bends may open.
    let opens = |c: &Corner| {
        let [i, j] = c.edges;
        !c.gap
            && ends_of[i].panel == ends_of[j].panel
            && outside_corner((&geometry[i], c.ends[0]), (&geometry[j], c.ends[1]))
    };
    // Corners of two hems (mitcad#7348). At Edge a bend covers its whole
    // edge, so hems there have no other corner.
    let folded: Vec<bool> = found.iter().map(|c| hem && opens(c)).collect();
    if d.position == SheetPosition::Edge
        && let Some((c, _)) = found.iter().zip(&folded).find(|(_, folded)| !**folded)
    {
        let [i, j] = c.edges;
        return Err(at_corner(
            "At Edge, hems meet only at an outside corner of one flat face, where both bends can \
             run on to the corner; choose Tangent to Side.",
            &[
                edge_place(edges[i]),
                edge_place(edges[j]),
                NoticePlace::point(corner_point(&ends_of, c)),
            ],
        ));
    }
    // Trim to Bend corners (mitcad#3125): opened, with no relief cut.
    let trimmed: Vec<bool> = found
        .iter()
        .map(|c| shape_of(d, c.edges[0], c.edges[1]) == SheetCornerShape::TrimToBend)
        .collect();
    for (c, _) in found.iter().zip(&trimmed).filter(|(_, trim)| **trim) {
        if !opens(c) {
            let [i, j] = c.edges;
            return Err(at_corner(
                "Trim to Bend needs a corner of two edges of one flat face whose bends leave the \
                 face on either side of the corner; choose another shape for that corner.",
                &[
                    edge_place(edges[i]),
                    edge_place(edges[j]),
                    NoticePlace::point(corner_point(&ends_of, c)),
                ],
            ));
        }
    }
    // Trim Walls to Bend corners (mitcad#4385): the same corners, each wall
    // and bend ending at the other bend's tangent line (`corner_rules`),
    // with no relief cut.
    let walls_trimmed: Vec<bool> = found
        .iter()
        .map(|c| shape_of(d, c.edges[0], c.edges[1]) == SheetCornerShape::TrimWallsToBend)
        .collect();
    for (c, _) in found.iter().zip(&walls_trimmed).filter(|(_, trim)| **trim) {
        if !opens(c) {
            let [i, j] = c.edges;
            return Err(at_corner(
                "Trim Walls to Bend needs a corner of two edges of one flat face whose bends leave \
                 the face on either side of the corner; choose another shape for that corner.",
                &[
                    edge_place(edges[i]),
                    edge_place(edges[j]),
                    NoticePlace::point(corner_point(&ends_of, c)),
                ],
            ));
        }
    }
    // (A Diagonal corner, mitcad#3520, ends its bends itself: never opened
    // or relieved; nor is a Trim Walls to Bend one.)
    let opened: Vec<bool> = found
        .iter()
        .zip(&trimmed)
        .zip(&walls_trimmed)
        .zip(&folded)
        .map(|(((c, trim), walls), folded)| {
            let [i, j] = c.edges;
            let (a, b) = (own(i), own(j));
            let diagonal = shape_of(d, i, j) == SheetCornerShape::Diagonal;
            !trim
                && !walls
                && !folded
                && !diagonal
                && relieving
                && opens(c)
                && !named.contains(&[a.min(b), a.max(b)])
        })
        .collect();
    let opened_or_trimmed: Vec<bool> = opened
        .iter()
        .zip(&trimmed)
        .map(|(open, trim)| *open || *trim)
        .collect();
    // Each step's corners: the first's as a flange's, the later ones' with
    // the bends open only at the face (mitcad#3380).
    let shut = vec![false; found.len()];
    for (s, (step, rules)) in steps_geometry.iter().zip(&mut ends).enumerate() {
        let open = if s == 0 { &opened_or_trimmed } else { &shut };
        corner_rules(
            d,
            &edges,
            step,
            &ends_of,
            &found,
            open,
            &folded,
            gap,
            rules,
            s > 0,
        )?;
    }
    // A free end that meets an existing flange of the sheet across a bend
    // (mitcad#1877); every step of a section keeps short of it.
    let is_flange = |uid: FeatureUid| {
        ctx.feature_entry(uid)
            .is_ok_and(|entry| matches!(entry.def, crate::features::FeatureDef::SheetFlange(_)))
    };
    // The hems of the sheet that this one's free ends meet at a corner, by
    // the edge and its end (mitcad#7348): both legs are mitred.
    let mut met_hems: Vec<(usize, End, hems::Standing)> = Vec::new();
    for (k, g) in geometry.iter().enumerate() {
        for end in [End::Start, End::End] {
            if ends[0][k][end.index()].mitred {
                continue;
            }
            if hem
                && let Some(other) = hems::beside(
                    ctx.kernel,
                    &state,
                    edges[k].panel,
                    thickness,
                    (g, end),
                    walls[0],
                )?
            {
                let rule = &mut ends[0][k][end.index()];
                rule.mitred = true;
                rule.places.extend([
                    edge_place(edges[k]),
                    domain_place(SheetDomainRef::Panel(other.leg)),
                    NoticePlace::point(rule.at),
                ]);
                if gap <= TOLERANCE {
                    return Err(at_corner(hems::NEEDS_GAP, &rule.places));
                }
                rule.wall.push(other.mitre((g, end), gap)[0]);
                rule.folded = Some(other.geometry.tangent_keep());
                met_hems.push((k, end, other));
                continue;
            }
            // (At Edge a bend ends where its edge does.)
            if d.position == SheetPosition::Edge {
                continue;
            }
            let mut met = existing_walls(&state, ctx.uid, &is_flange, thickness, g, end, gap);
            // Else a wall beside the end that the flange would pass into
            // (mitcad#2445: a lip on the top edge of a tray's wall).
            if met.is_empty() {
                let section: Vec<(&EdgeGeometry, f64)> = steps_geometry
                    .iter()
                    .zip(&walls)
                    .map(|(step, wall)| (&step[k], *wall))
                    .collect();
                met = walls_beside(
                    &state,
                    ctx.uid,
                    edges[k].panel,
                    thickness,
                    g,
                    end,
                    gap,
                    &section,
                );
            }
            let mut flat = false;
            for step in &mut ends {
                let rule = &mut step[k][end.index()];
                for (keep, place, coplanar) in &met {
                    rule.mitred = true;
                    rule.bend.push(*keep);
                    rule.wall.push(*keep);
                    rule.places.extend([edge_place(edges[k]), place.clone()]);
                    flat |= *coplanar;
                }
                if rule.mitred {
                    rule.places.push(NoticePlace::point(rule.at));
                }
            }
            if flat && gap <= TOLERANCE {
                return Err(at_corner(
                    "A wall of the flange that lies in one plane with an existing flange's wall \
                     needs a Corner Gap above 0 where they meet; at 0 they would touch over their \
                     cut faces.",
                    &ends[0][k][end.index()].places,
                ));
            }
        }
    }
    for (k, end, other) in &met_hems {
        let places = &ends[0][*k][end.index()].places;
        let keep = other.mitre((&geometry[*k], *end), gap)[1];
        let slot = (100 * slots[*k] + 60 + 4 * end.index()) as u32;
        hems::cut_leg(ctx, &mut state, thickness, other.leg, &keep, slot, places)?;
    }
    for (k, run) in members.iter().enumerate() {
        let rules: Vec<&[EndRule; 2]> = ends.iter().map(|step| &step[k]).collect();
        edge_flange(
            ctx,
            &mut state,
            run,
            (slots[k], count),
            &metrics,
            &walls,
            tangent,
            gap,
            &rules,
            (k == 0 && own_steps && d.hem.is_none()).then_some(d),
            d.keep_width,
        )?;
    }
    // The gap at each corner between the new walls of each step
    // (mitcad#2098), for a later flange on their edges.
    let uid = ctx.uid;
    for (s, step) in steps_geometry.iter().enumerate() {
        let reach = walls[s] + metrics[s].radius + 2.0 * thickness + gap;
        let slot = (s * count) as u32;
        state.gaps.extend(
            found
                .iter()
                .filter_map(|c| corner_gap(uid, step, &ends_of, c, (gap, reach)))
                .map(|mut g| {
                    // (`corner_gap` names the walls by edge, here by slot.)
                    for panel in &mut g.panels {
                        panel.slot = slots[panel.slot as usize] as u32 + slot;
                    }
                    g
                }),
        );
    }
    for (k, end, other) in &met_hems {
        let reach = walls[0] + metrics[0].radius + 2.0 * thickness + gap;
        let line = gap_line(
            (&geometry[*k], *end),
            (&other.geometry, other.end),
            ends[0][*k][end.index()].at,
            reach,
        );
        state.gaps.extend(line.map(|line| crate::sheet::SheetGap {
            panels: [
                other.leg,
                PanelId {
                    feature: uid,
                    slot: slots[*k] as u32,
                },
            ],
            line,
            width: gap,
        }));
    }
    // The rules' corner relief at the corners between the flange's edges
    // that it opens (mitcad#2411; a corner across a recorded gap has no
    // junction of the two bends to relieve) and where its bends meet other
    // bends at a corner of their panel (mitcad#2342). A flange with a relief
    // of its own keeps its corners as they are.
    if relieving {
        let bend = |k: usize| BendId {
            feature: uid,
            slot: slots[k] as u32,
        };
        let mut pairs: Vec<[BendId; 2]> = found
            .iter()
            .zip(opened.iter().zip(&folded))
            .filter_map(|(c, (open, folded))| {
                let [a, b] = c.edges.map(bend);
                (*open || (*folded && !named.contains(&[a.min(b), a.max(b)]))).then_some([a, b])
            })
            .collect();
        for (k, edge) in edges.iter().enumerate() {
            for other in super::relief::corner_bends(&state, edge.panel, bend(k)) {
                if other.feature != uid && !pairs.contains(&[bend(k), other]) {
                    pairs.push([bend(k), other]);
                }
            }
        }
        state = super::relief::flange_corner_reliefs(ctx, state, &rules, &pairs)?;
    }
    // Walls that still meet: the refusal paints them, as the input sheet
    // has them, and their corner (mitcad#1877).
    let uid = ctx.uid;
    let meeting = |walls: &[SheetDomainRef]| -> Vec<NoticePlace> {
        let edge_of = |domain: &SheetDomainRef| {
            let slot = match domain {
                SheetDomainRef::Panel(p) if p.feature == uid => Some(p.slot as usize),
                SheetDomainRef::Bend(b) if b.feature == uid => Some(b.slot as usize),
                _ => None,
            };
            // (A section's later steps on the edge `slot % count`; a run's
            // slot is its first edge's, mitcad#5746.)
            slot.filter(|k| *k < count * ends.len())
                .map(|k| group_of[k % count])
        };
        let mut places: Vec<NoticePlace> = walls
            .iter()
            .map(|domain| match edge_of(domain) {
                Some(k) => edge_place(edges[k]),
                None => domain_place(*domain),
            })
            .collect();
        let named = places.clone();
        for k in walls.iter().filter_map(edge_of) {
            for rule in &ends[0][k] {
                if named.iter().all(|p| rule.places.contains(p)) {
                    places.extend(rule.places.iter().cloned());
                }
            }
        }
        places
    };
    // A flange on one edge without a Corner Gap of its own came here for a
    // wall beside its end (mitcad#2445): the Flange panel shows it no
    // Corner Gap, so its refusal says what it does show.
    // Edges in several groups that meet none of each other (mitcad#4051):
    // walls of two groups that run into each other are no corner a Corner
    // Gap opens.
    // One edge: also the slot route, naming the other wall (mitcad#5004).
    let one_edge = d.boundaries.is_empty() && d.corner_gap.is_none();
    let own = ctx.feature_name(ctx.uid);
    let advice = if one_edge {
        WALL_CLEARS
    } else if apart(edges.len(), &found) {
        ". Edges that do not meet at a corner get walls of their own, which must clear each \
         other: change the flange's angle, length or position, or put those edges in flanges of \
         their own; where walls meet at a corner, a larger Corner Gap opens it."
    } else {
        ". Make the Corner Gap larger, or change the flange's angle, length or position so that \
         its walls clear each other at the corners."
    };
    publish_placed(ctx, state, &rules, None, &meeting).map_err(|e| {
        if one_edge {
            wall_clears(e, &own)
        } else {
            advised(e, advice)
        }
    })
}

/// What a flange on one edge whose wall passes into another wall of the
/// sheet changes (mitcad#2445).
pub(super) const WALL_CLEARS: &str = ". Flip the flange, or make it shorter or narrower (its \
     Length or Width), so that its wall clears the sheet's other walls.";

/// The refusal of a flange on one edge named `own` whose wall meets
/// another wall of the sheet, with what to change ([`WALL_CLEARS`],
/// mitcad#2445). Where it passes through a wall of another feature, a tab
/// may be meant to go through a slot (mitcad#5004): the slot is cut in
/// that wall, named, before this flange, or drawn as a hole in this
/// flange's profile, as walls that pass through each other are refused
/// whatever a later feature cuts (mitcad#1409). Other refusals as they are.
pub(super) fn wall_clears(e: String, own: &str) -> String {
    if !e.contains("pass through each other") {
        return advised(e, WALL_CLEARS);
    }
    let error = FeatureError::from_text(&e);
    let advice = match other_wall(&error.message, own) {
        Some(other) => format!(
            ". Flip the flange, or make it shorter or narrower (its Length or Width), so that \
             its wall clears the sheet's other walls. Where a tab goes through a slot, cut the \
             slot in {other} before this flange, or draw the slot as a hole in this flange's \
             profile (Edit Profile)."
        ),
        None => WALL_CLEARS.to_owned(),
    };
    error.suffixed(&advice).text()
}

/// The wall of another feature in a refusal of two walls that pass through
/// each other (`sheet walls SheetFlange1 and SheetFlange3 pass through
/// each other`, the walls named as the timeline shows them): the one that
/// is no wall or bend of the feature named `own` (`own`, `own (wall 2)`,
/// `own (bend)`). None when the text names no such pair, or both walls or
/// neither are `own`'s.
fn other_wall<'a>(message: &'a str, own: &str) -> Option<&'a str> {
    // (The refusal's words, put together: no message of their own.)
    let named = ["sheet", "walls "].join(" ");
    let start = message.find(&named)? + named.len();
    let end = start + message[start..].find("pass through each other")?;
    let pair = message[start..end].strip_suffix(' ')?;
    let owned = |wall: &str| {
        wall.strip_prefix(own)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(" ("))
    };
    // (A name may hold " and " itself: each split is tried.)
    pair.match_indices(" and ").find_map(|(at, and)| {
        let (first, second) = (&pair[..at], &pair[at + and.len()..]);
        match (owned(first), owned(second)) {
            (true, false) => Some(second),
            (false, true) => Some(first),
            _ => None,
        }
    })
}

/// A refusal of walls that meet (the kernel's `pass through each other`
/// or `touch over a face`) with `advice` after it; other refusals as they
/// are.
pub(super) fn advised(e: String, advice: &str) -> String {
    if e.contains("pass through each other") || e.contains("touch over a face") {
        FeatureError::from_text(&e).suffixed(advice).text()
    } else {
        e
    }
}

/// Hems that meet at a corner (mitcad#7348).
#[path = "flange_hems.rs"]
pub(super) mod hems;

#[cfg(test)]
#[path = "flange_edges_tests.rs"]
mod tests;

// Edges that go on from each other in a line (mitcad#5746).
#[cfg(test)]
#[path = "flange_edges_line_5746_tests.rs"]
mod line_5746_tests;
