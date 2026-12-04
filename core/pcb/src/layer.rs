// SPDX-License-Identifier: MIT
//! A side's copper or silkscreen made ready for its thin body
//! (mitcad#3006): the corners where two outlines meet made one point, the
//! holes drilled through the side taken out of each outline, and a point
//! inside what is left of each, by which the body made of them is checked.

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use crate::board::Drill;
use crate::geom::{Area, Loop, P2, Seg, add, angle_of, dist, scale, sub, unit};
use crate::text::Knockout;

/// Corners of different outlines closer than this (mm) are made one point
/// ([`snap_corners`]). The file's coordinates are whole nanometres; a
/// band's corners are computed from its track's direction or from the
/// centre of its arc, fitted through three such points, so the corners of
/// two tracks that meet in a bend (a straight track and the arc track
/// rounding its corner) lie some 1e-7 mm apart: just farther than the
/// geometry kernel takes as one point, and near enough that its union of
/// the copper lost whole tracks. Far below any clearance a board keeps.
pub const CORNER_SNAP: f64 = 1e-4;

/// How far a point may lie off an arc's circle and still end it (mm).
const ON_CIRCLE: f64 = 1e-9;

/// How near a hole's edge may come to an outline's edges (mm) and the hole
/// still be one of the outline's own (it lies in it) or apart from it;
/// nearer, it is cut out of the outline's body.
const HOLE_MARGIN: f64 = 1e-3;

/// The spacing of the points along a hole's edge measured against an
/// outline's curves (mm): half the margin, so that edges that cross are
/// always found within it.
const FINE_STEP: f64 = HOLE_MARGIN / 2.0;

/// How far arcs and circles may lie from the polygons that stand for them
/// in containment and in the search for a point inside (mm).
const POLYGON_SAG: f64 = 1e-5;

/// How deep inside its outline a point must lie to check it by (mm).
const PROBE_DEPTH: f64 = 1e-3;

/// One outline of a side's copper or silkscreen, for its thin body.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerPart {
    /// The outline, with the holes that lie wholly inside it as holes of
    /// its own.
    pub area: Area,
    /// The outlines of the holes that cross its edge, to be cut out of the
    /// body made of it.
    pub cut_by: Vec<Area>,
    /// A point inside what is left of it, as deep as one is found; none
    /// for a sliver thinner than [`PROBE_DEPTH`] twice.
    pub probe: Option<P2>,
    /// A knockout text's letters, to be cut out of the body made of its
    /// box (mitcad#3141); none for other outlines.
    pub knocked_out: Vec<Area>,
}

/// The outlines of one side (`copper` or `silkscreen`, their corners made
/// one point already) with the `holes` drilled through it taken out: a
/// hole that lies wholly inside an outline becomes a hole of it, a hole
/// that crosses an outline's edge is to be cut out of its body, and an
/// outline that lies wholly inside a hole is left out. Each with a point
/// inside what is left of it.
pub fn layer_parts(areas: Vec<Area>, holes: &[Drill]) -> Vec<LayerPart> {
    let outlines: Vec<Area> = holes.iter().map(Drill::area).collect();
    areas
        .into_iter()
        .filter_map(|area| drilled_part(area, Vec::new(), holes, &outlines))
        .collect()
}

/// [`layer_parts`] of knockout texts' boxes (mitcad#3141): each box with
/// the holes taken out as an outline's are, its letters to be cut out of
/// its body, its point inside off the letters.
pub fn knockout_parts(knockouts: Vec<Knockout>, holes: &[Drill]) -> Vec<LayerPart> {
    let outlines: Vec<Area> = holes.iter().map(Drill::area).collect();
    knockouts
        .into_iter()
        .filter_map(|k| drilled_part(k.area, k.letters, holes, &outlines))
        .collect()
}

/// One outline with the holes (`outlines`: the holes' own) taken out, and
/// `knocked_out` to be cut out of it; None when a hole covers it.
fn drilled_part(
    area: Area,
    knocked_out: Vec<Area>,
    holes: &[Drill],
    outlines: &[Area],
) -> Option<LayerPart> {
    let [lo, hi] = area.outer.bounds();
    let mut own = area;
    let mut cut_by = Vec::new();
    for (drill, outline) in holes.iter().zip(outlines) {
        // (The bounds are of points along the arcs: an arc of a large
        // radius may bulge past them by a little.)
        let (c, r) = (drill.center, drill.reach() + 0.1);
        if c[0] + r < lo[0] || c[0] - r > hi[0] || c[1] + r < lo[1] || c[1] - r > hi[1] {
            continue;
        }
        match relation(&own, &outline.outer, c, drill.reach()) {
            Relation::Apart => {}
            Relation::Inside => own.holes.push(outline.outer.clone()),
            Relation::Covers => return None,
            Relation::Crosses => cut_by.push(outline.clone()),
        }
    }
    let removed: Vec<Area> = cut_by.iter().chain(&knocked_out).cloned().collect();
    let probe = probe(&own, &removed);
    Some(LayerPart {
        area: own,
        cut_by,
        probe,
        knocked_out,
    })
}

/// The corners of different outlines that lie within [`CORNER_SNAP`] of
/// each other made one point: a corner whose two curves can end at the
/// other point (lines and Bézier curves, an arc whose circle passes
/// through it) moves there. Where a track meets another at its end, both
/// bands' round ends lie on one circle about that end, so a straight
/// band's corner moves along it onto the arc band's, whose corner also
/// ends the arc's sides and stays.
pub(crate) fn snap_corners(areas: &mut [Area]) {
    #[derive(Clone, Copy)]
    struct Corner {
        area: usize,
        lp: usize,
        seg: usize,
    }
    let mut corners = Vec::new();
    for (a, area) in areas.iter().enumerate() {
        for (l, lp) in loops(area).enumerate() {
            if lp.segs.len() >= 2 && lp.segs.iter().all(|s| s.ends().is_some()) {
                corners.extend((0..lp.segs.len()).map(|seg| Corner {
                    area: a,
                    lp: l,
                    seg,
                }));
            }
        }
    }
    let at = |areas: &[Area], c: Corner| -> P2 {
        loop_at(&areas[c.area], c.lp).segs[c.seg]
            .ends()
            .expect("corners have ends")
            .0
    };
    let cell = |p: P2| -> (i64, i64) {
        (
            (p[0] / CORNER_SNAP).floor() as i64,
            (p[1] / CORNER_SNAP).floor() as i64,
        )
    };
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, c) in corners.iter().enumerate() {
        grid.entry(cell(at(&*areas, *c))).or_default().push(i);
    }
    // A corner made one point with another stays there: it moves no more.
    let mut settled = vec![false; corners.len()];
    for (i, &ci) in corners.iter().enumerate() {
        let p = at(&*areas, ci);
        let (cx, cy) = cell(p);
        // The nearest corner of another outline (a corner moves by less
        // than CORNER_SNAP, so two cells around its first one hold it).
        let mut best: Option<(f64, usize)> = None;
        for dx in -2..=2 {
            for dy in -2..=2 {
                let Some(list) = grid.get(&(cx + dx, cy + dy)) else {
                    continue;
                };
                for &j in list {
                    if corners[j].area == ci.area {
                        continue;
                    }
                    let d = dist(p, at(&*areas, corners[j]));
                    let nearer = match best {
                        None => true,
                        Some((bd, bj)) => d < bd || (d == bd && j < bj),
                    };
                    if d > 0.0 && d < CORNER_SNAP && nearer {
                        best = Some((d, j));
                    }
                }
            }
        }
        let Some((_, j)) = best else {
            continue;
        };
        let cj = corners[j];
        let q = at(&*areas, cj);
        if !settled[i] && movable(loop_at(&areas[ci.area], ci.lp), ci.seg, q) {
            move_corner(loop_at_mut(&mut areas[ci.area], ci.lp), ci.seg, q);
        } else if !settled[j] && movable(loop_at(&areas[cj.area], cj.lp), cj.seg, p) {
            move_corner(loop_at_mut(&mut areas[cj.area], cj.lp), cj.seg, p);
        } else {
            continue;
        }
        settled[i] = true;
        settled[j] = true;
    }
}

/// Whether the corner at the start of curve `seg` can move to `q`: both
/// its curves can end there and keep a length.
fn movable(lp: &Loop, seg: usize, q: P2) -> bool {
    let n = lp.segs.len();
    let p = lp.segs[seg].ends().expect("corners have ends").0;
    let ends_at = |s: &Seg, other_end: P2| match s {
        Seg::Line { .. } | Seg::Bezier { .. } => dist(other_end, q) > 1e-9,
        Seg::Arc { center, .. } => {
            (dist(*center, q) - dist(*center, p)).abs() <= ON_CIRCLE && dist(other_end, q) > 1e-9
        }
        Seg::Circle { .. } => false,
    };
    let before = &lp.segs[(seg + n - 1) % n];
    let after = &lp.segs[seg];
    let (Some((before_start, _)), Some((_, after_end))) = (before.ends(), after.ends()) else {
        return false;
    };
    ends_at(before, before_start) && ends_at(after, after_end)
}

/// The corner at the start of curve `seg` moved to `q`.
fn move_corner(lp: &mut Loop, seg: usize, q: P2) {
    let n = lp.segs.len();
    match &mut lp.segs[(seg + n - 1) % n] {
        Seg::Line { end, .. } | Seg::Arc { end, .. } => *end = q,
        Seg::Bezier { points } => points[3] = q,
        Seg::Circle { .. } => {}
    }
    match &mut lp.segs[seg] {
        Seg::Line { start, .. } | Seg::Arc { start, .. } => *start = q,
        Seg::Bezier { points } => points[0] = q,
        Seg::Circle { .. } => {}
    }
}

/// An area's loops: its outer loop, then its holes.
fn loops(area: &Area) -> impl Iterator<Item = &Loop> {
    std::iter::once(&area.outer).chain(&area.holes)
}

fn loop_at(area: &Area, l: usize) -> &Loop {
    if l == 0 {
        &area.outer
    } else {
        &area.holes[l - 1]
    }
}

fn loop_at_mut(area: &mut Area, l: usize) -> &mut Loop {
    if l == 0 {
        &mut area.outer
    } else {
        &mut area.holes[l - 1]
    }
}

/// How a hole lies to an outline.
enum Relation {
    /// Apart from its material (beside it, or inside one of its holes).
    Apart,
    /// Wholly in its material, its edge clear of the outline's.
    Inside,
    /// The outline lies wholly inside the hole.
    Covers,
    /// Their edges cross or come within [`HOLE_MARGIN`].
    Crosses,
}

/// How the hole `hole` (around `center`, within `reach`) lies to `area`.
fn relation(area: &Area, hole: &Loop, center: P2, reach: f64) -> Relation {
    // The outline's curves that may come near the hole's edge.
    let near: Vec<&Seg> = loops(area)
        .flat_map(|l| &l.segs)
        .filter(|s| seg_distance(s, center) <= reach + HOLE_MARGIN)
        .collect();
    let edge = fine_points(hole);
    if !near.is_empty()
        && edge
            .iter()
            .any(|p| near.iter().any(|s| seg_distance(s, *p) <= HOLE_MARGIN))
    {
        return Relation::Crosses;
    }
    // Their edges are apart: the hole lies wholly in the material, wholly
    // outside it, or around the whole outline.
    let Some(on_hole) = edge.first().copied() else {
        return Relation::Apart;
    };
    if in_material(area, on_hole) {
        return Relation::Inside;
    }
    let on_outline = polygon(&area.outer).first().copied();
    if on_outline.is_some_and(|p| polygon_contains(&polygon(hole), p)) {
        Relation::Covers
    } else {
        Relation::Apart
    }
}

/// Whether `p` lies inside the area's outer loop and outside its holes.
fn in_material(area: &Area, p: P2) -> bool {
    polygon_contains(&polygon(&area.outer), p)
        && !area.holes.iter().any(|h| polygon_contains(&polygon(h), p))
}

/// The distance from `p` to the curve.
fn seg_distance(s: &Seg, p: P2) -> f64 {
    match s {
        Seg::Line { start, end } => line_distance(*start, *end, p),
        Seg::Arc {
            center, start, end, ..
        } => {
            let r = dist(*center, *start);
            let sweep = s.sweep();
            let a0 = angle_of(sub(*start, *center));
            let a = angle_of(sub(p, *center));
            let along = if sweep >= 0.0 {
                (a - a0).rem_euclid(TAU)
            } else {
                (a0 - a).rem_euclid(TAU)
            };
            if along <= sweep.abs() {
                (dist(*center, p) - r).abs()
            } else {
                dist(p, *start).min(dist(p, *end))
            }
        }
        Seg::Circle { center, radius } => (dist(*center, p) - radius).abs(),
        Seg::Bezier { .. } => {
            let mut points = Vec::new();
            s.sample(&mut points);
            if let Some((_, end)) = s.ends() {
                points.push(end);
            }
            points
                .windows(2)
                .map(|w| line_distance(w[0], w[1], p))
                .fold(f64::INFINITY, f64::min)
        }
    }
}

fn line_distance(a: P2, b: P2, p: P2) -> f64 {
    let d = sub(b, a);
    let length2 = d[0] * d[0] + d[1] * d[1];
    if length2 <= 0.0 {
        return dist(a, p);
    }
    let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / length2).clamp(0.0, 1.0);
    dist(add(a, scale(d, t)), p)
}

/// Points along the loop's curves no farther apart than [`FINE_STEP`].
fn fine_points(l: &Loop) -> Vec<P2> {
    let mut out = Vec::new();
    for s in &l.segs {
        match s {
            Seg::Line { start, end } => {
                let n = ((dist(*start, *end) / FINE_STEP).ceil() as usize).max(1);
                for i in 0..n {
                    out.push(add(*start, scale(sub(*end, *start), i as f64 / n as f64)));
                }
            }
            Seg::Arc { center, start, .. } => {
                let r = dist(*center, *start);
                let a0 = angle_of(sub(*start, *center));
                let sweep = s.sweep();
                let n = (((sweep.abs() * r) / FINE_STEP).ceil() as usize).max(1);
                for i in 0..n {
                    out.push(add(
                        *center,
                        scale(unit(a0 + sweep * i as f64 / n as f64), r),
                    ));
                }
            }
            Seg::Circle { center, radius } => {
                let n = ((TAU * radius / FINE_STEP).ceil() as usize).max(8);
                for i in 0..n {
                    out.push(add(
                        *center,
                        scale(unit(TAU * i as f64 / n as f64), *radius),
                    ));
                }
            }
            Seg::Bezier { points } => {
                let length: f64 = points.windows(2).map(|w| dist(w[0], w[1])).sum();
                let n = ((length / FINE_STEP).ceil() as usize).max(16);
                for i in 0..n {
                    out.push(bezier_at(points, i as f64 / n as f64));
                }
            }
        }
    }
    out
}

fn bezier_at(p: &[P2; 4], t: f64) -> P2 {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    let mut out = [0.0; 2];
    for (wi, pi) in w.iter().zip(p) {
        out[0] += wi * pi[0];
        out[1] += wi * pi[1];
    }
    out
}

/// The angle (radians) between points of a polygon along an arc of radius
/// `r` that keeps it within [`POLYGON_SAG`] of the arc.
fn polygon_step(r: f64) -> f64 {
    if r <= POLYGON_SAG {
        return PI / 16.0;
    }
    (2.0 * (1.0 - POLYGON_SAG / r).acos()).min(PI / 16.0)
}

/// The loop as a polygon: its lines' corners, points along its arcs and
/// circles within [`POLYGON_SAG`], and along its Bézier curves.
fn polygon(l: &Loop) -> Vec<P2> {
    let mut out = Vec::new();
    for s in &l.segs {
        match s {
            Seg::Line { start, .. } => out.push(*start),
            Seg::Arc { center, start, .. } => {
                let r = dist(*center, *start);
                let a0 = angle_of(sub(*start, *center));
                let sweep = s.sweep();
                let n = ((sweep.abs() / polygon_step(r)).ceil() as usize).max(2);
                for i in 0..n {
                    out.push(add(
                        *center,
                        scale(unit(a0 + sweep * i as f64 / n as f64), r),
                    ));
                }
            }
            Seg::Circle { center, radius } => {
                let n = ((TAU / polygon_step(*radius)).ceil() as usize).max(32);
                for i in 0..n {
                    out.push(add(
                        *center,
                        scale(unit(TAU * i as f64 / n as f64), *radius),
                    ));
                }
            }
            Seg::Bezier { points } => {
                for i in 0..64 {
                    out.push(bezier_at(points, f64::from(i) / 64.0));
                }
            }
        }
    }
    out
}

fn polygon_contains(poly: &[P2], p: P2) -> bool {
    let n = poly.len();
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if x > p[0] {
                inside = !inside;
            }
        }
    }
    inside
}

/// Where a line at `level` across the polygon (along x when `along` is 0,
/// at that y; along y when 1, at that x) lies inside it, as intervals.
fn inside_along(poly: &[P2], along: usize, level: f64) -> Vec<(f64, f64)> {
    let across = 1 - along;
    let n = poly.len();
    let mut at = Vec::new();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[across] > level) != (b[across] > level) {
            at.push(
                a[along] + (level - a[across]) / (b[across] - a[across]) * (b[along] - a[along]),
            );
        }
    }
    at.sort_by(f64::total_cmp);
    at.as_chunks::<2>()
        .0
        .iter()
        .map(|[s, e]| (*s, *e))
        .filter(|(s, e)| e > s)
        .collect()
}

/// The intervals of `from` less those of `less`.
fn less(from: Vec<(f64, f64)>, less: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut out = from;
    for &(ls, le) in less {
        let mut next = Vec::with_capacity(out.len() + 1);
        for (s, e) in out {
            if le <= s || ls >= e {
                next.push((s, e));
                continue;
            }
            if ls > s {
                next.push((s, ls));
            }
            if le < e {
                next.push((le, e));
            }
        }
        out = next;
    }
    out
}

/// A point inside the area less the cut outlines, as far from their edges
/// as found: the middles of where lines across it at even steps (along x
/// and along y) lie inside, the deepest of them. None when none lies
/// [`PROBE_DEPTH`] inside.
fn probe(area: &Area, cut_by: &[Area]) -> Option<P2> {
    let outer = polygon(&area.outer);
    let removed: Vec<Vec<P2>> = area
        .holes
        .iter()
        .chain(cut_by.iter().map(|a| &a.outer))
        .map(polygon)
        .collect();
    let edges: Vec<&Seg> = loops(area)
        .chain(cut_by.iter().map(|a| &a.outer))
        .flat_map(|l| &l.segs)
        .collect();
    let [lo, hi] = area.outer.bounds();
    let mut best: Option<(f64, P2)> = None;
    for along in 0..2 {
        let across = 1 - along;
        for k in 1..8 {
            let level = lo[across] + (hi[across] - lo[across]) * f64::from(k) / 8.0;
            let mut inside = inside_along(&outer, along, level);
            for poly in &removed {
                inside = less(inside, &inside_along(poly, along, level));
            }
            for (s, e) in inside {
                let mut p = [0.0; 2];
                p[along] = (s + e) / 2.0;
                p[across] = level;
                let depth = edges
                    .iter()
                    .map(|seg| seg_distance(seg, p))
                    .fold(f64::INFINITY, f64::min);
                if best.is_none_or(|(d, _)| depth > d) {
                    best = Some((depth, p));
                }
            }
        }
    }
    best.filter(|(d, _)| *d >= PROBE_DEPTH).map(|(_, p)| p)
}
