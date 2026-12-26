// SPDX-License-Identifier: MIT
//! Offset pocketing: a region (an outline with islands) is cleared down
//! to its floor by loops of the tool center at equal offsets from the
//! walls, from the middle outwards, so that every loop but the first cuts
//! at most the stepover. The last loop is the wall's (the tool radius
//! plus the stock to leave from it).
//!
//! Coverage: two loops `stepover` apart leave a flat floor between them
//! while `stepover` is at most the width the tool's end cuts flat (its
//! diameter for a flat end mill, the diameter less twice the corner
//! radius for a bull nose: wider loops leave ridges up to the corner
//! radius high, mitcad#2591); at a corner of angle `a` the loops are
//! `stepover / sin(a / 2)` apart along its bisector, so the default
//! stepover (40 % of that width) clears corners down to about 47 degrees.
//! When the next loop at a full stepover vanishes, loops at a quarter of
//! that width follow until nothing is left farther than that from the
//! last one: the middle is cleared too. The walls and islands keep the
//! tool's outside radius (and the stock to leave) whatever its end.

use cavalier_contours::core::math::Vector2;
use cavalier_contours::polyline::{PlineSource, Polyline};
use cavalier_contours::shape_algorithms::Shape;
use serde::{Deserialize, Serialize};

use super::adaptive::{Adaptive, adaptive_pocket_in};
use super::contour::{FinishingPasses, FinishingStepdowns, finer_levels, shape_loops};
use super::entry::{Entry, EntrySpace, enter};
use super::path::{self, Path};
use super::{Depths, Direction, Heights, check_mill};
use crate::CamError;
use crate::geom::{Contour, POS_EPS, Region};
use crate::tool::{Cutting, Tool, ToolShape, fmt_mm};
use crate::toolpath::{PathBuilder, Toolpath};

/// The distance between a pocket's loops when it sets none, as a share of
/// the width the tool's end cuts flat (3D roughing's pockets: of its
/// diameter); the operation panels show it (mitcad#2813).
pub const DEFAULT_STEPOVER_SHARE: f64 = 0.4;

/// A pocket operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PocketOp {
    pub region: Region,
    /// The distance between loops (mm); at most the width the tool's end
    /// cuts flat ([`Tool::flat_width`]). `None`: 40 % of that width.
    #[serde(default)]
    pub stepover: Option<f64>,
    #[serde(default)]
    pub direction: Direction,
    pub depths: Depths,
    pub heights: Heights,
    /// Material left on the walls and islands (mm).
    #[serde(default)]
    pub stock_to_leave: f64,
    pub cutting: Cutting,
    /// How the tool goes down where a cut starts in the material.
    #[serde(default)]
    pub entry: Entry,
    /// Clear with an engagement-limited path instead of the offset
    /// loops (`stepover` is then not used).
    #[serde(default)]
    pub adaptive: Option<Adaptive>,
    /// The walls as their own passes (Finishing Passes, Finish
    /// Feedrate, Repeat Finishing Pass, Finishing Overlap); none: the last
    /// roughing loop is the wall's.
    #[serde(flatten)]
    pub finish: PocketFinishing,
}

/// A pocket's finishing: the walls' passes after the roughing loops, with
/// the side of the tool. Left out, the toolpath is the one made before.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PocketFinishing {
    /// Finishing Passes: `passes` loops round the walls,
    /// `stepover` apart, the last at the wall; the roughing loops stop
    /// `passes × stepover` short of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finishing: Option<FinishingPasses>,
    /// Finish Feedrate: the wall loops' feed (mm/min); none: the
    /// cutting feed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish_feed: Option<f64>,
    /// Repeat Finishing Pass: round each wall a second time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeat_finishing: bool,
    /// Finishing Overlap: how far each wall loop runs on past its
    /// start (mm), so the start leaves no mark.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub finishing_overlap: f64,
    /// Finishing Stepdowns and Finishing Stepdown: the last
    /// depths finer, those above even at the step down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finishing_stepdowns: Option<FinishingStepdowns>,
    /// Order by Step: the roughing at every depth, then each
    /// finishing pass down through every depth; off, each depth roughed
    /// and finished before the next.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub order_by_step: bool,
    /// Stock Contours: the stock's outline in the work plane (its
    /// lowest and highest corner). The region's outer outline is then
    /// open: the area round its islands out to the stock is cleared from
    /// the outside in ([`super::pocket_outside`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_contours: Option<[[f64; 2]; 2]>,
    /// With `stock_contours`: how much farther outside the stock the tool
    /// comes down and the outermost cuts start (Stock Offset,
    /// mm); none, 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stock_offset: Option<f64>,
    /// Predrill Positions of an adaptive clearing: where a hole is drilled
    /// for the tool to go down, trusted. A closed area with one in it is
    /// gone down into there, straight, at the plunge feed, and cleared from
    /// there out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub predrill: Vec<[f64; 2]>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl PocketFinishing {
    /// The finishing passes and their stepover, (0, 0) without; refused in
    /// words when out of range.
    pub(crate) fn passes(&self) -> Result<(u32, f64), CamError> {
        if !self.finish_feed.is_none_or(|f| f.is_finite() && f > 0.0) {
            return Err(CamError::new("The finish feedrate must be more than zero."));
        }
        if !(self.finishing_overlap.is_finite() && self.finishing_overlap >= 0.0) {
            return Err(CamError::new("The finishing overlap must be zero or more."));
        }
        let Some(f) = self.finishing else {
            return Ok((0, 0.0));
        };
        if !(1..=100).contains(&f.passes) {
            return Err(CamError::new("A pocket has 1 to 100 finishing passes."));
        }
        if !(f.stepover.is_finite() && f.stepover > 0.0) {
            return Err(CamError::new(
                "The finishing passes' stepover must be more than zero.",
            ));
        }
        Ok((f.passes, f.stepover))
    }
}

impl PocketOp {
    /// The distance between the loops of the pocket: its stepover, or 40 %
    /// of the width the tool's end cuts flat.
    pub fn stepover_for(&self, tool: &Tool) -> f64 {
        self.stepover_across(tool.flat_width())
    }

    /// The distance between loops spaced for a floor `width` wide under
    /// the tool ([`Room::width`]).
    fn stepover_across(&self, width: f64) -> f64 {
        self.stepover.unwrap_or(width * DEFAULT_STEPOVER_SHARE)
    }
}

/// A tool whose end has no flat (a bull nose whose corner radius is its
/// whole radius) cannot clear a pocket's floor, as a ball end mill cannot
/// (mitcad#2591); the others without a flat refused in [`check_mill`]'s
/// words.
pub(crate) fn check_flat_end(tool: &Tool) -> Result<(), CamError> {
    // A corner radius beyond the radius is the tool's own error.
    tool.validate().map_err(CamError::new)?;
    if tool.flat_width() > 1e-6 {
        return Ok(());
    }
    let message = if matches!(tool.shape, ToolShape::BullNose { .. }) {
        "The operation needs an end mill with a flat end; this bull nose's corner radius is its \
         whole radius, so its end is round like a ball end mill's."
    } else {
        "The operation needs a flat or bull nose end mill; this tool's end is not flat."
    };
    Err(CamError::new(message))
}

/// Where a pocket's tool center may go: inside `region` and at least
/// `clear` from its outlines. A pocket's own is its region with the
/// tool's radius and the stock to leave kept from the walls ([`Room::of`]);
/// 3D roughing gives the area its center may go at a level itself, kept a
/// margin from its edges, so that the boundary's islands and inward
/// corners hold however narrow they are next to the tool (mitcad#1829).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Room<'a> {
    pub region: &'a Region,
    pub clear: f64,
    /// The width of floor the tool cuts flat, which spaces the loops: a
    /// pocket's is the tool's flat width (mitcad#2591); 3D roughing, which
    /// takes the tool as its cylinder, gives the diameter.
    pub width: f64,
    /// Rest machining: what operations before cut of the floor.
    pub rest: Option<&'a super::adaptive::Rest>,
    /// Where an area too small for the tool is told, and left for a smaller
    /// one; without it such an area refuses the pocket.
    pub left: Option<&'a Left>,
}

/// What is told of a 3D level's pockets: the places of areas left uncut, as
/// too small for the tool, and how far a cut goes over the load.
#[derive(Debug, Default)]
pub(crate) struct Left {
    places: std::sync::Mutex<Vec<Spot>>,
    /// Places a cut was left out at, as it would go well over the load.
    tight: std::sync::Mutex<Vec<Spot>>,
    over: std::sync::Mutex<f64>,
    /// The smallest cutting radius taken in place of the one asked for.
    radius: std::sync::Mutex<Option<f64>>,
}

/// A place left uncut, with the box of the part of the tool's room it is
/// in where that is known: a plan tried from another start tells another
/// place of it.
type Spot = ([f64; 3], Option<[[f64; 2]; 2]>);

impl Left {
    /// The most a cut may go over the load, a share of it, where no plan
    /// within it is found: a little is told, more is refused.
    pub(crate) const MOST_OVER: f64 = 0.3;

    pub(crate) fn add(&self, at: [f64; 3]) {
        self.add_spot((at, None));
    }

    /// `at`, in the part of the tool's room `walls` round it.
    pub(crate) fn add_in(&self, at: [f64; 3], walls: &Shape<f64>) {
        let v = Vector2::new(at[0], at[1]);
        let part = walls
            .ccw_plines
            .iter()
            .filter_map(|p| {
                let away = match p.polyline.winding_number(v) {
                    0 => p.polyline.closest_point(v, 1e-9)?.distance,
                    _ => 0.0,
                };
                Some((away, p.polyline.extents()?))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, b)| [[b.min_x, b.min_y], [b.max_x, b.max_y]]);
        self.add_spot((at, part));
    }

    fn add_spot(&self, spot: Spot) {
        self.places
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(spot);
    }

    /// A cut at `at` was left out, as it would go over the load.
    pub(crate) fn add_tight(&self, at: [f64; 3]) {
        self.tight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((at, None));
    }

    /// The places told of so far where a cut was left out, taken off it.
    pub(crate) fn take_tight(&self) -> Vec<[f64; 3]> {
        let mut tight = self
            .tight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        tight.drain(..).map(|(at, _)| at).collect()
    }

    /// A cut taken goes this share of the load over it.
    pub(crate) fn add_over(&self, share: f64) {
        let mut over = self
            .over
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *over = over.max(share);
    }

    /// All that `other` tells too.
    pub(crate) fn add_all(&self, other: &Left) {
        for at in other
            .places
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
        {
            self.add_spot(*at);
        }
        for (at, _) in other
            .tight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
        {
            self.add_tight(*at);
        }
        self.add_over(other.over());
        if let Some(radius) = other.radius() {
            self.add_radius(radius);
        }
    }

    /// A level was cleared with this smaller cutting radius.
    pub(crate) fn add_radius(&self, radius: f64) {
        let mut least = self
            .radius
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *least = Some(least.map_or(radius, |r| r.min(radius)));
    }

    pub(crate) fn radius(&self) -> Option<f64> {
        *self
            .radius
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn over(&self) -> f64 {
        *self
            .over
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The places, the highest first, each told once (a plan is tried more
    /// than once): those of one part of the tool's room on a level, or
    /// within `near` of each other there, together.
    fn spots(told: &std::sync::Mutex<Vec<Spot>>, near: f64) -> Vec<Spot> {
        let mut told = told
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        told.sort_by(|(a, _), (b, _)| {
            b[2].total_cmp(&a[2])
                .then(a[0].total_cmp(&b[0]))
                .then(a[1].total_cmp(&b[1]))
        });
        let mut out: Vec<Spot> = Vec::new();
        for p in told {
            if !out
                .iter()
                .any(|q| (q.0[2] - p.0[2]).abs() < 1e-6 && same_area(q, &p, near))
            {
                out.push(p);
            }
        }
        out
    }

    pub(crate) fn places(&self, near: f64) -> Vec<[f64; 3]> {
        Left::spots(&self.places, near)
            .iter()
            .map(|s| s.0)
            .collect()
    }

    /// The areas as they are seen from above, for the notes: one left on
    /// several levels once, at its highest.
    pub(crate) fn areas(&self, near: f64) -> Vec<[f64; 3]> {
        Left::from_above(&self.places, near)
    }

    /// The places where a cut was left out, as [`Left::areas`].
    pub(crate) fn tight_areas(&self, near: f64) -> Vec<[f64; 3]> {
        Left::from_above(&self.tight, near)
    }

    fn from_above(told: &std::sync::Mutex<Vec<Spot>>, near: f64) -> Vec<[f64; 3]> {
        let mut out: Vec<Spot> = Vec::new();
        for p in Left::spots(told, near) {
            if !out.iter().any(|q| same_area(q, &p, near)) {
                out.push(p);
            }
        }
        out.iter().map(|s| s.0).collect()
    }
}

/// Whether two places left are of one area: each in the other's part of the
/// tool's room, or `near` it.
fn same_area(a: &Spot, b: &Spot, near: f64) -> bool {
    let within = |p: [f64; 3], part: &Option<[[f64; 2]; 2]>| {
        part.is_some_and(|[lo, hi]| (0..2).all(|i| p[i] >= lo[i] - 1e-3 && p[i] <= hi[i] + 1e-3))
    };
    (a.0[0] - b.0[0]).hypot(a.0[1] - b.0[1]) < near || (within(a.0, &b.1) && within(b.0, &a.1))
}

impl<'a> Room<'a> {
    /// The room of a pocket: its region, the tool's radius and the stock
    /// to leave from the walls.
    pub(crate) fn of(op: &'a PocketOp, tool: &Tool) -> Room<'a> {
        Room {
            region: &op.region,
            clear: tool.radius() + op.stock_to_leave,
            width: tool.flat_width(),
            rest: None,
            left: None,
        }
    }
}

/// One loop of the pocket at one depth, with its distance from the walls.
#[derive(Clone, Debug, PartialEq)]
pub struct PocketLoop {
    pub contour: Contour,
    /// The offset from the outlines of the region the tool's center keeps
    /// inside (mm): the pocket's region unless 3D roughing gives its own.
    pub offset: f64,
}

/// The loops of a pocket at one depth in cutting order (the innermost
/// first), each oriented for the operation's direction.
pub fn pocket_loops(op: &PocketOp, tool: &Tool) -> Result<Vec<PocketLoop>, CamError> {
    check_flat_end(tool)?;
    loops_in(op, tool, Room::of(op, tool))
}

/// The pocket's stepover across a floor `width` wide, refused in words
/// when out of range; with the stock to leave checked.
pub(crate) fn checked_stepover(op: &PocketOp, tool: &Tool, width: f64) -> Result<f64, CamError> {
    let stepover = op.stepover_across(width);
    if !(stepover.is_finite() && stepover > 0.0) {
        return Err(CamError::new("The stepover must be more than zero."));
    }
    if stepover > tool.diameter + 1e-9 {
        return Err(CamError::new(
            "The stepover must not be more than the tool's diameter.",
        ));
    }
    if stepover > width + 1e-9 {
        // Loops farther apart than the flat of a bull nose's end leave
        // ridges on the floor between them (mitcad#2591).
        return Err(CamError::new(format!(
            "The stepover must not be more than the flat of the tool's end, {} mm (its diameter \
             less twice its corner radius): wider passes leave ridges on the floor between them.",
            fmt_mm(width)
        )));
    }
    if !(op.stock_to_leave.is_finite() && op.stock_to_leave >= 0.0) {
        return Err(CamError::new("The stock to leave must be zero or more."));
    }
    Ok(stepover)
}

/// The loops of a pocket whose tool center keeps inside `room`.
pub(crate) fn loops_in(
    op: &PocketOp,
    tool: &Tool,
    room: Room,
) -> Result<Vec<PocketLoop>, CamError> {
    op.region.validate().map_err(CamError::new)?;
    room.region.validate().map_err(CamError::new)?;
    let stepover = checked_stepover(op, tool, room.width)?;
    let (passes, finish_step) = op.finish.passes()?;
    let shape = region_shape(room.region);
    let first = room.clear;
    let mut rings: Vec<(f64, Shape<f64>)> = Vec::new();
    // The finishing passes' loops, the wall's first; the roughing loops
    // from beyond the last of them. A finishing loop with no room (a
    // narrow pocket) ends them; the wall's must fit.
    for k in 0..passes {
        let d = first + finish_step * f64::from(k);
        let s = islands::region_offset(&shape, d);
        if is_empty(&s) {
            break;
        }
        rings.push((d, s));
    }
    let mut d = first + finish_step * f64::from(passes);
    // A quarter of the flat width: what is left round the middle is within
    // the flat of the last loop's end.
    let small = room.width * 0.25;
    loop {
        crate::stop::check()?;
        let s = islands::region_offset(&shape, d);
        if is_empty(&s) {
            break;
        }
        rings.push((d, s));
        d += stepover;
    }
    if rings.is_empty() {
        return Err(CamError::new("The tool does not fit into the pocket."));
    }
    // The middle: loops at a quarter of the flat width (half the radius
    // of a flat end mill) until nothing is left beyond the reach of the
    // last one.
    let mut last = rings.last().expect("a ring").0;
    loop {
        crate::stop::check()?;
        let s = islands::region_offset(&shape, last + small);
        if is_empty(&s) || small < POS_EPS {
            break;
        }
        last += small;
        rings.push((last, s));
    }
    // The pocket may fall into parts (a waist narrower than the tool): each
    // part, the area within one of the wall loops, is cleared on its own
    // before the next.
    let walls: Vec<Contour> = rings[0]
        .1
        .ccw_plines
        .iter()
        .map(|p| Contour::from_pline(&p.polyline))
        .collect();
    rings.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut parts: Vec<Vec<PocketLoop>> = vec![Vec::new(); walls.len().max(1)];
    for (offset, s) in &rings {
        // Cutting outwards leaves the material outside each loop round the
        // middle and inside each loop round an island: the shape's own
        // orientations put it on the right (climb).
        for contour in shape_loops(s, false) {
            let probe = contour.vertices[0].pos();
            let part = walls
                .iter()
                .position(|w| w.contains(probe) || on_outline(w, probe))
                .unwrap_or(0);
            let contour = if op.direction == Direction::Conventional {
                contour.reversed()
            } else {
                contour
            };
            parts[part].push(PocketLoop {
                contour,
                offset: *offset,
            });
        }
    }
    Ok(parts.into_iter().flatten().collect())
}

fn on_outline(c: &Contour, p: [f64; 2]) -> bool {
    c.vertices
        .iter()
        .any(|v| (v.x - p[0]).hypot(v.y - p[1]) <= 1e-6)
}

/// The region's outlines as the offsets take them: islands that overlap
/// or nest made one first (mitcad#5747, [`islands::offset_shape`]).
pub(crate) fn region_shape(region: &Region) -> Shape<f64> {
    islands::offset_shape(region)
}

pub(crate) fn is_empty(s: &Shape<f64>) -> bool {
    s.ccw_plines.iter().all(|p| p.polyline.vertex_count() < 2)
}

/// The shape's offset `d` in from its outlines (out where `d` is
/// negative), as every operation that offsets closed outlines takes it:
/// Pocket's rings ([`islands::region_offset`]), which find where pieces
/// cross whatever their length (mitcad#5770, mitcad#5918).
pub(crate) fn shape_offset(shape: &Shape<f64>, d: f64) -> Shape<f64> {
    islands::region_offset(shape, d)
}

/// An open outline's offset `d` to its left (its right where `d` is
/// negative), crossings found as [`shape_offset`] finds them
/// ([`islands::open_offset`], mitcad#5918).
pub(crate) fn open_offset(p: &Polyline<f64>, d: f64) -> Vec<Polyline<f64>> {
    islands::open_offset(p, d)
}

/// Whether the tool center can go straight from `a` to `b` inside the
/// region kept `clear` from its walls (the wall loop's offset less a
/// hair), without crossing any of its outlines.
pub(crate) fn link_inside(allowed: &Shape<f64>, a: [f64; 2], b: [f64; 2]) -> bool {
    let mut seg = Polyline::new();
    cavalier_contours::polyline::PlineSourceMut::add(&mut seg, a[0], a[1], 0.0);
    cavalier_contours::polyline::PlineSourceMut::add(&mut seg, b[0], b[1], 0.0);
    let all = allowed.ccw_plines.iter().chain(allowed.cw_plines.iter());
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let inside = |p: [f64; 2]| {
        let outer = allowed
            .ccw_plines
            .iter()
            .any(|o| Contour::from_pline(&o.polyline).contains(p));
        let hole = allowed
            .cw_plines
            .iter()
            .any(|h| Contour::from_pline(&h.polyline).contains(p));
        outer && !hole
    };
    if !(inside(a) && inside(b) && inside(mid)) {
        return false;
    }
    for p in all {
        let found = seg.find_intersects(&p.polyline);
        if !found.basic_intersects.is_empty() || !found.overlapping_intersects.is_empty() {
            return false;
        }
    }
    true
}

/// Whether a circle of the tool center (`c`, `radius`) stays inside the
/// region and `wall` from its outlines.
pub(crate) fn pocket_fits(region: &Region, wall: f64, c: [f64; 2], radius: f64) -> bool {
    path::inside_region(region, c) && path::region_distance(region, c) >= wall + radius - 1e-6
}

/// The toolpath of a pocket operation.
pub fn pocket(op: &PocketOp, tool: &Tool) -> Result<Toolpath, CamError> {
    check_flat_end(tool)?;
    if let Some(op) = super::adaptive::dev_clip(op)? {
        return pocket_in(&op, tool, Room::of(&op, tool));
    }
    let path = pocket_in(op, tool, Room::of(op, tool))?;
    checked(op, tool, path, op.depths.top)
}

/// The offset loops' toolpath checked against the pocket's region below
/// `top`, the top of its material (mitcad#5747,
/// [`islands::check_clearance`]): refused at the place where it would
/// cut into a wall or an island. Adaptive clearing and Stock Contours,
/// which clear from outside the region's outline, keep their own checks.
fn checked(op: &PocketOp, tool: &Tool, path: Toolpath, top: f64) -> Result<Toolpath, CamError> {
    if op.adaptive.is_none() && op.finish.stock_contours.is_none() {
        islands::check_clearance(&op.region, Room::of(op, tool).clear, top, &path)?;
    }
    Ok(path)
}

/// The toolpath of a pocket whose tool center keeps inside `room`; the
/// operation's region is the material it clears.
pub(crate) fn pocket_in(op: &PocketOp, tool: &Tool, room: Room) -> Result<Toolpath, CamError> {
    if let Some(stock) = op.finish.stock_contours {
        if let Some(a) = &op.adaptive {
            return super::adaptive::adaptive_outside_in(op, tool, a, stock, room.rest);
        }
        return super::pocket_outside::outside_in(op, tool, stock);
    }
    if let Some(a) = &op.adaptive {
        return adaptive_pocket_in(op, tool, a, room);
    }
    check_mill(tool, &op.cutting, &op.depths)?;
    op.heights.validate(op.depths.top)?;
    op.entry.validate()?;
    let levels = finer_levels(op.depths, op.finish.finishing_stepdowns)?;
    let loops = loops_in(op, tool, room)?;
    let stepover = op.stepover_across(room.width);
    let wall = room.clear;
    // What is cut in turn: a depth and its loops. Each depth roughed and
    // finished before the next; by step, the roughing at every depth, then
    // each finishing pass, the outermost first, at every depth.
    let (passes, finish_step) = op.finish.passes()?;
    let pass_of = |l: &PocketLoop| -> Option<u32> {
        let k = ((l.offset - wall) / finish_step).round();
        (passes > 0 && l.offset < wall + finish_step * f64::from(passes) - 1e-9).then_some(k as u32)
    };
    let mut steps: Vec<(usize, Vec<&PocketLoop>)> = Vec::new();
    if op.finish.order_by_step && passes > 0 {
        for li in 0..levels.len() {
            steps.push((li, loops.iter().filter(|l| pass_of(l).is_none()).collect()));
        }
        for k in (0..passes).rev() {
            for li in 0..levels.len() {
                steps.push((li, loops.iter().filter(|l| pass_of(l) == Some(k)).collect()));
            }
        }
    } else {
        for li in 0..levels.len() {
            steps.push((li, loops.iter().collect()));
        }
    }
    let allowed = islands::region_offset(&region_shape(room.region), (wall - 1e-4).max(0.0));
    let feed = op.cutting.feed;
    let fits = |c: [f64; 2], radius: f64| pocket_fits(room.region, wall, c, radius);
    let space = EntrySpace {
        helix_fits: &fits,
        min_ramp: tool.radius(),
        max_helix_step: None,
    };
    let mut b = PathBuilder::new();
    let mut entered = false;
    for (li, group) in steps {
        crate::stop::check()?;
        let z = levels[li];
        let top = if li == 0 {
            op.depths.top
        } else {
            levels[li - 1]
        };
        let mut first = true;
        for l in group {
            let at = b
                .at()
                .map(|p| [p[0], p[1]])
                .unwrap_or(l.contour.vertices[0].pos());
            let c = l.contour.started_near(at);
            let start = c.vertices[0].pos();
            let here = b.at();
            // A short link inside the pocket is cut at the floor: it never
            // crosses more than two stepovers of material and never a wall.
            let linked = !first
                && here.is_some_and(|h| {
                    let gap = (h[0] - start[0]).hypot(h[1] - start[1]);
                    gap <= stepover * 2.0 + POS_EPS && link_inside(&allowed, [h[0], h[1]], start)
                });
            if linked {
                b.line([start[0], start[1], z], feed);
            } else {
                // Up and over, then down by the entry (a straight plunge
                // needs a center-cutting end mill; a ramp runs along the
                // loop, a helix beside its start). Inside the pocket the
                // retract height is clear of everything (nothing stands
                // above the top there); the way in comes down from the
                // clearance.
                let hop = if entered {
                    op.heights.retract
                } else {
                    op.heights.clearance
                };
                b.retract_to(start, hop);
                b.rapid([start[0], start[1], op.heights.approach()]);
                enter(
                    &mut b,
                    &op.entry,
                    &Path::of(&c),
                    top,
                    z,
                    op.cutting.entry_feeds(),
                    &space,
                );
                entered = true;
            }
            // A wall's loop (the last finishing pass, or the last loop
            // without them) at the finish feed, twice round with Repeat
            // Finishing Pass and on past its start by the overlap.
            if (l.offset - wall).abs() < 1e-9 {
                let f = &op.finish;
                let at_wall = f.finish_feed.unwrap_or(feed);
                if f.repeat_finishing || f.finishing_overlap > 1e-9 {
                    let base = Path::of(&c);
                    let mut cut = base.clone();
                    if f.repeat_finishing {
                        cut = cut.joined(&base);
                    }
                    let overlap = f.finishing_overlap.min(base.length());
                    if overlap > 1e-9 {
                        cut = cut.joined(&base.slice(0.0, overlap));
                    }
                    cut.cut(&mut b, z, z, at_wall);
                } else {
                    b.follow(&c, z, at_wall);
                }
            } else {
                b.follow(&c, z, feed);
            }
            first = false;
        }
    }
    let end = b.at().expect("the tool is placed");
    b.rapid([end[0], end[1], op.heights.clearance]);
    Ok(b.finish())
}

/// Several pockets of one operation cut level by level (Order
/// by Depth): every pocket at a depth before any goes deeper, each with
/// its own depths; off, each pocket is cut to its bottom before the next.
pub fn pockets_by_depth(ops: &[PocketOp], tool: &Tool) -> Result<Toolpath, CamError> {
    let mut levels = Vec::new();
    for op in ops {
        levels.push(finer_levels(op.depths, op.finish.finishing_stepdowns)?);
    }
    let mut zs: Vec<f64> = levels.iter().flatten().copied().collect();
    zs.sort_by(|a, b| b.total_cmp(a));
    zs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    let mut out = Toolpath::default();
    for z in zs {
        for (op, own) in ops.iter().zip(&levels) {
            let Some(k) = own.iter().position(|l| (l - z).abs() < 1e-9) else {
                continue;
            };
            // One depth of this pocket, from the one above it (cut already).
            let top = if k == 0 { op.depths.top } else { own[k - 1] };
            let mut one = op.clone();
            one.depths = Depths {
                top,
                bottom: own[k],
                step_down: top - own[k],
            };
            one.finish.finishing_stepdowns = None;
            // Checked below the pocket's own top: its islands stand up to
            // there, whatever depth this pass starts from.
            check_flat_end(tool)?;
            let path = pocket_in(&one, tool, Room::of(&one, tool))?;
            out.moves
                .extend(checked(&one, tool, path, op.depths.top)?.moves);
        }
    }
    Ok(out)
}

// Overlapping islands made one before the offsets, and the check of the
// finished toolpath against the region (mitcad#5747).
#[path = "pocket_islands.rs"]
mod islands;
#[cfg(test)]
#[path = "pocket_islands_5747_tests.rs"]
mod islands_5747_tests;
// The default font's y as one island round which every pocket is made
// (mitcad#5770).
#[cfg(test)]
#[path = "pocket_font_y_5770_tests.rs"]
mod font_y_5770_tests;
// What the offsets make of a refused pocket's region, in words.
#[cfg(test)]
#[path = "pocket_offsets_detail_tests.rs"]
mod offsets_detail;
// Crossings of pieces a few micrometres long found in every operation
// that offsets outlines (mitcad#5918).
#[cfg(test)]
#[path = "offsets_5918_tests.rs"]
mod offsets_5918_tests;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::toolpath::{Move, move_points};
    use cavalier_contours::shape_algorithms::ShapeOffsetOptions;
    use std::collections::HashMap;

    fn op(region: Region) -> PocketOp {
        PocketOp {
            region,
            stepover: None,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -4.0,
                step_down: 2.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            stock_to_leave: 0.0,
            cutting: Cutting {
                spindle_rpm: 18000.0,
                feed: 1000.0,
                plunge_feed: 300.0,
                ramp_feed: None,
            },
            entry: Entry::Plunge,
            adaptive: None,
            finish: Default::default(),
        }
    }

    /// Points the tool center visits at the floor, arcs sampled.
    pub(crate) fn floor_points(p: &Toolpath, z: f64) -> Vec<[f64; 2]> {
        let mut out = Vec::new();
        let mut at = [0.0; 3];
        for m in &p.moves {
            let pts = move_points(at, m, 0.01);
            if !matches!(m, Move::Rapid { .. }) {
                let mut prev = at;
                for q in &pts {
                    if (q[2] - z).abs() < 1e-9 && (prev[2] - z).abs() < 1e-9 {
                        // Sample along the straight pieces too.
                        let n = (((q[0] - prev[0]).hypot(q[1] - prev[1]) / 0.25).ceil() as usize)
                            .max(1);
                        for k in 0..=n {
                            let t = k as f64 / n as f64;
                            out.push([
                                prev[0] + (q[0] - prev[0]) * t,
                                prev[1] + (q[1] - prev[1]) * t,
                            ]);
                        }
                    }
                    prev = *q;
                }
            }
            at = m.to();
        }
        out
    }

    /// Points in square cells as wide as a radius, so that the ones within
    /// it of a place are looked for in the nine cells round the place only.
    pub(crate) struct Visited {
        reach: f64,
        cells: HashMap<(i64, i64), Vec<[f64; 2]>>,
    }

    impl Visited {
        /// `radius` with a hair (1e-6) of slack is how near counts.
        pub(crate) fn of(points: Vec<[f64; 2]>, radius: f64) -> Visited {
            let mut visited = Visited {
                reach: radius + 1e-6,
                cells: HashMap::new(),
            };
            for q in points {
                let cell = visited.cell(q);
                visited.cells.entry(cell).or_default().push(q);
            }
            visited
        }

        fn cell(&self, q: [f64; 2]) -> (i64, i64) {
            let k = q.map(|x| (x / self.reach).floor() as i64);
            (k[0], k[1])
        }

        /// Whether a point lies within the radius of `p`.
        pub(crate) fn near(&self, p: [f64; 2]) -> bool {
            let (i, j) = self.cell(p);
            (i - 1..=i + 1)
                .flat_map(|a| (j - 1..=j + 1).map(move |b| (a, b)))
                .filter_map(|k| self.cells.get(&k))
                .flatten()
                .any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) <= self.reach)
        }
    }

    /// Every grid point of the region farther than the tool's radius from
    /// its walls must be within the radius of a visited point.
    pub(crate) fn assert_cleared(region: &Region, tool: &Tool, p: &Toolpath, z: f64) {
        let visited = Visited::of(floor_points(p, z), tool.radius());
        let wall =
            region_shape(region).parallel_offset(tool.radius(), &ShapeOffsetOptions::default());
        let inside = path::Area::of_shape(&wall);
        let (min, max) = p.bounds().unwrap();
        let mut checked = 0;
        let mut x = min[0];
        while x <= max[0] {
            let mut y = min[1];
            while y <= max[1] {
                if inside.contains([x, y]) {
                    checked += 1;
                    assert!(visited.near([x, y]), "material left at ({x}, {y})");
                }
                y += 0.5;
            }
            x += 0.5;
        }
        assert!(checked > 0);
    }

    #[test]
    fn a_rectangular_pocket_is_cleared_inside_out_with_its_wall_last() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [50.0, 30.0]), vec![]);
        let o = op(region.clone());
        let loops = pocket_loops(&o, &tool).unwrap();
        assert!(loops.len() >= 5);
        assert!(loops.windows(2).all(|w| w[0].offset >= w[1].offset));
        let wall = loops.last().unwrap();
        assert!((wall.offset - 3.0).abs() < 1e-12);
        assert!(
            wall.contour.is_ccw(),
            "climb from the inside out runs counter-clockwise"
        );
        assert!((wall.contour.area() - 44.0 * 24.0).abs() < 1e-6);
        let p = pocket(&o, &tool).unwrap();
        assert_cleared(&region, &tool, &p, -2.0);
        assert_cleared(&region, &tool, &p, -4.0);
        let (min, max) = p.bounds().unwrap();
        assert!(min[0] >= 3.0 - 1e-6 && max[0] <= 47.0 + 1e-6 && min[2] == -4.0);
    }

    #[test]
    fn a_pocket_with_an_island_keeps_off_it_and_clears_round_it() {
        let tool = Tool::flat_end_mill(1, 4.0);
        let island = Contour::circle([25.0, 15.0], 5.0);
        let region = Region::new(
            Contour::rectangle([0.0, 0.0], [50.0, 30.0]),
            vec![island.clone()],
        );
        let p = pocket(&op(region.clone()), &tool).unwrap();
        assert_cleared(&region, &tool, &p, -4.0);
        let mut at = [0.0; 3];
        for m in &p.moves {
            let mut prev = at;
            for q in move_points(at, m, 1e-5) {
                // The closest point of the piece to the island's center.
                let d = [q[0] - prev[0], q[1] - prev[1]];
                let len2 = d[0] * d[0] + d[1] * d[1];
                let t = if len2 > 0.0 {
                    (((25.0 - prev[0]) * d[0] + (15.0 - prev[1]) * d[1]) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let c = [prev[0] + d[0] * t, prev[1] + d[1] * t];
                let low = prev[2].min(q[2]) < 0.0;
                assert!(
                    !low || (c[0] - 25.0).hypot(c[1] - 15.0) >= 5.0 + 2.0 - 1e-4,
                    "gouges the island at {c:?} in {m:?} from {prev:?}"
                );
                prev = q;
            }
            at = m.to();
        }
        let loops = pocket_loops(&op(region), &tool).unwrap();
        let round_island: Vec<&PocketLoop> = loops.iter().filter(|l| !l.contour.is_ccw()).collect();
        assert!(!round_island.is_empty(), "the island's loops run clockwise");
    }

    #[test]
    fn a_circular_pocket_keeps_its_arcs() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let region = Region::new(Contour::circle([0.0, 0.0], 20.0), vec![]);
        let p = pocket(&op(region.clone()), &tool).unwrap();
        assert!(p.moves.iter().all(|m| !matches!(m, Move::Line { to, feed } if *feed == 1000.0 && to[0].hypot(to[1]) > 17.0 + 1e-6)));
        assert!(p.moves.iter().any(|m| matches!(m, Move::Arc { .. })));
        assert_cleared(&region, &tool, &p, -4.0);
    }

    #[test]
    fn a_narrow_waist_splits_the_pocket_and_both_halves_are_cleared() {
        let tool = Tool::flat_end_mill(1, 6.0);
        // Two 30 mm squares joined by a 4 mm neck the tool cannot pass.
        let outer = Contour::polygon(&[
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 13.0],
            [40.0, 13.0],
            [40.0, 0.0],
            [70.0, 0.0],
            [70.0, 30.0],
            [40.0, 30.0],
            [40.0, 17.0],
            [30.0, 17.0],
            [30.0, 30.0],
            [0.0, 30.0],
        ]);
        let region = Region::new(outer, vec![]);
        let p = pocket(&op(region.clone()), &tool).unwrap();
        assert_cleared(&region, &tool, &p, -4.0);
        // Going from one half to the other lifts the tool to the retract
        // height: a plunge per half and level, and every rapid across is
        // above the top.
        let plunges = p
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Line { feed, .. } if *feed == 300.0))
            .count();
        assert!(plunges >= 4);
        let mut at = [0.0, 0.0, 10.0];
        for m in &p.moves {
            if let Move::Rapid { to } = m
                && (to[0] != at[0] || to[1] != at[1])
            {
                assert!(to[2] >= 2.0 && at[2] >= 2.0);
            }
            at = m.to();
        }
        // In and out at the clearance height.
        assert_eq!(p.moves[0].to()[2], 10.0);
        assert_eq!(p.moves.last().unwrap().to()[2], 10.0);
    }

    #[test]
    fn a_pocket_smaller_than_the_tool_is_refused() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let e = pocket(
            &op(Region::new(
                Contour::rectangle([0.0, 0.0], [5.0, 5.0]),
                vec![],
            )),
            &tool,
        )
        .unwrap_err();
        assert_eq!(e.message, "The tool does not fit into the pocket.");
        let mut o = op(Region::new(
            Contour::rectangle([0.0, 0.0], [50.0, 50.0]),
            vec![],
        ));
        o.stepover = Some(7.0);
        assert!(pocket(&o, &tool).is_err());
    }

    #[test]
    fn loops_are_linked_by_feed_moves_inside_the_pocket() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let p = pocket(
            &op(Region::new(
                Contour::rectangle([0.0, 0.0], [50.0, 30.0]),
                vec![],
            )),
            &tool,
        )
        .unwrap();
        // One plunge per level: the loops of a level are joined at the floor.
        let plunges = p
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Line { feed, .. } if *feed == 300.0))
            .count();
        assert_eq!(plunges, 2);
    }

    /// Every point of the cuts below the top stays inside the region and
    /// `wall` from its outlines (1e-6 mm allowed); arcs are sampled on
    /// the arc itself.
    pub(crate) fn assert_no_gouge(region: &Region, wall: f64, p: &Toolpath, top: f64) {
        assert_no_gouge_within(region, wall, p, top, 1e-6);
    }

    /// [`assert_no_gouge`] allowing the cuts `tolerance` nearer the walls
    /// (the links between loops keep the wall's offset less 0.1 µm).
    pub(crate) fn assert_no_gouge_within(
        region: &Region,
        wall: f64,
        p: &Toolpath,
        top: f64,
        tolerance: f64,
    ) {
        // The region's outlines indexed: every point of every cut is
        // asked (mitcad#5987).
        let index = path::RegionIndex::of(region);
        let mut at = [0.0, 0.0, 100.0];
        let mut checked = 0;
        for m in &p.moves {
            let pts: Vec<[f64; 3]> = match *m {
                Move::Rapid { .. } => Vec::new(),
                Move::Arc { .. } => move_points(at, m, 1e-7),
                Move::Line { to, .. } => {
                    let n = ((to[0] - at[0]).hypot(to[1] - at[1]) / 0.05)
                        .ceil()
                        .max(1.0) as usize;
                    (0..=n)
                        .map(|k| {
                            let t = k as f64 / n as f64;
                            [
                                at[0] + (to[0] - at[0]) * t,
                                at[1] + (to[1] - at[1]) * t,
                                at[2] + (to[2] - at[2]) * t,
                            ]
                        })
                        .collect()
                }
            };
            for q in pts.into_iter().filter(|q| q[2] < top) {
                checked += 1;
                let xy = [q[0], q[1]];
                assert!(index.inside(xy), "outside the pocket at {q:?}");
                let d = index.distance(xy);
                assert!(
                    d >= wall - tolerance,
                    "the tool comes {d} from a wall at {q:?}"
                );
            }
            at = m.to();
        }
        assert!(checked > 0);
    }

    #[test]
    fn ramps_and_helixes_enter_the_pocket_without_a_plunge_to_the_floor() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [50.0, 30.0]), vec![]);
        for entry in [
            Entry::Ramp { angle: 3.0 },
            Entry::Helix {
                radius: 2.0,
                angle: 3.0,
            },
        ] {
            let mut o = op(region.clone());
            o.entry = entry;
            let p = pocket(&o, &tool).unwrap();
            assert_cleared(&region, &tool, &p, -2.0);
            assert_cleared(&region, &tool, &p, -4.0);
            assert_no_gouge(&region, 3.0, &p, 0.0);
            // The only straight moves down end at the top of a level
            // (through the air); the floors are reached by the entry.
            let mut at = [0.0, 0.0, 100.0];
            for m in &p.moves {
                let to = m.to();
                if matches!(m, Move::Line { .. })
                    && to[0] == at[0]
                    && to[1] == at[1]
                    && to[2] < at[2]
                {
                    assert!(
                        to[2] == 0.0 || to[2] == -2.0,
                        "{entry:?}: a plunge to {to:?}"
                    );
                    assert!(
                        to[2] != -2.0 || at[2] > 0.0,
                        "{entry:?}: a plunge into the first level"
                    );
                }
                at = to;
            }
            let arcs_of_radius_two = p
                .moves
                .iter()
                .filter(|m| matches!(m, Move::Arc { to, center, .. } if ((to[0] - center[0]).hypot(to[1] - center[1]) - 2.0).abs() < 1e-9))
                .count();
            assert_eq!(
                arcs_of_radius_two > 0,
                matches!(entry, Entry::Helix { .. }),
                "{entry:?}"
            );
        }
    }

    #[test]
    fn offsets_round_a_finely_tessellated_island_cut_no_hair_short_arcs() {
        // A 1 mm tool round a 720-sided island: the loops near it turn
        // about each of its corners by an arc of half a degree. Its
        // corners stand 1.5 µm out from the lines between their
        // neighbours, more than the offsets leave out of a curve sampled
        // into fine pieces (`islands::SIMPLIFY_TOLERANCE`, mitcad#5770).
        let tool = Tool::flat_end_mill(1, 1.0);
        let n = 720;
        let island: Vec<[f64; 2]> = (0..n)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / n as f64;
                [50.0 + 40.0 * a.cos(), 50.0 + 40.0 * a.sin()]
            })
            .collect();
        assert!(
            40.0 * (1.0 - (std::f64::consts::TAU / n as f64).cos()) > islands::SIMPLIFY_TOLERANCE
        );
        let region = Region::new(
            Contour::rectangle([0.0, 0.0], [100.0, 100.0]),
            vec![Contour::polygon(&island)],
        );
        let o = op(region);
        let short = |s: &crate::geom::Segment| {
            s.arc.is_some() && (s.start[0] - s.end[0]).hypot(s.start[1] - s.end[1]) < 0.01
        };
        let loops = pocket_loops(&o, &tool).unwrap();
        assert!(
            loops.iter().any(|l| l.contour.segments().iter().any(short)),
            "the offsets hold arcs with chords under 0.01 mm"
        );
        let p = pocket(&o, &tool).unwrap();
        let mut at = [0.0; 3];
        for m in &p.moves {
            if let Move::Arc { to, .. } = m {
                let chord = (to[0] - at[0]).hypot(to[1] - at[1]);
                assert!(chord >= 0.01, "an arc of a {chord} mm chord from {at:?}");
            }
            at = m.to();
        }
    }

    /// The farthest a grid point of the region more than `wall` from its
    /// walls is from the tool's center at the floor (0.5 mm grid).
    fn farthest_from_floor(region: &Region, wall: f64, p: &Toolpath, z: f64) -> f64 {
        let pts = floor_points(p, z);
        let inner = region_shape(region).parallel_offset(wall, &ShapeOffsetOptions::default());
        let inside = |q: [f64; 2]| {
            inner
                .ccw_plines
                .iter()
                .any(|o| Contour::from_pline(&o.polyline).contains(q))
                && !inner
                    .cw_plines
                    .iter()
                    .any(|h| Contour::from_pline(&h.polyline).contains(q))
        };
        let (min, max) = p.bounds().unwrap();
        let mut farthest: f64 = 0.0;
        let mut checked = 0;
        let mut x = min[0];
        while x <= max[0] {
            let mut y = min[1];
            while y <= max[1] {
                if inside([x, y]) {
                    checked += 1;
                    let d = pts
                        .iter()
                        .map(|q| (q[0] - x).hypot(q[1] - y))
                        .fold(f64::INFINITY, f64::min);
                    farthest = farthest.max(d);
                }
                y += 0.5;
            }
            x += 0.5;
        }
        assert!(checked > 0);
        farthest
    }

    /// The reporter's round pocket of mitcad#2591 (GitHub #749): 34 mm
    /// across, 3 mm deep.
    fn round_pocket() -> (Region, PocketOp) {
        let region = Region::new(Contour::circle([30.0, 20.0], 17.0), vec![]);
        let mut o = op(region.clone());
        o.depths = Depths {
            top: 0.0,
            bottom: -3.0,
            step_down: 3.0,
        };
        (region, o)
    }

    fn bull_nose(diameter: f64, corner_radius: f64) -> Tool {
        let mut t = Tool::flat_end_mill(3, diameter);
        t.shape = crate::tool::ToolShape::BullNose { corner_radius };
        t
    }

    /// A 6 mm bull nose with a 1 mm corner radius cuts a flat floor 4 mm
    /// wide (mitcad#2591): its default stepover is 40 % of that, a 4 mm
    /// stepover is taken, and with both the flat of its end reaches every
    /// point of the floor, between the loops and round the middle, while
    /// the walls keep its outside radius.
    #[test]
    fn a_bull_nose_spaces_the_loops_for_its_flat_and_clears_the_floor_flat() {
        let tool = bull_nose(6.0, 1.0);
        let (region, mut o) = round_pocket();
        assert!((o.stepover_for(&tool) - 1.6).abs() < 1e-12);
        for stepover in [None, Some(4.0)] {
            o.stepover = stepover;
            let p = pocket(&o, &tool).unwrap();
            let far = farthest_from_floor(&region, tool.radius(), &p, -3.0);
            // Within the flat's 2 mm, allowing for the sampling of the arcs
            // (0.05 mm past the flat would be a ridge of 0.001 mm).
            assert!(
                far <= 2.0 + 0.05,
                "{stepover:?}: a point {far} mm from the tool's center"
            );
            assert_no_gouge(&region, 3.0, &p, 0.0);
            let loops = pocket_loops(&o, &tool).unwrap();
            assert!((loops.last().unwrap().offset - 3.0).abs() < 1e-12);
        }
        // The walls keep the outside radius and the stock to leave.
        o.stock_to_leave = 0.5;
        let loops = pocket_loops(&o, &tool).unwrap();
        assert!((loops.last().unwrap().offset - 3.5).abs() < 1e-12);
    }

    /// The reported case: 5.5 mm between the loops of that bull nose would
    /// leave rings about 0.34 mm high on the floor; the stepover is refused
    /// in words that give the flat's width.
    #[test]
    fn a_stepover_wider_than_a_bull_noses_flat_is_refused() {
        let tool = bull_nose(6.0, 1.0);
        let (region, mut o) = round_pocket();
        o.stepover = Some(5.5);
        let e = pocket(&o, &tool).unwrap_err();
        assert_eq!(
            e.message,
            "The stepover must not be more than the flat of the tool's end, 4 mm (its diameter \
             less twice its corner radius): wider passes leave ridges on the floor between them."
        );
        assert_eq!(pocket_loops(&o, &tool).unwrap_err(), e);
        // Spaced as if the tool were flat across its diameter (as before),
        // the loops are at radii 14, 8.5, 3 and 1.5, and halfway between
        // two of them the floor is 2.75 mm from both: beyond the flat.
        let room = Room {
            region: &region,
            clear: tool.radius(),
            width: tool.diameter,
            rest: None,
            left: None,
        };
        let p = pocket_in(&o, &tool, room).unwrap();
        let far = farthest_from_floor(&region, tool.radius(), &p, -3.0);
        assert!(far > 2.0 + 0.25, "the old spacing leaves {far} mm");
    }

    /// A bull nose whose corner radius is its whole radius is a ball end
    /// mill: neither clears a pocket (mitcad#2591), offset or adaptive.
    #[test]
    fn a_bull_nose_without_a_flat_is_refused_like_a_ball_end_mill() {
        let (_, mut o) = round_pocket();
        let mut ball = Tool::flat_end_mill(2, 6.0);
        ball.shape = crate::tool::ToolShape::BallEndMill;
        let round = bull_nose(6.0, 3.0);
        for adaptive in [None, Some(Adaptive::default())] {
            o.adaptive = adaptive;
            assert!(pocket(&o, &ball).is_err(), "{adaptive:?}");
            let e = pocket(&o, &round).unwrap_err();
            assert!(
                e.message.contains("needs an end mill with a flat end"),
                "{e}"
            );
        }
        o.adaptive = None;
        assert!(pocket_loops(&o, &ball).is_err());
        assert!(pocket_loops(&o, &round).is_err());
        // A corner radius beyond the radius is the tool's own error.
        let e = pocket(&o, &bull_nose(6.0, 4.0)).unwrap_err();
        assert!(
            e.message
                .contains("corner radius must be within its radius"),
            "{e}"
        );
    }

    /// The flat end mill keeps its default (40 % of the diameter), takes
    /// a stepover up to its diameter and keeps its radius from the walls.
    #[test]
    fn a_flat_end_mill_keeps_its_stepover_and_wall() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let (region, mut o) = round_pocket();
        assert!((o.stepover_for(&tool) - 2.4).abs() < 1e-12);
        o.stepover = Some(5.5);
        let p = pocket(&o, &tool).unwrap();
        assert_cleared(&region, &tool, &p, -3.0);
        assert_no_gouge(&region, 3.0, &p, 0.0);
        let loops = pocket_loops(&o, &tool).unwrap();
        assert!((loops.last().unwrap().offset - 3.0).abs() < 1e-12);
        let offsets: Vec<f64> = loops.iter().map(|l| l.offset).collect();
        // The loops of the report's setup D: radii 1.5, 3, 8.5 and 14.
        assert_eq!(offsets.len(), 4, "{offsets:?}");
        for (got, want) in offsets.iter().zip([15.5, 14.0, 8.5, 3.0]) {
            assert!((got - want).abs() < 1e-9, "{offsets:?}");
        }
        o.stepover = Some(6.5);
        let e = pocket(&o, &tool).unwrap_err();
        assert_eq!(
            e.message,
            "The stepover must not be more than the tool's diameter."
        );
    }

    /// The length cut at the floor `z` at each feed, by the feed.
    fn floor_lengths(p: &Toolpath, z: f64) -> Vec<(f64, f64)> {
        let mut out: Vec<(f64, f64)> = Vec::new();
        let mut at = [0.0; 3];
        for m in &p.moves {
            if let Move::Line { feed, .. } | Move::Arc { feed, .. } = m {
                let pts = move_points(at, m, 0.001);
                let mut prev = at;
                let mut len = 0.0;
                for q in &pts {
                    if (q[2] - z).abs() < 1e-9 && (prev[2] - z).abs() < 1e-9 {
                        len += (q[0] - prev[0]).hypot(q[1] - prev[1]);
                    }
                    prev = *q;
                }
                match out.iter_mut().find(|(f, _)| f == feed) {
                    Some(e) => e.1 += len,
                    None => out.push((*feed, len)),
                }
            }
            at = m.to();
        }
        out
    }

    #[test]
    fn finishing_passes_cut_the_walls_last_and_the_wall_at_the_finish_feed() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [50.0, 30.0]), vec![]);
        let mut o = op(region.clone());
        o.finish.finishing = Some(FinishingPasses {
            passes: 2,
            stepover: 0.5,
        });
        o.finish.finish_feed = Some(400.0);
        let loops = pocket_loops(&o, &tool).unwrap();
        // The two finishing loops last, 0.5 apart, the wall's (3 off it)
        // the very last; the roughing loops stop 1 mm short of it.
        let n = loops.len();
        assert!((loops[n - 1].offset - 3.0).abs() < 1e-12, "{loops:?}");
        assert!((loops[n - 2].offset - 3.5).abs() < 1e-12, "{loops:?}");
        assert!(loops[..n - 2].iter().all(|l| l.offset >= 4.0 - 1e-12));
        assert!(loops.windows(2).all(|w| w[0].offset >= w[1].offset));
        let p = pocket(&o, &tool).unwrap();
        assert_cleared(&region, &tool, &p, -2.0);
        assert_cleared(&region, &tool, &p, -4.0);
        // At each depth the wall loop, 44 x 24, at F400; the rest at the
        // cutting feed.
        let at = floor_lengths(&p, -4.0);
        let slow = at.iter().find(|(f, _)| *f == 400.0).unwrap().1;
        assert!((slow - 136.0).abs() < 1e-6, "{at:?}");
        assert!(at.iter().any(|(f, l)| *f == 1000.0 && *l > 136.0), "{at:?}");
        let (min, max) = p.bounds().unwrap();
        assert!(min[0] >= 3.0 - 1e-6 && max[0] <= 47.0 + 1e-6);
    }

    #[test]
    fn the_repeat_and_the_overlap_run_round_the_wall_again() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [50.0, 30.0]), vec![]);
        let mut o = op(region);
        o.finish.finish_feed = Some(400.0);
        o.finish.repeat_finishing = true;
        o.finish.finishing_overlap = 5.0;
        let p = pocket(&o, &tool).unwrap();
        let at = floor_lengths(&p, -4.0);
        let slow = at.iter().find(|(f, _)| *f == 400.0).unwrap().1;
        assert!((slow - (2.0 * 136.0 + 5.0)).abs() < 1e-6, "{at:?}");
    }

    #[test]
    fn bad_finishing_values_are_refused() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [50.0, 30.0]), vec![]);
        let o = op(region);
        for (passes, stepover, feed, overlap) in [
            (0, 0.5, None, 0.0),
            (101, 0.5, None, 0.0),
            (2, 0.0, None, 0.0),
            (2, 0.5, Some(0.0), 0.0),
            (2, 0.5, None, -1.0),
        ] {
            let mut bad = o.clone();
            bad.finish.finishing = Some(FinishingPasses { passes, stepover });
            bad.finish.finish_feed = feed;
            bad.finish.finishing_overlap = overlap;
            assert!(
                pocket(&bad, &tool).is_err(),
                "{passes} {stepover} {feed:?} {overlap}"
            );
        }
    }

    /// The depth and feed of each cut at a floor in cutting order, runs of
    /// the same merged.
    fn cut_order(p: &Toolpath) -> Vec<(f64, f64)> {
        let mut out: Vec<(f64, f64)> = Vec::new();
        let mut at = [0.0; 3];
        for m in &p.moves {
            if let Move::Line { feed, .. } | Move::Arc { feed, .. } = m {
                let to = m.to();
                if (to[2] - at[2]).abs() < 1e-9 && out.last() != Some(&(to[2], *feed)) {
                    out.push((to[2], *feed));
                }
            }
            at = m.to();
        }
        out
    }

    #[test]
    fn finishing_stepdowns_cut_the_pockets_last_depths_finer() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [50.0, 30.0]), vec![]);
        let mut o = op(region.clone());
        o.finish.finishing_stepdowns = Some(FinishingStepdowns {
            count: 2,
            stepdown: 0.5,
        });
        let p = pocket(&o, &tool).unwrap();
        let mut zs: Vec<f64> = cut_order(&p).iter().map(|c| c.0).collect();
        zs.dedup();
        // 4 deep at a 2 mm step: 3 mm in two even steps, then 0.5 twice.
        assert_eq!(zs, vec![-1.5, -3.0, -3.5, -4.0]);
        assert_cleared(&region, &tool, &p, -4.0);
    }

    #[test]
    fn order_by_step_roughs_every_depth_before_the_finishing_pass() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [50.0, 30.0]), vec![]);
        let mut o = op(region.clone());
        o.finish.finishing = Some(FinishingPasses {
            passes: 1,
            stepover: 0.5,
        });
        o.finish.finish_feed = Some(400.0);
        // Each depth roughed (F1000) then finished (F400) before the next.
        let by_depth = cut_order(&pocket(&o, &tool).unwrap());
        assert_eq!(
            by_depth,
            vec![(-2.0, 1000.0), (-2.0, 400.0), (-4.0, 1000.0), (-4.0, 400.0)],
            "{by_depth:?}"
        );
        o.finish.order_by_step = true;
        let p = pocket(&o, &tool).unwrap();
        let by_step = cut_order(&p);
        assert_eq!(
            by_step,
            vec![(-2.0, 1000.0), (-4.0, 1000.0), (-2.0, 400.0), (-4.0, 400.0)],
            "{by_step:?}"
        );
        assert_cleared(&region, &tool, &p, -2.0);
        assert_cleared(&region, &tool, &p, -4.0);
    }

    #[test]
    fn order_by_depth_cuts_every_pocket_at_a_depth_before_going_deeper() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let a = op(Region::new(
            Contour::rectangle([0.0, 0.0], [20.0, 20.0]),
            vec![],
        ));
        let mut b = op(Region::new(
            Contour::rectangle([40.0, 0.0], [60.0, 20.0]),
            vec![],
        ));
        b.depths.bottom = -6.0;
        let p = pockets_by_depth(&[a.clone(), b.clone()], &tool).unwrap();
        // (pocket by its X, depth) in cutting order.
        let mut order: Vec<(bool, f64)> = Vec::new();
        let mut at = [0.0; 3];
        for m in &p.moves {
            if let Move::Line { .. } | Move::Arc { .. } = m {
                let to = m.to();
                let here = (to[0] > 30.0, to[2]);
                if (to[2] - at[2]).abs() < 1e-9 && order.last() != Some(&here) {
                    order.push(here);
                }
            }
            at = m.to();
        }
        assert_eq!(
            order,
            vec![
                (false, -2.0),
                (true, -2.0),
                (false, -4.0),
                (true, -4.0),
                (true, -6.0)
            ],
            "{order:?}"
        );
        assert_cleared(&a.region, &tool, &p, -4.0);
        assert_cleared(&b.region, &tool, &p, -6.0);
    }
}
