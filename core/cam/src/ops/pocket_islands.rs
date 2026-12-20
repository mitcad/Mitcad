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
//! What comes out is then checked as the tool will cut it
//! ([`check_clearance`]): every cutting move below the pocket's top, lines
//! and arcs along their whole length, stays inside the region and the
//! tool's radius plus the stock to leave from every wall and island (each
//! outline as it was given, so overlapping ones count by the area they
//! cover together), and no rapid move runs sideways below the top or down
//! into it. A toolpath that does not keep to that is refused at the first
//! place where it does not, never cut.

use cavalier_contours::polyline::{
    BooleanOp, BooleanResultInfo, PlineSource, PlineSourceMut, Polyline,
};
use cavalier_contours::shape_algorithms::Shape;
use cavalier_contours::static_aabb2d_index::{StaticAABB2DIndex, StaticAABB2DIndexBuilder};

use crate::CamError;
use crate::geom::{Region, Segment};
use crate::ops::path::{inside_region, seg_distance};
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
    let outer = region.outer.oriented(true).to_pline();
    let originals: Vec<Polyline<f64>> = region
        .islands
        .iter()
        .map(|i| i.oriented(true).to_pline())
        .collect();
    let Some(islands) = merged(&originals) else {
        let mut plines = vec![outer];
        plines.extend(region.islands.iter().map(|i| i.oriented(false).to_pline()));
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

/// A segment's bounds: an arc's those of its whole circle.
fn segment_bounds(s: &Segment) -> ([f64; 2], [f64; 2]) {
    match s.arc {
        Some((c, _)) => {
            let r = (s.start[0] - c[0]).hypot(s.start[1] - c[1]);
            ([c[0] - r, c[1] - r], [c[0] + r, c[1] + r])
        }
        None => (
            [s.start[0].min(s.end[0]), s.start[1].min(s.end[1])],
            [s.start[0].max(s.end[0]), s.start[1].max(s.end[1])],
        ),
    }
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
