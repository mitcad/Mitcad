// SPDX-License-Identifier: MIT
//! Profile regions: the bounded faces of the planar arrangement of the
//! sketch's profile curves (the profiles).
//!
//! 1. Every pair of curves whose bounds come near each other is intersected
//!    (`intersect.rs`; the pairs found by a sweep along x, mitcad#4885);
//!    curves are cut
//!    at the intersections and their own ends. Points closer than the
//!    tolerance are one vertex; overlapping pieces are kept once, as are
//!    closed curves on each other that nothing cuts (a circle drawn twice).
//! 2. Pieces with a free end (dangling curves) and bridges (pieces with the
//!    same face on both sides) bound nothing and are dropped, repeatedly.
//!    Pieces of one curve that meet only each other join again.
//! 3. Half-edges are sorted around each vertex by direction, ties (touching
//!    curves, also those that cross back within the tolerance, mitcad#7298)
//!    by curvature, and faces are traced keeping the face on the left. A
//!    counter-clockwise cycle bounds a face; a clockwise one is the outside
//!    of a connected part, which becomes a hole of the smallest face of
//!    another part around it. A cycle through a vertex twice is split there
//!    into loops.
//! 4. A segment is named by its curve and the other curves at its ends, in
//!    the curve's direction (`c3[c2,c4]`, `c3[c2+c5,c4]`, `-` for none),
//!    with `#k` along the curve for repeats; a curve that is a loop by
//!    itself is `c5`. A region is named by its outer loop's segments.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::TAU;

use super::geometry::{
    Curve2, P2, add, cross, dist, dot, norm, polygon_area, polygon_centroid, polygon_contains,
    scale, sub,
};
use super::intersect::intersections_with_contact;
use crate::ids::EntityUid;
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry};
use crate::topo::{CurveId, RegionKey, SegmentKey};

/// The smallest tolerance of the arrangement (mm): intersections within
/// it, split points within ten of it one vertex, pieces within a hundred
/// of it degenerate. (Not below 1e-6 mm: the solved positions of imported
/// designs differ by that much where lines were meant to coincide.) A
/// sketch over 1 m across has a larger tolerance by its size.
const FLOOR: f64 = 1e-6;

/// The least distance (mm) within which a curve's end lies on another
/// curve and meets it: the resolution of the `.f3d` designs' own geometry
/// (the import's `EDGE_TOLERANCE`), whose stored sketches are solved only
/// that far, and the gap the profile faces heal (`geometry/src/profile.cpp`,
/// `kHealGap`). In mitcad#2557 a ring cut by 32 radial lines, patterned
/// about a centre 1.06e-6 mm off the circle they end on, had four lines
/// end 1.0–1.1e-6 mm short of it, which a contact of 1e-6 mm left
/// dangling: 28 pieces of the ring where the file's sketch has 32.
///
/// Only the contact takes it, not the arrangement's [`FLOOR`]: points
/// merge within ten tolerances, so a floor of 1e-5 mm made points up to
/// 1e-4 mm apart one vertex while the pieces' curves keep their own ends,
/// and a profile loop of such pieces has gaps over the 1e-5 mm the profile
/// heals (mitcad#2567: "it does not connect to the previous segment of its
/// loop", and regions of other designs that changed).
pub(crate) const RESOLUTION: f64 = 1e-5;

/// A curve that bounds profiles.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionCurve {
    pub uid: CurveId,
    pub curve: Curve2,
    /// The pieces of a composite curve (a text glyph's contour), each on
    /// [0, 1], piece k covering the parameters [k, k + 1] of `curve`: a
    /// profile segment on it is made of the pieces, so that its faces
    /// follow them. Empty for an ordinary curve.
    pub parts: Vec<Curve2>,
    /// How many of the pieces make each profile edge, in order (a text's
    /// stored edges, mitcad#2930): a segment over all the pieces of one is
    /// one curve of them ([`crate::text::edge_curve`]), one face. Empty: an
    /// edge per piece.
    pub edges: Vec<usize>,
}

impl RegionCurve {
    pub fn new(uid: impl Into<CurveId>, curve: Curve2) -> Self {
        Self {
            uid: uid.into(),
            curve,
            parts: Vec::new(),
            edges: Vec::new(),
        }
    }

    /// The edge of [`RegionCurve::edges`] of several pieces that piece `k`
    /// (of the pieces, modulo their count) is in: its first piece, its
    /// piece count, its curve, and whether that curve's parameters run
    /// from 0 to the piece count, piece by piece as the composite curve's
    /// do (mitcad#5497: then a cut inside the edge is a piece of that
    /// curve; quadratic pieces that continue each other tangentially make
    /// a curve over other parameters). None for an edge of one piece.
    fn edge_at(&self, k: usize) -> Option<(usize, usize, Curve2, bool)> {
        let m = self.parts.len();
        if self.edges.iter().sum::<usize>() != m || m == 0 {
            return None;
        }
        let k = k % m;
        let mut first = 0;
        for &n in &self.edges {
            if k < first + n {
                let curve = (n > 1)
                    .then(|| super::text::edge_curve(&self.parts[first..first + n]))
                    .flatten()?;
                let (lo, hi) = curve.domain();
                let along = lo.abs() <= 1e-12 && (hi - n as f64).abs() <= 1e-9;
                return Some((first, n, curve, along));
            }
            first += n;
        }
        None
    }

    /// The profile geometry of the piece `[t0, t1]` (for a closed curve
    /// `t1` may pass the end of the domain), in the curve's direction. A
    /// spline's piece that is empty once its ends snap to its knots is no
    /// segment (mitcad#3402): the loop is open there and its profile
    /// refused, not the program stopped.
    pub fn geometry(&self, t0: f64, t1: f64) -> Vec<SegmentGeometry> {
        if self.parts.is_empty() {
            return self.curve.piece(t0, t1).into_iter().collect();
        }
        let m = self.parts.len();
        let eps = 1e-9;
        let mut out = Vec::new();
        let mut t = t0;
        while t < t1 - eps {
            let mut k = t.floor();
            if t - k > 1.0 - eps {
                k += 1.0;
            }
            // An edge of several pieces: one curve of them, whole or the
            // part of it within [t0, t1] (mitcad#5497: a letter of the
            // file's own outlines cut inside one of its edges by the circle
            // it stands on is one piece there, as the file's edge is).
            if let Some((first, n, edge, along)) = self.edge_at(k as usize) {
                let base = k - ((k as usize) % m - first) as f64;
                let (a, b) = ((t - base).max(0.0), (t1 - base).min(n as f64));
                let whole = a <= eps && b >= n as f64 - eps;
                if whole || along {
                    if whole {
                        out.push(edge.whole());
                    } else if b - a > eps {
                        out.extend(edge.piece(a, b));
                    }
                    t = base + b;
                    continue;
                }
            }
            let end = (k + 1.0).min(t1);
            let part = &self.parts[(k as usize) % m];
            let (a, b) = ((t - k).max(0.0), (end - k).min(1.0));
            if b - a > eps {
                if a <= eps && b >= 1.0 - eps {
                    out.push(part.whole());
                } else {
                    out.extend(part.piece(a, b));
                }
            }
            t = end;
        }
        // A cut a hair's breadth past a joint of the pieces (mitcad#5497: a
        // text's letter crossed by a circle where the file's own outline
        // has a joint) leaves a sliver of the piece beyond the joint, which
        // the profile face's healing drops as too small and then refuses
        // the face for its changed edges: the next piece runs on to the cut
        // instead.
        if out.len() > 1 && (t0 - t0.round()).abs() > eps {
            let start = movable_ends(&out[0]).map(|(start, _)| start);
            if let Some(start) = start
                && piece_length(&out[0]).is_some_and(|l| l <= RESOLUTION)
                && movable_ends(&out[1]).is_some()
            {
                out.remove(0);
                move_end(&mut out[0], true, start);
            }
        }
        if out.len() > 1 && (t1 - t1.round()).abs() > eps {
            let last = out.len() - 1;
            let end = movable_ends(&out[last]).map(|(_, end)| end);
            if let Some(end) = end
                && piece_length(&out[last]).is_some_and(|l| l <= RESOLUTION)
                && movable_ends(&out[last - 1]).is_some()
            {
                out.pop();
                move_end(&mut out[last - 1], false, end);
            }
        }
        out
    }

    /// The whole curve as profile geometry.
    pub fn whole(&self) -> Vec<SegmentGeometry> {
        if self.parts.is_empty() {
            vec![self.curve.whole()]
        } else if self.edges.is_empty() {
            self.parts.iter().map(Curve2::whole).collect()
        } else {
            self.geometry(0.0, self.parts.len() as f64)
        }
    }
}

/// A region with its measures.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub profile: ProfileRegion,
    /// Area in mm² (outer loop less holes, from sampled boundaries).
    pub area: f64,
    pub centroid: P2,
    /// The outer loop sampled counter-clockwise.
    pub outline: Vec<P2>,
    /// The inner loops (holes) sampled.
    pub holes: Vec<Vec<P2>>,
}

#[derive(Debug, Clone, Copy)]
struct Split {
    t: f64,
    point: P2,
    /// The curve's own end point (exact), preferred as the vertex position.
    end: bool,
}

#[derive(Debug, Clone)]
struct Edge {
    curve: usize,
    t0: f64,
    /// After `t0`; for closed curves it may pass the end of the domain.
    t1: f64,
    /// None for a closed curve that is a loop by itself.
    v0: Option<usize>,
    v1: Option<usize>,
    /// A stored sketch curve bounds this piece, including one coincident
    /// with an implicit face edge. Both roles survive overlap deduplication.
    sketch_boundary: bool,
    face_boundary: bool,
    alive: bool,
}

struct Arrangement<'a> {
    curves: &'a [RegionCurve],
    /// The bounds of each whole curve ([`Curve2::bounds`]), computed once.
    bounds: Vec<(P2, P2)>,
    tol: f64,
    vertices: Vec<P2>,
    edges: Vec<Edge>,
    /// Pieces of a supporting face's edge left out for a stored curve on
    /// them: (the face edge's curve, the stored curve), by curve index
    /// ([`Layout::aliases`]).
    replaced: Vec<(usize, usize)>,
}

/// Computes the regions of the curves (in any order; the result is sorted
/// by key).
pub fn regions(curves: &[RegionCurve]) -> Vec<Region> {
    regions_and_layout(curves).0
}

/// [`regions`] with how they lie against each other.
pub fn regions_and_layout(curves: &[RegionCurve]) -> (Vec<Region>, Layout) {
    if curves.is_empty() {
        return (Vec::new(), Layout::default());
    }
    let bounds: Vec<(P2, P2)> = curves.iter().map(|c| c.curve.bounds()).collect();
    let parts = far_apart(&bounds);
    if parts.len() < 2 {
        return arranged(curves, bounds);
    }
    side_by_side(
        parts
            .iter()
            .map(|part| {
                let own: Vec<RegionCurve> = part.iter().map(|&i| curves[i].clone()).collect();
                arranged(&own, part.iter().map(|&i| bounds[i]).collect())
            })
            .collect(),
    )
}

/// The box round all of `bounds`.
fn whole_box(bounds: &[(P2, P2)]) -> (P2, P2) {
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for (lo, hi) in bounds {
        for k in 0..2 {
            min[k] = min[k].min(lo[k]);
            max[k] = max[k].max(hi[k]);
        }
    }
    (min, max)
}

/// The regions of curves with one tolerance, by how far they reach.
fn arranged(curves: &[RegionCurve], bounds: Vec<(P2, P2)>) -> (Vec<Region>, Layout) {
    let (min, max) = whole_box(&bounds);
    let size = dist(min, max).max(1.0);
    // (Far from the origin no finer than the coordinates themselves.)
    let away = [min, max]
        .iter()
        .flatten()
        .fold(0.0_f64, |m, v| m.max(v.abs()));
    let tol = (1e-9 * size).max(FLOOR).max(1e-14 * away);
    let mut arrangement = Arrangement::new(curves, bounds, tol);
    // The open ends before the first piece is dropped (mitcad#5753): the
    // pruning works inwards from them, and what it drops later ends at
    // joins, not at open ends.
    let open_ends = arrangement.open_ends();
    // The ends that meet something, while every curve still has its pieces
    // (mitcad#7657).
    let end_joins = arrangement.end_joins();
    let loop_breaks = arrangement.clean();
    let (regions, mut layout) = arrangement.regions();
    layout.open_ends = open_ends;
    layout.end_joins = end_joins;
    layout.loop_breaks = loop_breaks;
    (regions, layout)
}

/// From this extent on (mm) a sketch's curves are looked at in groups that
/// lie apart ([`far_apart`]): the arrangement's tolerance, a share of the
/// extent, is a micrometre there.
const APART_EXTENT: f64 = 1e6;

/// The curves (by index, in their order) in groups whose boxes lie apart,
/// for a sketch over a kilometre across (mitcad#6194: an imported sketch
/// with a drawing's texts 3400 km from the profile, whose sides of 19 mm
/// a tolerance of 3.4 mm took for one another). Curves in boxes apart
/// neither meet nor lie inside one another, so each group's regions are
/// found alone, with the tolerance of its own extent. Boxes nearer than a
/// thousand tolerances of the whole sketch stay together; one group for any
/// other sketch.
fn far_apart(bounds: &[(P2, P2)]) -> Vec<Vec<usize>> {
    let (min, max) = whole_box(bounds);
    let size = dist(min, max);
    if !size.is_finite() || size <= APART_EXTENT {
        return vec![(0..bounds.len()).collect()];
    }
    let gap = 1e-6 * size;
    let near = |a: &(P2, P2), b: &(P2, P2)| {
        (0..2).all(|k| a.0[k] <= b.1[k] + gap && b.0[k] <= a.1[k] + gap)
    };
    let mut groups: Vec<((P2, P2), Vec<usize>)> = Vec::new();
    for (i, own) in bounds.iter().enumerate() {
        // The new curve with every group it is near; the grown box can
        // reach further groups.
        let mut joined = (*own, vec![i]);
        while let Some(k) = groups.iter().position(|(at, _)| near(at, &joined.0)) {
            let (at, members) = groups.swap_remove(k);
            joined.0 = whole_box(&[at, joined.0]);
            joined.1.extend(members);
        }
        groups.push(joined);
    }
    let mut parts: Vec<Vec<usize>> = groups
        .into_iter()
        .map(|(_, mut members)| {
            members.sort_unstable();
            members
        })
        .collect();
    parts.sort_unstable();
    parts
}

/// The regions and layouts of groups of curves apart from each other
/// ([`far_apart`]) as those of one sketch.
fn side_by_side(parts: Vec<(Vec<Region>, Layout)>) -> (Vec<Region>, Layout) {
    let mut regions: Vec<(usize, usize, Region)> = Vec::new();
    let mut layouts = Vec::new();
    for (part, (own, layout)) in parts.into_iter().enumerate() {
        regions.extend(own.into_iter().enumerate().map(|(i, r)| (part, i, r)));
        layouts.push(layout);
    }
    regions.sort_by(|a, b| a.2.profile.key.cmp(&b.2.profile.key));
    let places: BTreeMap<(usize, usize), usize> = regions
        .iter()
        .enumerate()
        .map(|(place, (part, i, _))| ((*part, *i), place))
        .collect();
    let mut whole = Layout::default();
    for (part, layout) in layouts.into_iter().enumerate() {
        let (vertices, edges) = (whole.curves_at.len(), whole.edges.len());
        whole.curves_at.extend(layout.curves_at);
        whole
            .edges
            .extend(layout.edges.into_iter().map(|e| LayoutEdge {
                ends: e.ends.map(|(a, b)| (a + vertices, b + vertices)),
                next: e.next.map(|n| n + edges),
                sides: e.sides.map(|side| {
                    side.map(|s| LayoutSide {
                        region: places[&(part, s.region)],
                        outer: s.outer,
                    })
                }),
                ..e
            }));
        whole.aliases.extend(layout.aliases);
        whole.crossings.extend(layout.crossings);
        whole.automatic.extend(layout.automatic);
        whole.open_ends.extend(layout.open_ends);
        whole.end_joins.extend(layout.end_joins);
        whole.loop_breaks.extend(layout.loop_breaks);
    }
    (regions.into_iter().map(|(_, _, r)| r).collect(), whole)
}

/// Regions bounded by the sketch and its supporting face. Face edges
/// split the arrangement without becoming sketch entities. Keep material
/// inside the face (including its islands, excluding its holes), together
/// with the sketch's own bounded regions outside it.
pub fn face_bounded_regions(curves: &[RegionCurve]) -> (Vec<Region>, Layout) {
    let (regions, mut layout) = regions_and_layout(curves);
    let outside = regions.len();
    let mut adjacent = vec![Vec::new(); outside + 1];
    for edge in &layout.edges {
        let a = edge.sides[0].map_or(outside, |s| s.region);
        let b = edge.sides[1].map_or(outside, |s| s.region);
        if a != b {
            let boundary = edge.face_boundary;
            adjacent[a].push((b, boundary, edge.sketch_boundary));
            adjacent[b].push((a, boundary, edge.sketch_boundary));
        }
    }
    // Crossing a face edge changes material parity. Crossing a sketch
    // curve just moves to another piece of the same face material.
    let mut material = vec![None; outside + 1];
    material[outside] = Some(false);
    let mut todo = vec![outside];
    while let Some(at) = todo.pop() {
        for &(next, boundary, _) in &adjacent[at] {
            if material[next].is_none() {
                material[next] = Some(material[at].unwrap_or(false) ^ boundary);
                todo.push(next);
            }
        }
    }
    // With the implicit face edges removed, regions reachable from the
    // outside are not bounded by the sketch's own curves. This also
    // rejects off-face pieces made by an otherwise dangling open line.
    let mut unbounded = vec![false; outside + 1];
    unbounded[outside] = true;
    todo.push(outside);
    while let Some(at) = todo.pop() {
        for &(next, _, sketch_boundary) in &adjacent[at] {
            if !sketch_boundary && !unbounded[next] {
                unbounded[next] = true;
                todo.push(next);
            }
        }
    }
    let mut indices = vec![None; regions.len()];
    let mut kept = Vec::new();
    for (i, mut region) in regions.into_iter().enumerate() {
        if material[i].unwrap_or(false) || !unbounded[i] {
            // A face edge in a hole still belongs to this region's
            // identity. Losing that face must not turn an outside ring
            // into the sketch's whole original region under the same key.
            if region.profile.face_bounded() {
                region.profile.key = RegionKey::new(
                    region.profile.key.segments().cloned().chain(
                        region
                            .profile
                            .loops
                            .iter()
                            .flat_map(|l| &l.segments)
                            .filter(|s| s.key.curve.is_face_edge())
                            .map(|s| s.key.clone()),
                    ),
                )
                .expect("a region has a boundary");
            }
            kept.push((i, region));
        }
    }
    kept.sort_by(|a, b| a.1.profile.key.cmp(&b.1.profile.key));
    for (index, (before, _)) in kept.iter().enumerate() {
        indices[*before] = Some(index);
    }
    for edge in &mut layout.edges {
        for side in &mut edge.sides {
            *side = side.and_then(|s| {
                Some(LayoutSide {
                    region: indices[s.region]?,
                    outer: s.outer,
                })
            });
        }
    }
    (kept.into_iter().map(|(_, region)| region).collect(), layout)
}

/// The profiles of a sketch on a face ([`own_area_regions`]).
#[derive(Debug, Clone, Default)]
pub struct OwnAreaRegions {
    /// The regions, sorted by key.
    pub regions: Vec<Region>,
    /// How they lie against each other.
    pub layout: Layout,
    /// The pieces the automatic boundaries cut out of an own area, as
    /// profiles were bounded before mitcad#2197: a stored reference to one
    /// still means that piece, so that saved designs keep their bodies.
    pub earlier: Vec<Region>,
}

/// The regions of a sketch on a face (mitcad#2197). `own` are the curves
/// the user drew or chose (drawn curves, texts, projections the user made);
/// `automatic` the boundaries the user neither drew nor chose: the face's
/// own edges (mitcad#1138) and the outline projected when the sketch was
/// made (mitcad#2051, [`crate::Projection::automatic`]).
///
/// An own area (a region of the own curves alone, with its holes) is one
/// region whatever automatic boundaries cross it, keyed as the own curves
/// key it: a circle across the face's edge is one disc, a rectangle
/// reaching past the face one region with its holes, and a hole of the
/// face inside it makes no hole in it. Outside every own area the
/// automatic boundaries bound regions as [`face_bounded_regions`] finds
/// them: the face's leftover around the shapes, a region closed by drawn
/// lines and the face's edge, the outline alone. The layout's crossings
/// ([`Layout::crossings`]) are those of the own curves alone (mitcad#2233):
/// a drawn curve across an automatic boundary does not cross it.
pub fn own_area_regions(own: &[RegionCurve], automatic: &[RegionCurve]) -> OwnAreaRegions {
    let curves: Vec<RegionCurve> = own.iter().chain(automatic).cloned().collect();
    let (pieces, mut layout) = face_bounded_regions(&curves);
    let (areas, own_layout) = regions_and_layout(own);
    // Whether the sketch's curves cross is the own curves' matter alone
    // (mitcad#2233): the automatic boundaries are not curves the user drew,
    // and a circle across the outline projected on the face's edge is one
    // disc, not a crossing.
    layout.crossings = own_layout.crossings;
    // Which curves are automatic, so that the outline set can leave the
    // face's leftover out (mitcad#2903).
    layout.automatic = automatic.iter().map(|c| c.uid.clone()).collect();
    // The open ends among all the curves (mitcad#5753): a line that ends on
    // the face's edge closes a region with it and has no open end there.
    // Only the user's own curves have open ends to show: an open end of the
    // outline projected when the sketch was made is not the user's to join.
    let automatic_ids = &layout.automatic;
    layout
        .open_ends
        .retain(|end| !automatic_ids.contains(&end.curve));
    layout.end_joins.retain_mut(|join| {
        join.ends
            .retain(|end| !automatic_ids.contains(&CurveId::Curve(end.curve)));
        !join.ends.is_empty()
    });
    layout.loop_breaks.retain_mut(|found| {
        found.curves.retain(|curve| !automatic_ids.contains(curve));
        !found.curves.is_empty()
    });
    // The own area each piece lies in. The arrangement of all the curves
    // refines that of the own curves, so a piece lies in one area or in
    // none, and a point deep inside it tells which.
    //
    // A piece bounded as an area is (the same outer loop of the same own
    // curves, with no automatic boundary at its corners) is that area,
    // whatever the sampled outlines say (mitcad#5975): the outlines sample
    // an arc every 5 degrees, so a chord of a circle of 49 mm lies up to
    // 0.04 mm inside it, and a triangle of 3e-9 mm² between an arc and two
    // lines that meet 9e-5 mm outside it lay inside the sampled outline of
    // the area beyond a circle 0.00018 mm larger. Taken for a piece of that
    // area, the triangle was no region at all, and no profile could take it.
    let within: Vec<Option<usize>> = pieces
        .iter()
        .map(|piece| {
            if let Ok(a) = areas.binary_search_by(|a| a.profile.key.cmp(&piece.profile.key)) {
                return Some(a);
            }
            let p = deep_point(&piece.outline, &piece.holes, piece.centroid)?;
            areas.iter().position(|a| {
                polygon_contains(&a.outline, p) && !a.holes.iter().any(|h| polygon_contains(h, p))
            })
        })
        .collect();
    if within.iter().all(Option::is_none) {
        return OwnAreaRegions {
            regions: pieces,
            layout,
            earlier: Vec::new(),
        };
    }
    let area_keys: Vec<RegionKey> = areas.iter().map(|a| a.profile.key.clone()).collect();
    let piece_keys: Vec<RegionKey> = pieces.iter().map(|p| p.profile.key.clone()).collect();
    // An area that holds no piece (none was found inside it) stays out,
    // so that no two regions overlap: its pieces stay as they are.
    let mut used = vec![false; areas.len()];
    for &a in within.iter().flatten() {
        used[a] = true;
    }
    let mut merged: Vec<Region> = areas
        .into_iter()
        .zip(&used)
        .filter(|(_, used)| **used)
        .map(|(area, _)| area)
        .collect();
    let mut earlier = Vec::new();
    for (piece, at) in pieces.into_iter().zip(&within) {
        match at {
            Some(_) => earlier.push(piece),
            None => merged.push(piece),
        }
    }
    merged.sort_by(|a, b| a.profile.key.cmp(&b.profile.key));
    merged.dedup_by(|later, kept| later.profile.key == kept.profile.key);
    let index_of = |key: &RegionKey| merged.binary_search_by(|r| r.profile.key.cmp(key)).ok();
    earlier.retain(|piece| index_of(&piece.profile.key).is_none());
    // Each piece's region now: its area's, or its own.
    let target: Vec<Option<usize>> = within
        .iter()
        .zip(&piece_keys)
        .map(|(at, key)| index_of(at.map_or(key, |a| &area_keys[a])))
        .collect();
    // The curves on each area's outer loop and on its holes: an edge on
    // the outer boundary of a piece may be on a hole's of its area.
    let mut loops: HashMap<usize, (BTreeSet<CurveId>, BTreeSet<CurveId>)> = HashMap::new();
    for (a, key) in area_keys.iter().enumerate() {
        let Some(index) = index_of(key).filter(|_| used[a]) else {
            continue;
        };
        let mut outer = BTreeSet::new();
        let mut holes = BTreeSet::new();
        for (k, l) in merged[index].profile.loops.iter().enumerate() {
            let set = if k == 0 { &mut outer } else { &mut holes };
            set.extend(l.segments.iter().map(|s| s.key.curve.clone()));
        }
        loops.insert(index, (outer, holes));
    }
    for edge in &mut layout.edges {
        let LayoutEdge { curve, sides, .. } = edge;
        for side in sides.iter_mut() {
            *side = side.and_then(|s| {
                let region = target.get(s.region).copied().flatten()?;
                let outer = match loops.get(&region) {
                    Some((outer, holes)) if outer.contains(curve) && !holes.contains(curve) => true,
                    Some((outer, holes)) if holes.contains(curve) && !outer.contains(curve) => {
                        false
                    }
                    _ => s.outer,
                };
                Some(LayoutSide { region, outer })
            });
        }
    }
    OwnAreaRegions {
        regions: merged,
        layout,
        earlier,
    }
}

/// A point well inside the area of the sampled `outline` less its `holes`
/// (`centroid` its centroid): of the centroid and the middles of chords
/// across the area along both axes, the one farthest from its boundary, so
/// that the sampling of another outline along the same curves does not put
/// it on the wrong side. None for an area with no inside.
pub(crate) fn deep_point(outline: &[P2], holes: &[Vec<P2>], centroid: P2) -> Option<P2> {
    let rings: Vec<&[P2]> = std::iter::once(outline)
        .chain(holes.iter().map(Vec::as_slice))
        .collect();
    let inside =
        |p: P2| polygon_contains(outline, p) && !holes.iter().any(|h| polygon_contains(h, p));
    let depth = |p: P2| {
        rings
            .iter()
            .flat_map(|ring| {
                let n = ring.len();
                (0..n).map(move |k| segment_distance(ring[k], ring[(k + 1) % n], p))
            })
            .fold(f64::INFINITY, f64::min)
    };
    let mut candidates = vec![centroid];
    for axis in 0..2 {
        let across = 1 - axis;
        let (lo, hi) = outline
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[across]), hi.max(p[across]))
            });
        for i in 1..16 {
            // Off the even fractions, where a polygon's vertices often lie.
            let at = lo + (hi - lo) * (f64::from(i) + 0.0717) / 16.0;
            let mut cuts: Vec<f64> = Vec::new();
            for ring in &rings {
                let n = ring.len();
                for k in 0..n {
                    let (a, b) = (ring[k], ring[(k + 1) % n]);
                    if (a[across] <= at) != (b[across] <= at) {
                        let t = (at - a[across]) / (b[across] - a[across]);
                        cuts.push(a[axis] + t * (b[axis] - a[axis]));
                    }
                }
            }
            cuts.sort_by(f64::total_cmp);
            for pair in cuts.windows(2) {
                let mut p = [0.0; 2];
                p[axis] = (pair[0] + pair[1]) / 2.0;
                p[across] = at;
                candidates.push(p);
            }
        }
    }
    candidates
        .into_iter()
        .filter(|&p| inside(p))
        .map(|p| (depth(p), p))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, p)| p)
}

/// Whether `t` is an end of an open curve.
/// Calls `each` with the pairs of curves (lower index first, each pair
/// once) whose bounds come within
/// `reach` of each other (spline bounds are their control polygons, which
/// contain them), found by a sweep along x (mitcad#4885): the curves by the
/// low end of their bounds, each against those that start before its high
/// end. A curve with bounds that are not finite is compared with every
/// other, as when every pair was compared.
pub(crate) fn for_near_pairs(bounds: &[(P2, P2)], reach: f64, mut each: impl FnMut(usize, usize)) {
    let finite = |b: &(P2, P2)| b.0.iter().chain(&b.1).all(|v| v.is_finite());
    let apart = |a: (P2, P2), b: (P2, P2)| {
        a.0[0] > b.1[0] + reach
            || b.0[0] > a.1[0] + reach
            || a.0[1] > b.1[1] + reach
            || b.0[1] > a.1[1] + reach
    };
    let (mut order, odd): (Vec<usize>, Vec<usize>) =
        (0..bounds.len()).partition(|&i| finite(&bounds[i]));
    order.sort_by(|&a, &b| bounds[a].0[0].total_cmp(&bounds[b].0[0]));
    for (k, &i) in order.iter().enumerate() {
        let a = bounds[i];
        for &j in &order[k + 1..] {
            let b = bounds[j];
            // The later ones start farther along x still.
            if b.0[0] > a.1[0] + reach {
                break;
            }
            if !apart(a, b) {
                each(i.min(j), i.max(j));
            }
        }
    }
    for &i in &odd {
        for j in 0..bounds.len() {
            if j != i && !(odd.contains(&j) && j < i) && !apart(bounds[i], bounds[j]) {
                each(i.min(j), i.max(j));
            }
        }
    }
}

/// The start and end of a profile piece whose ends are points of its own
/// (a line's, a clamped spline's first and last poles), which can be
/// moved onto another point without changing the rest of it; None for a
/// round curve, whose ends lie where its angles put them.
fn movable_ends(g: &SegmentGeometry) -> Option<(P2, P2)> {
    match g {
        SegmentGeometry::Line { start, end } => Some((*start, *end)),
        SegmentGeometry::BSpline {
            degree,
            poles,
            multiplicities,
            periodic: false,
            ..
        } if poles.len() >= 2
            && multiplicities.first() == Some(&(*degree + 1))
            && multiplicities.last() == Some(&(*degree + 1)) =>
        {
            Some((poles[0], poles[poles.len() - 1]))
        }
        _ => None,
    }
}

/// Moves the start (or the end) of a piece of [`movable_ends`] to `p`.
fn move_end(g: &mut SegmentGeometry, at_start: bool, p: P2) {
    match g {
        SegmentGeometry::Line { start, end } => {
            if at_start {
                *start = p;
            } else {
                *end = p;
            }
        }
        SegmentGeometry::BSpline { poles, .. } if !poles.is_empty() => {
            let i = if at_start { 0 } else { poles.len() - 1 };
            poles[i] = p;
        }
        _ => {}
    }
}

/// The length of a line, or of a spline's control polygon (no shorter
/// than the spline); None for another piece.
fn piece_length(g: &SegmentGeometry) -> Option<f64> {
    match g {
        SegmentGeometry::Line { start, end } => Some(dist(*start, *end)),
        SegmentGeometry::BSpline { poles, .. } => {
            Some(poles.windows(2).map(|w| dist(w[0], w[1])).sum())
        }
        _ => None,
    }
}

fn is_end(curve: &Curve2, t: f64) -> bool {
    if curve.is_closed() {
        return false;
    }
    let (lo, hi) = curve.domain();
    let eps = 1e-12 * (hi - lo).abs().max(1.0);
    (t - lo).abs() <= eps || (t - hi).abs() <= eps
}

impl<'a> Arrangement<'a> {
    fn new(curves: &'a [RegionCurve], bounds: Vec<(P2, P2)>, tol: f64) -> Self {
        let n = curves.len();
        let mut splits: Vec<Vec<Split>> = vec![Vec::new(); n];
        for (i, c) in curves.iter().enumerate() {
            if let Some((start, end)) = c.curve.ends() {
                let (lo, hi) = c.curve.domain();
                splits[i].push(Split {
                    t: lo,
                    point: start,
                    end: true,
                });
                splits[i].push(Split {
                    t: hi,
                    point: end,
                    end: true,
                });
            }
        }
        let reach = 10.0 * tol;
        // A curve's end meets another curve within the designs' resolution
        // (`RESOLUTION`), and no closer than the arrangement's tolerance.
        let contact = tol.max(RESOLUTION);
        // The cuts each pair of curves whose bounds come within reach makes,
        // each noted with the other curve (mitcad#4885: the pairs are found
        // by a sweep along x: trying every pair grows with the square of the
        // curves, 200 million pairs for a drawing of 20 000 polyline
        // segments).
        let mut found: Vec<Vec<(usize, Split)>> = vec![Vec::new(); n];
        for_near_pairs(&bounds, reach, |i, j| {
            let (ci, cj) = (&curves[i].curve, &curves[j].curve);
            for hit in intersections_with_contact(ci, cj, tol, contact) {
                let (end_i, end_j) = (is_end(ci, hit.ta), is_end(cj, hit.tb));
                // The exact end point of whichever curve ends there.
                let point = if end_i {
                    ci.point(hit.ta)
                } else if end_j {
                    cj.point(hit.tb)
                } else {
                    hit.point
                };
                found[i].push((
                    j,
                    Split {
                        t: ci.wrap(hit.ta),
                        point,
                        end: end_i || end_j,
                    },
                ));
                found[j].push((
                    i,
                    Split {
                        t: cj.wrap(hit.tb),
                        point,
                        end: end_i || end_j,
                    },
                ));
            }
        });
        // In the order of the other curves, as when every pair was tried in
        // turn: the vertices and pieces come out the same (the sort is
        // stable, so one pair's cuts keep their order).
        for (list, mut cuts) in splits.iter_mut().zip(found) {
            cuts.sort_by_key(|(other, _)| *other);
            list.extend(cuts.into_iter().map(|(_, split)| split));
        }

        // Vertices: split points closer than the tolerance are one.
        let mut all: Vec<(usize, usize)> = Vec::new();
        for (i, list) in splits.iter().enumerate() {
            for k in 0..list.len() {
                all.push((i, k));
            }
        }
        let point = |&(i, k): &(usize, usize)| splits[i][k].point;
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.sort_by(|a, b| point(&all[*a])[0].total_cmp(&point(&all[*b])[0]));
        let mut parent: Vec<usize> = (0..all.len()).collect();
        fn find(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        for (oi, &a) in order.iter().enumerate() {
            let pa = point(&all[a]);
            for &b in &order[oi + 1..] {
                let pb = point(&all[b]);
                if pb[0] - pa[0] > reach {
                    break;
                }
                if dist(pa, pb) <= reach {
                    let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                    if ra != rb {
                        parent[ra.max(rb)] = ra.min(rb);
                    }
                }
            }
        }
        let mut vertex_of_root: BTreeMap<usize, usize> = BTreeMap::new();
        let mut vertices: Vec<P2> = Vec::new();
        let mut is_exact: Vec<bool> = Vec::new();
        let mut vertex_of = vec![0; all.len()];
        for a in 0..all.len() {
            let root = find(&mut parent, a);
            let (i, k) = all[a];
            let s = splits[i][k];
            let v = *vertex_of_root.entry(root).or_insert_with(|| {
                vertices.push(s.point);
                is_exact.push(s.end);
                vertices.len() - 1
            });
            if s.end && !is_exact[v] {
                vertices[v] = s.point;
                is_exact[v] = true;
            }
            vertex_of[a] = v;
        }

        // Edges: the pieces between consecutive cuts of each curve.
        let mut edges = Vec::new();
        let mut index = 0;
        for (i, list) in splits.iter().enumerate() {
            let curve = &curves[i].curve;
            let (lo, hi) = curve.domain();
            let mut cuts: Vec<(f64, usize)> = list
                .iter()
                .enumerate()
                .map(|(k, s)| (s.t, vertex_of[index + k]))
                .collect();
            index += list.len();
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            // One cut per vertex in a row: the same point found twice.
            cuts.dedup_by(|b, a| a.1 == b.1 && (b.0 - a.0).abs() <= 1e-9 * (hi - lo).max(1.0));
            if curve.is_closed() {
                if cuts.len() > 1 && cuts[0].1 == cuts[cuts.len() - 1].1 {
                    let first = cuts[0].0 + (hi - lo);
                    let last = cuts[cuts.len() - 1].0;
                    if (first - last).abs() <= 1e-9 * (hi - lo).max(1.0) {
                        cuts.pop();
                    }
                }
                match cuts.len() {
                    0 => edges.push(Edge {
                        curve: i,
                        t0: lo,
                        t1: hi,
                        v0: None,
                        v1: None,
                        sketch_boundary: !curves[i].uid.is_face_edge(),
                        face_boundary: curves[i].uid.is_face_edge(),
                        alive: true,
                    }),
                    m => {
                        for k in 0..m {
                            let (t0, v0) = cuts[k];
                            let (t1, v1) = if k + 1 < m {
                                cuts[k + 1]
                            } else {
                                (cuts[0].0 + (hi - lo), cuts[0].1)
                            };
                            edges.push(Edge {
                                curve: i,
                                t0,
                                t1,
                                v0: Some(v0),
                                v1: Some(v1),
                                sketch_boundary: !curves[i].uid.is_face_edge(),
                                face_boundary: curves[i].uid.is_face_edge(),
                                alive: true,
                            });
                        }
                    }
                }
            } else {
                for w in cuts.windows(2) {
                    edges.push(Edge {
                        curve: i,
                        t0: w[0].0,
                        t1: w[1].0,
                        v0: Some(w[0].1),
                        v1: Some(w[1].1),
                        sketch_boundary: !curves[i].uid.is_face_edge(),
                        face_boundary: curves[i].uid.is_face_edge(),
                        alive: true,
                    });
                }
            }
        }
        let mut arrangement = Self {
            curves,
            bounds,
            tol,
            vertices,
            edges,
            replaced: Vec::new(),
        };
        arrangement.drop_degenerate();
        arrangement
    }

    fn curve(&self, e: usize) -> &Curve2 {
        &self.curves[self.edges[e].curve].curve
    }

    /// A point and derivatives of an edge's curve, with the parameter of a
    /// closed spline wrapped.
    fn eval(&self, e: usize, t: f64) -> [P2; 3] {
        let curve = self.curve(e);
        let (lo, hi) = curve.domain();
        let t = if matches!(curve, Curve2::Nurbs(_)) && t > hi {
            lo + (t - hi)
        } else {
            t
        };
        curve.eval(t)
    }

    fn samples(&self, e: usize) -> Vec<P2> {
        let edge = &self.edges[e];
        self.curve(e)
            .sample_params(edge.t0, edge.t1)
            .into_iter()
            .map(|t| self.eval(e, t)[0])
            .collect()
    }

    fn length(&self, e: usize) -> f64 {
        self.samples(e).windows(2).map(|w| dist(w[0], w[1])).sum()
    }

    /// Drops pieces of no length and pieces that repeat another.
    fn drop_degenerate(&mut self) {
        for e in 0..self.edges.len() {
            if self.edges[e].v0.is_some()
                && self.edges[e].v0 == self.edges[e].v1
                && self.length(e) <= 100.0 * self.tol
            {
                self.edges[e].alive = false;
            }
        }
        // Overlapping curves: the same ends and the same middle.
        let mids: Vec<Option<P2>> = (0..self.edges.len())
            .map(|e| {
                let edge = &self.edges[e];
                (edge.alive && edge.v0.is_some())
                    .then(|| self.eval(e, (edge.t0 + edge.t1) / 2.0)[0])
            })
            .collect();
        let ends = |x: &Edge| {
            let (a, b) = (x.v0.unwrap_or(usize::MAX), x.v1.unwrap_or(usize::MAX));
            (a.min(b), a.max(b))
        };
        // The pieces with a middle by their ends, in order: only pieces with
        // the same ends can repeat each other (mitcad#889: every pair of 5 000
        // pieces was compared).
        let mut by_ends: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (e, mid) in mids.iter().enumerate() {
            if mid.is_some() {
                by_ends.entry(ends(&self.edges[e])).or_default().push(e);
            }
        }
        for e in 0..self.edges.len() {
            let Some(me) = mids[e] else { continue };
            if !self.edges[e].alive {
                continue;
            }
            let same_ends = &by_ends[&ends(&self.edges[e])];
            let later = same_ends.partition_point(|&f| f <= e);
            for &f in &same_ends[later..] {
                let Some(mf) = mids[f] else { continue };
                if self.edges[f].alive && (dist(me, mf) <= 100.0 * self.tol || self.run_along(e, f))
                {
                    // A coincident stored curve keeps its identity. Of
                    // other overlapping curves prefer the spline (a
                    // projected edge), of two lines turned apart the one
                    // that goes on past the piece (`goes_on_as`), and then
                    // the lower curve id.
                    let (ue, uf) = (
                        &self.curves[self.edges[e].curve].uid,
                        &self.curves[self.edges[f].curve].uid,
                    );
                    let spline = |x: usize| matches!(self.curve(x), Curve2::Nurbs(_));
                    let drop_e = if ue.is_face_edge() != uf.is_face_edge() {
                        ue.is_face_edge()
                    } else if spline(e) != spline(f) {
                        spline(f)
                    } else if self.goes_on_as(e, f) {
                        true
                    } else if self.goes_on_as(f, e) {
                        false
                    } else {
                        uf < ue
                    };
                    let sketch_boundary =
                        self.edges[e].sketch_boundary || self.edges[f].sketch_boundary;
                    let face_boundary = self.edges[e].face_boundary || self.edges[f].face_boundary;
                    self.edges[e].sketch_boundary = sketch_boundary;
                    self.edges[f].sketch_boundary = sketch_boundary;
                    self.edges[e].face_boundary = face_boundary;
                    self.edges[f].face_boundary = face_boundary;
                    if drop_e {
                        self.replace(e, f);
                        self.edges[e].alive = false;
                        break;
                    }
                    self.replace(f, e);
                    self.edges[f].alive = false;
                }
            }
        }
        // Closed curves that are loops by themselves and lie on each other
        // (a circle drawn twice; imported sketches have them): nothing cuts
        // them, so the check above does not see them, and each would
        // bound a face of its own and be a hole of the face around them,
        // twice in one place (mitcad#93).
        let whole: Vec<usize> = (0..self.edges.len())
            .filter(|&e| self.edges[e].alive && self.edges[e].v0.is_none())
            .collect();
        for (k, &e) in whole.iter().enumerate() {
            for &f in &whole[k + 1..] {
                if !self.edges[e].alive {
                    break;
                }
                if !self.edges[f].alive || !self.on_each_other(e, f) {
                    continue;
                }
                let (ue, uf) = (
                    &self.curves[self.edges[e].curve].uid,
                    &self.curves[self.edges[f].curve].uid,
                );
                let drop_e = (ue.is_face_edge() && !uf.is_face_edge())
                    || (uf.is_face_edge() == ue.is_face_edge() && uf < ue);
                let sketch_boundary =
                    self.edges[e].sketch_boundary || self.edges[f].sketch_boundary;
                let face_boundary = self.edges[e].face_boundary || self.edges[f].face_boundary;
                self.edges[e].sketch_boundary = sketch_boundary;
                self.edges[f].sketch_boundary = sketch_boundary;
                self.edges[e].face_boundary = face_boundary;
                self.edges[f].face_boundary = face_boundary;
                if drop_e {
                    self.replace(e, f);
                    self.edges[e].alive = false;
                } else {
                    self.replace(f, e);
                    self.edges[f].alive = false;
                }
            }
        }
        self.drop_face_pieces_along_sketch();
    }

    /// Pieces of a supporting face's edges that together run along a
    /// sketch piece from one of its ends to the other, within a micron
    /// (mitcad#1159): the sketch's projection of those very edges, whose
    /// spline deviates that much from them. A corner where two such edges
    /// meet lies off the sketch curve, so nothing cuts the curve there and
    /// the pieces are not repeats of it; kept, they bound a sliver between
    /// the two curves (of no area, or sampled inside out) that makes no
    /// profile. The sketch piece stands for them as the face's boundary.
    fn drop_face_pieces_along_sketch(&mut self) {
        let face = |a: &Self, e: usize| a.curves[a.edges[e].curve].uid.is_face_edge();
        let pieces: Vec<usize> = (0..self.edges.len())
            .filter(|&e| self.edges[e].alive && self.edges[e].v0.is_some())
            .collect();
        if !pieces.iter().any(|&e| face(self, e)) {
            return;
        }
        let reach = 1000.0 * self.tol;
        let near = |a: (P2, P2), b: (P2, P2)| {
            (0..2).all(|k| a.0[k] <= b.1[k] + reach && b.0[k] <= a.1[k] + reach)
        };
        for &f in &pieces {
            if face(self, f) || !self.edges[f].alive {
                continue;
            }
            let (Some(start), Some(end)) = (self.edges[f].v0, self.edges[f].v1) else {
                continue;
            };
            let along: Vec<usize> = pieces
                .iter()
                .copied()
                .filter(|&e| {
                    self.edges[e].alive
                        && face(self, e)
                        && near(
                            self.bounds[self.edges[e].curve],
                            self.bounds[self.edges[f].curve],
                        )
                        && self.lies_along(e, f)
                })
                .collect();
            // A chain of them from the sketch piece's start to its end, each
            // end of the chain at the piece's or within a micron of it (where
            // the face's edge crosses another sketch curve beside the
            // corner).
            let close = |a: usize, b: usize| dist(self.vertices[a], self.vertices[b]) <= reach;
            let other = |e: usize, v: usize| {
                let edge = &self.edges[e];
                if edge.v0 == Some(v) { edge.v1 } else { edge.v0 }.expect("a piece")
            };
            let mut chain = Vec::new();
            let mut at = start;
            if let Some(&first) = along.iter().find(|&&e| {
                [self.edges[e].v0, self.edges[e].v1]
                    .into_iter()
                    .flatten()
                    .any(|v| close(v, start))
            }) {
                let v0 = self.edges[first].v0.expect("a piece");
                let v = if close(v0, start) {
                    v0
                } else {
                    self.edges[first].v1.expect("a piece")
                };
                chain.push(first);
                at = other(first, v);
                while !close(at, end) {
                    let Some(&next) = along.iter().find(|&&e| {
                        !chain.contains(&e)
                            && (self.edges[e].v0 == Some(at) || self.edges[e].v1 == Some(at))
                    }) else {
                        break;
                    };
                    chain.push(next);
                    at = other(next, at);
                }
            }
            if chain.is_empty() || !close(at, end) {
                continue;
            }
            for e in chain {
                self.replace(e, f);
                self.edges[e].alive = false;
            }
            self.edges[f].face_boundary = true;
        }
    }

    /// Notes that the piece `dropped` is left out for `kept` when it is a
    /// piece of a supporting face's edge and `kept` one of a stored curve.
    fn replace(&mut self, dropped: usize, kept: usize) {
        let (from, to) = (self.edges[dropped].curve, self.edges[kept].curve);
        if self.curves[from].uid.is_face_edge() && !self.curves[to].uid.is_face_edge() {
            self.replaced.push((from, to));
        }
    }

    /// The supporting face's edges that only a stored curve on them stands
    /// for now, each with that curve: every piece of the edge was left out
    /// for pieces of the one curve (a projection of the edge, or its
    /// projection converted to sketch geometry), and none is left.
    fn aliases(&self) -> Vec<(CurveId, CurveId)> {
        let mut by_edge: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for &(from, to) in &self.replaced {
            by_edge.entry(from).or_default().insert(to);
        }
        by_edge
            .into_iter()
            .filter(|(from, to)| {
                to.len() == 1 && !self.edges.iter().any(|e| e.alive && e.curve == *from)
            })
            .filter_map(|(from, to)| {
                let to = *to.iter().next()?;
                Some((self.curves[from].uid.clone(), self.curves[to].uid.clone()))
            })
            .collect()
    }

    /// Whether the piece `e` is a whole line that lies on a piece of a longer
    /// line `f` turned from it (mitcad#6087): continued over the longer
    /// line's length, the short one leaves it by more than [`RESOLUTION`].
    /// The piece is then the longer line's, which goes on past it. A line
    /// 0.0002 mm long, left over between a line's end and the circle it was
    /// to reach, lay on the start of a line of 7 mm turned 1.3e-4 rad from
    /// it: with the piece named after the short line, a side built on it had
    /// the short line's direction, which was the line's it continues, and the
    /// two sides were one face where the longer line's own side is a face
    /// apart. Lines meant to coincide (turned by their positions' rounding
    /// alone) stay with the lower curve id.
    fn goes_on_as(&self, e: usize, f: usize) -> bool {
        let (Curve2::Line { a, b }, Curve2::Line { a: c, b: d }) = (self.curve(e), self.curve(f))
        else {
            return false;
        };
        let whole = |x: usize, start: P2, end: P2| {
            let reach = 10.0 * self.tol;
            dist(self.eval(x, self.edges[x].t0)[0], start) <= reach
                && dist(self.eval(x, self.edges[x].t1)[0], end) <= reach
        };
        if !whole(e, *a, *b) || whole(f, *c, *d) {
            return false;
        }
        let (short, long) = (sub(*b, *a), sub(*d, *c));
        let length = norm(short);
        length > 0.0 && cross(short, long).abs() / length > RESOLUTION
    }

    /// Whether two pieces with the same ends run along each other: points
    /// along the one lie within a micron (1000 tolerances: a spline that
    /// stands for an edge deviates that much from it) of the other, on its own
    /// stretch (a spline that follows a circle has other parameters at the
    /// same place, so their middles differ), and the other way round.
    fn run_along(&self, e: usize, f: usize) -> bool {
        self.lies_along(e, f) && self.lies_along(f, e)
    }

    /// Whether the points along the piece `e` lie on the stretch of the piece
    /// `f` of its curve.
    fn lies_along(&self, e: usize, f: usize) -> bool {
        let reach = 1000.0 * self.tol;
        let target = self.curve(f);
        let (lo, hi) = target.domain();
        let span = hi - lo;
        let (f0, f1) = (self.edges[f].t0, self.edges[f].t1);
        let extent = f1 - f0;
        let slack = 0.05 * extent;
        let (e0, e1) = (self.edges[e].t0, self.edges[e].t1);
        (1..8).all(|k| {
            let p = self.eval(e, e0 + (e1 - e0) * f64::from(k) / 8.0)[0];
            let (s, d) = target.closest(p);
            let mut off = s - f0;
            if target.is_closed() {
                off = off.rem_euclid(span);
                if off > span - slack {
                    off -= span;
                }
            }
            d <= reach && off >= -slack && off <= extent + slack
        })
    }

    /// Whether the whole curves of two edges lie on each other within the
    /// tolerance of overlapping pieces.
    fn on_each_other(&self, e: usize, f: usize) -> bool {
        let reach = 100.0 * self.tol;
        let (a, b) = (
            self.bounds[self.edges[e].curve],
            self.bounds[self.edges[f].curve],
        );
        if (0..2).any(|k| (a.0[k] - b.0[k]).abs() > reach || (a.1[k] - b.1[k]).abs() > reach) {
            return false;
        }
        let on = |from: usize, to: usize| {
            let target = self.curve(to);
            self.samples(from)
                .into_iter()
                .all(|p| target.closest(p).1 <= reach)
        };
        on(e, f) && on(f, e)
    }

    fn degrees(&self) -> Vec<usize> {
        let mut degree = vec![0; self.vertices.len()];
        for edge in self.edges.iter().filter(|e| e.alive) {
            for v in [edge.v0, edge.v1].into_iter().flatten() {
                degree[v] += 1;
            }
        }
        degree
    }

    /// The vertices that one live piece ends at and nothing else meets
    /// (mitcad#5753), found before [`Arrangement::drop_dangling`] drops any:
    /// the curves' own ends that no other curve or piece reaches within the
    /// arrangement's tolerances, so the same joins as the profiles. Only the
    /// ends of the sketch's own curves (not a glyph's contour, not a face's
    /// edge), in the order of the pieces.
    fn open_ends(&self) -> Vec<OpenEnd> {
        let degree = self.degrees();
        let mut ends = Vec::new();
        for edge in self.edges.iter().filter(|e| e.alive) {
            let uid = &self.curves[edge.curve].uid;
            if uid.entity().is_none() {
                continue;
            }
            for v in [edge.v0, edge.v1].into_iter().flatten() {
                if degree[v] == 1 {
                    ends.push(OpenEnd {
                        curve: uid.clone(),
                        point: self.vertices[v],
                    });
                }
            }
        }
        ends
    }

    /// The vertices where an end of one of the sketch's own curves meets
    /// something (mitcad#7657): every end that [`Arrangement::open_ends`]
    /// does not list, with all the curves there. Found before any piece is
    /// dropped, while the pieces lie curve by curve and along each curve; a
    /// piece left out for another's that it repeats still tells that its
    /// curve is there. In the order of the vertices.
    fn end_joins(&self) -> Vec<EndJoin> {
        let degree = self.degrees();
        let mut curves_at: Vec<Vec<usize>> = vec![Vec::new(); self.vertices.len()];
        let mut ends_at: Vec<Vec<CurveEnd>> = vec![Vec::new(); self.vertices.len()];
        for pieces in self.edges.chunk_by(|a, b| a.curve == b.curve) {
            let (Some(first), Some(last)) = (pieces.first(), pieces.last()) else {
                continue;
            };
            let curve = first.curve;
            for v in pieces.iter().flat_map(|e| [e.v0, e.v1]).flatten() {
                if curves_at[v].last() != Some(&curve) {
                    curves_at[v].push(curve);
                }
            }
            let own = &self.curves[curve];
            let Some(uid) = own.uid.entity().filter(|_| !own.curve.is_closed()) else {
                continue;
            };
            for (v, start) in [(first.v0, true), (last.v1, false)] {
                if let Some(v) = v {
                    ends_at[v].push(CurveEnd { curve: uid, start });
                }
            }
        }
        ends_at
            .into_iter()
            .enumerate()
            .filter(|(v, ends)| !ends.is_empty() && degree[*v] > 1)
            .map(|(v, ends)| {
                let mut curves: Vec<CurveId> = curves_at[v]
                    .iter()
                    .map(|&c| self.curves[c].uid.clone())
                    .collect();
                curves.sort();
                EndJoin {
                    point: self.vertices[v],
                    curves,
                    ends,
                }
            })
            .collect()
    }

    /// Removes pieces with a free end, repeatedly.
    ///
    /// From the free ends inwards, each piece once (mitcad#4885): a pass
    /// over every piece for each piece an open chain loses made an open
    /// polyline of thousands of segments take thousands of passes. What
    /// is left is the same: the pieces whose ends all meet another piece.
    fn drop_dangling(&mut self) {
        let mut degree = self.degrees();
        let mut at: Vec<Vec<usize>> = vec![Vec::new(); self.vertices.len()];
        for (e, edge) in self.edges.iter().enumerate() {
            if edge.alive {
                for v in [edge.v0, edge.v1].into_iter().flatten() {
                    at[v].push(e);
                }
            }
        }
        let mut free: Vec<usize> = (0..self.vertices.len())
            .filter(|&v| degree[v] < 2 && !at[v].is_empty())
            .collect();
        while let Some(v) = free.pop() {
            for &e in &at[v] {
                let edge = &mut self.edges[e];
                if !edge.alive {
                    continue;
                }
                edge.alive = false;
                for w in [edge.v0, edge.v1].into_iter().flatten() {
                    degree[w] -= 1;
                    if degree[w] == 1 {
                        free.push(w);
                    }
                }
            }
        }
    }

    /// Joins the pieces of a curve that meet only each other at a vertex.
    fn join_pieces(&mut self) {
        // The edges that end at each vertex or did (in order): the live ones
        // that still end there are picked from these instead of from every
        // edge (mitcad#889: a sketch of 5 000 pieces looked through all of
        // them at each vertex).
        let mut touching: Vec<Vec<usize>> = vec![Vec::new(); self.vertices.len()];
        for (e, edge) in self.edges.iter().enumerate() {
            for v in [edge.v0, edge.v1].into_iter().flatten() {
                if touching[v].last() != Some(&e) {
                    touching[v].push(e);
                }
            }
        }
        loop {
            let degree = self.degrees();
            let mut joined = false;
            for (v, d) in degree.iter().enumerate() {
                if *d != 2 {
                    continue;
                }
                let at: Vec<usize> = touching[v]
                    .iter()
                    .copied()
                    .filter(|&e| {
                        let edge = &self.edges[e];
                        edge.alive && (edge.v0 == Some(v) || edge.v1 == Some(v))
                    })
                    .collect();
                match at.as_slice() {
                    [e] => {
                        // A closed curve's single piece around to itself.
                        let edge = &mut self.edges[*e];
                        if edge.v0 == Some(v) && edge.v1 == Some(v) {
                            edge.v0 = None;
                            edge.v1 = None;
                            joined = true;
                        }
                    }
                    [a, b] => {
                        let (a, b) = (*a, *b);
                        if self.edges[a].curve != self.edges[b].curve
                            || self.edges[a].sketch_boundary != self.edges[b].sketch_boundary
                            || self.edges[a].face_boundary != self.edges[b].face_boundary
                        {
                            continue;
                        }
                        let (first, second) = if self.edges[a].v1 == Some(v)
                            && self.edges[b].v0 == Some(v)
                            && self.continues(a, b)
                        {
                            (a, b)
                        } else if self.edges[b].v1 == Some(v)
                            && self.edges[a].v0 == Some(v)
                            && self.continues(b, a)
                        {
                            (b, a)
                        } else {
                            continue;
                        };
                        let period = {
                            let (lo, hi) = self.curve(first).domain();
                            hi - lo
                        };
                        let mut t1 = self.edges[second].t1;
                        while t1 <= self.edges[first].t1 - 1e-12 {
                            t1 += period;
                        }
                        let v1 = self.edges[second].v1;
                        self.edges[first].t1 = t1;
                        self.edges[first].v1 = v1;
                        self.edges[second].alive = false;
                        if let Some(end) = v1
                            && let Err(k) = touching[end].binary_search(&first)
                        {
                            touching[end].insert(k, first);
                        }
                        joined = true;
                    }
                    _ => {}
                }
                // On to the next vertex (mitcad#4885: the scan started
                // again from the first vertex after each join). A join
                // changes the count of pieces at no other vertex, nor
                // whether two pieces there join, so the joins are the same.
            }
            if !joined {
                break;
            }
        }
    }

    /// Whether piece `b` starts where piece `a` ends on their curve.
    fn continues(&self, a: usize, b: usize) -> bool {
        let curve = self.curve(a);
        let (lo, hi) = curve.domain();
        let gap = self.edges[a].t1 - self.edges[b].t0;
        let eps = 1e-9 * (hi - lo).max(1.0);
        if curve.is_closed() {
            let period = hi - lo;
            (gap - (gap / period).round() * period).abs() <= eps
        } else {
            gap.abs() <= eps
        }
    }

    /// Half-edge `h`: edge `h / 2`, forward when even.
    fn origin(&self, h: usize) -> usize {
        let edge = &self.edges[h / 2];
        if h.is_multiple_of(2) {
            edge.v0
        } else {
            edge.v1
        }
        .expect("a vertex")
    }

    /// The point and derivatives of an edge's curve at the edge's end `t`,
    /// from which it runs forwards (`sign` 1) or backwards (-1).
    ///
    /// At a knot of a spline the derivatives are those of the edge's own
    /// side: a composite curve's pieces meet at corners there (a QR code's
    /// contours touching at a corner, mitcad#473). They are taken at the
    /// knot itself (mitcad#7298): a billionth of the domain along the
    /// spline the direction has turned by the curvature times the speed,
    /// more than the 1e-9 rad within which [`Arrangement::sorted_around`]
    /// takes two directions as equal when the spline bends much for the
    /// length of its first control segment, so that two curves tangent to
    /// each other there were sorted the wrong way round.
    fn eval_leaving(&self, e: usize, t: f64, sign: f64) -> [P2; 3] {
        let Curve2::Nurbs(n) = self.curve(e) else {
            return self.eval(e, t);
        };
        let (lo, hi) = n.domain();
        let eps = 1e-12 * (hi - lo).max(1.0);
        let wrapped = if t > hi { lo + (t - hi) } else { t };
        let Some(&knot) = n.knots.iter().find(|k| (**k - wrapped).abs() <= eps) else {
            return self.eval(e, t);
        };
        // (Across a closed spline's seam from the other end of the domain.)
        let at = if sign > 0.0 {
            n.eval(if knot >= hi { lo } else { knot })
        } else {
            n.eval_before(if knot <= lo { hi } else { knot })
        };
        let (min, max) = self.bounds[self.edges[e].curve];
        if norm(at[1]) * (hi - lo) > 1e-9 * dist(min, max) {
            at
        } else {
            // No direction at the knot itself (control points in one
            // place): that of the curve a little way on.
            self.eval(e, t + sign * 1e-9 * (hi - lo))
        }
    }

    /// Direction and signed curvature leaving the origin.
    fn leaving(&self, h: usize) -> (P2, f64) {
        let edge = &self.edges[h / 2];
        let (t, sign) = if h.is_multiple_of(2) {
            (edge.t0, 1.0)
        } else {
            (edge.t1, -1.0)
        };
        let [_, d1, d2] = self.eval_leaving(h / 2, t, sign);
        let d1 = scale(d1, sign);
        let speed = norm(d1);
        let curvature = if speed > 0.0 {
            cross(d1, d2) / (speed * speed * speed)
        } else {
            0.0
        };
        (d1, curvature)
    }

    /// The next half-edge of each half-edge around its face (face on the
    /// left), for the live edges with vertices.
    fn next_links(&self) -> Vec<Option<usize>> {
        let sorted_at = self.sorted_around();
        let mut position = vec![usize::MAX; 2 * self.edges.len()];
        for list in sorted_at.values() {
            for (i, &h) in list.iter().enumerate() {
                position[h] = i;
            }
        }
        let mut next = vec![None; 2 * self.edges.len()];
        for (e, edge) in self.edges.iter().enumerate() {
            if !edge.alive || edge.v0.is_none() {
                continue;
            }
            for h in [2 * e, 2 * e + 1] {
                let twin = h ^ 1;
                let list = &sorted_at[&self.origin(twin)];
                let i = position[twin];
                next[h] = Some(list[(i + list.len() - 1) % list.len()]);
            }
        }
        next
    }

    /// The half-edges leaving each vertex of the live edges, sorted
    /// counter-clockwise by direction: the face on the left of the one at
    /// position `i` lies between it and the one at `i + 1`.
    fn sorted_around(&self) -> BTreeMap<usize, Vec<usize>> {
        let mut out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (e, edge) in self.edges.iter().enumerate() {
            if edge.alive && edge.v0.is_some() {
                out.entry(self.origin(2 * e)).or_default().push(2 * e);
                out.entry(self.origin(2 * e + 1))
                    .or_default()
                    .push(2 * e + 1);
            }
        }
        let mut sorted_at: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (v, list) in out {
            let mut keyed: Vec<(f64, f64, usize)> = list
                .iter()
                .map(|&h| {
                    let (d, k) = self.leaving(h);
                    (d[1].atan2(d[0]), k, h)
                })
                .collect();
            // Cut the circle of directions in its widest gap, so that no
            // group of equal directions straddles the cut.
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            let n = keyed.len();
            let mut widest = (0.0, 0);
            for i in 0..n {
                let next = if i + 1 < n {
                    keyed[i + 1].0
                } else {
                    keyed[0].0 + TAU
                };
                if next - keyed[i].0 > widest.0 {
                    widest = (next - keyed[i].0, i);
                }
            }
            let cut = keyed[widest.1].0 + widest.0 / 2.0;
            for item in &mut keyed {
                item.0 = (item.0 - cut).rem_euclid(TAU);
            }
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            // Equal directions (touching curves) order by curvature, and so
            // do directions so near that the curves cross back within the
            // vertex (`crosses_back`).
            let mut groups: Vec<f64> = Vec::with_capacity(n);
            for i in 0..n {
                let same = i > 0
                    && ((keyed[i].0 - keyed[i - 1].0).abs() <= 1e-9
                        || self.crosses_back(keyed[i - 1], keyed[i]));
                groups.push(if same { groups[i - 1] } else { keyed[i].0 });
            }
            let mut order: Vec<usize> = (0..n).collect();
            order.sort_by(|&a, &b| {
                groups[a]
                    .total_cmp(&groups[b])
                    .then(keyed[a].1.total_cmp(&keyed[b].1))
                    .then(keyed[a].2.cmp(&keyed[b].2))
            });
            let list: Vec<usize> = order.iter().map(|&i| keyed[i].2).collect();
            sorted_at.insert(v, list);
        }
        sorted_at
    }

    /// Whether the half-edge `a` lies left of its neighbour `b` a little way
    /// from their vertex although `b` leaves it further left (each its
    /// angle about the vertex, its curvature and the half-edge;
    /// mitcad#7298): their directions differ by a hair (a tangent join
    /// solved or stored with that error), and `a` bends towards `b` and
    /// crosses it `2 δ / Δk` away, `δ` the angle and `Δk` the difference in
    /// curvature. Between, the curves are at most `δ² / 2Δk` apart; within
    /// the tolerance the intersections take that stretch as the one point
    /// where the curves touch, so the pieces have no vertex at the crossing
    /// and run on in the order they have beyond it, that of their
    /// curvatures. Looked at twice as far as the crossing, on the pieces
    /// themselves.
    fn crosses_back(&self, a: (f64, f64, usize), b: (f64, f64, usize)) -> bool {
        let (angle, bend) = (b.0 - a.0, a.1 - b.1);
        // (A NaN curvature, of a piece with no direction, is no crossing.)
        let near = bend > 0.0 && angle * angle <= 2.0 * self.tol * bend;
        if !near {
            return false;
        }
        let reach = 4.0 * angle / bend;
        // The parameter that far along a half-edge, None beyond its end.
        let along = |h: usize| {
            let edge = &self.edges[h / 2];
            let (t, sign) = if h.is_multiple_of(2) {
                (edge.t0, 1.0)
            } else {
                (edge.t1, -1.0)
            };
            let step = reach / norm(self.eval_leaving(h / 2, t, sign)[1]);
            (step <= edge.t1 - edge.t0).then_some((t + sign * step, sign))
        };
        let (Some((ta, sign)), Some((tb, _))) = (along(a.2), along(b.2)) else {
            return false;
        };
        let p = self.eval(b.2 / 2, tb)[0];
        let curve = self.curve(a.2 / 2);
        let (lo, hi) = curve.domain();
        let hint = if ta > hi { lo + (ta - hi) } else { ta };
        let [q, d, _] = curve.eval(curve.closest_near(p, hint).0);
        sign * cross(d, sub(p, q)) < 0.0
    }

    /// The points where two of the sketch's own curves cross through each
    /// other (mitcad#2194): at a vertex both pass through, their pieces
    /// alternating around it, and one of the areas about the vertex is
    /// outside every region or inside a hole of one (`side`, the region on
    /// the left of each half-edge). Two overlapping circles cross so; a
    /// line that ends on another curve, curves that touch, and two lines
    /// that cross inside an area (a cross in a rectangle, which only
    /// divides it) do not. The supporting face's edges are not the
    /// sketch's own curves.
    fn crossings(&self, side: &[Option<LayoutSide>]) -> Vec<P2> {
        let mut found = Vec::new();
        for (v, list) in self.sorted_around() {
            if list.len() < 4 {
                continue;
            }
            // The positions of each own curve's pieces about the vertex.
            let mut at: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for (i, &h) in list.iter().enumerate() {
                let edge = &self.edges[h / 2];
                if edge.sketch_boundary {
                    at.entry(edge.curve).or_default().push(i);
                }
            }
            let through: Vec<&Vec<usize>> = at.values().filter(|p| p.len() >= 2).collect();
            let alternate = through.iter().enumerate().any(|(k, a)| {
                through[k + 1..].iter().any(|b| {
                    let between = |p: usize| a[0] < p && p < a[1];
                    between(b[0]) != between(b[1])
                })
            });
            let open = list.iter().any(|&h| side[h].is_none_or(|s| !s.outer));
            if alternate && open {
                found.push(self.vertices[v]);
            }
        }
        found
    }

    fn cycles(&self) -> Vec<Vec<usize>> {
        let next = self.next_links();
        let mut seen = vec![false; next.len()];
        let mut cycles = Vec::new();
        for start in 0..next.len() {
            if seen[start] || next[start].is_none() {
                continue;
            }
            let mut cycle = Vec::new();
            let mut h = start;
            while !seen[h] {
                seen[h] = true;
                cycle.push(h);
                h = next[h].expect("linked");
            }
            cycles.push(cycle);
        }
        cycles
    }

    /// The part of the arrangement each vertex is in (vertices joined by
    /// live edges), named by its lowest vertex.
    fn parts(&self) -> Vec<usize> {
        fn find(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        let mut parent: Vec<usize> = (0..self.vertices.len()).collect();
        for edge in self.edges.iter().filter(|e| e.alive) {
            if let (Some(a), Some(b)) = (edge.v0, edge.v1) {
                let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                if ra != rb {
                    parent[ra.max(rb)] = ra.min(rb);
                }
            }
        }
        (0..parent.len()).map(|v| find(&mut parent, v)).collect()
    }

    /// Where loops are lost although nothing is open (mitcad#7298): `cycles`
    /// are the live edges' ([`Arrangement::cycles`]). Curves in a plane have
    /// `V - E + F = 2` in each connected part (Euler); a part with fewer
    /// faces has the pieces about some vertex in an order no drawing has,
    /// and the faces that run together there bound no region. The order
    /// goes wrong where pieces leave a vertex in nearly the same direction,
    /// so those vertices of the part are given; when it has none, every
    /// vertex where more than two pieces meet. Each with the sketch's own
    /// curves that meet so.
    fn loop_breaks(&self, cycles: &[Vec<usize>]) -> Vec<(usize, LoopBreak)> {
        /// The angle (radians) between nearly the same directions.
        const NEAR: f64 = 1e-3;
        /// Vertices with the curves that meet there.
        type Joins = Vec<(usize, Vec<CurveId>)>;

        let part = self.parts();
        // Vertices and faces less edges of each part.
        let mut euler: BTreeMap<usize, i64> = BTreeMap::new();
        for (v, _) in self.degrees().iter().enumerate().filter(|(_, d)| **d > 0) {
            *euler.entry(part[v]).or_default() += 1;
        }
        for v in self.edges.iter().filter(|e| e.alive).filter_map(|e| e.v0) {
            *euler.entry(part[v]).or_default() -= 1;
        }
        for cycle in cycles {
            *euler.entry(part[self.origin(cycle[0])]).or_default() += 1;
        }
        if euler.values().all(|n| *n == 2) {
            return Vec::new();
        }
        let own = |halves: &[usize]| -> Vec<CurveId> {
            let mut curves: Vec<CurveId> = halves
                .iter()
                .map(|h| &self.curves[self.edges[h / 2].curve].uid)
                .filter(|uid| uid.entity().is_some())
                .cloned()
                .collect();
            curves.sort_unstable();
            curves.dedup();
            curves
        };
        // The nearly tangent joins and the other joins of each lost part.
        let mut joins: BTreeMap<usize, [Joins; 2]> = BTreeMap::new();
        for (v, list) in self.sorted_around() {
            if euler[&part[v]] == 2 || list.len() < 3 {
                continue;
            }
            let leaving: Vec<P2> = list.iter().map(|&h| self.leaving(h).0).collect();
            let mut near: Vec<usize> = Vec::new();
            for i in 0..list.len() {
                let k = (i + 1) % list.len();
                let (a, b) = (leaving[i], leaving[k]);
                if cross(a, b).atan2(dot(a, b)).abs() <= NEAR {
                    near.extend([list[i], list[k]]);
                }
            }
            let found = joins.entry(part[v]).or_default();
            if near.is_empty() {
                found[1].push((v, own(&list)));
            } else {
                found[0].push((v, own(&near)));
            }
        }
        joins
            .into_values()
            .flat_map(|[near, other]| if near.is_empty() { other } else { near })
            .filter(|(_, curves)| !curves.is_empty())
            .map(|(v, curves)| {
                let point = self.vertices[v];
                (v, LoopBreak { curves, point })
            })
            .collect()
    }

    /// Drops dangling pieces and bridges until none are left, then joins
    /// pieces. Returns where loops were lost on the way
    /// ([`Arrangement::loop_breaks`]).
    fn clean(&mut self) -> Vec<LoopBreak> {
        let mut breaks: BTreeMap<usize, LoopBreak> = BTreeMap::new();
        loop {
            self.drop_dangling();
            // A piece with both its half-edges in one cycle (each half-edge's
            // cycle noted, mitcad#4885: looking for the twin along the cycle
            // took the square of its length, 10^8 steps for a contour of
            // 10 000 segments).
            let mut bridges = Vec::new();
            let mut cycle_of = vec![usize::MAX; 2 * self.edges.len()];
            let cycles = self.cycles();
            for (v, found) in self.loop_breaks(&cycles) {
                breaks.entry(v).or_insert(found);
            }
            for (k, cycle) in cycles.iter().enumerate() {
                for &h in cycle {
                    cycle_of[h] = k;
                }
                for &h in cycle {
                    if h.is_multiple_of(2) && cycle_of[h + 1] == k {
                        bridges.push(h / 2);
                    }
                }
            }
            if bridges.is_empty() {
                break;
            }
            for e in bridges {
                self.edges[e].alive = false;
            }
        }
        self.join_pieces();
        breaks.into_values().collect()
    }

    /// The key of every live edge.
    fn keys(&self) -> Vec<Option<SegmentKey>> {
        let mut curves_at: Vec<Vec<CurveId>> = vec![Vec::new(); self.vertices.len()];
        for edge in self.edges.iter().filter(|e| e.alive) {
            for v in [edge.v0, edge.v1].into_iter().flatten() {
                curves_at[v].push(self.curves[edge.curve].uid.clone());
            }
        }
        let others = |v: usize, own: &CurveId| -> Vec<CurveId> {
            let mut list: Vec<CurveId> =
                curves_at[v].iter().filter(|c| *c != own).cloned().collect();
            list.sort_unstable();
            list.dedup();
            list
        };
        let mut keys: Vec<Option<SegmentKey>> = vec![None; self.edges.len()];
        for (e, edge) in self.edges.iter().enumerate() {
            if !edge.alive {
                continue;
            }
            let uid = &self.curves[edge.curve].uid;
            keys[e] = Some(match (edge.v0, edge.v1) {
                (Some(v0), Some(v1)) => {
                    SegmentKey::with_ends(uid.clone(), others(v0, uid), others(v1, uid))
                }
                _ => SegmentKey::closed(uid.clone()),
            });
        }
        // Repeats of a curve between the same curves: numbered along it.
        let mut groups: BTreeMap<SegmentKey, Vec<usize>> = BTreeMap::new();
        for (e, key) in keys.iter().enumerate() {
            if let Some(key) = key {
                groups.entry(key.clone()).or_default().push(e);
            }
        }
        for (_, mut members) in groups {
            if members.len() < 2 {
                continue;
            }
            members.sort_by(|a, b| self.edges[*a].t0.total_cmp(&self.edges[*b].t0));
            for (k, e) in members.into_iter().enumerate() {
                if let Some(key) = &mut keys[e] {
                    key.occurrence = Some(k as u32);
                }
            }
        }
        keys
    }

    /// Whether the point `probe` is inside the loop of half-edges (mitcad#364),
    /// decided on the loop's curves and not on its display samples: where the
    /// probe lies within the chord error of a sample segment, that segment
    /// is split (by halving its parameter range) until the chord no longer
    /// reaches the probe, so a loop near a curved boundary is on the side
    /// it really is.
    fn contains(&self, halves: &[usize], probe: P2) -> bool {
        /// How often a segment near the probe is halved: the chord error
        /// falls with the square of the length.
        const DEPTH: u32 = 24;

        fn refine(
            arrangement: &Arrangement<'_>,
            e: usize,
            from: (f64, P2),
            to: (f64, P2),
            probe: P2,
            depth: u32,
            out: &mut Vec<P2>,
        ) {
            let (ta, pa) = from;
            let (tb, pb) = to;
            let tm = (ta + tb) / 2.0;
            let pm = arrangement.eval(e, tm)[0];
            // The chord's error at the middle, doubled: the most the curve
            // lies from the chord between them.
            let slack = 2.0 * dist(pm, scale(add(pa, pb), 0.5));
            out.push(pa);
            if depth == 0 || segment_distance(pa, pb, probe) > slack {
                return;
            }
            out.pop();
            refine(arrangement, e, from, (tm, pm), probe, depth - 1, out);
            refine(arrangement, e, (tm, pm), to, probe, depth - 1, out);
        }

        let mut points = Vec::new();
        for &h in halves {
            let e = h / 2;
            let edge = &self.edges[e];
            let params = self.curve(e).sample_params(edge.t0, edge.t1);
            let at: Vec<(f64, P2)> = params.iter().map(|&t| (t, self.eval(e, t)[0])).collect();
            let mut forward = Vec::new();
            for w in at.windows(2) {
                refine(self, e, w[0], w[1], probe, DEPTH, &mut forward);
            }
            forward.push(at[at.len() - 1].1);
            if h % 2 == 1 {
                forward.reverse();
            }
            forward.pop();
            points.extend(forward);
        }
        polygon_contains(&points, probe)
    }

    /// The loop's points, sampled in its direction.
    fn outline(&self, halves: &[usize]) -> Vec<P2> {
        let mut points = Vec::new();
        for &h in halves {
            let mut samples = self.samples(h / 2);
            if h % 2 == 1 {
                samples.reverse();
            }
            samples.pop();
            points.extend(samples);
        }
        points
    }

    /// The area and first moments (∫x dA, ∫y dA) a loop of half-edges
    /// encloses, from Green's theorem: ∮ x dy, ∮ x²/2 dy and ∮ -y²/2 dx,
    /// with five-point Gauss quadrature between the sample parameters.
    fn moments(&self, halves: &[usize]) -> [f64; 3] {
        const GAUSS: [(f64, f64); 5] = [
            (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
            (-0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
            (0.0, 0.568_888_888_888_888_9),
            (0.538_469_310_105_683_1, 0.478_628_670_499_366_5),
            (0.906_179_845_938_664, 0.236_926_885_056_189_1),
        ];
        let mut m = [0.0; 3];
        for &h in halves {
            let e = h / 2;
            let edge = &self.edges[e];
            let sign = if h.is_multiple_of(2) { 1.0 } else { -1.0 };
            let params = self.curve(e).sample_params(edge.t0, edge.t1);
            for w in params.windows(2) {
                let (mid, half) = ((w[0] + w[1]) / 2.0, (w[1] - w[0]) / 2.0);
                for (x, weight) in GAUSS {
                    let [p, d, _] = self.eval(e, mid + half * x);
                    let f = sign * weight * half;
                    m[0] += f * p[0] * d[1];
                    m[1] += f * 0.5 * p[0] * p[0] * d[1];
                    m[2] -= f * 0.5 * p[1] * p[1] * d[0];
                }
            }
        }
        m
    }

    /// Splits a cycle that passes a vertex more than once into loops.
    fn split_cycle(&self, cycle: &[usize]) -> Vec<Vec<usize>> {
        let mut loops = Vec::new();
        let mut stack: Vec<usize> = Vec::new();
        // Where in the stack each vertex is first the start of a half-edge
        // (mitcad#4885: searching the stack for it took the square of the
        // cycle's length).
        let mut starts: HashMap<usize, usize> = HashMap::new();
        for &h in cycle {
            starts.entry(self.origin(h)).or_insert(stack.len());
            stack.push(h);
            // The loop closes when this half-edge ends where an earlier one
            // in the stack started.
            let end = self.origin(h ^ 1);
            if let Some(&i) = starts.get(&end) {
                let closed = stack.split_off(i);
                for (k, &s) in closed.iter().enumerate() {
                    let v = self.origin(s);
                    if starts.get(&v) == Some(&(i + k)) {
                        starts.remove(&v);
                    }
                }
                loops.push(closed);
            }
        }
        if !stack.is_empty() {
            loops.push(stack);
        }
        loops
    }

    fn regions(&self) -> (Vec<Region>, Layout) {
        let keys = self.keys();
        // The segments of a half-edge in loop order: one, or the pieces of
        // a composite curve (backward along a backward half-edge).
        let segment = |h: usize| -> Vec<ProfileSegment> {
            let edge = &self.edges[h / 2];
            let key = keys[h / 2].clone().expect("a live edge");
            let mut pieces: Vec<ProfileSegment> = self.curves[edge.curve]
                .geometry(edge.t0, edge.t1)
                .into_iter()
                .map(|geometry| ProfileSegment {
                    key: key.clone(),
                    geometry,
                })
                .collect();
            if h % 2 == 1 {
                pieces.reverse();
            }
            pieces
        };

        // Loops with their signed areas; isolated closed curves are a loop
        // each way.
        struct Loop {
            segments: Vec<ProfileSegment>,
            outline: Vec<P2>,
            /// The half-edges of the loop, for the exact containment test.
            halves: Vec<usize>,
            /// Signed area and first moments (counter-clockwise positive).
            area: f64,
            moments: [f64; 2],
            component: usize,
        }
        let mut loops: Vec<Loop> = Vec::new();
        let part = self.parts();
        // A face's cycle may touch itself where a hole meets its boundary:
        // the largest part is the outer loop, the others are holes.
        let mut faces: Vec<(usize, Vec<usize>)> = Vec::new();
        for cycle in self.cycles() {
            let component = part[self.origin(cycle[0])];
            let whole = self.outline(&cycle);
            let positive = polygon_area(&whole) > 0.0;
            let mut parts: Vec<Loop> = self
                .split_cycle(&cycle)
                .into_iter()
                .map(|part| {
                    let outline = self.outline(&part);
                    let m = self.moments(&part);
                    Loop {
                        segments: part.iter().flat_map(|&h| segment(h)).collect(),
                        area: m[0],
                        moments: [m[1], m[2]],
                        outline,
                        halves: part.clone(),
                        component,
                    }
                })
                .collect();
            if positive {
                let outer = (0..parts.len())
                    .max_by(|a, b| parts[*a].area.total_cmp(&parts[*b].area))
                    .expect("a cycle has parts");
                let outer_loop = parts.remove(outer);
                let first = loops.len();
                loops.push(outer_loop);
                let touching: Vec<usize> = (0..parts.len()).map(|k| first + 1 + k).collect();
                loops.extend(parts);
                faces.push((first, touching));
            } else {
                // The outside of a connected part: a hole of the face around
                // it, if any.
                for part in &mut parts {
                    if part.area > 0.0 {
                        part.area = -part.area;
                        part.moments = part.moments.map(|v| -v);
                    }
                }
                loops.extend(parts);
            }
        }
        let first_isolated = self.vertices.len();
        for (e, edge) in self.edges.iter().enumerate() {
            if !edge.alive || edge.v0.is_some() {
                continue;
            }
            let outline = {
                let mut s = self.samples(e);
                s.pop();
                s
            };
            let mut m = self.moments(&[2 * e]);
            let reversed: Vec<P2> = outline.iter().rev().copied().collect();
            let key = keys[e].clone().expect("a live edge");
            let seg: Vec<ProfileSegment> = self.curves[edge.curve]
                .whole()
                .into_iter()
                .map(|geometry| ProfileSegment {
                    key: key.clone(),
                    geometry,
                })
                .collect();
            let ((ccw, ccw_half), (cw, cw_half)) = if m[0] >= 0.0 {
                ((outline, 2 * e), (reversed, 2 * e + 1))
            } else {
                m = m.map(|v| -v);
                ((reversed, 2 * e + 1), (outline, 2 * e))
            };
            faces.push((loops.len(), Vec::new()));
            loops.push(Loop {
                segments: seg.clone(),
                outline: ccw,
                halves: vec![ccw_half],
                area: m[0],
                moments: [m[1], m[2]],
                component: first_isolated + e,
            });
            loops.push(Loop {
                segments: seg,
                outline: cw,
                halves: vec![cw_half],
                area: -m[0],
                moments: [-m[1], -m[2]],
                component: first_isolated + e,
            });
        }

        // Every outside of a connected part goes into the smallest face of
        // another part that contains it.
        let mut holes: BTreeMap<usize, Vec<usize>> = faces
            .iter()
            .map(|(f, touching)| (*f, touching.clone()))
            .collect();
        let attached: BTreeSet<usize> = holes.values().flatten().copied().collect();
        let face_ids: Vec<usize> = faces.iter().map(|(f, _)| *f).collect();
        // Each face's bounds, from its curves' (mitcad#678): a probe off
        // them is outside it, without sampling its curves. The points the
        // containment test samples lie on the curves, inside these bounds,
        // and a polygon holds no point outside its bounds.
        // (Widened by the tolerance; in the order of `face_ids`.)
        let face_bounds: Vec<(P2, P2)> = face_ids
            .iter()
            .map(|&f| {
                let mut lo = [f64::INFINITY; 2];
                let mut hi = [f64::NEG_INFINITY; 2];
                for &h in &loops[f].halves {
                    let (a, b) = self.bounds[self.edges[h / 2].curve];
                    for k in 0..2 {
                        lo[k] = lo[k].min(a[k] - self.tol);
                        hi[k] = hi[k].max(b[k] + self.tol);
                    }
                }
                (lo, hi)
            })
            .collect();
        for i in 0..loops.len() {
            if loops[i].area > 0.0 || attached.contains(&i) {
                continue;
            }
            let probe = loops[i].outline[0];
            let around = face_ids
                .iter()
                .zip(&face_bounds)
                .filter(|&(&f, (lo, hi))| {
                    probe[0] >= lo[0]
                        && probe[0] <= hi[0]
                        && probe[1] >= lo[1]
                        && probe[1] <= hi[1]
                        && loops[f].component != loops[i].component
                        && self.contains(&loops[f].halves, probe)
                })
                .map(|(&f, _)| f)
                .min_by(|a, b| loops[*a].area.total_cmp(&loops[*b].area));
            if let Some(face) = around {
                holes.entry(face).or_default().push(i);
            }
        }

        let mut regions: Vec<(usize, Region)> = face_ids
            .into_iter()
            .map(|f| {
                let outer = &loops[f];
                let mut profile_loops = vec![ProfileLoop {
                    segments: outer.segments.clone(),
                }];
                let mut area = outer.area;
                let mut moment = outer.moments;
                let mut inner: Vec<&Loop> = holes
                    .get(&f)
                    .map(|h| h.iter().map(|&i| &loops[i]).collect())
                    .unwrap_or_default();
                // Each hole's name made once, not at every comparison
                // (mitcad#4885).
                inner.sort_by_cached_key(|l| {
                    RegionKey::new(l.segments.iter().map(|s| s.key.clone()))
                        .map(|k| k.to_string())
                        .unwrap_or_default()
                });
                let mut holes = Vec::new();
                for hole in inner {
                    profile_loops.push(ProfileLoop {
                        segments: hole.segments.clone(),
                    });
                    area += hole.area;
                    moment = add(moment, hole.moments);
                    holes.push(hole.outline.clone());
                }
                let region = Region {
                    profile: ProfileRegion {
                        key: RegionKey::new(outer.segments.iter().map(|s| s.key.clone()))
                            .expect("a loop has segments"),
                        loops: profile_loops,
                    },
                    area,
                    centroid: if area.abs() > 0.0 {
                        scale(moment, 1.0 / area)
                    } else {
                        polygon_centroid(&outer.outline)
                    },
                    outline: outer.outline.clone(),
                    holes,
                };
                (f, region)
            })
            .collect();
        regions.sort_by(|a, b| a.1.profile.key.cmp(&b.1.profile.key));

        // The region on each side of every half-edge, for the layout.
        let mut side: Vec<Option<LayoutSide>> = vec![None; 2 * self.edges.len()];
        for (index, (f, _)) in regions.iter().enumerate() {
            let mut mark = |l: usize, outer: bool| {
                for &h in &loops[l].halves {
                    side[h] = Some(LayoutSide {
                        region: index,
                        outer,
                    });
                }
            };
            mark(*f, true);
            for &hole in holes.get(f).into_iter().flatten() {
                mark(hole, false);
            }
        }
        let layout = self.layout(&side);
        (regions.into_iter().map(|(_, r)| r).collect(), layout)
    }

    /// The live edges with the regions on their sides ([`Layout`]).
    fn layout(&self, side: &[Option<LayoutSide>]) -> Layout {
        let mut curves_at: Vec<Vec<CurveId>> = vec![Vec::new(); self.vertices.len()];
        let live: Vec<usize> = (0..self.edges.len())
            .filter(|&e| self.edges[e].alive)
            .collect();
        for &e in &live {
            let edge = &self.edges[e];
            for v in [edge.v0, edge.v1].into_iter().flatten() {
                curves_at[v].push(self.curves[edge.curve].uid.clone());
            }
        }
        for list in &mut curves_at {
            list.sort_unstable();
            list.dedup();
        }
        let mut starting: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, &e) in live.iter().enumerate() {
            if let Some(v) = self.edges[e].v0 {
                starting.entry(v).or_default().push(i);
            }
        }
        let edges = live
            .iter()
            .map(|&e| {
                let edge = &self.edges[e];
                let next = edge.v1.and_then(|v| {
                    starting.get(&v)?.iter().copied().find(|&i| {
                        let f = live[i];
                        self.edges[f].curve == edge.curve && self.continues(e, f)
                    })
                });
                let samples = self.samples(e);
                let area = samples.windows(2).map(|w| cross(w[0], w[1]) / 2.0).sum();
                LayoutEdge {
                    curve: self.curves[edge.curve].uid.clone(),
                    face_boundary: edge.face_boundary,
                    sketch_boundary: edge.sketch_boundary,
                    ends: edge.v0.zip(edge.v1),
                    next,
                    area,
                    sides: [side[2 * e], side[2 * e + 1]],
                }
            })
            .collect();
        Layout {
            curves_at,
            edges,
            aliases: self.aliases(),
            crossings: self.crossings(side),
            automatic: BTreeSet::new(),
            open_ends: Vec::new(),
            end_joins: Vec::new(),
            loop_breaks: Vec::new(),
        }
    }
}

/// How the regions of a sketch lie against each other: the pieces of the
/// curves between the vertices, each with the region on either side
/// (mitcad#407). A reference whose region a sketch change renamed or
/// split finds its pieces on it ([`Layout::pieces`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    /// The curves that meet at each vertex.
    curves_at: Vec<Vec<CurveId>>,
    edges: Vec<LayoutEdge>,
    /// Supporting face edges a stored curve on them stands for, with that
    /// curve (mitcad#2051): a key that names such an edge means the curve
    /// ([`Layout::aliased`]).
    aliases: Vec<(CurveId, CurveId)>,
    /// Where two of the sketch's own curves cross through each other on
    /// the boundary of its areas (mitcad#2194, `Arrangement::crossings`):
    /// such a sketch has no outline set.
    crossings: Vec<P2>,
    /// The automatic boundaries of a face sketch ([`own_area_regions`]):
    /// the face's own edges and the outline projected when the sketch was
    /// made. A region bounded in part by one of them is the face's
    /// leftover, which the outline set leaves out while the own curves
    /// bound an area (mitcad#2903). Empty for other sketches.
    automatic: BTreeSet<CurveId>,
    /// The open ends of the sketch's curves (mitcad#5753,
    /// [`Layout::open_ends`]).
    open_ends: Vec<OpenEnd>,
    /// Where the ends of the sketch's curves meet something (mitcad#7657,
    /// [`Layout::end_joins`]).
    end_joins: Vec<EndJoin>,
    /// Where closed loops bound no region (mitcad#7298,
    /// [`Layout::loop_breaks`]).
    loop_breaks: Vec<LoopBreak>,
}

/// An end of a sketch curve that no other profile curve meets
/// (mitcad#5753): sketch mode's Show Open Ends marks it, as a join that is
/// missing and keeps a region from closing.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenEnd {
    /// The curve that ends there.
    pub curve: CurveId,
    /// Where (sketch coordinates): the curve's own end point.
    pub point: P2,
}

/// An end of one of the sketch's own curves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurveEnd {
    pub curve: EntityUid,
    /// Its start, else its end.
    pub start: bool,
}

/// A place where at least one end of the sketch's curves meets something
/// (mitcad#7657): what the regions take as joined, whether or not the
/// sketch holds it together
/// ([`touching_ends`](crate::touching_ends::touching_ends)).
#[derive(Debug, Clone, PartialEq)]
pub struct EndJoin {
    /// Where (sketch coordinates).
    pub point: P2,
    /// Every curve that ends there or passes through, sorted, each once.
    pub curves: Vec<CurveId>,
    /// The ends of the sketch's own curves there, at least one; a curve
    /// whose two ends meet has both.
    pub ends: Vec<CurveEnd>,
}

/// A join at which a closed loop with no open end is lost to the regions
/// (mitcad#7298): sketch mode's Show Open Ends marks it too, so that a
/// missing profile never stands beside no mark at all.
#[derive(Debug, Clone, PartialEq)]
pub struct LoopBreak {
    /// The sketch's curves that meet there in nearly the same direction, or
    /// all that meet there when none do; sorted, at least one.
    pub curves: Vec<CurveId>,
    /// Where (sketch coordinates).
    pub point: P2,
}

#[derive(Debug, Clone, PartialEq)]
struct LayoutEdge {
    curve: CurveId,
    face_boundary: bool,
    sketch_boundary: bool,
    /// The vertices at its start and end, in the curve's direction; None
    /// for a closed curve that is a loop by itself.
    ends: Option<(usize, usize)>,
    /// The edge that goes on along the curve from its end.
    next: Option<usize>,
    /// The area it sweeps about the origin forwards (counter-clockwise
    /// positive): a loop's sum is its signed area.
    area: f64,
    /// The region on its left (forwards) and on its right; None outside
    /// every region.
    sides: [Option<LayoutSide>; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct LayoutSide {
    /// The index of the region in the sorted regions.
    region: usize,
    /// Whether the edge is on the region's outer boundary (else a hole's).
    outer: bool,
}

/// A stretch of edges of one curve, along it.
#[derive(Debug, Clone)]
struct Run {
    edges: Vec<usize>,
    /// The vertices at its start and end; None for a closed curve that is
    /// a loop by itself.
    ends: Option<(usize, usize)>,
}

/// How many choices the loop search tries before it gives up.
const LOOP_SEARCH_LIMIT: usize = 20_000;

impl Layout {
    /// The points (sketch coordinates) where two of the sketch's own
    /// curves cross through each other on the boundary of its areas
    /// (mitcad#2194): two overlapping circles, a circle across a
    /// rectangle's side. Empty when no curves cross so.
    pub fn crossings(&self) -> &[P2] {
        &self.crossings
    }

    /// The open ends of the sketch's curves (mitcad#5753): each vertex of
    /// the profiles' arrangement, before any dangling piece is dropped,
    /// that exactly one piece of a profile curve ends at. The same cuts,
    /// overlaps and tolerances as the regions: a line within the contact
    /// tolerance of another curve meets it, a T-junction's stem meets the
    /// bar, a line on a face sketch meets the face's edges. Construction
    /// curves and points take no part; closed curves have no ends; an
    /// automatic boundary of a face sketch has none to show. Empty when
    /// every end meets another.
    pub fn open_ends(&self) -> &[OpenEnd] {
        &self.open_ends
    }

    /// The places where the ends of the sketch's curves meet something
    /// (mitcad#7657): every end that is not among [`Layout::open_ends`],
    /// with the same cuts and tolerances. Like those without the ends of
    /// automatic boundaries, which are still among the curves met.
    pub fn end_joins(&self) -> &[EndJoin] {
        &self.end_joins
    }

    /// The joins at which closed loops are lost although nothing is open
    /// (mitcad#7298): the pieces about them could not be put in the order
    /// they lie in, so that faces ran together and bound no region. Empty
    /// for a sketch whose regions were all found.
    pub fn loop_breaks(&self) -> &[LoopBreak] {
        &self.loop_breaks
    }

    /// Whether `curve` is an automatic boundary of a face sketch
    /// ([`own_area_regions`]): one of the face's own edges or a curve of
    /// the outline projected when the sketch was made (mitcad#2903).
    pub fn is_automatic(&self, curve: &CurveId) -> bool {
        curve.is_face_edge() || self.automatic.contains(curve)
    }

    /// The regions as like a key that traces no outline as the best
    /// ([`best_matches`]), the curves the user drew counting first
    /// (mitcad#4410): the most of the key's own curves on the region's
    /// boundary (its holes' too), then the most curves in common at all,
    /// for a key that names an automatic boundary ([`Layout::is_automatic`]). The supporting face's edges and its
    /// projected outline move with the face, and a change of the face can
    /// take them off the user's curves they cut: a piece of a circle across
    /// the face's edge, its key naming that edge, then lies in the circle's
    /// area, not in the face's leftover that now holds the edge and a piece
    /// of the circle's rim.
    pub fn best_matches<'a>(
        &self,
        regions: impl IntoIterator<Item = &'a Region>,
        key: &RegionKey,
    ) -> Vec<&'a Region> {
        // A key of the user's curves alone is ranked as in any sketch.
        let automatic = |c: &CurveId| self.is_automatic(c);
        let ranked = key.segments().any(|s| automatic(&s.curve));
        ranked_matches(
            regions,
            key,
            ranked.then_some(&automatic as &dyn Fn(&CurveId) -> bool),
        )
    }

    /// Whether `curve` is one of the curves the regions were found among,
    /// the automatic boundaries of a face sketch included: a supporting
    /// face's edge that lies wholly inside an area of the user's curves
    /// bounds no region, yet the face still has it (mitcad#4410).
    pub fn has_curve(&self, curve: &CurveId) -> bool {
        self.automatic.contains(curve) || self.edges.iter().any(|e| &e.curve == curve)
    }

    /// `key` with each supporting face edge that a stored curve on it
    /// stands for now ([`Layout::aliases`]) named as that curve, at the
    /// segments' ends too: the key of the same region when the face's
    /// edges were projected into the sketch, or their projections converted
    /// to sketch geometry, after the key was taken (mitcad#2051). None when
    /// it names no such edge.
    pub fn aliased(&self, key: &RegionKey) -> Option<RegionKey> {
        let alias = |c: &CurveId| {
            self.aliases
                .iter()
                .find(|(from, _)| from == c)
                .map(|(_, to)| to.clone())
        };
        if !key
            .segments()
            .flat_map(SegmentKey::curves)
            .any(|c| alias(&c).is_some())
        {
            return None;
        }
        let named = |c: &CurveId| alias(c).unwrap_or_else(|| c.clone());
        RegionKey::new(key.segments().map(|s| {
            let curve = named(&s.curve);
            let mut out = match &s.ends {
                Some(ends) => {
                    let end = |list: &[CurveId]| -> Vec<CurveId> {
                        list.iter().map(named).filter(|c| *c != curve).collect()
                    };
                    SegmentKey::with_ends(curve.clone(), end(&ends.0[..]), end(&ends.1[..]))
                }
                None => SegmentKey::closed(curve),
            };
            out.occurrence = s.occurrence;
            out
        }))
    }

    /// The regions (indices into the sorted regions) that make up the area
    /// a region key outlines (mitcad#407): each of its segments `c[a,b]`
    /// is traced as the edges of curve `c` from where it meets the curves
    /// `a` to where it meets the curves `b`; when these stretches close one
    /// loop, the regions inside it are the pieces of the old region (one,
    /// renamed, or several, split by the change). A region inside the loop
    /// that lies in a hole of the others stays out, as the old region's
    /// holes did, and so does one inside an outline of other curves that
    /// now reaches the loop: a hole the change took across the boundary
    /// (mitcad#1740, `Layout::old_side`). None when the key's segments do
    /// not close a loop on the current curves.
    pub fn pieces(&self, key: &RegionKey) -> Option<Vec<usize>> {
        let candidates: Vec<Vec<Run>> = key.segments().map(|s| self.runs(s)).collect();
        if candidates.iter().any(Vec::is_empty) {
            return None;
        }
        let mut chosen = Vec::with_capacity(candidates.len());
        let mut budget = LOOP_SEARCH_LIMIT;
        let runs = self.close_loop(&candidates, &mut chosen, &mut budget)?;
        let mut on_loop = vec![false; self.edges.len()];
        // Each loop edge with whether the loop runs along it forwards.
        let mut walk: Vec<(usize, bool)> = Vec::new();
        for (e, forward) in self.walk(&runs)? {
            if std::mem::replace(&mut on_loop[e], true) {
                return None;
            }
            walk.push((e, forward));
        }
        // The loop's inside is on its left when it runs counter-clockwise.
        let area: f64 = walk
            .iter()
            .map(|&(e, forward)| {
                let a = self.edges[e].area;
                if forward { a } else { -a }
            })
            .sum();
        let left = area > 0.0;
        let inside = self.spread(&walk, &on_loop, left)?;
        let mut inside = self.old_side(key, &runs, &walk, left, inside);
        inside.sort_unstable();
        // Edges inside an own area have it on both sides (mitcad#2197).
        inside.dedup();
        Some(inside)
    }

    /// The regions of `inside` (the regions inside the traced loop) that
    /// were on the old region's side of its curves (mitcad#1740). The key
    /// names only the old outline, so where the old region's holes were is
    /// read from the curves: the areas that the curves outside the key
    /// bound alone (crossing the key's curves freely) are those of the
    /// holes and of the curves the change drew across. Such an area stays
    /// part of the old region when it holds a region at a corner of the
    /// loop (where key curves meet as before), or reaches the outside of
    /// every region; else it was a hole that the change took across the
    /// outline (a hole wider than the plate cuts it in two, and the piece
    /// inside the hole is not the plate's), and stays out when more of its
    /// area lies inside the loop than outside it. A line across the region
    /// (no area of its own), a region lengthened across another curve (its
    /// pieces hold corners) and a region grown into an outline that lies
    /// mostly outside it keep every piece.
    fn old_side(
        &self,
        key: &RegionKey,
        runs: &[Run],
        walk: &[(usize, bool)],
        left: bool,
        inside: Vec<usize>,
    ) -> Vec<usize> {
        let key_curves: BTreeSet<&CurveId> = key.segments().map(|s| &s.curve).collect();
        // The loop's corners: where a segment of the key ends (a closed
        // curve's run has no corner, its start is where it is cut now).
        let corners: BTreeSet<usize> = key
            .segments()
            .zip(runs)
            .filter(|(segment, _)| segment.ends.is_some())
            .filter_map(|(_, run)| run.ends)
            .flat_map(|(a, b)| [a, b])
            .collect();
        let count = self
            .edges
            .iter()
            .flat_map(|e| e.sides.iter().flatten())
            .map(|s| s.region + 1)
            .chain(inside.iter().map(|&r| r + 1))
            .max()
            .unwrap_or(0);
        // The outside of every region is one more node.
        let outside = count;
        // The regions joined across the key's curves (union-find).
        let mut parent: Vec<usize> = (0..=count).collect();
        let root = |parent: &mut [usize], mut at: usize| -> usize {
            while parent[at] != at {
                parent[at] = parent[parent[at]];
                at = parent[at];
            }
            at
        };
        let mut areas = vec![0.0_f64; count];
        for edge in &self.edges {
            let [l, r] = edge.sides.map(|s| s.map_or(outside, |s| s.region));
            if l < count {
                areas[l] += edge.area;
            }
            if r < count {
                areas[r] -= edge.area;
            }
            if key_curves.contains(&edge.curve) {
                let (a, b) = (root(&mut parent, l), root(&mut parent, r));
                parent[a] = b;
            }
        }
        let roots: Vec<usize> = (0..=count).map(|n| root(&mut parent, n)).collect();
        let mut anchored: BTreeSet<usize> = BTreeSet::new();
        anchored.insert(roots[outside]);
        for &(e, forward) in walk {
            let edge = &self.edges[e];
            let at_corner = edge
                .ends
                .is_some_and(|(a, b)| corners.contains(&a) || corners.contains(&b));
            if at_corner && let Some(side) = edge.sides[usize::from(forward != left)] {
                anchored.insert(roots[side.region]);
            }
        }
        let kept: Vec<usize> = inside
            .iter()
            .copied()
            .filter(|&region| {
                let at = roots[region];
                if anchored.contains(&at) {
                    return true;
                }
                // An area of other curves alone: in when no more of it
                // lies inside the loop than outside.
                let (mut within, mut without) = (0.0, 0.0);
                for (r, area) in areas.iter().enumerate() {
                    if roots[r] != at {
                        continue;
                    }
                    if inside.contains(&r) {
                        within += area.abs();
                    } else {
                        without += area.abs();
                    }
                }
                within <= without
            })
            .collect();
        // Never nothing: what the loop holds when no piece is anchored.
        if kept.is_empty() { inside } else { kept }
    }

    /// The stretches of edges a segment of a key can be now, shortest
    /// first from each start.
    fn runs(&self, segment: &SegmentKey) -> Vec<Run> {
        let mine: Vec<usize> = (0..self.edges.len())
            .filter(|&e| self.edges[e].curve == segment.curve)
            .collect();
        let others = |v: usize| -> Vec<CurveId> {
            self.curves_at[v]
                .iter()
                .filter(|c| **c != segment.curve)
                .cloned()
                .collect()
        };
        let meets = |v: usize, wanted: &[CurveId]| {
            let at = others(v);
            wanted.iter().all(|c| at.contains(c))
        };
        let Some(ends) = &segment.ends else {
            // A closed curve by itself: the whole curve, around.
            let first = *mine.first().unwrap_or(&usize::MAX);
            if first == usize::MAX {
                return Vec::new();
            }
            if self.edges[first].ends.is_none() {
                return vec![Run {
                    edges: vec![first],
                    ends: None,
                }];
            }
            let mut edges = vec![first];
            let mut e = first;
            while let Some(n) = self.edges[e].next {
                if n == first {
                    break;
                }
                if edges.contains(&n) {
                    return Vec::new();
                }
                edges.push(n);
                e = n;
            }
            if self.edges[e].next != Some(first) || edges.len() != mine.len() {
                return Vec::new();
            }
            let v = self.edges[first].ends.map(|(v, _)| v).unwrap_or_default();
            return vec![Run {
                edges,
                ends: Some((v, v)),
            }];
        };
        let (start, end) = (&ends.0, &ends.1);
        let mut out = Vec::new();
        for &first in &mine {
            let Some((v0, _)) = self.edges[first].ends else {
                continue;
            };
            if !meets(v0, start) {
                continue;
            }
            let mut edges = vec![first];
            let mut e = first;
            loop {
                let (_, v1) = self.edges[e].ends.expect("an edge with ends");
                if meets(v1, end) {
                    out.push(Run {
                        edges: edges.clone(),
                        ends: Some((v0, v1)),
                    });
                    break;
                }
                match self.edges[e].next {
                    Some(n) if !edges.contains(&n) => {
                        edges.push(n);
                        e = n;
                    }
                    _ => break,
                }
            }
        }
        out.sort_by_key(|r| r.edges.len());
        out
    }

    /// One run for each segment such that they close one loop: every
    /// vertex they end at is met twice and none of their edges repeats.
    fn close_loop(
        &self,
        candidates: &[Vec<Run>],
        chosen: &mut Vec<usize>,
        budget: &mut usize,
    ) -> Option<Vec<Run>> {
        if *budget == 0 {
            return None;
        }
        *budget -= 1;
        let k = chosen.len();
        let runs: Vec<&Run> = chosen
            .iter()
            .enumerate()
            .map(|(i, &c)| &candidates[i][c])
            .collect();
        if k == candidates.len() {
            let mut degree: BTreeMap<usize, usize> = BTreeMap::new();
            for run in &runs {
                if let Some((a, b)) = run.ends {
                    *degree.entry(a).or_default() += 1;
                    *degree.entry(b).or_default() += 1;
                }
            }
            if degree.values().any(|&d| d != 2) {
                return None;
            }
            let owned: Vec<Run> = runs.into_iter().cloned().collect();
            return self.walk(&owned).map(|_| owned);
        }
        for c in 0..candidates[k].len() {
            let run = &candidates[k][c];
            let clash = runs
                .iter()
                .any(|r| r.edges.iter().any(|e| run.edges.contains(e)));
            let crowded = run.ends.is_some_and(|(a, b)| {
                let degree = |v: usize| {
                    runs.iter()
                        .filter_map(|r| r.ends)
                        .map(|(x, y)| usize::from(x == v) + usize::from(y == v))
                        .sum::<usize>()
                };
                if a == b {
                    degree(a) > 0
                } else {
                    degree(a) > 1 || degree(b) > 1
                }
            });
            if clash || crowded {
                continue;
            }
            chosen.push(c);
            if let Some(found) = self.close_loop(candidates, chosen, budget) {
                return Some(found);
            }
            chosen.pop();
            if *budget == 0 {
                return None;
            }
        }
        None
    }

    /// The edges of runs that close one loop, in order around it, each with
    /// whether the loop goes along it forwards; None when they make no
    /// single loop.
    fn walk(&self, runs: &[Run]) -> Option<Vec<(usize, bool)>> {
        let along = |run: &Run, forward: bool| -> Vec<(usize, bool)> {
            if forward {
                run.edges.iter().map(|&e| (e, true)).collect()
            } else {
                run.edges.iter().rev().map(|&e| (e, false)).collect()
            }
        };
        let first = runs.first()?;
        let Some((start, mut at)) = first.ends else {
            return (runs.len() == 1).then(|| along(first, true));
        };
        let mut used = vec![false; runs.len()];
        used[0] = true;
        let mut out = along(first, true);
        while at != start || used.iter().any(|u| !u) {
            let (i, forward) = runs.iter().enumerate().find_map(|(i, r)| {
                let (a, b) = r.ends?;
                if used[i] {
                    None
                } else if a == at {
                    Some((i, true))
                } else if b == at {
                    Some((i, false))
                } else {
                    None
                }
            })?;
            used[i] = true;
            let (a, b) = runs[i].ends?;
            at = if forward { b } else { a };
            out.extend(along(&runs[i], forward));
            if at == start && used.iter().any(|u| !u) {
                return None;
            }
        }
        Some(out)
    }

    /// The regions on one side of the loop (its left when `left`), spread
    /// across the edges off the loop that are outer boundaries on both
    /// sides (not into a hole: an island inside stays out); None when they
    /// reach the outside of every region.
    fn spread(&self, walk: &[(usize, bool)], on_loop: &[bool], left: bool) -> Option<Vec<usize>> {
        let mut found: Vec<usize> = Vec::new();
        for &(e, forward) in walk {
            let side = self.edges[e].sides[usize::from(forward != left)]?;
            if !found.contains(&side.region) {
                found.push(side.region);
            }
        }
        let mut k = 0;
        while k < found.len() {
            let region = found[k];
            k += 1;
            for (e, edge) in self.edges.iter().enumerate() {
                if on_loop[e] {
                    continue;
                }
                for (mine, other) in [(0, 1), (1, 0)] {
                    let Some(here) = edge.sides[mine] else {
                        continue;
                    };
                    if here.region != region || !here.outer {
                        continue;
                    }
                    let there = edge.sides[other]?;
                    if there.outer && !found.contains(&there.region) {
                        found.push(there.region);
                    }
                }
            }
        }
        Some(found)
    }
}

/// The outline of the area that the regions with these keys make together
/// (mitcad#5891), as a key [`Layout::pieces`] traces: the segments two of
/// them share (the boundary between them) left out, and the pieces of one
/// curve that met there joined into one piece, from where the first starts
/// to where the second ends. A slot that a crossing curve cuts in two,
/// both pieces picked: the slot's own outline, which still holds both
/// pieces when a change takes the crossing curve to other sides of the slot
/// and neither piece's own key traces an outline any longer.
///
/// None for fewer than two keys, a whole text's, keys that share no
/// segment, or pieces of one curve that do not join one way: two that
/// could join either way round (a circle cut in two), or one that could
/// join more than one other.
pub fn joined_outline(keys: &[&RegionKey]) -> Option<RegionKey> {
    if keys.len() < 2 || keys.iter().any(|k| k.text().is_some()) {
        return None;
    }
    let mut count: BTreeMap<&SegmentKey, usize> = BTreeMap::new();
    for key in keys {
        for segment in key.segments() {
            *count.entry(segment).or_insert(0) += 1;
        }
    }
    let between: BTreeSet<CurveId> = count
        .iter()
        .filter(|(_, n)| **n > 1)
        .map(|(s, _)| s.curve.clone())
        .collect();
    if between.is_empty() {
        return None;
    }
    let mut outline: Vec<SegmentKey> = count
        .into_iter()
        .filter(|(_, n)| *n == 1)
        .map(|(s, _)| s.clone())
        .collect();
    // Joins where a piece ends on a curve between the regions and another
    // piece of its curve starts there, until none is left.
    loop {
        let mut join: Option<(usize, usize)> = None;
        for (i, first) in outline.iter().enumerate() {
            let Some(ends) = &first.ends else {
                continue;
            };
            if !ends.1.iter().any(|c| between.contains(c)) {
                continue;
            }
            let mut next = outline.iter().enumerate().filter(|(j, second)| {
                *j != i
                    && second.curve == first.curve
                    && second.ends.as_ref().is_some_and(|e| e.0 == ends.1)
            });
            let Some((j, _)) = next.next() else {
                continue;
            };
            if next.next().is_some() {
                return None;
            }
            join = Some((i, j));
            break;
        }
        let Some((i, j)) = join else {
            break;
        };
        let (first, second) = (&outline[i], &outline[j]);
        let (Some(a), Some(b)) = (&first.ends, &second.ends) else {
            return None;
        };
        // Round a whole curve: its ends cannot tell where it closes.
        if a.0 == b.1 {
            return None;
        }
        let joined = SegmentKey::with_ends(first.curve.clone(), a.0.clone(), b.1.clone());
        let (low, high) = if i < j { (i, j) } else { (j, i) };
        outline.swap_remove(high);
        outline.swap_remove(low);
        outline.push(joined);
    }
    RegionKey::new(outline)
}

/// The region a reference whose key no longer exists means: the one with
/// the most curves in common with the key, then the most identical
/// segments, then the fewest other curves, then the largest; None when no
/// region shares a curve.
pub fn best_match<'a>(
    regions: impl IntoIterator<Item = &'a Region>,
    key: &RegionKey,
) -> Option<&'a Region> {
    best_matches(regions, key).into_iter().next()
}

/// Every region that matches a reference whose key no longer exists as
/// well as the best one does ([`best_match`] first, then the others of the
/// same likeness, larger first): the most curves in common with the key,
/// the most identical segments and the fewest other curves. Empty when no
/// region shares a curve.
///
/// Several regions match alike when the key's old region lay between
/// curves that now bound regions apart, each of them the same way: a
/// letter of a text that overlapped its neighbour, the reference picked
/// between the two outlines, and a change that moved them apart
/// (mitcad#1993). The old region's area is then in each of them, as in
/// the pieces of a region a change split, and not in the largest alone.
pub fn best_matches<'a>(
    regions: impl IntoIterator<Item = &'a Region>,
    key: &RegionKey,
) -> Vec<&'a Region> {
    ranked_matches(regions, key, None)
}

/// [`best_matches`], with `automatic` (the supporting face's edges and the
/// outline projected when the sketch was made, [`Layout::is_automatic`])
/// the curves the user drew ranked first (mitcad#4410): the most of the
/// key's drawn curves on the region's boundary, its holes' too (a ring's
/// key names its outer circle alone), then the likeness of
/// [`best_matches`].
fn ranked_matches<'a>(
    regions: impl IntoIterator<Item = &'a Region>,
    key: &RegionKey,
    automatic: Option<&dyn Fn(&CurveId) -> bool>,
) -> Vec<&'a Region> {
    let wanted: Vec<CurveId> = key.segments().map(|s| s.curve.clone()).collect();
    let wanted_segments: Vec<&SegmentKey> = key.segments().collect();
    let mut scored: Vec<_> = regions
        .into_iter()
        .map(|r| {
            let curves: Vec<CurveId> = r.profile.key.segments().map(|s| s.curve.clone()).collect();
            let common = curves.iter().filter(|c| wanted.contains(c)).count();
            let drawn = automatic.map_or(0, |automatic| {
                r.profile
                    .loops
                    .iter()
                    .flat_map(|l| &l.segments)
                    .map(|s| &s.key.curve)
                    .filter(|c| wanted.contains(c) && !automatic(c))
                    .collect::<BTreeSet<_>>()
                    .len()
            });
            let exact = r
                .profile
                .key
                .segments()
                .filter(|s| wanted_segments.contains(s))
                .count();
            let extra = curves.len() - common;
            ((drawn, common, exact, std::cmp::Reverse(extra)), r)
        })
        .filter(|((_, common, ..), _)| *common > 0)
        .collect();
    // Best first: the likeness, then the largest, then the first key.
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.area.abs().total_cmp(&a.1.area.abs()))
            .then_with(|| a.1.profile.key.cmp(&b.1.profile.key))
    });
    let Some(best) = scored.first().map(|(likeness, _)| *likeness) else {
        return Vec::new();
    };
    scored
        .into_iter()
        .take_while(|(likeness, _)| *likeness == best)
        .map(|(_, r)| r)
        .collect()
}

/// The distance from `p` to the segment `a`-`b`.
fn segment_distance(a: P2, b: P2, p: P2) -> f64 {
    let ab = sub(b, a);
    let len2 = dot(ab, ab);
    let t = if len2 > 0.0 {
        (dot(sub(p, a), ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist(p, add(a, scale(ab, t)))
}

// Splines, arcs and lines tangent to each other at a shared end, sorted
// round it the right way (mitcad#7298).
#[cfg(test)]
#[path = "tangent_ends_7298_tests.rs"]
mod tangent_ends_7298_tests;
