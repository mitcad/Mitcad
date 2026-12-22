// SPDX-License-Identifier: MIT
//! A pocket's islands as its offsets need them, and the check of the
//! finished toolpath against the region it clears (mitcad#5747).
//!
//! The offsets ([`Shape::parallel_offset`]) take a region's islands as
//! outlines apart from each other: each island is grown by itself, and
//! where two grown islands meet, the pieces kept are those far enough from
//! every outline. Islands that overlap break that: a letter whose strokes
//! come as outlines of their own (the arm of a y laid over its stem) is
//! grown stroke by stroke, and the loops round the stem run on through the
//! arm, where they are far from every outline: the passes cut straight
//! through the raised arm. So islands whose outlines cross are made one
//! before the offsets, the outline of the area they cover together, and an
//! island inside another one's outline is part of it. The floor such
//! islands close in between them (the counter of a letter drawn as
//! overlapping strokes) stays an area to clear, an outline of its own
//! inside the island's; an island that stands on that floor stays an
//! island there.
//!
//! A curve that came sampled into fine straight pieces (a letter's curves,
//! pieces a few micrometres long) is taken by the offsets in fewer pieces,
//! within a micrometre of it ([`simplified`], mitcad#5770): offsets of
//! thousands of hair-short pieces bending inward lose stretches of an
//! island's ring, and the rings beside it then run on into the island.
//! Where a curve bends inward about as sharply as a ring is far from it,
//! its offset folds back on itself by a hair; the offsets' own step leaves
//! out the whole stretch of the ring such a fold lies in, so Pocket's
//! rings take each outline's own loops from [`own_offset`], which keeps
//! every stretch that is the ring's distance from the outline
//! ([`region_offset`]). The tests' `offsets_detail` says in words what the
//! offsets made of each outline and of the region at each ring when a
//! pocket is refused.
//!
//! Where two pieces cross is found by which side of each other their ends
//! lie on, whatever their length ([`crossings`]): within one outline's
//! offset, between the loops of different outlines (an outline and an
//! island, two islands: [`region_offset`]) and for arcs as for straight
//! pieces (mitcad#5918). Every operation that offsets outlines (Contour,
//! Adaptive Clearing, Rest Machining, 3D Roughing, Stock Contours, the
//! turning profile) takes its offsets from here: [`region_offset`] for
//! closed outlines, [`open_offset`] for an open one.
//!
//! What comes out is then checked as the tool will cut it
//! ([`check_clearance`]): every cutting move below the pocket's top, lines
//! and arcs along their whole length, stays inside the region and the
//! tool's radius plus the stock to leave from every wall and island (each
//! outline as it was given, so overlapping ones count by the area they
//! cover together), and no rapid move runs sideways below the top or down
//! into it. A toolpath that does not keep to that is refused at the first
//! place where it does not, never cut.

use cavalier_contours::core::math::{Vector2, dist_squared};
use cavalier_contours::polyline::internal::pline_offset::point_valid_for_offset;
use cavalier_contours::polyline::internal::raw_pline_offset::{RawOffsetResult, create_raw_offset};
use cavalier_contours::polyline::{
    BooleanOp, BooleanResultInfo, PlineBasicIntersect, PlineSegIntr, PlineSource, PlineSourceMut,
    PlineVertex, PlineViewData, Polyline, dist_from_segment_start, pline_seg_intr,
    seg_arc_radius_and_center, seg_fast_approx_bounding_box, seg_length, seg_midpoint,
};
use cavalier_contours::shape_algorithms::{
    DissectedSlice, IndexedPolyline, OffsetLoop, Shape, ShapeOffsetOptions, SlicePointSet,
};
use cavalier_contours::static_aabb2d_index::{
    Control as AabbControl, StaticAABB2DIndex, StaticAABB2DIndexBuilder,
};

use crate::CamError;
use crate::geom::{Region, Segment};
use crate::ops::path::{inside_region, seg_bounds, seg_distance};
use crate::toolpath::{Move, Toolpath, move_points};

/// How much nearer than the tool's radius plus the stock to leave a cut
/// may come to a wall or an island before [`check_clearance`] refuses it
/// (mm): a hundred times the offsets' own error, a small part of any cut
/// into a raised shape.
pub(crate) const CLEARANCE_TOLERANCE: f64 = 0.01;

/// The longest step between the points of a cut the check measures where
/// it runs near a wall (mm); farther from the walls it steps by the room
/// it has there.
const STEP: f64 = 0.05;

/// Said when a cut of the pocket would come into a wall or an island.
pub(crate) const CUTS_INTO_AN_ISLAND: &str = "The pocket's passes would cut into a wall or a raised island here, so no toolpath is made. Check the picked faces or profiles round this place: their outlines may cross or overlap.";

/// Said when a rapid move of the pocket would run through the material.
pub(crate) const RAPID_IN_THE_MATERIAL: &str = "A rapid move of the pocket would run through the material below its top here, so no toolpath is made: set the retract height above the top.";

/// An island as the offsets take it: its outline and the floor it closes
/// in (outlines inside it), all counter-clockwise.
struct Island {
    outline: Polyline<f64>,
    floor: Vec<Polyline<f64>>,
}

/// The region's outlines as the offsets take them: the outer outline
/// counter-clockwise, the islands clockwise; islands that overlap or lie
/// inside one another made one, with the floor they close in between
/// them counter-clockwise inside. A region whose islands neither overlap
/// nor nest gives its outlines as they are.
pub(crate) fn offset_shape(region: &Region) -> Shape<f64> {
    let outer = simplified(&region.outer.oriented(true).to_pline());
    let originals: Vec<Polyline<f64>> = region
        .islands
        .iter()
        .map(|i| simplified(&i.oriented(true).to_pline()))
        .collect();
    let Some(islands) = merged(&originals) else {
        let mut plines = vec![outer];
        plines.extend(
            region
                .islands
                .iter()
                .map(|i| simplified(&i.oriented(false).to_pline())),
        );
        return Shape::from_plines(plines);
    };
    let mut plines = vec![outer];
    for island in islands {
        plines.extend(island.floor);
        let mut outline = island.outline;
        outline.invert_direction_mut();
        plines.push(outline);
    }
    Shape::from_plines(plines)
}

/// The islands made one where they overlap or nest; none when they
/// neither overlap nor nest.
fn merged(originals: &[Polyline<f64>]) -> Option<Vec<Island>> {
    let mut islands: Vec<Island> = originals
        .iter()
        .map(|p| Island {
            outline: p.clone(),
            floor: Vec::new(),
        })
        .collect();
    let mut changed = false;
    // 1. Islands whose outlines cross: one island.
    let mut i = 0;
    while i < islands.len() {
        let mut j = i + 1;
        while j < islands.len() {
            match joined(&islands[i], &islands[j]) {
                Some(one) => {
                    islands[i] = one;
                    islands.remove(j);
                    changed = true;
                    // The grown island may now cross one passed over.
                    j = i + 1;
                }
                None => j += 1,
            }
        }
        i += 1;
    }
    // 2. An island inside another's outline: standing on the floor that
    // one closes in, an island of its own there; else part of that one,
    // the floor it covers no longer floor.
    let mut k = 0;
    while k < islands.len() {
        let host = (0..islands.len())
            .find(|&h| h != k && inside(&islands[k].outline, &islands[h].outline));
        let Some(h) = host else {
            k += 1;
            continue;
        };
        let inner = islands[k].outline.clone();
        if islands[h].floor.iter().any(|f| inside(&inner, f)) {
            k += 1;
            continue;
        }
        let floor = std::mem::take(&mut islands[h].floor);
        islands[h].floor = floor.into_iter().flat_map(|f| less(f, &inner)).collect();
        islands.remove(k);
        changed = true;
    }
    changed.then_some(islands)
}

/// The two islands as one when their outlines cross: the outline of the
/// area they cover together, with the floor either closed in that the
/// other does not cover and the floor they close in between them.
fn joined(a: &Island, b: &Island) -> Option<Island> {
    if !boxes_meet(&a.outline, &b.outline) {
        return None;
    }
    let result = a.outline.boolean(&b.outline, BooleanOp::Or);
    if !matches!(
        result.result_info,
        BooleanResultInfo::Intersected | BooleanResultInfo::Overlapping
    ) {
        return None;
    }
    let mut outlines: Vec<Polyline<f64>> = result.pos_plines.into_iter().map(|p| p.pline).collect();
    // A union of two crossing outlines is one outline; anything else is
    // left to the check of the toolpath.
    if outlines.len() != 1 {
        return None;
    }
    let outline = ccw(outlines.pop()?);
    let mut floor: Vec<Polyline<f64>> = result
        .neg_plines
        .into_iter()
        .map(|p| ccw(p.pline))
        .collect();
    floor.extend(a.floor.iter().flat_map(|f| less(f.clone(), &b.outline)));
    floor.extend(b.floor.iter().flat_map(|f| less(f.clone(), &a.outline)));
    Some(Island { outline, floor })
}

/// The floor `area` less where `cut` stands on it: the pieces left.
fn less(area: Polyline<f64>, cut: &Polyline<f64>) -> Vec<Polyline<f64>> {
    if !boxes_meet(&area, cut) {
        return vec![area];
    }
    let result = area.boolean(cut, BooleanOp::Not);
    match result.result_info {
        BooleanResultInfo::Intersected => result
            .pos_plines
            .into_iter()
            .map(|p| ccw(p.pline))
            .collect(),
        BooleanResultInfo::Pline1InsidePline2 | BooleanResultInfo::Overlapping => Vec::new(),
        // Apart, or `cut` standing inside it: the floor stays.
        _ => vec![area],
    }
}

/// Whether `a` lies inside `b`'s outline without crossing it.
fn inside(a: &Polyline<f64>, b: &Polyline<f64>) -> bool {
    let (Some(ea), Some(eb)) = (a.extents(), b.extents()) else {
        return false;
    };
    if ea.min_x < eb.min_x || ea.min_y < eb.min_y || ea.max_x > eb.max_x || ea.max_y > eb.max_y {
        return false;
    }
    if a.vertex_count() == 0 || b.winding_number(a.at(0).pos()) == 0 {
        return false;
    }
    let found = a.find_intersects(b);
    found.basic_intersects.is_empty() && found.overlapping_intersects.is_empty()
}

fn boxes_meet(a: &Polyline<f64>, b: &Polyline<f64>) -> bool {
    match (a.extents(), b.extents()) {
        (Some(ea), Some(eb)) => {
            ea.min_x <= eb.max_x
                && eb.min_x <= ea.max_x
                && ea.min_y <= eb.max_y
                && eb.min_y <= ea.max_y
        }
        _ => false,
    }
}

fn ccw(mut p: Polyline<f64>) -> Polyline<f64> {
    if p.area() < 0.0 {
        p.invert_direction_mut();
    }
    p
}

/// How far an outline as the offsets take it may lie from the outline
/// given where a curve came sampled into fine straight pieces
/// ([`simplified`], mitcad#5770), mm: a tenth of
/// [`CLEARANCE_TOLERANCE`].
pub(crate) const SIMPLIFY_TOLERANCE: f64 = 1e-3;

/// A closed outline with its runs of straight pieces made as few as keeps
/// every point of them within [`SIMPLIFY_TOLERANCE`] of the pieces that
/// replace them (Douglas-Peucker); arcs and their ends are kept as they
/// are, and an outline nothing can be left out of is returned unchanged.
///
/// A curve sampled into pieces a few micrometres long (the edges of a
/// letter's curves, mitcad#5770) turns by a hair at each of its thousands
/// of points; where it bends inward about as sharply as a ring is far from
/// it, the offset of each piece comes back on itself by less than the
/// offsets' own position tolerance, and the offsets lose a whole stretch
/// of the island's ring: the rings of the outlines beside it then run on
/// into it. Pieces a hundred times longer bend by enough at each point to
/// be offset cleanly, and lie within a tenth of the clearance check's
/// tolerance of the outline given, which the check still measures against.
pub(crate) fn simplified(p: &Polyline<f64>) -> Polyline<f64> {
    let n = p.vertex_count();
    if !p.is_closed() || n < 4 {
        return p.clone();
    }
    let v: Vec<[f64; 3]> = (0..n)
        .map(|i| {
            let a = p.at(i);
            [a.x, a.y, a.bulge]
        })
        .collect();
    let gap = |a: usize, b: usize| (v[a][0] - v[b][0]).hypot(v[a][1] - v[b][1]);
    let mut keep = vec![false; n];
    keep[0] = true;
    let far = (1..n).max_by(|&a, &b| gap(0, a).total_cmp(&gap(0, b)));
    if let Some(far) = far {
        keep[far] = true;
    }
    for (i, q) in v.iter().enumerate() {
        if q[2] != 0.0 {
            keep[i] = true;
            keep[(i + 1) % n] = true;
        }
    }
    let fixed: Vec<usize> = (0..n).filter(|&i| keep[i]).collect();
    if fixed.len() < 2 {
        return p.clone();
    }
    for (k, &a) in fixed.iter().enumerate() {
        let b = fixed[(k + 1) % fixed.len()];
        let m = (b + n - a) % n;
        let at = |o: usize| (a + o) % n;
        let mut stack = vec![(0usize, m)];
        while let Some((s, e)) = stack.pop() {
            if e < s + 2 {
                continue;
            }
            let (ps, pe) = (v[at(s)], v[at(e)]);
            let seg = Segment {
                start: [ps[0], ps[1]],
                end: [pe[0], pe[1]],
                arc: None,
            };
            let (mut worst, mut far_o) = (0.0f64, s);
            for o in s + 1..e {
                let q = v[at(o)];
                let d = seg_distance(&seg, [q[0], q[1]]);
                if d > worst {
                    (worst, far_o) = (d, o);
                }
            }
            if worst > SIMPLIFY_TOLERANCE {
                keep[at(far_o)] = true;
                stack.push((s, far_o));
                stack.push((far_o, e));
            }
        }
    }
    if keep.iter().all(|&k| k) {
        return p.clone();
    }
    let mut out = Polyline::new_closed();
    for (i, q) in v.iter().enumerate() {
        if keep[i] {
            out.add(q[0], q[1], q[2]);
        }
    }
    out
}

/// A loop smaller than this (mm²) left over from an outline's own offset
/// is a fold of its raw offset, not a ring: no tool fits in it.
const FOLD_AREA: f64 = 1e-6;

/// The region's offset `d` from its outlines, as [`Shape::parallel_offset`]
/// makes it (each outline's own loops, cut where they cross each other,
/// the pieces far enough from every outline joined), but with each
/// outline's own loops from [`own_offset`] (mitcad#5770), the points
/// where the loops of different outlines cross from [`loop_crossings`]
/// and the pieces between them kept by [`valid_slices`] (mitcad#5918).
pub(crate) fn region_offset(shape: &Shape<f64>, d: f64) -> Shape<f64> {
    let options = ShapeOffsetOptions::default();
    let mut ccw: Vec<OffsetLoop<f64>> = Vec::new();
    let mut cw: Vec<OffsetLoop<f64>> = Vec::new();
    let sources = shape.ccw_plines.len();
    for (parent, p) in shape.ccw_plines.iter().chain(&shape.cw_plines).enumerate() {
        for l in own_offset(p, d, &options) {
            let area = l.area();
            // A loop turned round (a narrow outline gone through itself)
            // is left out, as the shape's offset leaves it out.
            if (parent < sources && d > 0.0 && area < 0.0)
                || (parent >= sources && d < 0.0 && area > 0.0)
            {
                continue;
            }
            let lp = OffsetLoop {
                parent_loop_idx: parent,
                indexed_pline: IndexedPolyline::new(l),
            };
            if area < 0.0 {
                cw.push(lp);
            } else {
                ccw.push(lp);
            }
        }
    }
    if ccw.is_empty() && cw.is_empty() {
        return Shape::empty();
    }
    let mut builder = StaticAABB2DIndexBuilder::new(ccw.len() + cw.len());
    for l in ccw.iter().chain(&cw) {
        let b = l
            .indexed_pline
            .spatial_index
            .bounds()
            .expect("an offset loop has points");
        builder.add(b.min_x, b.min_y, b.max_x, b.max_y);
    }
    let index = builder.build().expect("one box for each offset loop");
    let points = loop_crossings(&ccw, &cw, &index, options.pos_equal_eps);
    let slices = valid_slices(shape, &ccw, &cw, &points, d, &options);
    shape.stitch_slices_together(
        &slices,
        &ccw,
        &cw,
        options.pos_equal_eps,
        options.slice_join_eps,
    )
}

/// Where the offset loops of different outlines cross (an outline's and an
/// island's, two islands'), loop pair by loop pair, for the offsets'
/// slicing ([`Shape::create_valid_slices_from_intersects`]).
///
/// The offsets' own step ([`Shape::find_intersects_between_offset_loops`])
/// takes two pieces as parallel by the same absolute tolerance as within
/// one outline's offset ([`crossings`]): where two loops meet at a small
/// angle in pieces a few micrometres long (a ring round finely sampled
/// curves, its joining arcs at each corner shorter still), it finds them
/// overlapping or apart, not the one crossing, and the slices between are
/// kept or left out whole. Here each piece of one loop is tried against
/// the pieces of the other near it by [`crossings`]; a crossing at the
/// end of a piece is the next piece's start, and each point is given once
/// for a pair of loops.
fn loop_crossings(
    ccw: &[OffsetLoop<f64>],
    cw: &[OffsetLoop<f64>],
    index: &StaticAABB2DIndex<f64>,
    eps: f64,
) -> Vec<SlicePointSet<f64>> {
    let get = |i: usize| {
        if i < ccw.len() {
            &ccw[i].indexed_pline
        } else {
            &cw[i - ccw.len()].indexed_pline
        }
    };
    let mut out = Vec::new();
    let mut query = Vec::new();
    let mut stack = Vec::new();
    for i in 0..ccw.len() + cw.len() {
        let a = get(i);
        let Some(b) = a.spatial_index.bounds() else {
            continue;
        };
        for j in index.query_with_stack(b.min_x, b.min_y, b.max_x, b.max_y, &mut query) {
            // Each pair once.
            if j <= i {
                continue;
            }
            let found = pieces_crossing(&a.polyline, get(j), eps, &mut stack);
            if !found.is_empty() {
                out.push(SlicePointSet {
                    loop_idx1: i,
                    loop_idx2: j,
                    slice_points: found,
                });
            }
        }
    }
    out
}

/// Where the pieces of the closed loop `a` cross those of the closed loop
/// `b` ([`crossings`]), each point once, on the piece it starts or lies in.
fn pieces_crossing(
    a: &Polyline<f64>,
    b: &IndexedPolyline<f64>,
    eps: f64,
    stack: &mut Vec<usize>,
) -> Vec<PlineBasicIntersect<f64>> {
    let mut found: Vec<PlineBasicIntersect<f64>> = Vec::new();
    for s in 0..a.segment_count() {
        let s_next = a.next_wrapping_index(s);
        let (a1, a2) = (a.at(s), a.at(s_next));
        let bb = seg_fast_approx_bounding_box(a1, a2);
        let mut hit = |t: usize| {
            let t_next = b.polyline.next_wrapping_index(t);
            let (b1, b2) = (b.polyline.at(t), b.polyline.at(t_next));
            for q in crossings(a1, a2, b1, b2, eps) {
                if found.iter().any(|f| f.point.fuzzy_eq_eps(q, eps)) {
                    continue;
                }
                found.push(PlineBasicIntersect {
                    start_index1: if a2.pos().fuzzy_eq_eps(q, eps) {
                        s_next
                    } else {
                        s
                    },
                    start_index2: if b2.pos().fuzzy_eq_eps(q, eps) {
                        t_next
                    } else {
                        t
                    },
                    point: q,
                });
            }
            AabbControl::<()>::Continue
        };
        b.spatial_index.visit_query_with_stack(
            bb.min_x - eps,
            bb.min_y - eps,
            bb.max_x + eps,
            bb.max_y + eps,
            &mut hit,
            stack,
        );
    }
    found
}

/// The pieces of the offset loops between the points where they cross
/// (`sets`, [`loop_crossings`]) that are the offset's distance `d` from
/// every other outline of `shape`, for the offsets' joining
/// ([`Shape::stitch_slices_together`]).
///
/// As the offsets' own step ([`Shape::create_valid_slices_from_intersects`])
/// does, but that step tries a piece only at the middle of its second
/// stretch (or of its first two when it has no more): where a ring is
/// drawn in pieces a few micrometres long, that point lies a micrometre or
/// so past the crossing, less than the distance tolerance inside the
/// other ring, and the piece that runs on inside it is kept (two round
/// islands' rings joined round both whole discs; the ring round a letter
/// a few micrometres into the ring of the next where the two only just
/// meet). Each piece is therefore also tried halfway along it.
fn valid_slices(
    shape: &Shape<f64>,
    ccw: &[OffsetLoop<f64>],
    cw: &[OffsetLoop<f64>],
    sets: &[SlicePointSet<f64>],
    d: f64,
    options: &ShapeOffsetOptions<f64>,
) -> Vec<DissectedSlice<f64>> {
    let eps = options.pos_equal_eps;
    let inputs: Vec<&IndexedPolyline<f64>> =
        shape.ccw_plines.iter().chain(&shape.cw_plines).collect();
    let mut stack = Vec::new();
    let mut out = Vec::new();
    for (loop_idx, l) in ccw.iter().chain(cw).enumerate() {
        let pline = &l.indexed_pline.polyline;
        let valid = |data: &PlineViewData<f64>, stack: &mut Vec<usize>| -> bool {
            let view = data.view(pline);
            let n = view.vertex_count();
            if n < 2 {
                return false;
            }
            let mut probes: Vec<Vector2<f64>> = Vec::with_capacity(4);
            if n > 3 {
                probes.push(seg_midpoint(view.at(1), view.at(2)));
            } else {
                for k in 0..n - 1 {
                    probes.push(seg_midpoint(view.at(k), view.at(k + 1)));
                }
            }
            if let Some(half) = halfway(&view) {
                probes.extend(half);
            }
            for (k, input) in inputs.iter().enumerate() {
                if k == l.parent_loop_idx {
                    continue;
                }
                for &q in &probes {
                    if !point_valid_for_offset(
                        &input.polyline,
                        d,
                        &input.spatial_index,
                        q,
                        stack,
                        eps,
                        options.offset_dist_eps,
                    ) {
                        return false;
                    }
                }
            }
            true
        };
        // The loop's crossings in their order along it.
        let mut points: Vec<(usize, Vector2<f64>)> = Vec::new();
        for set in sets {
            let first = set.loop_idx1 == loop_idx;
            if !first && set.loop_idx2 != loop_idx {
                continue;
            }
            points.extend(set.slice_points.iter().map(|p| {
                let index = if first {
                    p.start_index1
                } else {
                    p.start_index2
                };
                (index, p.point)
            }));
        }
        points.sort_by(|a, b| {
            a.0.cmp(&b.0).then_with(|| {
                let start = pline.at(a.0).pos();
                dist_squared(a.1, start).total_cmp(&dist_squared(b.1, start))
            })
        });
        if points.len() < 2 {
            // Whole: it may lie inside another outline's ring.
            let data = PlineViewData::from_entire_pline(pline);
            if valid(&data, &mut stack) {
                out.push(DissectedSlice {
                    source_idx: loop_idx,
                    v_data: data,
                });
            }
            continue;
        }
        for k in 0..points.len() {
            let (a, b) = (points[k], points[(k + 1) % points.len()]);
            if let Some(data) = PlineViewData::from_slice_points(pline, a.1, a.0, b.1, b.0, eps)
                && valid(&data, &mut stack)
            {
                out.push(DissectedSlice {
                    source_idx: loop_idx,
                    v_data: data,
                });
            }
        }
    }
    out
}

/// Where a piece of an offset loop is halfway along: the start of its
/// stretch that holds that point and the middle of that stretch.
fn halfway<P>(view: &P) -> Option<[Vector2<f64>; 2]>
where
    P: PlineSource<Num = f64> + ?Sized,
{
    let half = view.path_length() / 2.0;
    let mut along = 0.0;
    for (v1, v2) in view.iter_segments() {
        along += seg_length(v1, v2);
        if along >= half {
            return Some([v1.pos(), seg_midpoint(v1, v2)]);
        }
    }
    None
}

/// One outline's own offset loops `d` from it.
///
/// The offsets' own step ([`IndexedPolyline::parallel_offset_for_shape`])
/// marks the pieces of the outline's raw offset that fold back on
/// themselves (a curve bending inward more sharply than the ring is far
/// from it, a piece shorter than its corners take off) and leaves out
/// every stretch of the ring between two of its crossings that holds one.
/// Where the curve bends inward about as sharply as the ring is far, the
/// fold is a hair's breadth, the raw offset's pieces there are a few
/// micrometres long, and the offsets' own intersection takes the two
/// pieces that cross to close the fold off as parallel ([`crossings`]):
/// the stretch it lies in, all of the ring, was left out (the tail of the
/// default font's y at text heights where a ring is 0.66 to 0.73 of its
/// height from it; the counter of an o at 16 mm text, its ring 1.5 mm from
/// it, where the outline's pieces of uneven length fold the offset too).
///
/// An outline whose raw offset folds is therefore cut where its raw offset
/// crosses itself ([`crossings`]), the folded pieces included, and each stretch between
/// two crossings is kept when every point and middle of its pieces is the
/// ring's distance from the outline (within the offsets' own distance
/// tolerance) and it does not cross the outline; the stretches kept are
/// joined end to end. A fold too small to be cut off so stays in its
/// stretch, less than the tolerance from the ring. So is an outline whose
/// pieces the offsets' own intersection takes as parallel where they turn
/// ([`pieces_taken_parallel`], mitcad#5918: a curve sampled every few
/// hundredths of a millimetre, its raw offset's pieces a few micrometres
/// long). Other outlines whose raw offset does not fold are offset by the
/// offsets' own step. An outline of straight pieces only is cut on its raw
/// offset with each inner join trimmed exactly ([`straight_raw_offset`]),
/// the others on the offsets' own raw offset.
pub(crate) fn own_offset(
    p: &IndexedPolyline<f64>,
    d: f64,
    options: &ShapeOffsetOptions<f64>,
) -> Vec<Polyline<f64>> {
    own_offset_steps(p, d, options).0
}

/// What [`own_offset`] made of an outline whose raw offset folds, for the
/// tests' reports; all zero when the offsets' own step took the outline.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct OwnOffsetSteps {
    /// The raw offset's folded pieces.
    pub(crate) folded: usize,
    /// The points where the raw offset crosses itself, on each piece.
    pub(crate) cuts: usize,
    /// The stretches between two of them.
    pub(crate) stretches: usize,
    /// The stretches the ring's distance from the outline.
    pub(crate) kept: usize,
    /// Kept stretches left out as no loop goes through them (one end
    /// where no other kept stretch starts or ends).
    pub(crate) dead_ends: usize,
    /// The loops joined.
    pub(crate) loops: usize,
    /// The loops left out as folds ([`FOLD_AREA`]).
    pub(crate) folds: usize,
}

/// [`own_offset`] with what it did.
pub(crate) fn own_offset_steps(
    p: &IndexedPolyline<f64>,
    d: f64,
    options: &ShapeOffsetOptions<f64>,
) -> (Vec<Polyline<f64>>, OwnOffsetSteps) {
    let mut steps = OwnOffsetSteps::default();
    let eps = options.pos_equal_eps;
    let cleaned = p.polyline.remove_repeat_pos(eps);
    let built;
    let (source, source_index) = match &cleaned {
        Some(c) => {
            built = c.create_approx_aabb_index();
            (c, &built)
        }
        None => (&p.polyline, &p.spatial_index),
    };
    if source.vertex_count() < 2 || !source.is_closed() || d == 0.0 {
        return (p.parallel_offset_for_shape(d, options), steps);
    }
    let raw: RawOffsetResult<Polyline<f64>> = create_raw_offset(source, d, eps);
    if (raw.invalid_segment_indexes.is_empty() && !pieces_taken_parallel(source, eps))
        || raw.polyline.vertex_count() < 3
    {
        return (p.parallel_offset_for_shape(d, options), steps);
    }
    steps.folded = raw.invalid_segment_indexes.len();
    let raw = straight_raw_offset(source, d, eps).unwrap_or(raw.polyline);
    // Where the raw offset crosses itself, folded pieces included: a
    // point on each of the two pieces ([`crossings`]).
    let mut cuts: Vec<(usize, Vector2<f64>)> = Vec::new();
    let m = raw.vertex_count();
    let raw_index = raw.create_approx_aabb_index();
    let mut query = Vec::new();
    for i in 0..m {
        let (a1, a2) = (raw.at(i), raw.at(raw.next_wrapping_index(i)));
        let bb = seg_fast_approx_bounding_box(a1, a2);
        let mut hit = |j: usize| {
            // Each pair once; neighbours meet at their shared point.
            if j <= i || j == i + 1 || (i == 0 && j == m - 1) {
                return AabbControl::<()>::Continue;
            }
            let (b1, b2) = (raw.at(j), raw.at(raw.next_wrapping_index(j)));
            for q in crossings(a1, a2, b1, b2, eps) {
                cuts.push((i, q));
                cuts.push((j, q));
            }
            AabbControl::Continue
        };
        raw_index.visit_query_with_stack(
            bb.min_x - eps,
            bb.min_y - eps,
            bb.max_x + eps,
            bb.max_y + eps,
            &mut hit,
            &mut query,
        );
    }
    // A cut at the end of a piece is the next piece's start.
    for c in &mut cuts {
        let next = raw.next_wrapping_index(c.0);
        if raw.at(next).pos().fuzzy_eq_eps(c.1, eps) {
            c.0 = next;
        }
    }
    let along = |c: &(usize, Vector2<f64>)| {
        dist_from_segment_start(raw.at(c.0), raw.at(raw.next_wrapping_index(c.0)), c.1, eps)
    };
    cuts.sort_by(|a, b| a.0.cmp(&b.0).then(along(a).total_cmp(&along(b))));
    cuts.dedup_by(|a, b| a.0 == b.0 && a.1.fuzzy_eq_eps(b.1, eps));
    steps.cuts = cuts.len();
    let mut stack = Vec::new();
    let mut pieces: Vec<Polyline<f64>> = Vec::new();
    if cuts.len() < 2 {
        steps.stretches = 1;
        if stretch_kept(&raw, source, source_index, d, options, &mut stack) {
            steps.kept = 1;
            steps.loops = 1;
            pieces.push(raw.clone());
        }
        return (pieces, steps);
    }
    for k in 0..cuts.len() {
        let (a, b) = (cuts[k], cuts[(k + 1) % cuts.len()]);
        let Some(view) = PlineViewData::from_slice_points(&raw, a.1, a.0, b.1, b.0, eps) else {
            continue;
        };
        let mut piece = Polyline::new();
        piece.extend_remove_repeat(&view.view(&raw), eps);
        if piece.vertex_count() < 2 {
            continue;
        }
        steps.stretches += 1;
        if stretch_kept(&piece, source, source_index, d, options, &mut stack) {
            pieces.push(piece);
        }
    }
    steps.kept = pieces.len();
    let loops = joined_loops(&pieces, options, &mut steps);
    (loops, steps)
}

/// An open outline's offset `d` to its left (to its right when `d` is
/// negative), as [`PlineSource::parallel_offset`] makes it, but where its
/// raw offset folds, cut at crossings found by [`crossings`]
/// (mitcad#5918): a Contour along an open outline, a turning profile.
///
/// The offsets' own step cuts the raw offset where it crosses itself,
/// where it crosses the raw offset to the other side (the outline's other
/// side comes within `d` there) and where it crosses the circles of
/// radius `d` round the outline's two ends, by the same intersection test
/// that takes pieces a few micrometres long as parallel: the crossing that
/// closes a fold off is missed, and the stretch it lies in is left out
/// whole. Here the same cuts are found by [`crossings`], each stretch
/// between two of them is kept when it is the offset's distance from the
/// outline ([`stretch_kept`]), and the stretches kept are joined in their
/// order along the raw offset wherever one starts where the one before
/// ended; a fold's own loop too small for a tool ([`FOLD_AREA`]) is left
/// out. An outline whose raw offset does not fold is offset by the
/// offsets' own step. An outline of straight pieces only is cut on raw
/// offsets with each inner join trimmed exactly ([`straight_raw_offset`]).
pub(crate) fn open_offset(p: &Polyline<f64>, d: f64) -> Vec<Polyline<f64>> {
    let options = ShapeOffsetOptions::default();
    let eps = options.pos_equal_eps;
    let source = p.remove_repeat_pos(eps).unwrap_or_else(|| p.clone());
    if p.is_closed() || source.vertex_count() < 2 || d == 0.0 {
        return p.parallel_offset(d);
    }
    let raw: RawOffsetResult<Polyline<f64>> = create_raw_offset(&source, d, eps);
    if raw.invalid_segment_indexes.is_empty() || raw.polyline.vertex_count() < 2 {
        return p.parallel_offset(d);
    }
    let raw = straight_raw_offset(&source, d, eps).unwrap_or(raw.polyline);
    let dual: Polyline<f64> = straight_raw_offset(&source, -d, eps)
        .unwrap_or_else(|| create_raw_offset::<_, _, Polyline<f64>>(&source, -d, eps).polyline);
    let source_index = source.create_approx_aabb_index();
    let raw_index = raw.create_approx_aabb_index();
    let pieces = raw.segment_count();
    let mut cuts: Vec<(usize, Vector2<f64>)> = Vec::new();
    let mut query = Vec::new();
    // Where the raw offset crosses itself, and the raw offset to the
    // other side.
    let dual_index = (dual.vertex_count() >= 2).then(|| dual.create_approx_aabb_index());
    for i in 0..pieces {
        let (a1, a2) = (raw.at(i), raw.at(i + 1));
        let bb = seg_fast_approx_bounding_box(a1, a2);
        let mut own = |j: usize| {
            // Each pair once; neighbours meet at their shared point.
            if j > i + 1 {
                for q in crossings(a1, a2, raw.at(j), raw.at(j + 1), eps) {
                    cuts.push((i, q));
                    cuts.push((j, q));
                }
            }
            AabbControl::<()>::Continue
        };
        raw_index.visit_query_with_stack(
            bb.min_x - eps,
            bb.min_y - eps,
            bb.max_x + eps,
            bb.max_y + eps,
            &mut own,
            &mut query,
        );
        if let Some(dual_index) = &dual_index {
            let mut other = |j: usize| {
                for q in crossings(a1, a2, dual.at(j), dual.at(j + 1), eps) {
                    cuts.push((i, q));
                }
                AabbControl::<()>::Continue
            };
            dual_index.visit_query_with_stack(
                bb.min_x - eps,
                bb.min_y - eps,
                bb.max_x + eps,
                bb.max_y + eps,
                &mut other,
                &mut query,
            );
        }
    }
    // Where it crosses the circles round the outline's ends, each circle
    // as its two halves.
    let r = d.abs();
    let ends = [
        source.at(0).pos(),
        source.at(source.vertex_count() - 1).pos(),
    ];
    for end in ends {
        let (west, east) = (
            Vector2::new(end.x - r, end.y),
            Vector2::new(end.x + r, end.y),
        );
        let halves = [
            (
                PlineVertex::new(west.x, west.y, 1.0),
                PlineVertex::new(east.x, east.y, 1.0),
            ),
            (
                PlineVertex::new(east.x, east.y, 1.0),
                PlineVertex::new(west.x, west.y, 1.0),
            ),
        ];
        let mut round = |i: usize| {
            for (h1, h2) in halves {
                for q in crossings(raw.at(i), raw.at(i + 1), h1, h2, eps) {
                    cuts.push((i, q));
                }
            }
            AabbControl::<()>::Continue
        };
        raw_index.visit_query_with_stack(
            end.x - r - eps,
            end.y - r - eps,
            end.x + r + eps,
            end.y + r + eps,
            &mut round,
            &mut query,
        );
    }
    // A cut at the end of a piece is the next piece's start.
    for c in &mut cuts {
        if c.0 + 1 < pieces && raw.at(c.0 + 1).pos().fuzzy_eq_eps(c.1, eps) {
            c.0 += 1;
        }
    }
    let along =
        |c: &(usize, Vector2<f64>)| dist_from_segment_start(raw.at(c.0), raw.at(c.0 + 1), c.1, eps);
    cuts.sort_by(|a, b| a.0.cmp(&b.0).then(along(a).total_cmp(&along(b))));
    cuts.dedup_by(|a, b| a.0 == b.0 && a.1.fuzzy_eq_eps(b.1, eps));
    // The stretches from the raw offset's start through each cut to its
    // end, in order.
    let last = raw.vertex_count() - 1;
    let mut bounds: Vec<(usize, Vector2<f64>)> = vec![(0, raw.at(0).pos())];
    bounds.extend(cuts);
    bounds.push((last, raw.at(last).pos()));
    let join = options.slice_join_eps;
    let mut stack = Vec::new();
    let mut out: Vec<Polyline<f64>> = Vec::new();
    let mut path: Option<Polyline<f64>> = None;
    for w in bounds.windows(2) {
        let (a, b) = (w[0], w[1]);
        let Some(view) = PlineViewData::from_slice_points(&raw, a.1, a.0, b.1, b.0, eps) else {
            continue;
        };
        let mut piece = Polyline::new();
        piece.extend_remove_repeat(&view.view(&raw), eps);
        if piece.vertex_count() < 2
            || !stretch_kept(&piece, &source, &source_index, d, &options, &mut stack)
        {
            continue;
        }
        let start = piece.at(0).pos();
        let end = piece.at(piece.vertex_count() - 1).pos();
        if start.fuzzy_eq_eps(end, join) {
            let mut l = piece.clone();
            l.set_is_closed(true);
            if l.area().abs() < FOLD_AREA {
                continue;
            }
        }
        match &mut path {
            Some(open)
                if open
                    .at(open.vertex_count() - 1)
                    .pos()
                    .fuzzy_eq_eps(start, join) =>
            {
                open.extend_remove_repeat(&piece, eps);
            }
            _ => {
                out.extend(path.take());
                path = Some(piece);
            }
        }
    }
    out.extend(path);
    out
}

/// Where two pieces of a raw offset cross.
///
/// Two straight pieces cross where each one's ends lie on opposite sides
/// of the other (or one end on it), whatever their length: the offsets'
/// own intersection ([`pline_seg_intr`]) takes two pieces as parallel
/// when the product of their lengths and the sine of their angle is under
/// its position tolerance, and near a fold, where the ring bends about as
/// sharply as it is far from the outline, the raw offset's pieces are a
/// few micrometres long (the counter of an o at 16 mm text, its ring 1.5
/// mm from it): the crossing that closes the fold off was not found, and
/// the whole ring was left out with the fold. Two such pieces side by
/// side, a micrometre or two apart, it takes as lying on one line by the
/// same tolerance and finds them overlapping: the default font's y at 8
/// mm text had 38 such cuts round the folds of its 0.7 mm ring, and every
/// stretch of the ring ended in a fold.
///
/// An arc and a straight piece, or two arcs, cross where the line meets
/// the arc's circle, or the circles meet, at a point on the side of each
/// arc's chord its arc lies on: the same at any length (mitcad#5918; the
/// joining arcs at the corners of a ring round finely sampled curves are
/// shorter than its straight pieces). Pieces exactly on one line, a line
/// that at most touches a circle, circles that at most touch or have one
/// center, and arcs too flat for their circle to be worked out exactly
/// are taken by the offsets' own intersection.
pub(crate) fn crossings(
    a1: PlineVertex<f64>,
    a2: PlineVertex<f64>,
    b1: PlineVertex<f64>,
    b2: PlineVertex<f64>,
    eps: f64,
) -> Vec<Vector2<f64>> {
    let found = match (a1.bulge_is_zero(), b1.bulge_is_zero()) {
        (true, true) => lines_crossing(a1.pos(), a2.pos(), b1.pos(), b2.pos()),
        (true, false) => line_arc_crossings(a1.pos(), a2.pos(), b1, b2),
        (false, true) => line_arc_crossings(b1.pos(), b2.pos(), a1, a2),
        (false, false) => arcs_crossings(a1, a2, b1, b2, eps),
    };
    if let Some(found) = found {
        return found;
    }
    match pline_seg_intr(a1, a2, b1, b2, eps) {
        PlineSegIntr::NoIntersect => Vec::new(),
        PlineSegIntr::TangentIntersect { point } | PlineSegIntr::OneIntersect { point } => {
            vec![point]
        }
        PlineSegIntr::TwoIntersects { point1, point2 }
        | PlineSegIntr::OverlappingLines { point1, point2 }
        | PlineSegIntr::OverlappingArcs { point1, point2 } => vec![point1, point2],
    }
}

/// Where two straight pieces cross by which side of each other their ends
/// lie on; none for pieces exactly on one line.
fn lines_crossing(
    p1: Vector2<f64>,
    p2: Vector2<f64>,
    q1: Vector2<f64>,
    q2: Vector2<f64>,
) -> Option<Vec<Vector2<f64>>> {
    let (o1, o2) = (side(p1, p2, q1), side(p1, p2, q2));
    let (o3, o4) = (side(q1, q2, p1), side(q1, q2, p2));
    if o1 == 0.0 && o2 == 0.0 {
        return None;
    }
    if o1 * o2 > 0.0 || o3 * o4 > 0.0 || o3 == o4 {
        return Some(Vec::new());
    }
    let t = o3 / (o3 - o4);
    Some(vec![p1 + (p2 - p1).scale(t)])
}

/// Which side of the line from `o` through `p` the point `q` lies on:
/// positive on its left, negative on its right, zero on it.
fn side(o: Vector2<f64>, p: Vector2<f64>, q: Vector2<f64>) -> f64 {
    (p - o).perp_dot(q - o)
}

/// The radius beyond which an arc is taken as too flat for its circle to
/// be worked out exactly (mm): its center is then so far that the
/// squares of the distances lose the micrometres.
const FLAT_ARC: f64 = 1e4;

/// Whether a point of the arc's circle lies on the arc from `v1` to `v2`:
/// on the side of the chord the arc lies on (its right going round
/// counter-clockwise, its left clockwise), or on the chord's ends.
fn on_arc(v1: PlineVertex<f64>, v2: PlineVertex<f64>, q: Vector2<f64>) -> bool {
    side(v1.pos(), v2.pos(), q) * v1.bulge <= 0.0
}

/// The arc's radius and center; none when it is too flat
/// ([`FLAT_ARC`]).
fn arc_circle(v1: PlineVertex<f64>, v2: PlineVertex<f64>) -> Option<(f64, Vector2<f64>)> {
    let (r, c) = seg_arc_radius_and_center(v1, v2);
    (r.is_finite() && r <= FLAT_ARC && c.x.is_finite() && c.y.is_finite()).then_some((r, c))
}

/// Where the straight piece from `p1` to `p2` crosses the arc from `v1` to
/// `v2`: the points where the line meets the arc's circle that lie on the
/// piece and on the arc. None when the line at most touches the circle or
/// the arc is too flat.
fn line_arc_crossings(
    p1: Vector2<f64>,
    p2: Vector2<f64>,
    v1: PlineVertex<f64>,
    v2: PlineVertex<f64>,
) -> Option<Vec<Vector2<f64>>> {
    let (r, c) = arc_circle(v1, v2)?;
    let u = p2 - p1;
    let f = p1 - c;
    let a = u.dot(u);
    if a == 0.0 {
        return None;
    }
    let half_b = u.dot(f);
    let from = f.length();
    let rest = (from - r) * (from + r);
    let disc = half_b * half_b - a * rest;
    if disc.is_nan() || disc <= 0.0 {
        return None;
    }
    // The roots in the form that loses no digits when one is small.
    let q = -(half_b + half_b.signum() * disc.sqrt());
    let mut out: Vec<Vector2<f64>> = Vec::new();
    for t in [q / a, rest / q] {
        if !(0.0..=1.0).contains(&t) {
            continue;
        }
        let point = p1 + u.scale(t);
        if on_arc(v1, v2, point) && !out.contains(&point) {
            out.push(point);
        }
    }
    Some(out)
}

/// Where two arcs cross: the points where their circles meet that lie on
/// both arcs. None when the circles at most touch or have one center, or
/// an arc is too flat.
fn arcs_crossings(
    a1: PlineVertex<f64>,
    a2: PlineVertex<f64>,
    b1: PlineVertex<f64>,
    b2: PlineVertex<f64>,
    eps: f64,
) -> Option<Vec<Vector2<f64>>> {
    let (r1, c1) = arc_circle(a1, a2)?;
    let (r2, c2) = arc_circle(b1, b2)?;
    let between = c2 - c1;
    let apart = between.length();
    if apart <= eps {
        return None;
    }
    // Along the line of centers to the chord through the two points, then
    // half the chord across.
    let along = (r1 * r1 - r2 * r2 + apart * apart) / (2.0 * apart);
    let half_chord2 = r1 * r1 - along * along;
    if half_chord2.is_nan() || half_chord2 <= 0.0 {
        return None;
    }
    let base = c1 + between.scale(along / apart);
    let across = Vector2::new(-between.y, between.x).scale(half_chord2.sqrt() / apart);
    let mut out: Vec<Vector2<f64>> = Vec::new();
    for point in [base + across, base - across] {
        if on_arc(a1, a2, point) && on_arc(b1, b2, point) && !out.contains(&point) {
            out.push(point);
        }
    }
    Some(out)
}

/// Whether two straight pieces of `p` in a row turn by so little for
/// their length that the offsets' own intersection takes them as parallel
/// (the cross product of the two under its tolerance `eps`, though not
/// zero). Its raw offset then joins them as overlapping lines, leaving
/// the join's point off the ring ([`straight_raw_offset`]), and its
/// tests of where the raw offset's pieces (a few micrometres long) cross
/// are no longer exact: a curve sampled every few hundredths of a
/// millimetre, the counter of an o at 16 mm text in 150 steps a curve.
fn pieces_taken_parallel(p: &Polyline<f64>, eps: f64) -> bool {
    let n = p.vertex_count();
    let pairs = if p.is_closed() {
        n
    } else {
        n.saturating_sub(2)
    };
    (0..pairs).any(|i| {
        let (a, b, c) = (p.at(i), p.at((i + 1) % n), p.at((i + 2) % n));
        if !a.bulge_is_zero() || !b.bulge_is_zero() {
            return false;
        }
        let (v, u) = (b.pos() - a.pos(), c.pos() - b.pos());
        let cross = v.perp_dot(u);
        cross != 0.0 && cross.abs() < eps && v.dot(u) > 0.0
    })
}

/// The raw offset `d` to the left of an outline whose pieces are all
/// straight (to its right where `d` is negative), as
/// [`create_raw_offset`] makes it but each inner join trimmed exactly;
/// none when the outline has an arc.
///
/// Where two offset pieces meet at an inner join, the offsets' own raw
/// offset trims them where their lines cross, by the intersection that
/// takes two pieces as lying on one line when the cross product of their
/// vectors is under its position tolerance (mitcad#5918: a curve sampled
/// every few hundredths of a millimetre, pieces 0.025 mm long turning by
/// 0.013 rad). It then keeps the first piece's untrimmed end, which lies
/// d (1 - cos θ) nearer the outline than the ring: 0.13 µm in the
/// counter of the default font's o at 16 mm text in 150 steps a curve,
/// its ring 1.5 mm in, more than the offsets' distance tolerance, so the
/// stretch holding that point is not the ring's distance from the outline
/// ([`stretch_kept`]) and was left out with all of the ring. Where the
/// next piece is shorter than that end is past its start, it joins the
/// two by a straight piece back, and the ring zigzags round the bends.
///
/// Here an inner join's point is where the two offset lines meet,
/// v + d (n1 + n2) / (1 + n1·n2) from the outline's point v and the
/// pieces' unit normals n1 and n2: exactly d from both lines whatever the
/// angle. Where it lies off either offset piece (a piece shorter than its
/// corner takes off) the two pieces' ends are joined by a straight piece,
/// a fold that the cutting takes out, as the offsets' own raw offset
/// joins them. An outer join is the arc round v from the first piece's
/// end to the next one's start, as there.
fn straight_raw_offset(source: &Polyline<f64>, d: f64, eps: f64) -> Option<Polyline<f64>> {
    let closed = source.is_closed();
    if source.vertex_count() < 2 || source.iter_segments().any(|(v1, _)| !v1.bulge_is_zero()) {
        return None;
    }
    // Each piece's offset: its start, its end and its unit normal.
    let mut lines: Vec<(Vector2<f64>, Vector2<f64>, Vector2<f64>)> = Vec::new();
    for (v1, v2) in source.iter_segments() {
        let along = v2.pos() - v1.pos();
        if along.length() <= eps {
            return None;
        }
        let normal = along.unit_perp();
        lines.push((
            v1.pos() + normal.scale(d),
            v2.pos() + normal.scale(d),
            normal,
        ));
    }
    let pieces = lines.len();
    let mut out = Polyline::new();
    // The join at the outline's point `at` between the offset pieces `a`
    // and `b`.
    let join = |a: usize, b: usize, at: Vector2<f64>, out: &mut Polyline<f64>| {
        let (s1, e1, n1) = lines[a];
        let (s2, e2, n2) = lines[b];
        let (t1, t2) = (e1 - s1, e2 - s2);
        if d * t1.perp_dot(t2) > 0.0 {
            let denominator = 1.0 + n1.dot(n2);
            if denominator > 0.0 {
                let m = at + (n1 + n2).scale(d / denominator);
                let on = |s: Vector2<f64>, t: Vector2<f64>| {
                    let length = t.length();
                    let from_start = (m - s).dot(t) / length;
                    (-eps..=length + eps).contains(&from_start)
                };
                if on(s1, t1) && on(s2, t2) {
                    out.add_or_replace(m.x, m.y, 0.0, eps);
                    return;
                }
            }
            out.add_or_replace(e1.x, e1.y, 0.0, eps);
            out.add_or_replace(s2.x, s2.y, 0.0, eps);
            return;
        }
        // The arc's bulge, the tangent of a quarter of its sweep, in the
        // offsets' own form; clockwise where `d` is positive.
        let (from, to) = ((e1 - at).normalize(), (s2 - at).normalize());
        let cos = from.dot(to).clamp(-1.0, 1.0);
        let sin = from.perp_dot(to).abs().min(1.0);
        let magnitude = if cos >= 0.0 {
            sin / (1.0 + cos + (2.0 * (1.0 + cos)).sqrt())
        } else {
            (1.0 - cos) / (sin + (2.0 * (1.0 - cos)).sqrt())
        };
        let bulge = if d >= 0.0 { -magnitude } else { magnitude };
        out.add_or_replace(e1.x, e1.y, bulge, eps);
        out.add_or_replace(s2.x, s2.y, 0.0, eps);
    };
    if closed {
        for b in 0..pieces {
            let a = (b + pieces - 1) % pieces;
            join(a, b, source.at(b).pos(), &mut out);
        }
        let n = out.vertex_count();
        if n > 1 && out.at(n - 1).pos().fuzzy_eq_eps(out.at(0).pos(), eps) {
            out.remove_last();
        }
        out.set_is_closed(true);
    } else {
        let (start, _, _) = lines[0];
        out.add_or_replace(start.x, start.y, 0.0, eps);
        for b in 1..pieces {
            join(b - 1, b, source.at(b).pos(), &mut out);
        }
        let (_, end, _) = lines[pieces - 1];
        out.add_or_replace(end.x, end.y, 0.0, eps);
    }
    Some(out)
}

/// Whether a stretch of an outline's raw offset is on its ring `d` from
/// it: every point and the middle of every piece far enough from the
/// outline, and no piece crossing it.
fn stretch_kept(
    stretch: &Polyline<f64>,
    source: &Polyline<f64>,
    index: &StaticAABB2DIndex<f64>,
    d: f64,
    options: &ShapeOffsetOptions<f64>,
    stack: &mut Vec<usize>,
) -> bool {
    let eps = options.pos_equal_eps;
    let far = |q: Vector2<f64>, stack: &mut Vec<usize>| {
        point_valid_for_offset(source, d, index, q, stack, eps, options.offset_dist_eps)
    };
    for (v1, v2) in stretch.iter_segments() {
        if !far(v1.pos(), stack) || !far(seg_midpoint(v1, v2), stack) {
            return false;
        }
        let bb = seg_fast_approx_bounding_box(v1, v2);
        let mut crosses = false;
        let mut hit = |i: usize| {
            let j = source.next_wrapping_index(i);
            crosses = !crossings(v1, v2, source.at(i), source.at(j), eps).is_empty();
            if crosses {
                AabbControl::Break(())
            } else {
                AabbControl::Continue
            }
        };
        index.visit_query_with_stack(
            bb.min_x - eps,
            bb.min_y - eps,
            bb.max_x + eps,
            bb.max_y + eps,
            &mut hit,
            stack,
        );
        if crosses {
            return false;
        }
    }
    stretch.last().is_none_or(|v| far(v.pos(), stack))
}

/// Stretches joined end to end into closed loops.
///
/// Stretch ends within the offsets' joining tolerance are one point. A
/// fold less than the offsets' distance tolerance deep keeps stretches of
/// its own, and one of them may end where no other stretch goes on: such
/// stretches are left out first, again and again until every stretch left
/// has one going on from its end and one coming into its start. The walk
/// then takes, from where a stretch ends, the first stretch after it along
/// the raw offset that starts there, and wherever it comes back to a point
/// it went through, the stretches since make one loop (a fold's own small
/// loop is so taken out of the ring); a loop too small for a tool
/// ([`FOLD_AREA`]) is left out.
pub(crate) fn joined_loops(
    stretches: &[Polyline<f64>],
    options: &ShapeOffsetOptions<f64>,
    steps: &mut OwnOffsetSteps,
) -> Vec<Polyline<f64>> {
    let join = options.slice_join_eps;
    let n = stretches.len();
    let mut points: Vec<Vector2<f64>> = Vec::new();
    let mut point_of = |q: Vector2<f64>| match points.iter().position(|o| o.fuzzy_eq_eps(q, join)) {
        Some(i) => i,
        None => {
            points.push(q);
            points.len() - 1
        }
    };
    // Each stretch's start and end point.
    let ends: Vec<(usize, usize)> = stretches
        .iter()
        .map(|s| {
            let a = point_of(s.at(0).pos());
            (a, point_of(s.at(s.vertex_count() - 1).pos()))
        })
        .collect();
    let count = points.len();
    let mut alive = vec![true; n];
    loop {
        let (mut going, mut coming) = (vec![0usize; count], vec![0usize; count]);
        for (k, &(a, b)) in ends.iter().enumerate() {
            if alive[k] {
                going[a] += 1;
                coming[b] += 1;
            }
        }
        let mut changed = false;
        for (k, &(a, b)) in ends.iter().enumerate() {
            if alive[k] && (going[b] == 0 || coming[a] == 0) {
                alive[k] = false;
                steps.dead_ends += 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let mut used = vec![false; n];
    let mut out = Vec::new();
    for first in 0..n {
        if !alive[first] || used[first] {
            continue;
        }
        let mut path = vec![first];
        while let Some(&current) = path.last() {
            let at = ends[current].1;
            if let Some(from) = path.iter().position(|&k| ends[k].0 == at) {
                let cycle: Vec<usize> = path.drain(from..).collect();
                for &k in &cycle {
                    used[k] = true;
                }
                match closed_loop(stretches, &cycle, options) {
                    Some(l) => {
                        steps.loops += 1;
                        out.push(l);
                    }
                    None => steps.folds += 1,
                }
                continue;
            }
            let next = (1..n)
                .map(|k| (current + k) % n)
                .find(|&k| alive[k] && !used[k] && ends[k].0 == at);
            match next {
                Some(k) => path.push(k),
                None => break,
            }
        }
    }
    out
}

/// The stretches `cycle` joined into one closed loop; none when it is too
/// small for a tool ([`FOLD_AREA`]).
fn closed_loop(
    stretches: &[Polyline<f64>],
    cycle: &[usize],
    options: &ShapeOffsetOptions<f64>,
) -> Option<Polyline<f64>> {
    let mut l = Polyline::new();
    for &k in cycle {
        l.extend_remove_repeat(&stretches[k], options.pos_equal_eps);
    }
    let n = l.vertex_count();
    if n > 2
        && l.at(0)
            .pos()
            .fuzzy_eq_eps(l.at(n - 1).pos(), options.slice_join_eps)
    {
        l.remove_last();
    }
    if l.vertex_count() < 2 {
        return None;
    }
    l.set_is_closed(true);
    (l.area().abs() >= FOLD_AREA).then_some(l)
}

/// The region's walls and islands, segment by segment, indexed by their
/// bounds for the distance from a point.
struct Walls {
    segments: Vec<Segment>,
    index: Option<StaticAABB2DIndex<f64>>,
}

impl Walls {
    fn of(region: &Region) -> Walls {
        let segments: Vec<Segment> = std::iter::once(&region.outer)
            .chain(region.islands.iter())
            .flat_map(|c| c.segments())
            .collect();
        let mut builder = StaticAABB2DIndexBuilder::new(segments.len());
        for s in &segments {
            let (lo, hi) = segment_bounds(s);
            builder.add(lo[0], lo[1], hi[0], hi[1]);
        }
        Walls {
            index: builder.build().ok(),
            segments,
        }
    }

    /// The distance from `p` to the nearest wall or island, `reach` when
    /// none is nearer.
    fn distance(&self, p: [f64; 2], reach: f64) -> f64 {
        let near = |i: usize| seg_distance(&self.segments[i], p);
        let found = match &self.index {
            Some(index) => index
                .query(p[0] - reach, p[1] - reach, p[0] + reach, p[1] + reach)
                .into_iter()
                .map(near)
                .fold(f64::INFINITY, f64::min),
            None => (0..self.segments.len())
                .map(near)
                .fold(f64::INFINITY, f64::min),
        };
        found.min(reach)
    }
}

/// A segment's bounds: an arc's own ([`seg_bounds`]), not its whole
/// circle's (mitcad#5987: round islands drawn in thousands of arcs a few
/// micrometres long gave every arc the island's box, and every point near
/// the island was measured against all of them).
fn segment_bounds(s: &Segment) -> ([f64; 2], [f64; 2]) {
    seg_bounds(s)
}

/// Checks a pocket's toolpath against its region (mitcad#5747): below
/// `top` every point of its cutting moves, lines and arcs along their whole
/// length, is inside the region and at least `wall` (the tool's radius and
/// the stock to leave, less [`CLEARANCE_TOLERANCE`]) from its walls and
/// islands; no rapid move runs sideways below `top` or down into the
/// material. Refused in words at the first place where it does not.
pub(crate) fn check_clearance(
    region: &Region,
    wall: f64,
    top: f64,
    path: &Toolpath,
) -> Result<(), CamError> {
    let mut walk = Walk {
        region,
        walls: Walls::of(region),
        least: wall - CLEARANCE_TOLERANCE.min(wall * 0.5),
        reach: 2.0 * wall + 1.0,
        top,
        in_material: false,
    };
    let mut at: Option<[f64; 3]> = None;
    for m in &path.moves {
        let to = m.to();
        let Some(from) = at else {
            at = Some(to);
            continue;
        };
        match m {
            Move::Rapid { .. } => {
                let sideways = (to[0] - from[0]).hypot(to[1] - from[1]) > 1e-6;
                let down_into = walk.below(to[2]) && to[2] < from[2] - 1e-9;
                if (sideways && (walk.below(from[2]) || walk.below(to[2]))) || down_into {
                    let place = if walk.below(from[2]) { from } else { to };
                    return Err(CamError::new(RAPID_IN_THE_MATERIAL).placed_at(place));
                }
                walk.in_material = false;
            }
            Move::Line { .. } | Move::Arc { .. } => {
                let mut points = vec![from];
                points.extend(move_points(from, m, 1e-4));
                for pair in points.windows(2) {
                    walk.along(pair[0], pair[1])?;
                }
            }
        }
        at = Some(to);
    }
    Ok(())
}

/// The check's walk along the cuts.
struct Walk<'a> {
    region: &'a Region,
    walls: Walls,
    /// The nearest a cut may come to a wall or an island.
    least: f64,
    /// How far round a point walls are looked for.
    reach: f64,
    top: f64,
    /// The tool is below the top, its being inside the region checked
    /// since it went down there.
    in_material: bool,
}

impl Walk<'_> {
    fn below(&self, z: f64) -> bool {
        z < self.top - 1e-6
    }

    /// Checks the straight piece from `a` to `b`: its points no farther
    /// apart than the room they have from the walls (the distance changes
    /// no faster than the tool moves), so that nothing between them comes
    /// nearer than the step allows, and never past an outline unseen.
    fn along(&mut self, a: [f64; 3], b: [f64; 3]) -> Result<(), CamError> {
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut s = 0.0;
        loop {
            let t = if len > 1e-12 {
                (s / len).min(1.0)
            } else if s > 0.0 {
                1.0
            } else {
                0.0
            };
            let p = [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ];
            let step = self.point(p)?;
            if t >= 1.0 {
                return Ok(());
            }
            s += if len > 1e-12 { step } else { 1.0 };
        }
    }

    /// Checks one point; the step to the next.
    fn point(&mut self, p: [f64; 3]) -> Result<f64, CamError> {
        // The smallest step, under the least room, so that no step passes
        // over an outline.
        let fine = STEP.min(self.least * 0.5).max(1e-4);
        if !self.below(p[2]) {
            self.in_material = false;
            return Ok(fine);
        }
        let xy = [p[0], p[1]];
        if !self.in_material {
            if !inside_region(self.region, xy) {
                return Err(CamError::new(CUTS_INTO_AN_ISLAND).placed_at(p));
            }
            self.in_material = true;
        }
        let d = self.walls.distance(xy, self.reach);
        if d < self.least {
            return Err(CamError::new(CUTS_INTO_AN_ISLAND).placed_at(p));
        }
        Ok((d - self.least).max(fine))
    }
}
