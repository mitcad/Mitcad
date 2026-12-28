// SPDX-License-Identifier: MIT
//! Adaptive (constant engagement) clearing of pockets and faces
//! (docs/cam.md, "Adaptive clearing").
//!
//! The engagement is the arc of the tool's circumference in the material.
//! On a straight wall a cut `e` deep engages `acos(1 - e / r)`; a sharp
//! turn of an offset loop with material outside it engages far more, so
//! offset pocketing loads the tool unevenly. Adaptive clearing keeps the
//! material each stretch of the path removes at most what a straight cut
//! at the maximum engagement removes:
//!
//! - **Pockets** are cleared from the middle outwards by fronts of equal
//!   distance from the middle *inside the pocket* (geodesic distance, so
//!   that the fronts go round islands and into side arms instead of
//!   through them): a helix opens the middle, small rings round it grow
//!   by the step that keeps their larger outer sweep within the limit,
//!   and each front only cuts what the one before left. The fronts are
//!   level lines of a distance field on a grid finer than the step,
//!   kept a little off the walls; the walls are then finished by loops of
//!   the exact offsets, each no deeper than the step.
//! - **Faces** are cleared from the outside in: the tool runs round the
//!   stock at the step's depth, the corners rounded about the material's
//!   corners, so that no corner loads it more than a straight side.
//!
//! Between cuts the tool stays down at the feed where the straight way
//! runs through what is cleared (with Transition Type Smooth,
//! a way in arcs tangent to both cuts where one keeps clear of the walls
//! within the limit), and goes up to the retract height where it does
//! not. Each path is measured afterwards ([`engagement`])
//! and made again with a smaller step if any stretch of a tool radius
//! is above the limit.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::f64::consts::{PI, TAU};

use cavalier_contours::shape_algorithms::Shape;
use serde::{Deserialize, Serialize};

pub(super) mod settled;
mod walk;

use settled::{Once, asked, carried, setting};

use super::contour::shape_loops;
use super::entry::{Entry, EntrySpace, Helix, enter, helix_angle, helix_center};
use super::face::FaceOp;
use super::path::{self, Area, Path, RegionIndex, dist2};
use super::pocket::{Left, PocketOp, Room, is_empty, pocket_fits, region_shape, shape_offset};
use super::{Depths, Direction, Heights, Told, check_mill};
use crate::geom::{Contour, Region, Segment, Vertex};
use crate::tool::{Cutting, Tool, fmt_mm};
use crate::toolpath::{Motion, Move, PathBuilder, Toolpath, arc_sweep, move_length, move_points};
use crate::{CamError, PlacedNote};

/// Adaptive clearing's setting; `{}` in JSON takes the defaults.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Adaptive {
    /// The largest arc of the tool's circumference in the material
    /// (degrees), measured as the material a stretch of one tool radius
    /// removes against a straight cut at this engagement. 45 by default
    /// (a cut of about 15 % of the diameter on a straight wall).
    #[serde(default = "default_engagement")]
    pub max_engagement: f64,
    /// How the tool goes from one cut to the next at the floor
    /// (Transition Type): a straight line by default (what older designs
    /// cut), or a smooth way in arcs tangent to both cuts.
    #[serde(default, skip_serializing_if = "TransitionType::is_straight_line")]
    pub transition_type: TransitionType,
    /// The smallest radius the tool's center turns in an inside corner
    /// (Minimum Cutting Radius, mm): every inside corner of the
    /// fronts' area and of the wall loops becomes an arc at least this
    /// large, leaving material in the corners for another operation.
    /// 0 (the default, left out of the file) goes fully into the corners.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub min_cutting_radius: f64,
    /// The feed (mm/min) of the ways from cut to cut where the tool stays
    /// down and cuts nothing (No-Engagement Feedrate): a way is
    /// given it only when the simulated material, as cut up to there,
    /// leaves the tool clear all along it. Left out, the cutting feed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_engagement_feed: Option<f64>,
    /// How far the tool lifts off the floor on the ways from cut to cut
    /// that cut nothing (Lift Height, mm): up at the end of the
    /// cut, over, and down at the plunge feed at the next cut's start.
    /// 0 (the default, left out of the file) stays at the floor.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lift_height: f64,
    /// Direction "Both Ways" (GitHub #1254): a front that runs from
    /// wall to wall may be cut from its end back (conventional where the
    /// rest climbs) where its end is nearer the tool than its start by more
    /// than the tool's diameter, the tool stays down on the way to it (never
    /// across a lift, Lift Height's included) and the way and the cut keep
    /// within the maximum engagement. Closed rings, the wall loops and each
    /// area's first front keep the operation's direction. Off by default
    /// (left out of the file).
    #[serde(default, skip_serializing_if = "is_false")]
    pub both_ways: bool,
    /// The smallest diameter of the helix down into a closed area
    /// (Minimum Ramp Diameter, mm), with a helix entry: where the
    /// helix, made smaller to fit the area, would come out smaller than
    /// this (or where the tool would plunge for want of room), generating
    /// is refused, the area's place given with the refusal. Areas entered
    /// from outside the stock (Stock Contours) need no helix. Left out (the
    /// default) the helix shrinks as far as it must and, where even that
    /// does not fit, the tool plunges, as older designs cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_ramp_diameter: Option<f64>,
    /// The most the helix goes down in one turn (Maximum Ramp
    /// Stepdown, mm): a wide helix at the ramping angle would drop more,
    /// so it turns at a shallower angle. Left out, the angle alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ramp_stepdown: Option<f64>,
    /// How far above each level's top the helix or the zig-zag ramp
    /// starts (Ramp Clearance Height, mm), at most the retract
    /// height; above the top it feeds down through the air at the ramp.
    /// 0 (the default, left out of the file) starts at the top.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ramp_clearance: f64,
    /// The machine a plan is timed for, to start it from the better place (its
    /// acceleration, corner tolerance and rapid rate: the machine time);
    /// left out, [`Motion::ACCEL`] and [`Motion::TOLERANCE`]
    /// at a rapid of 5000 mm/min.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// Transition Type, as far as adaptive clearing has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionType {
    /// Straight from the end of a cut to the start of the next.
    #[default]
    StraightLine,
    /// An arc on from the end of a cut, a straight line, and an arc into
    /// the next, each arc tangent to its cut (a lead out and a lead in):
    /// no sharp turn where the tool stays down.
    Smooth,
}

impl TransitionType {
    fn is_straight_line(&self) -> bool {
        *self == TransitionType::StraightLine
    }
}

fn default_engagement() -> f64 {
    45.0
}

impl Default for Adaptive {
    fn default() -> Self {
        Adaptive {
            max_engagement: default_engagement(),
            transition_type: TransitionType::default(),
            min_cutting_radius: 0.0,
            no_engagement_feed: None,
            lift_height: 0.0,
            both_ways: false,
            min_ramp_diameter: None,
            max_ramp_stepdown: None,
            ramp_clearance: 0.0,
            motion: None,
        }
    }
}

/// The least Maximum Engagement planned (degrees).
const LEAST_ENGAGEMENT: f64 = 1.0;

impl Adaptive {
    pub fn validate(&self) -> Result<(), CamError> {
        if !(self.max_engagement.is_finite()
            && self.max_engagement > 0.0
            && self.max_engagement < 180.0)
        {
            return Err(CamError::new(
                "The maximum engagement must be more than 0 and less than 180 degrees.",
            ));
        }
        // (Less makes steps so small that a plan never ends.)
        if self.max_engagement < LEAST_ENGAGEMENT - 1e-9 {
            return Err(CamError::new(
                "The maximum engagement is under 1 degree: set a larger Maximum Engagement or Optimal Load.",
            ));
        }
        if self
            .no_engagement_feed
            .is_some_and(|f| !(f.is_finite() && f > 0.0))
        {
            return Err(CamError::new(
                "The no-engagement feedrate must be more than 0.",
            ));
        }
        if !(self.lift_height.is_finite() && self.lift_height >= 0.0) {
            return Err(CamError::new("The lift height must be 0 or more."));
        }
        if !(self.min_cutting_radius.is_finite() && self.min_cutting_radius >= 0.0) {
            return Err(CamError::new(
                "The minimum cutting radius must be 0 or more.",
            ));
        }
        if self
            .min_ramp_diameter
            .is_some_and(|d| !(d.is_finite() && d > 0.0))
        {
            return Err(CamError::new(
                "The minimum ramp diameter must be more than 0.",
            ));
        }
        if self
            .max_ramp_stepdown
            .is_some_and(|d| !(d.is_finite() && d > 0.0))
        {
            return Err(CamError::new(
                "The maximum ramp stepdown must be more than zero.",
            ));
        }
        if !(self.ramp_clearance.is_finite() && self.ramp_clearance >= 0.0) {
            return Err(CamError::new(
                "The ramp clearance height must be 0 or more.",
            ));
        }
        Ok(())
    }

    /// The depth of a straight cut at the maximum engagement (mm).
    pub fn radial_depth(&self, radius: f64) -> f64 {
        radius * (1.0 - self.max_engagement.to_radians().cos())
    }
}

/// The engagement (degrees) of a straight cut `depth` deep by a tool of
/// `radius`.
pub fn engagement_of_depth(depth: f64, radius: f64) -> f64 {
    (1.0 - depth / radius).clamp(-1.0, 1.0).acos().to_degrees()
}

/// The depth of cut across that engages a tool of `radius` that much.
fn depth_of_engagement(degrees: f64, radius: f64) -> f64 {
    radius * (1.0 - degrees.to_radians().cos())
}

/// How often a plan over the limit is made again with less.
const TRIES: usize = 8;

/// The share of the load's depth a plan's first try aims at.
const FIRST_TRY: f64 = 0.9;

/// The most helixes into material the walk could not reach, in a part.
const MAX_WAYS_IN: usize = 16;

/// Metal left is a place for a smaller tool where a disk of this share of
/// the tool's radius fits into it: not the strip on a wall, nor what stays in
/// a corner.
const PLACE: f64 = 0.3;

/// The finest grid the measure and the fronts use, in nodes.
const MAX_NODES: usize = 6_000_000;
/// The grid the fronts aim at, in nodes, on large pockets.
const SOFT_NODES: f64 = 1_500_000.0;
/// Where the deepest nodes of a part reach farther than this many grid
/// steps from their middle, they are a line (a rectangle's, a slot's), and
/// a pocket is planned from the line's middle and from its end, the
/// quicker kept.
const LINE_STEPS: f64 = 4.0;
/// The rapid rate (mm/min) the planner times toolpaths at, to choose where
/// a plan starts, when the operation's machine is not given.
const PLAN_RAPID: f64 = 5000.0;

/// The time the planner chooses a plan's start by (minutes): the machine
/// time, slowed for corners and arcs as a
/// controller does, on the operation's machine (`a.motion`). Dev knob
/// `MITCAD_ADAPTIVE_MTIME` = an acceleration (mm/s^2) times it at that one
/// instead (`MITCAD_ADAPTIVE_MTOL` its corner tolerance, 0.01 mm when left out);
/// `MITCAD_ADAPTIVE_MTIME=0` at the feeds alone.
fn plan_time(p: &Toolpath, a: &Adaptive) -> f64 {
    // None: no knob; Some(None): the feeds alone; Some(Some((accel, tol))).
    static M: Once<Option<Option<(f64, f64)>>> = Once::new();
    let knob = |k: &str| setting(k).ok().and_then(|v| v.parse::<f64>().ok());
    let forced = M.get_or_init(|| {
        knob("MITCAD_ADAPTIVE_MTIME").map(|accel| {
            (accel > 0.0).then(|| {
                (
                    accel,
                    knob("MITCAD_ADAPTIVE_MTOL").unwrap_or(Motion::TOLERANCE),
                )
            })
        })
    });
    let rapid = a.motion.map_or(PLAN_RAPID, |m| m.rapid);
    match forced {
        Some(None) => p.duration(rapid),
        Some(Some((accel, tolerance))) => p.machine_duration(Motion {
            accel: *accel,
            tolerance: *tolerance,
            rapid,
        }),
        None => p.machine_duration(a.motion.unwrap_or(Motion::at_rapid(PLAN_RAPID))),
    }
}

/// Which of a line of deepest nodes a part starts at
/// ([`plan_pocket`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    Middle,
    End,
}
/// A value no distance reaches: outside the area.
const BIG: f64 = 1e18;
const NO_BOX: &str = "Adaptive clearing from the open sides needs the stock's box.";
/// Rest machining's refusal where a way down would land on what was left,
/// and Stock Contours' where on uncut stock (the place goes with them,
/// never into the words).
const DOWN_ONTO_REST: &str = "Rest machining: the tool would come down onto material the \
     operations before left.";
const DOWN_ONTO_STOCK: &str = "Stock Contours: the tool would come down onto uncut stock in this \
area. Clear it with a Pocket instead.";

/// The highest engagement (degrees) of the cuts of `path` at the floor
/// `z` through `material`, the material each stretch of one tool radius
/// removes taken as a straight cut's (a stretch ends where the tool goes
/// up: it never spans a lift). The material starts whole; the
/// moves down to the floor (plunges, ramps, helixes) clear what is under
/// them without being measured. `None` when the material is too large to
/// measure on a grid of a fortieth of the radius.
pub fn engagement(path: &Toolpath, material: &Region, radius: f64, z: f64) -> Option<f64> {
    engagement_on(path, material.into(), radius, z)
}

/// [`engagement`] through what the cuts `before` left of `material`.
pub fn engagement_after(
    path: &Toolpath,
    before: &[EarlierCut],
    material: &Region,
    radius: f64,
    z: f64,
) -> Option<f64> {
    let rest = Rest::at(before, z, 0.0);
    engagement_on(path, Ground::new(material, Some(&rest)).whole(), radius, z)
}

/// [`engagement`] on what is left of an area.
fn engagement_on(path: &Toolpath, material: Ground, radius: f64, z: f64) -> Option<f64> {
    trace_on(path, material, radius, z).map(|t| t.iter().map(|s| s.1).fold(0.0, f64::max))
}

/// A place on the floor a toolpath left uncut, for a smaller tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeftArea {
    /// Its widest place.
    pub at: [f64; 2],
    /// The floor left there (mm²).
    pub area: f64,
    /// How wide it is at `at` (mm).
    pub width: f64,
    /// A channel narrower than 0.6 of the tool's radius ([`channels_left`]).
    pub channel: bool,
}

/// What of `material` the cuts of `path` at the floor `z` leave (a place
/// too narrow for the tool, or refused as too tight), the largest first.
/// Only places at least 0.6 of the tool's radius wide and the channels
/// narrower than that: not the stock left on the walls, nor what a round
/// tool leaves in a square corner. `None` when the material is too large to
/// measure (see [`engagement`]).
pub fn left_areas(
    path: &Toolpath,
    material: &Region,
    radius: f64,
    z: f64,
) -> Option<Vec<LeftArea>> {
    left_on(path, material.into(), radius, z, 0.0)
}

/// [`left_areas`] on what is left of an area, `leave` kept on its walls.
fn left_on(
    path: &Toolpath,
    material: Ground,
    radius: f64,
    z: f64,
    leave: f64,
) -> Option<Vec<LeftArea>> {
    let mut sim = Sim::new(material, radius, z, false)?;
    sim.feed_all(None, &path.moves);
    let (nx, ny, hm) = (sim.nx, sim.ny, sim.hm);
    let cut: Vec<bool> = sim.mat.iter().map(|m| !m).collect();
    // How far inside what is left each cell is, and the cores of the places
    // wide enough.
    let inside = walk::distance_to(&cut, nx, ny, hm);
    let least = PLACE * radius;
    let core: Vec<bool> = inside.iter().map(|&d| d >= least).collect();
    let near = walk::distance_to(&core, nx, ny, hm);
    // Each place: its core and the cells left within its rim.
    let part = |n: usize| sim.mat[n] && near[n] <= least + hm;
    let mut seen = vec![false; nx * ny];
    let mut out = Vec::new();
    let mut todo = Vec::new();
    for first in 0..nx * ny {
        if seen[first] || !core[first] {
            continue;
        }
        let (mut cells, mut widest) = (0usize, first);
        seen[first] = true;
        todo.push(first);
        while let Some(n) = todo.pop() {
            cells += 1;
            if inside[n] > inside[widest] {
                widest = n;
            }
            let (i, j) = (n % nx, n / nx);
            let next = [
                (i > 0).then(|| n - 1),
                (i + 1 < nx).then_some(n + 1),
                (j > 0).then(|| n - nx),
                (j + 1 < ny).then_some(n + nx),
            ];
            for m in next.into_iter().flatten() {
                if !seen[m] && part(m) {
                    seen[m] = true;
                    todo.push(m);
                }
            }
        }
        out.push(LeftArea {
            at: sim.center(widest % nx, widest / nx),
            area: cells as f64 * hm * hm,
            width: 2.0 * inside[widest],
            channel: false,
        });
    }
    out.extend(channels_left(&sim, material.area, &seen, leave));
    out.sort_by(|a, b| b.area.total_cmp(&a.area));
    Some(out)
}

/// Whether a place for a smaller tool ([`PLACE`]) is under the tool at `p`,
/// `inside` how far inside the metal left each cell of `sim` is.
fn place_under(sim: &Sim, inside: &[f64], p: [f64; 2]) -> bool {
    let r = sim.radius;
    let row = |y: f64| ((y - sim.y0) / sim.hm).max(0.0) as usize;
    (row(p[1] - r)..(row(p[1] + r) + 1).min(sim.ny)).any(|j| {
        sim.about(p, r, j)
            .any(|i| inside[j * sim.nx + i] >= PLACE * r && dist2(sim.center(i, j), p) <= r)
    })
}

/// The narrowest channel told of, in tool radii: under it is what a plan
/// takes for no work either.
const NARROWEST: f64 = 0.1;

/// The channels among what `sim` leaves of `area` outside the wider places
/// `told`: what goes on, away from the floor that was cut, for more than
/// twice its width. What a round tool leaves in a corner narrower than 0.6 of its
/// radius never does (at the most 1.5 times), however long it is beside the
/// floor that was cut; nor does the strip `leave` on the walls, which is
/// looked past.
fn channels_left(sim: &Sim, area: &Region, told: &[bool], leave: f64) -> Vec<LeftArea> {
    let (nx, ny, hm) = (sim.nx, sim.ny, sim.hm);
    let Some(floor) = Sim::new(area, sim.radius, sim.z, false) else {
        return Vec::new();
    };
    if (floor.nx, floor.ny) != (nx, ny) {
        return Vec::new();
    }
    let mut left: Vec<bool> = (0..nx * ny).map(|n| sim.mat[n] && !told[n]).collect();
    if leave > 0.0 {
        let walls: Vec<bool> = floor.mat.iter().map(|m| !m).collect();
        let off = walk::distance_to(&walls, nx, ny, hm);
        for (l, &d) in left.iter_mut().zip(&off) {
            *l &= d > leave + hm;
        }
    }
    let gone: Vec<bool> = left.iter().map(|l| !l).collect();
    let inside = walk::distance_to(&gone, nx, ny, hm);
    let around = |n: usize| {
        let (i, j) = ((n % nx) as isize, (n / nx) as isize);
        (-1..=1isize)
            .flat_map(move |dj| (-1..=1isize).map(move |di| (di, dj)))
            .filter(|&d| d != (0, 0))
            .filter_map(move |(di, dj)| {
                let (a, b) = (i + di, j + dj);
                (a >= 0 && b >= 0 && a < nx as isize && b < ny as isize).then(|| {
                    let step = if di != 0 && dj != 0 { 7u32 } else { 5 };
                    (b as usize * nx + a as usize, step)
                })
            })
    };
    // How far from the floor that was cut, or from a place told of, through
    // what is left: in fifths of a cell, straight 5 and aslant 7.
    let mut far = vec![u32::MAX; nx * ny];
    let mut heap = BinaryHeap::new();
    for n in (0..nx * ny).filter(|&n| left[n]) {
        let cut = |m: usize| floor.mat[m] && (!sim.mat[m] || told[m]);
        if let Some(step) = around(n).filter(|&(m, _)| cut(m)).map(|(_, s)| s).min() {
            far[n] = step;
            heap.push(Reverse((step, n)));
        }
    }
    while let Some(Reverse((d, n))) = heap.pop() {
        if d > far[n] {
            continue;
        }
        for (m, step) in around(n) {
            if left[m] && d + step < far[m] {
                far[m] = d + step;
                heap.push(Reverse((d + step, m)));
            }
        }
    }
    let mut seen = vec![false; nx * ny];
    let mut out = Vec::new();
    let mut todo = Vec::new();
    for first in 0..nx * ny {
        if seen[first] || far[first] == u32::MAX {
            continue;
        }
        let (mut cells, mut widest, mut farthest) = (0usize, first, 0);
        seen[first] = true;
        todo.push(first);
        while let Some(n) = todo.pop() {
            cells += 1;
            farthest = farthest.max(far[n]);
            if inside[n] > inside[widest] {
                widest = n;
            }
            for (m, _) in around(n) {
                if far[m] != u32::MAX && !seen[m] {
                    seen[m] = true;
                    todo.push(m);
                }
            }
        }
        let width = 2.0 * inside[widest];
        if width >= NARROWEST * sim.radius && f64::from(farthest) / 5.0 * hm > 2.0 * width {
            out.push(LeftArea {
                at: sim.center(widest % nx, widest / nx),
                area: cells as f64 * hm * hm,
                width: width + 2.0 * leave,
                channel: true,
            });
        }
    }
    out
}

/// In words, what `path` (of `op`, cleared adaptively) leaves on the
/// deepest floor for a smaller tool: nothing when it cuts all of it but
/// the stock to leave and what a round tool leaves in the corners.
pub fn left_for_smaller_tool(op: &PocketOp, path: &Toolpath, tool: &Tool) -> Option<PlacedNote> {
    let floor = path
        .moves
        .iter()
        .map(|m| m.to()[2])
        .fold(f64::INFINITY, f64::min);
    left_in_words(op, path, tool, (&in_stock(op)?).into(), floor)
}

/// Whether the area of `op` is too large for the grid its load is measured
/// on: it is planned for the load, but the plan's cuts are not measured,
/// nor what they leave ([`engagement`], [`left_areas`] and
/// [`straight_down`] give nothing).
pub fn too_large_to_measure(op: &PocketOp, tool: &Tool) -> bool {
    let bounds = in_stock(op).and_then(|area| Area::of_region(&area).bounds());
    bounds.is_some_and(|(min, max)| {
        let hm = tool.radius() / 40.0;
        let count = |k: usize| ((max[k] - min[k]) / hm).ceil() as usize + 3;
        count(0).saturating_mul(count(1)) > MAX_NODES
    })
}

/// The area of `op` inside the stock (Stock Contours' reaches out past it).
fn in_stock(op: &PocketOp) -> Option<Region> {
    match op.finish.stock_contours {
        Some([lo, hi]) => region_in_box(&op.region, lo, hi).ok(),
        None => Some(op.region.clone()),
    }
}

/// [`left_for_smaller_tool`] of a rest machining ([`pocket_after`]), which
/// the operations `before` and `path` together leave.
pub fn left_after(
    op: &PocketOp,
    path: &Toolpath,
    tool: &Tool,
    before: &[EarlierCut],
) -> Option<PlacedNote> {
    let floor = op.depths.bottom;
    let rest = Rest::at(before, floor, op.stock_to_leave);
    let area = in_stock(op)?;
    left_in_words(
        op,
        path,
        tool,
        Ground::new(&area, Some(&rest)).whole(),
        floor,
    )
}

/// (Where the largest is: the note's place, its coordinates only in the
/// detail, mitcad#6644.)
fn left_in_words(
    op: &PocketOp,
    path: &Toolpath,
    tool: &Tool,
    ground: Ground,
    floor: f64,
) -> Option<PlacedNote> {
    let r = tool.radius();
    // (The strip along the walls the stock to leave makes is none.)
    let leave = op.stock_to_leave.max(0.0);
    let left: Vec<LeftArea> = left_on(path, ground, r, floor, leave)?
        .into_iter()
        .filter(|a| a.channel || a.width > 0.6 * r + 2.0 * leave)
        .collect();
    let first = left.first()?;
    let round = |v: f64| (v * 10.0).round() / 10.0 + 0.0;
    let area: f64 = left.iter().map(|a| a.area).sum();
    let places = match left.len() {
        1 => "1 place".to_owned(),
        n => format!("{n} places"),
    };
    let (area, width) = (area.round(), round(first.width));
    let (x, y) = (round(first.at[0]), round(first.at[1]));
    Some(PlacedNote {
        message: format!(
            "Left for a smaller tool: {places} too tight for this one, {area} mm\u{b2} of floor in all, the largest up to {width} mm wide. To clear it, add an Adaptive Clearing with a smaller tool and tick Rest Machining."
        ),
        detail: format!(
            "Left for a smaller tool: {places} too tight for this one, {area} mm\u{b2} of floor in all, the largest up to {width} mm wide at X{x} Y{y}. To clear it, add an Adaptive Clearing with a smaller tool and tick Rest Machining."
        ),
        at: [first.at[0], first.at[1], floor],
    })
}

/// The engagement measured along the cuts at the floor: per step of an
/// eighth of the radius, where the tool is, the engagement of the last
/// stretch of a radius (once there is one) and the move's index.
pub fn engagement_trace(
    path: &Toolpath,
    material: &Region,
    radius: f64,
    z: f64,
) -> Option<Vec<([f64; 2], f64, usize)>> {
    trace_on(path, material.into(), radius, z)
}

/// [`engagement_trace`] on what is left of an area.
fn trace_on(
    path: &Toolpath,
    material: Ground,
    radius: f64,
    z: f64,
) -> Option<Vec<([f64; 2], f64, usize)>> {
    let mut sim = Sim::new(material, radius, z, false)?;
    let mut at: Option<[f64; 3]> = None;
    for m in &path.moves {
        if let Some(from) = at {
            sim.feed(from, m);
        }
        sim.moves += 1;
        at = Some(m.to());
    }
    Some(sim.trace)
}

/// The material at a floor on a grid of a fortieth of the tool's radius,
/// and the engagement of the cuts through it (see [`engagement`]).
#[derive(Clone)]
struct Sim {
    x0: f64,
    y0: f64,
    hm: f64,
    nx: usize,
    ny: usize,
    mat: Vec<bool>,
    radius: f64,
    z: f64,
    window: VecDeque<(f64, f64)>,
    wl: f64,
    wa: f64,
    /// The same over a short stretch ([`BRIEF`]), and how many times the
    /// load that may take: more counts in `peak` (0: not looked at).
    brief: Brief,
    most_brief: f64,
    /// The cells cleared, in order, when they may be put back.
    undo: Option<Vec<usize>>,
    trace: Vec<([f64; 2], f64, usize)>,
    /// The highest engagement since the last checkpoint.
    peak: f64,
    /// The index of the move being fed.
    moves: usize,
    /// The material removed so far (mm²).
    removed: f64,
    /// Room for [`Sim::clear`]'s cells.
    found: Vec<usize>,
}

/// The short stretch of a cut that is looked at beside the whole radius'
/// one (of the tool's radius): a turn at the end of a narrow channel is
/// shorter than a radius, and with the way back in the air behind it took
/// up to twice the load.
const BRIEF: f64 = 0.25;

/// `MITCAD_ADAPTIVE_BRIEF`: how many times the load a cut may take over
/// a stretch as short as [`BRIEF`]; 0: not looked at.
fn most_brief() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_BRIEF")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 1.0)
            .unwrap_or(0.0)
    })
}

/// What the last short stretch of a cut took.
#[derive(Clone, Default)]
struct Brief {
    q: VecDeque<(f64, f64)>,
    l: f64,
    a: f64,
}

impl Brief {
    /// A step more; what the stretch then takes per length, once it is
    /// `reach` long.
    fn push(&mut self, len: f64, area: f64, reach: f64) -> Option<f64> {
        self.q.push_back((len, area));
        self.l += len;
        self.a += area;
        while self.q.len() > 1 && self.q.front().is_some_and(|f| self.l - f.0 >= reach) {
            let f = self.q.pop_front().expect("a stretch");
            self.l -= f.0;
            self.a -= f.1;
        }
        (self.l >= reach * (1.0 - 1e-9)).then(|| self.a / self.l)
    }
}

/// What lies within `reach` of the line from `a` to `b`, row by row of a
/// [`Sim`]'s cells.
struct Band {
    a: [f64; 2],
    b: [f64; 2],
    l: f64,
    u: [f64; 2],
    reach: f64,
}

impl Band {
    fn new(a: [f64; 2], b: [f64; 2], reach: f64) -> Band {
        let l = dist2(a, b);
        let u = if l > 1e-9 {
            [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
        } else {
            [1.0, 0.0]
        };
        Band {
            a,
            b,
            l,
            u,
            reach: reach + 1e-6,
        }
    }

    /// The rows it lies in.
    fn rows(&self, sim: &Sim) -> (usize, usize) {
        let (lo, hi) = (self.a[1].min(self.b[1]), self.a[1].max(self.b[1]));
        let j0 = ((lo - self.reach - sim.y0) / sim.hm).floor().max(0.0) as usize;
        let j1 = (((hi + self.reach - sim.y0) / sim.hm).ceil().max(0.0) as usize).min(sim.ny);
        (j0, j1)
    }

    /// The cells of row `j` it lies in, and up to one more at each end.
    #[inline]
    fn cells(&self, sim: &Sim, j: usize) -> std::ops::Range<usize> {
        let y = sim.y0 + (j as f64 + 0.5) * sim.hm;
        // Where the row crosses the disks at the ends and the two edges
        // between them.
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for c in [self.a, self.b] {
            let left = self.reach * self.reach - (y - c[1]) * (y - c[1]);
            if left >= 0.0 {
                let w = left.sqrt();
                lo = lo.min(c[0] - w);
                hi = hi.max(c[0] + w);
            }
        }
        if self.u[1].abs() > 1e-9 {
            for side in [-self.reach, self.reach] {
                let c = [self.a[0] - side * self.u[1], self.a[1] + side * self.u[0]];
                let t = (y - c[1]) / self.u[1];
                if t >= 0.0 && t <= self.l {
                    let x = c[0] + t * self.u[0];
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
        }
        if lo > hi {
            return 0..0;
        }
        let i1 = (((hi - sim.x0) / sim.hm - 0.5).ceil().max(-1.0) + 1.0) as usize;
        let i1 = i1.min(sim.nx);
        let i0 = ((lo - sim.x0) / sim.hm - 0.5).floor().max(0.0) as usize;
        i0.min(i1)..i1
    }
}

/// A state of a [`Sim`] to go back to.
#[derive(Clone)]
struct Checkpoint {
    undo: usize,
    window: VecDeque<(f64, f64)>,
    wl: f64,
    wa: f64,
    brief: Brief,
    trace: usize,
    moves: usize,
    removed: f64,
}

/// The places of the cells set in `row`, given to `f` in order: sixteen at
/// a time are passed over where none is (most of a map is cut already
/// where the tool goes).
#[inline]
fn each_set(row: &[bool], mut f: impl FnMut(usize)) {
    let (sixteens, rest) = row.as_chunks::<16>();
    let mut at = 0;
    for c in sixteens {
        if c.iter().fold(false, |a, &b| a | b) {
            for (i, &m) in c.iter().enumerate() {
                if m {
                    f(at + i);
                }
            }
        }
        at += 16;
    }
    for (i, &m) in rest.iter().enumerate() {
        if m {
            f(at + i);
        }
    }
}

/// The maps of whole materials, while any [`KeepMaps`] is about.
static MAPS: std::sync::Mutex<Maps> = std::sync::Mutex::new(Maps {
    kept: 0,
    made: Vec::new(),
});

/// An area, its cells' size and its map.
type KeptMap = (Region, u64, std::sync::Arc<Vec<bool>>);

struct Maps {
    kept: usize,
    /// The material, its cells' size and its map.
    made: Vec<KeptMap>,
}

/// A cut an operation before this one made, for rest machining: its tool
/// and its toolpath, in the same coordinates.
#[derive(Clone, Copy, Debug)]
pub struct EarlierCut<'a> {
    pub tool: &'a Tool,
    pub path: &'a Toolpath,
}

/// What earlier operations cut of a floor: every place their tools' ends
/// went at or below it, as lines of the tool's width there.
#[derive(Debug)]
pub(crate) struct Rest {
    /// The stock to leave of the operation planned now: what is left
    /// inside it is not its work.
    leave: f64,
    /// (radius, from, to).
    cuts: Vec<(f64, [f64; 2], [f64; 2])>,
    /// Areas taken as cut as well, but for what is in the second ones (a
    /// guess: [`Rest::guess`]).
    guess: Option<(Vec<Region>, Vec<Region>)>,
    /// The maps made of it: a level's planning asks for the same few again
    /// and again.
    maps: std::sync::Mutex<Vec<RestMap>>,
}

/// A map of what is left of an area.
#[derive(Clone, Debug)]
struct RestMap {
    area: Region,
    /// Its cells' size.
    hm: u64,
    /// With what is too thin to go to as well.
    all: bool,
    /// How many of the cuts are taken out of it.
    cuts: usize,
    map: std::sync::Arc<Vec<bool>>,
}

/// Material earlier operations left thinner than this share of the tool's
/// radius (cusps, the maps' own coarseness) is no work to go to; the tool
/// takes it where it comes along.
const REST_THIN: f64 = 0.1;

impl Rest {
    /// What `before` cut of the floor `z`, for an operation that leaves
    /// `leave` on the walls.
    pub(super) fn at(before: &[EarlierCut], z: f64, leave: f64) -> Rest {
        let mut rest = Rest {
            leave,
            cuts: Vec::new(),
            guess: None,
            maps: std::sync::Mutex::default(),
        };
        rest.add(before, z);
        rest
    }

    /// Whether one of the cuts goes over `p`.
    pub(super) fn cut_over(&self, p: [f64; 2]) -> bool {
        self.cuts.iter().any(|&(r, a, b)| {
            let (d, l) = ([b[0] - a[0], b[1] - a[1]], dist2(a, b));
            let t = if l > 1e-9 {
                (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / (l * l)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            dist2(p, [a[0] + t * d[0], a[1] + t * d[1]]) <= r
        })
    }

    /// This and what `more` cut after it, the maps made of it kept.
    pub(super) fn and(&self, more: &[EarlierCut], z: f64) -> Rest {
        let maps = self
            .maps
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut rest = Rest {
            leave: self.leave,
            cuts: self.cuts.clone(),
            guess: self.guess.clone(),
            maps: std::sync::Mutex::new(maps.iter().filter(|m| m.all).cloned().collect()),
        };
        drop(maps);
        rest.add(more, z);
        rest
    }

    /// This with the areas `cleared` cut too, but for what of `known` it
    /// leaves: what a level will find when the ones between are not made
    /// yet. A path made on a guess is checked with [`holds`].
    pub(super) fn guess(mut self, cleared: Vec<Region>, known: Vec<Region>) -> Rest {
        self.guess = Some((cleared, known));
        self
    }

    fn add(&mut self, before: &[EarlierCut], z: f64) {
        let cuts = &mut self.cuts;
        for cut in before {
            let cutter = crate::stock::Cutter::of(cut.tool);
            // How wide the tool cuts `h` above its tip.
            let width = |h: f64| {
                if cutter.height(cutter.radius) <= h {
                    return cutter.radius;
                }
                let (mut lo, mut hi) = (0.0, cutter.radius);
                for _ in 0..40 {
                    let mid = 0.5 * (lo + hi);
                    if cutter.height(mid) <= h {
                        lo = mid
                    } else {
                        hi = mid
                    }
                }
                lo
            };
            let mut at: Option<[f64; 3]> = None;
            for m in &cut.path.moves {
                let to = m.to();
                let Some(from) = at.replace(to) else { continue };
                if matches!(m, Move::Rapid { .. }) || (from[2] > z + 1e-6 && to[2] > z + 1e-6) {
                    continue;
                }
                let mut p = from;
                for q in move_points(from, m, cutter.radius * 1e-3) {
                    // A piece that goes up or down: in short bits, each as
                    // wide as its higher end cuts.
                    let level = (p[2] - q[2]).abs() < 1e-9;
                    let l = dist2([p[0], p[1]], [q[0], q[1]]).max((p[2] - q[2]).abs());
                    let n = if level {
                        1
                    } else {
                        ((l / (cutter.radius / 32.0)).ceil() as usize).max(1)
                    };
                    let on = |t: f64| [0, 1, 2].map(|k| p[k] + (q[k] - p[k]) * t);
                    for k in 0..n {
                        let a = on(k as f64 / n as f64);
                        let b = on((k + 1) as f64 / n as f64);
                        let h = z - a[2].max(b[2]);
                        if h > -1e-6 {
                            let w = width(h.max(0.0));
                            if w > 0.0 {
                                cuts.push((w, [a[0], a[1]], [b[0], b[1]]));
                            }
                        }
                    }
                    p = q;
                }
            }
        }
    }

    /// The map of `area` (its cells as `made` gives them) without what was
    /// cut; without `all`, also without what is left too thin to go to
    /// ([`REST_THIN`]) inside the stock to leave.
    fn left(
        &self,
        area: &Region,
        of: &Sim,
        all: bool,
        made: impl FnOnce() -> Vec<bool>,
    ) -> std::sync::Arc<Vec<bool>> {
        let hm = of.hm.to_bits();
        // The one with the most of the cuts.
        let find = |all: bool| {
            let maps = self
                .maps
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            maps.iter()
                .filter(|m| m.hm == hm && m.all == all && m.area == *area)
                .max_by_key(|m| m.cuts)
                .map(|m| (m.cuts, m.map.clone()))
        };
        let keep = |all: bool, map: Vec<bool>| {
            let map = std::sync::Arc::new(map);
            let mut maps = self
                .maps
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            maps.push(RestMap {
                area: area.clone(),
                hm,
                all,
                cuts: self.cuts.len(),
                map: map.clone(),
            });
            map
        };
        if !all && let Some((_, map)) = find(false) {
            return map;
        }
        let whole = match find(true) {
            Some((n, map)) if n == self.cuts.len() => map,
            found => {
                let t0 = std::time::Instant::now();
                let (n, map) = found.map_or_else(|| (0, made()), |(n, map)| (n, map.to_vec()));
                let t1 = std::time::Instant::now();
                let mut was = of.blank(map);
                was.clear_lines(&self.cuts[n..]);
                if n == 0
                    && let Some((cleared, known)) = &self.guess
                {
                    let cells = |regions: &[Region]| -> Vec<Vec<bool>> {
                        regions
                            .iter()
                            .map(|r| Area::of_region(r).cells([of.x0, of.y0], of.hm, of.nx, of.ny))
                            .collect()
                    };
                    let (cleared, known) = (cells(cleared), cells(known));
                    for (n, m) in was.mat.iter_mut().enumerate() {
                        *m &= !cleared.iter().any(|c| c[n]) || known.iter().any(|k| k[n]);
                    }
                }
                if asked("MITCAD_ADAPTIVE_TIMES") {
                    eprintln!(
                        "map of {} x {} cells: {:.2} s, {} cuts out of it: {:.2} s",
                        of.nx,
                        of.ny,
                        (t1 - t0).as_secs_f64(),
                        self.cuts.len() - n,
                        t1.elapsed().as_secs_f64()
                    );
                }
                keep(true, was.mat)
            }
        };
        if all {
            return whole;
        }
        keep(false, self.without_thin(whole.to_vec(), area, of))
    }

    /// `map` without what is left too thin to go to.
    fn without_thin(&self, mut map: Vec<bool>, area: &Region, of: &Sim) -> Vec<bool> {
        let (nx, ny, hm) = (of.nx, of.ny, of.hm);
        let inner = shape_offset(&region_shape(area), self.leave.max(0.0) + 0.5 * hm);
        let inner = Area::of_shape(&inner);
        let work: Vec<bool> = (0..nx * ny)
            .map(|n| map[n] && inner.contains(of.center(n % nx, n / nx)))
            .collect();
        let none: Vec<bool> = work.iter().map(|w| !w).collect();
        let half = 0.5 * REST_THIN * of.radius;
        let core: Vec<bool> = walk::distance_to(&none, nx, ny, hm)
            .iter()
            .map(|&d| d >= half)
            .collect();
        let near = walk::distance_to(&core, nx, ny, hm);
        for n in 0..nx * ny {
            if work[n] && near[n] > half + hm {
                map[n] = false;
            }
        }
        map
    }
}

/// The material an adaptive clearing starts from: an area, less what
/// operations before it cut.
#[derive(Clone, Copy)]
pub(crate) struct Ground<'a> {
    area: &'a Region,
    rest: Option<&'a Rest>,
    /// With what is left too thin to go to as well: to check a plan
    /// against, not to make one.
    all: bool,
}

impl<'a> From<&'a Region> for Ground<'a> {
    fn from(area: &'a Region) -> Ground<'a> {
        Ground {
            area,
            rest: None,
            all: false,
        }
    }
}

impl<'a> Ground<'a> {
    fn new(area: &'a Region, rest: Option<&'a Rest>) -> Ground<'a> {
        Ground {
            area,
            rest,
            all: false,
        }
    }

    fn whole(self) -> Ground<'a> {
        Ground { all: true, ..self }
    }
}

/// The map of all of `area` in cells of `hm`, from `made` where it was
/// not made yet: a plan measures its material some ten times over.
fn whole_map(
    area: &Region,
    hm: f64,
    made: impl FnOnce() -> Vec<bool>,
) -> std::sync::Arc<Vec<bool>> {
    let find = |maps: &Maps| {
        maps.made
            .iter()
            .find(|(m, h, _)| *h == hm.to_bits() && m == area)
            .map(|(_, _, map)| map.clone())
    };
    if let Ok(maps) = MAPS.lock()
        && let Some(map) = find(&maps)
    {
        return map;
    }
    let map = std::sync::Arc::new(made());
    if let Ok(mut maps) = MAPS.lock()
        && maps.kept > 0
        && find(&maps).is_none()
    {
        maps.made.push((area.clone(), hm.to_bits(), map.clone()));
    }
    map
}

/// Keeps the maps made while it is about.
struct KeepMaps;

impl KeepMaps {
    fn new() -> KeepMaps {
        if let Ok(mut maps) = MAPS.lock() {
            maps.kept += 1;
        }
        KeepMaps
    }
}

impl Drop for KeepMaps {
    fn drop(&mut self) {
        if let Ok(mut maps) = MAPS.lock() {
            maps.kept -= 1;
            if maps.kept == 0 {
                maps.made = Vec::new();
            }
        }
    }
}

impl Sim {
    /// Where the cells of row `j` within `reach` of `p` lie, a cell or two
    /// more on each side; none when the row is out of reach.
    #[inline]
    fn about(&self, p: [f64; 2], reach: f64, j: usize) -> std::ops::Range<usize> {
        let dy = self.y0 + (j as f64 + 0.5) * self.hm - p[1];
        let left = reach * reach - dy * dy;
        if left < 0.0 {
            return 0..0;
        }
        let w = left.sqrt();
        let a = (((p[0] - w - self.x0) / self.hm - 0.5).floor() - 1.0).max(0.0) as usize;
        let b = (((p[0] + w - self.x0) / self.hm - 0.5).ceil() + 2.0).max(0.0) as usize;
        let b = b.min(self.nx);
        a.min(b)..b
    }

    /// An empty measure on the same cells, holding `mat`.
    fn blank(&self, mat: Vec<bool>) -> Sim {
        Sim {
            mat,
            window: VecDeque::new(),
            brief: Brief::default(),
            undo: None,
            trace: Vec::new(),
            found: Vec::new(),
            ..*self
        }
    }

    fn new<'a>(
        material: impl Into<Ground<'a>>,
        radius: f64,
        z: f64,
        undoable: bool,
    ) -> Option<Sim> {
        let material: Ground = material.into();
        let area = Area::of_region(material.area);
        let (min, max) = area.bounds()?;
        let mut hm = radius / 40.0;
        // Dev knob `MITCAD_ADAPTIVE_BIGSIM`: on a part too
        // large for the fine measure, a coarser one (as fine as the node
        // limit allows) instead of none (none = no walk, rings only).
        let cells = |h: f64| ((max[0] - min[0]) / h + 3.0) * ((max[1] - min[1]) / h + 3.0);
        if setting("MITCAD_ADAPTIVE_BIGSIM").is_ok() && cells(hm) > MAX_NODES as f64 {
            hm *= (cells(hm) / (0.95 * MAX_NODES as f64)).sqrt();
        }
        let x0 = min[0] - hm;
        let y0 = min[1] - hm;
        let nx = ((max[0] - min[0]) / hm).ceil() as usize + 3;
        let ny = ((max[1] - min[1]) / hm).ceil() as usize + 3;
        if nx.saturating_mul(ny) > MAX_NODES {
            return None;
        }
        let mut sim = Sim {
            x0,
            y0,
            hm,
            nx,
            ny,
            mat: Vec::new(),
            radius,
            z,
            window: VecDeque::new(),
            wl: 0.0,
            wa: 0.0,
            brief: Brief::default(),
            most_brief: 0.0,
            undo: undoable.then(Vec::new),
            trace: Vec::new(),
            peak: 0.0,
            moves: 0,
            removed: 0.0,
            found: Vec::new(),
        };
        let cells = || area.cells([x0, y0], hm, nx, ny);
        let map = match material.rest {
            Some(rest) => rest.left(material.area, &sim, material.all, cells),
            None => whole_map(material.area, hm, cells),
        };
        sim.mat = map.to_vec();
        Some(sim)
    }

    fn center(&self, i: usize, j: usize) -> [f64; 2] {
        [
            self.x0 + (i as f64 + 0.5) * self.hm,
            self.y0 + (j as f64 + 0.5) * self.hm,
        ]
    }

    /// Clears the tool's disk at `p`; the area it removed.
    ///
    /// Every try of a plan comes here at each step: a disk holds some 5000
    /// cells and moves an eighth of a radius a step, so nearly all of them
    /// are clear already. Each row is looked at only between the disk's
    /// edges, and a block of cells with no material in one comparison
    /// (mitcad#6058).
    fn clear(&mut self, p: [f64; 2]) -> f64 {
        let (radius, hm) = (self.radius, self.hm);
        let j0 = ((p[1] - radius - self.y0) / hm).floor().max(0.0) as usize;
        let j1 = (((p[1] + radius - self.y0) / hm).ceil().max(0.0) as usize).min(self.ny);
        let r2 = radius * radius;
        let mut count = 0usize;
        let mut found = std::mem::take(&mut self.found);
        for j in j0..j1 {
            let about = self.about(p, radius, j);
            let (row, first) = (j * self.nx, about.start);
            found.clear();
            each_set(&self.mat[row + first..row + about.end], |i| {
                let c = self.center(first + i, j);
                if (c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2) <= r2 {
                    found.push(row + first + i);
                }
            });
            for &n in &found {
                self.mat[n] = false;
            }
            count += found.len();
            if let Some(u) = &mut self.undo {
                u.extend_from_slice(&found);
            }
        }
        self.found = found;
        count as f64 * hm * hm
    }

    /// Clears all that disks sweep along lines (radius, from, to): the cells
    /// whose centers are no farther than that from the line.
    fn clear_lines(&mut self, lines: &[(f64, [f64; 2], [f64; 2])]) {
        // Bands of rows side by side where there is much to do: none
        // touches another's.
        let many = std::thread::available_parallelism().map_or(1, |n| n.get() / 3);
        let n = if lines.len() < 1000 {
            1
        } else {
            many.clamp(1, 4)
        };
        let rows = self.ny.div_ceil(n).max(1);
        let mut mat = std::mem::take(&mut self.mat);
        let sim = &*self;
        let band = |k: usize, mat: &mut [bool]| {
            let first = k * rows;
            for &(radius, a, b) in lines {
                sim.clear_line(mat, first, radius, a, b);
            }
        };
        std::thread::scope(|threads| {
            let mut bands = mat.chunks_mut(rows * self.nx).enumerate();
            let own = bands.next();
            for (k, mat) in bands {
                let band = &band;
                threads.spawn(carried(move || band(k, mat)));
            }
            if let Some((k, mat)) = own {
                band(k, mat);
            }
        });
        self.mat = mat;
    }

    /// [`Sim::clear_lines`] for one line on the rows from `first` on, whose
    /// cells are `mat`.
    fn clear_line(&self, mat: &mut [bool], first: usize, radius: f64, a: [f64; 2], b: [f64; 2]) {
        let hm = self.hm;
        let (y0, y1) = (a[1].min(b[1]) - radius, a[1].max(b[1]) + radius);
        let j0 = (((y0 - self.y0) / hm).floor().max(0.0) as usize).max(first);
        let j1 = (((y1 - self.y0) / hm).ceil().max(0.0) as usize).min(first + mat.len() / self.nx);
        let past = self.x0 + (self.nx as f64 + 1.0) * hm;
        if j0 >= j1 || a[0].min(b[0]) - radius > past || a[0].max(b[0]) + radius < self.x0 - hm {
            return;
        }
        let long = dist2(a, b);
        // Along the line, and across it.
        let u = if long > 1e-12 {
            [(b[0] - a[0]) / long, (b[1] - a[1]) / long]
        } else {
            [1.0, 0.0]
        };
        for j in j0..j1 {
            let y = self.y0 + (j as f64 + 0.5) * hm;
            // Where the row crosses the two disks and the band between.
            let (mut from, mut to) = (f64::INFINITY, f64::NEG_INFINITY);
            for c in [a, b] {
                let w = radius * radius - (y - c[1]).powi(2);
                if w >= 0.0 {
                    from = from.min(c[0] - w.sqrt());
                    to = to.max(c[0] + w.sqrt());
                }
            }
            if long > 1e-12 {
                // |across| <= radius and 0 <= along <= long, each a range of x.
                let dy = y - a[1];
                let range = |m: f64, c: f64, lo: f64, hi: f64| -> (f64, f64) {
                    // lo <= m x + c <= hi
                    if m.abs() < 1e-12 {
                        if c >= lo && c <= hi {
                            (f64::NEG_INFINITY, f64::INFINITY)
                        } else {
                            (f64::INFINITY, f64::NEG_INFINITY)
                        }
                    } else {
                        let (p, q) = ((lo - c) / m, (hi - c) / m);
                        (p.min(q), p.max(q))
                    }
                };
                let along = range(u[0], dy * u[1], 0.0, long);
                let across = range(-u[1], dy * u[0], -radius, radius);
                let (p, q) = (along.0.max(across.0) + a[0], along.1.min(across.1) + a[0]);
                if p <= q {
                    from = from.min(p);
                    to = to.max(q);
                }
            }
            if from > to {
                continue;
            }
            let i0 = ((from - self.x0) / hm - 0.5).ceil().max(0.0) as usize;
            let i1 = ((to - self.x0) / hm - 0.5).floor();
            if i1 < 0.0 {
                continue;
            }
            let i1 = (i1 as usize).min(self.nx - 1);
            if i0 <= i1 {
                let row = (j - first) * self.nx;
                mat[row + i0..=row + i1].fill(false);
            }
        }
    }

    /// Whether the tool's disk touches material at none of `points`.
    fn touches_none(&self, points: &[[f64; 2]]) -> bool {
        // A few far apart first: a way that touches mostly shows there.
        for stride in [32, 8] {
            if points.iter().step_by(stride).any(|&p| self.disk_touches(p)) {
                return false;
            }
        }
        // A stretch at a time: nothing in the whole band swept, nothing at
        // any point of it.
        points
            .chunks(12)
            .all(|some| self.band_empty(some) || !some.iter().any(|&p| self.disk_touches(p)))
    }

    /// Whether any material lies in the tool's disk at `p` (the cells
    /// [`Sim::clear`] takes there).
    fn disk_touches(&self, p: [f64; 2]) -> bool {
        let (radius, hm) = (self.radius, self.hm);
        let j0 = ((p[1] - radius - self.y0) / hm).floor().max(0.0) as usize;
        let j1 = (((p[1] + radius - self.y0) / hm).ceil().max(0.0) as usize).min(self.ny);
        let r2 = radius * radius;
        (j0..j1).any(|j| {
            let about = self.about(p, radius, j);
            let row = &self.mat[j * self.nx + about.start..j * self.nx + about.end];
            if !row.contains(&true) {
                return false;
            }
            let inside = |i: usize| {
                let c = self.center(about.start + i, j);
                (c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2) <= r2
            };
            // (The cells in the disk are next to each other: only those at
            // the row's ends are in doubt.)
            let Some(first) = (0..row.len()).find(|&i| inside(i)) else {
                return false;
            };
            let last = (first..row.len())
                .rev()
                .find(|&i| inside(i))
                .unwrap_or(first);
            row[first..=last].contains(&true)
        })
    }

    /// Whether no material lies in a band that covers the tool's disk at
    /// all of `points` (a little wider than what they sweep).
    fn band_empty(&self, points: &[[f64; 2]]) -> bool {
        let (Some(&a), Some(&b)) = (points.first(), points.last()) else {
            return true;
        };
        let band = Band::new(a, b, 0.0);
        // How far they lie off the line between the ends.
        let off = points.iter().fold(0.0f64, |m, p| {
            let d = [p[0] - a[0], p[1] - a[1]];
            let t = (d[0] * band.u[0] + d[1] * band.u[1]).clamp(0.0, band.l);
            m.max(dist2(*p, [a[0] + t * band.u[0], a[1] + t * band.u[1]]))
        });
        let band = Band::new(a, b, self.radius + off);
        let (j0, j1) = band.rows(self);
        (j0..j1).all(|j| {
            let cells = band.cells(self, j);
            !self.mat[j * self.nx + cells.start..j * self.nx + cells.end].contains(&true)
        })
    }

    /// A print of the material in the box from `lo` to `hi`: two states of
    /// it with the same print are the same.
    fn print_of(&self, lo: [f64; 2], hi: [f64; 2]) -> u64 {
        let cell =
            |v: f64, o: f64, n: usize| (((v - o) / self.hm).floor().max(0.0) as usize).min(n);
        let (i0, i1) = (cell(lo[0], self.x0, self.nx), cell(hi[0], self.x0, self.nx));
        let (j0, j1) = (cell(lo[1], self.y0, self.ny), cell(hi[1], self.y0, self.ny));
        let mix = |h: u64, v: u64| {
            let m =
                u128::from(h ^ v ^ 0x9e37_79b9_7f4a_7c15) * u128::from(0xd6e8_feb8_6659_fd93u64);
            (m as u64) ^ ((m >> 64) as u64)
        };
        let mut h = mix((i0 as u64) << 32 | i1 as u64, (j0 as u64) << 32 | j1 as u64);
        for j in j0..j1 {
            let row = &self.mat[j * self.nx + i0..j * self.nx + i1];
            let (words, rest) = row.as_chunks::<64>();
            for c in words {
                // Sixty-four cells to a word.
                let bits = c.iter().rev().fold(0u64, |a, &b| a << 1 | u64::from(b));
                h = mix(h, bits);
            }
            let bits = rest.iter().rev().fold(1u64, |a, &b| a << 1 | u64::from(b));
            h = mix(h, bits);
        }
        h
    }

    /// The cells within `reach` of `p`, given to `f` a row at a time.
    fn each_row(&self, p: [f64; 2], reach: f64, mut f: impl FnMut(std::ops::Range<usize>)) {
        let (hm, r2) = (self.hm, reach * reach);
        let j0 = ((p[1] - reach - self.y0) / hm).floor().max(0.0) as usize;
        let j1 = (((p[1] + reach - self.y0) / hm).ceil().max(0.0) as usize).min(self.ny);
        for j in j0..j1 {
            let within = |i: usize| {
                let c = self.center(i, j);
                (c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2) <= r2
            };
            let mut about = self.about(p, reach, j);
            while !about.is_empty() && !within(about.start) {
                about.start += 1;
            }
            while !about.is_empty() && !within(about.end - 1) {
                about.end -= 1;
            }
            if !about.is_empty() {
                f(j * self.nx + about.start..j * self.nx + about.end);
            }
        }
    }

    /// A move from `from`: a cut at the floor is measured, a move down to
    /// it (a plunge, a ramp, a helix) only clears what is under it.
    fn feed(&mut self, from: [f64; 3], m: &Move) {
        if matches!(m, Move::Rapid { .. }) {
            // Up out of the cut: a stretch never spans a lift.
            self.window.clear();
            self.wl = 0.0;
            self.wa = 0.0;
            self.brief = Brief::default();
            return;
        }
        let (z, radius) = (self.z, self.radius);
        let to = m.to();
        let floor = (from[2] - z).abs() < 1e-6 && (to[2] - z).abs() < 1e-6;
        let descent = to[2] < from[2] - 1e-9 && to[2] >= z - 1e-6;
        if !(floor || descent) {
            // Up off the floor (Lift Height): a stretch never spans it.
            if (from[2] - z).abs() < 1e-6 && to[2] > z + 1e-6 {
                self.window.clear();
                self.wl = 0.0;
                self.wa = 0.0;
                self.brief = Brief::default();
            }
            return;
        }
        let step = radius / 8.0;
        let mut prev = [from[0], from[1]];
        for q in move_points(from, m, radius * 1e-3) {
            let q2 = [q[0], q[1]];
            let len = dist2(prev, q2);
            let n = ((len / step).ceil() as usize).max(1);
            for k in 1..=n {
                let t = k as f64 / n as f64;
                let p = [
                    prev[0] + (q2[0] - prev[0]) * t,
                    prev[1] + (q2[1] - prev[1]) * t,
                ];
                let removed = self.clear(p);
                self.removed += removed;
                if floor {
                    let l = len / n as f64;
                    self.window.push_back((l, removed));
                    self.wl += l;
                    self.wa += removed;
                    while self.window.len() > 1
                        && self.window.front().is_some_and(|f| self.wl - f.0 >= radius)
                    {
                        let f = self.window.pop_front().expect("a stretch");
                        self.wl -= f.0;
                        self.wa -= f.1;
                    }
                    if self.most_brief > 0.0
                        && let Some(took) = self.brief.push(l, removed, BRIEF * radius)
                    {
                        let e = engagement_of_depth(took / self.most_brief, radius);
                        self.peak = self.peak.max(e);
                    }
                    if self.wl >= radius * (1.0 - 1e-9) {
                        let e = engagement_of_depth(self.wa / self.wl, radius);
                        self.peak = self.peak.max(e);
                        self.trace.push((p, e, self.moves));
                    }
                }
            }
            prev = q2;
        }
    }

    /// Feeds moves from `at`; where the tool is after them.
    fn feed_all(&mut self, mut at: Option<[f64; 3]>, moves: &[Move]) -> Option<[f64; 3]> {
        for m in moves {
            if let Some(from) = at {
                self.feed(from, m);
            }
            self.moves += 1;
            at = Some(m.to());
        }
        at
    }

    /// Whether material is left under the tool (a little inside its
    /// edge) at `p`.
    fn material_under(&self, p: [f64; 2]) -> bool {
        self.material_within(p, self.radius - 2.0 * self.hm)
    }

    /// Whether any material is left within `reach` of `p`.
    fn material_within(&self, p: [f64; 2], reach: f64) -> bool {
        let j0 = ((p[1] - reach - self.y0) / self.hm).floor().max(0.0) as usize;
        let j1 = (((p[1] + reach - self.y0) / self.hm).ceil().max(0.0) as usize).min(self.ny);
        (j0..j1).any(|j| {
            let about = self.about(p, reach.max(0.0), j);
            let mut any = false;
            each_set(
                &self.mat[j * self.nx + about.start..j * self.nx + about.end],
                |i| {
                    any |= dist2(self.center(about.start + i, j), p) < reach;
                },
            );
            any
        })
    }

    fn checkpoint(&mut self) -> Checkpoint {
        self.peak = 0.0;
        Checkpoint {
            undo: self.undo.as_ref().map_or(0, Vec::len),
            window: self.window.clone(),
            wl: self.wl,
            wa: self.wa,
            brief: self.brief.clone(),
            trace: self.trace.len(),
            moves: self.moves,
            removed: self.removed,
        }
    }

    fn rollback(&mut self, cp: &Checkpoint) {
        if let Some(u) = &mut self.undo {
            for n in u.drain(cp.undo..) {
                self.mat[n] = true;
            }
        }
        self.window = cp.window.clone();
        self.wl = cp.wl;
        self.wa = cp.wa;
        self.brief = cp.brief.clone();
        self.trace.truncate(cp.trace);
        self.moves = cp.moves;
        self.removed = cp.removed;
        self.peak = 0.0;
    }
}

/// How the tool gets to the start of a run.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Link {
    /// Down a helix round the middle of a part, at the run's start.
    Helix(Helix),
    /// Down by the operation's entry along the run.
    Enter,
    /// Straight down at the plunge feed in a hole drilled there.
    Drilled,
    /// To the start at the feed, at the floor (along the run's `via`,
    /// then straight).
    Feed,
    /// Up to the retract height, over, straight down at the plunge feed.
    Lift,
}

/// A stretch of the path at the floor and the way to its start.
#[derive(Clone, Debug)]
struct Run {
    start: [f64; 2],
    path: Path,
    link: Link,
    /// With [`Link::Feed`]: the way at the floor, from where the tool is,
    /// before the straight line to the start (back along a cut already
    /// made, where the straight way is not clear).
    via: Path,
    /// Both Ways: the front cut from its end back, against the
    /// operation's direction.
    back: bool,
}

/// What every run of a level is cut with.
struct Cuts<'a> {
    heights: Heights,
    cutting: Cutting,
    entry: Entry,
    space: &'a EntrySpace<'a>,
    /// How far above a level's top its helix or ramp starts.
    ramp_clearance: f64,
    /// The tool's radius, and how high its ways back are lifted.
    radius: f64,
    lift: f64,
}

/// The runs at every level.
fn emit(runs: &[Run], levels: &[f64], top: f64, c: &Cuts) -> Toolpath {
    emit_with(runs, levels, top, c, &|_| (c.cutting.feed, 0.0, Vec::new()))
}

/// The runs at every level, the way from cut to cut where the tool stays
/// down of run `i` at the feed and lifted by the height `link(i)` gives.
fn emit_with(
    runs: &[Run],
    levels: &[f64],
    top: f64,
    c: &Cuts,
    link: &dyn Fn(usize) -> (f64, f64, Vec<(f64, f64)>),
) -> Toolpath {
    let mut b = PathBuilder::new();
    let mut entered = false;
    for (li, &z) in levels.iter().enumerate() {
        let top = if li == 0 { top } else { levels[li - 1] };
        for (i, run) in runs.iter().enumerate() {
            emit_run(&mut b, run, top, z, entered, c, link(i));
            entered = true;
        }
    }
    if let Some(end) = b.at() {
        b.rapid([end[0], end[1], c.heights.clearance]);
    }
    b.finish()
}

/// One run at the floor `z` (the level above at `top`): the way to its
/// start, then its cut.
/// Dev knob `MITCAD_ADAPTIVE_FASTDOWN`: onto floor this operation has cut the
/// tool comes down at the No-Engagement Feedrate, the last quarter
/// millimetre at the cutting feed, not at the plunge feed (there is
/// nothing to plunge into).
fn fast_down() -> bool {
    static F: Once<bool> = Once::new();
    *F.get_or_init(|| setting("MITCAD_ADAPTIVE_FASTDOWN").is_ok_and(|v| v != "0" && !v.is_empty()))
}

/// Dev knob `MITCAD_ADAPTIVE_RISE` (times the lift height, 0 = off): on its ways
/// back over floor already cut the tool rises along the way's beginning and
/// comes down along its end, each over this many times the lift height,
/// instead of stopping to go straight up and straight down. A way that
/// takes no more than a sliver at the end of the cut before it is clear
/// rises from its start too (it stayed on the floor: small hooks at the
/// cuts' ends).
fn rise_out() -> f64 {
    static F: Once<f64> = Once::new();
    *F.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_RISE")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(0.0)
    })
}

/// How long the ramps up and down of a way at `lift` are ([`rise_out`]),
/// for a tool of radius `r`; none (straight up and down) when off.
fn rise_over(lift: f64, r: f64) -> Option<f64> {
    (rise_out() > 0.0 && lift > 0.0).then(|| (rise_out() * lift).max(0.25 * r))
}

/// The piece `t0..t1` of `way`, on floor already cut at `z`: rising along
/// its beginning at the feed `rise`, over at `lift` and the feed `over`,
/// and down along its end, the last quarter millimetre at the feed `cut`.
/// The ramps are `ramp` long; a way too short for them goes less high, no
/// steeper.
fn hop_along(
    b: &mut PathBuilder,
    way: &Path,
    (t0, t1): (f64, f64),
    z: f64,
    (lift, ramp): (f64, f64),
    [rise, over, cut]: [f64; 3],
) {
    let long = ramp.min(0.5 * (t1 - t0));
    let lift = lift * long / ramp;
    if lift < 1e-6 {
        way.slice(t0, t1).cut(b, z, z, cut);
        return;
    }
    let near = 0.25_f64.min(lift);
    let (up, down, last) = (t0 + long, t1 - long, t1 - long * near / lift);
    way.slice(t0, up).cut(b, z, z + lift, rise);
    way.slice(up, down).cut(b, z + lift, z + lift, over);
    way.slice(down, last)
        .cut(b, z + lift, z + near, over.max(cut));
    way.slice(last, t1).cut(b, z + near, z, cut);
}

/// Down at `p` onto floor already cut (see [`fast_down`]).
fn down_on_cut(b: &mut PathBuilder, p: [f64; 2], z: f64, fast: f64, c: &Cuts) {
    if fast_down() {
        b.line([p[0], p[1], z + 0.25], fast.max(c.cutting.feed));
        b.line([p[0], p[1], z], c.cutting.feed);
    } else {
        b.line([p[0], p[1], z], c.cutting.plunge_feed);
    }
}

fn emit_run(
    b: &mut PathBuilder,
    run: &Run,
    top: f64,
    z: f64,
    entered: bool,
    c: &Cuts,
    (link_feed, lift, spans): (f64, f64, Vec<(f64, f64)>),
) {
    let s = run.start;
    let plunge = c.cutting.plunge_feed;
    let feeds = c.cutting.entry_feeds();
    let hop = if entered {
        c.heights.retract
    } else {
        c.heights.clearance
    };
    // Ramp Clearance Height: the helix or the ramp starts this
    // far above the top, no higher than the retract height.
    let ramp_top = (top + c.ramp_clearance).min(c.heights.approach()).max(top);
    match run.link {
        Link::Helix(h) => {
            b.retract_to(s, hop);
            b.rapid([s[0], s[1], c.heights.approach()]);
            h.cut(b, s, ramp_top, z, feeds);
        }
        Link::Enter => {
            b.retract_to(s, hop);
            b.rapid([s[0], s[1], c.heights.approach()]);
            enter(b, &c.entry, &run.path, ramp_top, z, feeds, c.space);
        }
        Link::Drilled => {
            b.retract_to(s, hop);
            b.rapid([s[0], s[1], c.heights.approach()]);
            b.line([s[0], s[1], z], plunge);
        }
        Link::Feed if lift > 0.0 && !spans.is_empty() => {
            // Up off the floor only over the pieces `t0..t1` of the way
            // (the way and the line to the start) that cut nothing
            // (`lift_spans`): at the cutting feed to each, up, over, down
            // onto the floor already cut, and on at the cutting feed.
            let full = link_way(run, b.at().map(|a| [a[0], a[1]]));
            let mut done = 0.0;
            for (t0, t1) in spans {
                if let Some(ramp) = rise_over(lift, c.radius) {
                    let feed = c.cutting.feed;
                    full.slice(done, t0).cut(b, z, z, feed);
                    hop_along(b, &full, (t0, t1), z, (lift, ramp), [feed, link_feed, feed]);
                    done = t1;
                    continue;
                }
                if let (Some(p0), Some(p1)) = (full.point_at(t0), full.point_at(t1)) {
                    full.slice(done, t0).cut(b, z, z, c.cutting.feed);
                    b.line([p0[0], p0[1], z + lift], link_feed);
                    full.slice(t0, t1).cut(b, z + lift, z + lift, link_feed);
                    b.line([p1[0], p1[1], z + lift], link_feed);
                    down_on_cut(b, p1, z, link_feed, c);
                    done = t1;
                }
            }
            full.slice(done, full.length()).cut(b, z, z, c.cutting.feed);
            b.line([s[0], s[1], z], c.cutting.feed);
        }
        Link::Feed if lift > 0.0 => {
            // Up off the floor, over, and down onto the next cut's start.
            if let Some(ramp) = rise_over(lift, c.radius) {
                let full = link_way(run, b.at().map(|a| [a[0], a[1]]));
                let feeds = [link_feed, link_feed, c.cutting.feed];
                hop_along(b, &full, (0.0, full.length()), z, (lift, ramp), feeds);
                run.path.cut(b, z, z, c.cutting.feed);
                return;
            }
            if let Some(at) = b.at() {
                b.line([at[0], at[1], z + lift], link_feed);
            }
            run.via.cut(b, z + lift, z + lift, link_feed);
            b.line([s[0], s[1], z + lift], link_feed);
            down_on_cut(b, s, z, link_feed, c);
        }
        Link::Feed => {
            run.via.cut(b, z, z, link_feed);
            b.line([s[0], s[1], z], link_feed);
        }
        Link::Lift => match run.via.start() {
            // Down beside the start, on ground cut, and in at the feed.
            Some(at) => {
                b.retract_to(at, hop);
                b.rapid([at[0], at[1], c.heights.approach()]);
                down_on_cut(b, at, z, link_feed, c);
                run.via.cut(b, z, z, c.cutting.feed);
                b.line([s[0], s[1], z], c.cutting.feed);
            }
            None => {
                b.retract_to(s, hop);
                b.rapid([s[0], s[1], c.heights.approach()]);
                b.line([s[0], s[1], z], plunge);
            }
        },
    }
    run.path.cut(b, z, z, c.cutting.feed);
}

/// The step from a ring of radius `prev` round a cleared middle to the
/// next, so that the next ring's outer sweep (the tool's radius `r`
/// farther out) removes no more per length than a straight cut `e` deep:
/// `((p + s + r)^2 - (p + r)^2) / (2 (p + s)) = e`. Far from the middle
/// it tends to `e`.
fn ring_step(prev: f64, r: f64, e: f64) -> f64 {
    let a = prev + r - e;
    let q = 2.0 * e * prev;
    let s = if q > 0.0 {
        q / (a + (a * a + q).sqrt())
    } else {
        0.0
    };
    s.clamp(0.25 * e, e)
}

/// The points of a spiral at the floor that opens the middle `m` of a
/// part from a plunge (or a ramp) there out to `radius`, then once round
/// at it, counter-clockwise when `ccw`; for a tool of radius `r`, each
/// stretch removing no more than a straight cut `e` deep.
///
/// The tool's sweep reaches `rho + r` from `m` when its center is `rho`
/// out; moving on by `dl` it takes `2 pi (rho + r) d rho` of material, so
/// the spiral grows by `d rho / dl = e / (2 pi (rho + r))`, a turn
/// `e rho / (rho + r)` out from the one before. Straight round the hole
/// instead, a ring would take at least the tool's radius per length.
/// From `m` the tool first goes straight out by a hundredth of `e` and
/// once round there: growing the plunge's hole that far takes
/// `(2 + 2 pi) r e / 100` at most, within the margin a stretch of one
/// radius has below the limit (a ninth of `e` deep, `e` being 90 % of the
/// limit's depth).
fn opening_spiral(m: [f64; 2], radius: f64, r: f64, e: f64, ccw: bool) -> Vec<[f64; 2]> {
    // The chords keep this close to the curve.
    const SAG: f64 = 0.005;
    let sign = if ccw { 1.0 } else { -1.0 };
    let at = |rho: f64, a: f64| [m[0] + rho * a.cos(), m[1] + sign * rho * a.sin()];
    // The angle of a chord at `rho`: within the sag, at most an eighth
    // of a turn.
    let turn = |rho: f64| {
        if rho > 2.0 * SAG {
            (2.0 * (1.0 - SAG / rho).acos()).min(PI / 4.0)
        } else {
            PI / 4.0
        }
    };
    let mut rho = (e / 100.0).min(radius);
    let mut a = 0.0;
    let mut pts = vec![m, at(rho, a)];
    while rho < radius {
        let da = turn(rho);
        // The growth at the start of the chord, which is the slower, over
        // the chord's shortest length.
        let chord = 2.0 * rho * (da / 2.0).sin();
        rho = (rho + e * chord / (2.0 * PI * (rho + r))).min(radius);
        a += da;
        pts.push(at(rho, a));
    }
    // Once round at the radius, so that the whole circle is cleared.
    let end = a + 2.0 * PI;
    while a < end - 1e-9 {
        a = (a + turn(radius)).min(end);
        pts.push(at(radius, a));
    }
    pts
}

/// A grid of nodes over an area, labelled by the parts of the area they
/// are in.
struct Grid {
    x0: f64,
    y0: f64,
    h: f64,
    nx: usize,
    ny: usize,
    /// The part of the area each node is in; `usize::MAX` outside.
    comp: Vec<usize>,
}

const OUTSIDE: usize = usize::MAX;
const UNLABELLED: usize = usize::MAX - 1;

/// The steps to a node's eight neighbours.
const NEIGHBOURS: [(i64, i64); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

impl Grid {
    fn new(area: &Area, h: f64) -> Option<Grid> {
        let (min, max) = area.bounds()?;
        let x0 = min[0] - 2.0 * h;
        let y0 = min[1] - 2.0 * h;
        let nx = ((max[0] - min[0]) / h).ceil() as usize + 5;
        let ny = ((max[1] - min[1]) / h).ceil() as usize + 5;
        if nx.saturating_mul(ny) > MAX_NODES {
            return None;
        }
        let mut g = Grid {
            x0,
            y0,
            h,
            nx,
            ny,
            comp: Vec::new(),
        };
        let comp: Vec<usize> = (0..nx * ny)
            .map(|n| {
                if area.contains(g.pos(n)) {
                    UNLABELLED
                } else {
                    OUTSIDE
                }
            })
            .collect();
        g.comp = comp;
        Some(g)
    }

    fn pos(&self, n: usize) -> [f64; 2] {
        [
            self.x0 + (n % self.nx) as f64 * self.h,
            self.y0 + (n / self.nx) as f64 * self.h,
        ]
    }

    fn node(&self, i: i64, j: i64) -> Option<usize> {
        (i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny)
            .then_some(j.max(0) as usize * self.nx + i.max(0) as usize)
    }

    fn in_comp(&self, i: i64, j: i64, c: usize) -> bool {
        self.node(i, j).is_some_and(|n| self.comp[n] == c)
    }

    /// Labels the parts (nodes joined side by side); their number.
    fn label(&mut self) -> usize {
        let mut count = 0;
        for start in 0..self.comp.len() {
            if self.comp[start] != UNLABELLED {
                continue;
            }
            self.comp[start] = count;
            let mut queue = vec![start];
            while let Some(n) = queue.pop() {
                let (i, j) = ((n % self.nx) as i64, (n / self.nx) as i64);
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if let Some(m) = self.node(i + dx, j + dy)
                        && self.comp[m] == UNLABELLED
                    {
                        self.comp[m] = count;
                        queue.push(m);
                    }
                }
            }
            count += 1;
        }
        count
    }

    /// The nodes of part `c` next to a node outside it.
    fn boundary(&self, c: usize) -> Vec<usize> {
        (0..self.comp.len())
            .filter(|&n| {
                self.comp[n] == c && {
                    let (i, j) = ((n % self.nx) as i64, (n / self.nx) as i64);
                    [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|&(dx, dy)| !self.in_comp(i + dx, j + dy, c))
                }
            })
            .collect()
    }

    /// The shortest distances within part `c` from the sources (a node
    /// and its starting distance), the same in every direction.
    ///
    /// Each node is reached from an anchor it sees: a source, or a node
    /// on a corner the way bends round. Its distance is the anchor's plus
    /// the straight line to it, so that the levels round a source are
    /// circles, not polygons of the grid's directions. A node takes a
    /// neighbour's anchor when the node a step from it towards the anchor
    /// is in the part and reached as straight from that anchor (it sees
    /// it); where that node is outside, or reached round a corner, the way
    /// to the anchor is blocked, and the node is anchored on the neighbour
    /// it comes from instead, so that the way bends there. The sight is
    /// judged on the nodes, so a way may graze a corner by under a grid
    /// step. A step only passes between nodes of the part (a diagonal one
    /// only past two of its nodes).
    fn distances(&self, c: usize, sources: &[(usize, f64)]) -> (Vec<f64>, Vec<usize>) {
        let len = self.comp.len();
        let mut d = vec![f64::INFINITY; len];
        let mut anchor = vec![usize::MAX; len];
        let mut done = vec![false; len];
        let mut heap = BinaryHeap::new();
        for &(n, v) in sources {
            if self.comp[n] == c && v < d[n] {
                d[n] = v;
                heap.push(Reverse((v.to_bits(), n, n)));
            }
        }
        let ij = |n: usize| ((n % self.nx) as i64, (n / self.nx) as i64);
        let length = |a: usize, b: usize| {
            let (pa, pb) = (self.pos(a), self.pos(b));
            (pa[0] - pb[0]).hypot(pa[1] - pb[1])
        };
        // The step from node `n` to its neighbour `dx, dy` away passes
        // within the part.
        let passes = |n: usize, dx: i64, dy: i64| {
            let (i, j) = ij(n);
            self.in_comp(i + dx, j + dy, c)
                && (dx == 0
                    || dy == 0
                    || (self.in_comp(i + dx, j, c) && self.in_comp(i, j + dy, c)))
        };
        // Slack for anchors that reach a node about as near as another.
        let slack = 0.05 * self.h;
        // Node `t` sees `a` (a finished node): straight from a neighbour,
        // or through the node a step from `t` towards `a`, finished and
        // reached about as straight from `a`.
        let sees = |t: usize, a: usize, d: &[f64], done: &[bool]| {
            if a == t {
                return true;
            }
            let (pt, pa) = (self.pos(t), self.pos(a));
            let dist = (pa[0] - pt[0]).hypot(pa[1] - pt[1]);
            let (ti, tj) = ij(t);
            let q = if dist <= 1.5 * self.h {
                a
            } else {
                let fx = (pt[0] + self.h * (pa[0] - pt[0]) / dist - self.x0) / self.h;
                let fy = (pt[1] + self.h * (pa[1] - pt[1]) / dist - self.y0) / self.h;
                match self.node(fx.round() as i64, fy.round() as i64) {
                    Some(q) => q,
                    None => return false,
                }
            };
            let (qi, qj) = ij(q);
            let (dx, dy) = (qi - ti, qj - tj);
            if dx.abs() > 1 || dy.abs() > 1 || !passes(t, dx, dy) {
                return false;
            }
            q == a || (done[q] && d[q] <= d[a] + length(q, a) + slack)
        };
        while let Some(Reverse((bits, t, a))) = heap.pop() {
            if done[t] {
                continue;
            }
            if !sees(t, a, &d, &done) {
                // Blocked: from the finished neighbours instead, each by
                // its anchor where `t` sees it, else anchored on it.
                let mut best: Option<(f64, usize)> = None;
                for (dx, dy) in NEIGHBOURS {
                    let (i, j) = ij(t);
                    let Some(n) = self.node(i + dx, j + dy) else {
                        continue;
                    };
                    if !done[n] || !passes(t, dx, dy) {
                        continue;
                    }
                    let k = if sees(t, anchor[n], &d, &done) {
                        anchor[n]
                    } else {
                        n
                    };
                    let v = d[k] + length(t, k);
                    if best.is_none_or(|(b, _)| v < b) {
                        best = Some((v, k));
                    }
                }
                if let Some((v, k)) = best {
                    d[t] = v;
                    heap.push(Reverse((v.to_bits(), t, k)));
                } else {
                    d[t] = f64::INFINITY;
                }
                continue;
            }
            let v = f64::from_bits(bits);
            d[t] = v;
            anchor[t] = a;
            done[t] = true;
            for (dx, dy) in NEIGHBOURS {
                if !passes(t, dx, dy) {
                    continue;
                }
                let (i, j) = ij(t);
                let m = self.node(i + dx, j + dy).expect("a node of the part");
                if done[m] {
                    continue;
                }
                let nv = d[a] + length(m, a);
                if nv < d[m] {
                    d[m] = nv;
                    heap.push(Reverse((nv.to_bits(), m, a)));
                }
            }
        }
        for n in 0..len {
            if !done[n] {
                d[n] = f64::INFINITY;
                anchor[n] = usize::MAX;
            }
        }
        (d, anchor)
    }

    /// The distance at `p` from the nodes of part `c` round it, `None`
    /// where none of them is in the part.
    fn value_at(&self, d: &[f64], c: usize, p: [f64; 2]) -> Option<f64> {
        let fx = (p[0] - self.x0) / self.h;
        let fy = (p[1] - self.y0) / self.h;
        let (i, j) = (fx.floor() as i64, fy.floor() as i64);
        let (u, v) = (fx - i as f64, fy - j as f64);
        let mut sum = 0.0;
        let mut weight = 0.0;
        for (di, dj, w) in [
            (0, 0, (1.0 - u) * (1.0 - v)),
            (1, 0, u * (1.0 - v)),
            (1, 1, u * v),
            (0, 1, (1.0 - u) * v),
        ] {
            if let Some(n) = self.node(i + di, j + dj)
                && self.comp[n] == c
                && d[n].is_finite()
                && w > 1e-12
            {
                sum += w * d[n];
                weight += w;
            }
        }
        (weight > 1e-12).then_some(sum / weight)
    }

    /// The new stretches of the level line `rho` of part `c`'s distances
    /// (with their nodes' `anchor`s, as [`Grid::distances`] gives them;
    /// the grid is over `area`): its fronts, and the stretches along the
    /// part's edge that were beyond the level `prev`. Each runs with the
    /// inside (`d <= rho`) on its left; `true` for a closed one (its last
    /// point is its first).
    fn level_runs(
        &self,
        d: &[f64],
        anchor: &[usize],
        area: &Area,
        c: usize,
        rho: f64,
        prev: f64,
    ) -> Vec<(Vec<[f64; 2]>, bool)> {
        let val = |n: usize| {
            if self.comp[n] == c && d[n].is_finite() {
                d[n]
            } else {
                BIG
            }
        };
        let nx = self.nx;
        // The point on an edge (2 n: from node n to its right, 2 n + 1:
        // to the node above) where the values pass `rho`. Where one end is
        // outside the part, the distance goes on past the inside end, from
        // its anchor, as far as the edge of the area (found by halving):
        // the level comes out where it is, not on the inside node, a grid
        // step short of the edge in steps.
        let edge_point = |e: usize| {
            let a = e / 2;
            let b = if e.is_multiple_of(2) { a + 1 } else { a + nx };
            let (va, vb) = (val(a), val(b));
            let (pa, pb) = (self.pos(a), self.pos(b));
            let at = |t: f64| [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t];
            let outside = (vb >= BIG / 2.0) != (va >= BIG / 2.0);
            if !outside {
                return at(((rho - va) / (vb - va)).clamp(0.0, 1.0));
            }
            // From the inside end `pi` towards the outside one `po`.
            let (ni, vi, pi, po) = if va < BIG / 2.0 {
                (a, va, pa, pb)
            } else {
                (b, vb, pb, pa)
            };
            let k = anchor[ni];
            let reach = if k == usize::MAX {
                0.0
            } else {
                let pk = self.pos(k);
                let vo = d[k] + (po[0] - pk[0]).hypot(po[1] - pk[1]);
                if vo > vi {
                    ((rho - vi) / (vo - vi)).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            };
            let along = |t: f64| [pi[0] + (po[0] - pi[0]) * t, pi[1] + (po[1] - pi[1]) * t];
            // The edge of the area between the two ends, from inside.
            let (mut lo, mut hi) = (0.0, 1.0);
            if reach > 0.0 && area.contains(along(reach)) {
                lo = reach;
            } else if reach > 0.0 {
                for _ in 0..16 {
                    let mid = 0.5 * (lo + hi);
                    if area.contains(along(mid)) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                lo = lo.min(reach);
            }
            along(lo)
        };
        struct Piece {
            from: usize,
            to: usize,
            new: bool,
        }
        let mut pieces: Vec<Piece> = Vec::new();
        let mut by_from: HashMap<usize, usize> = HashMap::new();
        for j in 0..self.ny - 1 {
            for i in 0..nx - 1 {
                let n = j * nx + i;
                let corners = [n, n + 1, n + 1 + nx, n + nx];
                let edges = [2 * n, 2 * (n + 1) + 1, 2 * (n + nx), 2 * n + 1];
                let v = corners.map(val);
                let inside = v.map(|x| x <= rho);
                if inside.iter().all(|&x| x) || inside.iter().all(|&x| !x) {
                    continue;
                }
                // Crossings round the cell counter-clockwise: leaving the
                // inside (an exit) or coming into it.
                let crossings: Vec<(usize, bool)> = (0..4)
                    .filter(|&k| inside[k] != inside[(k + 1) % 4])
                    .map(|k| (k, inside[k]))
                    .collect();
                let m = crossings.len();
                let middle_inside = (v[0] + v[1] + v[2] + v[3]) / 4.0 <= rho;
                for (p, &(ke, exit)) in crossings.iter().enumerate() {
                    if !exit {
                        continue;
                    }
                    // A saddle joins the inside corners when its middle is
                    // inside: an exit goes to the next entry, else to the
                    // one before.
                    let q = if middle_inside {
                        (1..m).map(|o| (p + o) % m).find(|&q| !crossings[q].1)
                    } else {
                        (1..m).map(|o| (p + m - o) % m).find(|&q| !crossings[q].1)
                    };
                    let Some(q) = q else {
                        continue;
                    };
                    let kn = crossings[q].0;
                    let touches_outside =
                        |k: usize| v[k] >= BIG / 2.0 || v[(k + 1) % 4] >= BIG / 2.0;
                    let along_edge = touches_outside(ke) || touches_outside(kn);
                    let new = !along_edge
                        || [ke, kn].iter().any(|&k| {
                            [v[k], v[(k + 1) % 4]]
                                .iter()
                                .any(|&x| x < BIG / 2.0 && x > prev)
                        });
                    by_from.insert(edges[ke], pieces.len());
                    pieces.push(Piece {
                        from: edges[ke],
                        to: edges[kn],
                        new,
                    });
                }
            }
        }
        let mut used = vec![false; pieces.len()];
        let mut runs = Vec::new();
        for first in 0..pieces.len() {
            if used[first] {
                continue;
            }
            let mut chain = Vec::new();
            let mut k = first;
            loop {
                if used[k] {
                    break;
                }
                used[k] = true;
                chain.push(k);
                match by_from.get(&pieces[k].to) {
                    Some(&next) => k = next,
                    None => break,
                }
            }
            let last = *chain.last().expect("a piece");
            let closed = by_from.get(&pieces[last].to) == Some(&chain[0]);
            let n = chain.len();
            if chain.iter().all(|&k| pieces[k].new) {
                let mut pts: Vec<[f64; 2]> =
                    chain.iter().map(|&k| edge_point(pieces[k].from)).collect();
                pts.push(edge_point(pieces[last].to));
                runs.push((pts, closed));
                continue;
            }
            // Start just after an old piece, so that every new stretch is
            // whole.
            let begin = if closed {
                (0..n)
                    .find(|&k| !pieces[chain[k]].new && pieces[chain[(k + 1) % n]].new)
                    .map(|k| (k + 1) % n)
                    .unwrap_or(0)
            } else {
                0
            };
            let mut current: Vec<[f64; 2]> = Vec::new();
            for o in 0..n {
                let k = chain[(begin + o) % n];
                if pieces[k].new {
                    if current.is_empty() {
                        current.push(edge_point(pieces[k].from));
                    }
                    current.push(edge_point(pieces[k].to));
                } else if !current.is_empty() {
                    runs.push((std::mem::take(&mut current), false));
                }
            }
            if !current.is_empty() {
                runs.push((current, false));
            }
        }
        runs
    }
}

/// The points of a polyline with those closer than `tol` to the line
/// through their neighbours left out (Douglas and Peucker).
fn simplify(points: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    let n = points.len();
    if n <= 2 {
        return points.to_vec();
    }
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0, n - 1)];
    while let Some((a, b)) = stack.pop() {
        let chord = Segment {
            start: points[a],
            end: points[b],
            arc: None,
        };
        let mut far = 0.0;
        let mut at = a;
        for (k, p) in points.iter().enumerate().take(b).skip(a + 1) {
            let d = path::seg_distance(&chord, *p);
            if d > far {
                far = d;
                at = k;
            }
        }
        if far > tol {
            keep[at] = true;
            stack.push((a, at));
            stack.push((at, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(*p))
        .collect()
}

/// A closed polyline (its last point its first) simplified in two halves.
fn simplify_closed(points: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    let n = points.len();
    if n < 5 {
        return points.to_vec();
    }
    let mid = n / 2;
    let mut a = simplify(&points[..=mid], tol);
    let b = simplify(&points[mid..], tol);
    a.pop();
    a.extend(b);
    a
}

/// The index of the point of a closed polyline (`body`, its first point
/// not repeated) `dist` along it from point `k`.
fn advance(body: &[[f64; 2]], k: usize, dist: f64) -> usize {
    let n = body.len();
    let mut along = 0.0;
    let mut i = k;
    for _ in 0..n {
        let next = (i + 1) % n;
        along += dist2(body[i], body[next]);
        i = next;
        if along >= dist {
            break;
        }
    }
    i
}

/// Whether the straight way from `a` to `b` keeps inside the region and
/// `clear` from its outlines, checked every `step` (between the checks a
/// way passing a corner comes closer by less than `step^2 / (8 clear)`,
/// which the checks inside the way allow for; with `clear` less than
/// `step`, as in 3D roughing's room, the checks keep as far from a sharp
/// corner as half a step past it reaches).
/// With a Minimum Cutting Radius, the area the tool's center may go: within
/// `radius` of the `core` (the region kept the walls' offset plus the
/// radius from them), so that every inside corner is an arc of `radius`.
struct Rounded {
    core: path::Near,
    area: Area,
    radius: f64,
}

impl Rounded {
    /// How far the tool's center at `p` may still go before it leaves the
    /// rounded area (negative outside it).
    fn room(&self, p: [f64; 2]) -> f64 {
        let d = self.core.distance(p);
        if self.area.contains(p) {
            self.radius + d
        } else {
            self.radius - d
        }
    }
}

/// The offset `by` of a pocket's `shape` in from its walls, its inside
/// corners rounded to `round` (the shape offset `by + round` in, then
/// `round` back out), by Pocket's offsets ([`shape_offset`], mitcad#5918).
fn rounded_offset(shape: &Shape<f64>, by: f64, round: f64) -> Shape<f64> {
    if round <= 0.0 {
        return shape_offset(shape, by);
    }
    let core = shape_offset(shape, by + round);
    if is_empty(&core) {
        return core;
    }
    shape_offset(&core, -round)
}

/// Whether the straight way from `a` to `b` keeps the tool's center
/// `clear` inside the region (its outlines indexed, mitcad#5987), checked
/// every `step`.
fn way_clear(
    edges: &path::Edges,
    clear: f64,
    round: Option<&Rounded>,
    a: [f64; 2],
    b: [f64; 2],
    step: f64,
) -> bool {
    let n = ((dist2(a, b) / step).ceil() as usize).max(1);
    let between = (clear + step * step / (4.0 * clear.max(step)))
        .max((clear * clear + step * step / 4.0).sqrt());
    let long = dist2(a, b);
    let mut k = 0;
    while k <= n {
        let t = k as f64 / n as f64;
        let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let need = if k == 0 || k == n {
            clear - 1e-6
        } else {
            between
        };
        let far = edges.distance(p);
        if far < need || !edges.inside(p) {
            return false;
        }
        let mut room = far - between;
        if let Some(rd) = round {
            let free = rd.room(p);
            if free < need - clear {
                return false;
            }
            room = room.min(free - (between - clear));
        }
        // On over the points nearer than what room there is: the distances
        // change no faster than the point moves.
        let free_steps = ((room - 1e-6) * n as f64 / long.max(1e-12)).ceil();
        k += if free_steps > 1.0 {
            (free_steps as usize).min(n + 1)
        } else {
            1
        };
    }
    ends_clear(edges, clear, round, a, b, long / n as f64)
}

/// The rest of [`way_clear`] where the room asked for is less than the
/// checks are apart (`step`; a 3D level's room is the center's own area,
/// kept a hair off its edge): between an end, which may lie on the wall's
/// line, and the check next to it a sharp corner could reach in. Both ends
/// are gone through in steps of the room there is, half of `clear` at
/// least: the way comes no nearer than three quarters of it.
fn ends_clear(
    edges: &path::Edges,
    clear: f64,
    round: Option<&Rounded>,
    a: [f64; 2],
    b: [f64; 2],
    step: f64,
) -> bool {
    if clear >= step {
        return true;
    }
    let long = dist2(a, b);
    let least = (0.5 * clear).max(1e-3);
    let holds = |from: f64, to: f64| {
        let mut s = from;
        while s < to {
            let t = s / long;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let mut room = edges.distance(p) - clear;
            if let Some(rd) = round {
                room = room.min(rd.room(p));
            }
            if room < -1e-6 || !edges.inside(p) {
                return false;
            }
            s += room.max(least);
        }
        true
    };
    holds(0.0, step.min(long)) && (long <= step || holds(long - step, long))
}

/// The farthest apart a way along a wall is looked at (mm): an arc of a
/// sixteenth of a small tool's radius bows 0.0003 mm between two places.
const WALL_STEP: f64 = 0.02;

/// Whether the tool's center keeps `clear` inside the region all along
/// `way`: from place to place no farther than the room there is, as the
/// distances change no faster than the point moves, and beside a wall in
/// steps so short that an arc does not bow into it between them.
fn path_clear(edges: &path::Edges, clear: f64, round: Option<&Rounded>, way: &Path) -> bool {
    let least = (0.25 * clear).clamp(2e-3, WALL_STEP);
    let need = clear - 1e-6;
    let long = way.length();
    let mut s = 0.0;
    loop {
        let Some(p) = way.point_at(s) else {
            return true;
        };
        if !edges.clear(p, need) {
            return false;
        }
        let mut room = edges.distance(p) - need;
        if let Some(rd) = round {
            let free = rd.room(p);
            if free < -1e-6 {
                return false;
            }
            room = room.min(free);
        }
        if s >= long {
            return true;
        }
        s = (s + room.max(least)).min(long);
    }
}

/// The shortest way from `a` going along `ta` to `b` going along `tb` (unit
/// tangents) in an arc of `radius`, a straight line and an arc of
/// `radius`, each arc turning either way (a Dubins path), neither arc
/// going round more than a little over half a turn; none when no such
/// way joins them.
fn smooth_way(a: [f64; 2], ta: [f64; 2], b: [f64; 2], tb: [f64; 2], radius: f64) -> Option<Path> {
    smooth_ways(a, ta, b, tb, radius).into_iter().next()
}

/// Every such way ([`smooth_way`]: each arc turning either way), the
/// shortest first (the walk's links try the next where one leaves
/// the area).
fn smooth_ways(a: [f64; 2], ta: [f64; 2], b: [f64; 2], tb: [f64; 2], radius: f64) -> Vec<Path> {
    let left = |t: [f64; 2]| [-t[1], t[0]];
    let mut all: Vec<(f64, Path)> = Vec::new();
    for sa in [1.0, -1.0] {
        for sb in [1.0, -1.0] {
            let na = left(ta);
            let nb = left(tb);
            let ca = [a[0] + sa * radius * na[0], a[1] + sa * radius * na[1]];
            let cb = [b[0] + sb * radius * nb[0], b[1] + sb * radius * nb[1]];
            let d = [cb[0] - ca[0], cb[1] - ca[1]];
            let l = d[0].hypot(d[1]);
            // The direction of the straight line between the circles.
            let u = if sa == sb {
                if l < 1e-9 {
                    continue;
                }
                [d[0] / l, d[1] / l]
            } else {
                if l < 2.0 * radius + 1e-9 {
                    continue;
                }
                let theta = d[1].atan2(d[0]) + (2.0 * sa * radius / l).asin();
                [theta.cos(), theta.sin()]
            };
            let nu = left(u);
            let qa = [ca[0] - sa * radius * nu[0], ca[1] - sa * radius * nu[1]];
            let qb = [cb[0] - sb * radius * nu[0], cb[1] - sb * radius * nu[1]];
            let turns = |from: [f64; 2], to: [f64; 2], c: [f64; 2], ccw: bool| {
                dist2(from, to) > 1e-9
                    && crate::toolpath::arc_sweep(from, to, c, ccw).abs() > 0.6 * TAU
            };
            if turns(a, qa, ca, sa > 0.0) || turns(qb, b, cb, sb > 0.0) {
                continue;
            }
            let mut way = Path::default();
            if dist2(a, qa) > 1e-9 {
                way.arc(a, qa, ca, sa > 0.0);
            }
            way.line(qa, qb);
            if dist2(qb, b) > 1e-9 {
                way.arc(qb, b, cb, sb > 0.0);
            }
            all.push((way.length(), way));
        }
    }
    all.sort_by(|x, y| x.0.total_cmp(&y.0));
    all.into_iter().map(|(_, way)| way).collect()
}

/// Where `path` comes down to the floor `z` onto `material` a tool of
/// `radius` has not cut yet there (a little inside its edge), if it does.
#[cfg(test)]
fn down_onto_material<'a>(
    path: &Toolpath,
    material: impl Into<Ground<'a>>,
    radius: f64,
    z: f64,
) -> Option<[f64; 2]> {
    down_but_entries(path, material, radius, z, &[])
}

/// [`down_onto_material`] but for the ways down that end at one of
/// `entries` ([`own_entries`]).
fn down_but_entries<'a>(
    path: &Toolpath,
    material: impl Into<Ground<'a>>,
    radius: f64,
    z: f64,
    entries: &[[f64; 2]],
) -> Option<[f64; 2]> {
    let mut sim = Sim::new(material, radius, z, false)?;
    let mut at: Option<[f64; 3]> = None;
    for m in &path.moves {
        let to = m.to();
        if let Some(from) = at {
            if to[2] < from[2] - 1e-9
                && (to[2] - z).abs() < 1e-9
                && !entries.iter().any(|p| dist2(*p, [to[0], to[1]]) < 1e-9)
                && sim.material_under([to[0], to[1]])
            {
                return Some([to[0], to[1]]);
            }
            sim.feed(from, m);
        }
        at = Some(to);
    }
    None
}

/// Where `runs` go down into material by the operation's own entry, at its
/// feeds (an area no operation before a rest machining reached): a plunge
/// or a ramp ends at its run's start. Not where another way down ends too.
fn own_entries(runs: &[Run]) -> Vec<[f64; 2]> {
    let down = |run: &Run| run.via.start().unwrap_or(run.start);
    runs.iter()
        .filter(|run| matches!(run.link, Link::Enter | Link::Drilled))
        .map(|run| run.start)
        .filter(|&p| {
            !runs
                .iter()
                .any(|q| q.link == Link::Lift && dist2(down(q), p) < 1e-6)
        })
        .collect()
}

/// The nearest point to `start` (within the tool's radius `r`) where the
/// tool comes down clear of the material left on `sim`, inside the walls'
/// room (`wall` from `region`'s outlines, the rounded area when given) and
/// with the straight way from it to `start` inside it too; with `on`,
/// first one whose way goes in about along it (at most 45 degrees aslant).
#[allow(clippy::too_many_arguments)]
fn landing(
    sim: &Sim,
    start: [f64; 2],
    r: f64,
    edges: &path::Edges,
    wall: f64,
    round: Option<&Rounded>,
    step: f64,
    on: Option<[f64; 2]>,
) -> Option<[f64; 2]> {
    if let Some(on) = on {
        for k in 1..=24 {
            let d = r * f64::from(k) / 16.0;
            for turn in [0.0f64, 0.2, -0.2, 0.4, -0.4, 0.6, -0.6, 0.78, -0.78] {
                let (sin, cos) = turn.sin_cos();
                let dir = [on[0] * cos - on[1] * sin, on[0] * sin + on[1] * cos];
                let p = [start[0] - dir[0] * d, start[1] - dir[1] * d];
                if edges.clear(p, wall - 1e-6)
                    && round.is_none_or(|rd| rd.room(p) >= -1e-6)
                    && !sim.material_within(p, r)
                    && way_clear(edges, wall, round, p, start, step)
                {
                    return Some(p);
                }
            }
        }
    }
    for k in 1..=16 {
        let d = r * f64::from(k) / 16.0;
        for a in 0..32 {
            let t = TAU * f64::from(a) / 32.0;
            let p = [start[0] + d * t.cos(), start[1] + d * t.sin()];
            if edges.clear(p, wall - 1e-6)
                && round.is_none_or(|rd| rd.room(p) >= -1e-6)
                && !sim.material_within(p, r)
                && way_clear(edges, wall, round, p, start, step)
            {
                return Some(p);
            }
        }
    }
    None
}

/// Which runs' ways from the cut before (where the tool stays down) cut
/// nothing: the first level emitted with each run's way marked by its
/// feed (`-(i + 1)`) and replayed on the material, a way kept when no
/// move of it removes any (at the simulation's grid, a fortieth of the
/// radius, the resolution the engagement is measured at). The levels
/// below repeat the same runs on the same region, so they cut as the
/// first does.
/// `MITCAD_ADAPTIVE_SPLITLIFT=<min mm>`: lift over the quiet piece of a link
/// that cuts something ([`lift_spans`]); off when unset.
fn split_lift() -> Option<f64> {
    static S: Once<Option<f64>> = Once::new();
    *S.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_SPLITLIFT")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| *v > 0.0)
    })
}

fn quiet_links(
    runs: &[Run],
    z: f64,
    top: f64,
    c: &Cuts,
    material: Ground,
    radius: f64,
) -> Vec<bool> {
    let mut quiet = vec![false; runs.len()];
    let Some(mut sim) = Sim::new(material, radius, z, false) else {
        return quiet;
    };
    let path = emit_with(runs, &[z], top, c, &|i| {
        (-((i + 1) as f64), 0.0, Vec::new())
    });
    let mut link = vec![false; runs.len()];
    let mut cuts = vec![false; runs.len()];
    let mut at: Option<[f64; 3]> = None;
    for m in &path.moves {
        if let Some(from) = at {
            let before = sim.removed;
            sim.feed(from, m);
            if let Move::Line { feed, .. } | Move::Arc { feed, .. } = *m
                && feed < 0.0
            {
                let i = (-feed) as usize - 1;
                link[i] = true;
                cuts[i] |= sim.removed > before;
            }
        }
        at = Some(m.to());
    }
    for i in 0..runs.len() {
        quiet[i] = link[i] && !cuts[i];
    }
    if asked("MITCAD_ADAPTIVE_QUIETDBG") {
        // Each link's length and what it removed (a second replay, debug only).
        let Some(mut sim) = Sim::new(material, radius, z, false) else {
            return quiet;
        };
        let mut len = vec![0.0; runs.len()];
        let mut rem = vec![0.0; runs.len()];
        let mut at: Option<[f64; 3]> = None;
        for m in &path.moves {
            if let Some(from) = at {
                let before = sim.removed;
                sim.feed(from, m);
                if let Move::Line { feed, .. } | Move::Arc { feed, .. } = *m
                    && feed < 0.0
                {
                    let i = (-feed) as usize - 1;
                    let to = m.to();
                    len[i] += ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2)).sqrt();
                    rem[i] += sim.removed - before;
                }
            }
            at = Some(m.to());
        }
        let (mut ql, mut nl, mut n) = (0.0, 0.0, 0);
        let mut by = [(0usize, 0.0f64); 5];
        for i in 0..runs.len() {
            if !link[i] {
                continue;
            }
            if quiet[i] {
                ql += len[i];
            } else {
                nl += len[i];
                n += 1;
                let b = match rem[i] {
                    x if x < 0.1 => 0,
                    x if x < 1.0 => 1,
                    x if x < 5.0 => 2,
                    x if x < 20.0 => 3,
                    _ => 4,
                };
                by[b].0 += 1;
                by[b].1 += len[i];
            }
        }
        eprintln!(
            "quiet links {:.1} m; cutting links {n}, {:.1} m; by removed <0.1 / <1 / <5 / <20 / more mm2 (count, m): {:?}",
            ql / 1e3,
            nl / 1e3,
            by.iter()
                .map(|(c, l)| (*c, (l / 1e3 * 10.0).round() / 10.0))
                .collect::<Vec<_>>()
        );
    }
    quiet
}

/// `MITCAD_ADAPTIVE_CRUMBS=<mm>`: a pass's thin start and end (cutting less
/// than this wide) left out where a later pass cuts it anyway
/// ([`drop_crumbs`]); off when unset.
fn crumb_width() -> Option<f64> {
    static S: Once<Option<f64>> = Once::new();
    *S.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_CRUMBS")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| *v > 0.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_NEARMISS` (degrees, 2): a walked plan no more than
/// this over the limit is planned again with 0.95 of its step, else 0.7.
fn near_miss() -> f64 {
    static S: Once<f64> = Once::new();
    *S.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_NEARMISS")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(2.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_EASE=<tries>`: a walked plan no more than
/// [`near_miss`] over the limit is planned again that many times with the
/// same step, taking less only round the spots where it was over (one spot
/// lightened the whole pocket).
fn ease_spots() -> usize {
    static S: Once<usize> = Once::new();
    *S.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_EASE")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_CRUMBF`: the crumbs' width as a share of the load
/// (in place of `MITCAD_ADAPTIVE_CRUMBS`, 0.3 of the load at the most).
fn crumb_share() -> Option<f64> {
    static S: Once<Option<f64>> = Once::new();
    *S.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_CRUMBF")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| *v > 0.0 && *v <= 1.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_SPLITTHIN=<mm>`: a pass with a stretch at least
/// this long in its middle that cuts next to nothing a later pass does not
/// cut is taken as two ([`split_thin`]), so that [`drop_crumbs`] leaves the
/// stretch out and the tool goes over it lifted; off when unset.
fn split_thin_length() -> Option<f64> {
    static S: Once<Option<f64>> = Once::new();
    *S.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_SPLITTHIN")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| *v > 0.0)
    })
}

/// Whether the tool standing at `p` is `quiet`.
fn quiet_at(quiet: &mut dyn FnMut(&Path) -> bool, p: [f64; 2]) -> bool {
    let mut there = Path::default();
    there.line(p, [p[0] + 1e-6, p[1]]);
    quiet(&there)
}

/// As [`side_way`], in tangent arcs: off `a` along `off`, onto a straight
/// step to `b` that comes in along `on` or a little aslant.
#[allow(clippy::too_many_arguments)]
fn arc_on(
    a: [f64; 2],
    off: [f64; 2],
    b: [f64; 2],
    on: [f64; 2],
    most: f64,
    r: f64,
    clear: &dyn Fn(&Path) -> bool,
    quiet: &mut dyn FnMut(&Path) -> bool,
) -> Option<(Path, [f64; 2])> {
    let mut ways: Vec<(f64, Path, [f64; 2])> = Vec::new();
    for turn in [0.0f64, 0.2, -0.2, 0.4, -0.4, 0.7, -0.7] {
        let (sin, cos) = turn.sin_cos();
        let dir = [on[0] * cos - on[1] * sin, on[0] * sin + on[1] * cos];
        for d in [0.125, 0.25, 0.5, 1.0] {
            let q = [b[0] - dir[0] * d * r, b[1] - dir[1] * d * r];
            let mut step = Path::default();
            step.line(q, b);
            let mut there = Path::default();
            there.line(q, [q[0] + 1e-6, q[1]]);
            if !clear(&step) || !quiet(&there) {
                continue;
            }
            for radius in [0.5, 0.25, 0.1] {
                for w in smooth_ways(a, off, q, dir, radius * r) {
                    let l = w.length() + d * r;
                    if l <= most {
                        // (Straight on and a large radius rather than a
                        // way a little shorter.)
                        let cost = l + 2.0 * turn.abs() * r + 0.1 * r / radius;
                        ways.push((cost, w, q));
                    }
                }
            }
        }
    }
    ways.sort_by(|x, y| x.0.total_cmp(&y.0));
    ways.into_iter()
        .find(|(_, w, _)| quiet(w))
        .map(|(_, w, q)| (w, q))
}

/// A way from `a` to `b` round the cusps left by a wall at its ends: a
/// short step off `a` and a short step onto `b` (a radius at most, to any
/// side) with the straight line between them, the shortest of those that
/// `quiet` allows, no longer than `most`; with the point it ends at. The
/// step from there onto `b` (`clear` of the walls; with `on`, about along
/// it) may cut what is left
/// beside `b`: it belongs to the cut.
fn side_way(
    a: [f64; 2],
    b: [f64; 2],
    on: Option<[f64; 2]>,
    most: f64,
    r: f64,
    clear: &dyn Fn(&Path) -> bool,
    quiet: &mut dyn FnMut(&Path) -> bool,
) -> Option<(Path, [f64; 2])> {
    let mut around = |c: [f64; 2], onto: bool| -> Vec<([f64; 2], f64)> {
        // Onto `b` along `on`, no more than 40 degrees aslant.
        if let (true, Some(on)) = (onto, on) {
            let mut out = Vec::new();
            for d in [0.125, 0.25, 0.5, 1.0, 1.5] {
                for turn in [0.0f64, 0.23, -0.23, 0.46, -0.46, 0.69, -0.69] {
                    let (sin, cos) = turn.sin_cos();
                    let dir = [on[0] * cos - on[1] * sin, on[0] * sin + on[1] * cos];
                    let p = [c[0] - dir[0] * d * r, c[1] - dir[1] * d * r];
                    let mut w = Path::default();
                    w.line(p, c);
                    if quiet_at(&mut *quiet, p) && clear(&w) {
                        // (A straighter one rather than a shorter way.)
                        out.push((p, d * r + 3.0 * turn.abs() * r));
                    }
                }
            }
            return out;
        }
        let mut out = vec![(c, 0.0)];
        for d in [0.125, 0.25, 0.5, 1.0] {
            for k in 0..16 {
                let t = TAU * f64::from(k) / 16.0;
                let p = [c[0] + d * r * t.cos(), c[1] + d * r * t.sin()];
                let mut w = Path::default();
                w.line(c, p);
                if if onto {
                    clear(&w) && quiet_at(&mut *quiet, p)
                } else {
                    quiet(&w)
                } {
                    out.push((p, d * r));
                }
            }
        }
        out
    };
    let (from, to) = (around(a, false), around(b, true));
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, (p, dp)) in from.iter().enumerate() {
        for (j, (q, dq)) in to.iter().enumerate() {
            let l = dp + dq + dist2(*p, *q);
            if l <= most && dist2(*p, *q) > 1e-6 {
                pairs.push((l, i, j));
            }
        }
    }
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0));
    pairs.into_iter().take(400).find_map(|(_, i, j)| {
        let (p, q) = (from[i].0, to[j].0);
        let mut mid = Path::default();
        mid.line(p, q);
        if !quiet(&mid) {
            return None;
        }
        let mut w = Path::default();
        for (s, e) in [(a, p), (p, q)] {
            if dist2(s, e) > 1e-9 {
                w.line(s, e);
            }
        }
        Some((w, q))
    })
}

/// Dev knob `MITCAD_ADAPTIVE_INAROW` (of r; 0 = off): the bits the walk left
/// along a wall, no farther apart than this, are cut in the order they lie
/// (the nearest first, each was taken going back past the one before: a
/// stroke of a millimetre, six back, and so on).
fn in_a_row() -> f64 {
    static N: Once<f64> = Once::new();
    *N.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_INAROW")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    })
}

/// The first of the row of open runs that run `i` is in: from it back to
/// the one that ends within `gap` before its start, heading there, and so
/// on; `i` itself where the row closes.
fn first_in_row(ring: &[(Vec<[f64; 2]>, bool)], i: usize, gap: f64) -> usize {
    let mut at = i;
    let mut seen = vec![false; ring.len()];
    loop {
        seen[at] = true;
        let start = ring[at].0[0];
        let before = (0..ring.len())
            .filter(|&k| k != at && !ring[k].1)
            .filter_map(|k| {
                let [.., a, b] = ring[k].0[..] else {
                    return None;
                };
                let on = (start[0] - b[0]) * (b[0] - a[0]) + (start[1] - b[1]) * (b[1] - a[1]);
                let d = dist2(b, start);
                (d < gap && on > 0.0).then_some((d, k))
            })
            .min_by(|x, y| x.0.total_cmp(&y.0));
        match before {
            Some((_, k)) if seen[k] => return i,
            Some((_, k)) => at = k,
            None => return at,
        }
    }
}

/// The last pass covering each cell, by the count of its steps (half a
/// cell inside the tool's edge, so that where the points along the cut
/// fall does not matter; ways are not counted), and each run's first step.
fn last_cover(sim: &Sim, runs: &[Run]) -> (Vec<u32>, Vec<u32>) {
    let r = sim.radius;
    let mut last = vec![0u32; sim.mat.len()];
    let mut count = 0u32;
    let mut first_step = Vec::with_capacity(runs.len());
    // The tool a little smaller, to be sure; with the bolder crumbs as it
    // is: else what lies on the walls' line was never covered later, and
    // each cusp there kept a cut of its own.
    let reach = if crumb_share().is_some() {
        r
    } else {
        r - 0.5 * sim.hm
    };
    for run in runs {
        first_step.push(count);
        if !run.path.is_empty() {
            count += cover_steps(&run.path, r) as u32;
        }
    }
    // From the last step back, each marking the cells no later one did: of
    // the step after it only what this one's disk has beside that one's.
    for (run, &first) in runs.iter().zip(&first_step).rev() {
        if run.path.is_empty() {
            continue;
        }
        let (n, len) = (cover_steps(&run.path, r), run.path.length());
        let mut after: Vec<std::ops::Range<usize>> = Vec::new();
        let mut rows = Vec::new();
        for k in (1..=n).rev() {
            let Some(p) = run.path.point_at(len * k as f64 / n as f64) else {
                continue;
            };
            let count = first + k as u32;
            rows.clear();
            sim.each_row(p, reach, |cells| rows.push(cells));
            let mut mark = |cells: std::ops::Range<usize>| {
                if cells.start < cells.end {
                    for c in &mut last[cells] {
                        if *c == 0 {
                            *c = count;
                        }
                    }
                }
            };
            // (Both in the rows' order.)
            let mut a = 0;
            for cells in &rows {
                let row = cells.start / sim.nx;
                while a < after.len() && after[a].start / sim.nx < row {
                    a += 1;
                }
                match after.get(a) {
                    Some(o) if o.start / sim.nx == row => {
                        mark(cells.start..cells.end.min(o.start));
                        mark(cells.start.max(o.end)..cells.end);
                    }
                    _ => mark(cells.clone()),
                }
            }
            std::mem::swap(&mut after, &mut rows);
        }
    }
    (last, first_step)
}

fn cover_steps(path: &Path, r: f64) -> usize {
    ((path.length() / (r / 8.0)).ceil() as usize).max(1)
}

/// Dev knob `MITCAD_ADAPTIVE_FINE` (a share, 1 = off): the grid of a walked
/// plan this much finer. The grid's step grows with the load, and with it
/// the margin kept off the walls: a slot with 1 mm of room either side was
/// not on it at all, and the wall loop then went through it as a full slot.
fn fine_grid() -> f64 {
    static S: Once<f64> = Once::new();
    *S.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_FINE")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| *v > 0.0 && *v <= 1.0)
            .unwrap_or(1.0)
    })
}

/// Dev knob `MITCAD_ADAPTIVE_REFUSE` (what is too narrow for
/// the tool is left for a smaller one, not cut as a slot): see
/// [`refuse_tight`].
fn refuse_narrow() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_REFUSE").is_ok_and(|v| v != "0" && !v.is_empty()))
}

/// The plan `runs` without the stretches of its wall loops (the runs from
/// `walls_from` on) where the tool would be engaged more than `allowed`:
/// there the passes left material they could not take within the load (a
/// slot little wider than the tool, the gap between an island and a wall),
/// and the loop would cut it at up to the tool's full width. It is left.
/// What remains of a loop past such a stretch starts where the tool stands
/// clear of the material. A loop with a way down of its own (an area no
/// front fitted into) is left out whole. With where the last loops (those
/// from `last_from` on, on the walls' own line) begin in it; the middles of
/// the stretches left out are added to `out`.
#[allow(clippy::too_many_arguments)]
fn refuse_tight(
    mut runs: Vec<Run>,
    walls_from: usize,
    last_from: usize,
    allowed: f64,
    region: Ground,
    r: f64,
    floor: &Floor,
    out: &mut Vec<[f64; 2]>,
) -> (Vec<Run>, usize) {
    // Each loop, or what is left of one, whether it comes down of its own
    // where the tool stands clear, and whether it is one of the last.
    let mut walls: Vec<(Run, bool, bool)> = Vec::new();
    // Whether the tool is where the loop's way at the feed begins: not when
    // the loop before it is left out.
    let mut follows = true;
    for (i, mut w) in runs
        .split_off(walls_from.min(runs.len()))
        .into_iter()
        .enumerate()
    {
        if matches!(w.link, Link::Enter | Link::Helix(_)) {
            out.extend(w.path.point_at(0.5 * w.path.length()));
            follows = false;
            continue;
        }
        let lifted = w.link == Link::Feed && !follows;
        if lifted {
            w.link = Link::Lift;
            w.via = Path::default();
        }
        follows = true;
        walls.push((w, lifted, walls_from + i >= last_from));
    }
    let mut left = 0.0;
    // A loop a little over somewhere is not a slot: that is for the load's
    // own tries. Where it is well over, the whole stretch over the load.
    let mut tight: Vec<[f64; 2]> = Vec::new();
    // Leaving out a stretch leaves more for the loops after it: again until
    // none is over.
    for _ in 0..8 {
        let Some(mut sim) = Sim::new(region, r, floor.z, false) else {
            break;
        };
        let mut pos = simulate(&mut sim, &runs, None, false, floor);
        let mut kept: Vec<(Run, bool, bool)> = Vec::with_capacity(walls.len());
        let mut any = false;
        // Whether the tool is where the next loop's way at the feed begins.
        let mut follows = true;
        for (mut w, mut cut, fin) in walls {
            if w.link == Link::Feed && !follows {
                w.link = Link::Lift;
                w.via = Path::default();
                cut = true;
            }
            follows = true;
            let len = w.path.length();
            let n = cover_steps(&w.path, r);
            let dt = len / n as f64;
            // Down only where the tool stands clear of the material.
            if cut {
                let clear = (0..n).find(|&k| {
                    w.path
                        .point_at(dt * k as f64)
                        .is_some_and(|p| !sim.material_under(p))
                });
                let Some(k) = clear else {
                    left += len;
                    out.extend(w.path.point_at(0.5 * len));
                    follows = false;
                    continue;
                };
                if k > 0 {
                    let t = dt * k as f64;
                    left += t;
                    out.extend(w.path.point_at(0.5 * t));
                    w.start = w.path.point_at(t).unwrap_or(w.start);
                    w.path = w.path.slice(t, len);
                }
            }
            let len = w.path.length();
            let n = cover_steps(&w.path, r);
            let dt = len / n as f64;
            let from = sim.trace.len();
            pos = simulate(&mut sim, std::slice::from_ref(&w), pos, true, floor);
            let trace = &sim.trace[from..];
            tight.extend(
                trace
                    .iter()
                    .filter(|t| t.1 > allowed + near_miss())
                    .map(|t| t.0),
            );
            let hot: Vec<[f64; 2]> = trace
                .iter()
                .filter(|t| t.1 > allowed && tight.iter().any(|&q| dist2(q, t.0) < 2.0 * r))
                .map(|t| t.0)
                .collect();
            if hot.is_empty() {
                kept.push((w, cut, fin));
                continue;
            }
            any = true;
            let bad: Vec<bool> = (0..n)
                .map(|k| {
                    w.path
                        .point_at(dt * (k as f64 + 0.5))
                        .is_some_and(|p| hot.iter().any(|&h| dist2(h, p) < 0.6 * r))
                })
                .collect();
            follows = !bad[n - 1];
            let mut k = 0;
            while k < n {
                let e = (k..n).find(|&m| bad[m] != bad[k]).unwrap_or(n);
                let (t0, t1) = (dt * k as f64, dt * e as f64);
                if bad[k] {
                    left += t1 - t0;
                    out.extend(w.path.point_at(0.5 * (t0 + t1)));
                } else if k == 0 {
                    let path = w.path.slice(t0, t1);
                    kept.push((Run { path, ..w.clone() }, cut, fin));
                } else {
                    let piece = Run {
                        start: w.path.point_at(t0).unwrap_or(w.start),
                        path: w.path.slice(t0, t1),
                        link: Link::Lift,
                        via: Path::default(),
                        back: w.back,
                    };
                    kept.push((piece, true, fin));
                }
                k = e;
            }
        }
        walls = kept;
        if !any {
            break;
        }
    }
    if left > 0.0 && asked("MITCAD_ADAPTIVE_TIMES") {
        eprintln!("refused: {left:.1} mm of the wall loops");
    }
    let last_at = runs.len() + walls.iter().filter(|w| !w.2).count();
    runs.extend(walls.into_iter().map(|w| w.0));
    (runs, last_at)
}

/// The plan `runs` with only those of its wall loops (the runs from
/// `walls_from` on) that the tool comes down to: by the operation's own
/// entry where it fits (`own`), or onto floor clear of material, moving the
/// loop's start along it to such a place. The places of the others are told
/// to `left`. With where the last loops (from `last_from` on) begin in it.
#[allow(clippy::too_many_arguments)]
fn only_landed(
    mut runs: Vec<Run>,
    walls_from: usize,
    last_from: usize,
    own: &dyn Fn(&Run) -> bool,
    ground: Ground,
    r: f64,
    floor: &Floor,
    (left, room): (&Left, &Shape<f64>),
) -> (Vec<Run>, usize) {
    let Some(mut sim) = Sim::new(ground, r, floor.z, false) else {
        return (runs, last_from);
    };
    let walls = runs.split_off(walls_from.min(runs.len()));
    let mut pos = simulate(&mut sim, &runs, None, false, floor);
    // Whether the tool is where the next loop's way at the feed begins.
    let mut follows = !runs.is_empty();
    let mut last_at = None;
    for (i, mut w) in walls.into_iter().enumerate() {
        if walls_from + i >= last_from && last_at.is_none() {
            last_at = Some(runs.len());
        }
        let down = match w.link {
            Link::Feed => !follows,
            Link::Helix(_) => false,
            Link::Enter => !own(&w),
            _ => true,
        };
        if down {
            let n = cover_steps(&w.path, r);
            let len = w.path.length();
            let dt = len / n as f64;
            let clear = (0..n).find(|&k| {
                w.path
                    .point_at(dt * k as f64)
                    .is_some_and(|p| !sim.material_under(p))
            });
            let Some(k) = clear else {
                left.add_in([w.start[0], w.start[1], floor.z], room);
                follows = false;
                continue;
            };
            if k > 0 {
                let t = dt * k as f64;
                w.start = w.path.point_at(t).unwrap_or(w.start);
                w.path = w.path.slice(t, len);
            }
            if k > 0 || w.link != Link::Enter {
                w.link = if runs.is_empty() {
                    Link::Enter
                } else {
                    Link::Lift
                };
                w.via = Path::default();
            }
        }
        follows = true;
        pos = simulate(
            &mut sim,
            std::slice::from_ref(&w),
            pos,
            !runs.is_empty(),
            floor,
        );
        runs.push(w);
    }
    let last_at = last_at.unwrap_or(runs.len());
    (runs, last_at)
}

/// What each step of the passes of `runs` cuts, from the plan's beginning
/// (`sim`, and so again afterwards): where, how much, and whether a later
/// cut covers all of it too; empty for a run without a path.
#[allow(clippy::type_complexity)]
fn step_cuts(runs: &[Run], sim: &mut Sim) -> Vec<Vec<Option<([f64; 2], f64, bool)>>> {
    let r = sim.radius;
    let (last, first_step) = last_cover(sim, runs);
    let start = sim.checkpoint();
    let mut out = Vec::with_capacity(runs.len());
    let mut from: Option<[f64; 2]> = None;
    let sweep = |sim: &mut Sim, w: &Path| {
        for p in w.samples(r / 8.0) {
            sim.clear(p);
        }
    };
    for (run, &first) in runs.iter().zip(&first_step) {
        if run.link == Link::Feed {
            sweep(sim, &link_way(run, from));
        } else {
            sweep(sim, &run.via);
        }
        if let Link::Helix(h) = run.link {
            sweep(sim, &Path::of(&Contour::circle(h.center, h.radius)));
        }
        from = run.path.end().or(Some(run.start));
        if run.path.is_empty() {
            out.push(Vec::new());
            continue;
        }
        let n = cover_steps(&run.path, r);
        let dt = run.path.length() / n as f64;
        out.push(
            (0..n)
                .map(|k| {
                    let p = run.path.point_at(dt * (k + 1) as f64)?;
                    let undo = sim.undo.as_ref().map_or(0, Vec::len);
                    let area = sim.clear(p);
                    let step = first + k as u32 + 1;
                    let later = sim
                        .undo
                        .as_ref()
                        .is_some_and(|u| u[undo..].iter().all(|&c| last[c] > step));
                    Some((p, area, later))
                })
                .collect(),
        );
    }
    sim.rollback(&start);
    out
}

/// The plan `runs` with each pass cut in two where a stretch of at least
/// `min` begins that cuts less than `thin` wide and only what a later cut
/// covers too (as [`drop_crumbs`] asks; `cuts`: [`step_cuts`]): the stretch
/// is then the start of the second pass, which it may leave out. With where
/// the wall loops (`walls_from`) begin in it.
#[allow(clippy::type_complexity)]
fn split_thin(
    runs: Vec<Run>,
    walls_from: usize,
    cuts: &[Vec<Option<([f64; 2], f64, bool)>>],
    thin: &dyn Fn([f64; 2]) -> f64,
    min: f64,
) -> (Vec<Run>, usize) {
    let mut walls_at = 0;
    let count = runs.len();
    let mut out: Vec<Run> = Vec::with_capacity(runs.len());
    for (i, (run, steps)) in runs.into_iter().zip(cuts).enumerate() {
        if i <= walls_from {
            walls_at = out.len();
        }
        if run.path.is_empty() {
            out.push(run);
            continue;
        }
        let len = run.path.length();
        let n = steps.len();
        let dt = len / n as f64;
        let spare: Vec<bool> = steps
            .iter()
            .map(|s| s.is_some_and(|(p, area, later)| later && area < thin(p) * dt))
            .collect();
        // Where the stretches in its middle begin.
        let least = (min / dt).ceil() as usize;
        let mut cuts: Vec<f64> = Vec::new();
        let mut k = 0;
        while k < n {
            if !spare[k] {
                k += 1;
                continue;
            }
            let e = (k..n).find(|&m| !spare[m]).unwrap_or(n);
            if k > 0 && e < n && e - k >= least {
                cuts.push(dt * k as f64);
            }
            k = e;
        }
        if cuts.is_empty() {
            out.push(run);
            continue;
        }
        let mut a = 0.0;
        for b in cuts.into_iter().chain(std::iter::once(len)) {
            let path = run.path.slice(a, b);
            if a == 0.0 {
                out.push(Run {
                    path,
                    ..run.clone()
                });
            } else {
                out.push(Run {
                    start: run.path.point_at(a).unwrap_or(run.start),
                    path,
                    link: Link::Feed,
                    via: Path::default(),
                    back: run.back,
                });
            }
            a = b;
        }
    }
    if walls_from >= count {
        walls_at = out.len();
    }
    (out, walls_at)
}

/// Dev knob `MITCAD_ADAPTIVE_CRUMBLIFT` (1 = on): [`drop_crumbs`] leaves out
/// whole passes come down to as well, and passes left out before one come
/// down to stay out (they were put back: strokes to and fro along a wall
/// that its loop cuts anyway). Not the wall loops' own pieces: a strip
/// thinner than the measure's cells looks like nothing to it, and was left
/// on the wall.
fn crumb_lift() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| setting("MITCAD_ADAPTIVE_CRUMBLIFT").is_ok_and(|v| v != "0" && !v.is_empty()))
}

/// The new ways [`drop_crumbs`] found (or found none), by what they came
/// from: the ends, the directions there, the length allowed and the
/// material round them.
type KnownWays = HashMap<([u64; 9], u64), Option<(Path, [f64; 2])>>;

/// The plan `runs` without the starts and ends of its passes (and whole
/// passes) that cut less than `thin` wide and only what a later pass's cut
/// covers too: from the end of the pass kept to the start of the next one
/// kept a new way (`clear`: inside the walls) that touches no material.
/// Where none is found, the passes and ways stay as they were. Only along
/// ways at the floor: a pass come down to keeps its start. With where the
/// last wall loops (`walls_from`) begin in it.
fn drop_crumbs(
    runs: Vec<Run>,
    walls_from: usize,
    sim: &mut Sim,
    thin: &dyn Fn([f64; 2]) -> f64,
    clear: &dyn Fn(&Path) -> bool,
    known: &mut KnownWays,
) -> (Vec<Run>, usize) {
    let mut walls_at = None;
    let r = sim.radius;
    let steps = |path: &Path| cover_steps(path, r);
    let (last, first_step) = last_cover(sim, &runs);
    // Clears the way; whether every cell it cleared is covered later.
    let clear_way = |sim: &mut Sim, way: &Path, from: u32| -> bool {
        let Some(undo) = sim.undo.as_ref().map(Vec::len) else {
            return false;
        };
        if !way.is_empty() {
            let (n, len) = (steps(way), way.length());
            for k in 0..=n {
                if let Some(p) = way.point_at(len * k as f64 / n as f64) {
                    sim.clear(p);
                }
            }
        }
        sim.undo
            .as_ref()
            .is_some_and(|u| u[undo..].iter().all(|&c| last[c] > from))
    };
    let t0 = std::time::Instant::now();
    let (mut t_steps, mut t_ways) = (0.0, 0.0);
    let mut again = 0usize;
    let mut out: Vec<Run> = Vec::with_capacity(runs.len());
    // Since the last pass kept: its whole path from where it starts, and
    // the runs left out.
    let mut full: Option<Path> = None;
    let mut skipped: Vec<Run> = Vec::new();
    // Whether a wall loop's piece (or its end) is among them.
    let mut wall_out = false;
    let mut end: Option<[f64; 2]> = None;
    let mut unspare = 0usize;
    let mut dropped = 0usize;
    let (mut taken, mut refused, mut before, mut after) = (0usize, 0usize, 0.0, 0.0);
    // Puts back what was left out since the last pass kept.
    let put_back =
        |sim: &mut Sim, out: &mut Vec<Run>, full: &mut Option<Path>, skipped: &mut Vec<Run>| {
            if let (Some(f), Some(l)) = (full.take(), out.last_mut()) {
                clear_way(sim, &f, 0);
                l.path = f;
            }
            let mut from = out.last().and_then(|l| l.path.end().or(Some(l.start)));
            for run in skipped.drain(..) {
                if run.link == Link::Feed {
                    clear_way(sim, &link_way(&run, from), 0);
                } else {
                    clear_way(sim, &run.via, 0);
                }
                clear_way(sim, &run.path, 0);
                from = run.path.end().or(Some(run.start));
                out.push(run);
            }
        };
    for (i, run) in runs.iter().enumerate() {
        if skipped.is_empty() && full.is_none() {
            wall_out = false;
        }
        if i == walls_from {
            walls_at = Some(out.len());
        }
        let len = run.path.length();
        let from = if i == 0 {
            None
        } else {
            runs[i - 1].path.end().or(Some(runs[i - 1].start))
        };
        let lifted =
            crumb_lift() && run.link == Link::Lift && !out.is_empty() && !run.path.is_empty();
        // (Come down to: all of it may go, not its start alone.)
        if lifted && i < walls_from {
            let n = steps(&run.path);
            let mark = sim.checkpoint();
            let via_spare = clear_way(sim, &run.via, first_step[i]);
            sim.rollback(&mark);
            let spare = via_spare
                && (0..n).all(|k| {
                    let Some(p) = run.path.point_at(len * (k + 1) as f64 / n as f64) else {
                        return true;
                    };
                    let before = sim.checkpoint();
                    let wide = sim.clear(p) >= thin(p) * len / n as f64;
                    let step = first_step[i] + k as u32 + 1;
                    let spare = !wide
                        && sim
                            .undo
                            .as_ref()
                            .is_some_and(|u| u[before.undo..].iter().all(|&c| last[c] > step));
                    sim.rollback(&before);
                    spare
                });
            sim.rollback(&mark);
            if spare {
                dropped += 1;
                skipped.push(run.clone());
                continue;
            }
        }
        if run.path.is_empty() || run.link != Link::Feed || out.is_empty() {
            // Come down to, its start is kept (its end may go).
            if lifted && !wall_out {
                // What was left out before it stays out: this one is
                // reached from above whatever came before.
                full = None;
                skipped.clear();
            } else {
                put_back(sim, &mut out, &mut full, &mut skipped);
            }
            if run.link == Link::Feed {
                clear_way(sim, &link_way(run, from), 0);
            } else {
                clear_way(sim, &run.via, 0);
            }
            if let Link::Helix(h) = run.link {
                let ring = Path::of(&Contour::circle(h.center, h.radius));
                clear_way(sim, &ring, 0);
            }
            clear_way(sim, &run.path, 0);
            out.push(run.clone());
            end = run.path.end().or(Some(run.start));
            continue;
        }
        // Its way must cut nothing that is not cut later either.
        let way = link_way(run, from);
        let mark = sim.checkpoint();
        let way_spare = clear_way(sim, &way, first_step[i]);
        sim.rollback(&mark);
        let t = std::time::Instant::now();
        // The steps of the pass that must stay: first how wide each cuts,
        // then whether what it cuts is covered later. There what a step left
        // out would have cut stays, so that the step of this pass that is
        // the last over it is not left out as well.
        let n = steps(&run.path);
        let dt = len / n as f64;
        let mark = sim.checkpoint();
        let thin_step: Vec<bool> = (0..n)
            .map(|k| {
                run.path
                    .point_at(dt * (k + 1) as f64)
                    .is_none_or(|p| sim.clear(p) < thin(p) * dt)
            })
            .collect();
        sim.rollback(&mark);
        let (mut lo, mut hi) = (n, 0);
        let mark = sim.checkpoint();
        #[allow(clippy::needless_range_loop)]
        for k in 0..n {
            let Some(p) = run.path.point_at(dt * (k + 1) as f64) else {
                continue;
            };
            let before = sim.checkpoint();
            sim.clear(p);
            let step = first_step[i] + k as u32 + 1;
            let spare = thin_step[k]
                && sim
                    .undo
                    .as_ref()
                    .is_some_and(|u| u[before.undo..].iter().all(|&c| last[c] > step));
            if spare {
                sim.rollback(&before);
            } else {
                lo = lo.min(k);
                hi = k + 1;
            }
        }
        sim.rollback(&mark);
        t_steps += t.elapsed().as_secs_f64();
        if lo >= hi && way_spare {
            wall_out |= i >= walls_from;
            skipped.push(run.clone());
            continue;
        }
        // (A step more at both ends, onto floor cut.)
        let a = if way_spare && lo < hi {
            dt * lo.saturating_sub(1) as f64
        } else {
            0.0
        };
        let b = if lo < hi {
            (dt * (hi + 1) as f64).min(len)
        } else {
            len
        };
        let begin = run.path.point_at(a).unwrap_or(run.start);
        let old = way.length() + a + full.as_ref().map_or(0.0, Path::length)
            - out
                .last()
                .filter(|_| full.is_some())
                .map_or(0.0, |l| l.path.length())
            + skipped
                .iter()
                .map(|s| s.via.length() + s.path.length())
                .sum::<f64>();
        // (Also a way that itself takes a crumb: it stays on the floor.)
        let mark = sim.checkpoint();
        let undo = sim.undo.as_ref().map_or(0, Vec::len);
        clear_way(sim, &way, 0);
        let takes = sim.undo.as_ref().map_or(0, Vec::len) > undo;
        sim.rollback(&mark);
        let touched = a > 0.0 || !skipped.is_empty() || full.is_some() || takes;
        // (Removes nothing, as `quiet_links` asks again before it lifts it;
        // finer steps here. The end of a cut always touches the stock
        // beside it, so no more than that can be asked.)
        let mut quiet = |w: &Path| sim.touches_none(&w.samples(r / 16.0)) && clear(w);
        let t = std::time::Instant::now();
        let new = match (touched && way_spare, end, out.last()) {
            (true, Some(e), Some(l)) => {
                let off = l.path.tangent_at(l.path.length());
                let on = run.path.tangent_at(a);
                // (The longest way tried and a radius and a half to its
                // end, so all of them lie in an ellipse round the ends.)
                let half = 0.5 * (old.max(dist2(e, begin)) + 4.0 * r) + 3.0 * r;
                let mid = [0.5 * (e[0] + begin[0]), 0.5 * (e[1] + begin[1])];
                let round = sim.print_of(
                    [mid[0] - half, mid[1] - half],
                    [mid[0] + half, mid[1] + half],
                );
                let from = [
                    e[0], e[1], off[0], off[1], begin[0], begin[1], on[0], on[1], old,
                ];
                let key = (from.map(f64::to_bits), round);
                if let Some(w) = known.get(&key) {
                    again += 1;
                    w.clone()
                } else {
                    let mut line = Path::default();
                    line.line(e, begin);
                    let new = [0.5, 0.25, 0.1]
                        .into_iter()
                        .filter_map(|q| smooth_way(e, off, begin, on, q * r))
                        .filter(|w| w.length() <= dist2(e, begin) + 4.0 * r)
                        .chain(std::iter::once(line))
                        .find(|w| w.length() < old.max(dist2(e, begin) + 1e-6) && quiet(w))
                        .map(|w| (w, begin))
                        .or_else(|| arc_on(e, off, begin, on, old + 2.0 * r, r, clear, &mut quiet))
                        .or_else(|| {
                            side_way(e, begin, Some(on), old + 4.0 * r, r, clear, &mut quiet)
                        })
                        .or_else(|| side_way(e, begin, None, old + r, r, clear, &mut quiet));
                    known.insert(key, new.clone());
                    new
                }
            }
            _ => None,
        };
        t_ways += t.elapsed().as_secs_f64();
        if touched && !way_spare {
            unspare += 1;
        }
        if touched
            && way_spare
            && new.is_none()
            && asked("MITCAD_ADAPTIVE_CRUMBDBG")
            && let Some(e) = end
        {
            let mut line = Path::default();
            line.line(e, begin);
            let mark = sim.checkpoint();
            let removed: f64 = line
                .samples(r / 16.0)
                .into_iter()
                .map(|p| sim.clear(p))
                .sum();
            sim.rollback(&mark);
            eprintln!(
                "crumb refused: old {old:.1} line {:.1} clear {} removes {removed:.2} head {a:.1} tail {} skipped {} at {:.1},{:.1} to {:.1},{:.1}",
                line.length(),
                clear(&line),
                full.is_some(),
                skipped.len(),
                e[0],
                e[1],
                begin[0],
                begin[1]
            );
        }
        // No way there on the floor and passes left out before it: from
        // above, where the pass has floor already cut a little before its
        // first real cut (`MITCAD_ADAPTIVE_CRUMBLIFT`).
        let above =
            (crumb_lift() && new.is_none() && way_spare && !skipped.is_empty() && !wall_out)
                .then(|| {
                    (0..=8)
                        .map(|k| a - dt * k as f64)
                        .filter(|a| *a >= 0.0)
                        .find(|&a| {
                            run.path
                                .point_at(a)
                                .is_some_and(|p| !sim.material_within(p, r - 0.5 * sim.hm))
                        })
                })
                .flatten();
        let (path, whole, kept) = match new {
            None if above.is_some() => {
                let a = above.unwrap_or(a);
                dropped += skipped.len();
                full = None;
                skipped.clear();
                let kept = Run {
                    start: run.path.point_at(a).unwrap_or(run.start),
                    path: run.path.slice(a, b),
                    link: Link::Lift,
                    via: Path::default(),
                    back: run.back,
                };
                (kept.path.clone(), run.path.slice(a, len), kept)
            }
            Some((w, at)) => {
                taken += 1;
                before += old;
                after += w.length();
                full = None;
                skipped.clear();
                let mut onto = Path::default();
                if dist2(at, begin) > 1e-9 {
                    onto.line(at, begin);
                }
                let kept = Run {
                    start: at,
                    path: onto.joined(&run.path.slice(a, b)),
                    link: Link::Feed,
                    via: w,
                    back: run.back,
                };
                (
                    kept.path.clone(),
                    onto.joined(&run.path.slice(a, len)),
                    kept,
                )
            }
            None => {
                refused += usize::from(touched);
                put_back(sim, &mut out, &mut full, &mut skipped);
                clear_way(sim, &way, 0);
                let kept = Run {
                    path: run.path.slice(0.0, b),
                    ..run.clone()
                };
                (kept.path.clone(), run.path.clone(), kept)
            }
        };
        clear_way(sim, &path, 0);
        end = path.end();
        if b < len - 1e-9 {
            full = Some(whole);
            wall_out |= i >= walls_from;
        }
        out.push(kept);
    }
    // (Nothing after the last: its end and the passes left out are cut
    // later by none, or by a pass put back here.)
    put_back(sim, &mut out, &mut full, &mut skipped);
    if asked("MITCAD_ADAPTIVE_TIMES") {
        eprintln!(
            "crumbs: {taken} ways made new ({:.2} m -> {:.2} m), {refused} kept ({unspare} for their way), {dropped} dropped round a lift; {} runs -> {}; {:.1} s (steps {t_steps:.1}, new ways {t_ways:.1}, {again} known from the time before)",
            before / 1e3,
            after / 1e3,
            runs.len(),
            out.len(),
            t0.elapsed().as_secs_f64()
        );
    }
    let walls_at = walls_at.unwrap_or(out.len());
    (out, walls_at)
}

/// The wall loops of `runs` (those from `walls_from` on) only where the
/// operations before left material (`ground`'s map as it begins), a radius
/// more at each end; with where the last of them (`last_from`) begin. A loop
/// whose start lies in what is left begins where the floor is cut instead.
fn walls_at_rest(
    mut runs: Vec<Run>,
    walls_from: usize,
    last_from: usize,
    ground: Ground,
    r: f64,
    z: f64,
) -> (Vec<Run>, usize) {
    let Some(sim) = Sim::new(ground, r, z, false) else {
        return (runs, last_from);
    };
    let walls = runs.split_off(walls_from.min(runs.len()));
    let mut last_at = None;
    // Whether the tool is where the next loop's way begins.
    let mut follows = !runs.is_empty();
    for (i, mut w) in walls.into_iter().enumerate() {
        if walls_from + i == last_from {
            last_at = Some(runs.len());
        }
        let len = w.path.length();
        let n = cover_steps(&w.path, r);
        let dt = len / n as f64;
        let work: Vec<bool> = (0..=n)
            .map(|k| {
                w.path
                    .point_at(dt * k as f64)
                    .is_some_and(|p| sim.material_under(p))
            })
            .collect();
        let more = (r / dt).ceil() as usize;
        let mut keep: Vec<bool> = (0..n)
            .map(|k| work[k.saturating_sub(more)..=(k + 1 + more).min(n)].contains(&true))
            .collect();
        let closed = w.path.end().is_some_and(|e| dist2(e, w.start) < 1e-6);
        let mut turned = false;
        if closed
            && keep[0]
            && let Some(k) = keep.iter().position(|k| !k)
        {
            let t = dt * k as f64;
            w.start = w.path.point_at(t).unwrap_or(w.start);
            w.path = w.path.slice(t, len).joined(&w.path.slice(0.0, t));
            keep.rotate_left(k);
            turned = true;
        }
        let mut k = 0;
        while k < n {
            let e = (k..n).find(|&m| keep[m] != keep[k]).unwrap_or(n);
            if keep[k] {
                let (t0, t1) = (dt * k as f64, dt * e as f64);
                let own = k == 0 && !turned && (follows || w.link != Link::Feed);
                runs.push(Run {
                    start: if k == 0 {
                        w.start
                    } else {
                        w.path.point_at(t0).unwrap_or(w.start)
                    },
                    path: w.path.slice(t0, t1),
                    link: if own { w.link } else { Link::Lift },
                    via: if own { w.via.clone() } else { Path::default() },
                    back: w.back,
                });
            }
            k = e;
        }
        follows = keep[n - 1] && !turned;
    }
    let end = runs.len();
    (runs, last_at.unwrap_or(end))
}

/// Dev knob `MITCAD_ADAPTIVE_ROUNDLINKS`: the corners of the ways over floor
/// already cut are rounded ([`round_way`]); off when unset.
fn round_links() -> bool {
    static L: Once<bool> = Once::new();
    *L.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_ROUNDLINKS").is_ok_and(|v| v != "0" && !v.is_empty())
    })
}

/// Whether `path` turns by more than 45 degrees at a joint in its first
/// `to`, or (with `off`) between that direction and its start.
fn turns_sharply(off: Option<[f64; 2]>, path: &Path, to: f64) -> bool {
    let sharp = |a: [f64; 2], b: [f64; 2]| a[0] * b[0] + a[1] * b[1] < 0.707;
    if path.is_empty() {
        return false;
    }
    if off.is_some_and(|d| sharp(d, path.tangent_at(0.0))) {
        return true;
    }
    let mut at = 0.0;
    path.lens.iter().take(path.lens.len() - 1).any(|l| {
        at += l;
        at <= to
            && sharp(
                path.tangent_at((at - 1e-6).max(0.0)),
                path.tangent_at(at + 1e-6),
            )
    })
}

/// The start and the end of a pass that cut nothing and turn sharply are
/// taken into the ways to it and from it: lifted over with them, and the
/// tool comes down in line with the cut. Replayed run by run; no point of
/// the floor is gone over less than before. Not the wall loops on the
/// walls' own line (from `walls_from` on): a strip thinner than the
/// measure's cells looks like nothing cut, and was left on the wall.
fn air_to_links(runs: &mut [Run], walls_from: usize, sim: &mut Sim) {
    let r = sim.radius;
    let go = |sim: &mut Sim, way: &Path| {
        for p in way.samples(r / 16.0) {
            sim.clear(p);
        }
    };
    for i in 0..runs.len() {
        let before = (i > 0)
            .then(|| runs[i - 1].path.end().or(Some(runs[i - 1].start)))
            .flatten();
        let feed = runs[i].link == Link::Feed && !runs[i].back;
        let way = if feed {
            link_way(&runs[i], before)
        } else {
            runs[i].via.clone()
        };
        if let Link::Helix(h) = runs[i].link {
            go(sim, &Path::of(&Contour::circle(h.center, h.radius)));
        }
        go(sim, &way);
        let len = runs[i].path.length();
        if len <= 1e-6 {
            continue;
        }
        let n = 2 * cover_steps(&runs[i].path, r);
        let dt = len / n as f64;
        let (mut first, mut last) = (n, 0);
        for k in 0..=n {
            let cuts = runs[i]
                .path
                .point_at(dt * k as f64)
                .is_some_and(|p| sim.clear(p) > 0.0);
            if cuts {
                first = first.min(k);
                last = k;
            }
        }
        if first >= n || i >= walls_from {
            continue;
        }
        // (What little lies between two steps is no loss: a way that cuts
        // anything stays on the floor.)
        let tail = dt * last as f64;
        let on = runs
            .get(i + 1)
            .is_some_and(|w| w.link == Link::Feed && !w.back);
        if on && tail < len - 0.05 {
            let off = runs[i].path.slice(tail, len);
            let end = runs[i].path.end();
            let next = off.joined(&link_way(&runs[i + 1], end));
            if turns_sharply(
                Some(runs[i].path.tangent_at(tail)),
                &next,
                off.length() + 1e-3,
            ) {
                runs[i].path = runs[i].path.slice(0.0, tail);
                runs[i + 1].via = next;
            }
        }
        let head = dt * first.saturating_sub(3) as f64;
        // Come down to from a full lift: straight in line with the cut (the
        // landing beside a start against a wall was a sharp corner).
        if runs[i].link == Link::Lift
            && way.is_empty()
            && head > 0.05
            && let Some(start) = runs[i].path.point_at(head)
        {
            let len = runs[i].path.length();
            runs[i].path = runs[i].path.slice(head, len);
            runs[i].start = start;
        }
        if feed && head > 0.05 {
            let off = (!way.is_empty()).then(|| way.tangent_at(way.length()));
            if turns_sharply(off, &runs[i].path, head)
                && let Some(start) = runs[i].path.point_at(head)
            {
                let len = runs[i].path.length();
                runs[i].via = way.joined(&runs[i].path.slice(0.0, head));
                runs[i].path = runs[i].path.slice(head, len);
                runs[i].start = start;
            }
        }
    }
}

/// The unit direction from `a` to `b`.
fn unit(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let l = dist2(a, b).max(1e-12);
    [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
}

/// Dev knob `MITCAD_ADAPTIVE_EASEKINKS` (of the tool's radius, 0 = off): the
/// kinks inside the cuts are eased ([`ease_kinks`]) by curves this far off
/// the path at the most.
fn kink_ease() -> f64 {
    static F: Once<f64> = Once::new();
    *F.get_or_init(|| {
        setting("MITCAD_ADAPTIVE_EASEKINKS")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(0.0)
    })
}

/// The smallest turn (radians) of a joint that is eased.
const KINK: f64 = 0.12;

/// The curve of two arcs that leaves `a` along `ta` and comes into `b` along
/// `tb` (unit directions).
fn double_arc(a: [f64; 2], ta: [f64; 2], b: [f64; 2], tb: [f64; 2]) -> Option<Path> {
    let v = [b[0] - a[0], b[1] - a[1]];
    let dot = |p: [f64; 2], q: [f64; 2]| p[0] * q[0] + p[1] * q[1];
    let (vv, vt) = (dot(v, v), dot(v, [ta[0] + tb[0], ta[1] + tb[1]]));
    let q = 2.0 * (1.0 - dot(ta, tb));
    // 2 (1 - ta tb) d^2 + 2 d v (ta + tb) = v^2, the way out of `a` and
    // into `b` as long.
    let d = if q < 1e-9 {
        if vt < 1e-9 {
            return None;
        }
        vv / (2.0 * vt)
    } else {
        ((vt * vt + q * vv).sqrt() - vt) / q
    };
    let m = [
        0.5 * (a[0] + b[0] + d * (ta[0] - tb[0])),
        0.5 * (a[1] + b[1] + d * (ta[1] - tb[1])),
    ];
    let mut out = Path::default();
    // Out of `a` along `ta`; into `b` along `tb`, which is out of it along
    // the way back, the arc turning the other way.
    for (p, q, at, t, back) in [(a, m, a, ta, false), (m, b, b, [-tb[0], -tb[1]], true)] {
        let to = if back { p } else { q };
        let w = [to[0] - at[0], to[1] - at[1]];
        let side = t[0] * w[1] - t[1] * w[0];
        if side.abs() < 1e-9 * (1.0 + dot(w, w)) {
            out.line(p, q);
            continue;
        }
        let rad = dot(w, w) / (2.0 * side);
        let c = [at[0] - t[1] * rad, at[1] + t[0] * rad];
        out.arc(p, q, c, (rad > 0.0) != back);
    }
    Some(out)
}

/// `path` with its kinks (where a piece goes on in another direction than
/// the one before ended in) eased: a piece at each side of the joint
/// replaced by two arcs along both, no farther than `off` from the joint
/// and `clear`. None where nothing was.
fn ease_kinks(path: &Path, off: f64, clear: &dyn Fn(&Path) -> bool) -> Option<Path> {
    let n = path.segs.len();
    if n < 2 {
        return None;
    }
    let dir = |i: usize, end: bool| {
        let l = path.lens[i];
        let mut one = Path::default();
        one.push(path.segs[i], l);
        one.tangent_at(if end { l } else { 0.0 })
    };
    // Where each piece is cut off at its start and its end.
    let mut out = Path::default();
    let mut acc = 0.0;
    let mut from = 0.0;
    let mut eased = false;
    for i in 0..n - 1 {
        acc += path.lens[i];
        let (u, v) = (dir(i, true), dir(i + 1, false));
        let turn = (u[0] * v[1] - u[1] * v[0])
            .atan2(u[0] * v[0] + u[1] * v[1])
            .abs();
        if !(KINK..2.6).contains(&turn) {
            continue;
        }
        // (Half a piece at the most; all but a little of the first and
        // the last.)
        let room = |k: usize| if k == 0 || k == n - 1 { 0.9 } else { 0.5 } * path.lens[k];
        let widest = (4.0 * off / turn).min(room(i)).min(room(i + 1));
        for share in [1.0, 0.6, 0.35] {
            let t = share * widest;
            if t < 0.02 {
                break;
            }
            let (Some(a), Some(b), Some(j)) = (
                path.point_at(acc - t),
                path.point_at(acc + t),
                path.point_at(acc),
            ) else {
                break;
            };
            let Some(curve) = double_arc(a, path.tangent_at(acc - t), b, path.tangent_at(acc + t))
            else {
                break;
            };
            let near = curve
                .samples(0.1 * t)
                .into_iter()
                .map(|p| dist2(p, j))
                .fold(f64::MAX, f64::min);
            if near <= 1.2 * off && curve.length() < 2.2 * t && clear(&curve) {
                out = out.joined(&path.slice(from, acc - t)).joined(&curve);
                from = acc + t;
                eased = true;
                break;
            }
        }
    }
    eased.then(|| out.joined(&path.slice(from, path.length())))
}

/// `way` with the corners between its straight pieces rounded, each with
/// the largest arc (`most` at the most) that is `quiet`; none when nothing
/// was rounded or the way itself is not `quiet`.
fn round_way(way: &Path, most: f64, quiet: &dyn Fn(&Path) -> bool) -> Option<Path> {
    // The straight pieces in one line are one.
    let mut segs: Vec<crate::geom::Segment> = Vec::new();
    for s in &way.segs {
        let l = dist2(s.start, s.end);
        if s.arc.is_none() && l < 1e-6 {
            continue;
        }
        if let Some(b) = segs.last_mut()
            && b.arc.is_none()
            && s.arc.is_none()
        {
            let (u, v) = (unit(b.start, b.end), unit(s.start, s.end));
            if (u[0] * v[1] - u[1] * v[0]).abs() < 1e-4 && u[0] * v[0] + u[1] * v[1] > 0.0 {
                b.end = s.end;
                continue;
            }
        }
        segs.push(*s);
    }
    let n = segs.len();
    if n < 2 {
        return None;
    }
    // How much of a piece a corner may take: half, all but a little of the
    // first and the last.
    let room = |i: usize| {
        let l = dist2(segs[i].start, segs[i].end);
        if i == 0 || i + 1 == n {
            0.9 * l
        } else {
            0.5 * l
        }
    };
    let mut out = Path::default();
    let mut from = segs[0].start;
    let (mut rounded, mut asked) = (false, false);
    for i in 0..n {
        let s = segs[i];
        if s.arc.is_some() {
            out.push(s, path::seg_length(&s));
            from = s.end;
            continue;
        }
        let mut done = false;
        if i + 1 < n && segs[i + 1].arc.is_none() {
            let (u, v) = (unit(s.start, s.end), unit(s.end, segs[i + 1].end));
            let side = u[0] * v[1] - u[1] * v[0];
            let turn = side.atan2(u[0] * v[0] + u[1] * v[1]).abs();
            // (Under 20 degrees nothing is won; straight back has no arc.)
            if (0.35..2.97).contains(&turn) {
                if !asked && !quiet(way) {
                    return None;
                }
                asked = true;
                let tan = f64::tan(0.5 * turn);
                let widest = (room(i).min(room(i + 1)) / tan).min(most);
                for share in [1.0, 0.6, 0.3] {
                    let rad = share * widest;
                    if rad < 0.05 {
                        break;
                    }
                    let t = rad * tan;
                    let a = [s.end[0] - u[0] * t, s.end[1] - u[1] * t];
                    let b = [s.end[0] + v[0] * t, s.end[1] + v[1] * t];
                    let k = side.signum();
                    let c = [a[0] - u[1] * k * rad, a[1] + u[0] * k * rad];
                    let mut arc = Path::default();
                    arc.arc(a, b, c, side > 0.0);
                    if quiet(&arc) {
                        out.line(from, a);
                        out.arc(a, b, c, side > 0.0);
                        from = b;
                        (rounded, done) = (true, true);
                        break;
                    }
                }
            }
        }
        if !done {
            out.line(from, s.end);
            from = s.end;
        }
    }
    rounded.then_some(out)
}

/// The runs whose recorded way does not begin where the run before ends
/// (dev check, `MITCAD_ADAPTIVE_TIMES`).
fn way_gaps(at: &str, runs: &[Run]) {
    if !asked("MITCAD_ADAPTIVE_TIMES") {
        return;
    }
    for (i, w) in runs.windows(2).enumerate() {
        let end = w[0].path.end().unwrap_or(w[0].start);
        if w[1].link == Link::Feed
            && let Some(s) = w[1].via.start()
            && dist2(end, s) > 0.01
        {
            eprintln!(
                "way gap after {at}: run {} {:.2} mm, {end:.2?} to {s:.2?}",
                i + 1,
                dist2(end, s)
            );
        }
    }
}

/// A Feed link's way from `from` (where the cut before it ends): its
/// `via` and the line from there to the run's start.
fn link_way(run: &Run, from: Option<[f64; 2]>) -> Path {
    let mut full = run.via.clone();
    if let Some(e) = full.end().or(from)
        && dist2(e, run.start) > 1e-9
    {
        full.line(e, run.start);
    }
    full
}

/// Lifted pieces (`MITCAD_ADAPTIVE_SPLITLIFT=<min mm>`): for each Feed link
/// that cuts something (not one of `quiet`), the pieces of its way, in
/// order, along which the tool, replayed in order on the material, removes
/// nothing, each shortened by a step at each end, that are at least `min`
/// long: the tool may go up at its start and down at its end (onto floor
/// this operation cut) and cross it at the Lift Height.
#[allow(clippy::too_many_arguments)]
fn lift_spans(
    runs: &[Run],
    z: f64,
    top: f64,
    c: &Cuts,
    material: Ground,
    radius: f64,
    quiet: &[bool],
    min: f64,
) -> Vec<Vec<(f64, f64)>> {
    let mut spans = vec![Vec::new(); runs.len()];
    let Some(mut sim) = Sim::new(material, radius, z, false) else {
        return spans;
    };
    let path = emit_with(runs, &[z], top, c, &|i| {
        (-((i + 1) as f64), 0.0, Vec::new())
    });
    let step = radius / 8.0;
    let mut done = vec![false; runs.len()];
    let mut at: Option<[f64; 3]> = None;
    for m in &path.moves {
        let Some(from) = at else {
            at = Some(m.to());
            continue;
        };
        let tag = match *m {
            Move::Line { feed, .. } | Move::Arc { feed, .. } if feed < 0.0 => {
                Some((-feed) as usize - 1)
            }
            _ => None,
        };
        match tag {
            Some(i) if done[i] => {}
            Some(i) => {
                // The whole way, piece by piece, the first time one of
                // its moves comes.
                done[i] = true;
                let full = link_way(&runs[i], Some([from[0], from[1]]));
                let total = full.length();
                let n = ((total / step).ceil() as usize).max(1);
                let mut pos = from;
                let mut clear: Vec<(f64, f64)> = Vec::new();
                let mut run_from = None::<f64>;
                // What the way takes before its first clear piece.
                let mut first_takes = 0.0;
                for k in 0..n {
                    let (t0, t1) = (
                        total * k as f64 / n as f64,
                        total * (k + 1) as f64 / n as f64,
                    );
                    let mut pb = PathBuilder::starting_at(pos);
                    full.slice(t0, t1).cut(&mut pb, z, z, 1.0);
                    let before = sim.removed;
                    for pm in &pb.finish().moves {
                        sim.feed(pos, pm);
                        pos = pm.to();
                    }
                    if sim.removed > before {
                        run_from = None;
                        if clear.is_empty() {
                            first_takes += sim.removed - before;
                        }
                    } else {
                        match run_from {
                            Some(_) => clear.last_mut().expect("a piece").1 = t1,
                            None => clear.push((t0, t1)),
                        }
                        run_from = run_from.or(Some(t0));
                    }
                }
                // (Up at once where the way cuts nothing from its start: a
                // step of it at the floor was a sharp corner.)
                if !quiet[i] {
                    spans[i] = clear
                        .into_iter()
                        .map(|(a, b)| {
                            (
                                if round_links() && a <= 0.0 {
                                    0.0
                                } else {
                                    a + step
                                },
                                b - step,
                            )
                        })
                        .filter(|(a, b)| b - a >= min)
                        .collect();
                    // Only a sliver before it, over a short way: the tool
                    // rises along that way.
                    if let Some(first) = spans[i].first_mut()
                        && first.0 > 0.0
                        && rise_over(c.lift, radius).is_some_and(|ramp| first.0 - step <= ramp)
                        && first_takes <= 0.005 * radius * radius
                    {
                        first.0 = 0.0;
                    }
                }
            }
            None => sim.feed(from, m),
        }
        at = Some(m.to());
    }
    spans
}

/// Where an adaptive pocket's plan is measured: its first level (`z`,
/// the material's top `top`), cut with `cuts`, against `limit` degrees.
#[derive(Clone, Copy)]
struct Floor<'a> {
    cuts: &'a Cuts<'a>,
    top: f64,
    z: f64,
    limit: f64,
    /// Stock Contours: the stock, the material inside it.
    air: Option<Air>,
    /// Both Ways: an open front may be cut from its end back.
    both_ways: bool,
    /// Lift Height: the ways that cut nothing are lifted (so a front is
    /// cut back only where the way to it cuts).
    lifts: bool,
    /// Whether the parts are walked (else the fronts' rings clear them).
    walk: bool,
    /// Transition Type Smooth: the walk's cuts come in tangent and its
    /// links are tangent arcs where there is room.
    smooth: bool,
    /// The walk follows the wave fronts (`MITCAD_ADAPTIVE_WAVE`).
    wave: bool,
    /// Where a try before went a little over the limit, and the share of
    /// the load the walk takes there now (`MITCAD_ADAPTIVE_EASE`).
    ease: &'a [([f64; 2], f64)],
    /// Rest machining: some of the floor is cut already.
    rest: bool,
    /// Told as soon as a part's deepest nodes are found to be a line (the
    /// plan from its end is then made beside this one).
    line: Option<&'a std::sync::mpsc::Sender<()>>,
}

/// Stock Contours: the stock's box grown by the Stock Offset (lowest and
/// highest corner: the tool is clear of the stock a radius outside it)
/// and the offset (the stock may be that much larger than its box).
#[derive(Clone, Copy)]
pub(super) struct Air {
    pub clear: [[f64; 2]; 2],
    pub offset: f64,
}

impl Air {
    /// Whether the tool of `radius` may come down at `p` from above: clear
    /// of the box grown by the offset, or inside the stock's own box (on
    /// ground cut at the floor), never where it might land on the stock
    /// the offset allows for.
    /// Whether a tool of `radius` at `p` is clear of the stock's box
    /// grown by the offset (outside it by its radius).
    pub fn outside(&self, p: [f64; 2], radius: f64) -> bool {
        let [lo, hi] = self.clear;
        p[0] <= lo[0] - radius
            || p[0] >= hi[0] + radius
            || p[1] <= lo[1] - radius
            || p[1] >= hi[1] + radius
    }

    /// Where a tool of `radius` that comes down at `p` beside the box, its
    /// edge over it by no more than a fifth of the radius, is clear of it;
    /// none where it is, or is not beside it.
    fn beside(&self, p: [f64; 2], radius: f64) -> Option<[f64; 2]> {
        let [lo, hi] = self.clear;
        let out = [0, 1].map(|i| p[i] - p[i].clamp(lo[i], hi[i]));
        let d = out[0].hypot(out[1]);
        let over = radius - d;
        (d > 1e-9 && over > 1e-3 && over <= 0.2 * radius)
            .then(|| [0, 1].map(|i| p[i] + out[i] / d * (over + 0.01)))
    }

    pub fn may_come_down(&self, p: [f64; 2], radius: f64) -> bool {
        let [lo, hi] = self.clear;
        let dx = (lo[0] - p[0]).max(p[0] - hi[0]).max(0.0);
        let dy = (lo[1] - p[1]).max(p[1] - hi[1]).max(0.0);
        let o = self.offset + radius;
        self.offset <= 0.0
            || dx.hypot(dy) >= radius
            || (p[0] > lo[0] + o && p[0] < hi[0] - o && p[1] > lo[1] + o && p[1] < hi[1] - o)
    }
}

/// `path` with its ways down from above `top` beside the stock's box moved
/// clear of it, where the tool may go there (`fits`), and in from there at
/// the feed: the map of the material sees the box's edge only a little
/// inside the tool's.
fn down_beside_the_stock(
    path: Toolpath,
    air: Air,
    radius: f64,
    top: f64,
    feed: f64,
    fits: &dyn Fn([f64; 2]) -> bool,
) -> Toolpath {
    let xy = |m: &Move| [m.to()[0], m.to()[1]];
    let moves = &path.moves;
    let mut out: Vec<Move> = Vec::with_capacity(moves.len());
    let mut i = 0;
    while i < moves.len() {
        // The moves that stay over one place, from the one that comes there.
        let p = xy(&moves[i]);
        let mut end = i + 1;
        while end < moves.len() && dist2(xy(&moves[end]), p) < 1e-9 {
            end += 1;
        }
        let here = &moves[i..end];
        let last = here[here.len() - 1].to();
        let comes_down = here[0].to()[2] >= top - 1e-9
            && last[2] < top - 1e-9
            && here.iter().all(|m| !matches!(m, Move::Arc { .. }));
        match air.beside(p, radius).filter(|&q| comes_down && fits(q)) {
            Some(q) => {
                out.extend(here.iter().map(|m| {
                    let to = [q[0], q[1], m.to()[2]];
                    match *m {
                        Move::Line { feed, .. } => Move::Line { to, feed },
                        _ => Move::Rapid { to },
                    }
                }));
                out.push(Move::Line { to: last, feed });
            }
            None => out.extend(here.iter().cloned()),
        }
        i = end;
    }
    Toolpath { moves: out, ..path }
}

/// Emits `runs` from `pos` (`entered`: the tool has been down before)
/// and feeds their moves to `sim`; where the tool is after them.
fn simulate(
    sim: &mut Sim,
    runs: &[Run],
    pos: Option<[f64; 3]>,
    entered: bool,
    floor: &Floor,
) -> Option<[f64; 3]> {
    let mut b = match pos {
        Some(p) => PathBuilder::starting_at(p),
        None => PathBuilder::new(),
    };
    let mut entered = entered;
    for run in runs {
        emit_run(
            &mut b,
            run,
            floor.top,
            floor.z,
            entered,
            floor.cuts,
            (floor.cuts.cutting.feed, 0.0, Vec::new()),
        );
        entered = true;
    }
    sim.feed_all(pos, &b.finish().moves)
}

/// What the order of a part's fronts keeps to: the way between them clear
/// of the walls (`wall` from the region's outlines, checked every `step`),
/// and every front after those within `near` of it planned before it.
struct Sides<'a> {
    edges: &'a path::Edges,
    wall: f64,
    step: f64,
    near: f64,
    /// With a smooth transition, the largest radius of its arcs.
    smooth: Option<f64>,
    /// With a Minimum Cutting Radius, the rounded area to keep in.
    round: Option<&'a Rounded>,
    /// Both Ways: an open front may be cut from its end back.
    both_ways: bool,
    /// Lift Height: a way that cuts nothing is lifted when emitted.
    lifts: bool,
}

/// Orders a part's fronts (planned ring by ring) so that each side of the
/// part is cut ring after ring while the tool can stay down, instead of
/// going from one side to the other at every ring: once the fronts split
/// round an island, each side is cut on its own. A front waits for every
/// front planned before it that comes within `near` (the material it cuts
/// depends on them). Of the fronts that may come next, the nearest one
/// the tool can reach at the feed within the limit (the way checked on
/// `sim`) is taken; else the nearest one reached through the air; else
/// the first planned. Each front is measured on `sim` as it is taken.
fn schedule(
    fronts: Vec<Run>,
    sim: &mut Sim,
    pos: &mut Option<[f64; 3]>,
    entered: bool,
    sides: &Sides,
    floor: &Floor,
) -> Vec<Run> {
    let n = fronts.len();
    // The points of each front a step of `near / 8` apart (two fronts
    // closer than `near` have points closer than `near` and the step),
    // and their box.
    let step = sides.near / 8.0;
    let points: Vec<Vec<[f64; 2]>> = fronts
        .iter()
        .map(|f| {
            let mut pts = vec![f.start];
            pts.extend(f.path.samples(step));
            pts
        })
        .collect();
    let boxes: Vec<([f64; 2], [f64; 2])> = points
        .iter()
        .map(|pts| {
            pts.iter().fold(
                ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
                |(lo, hi), p| {
                    (
                        [lo[0].min(p[0]), lo[1].min(p[1])],
                        [hi[0].max(p[0]), hi[1].max(p[1])],
                    )
                },
            )
        })
        .collect();
    let near = sides.near + step;
    let close = |a: usize, b: usize| {
        let (la, ha) = boxes[a];
        let (lb, hb) = boxes[b];
        if la[0] > hb[0] + near
            || lb[0] > ha[0] + near
            || la[1] > hb[1] + near
            || lb[1] > ha[1] + near
        {
            return false;
        }
        points[a]
            .iter()
            .any(|p| points[b].iter().any(|q| dist2(*p, *q) < near))
    };
    let mut then: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut waits: Vec<usize> = (0..n)
        .map(|b| {
            let before: Vec<usize> = (0..b).filter(|&a| close(a, b)).collect();
            for &a in &before {
                then[a].push(b);
            }
            before.len()
        })
        .collect();
    let mut ready: Vec<usize> = (0..n).filter(|&q| waits[q] == 0).collect();
    let mut out = Vec::with_capacity(n);
    let mut entered = entered;
    let mut taken = vec![false; n];
    // Both Ways: a front from wall to wall (one that does not close on
    // itself, and not a part's first, which enters) may also be cut from
    // its end back.
    let flips = |q: usize| {
        let f = &fronts[q];
        sides.both_ways
            && f.link != Link::Enter
            && f.path.end().is_some_and(|e| dist2(e, f.start) > 1e-9)
    };
    // Front `q` the way it is cut: from its start, or `back` from its end.
    let oriented = |q: usize, back: bool| -> Run {
        let f = &fronts[q];
        if back && let Some(e) = f.path.end() {
            Run {
                start: e,
                path: f.path.reversed(),
                back: true,
                ..f.clone()
            }
        } else {
            f.clone()
        }
    };
    while !ready.is_empty() {
        let cur = pos.map(|p| [p[0], p[1]]);
        // A part's first front enters by itself.
        let first = ready.iter().position(|&q| fronts[q].link == Link::Enter);
        // The ways the fronts that may come next can be cut, the nearest
        // start first. A front is offered back only where its end is
        // nearer the tool than its start by more than `near` (a diameter):
        // a short front's ends are close together, and turning back on it
        // saves nothing and turns the tool round against the wall. The
        // area's first front (after its helix or its spiral too) keeps the
        // operation's direction.
        let saves = |q: usize| {
            !out.is_empty()
                && cur
                    .zip(fronts[q].path.end())
                    .is_some_and(|(c, e)| dist2(e, c) + sides.near < dist2(fronts[q].start, c))
        };
        let mut by_distance: Vec<(usize, bool)> = ready
            .iter()
            .flat_map(|&q| {
                std::iter::once((q, false)).chain((flips(q) && saves(q)).then_some((q, true)))
            })
            .collect();
        let start_of = |&(q, back): &(usize, bool)| {
            if back {
                fronts[q].path.end().unwrap_or(fronts[q].start)
            } else {
                fronts[q].start
            }
        };
        if let Some(c) = cur {
            by_distance.sort_by(|a, b| dist2(start_of(a), c).total_cmp(&dist2(start_of(b), c)));
        }
        let try_link = |(q, back): (usize, bool), link: Link, via: Path, sim: &mut Sim| {
            let mut run = oriented(q, back);
            run.link = link;
            run.via = via;
            // With a Lift Height a way that cuts nothing is lifted when the
            // path is made: a front is cut back only where the tool stays
            // down, so the way to it must cut (else it keeps its direction
            // and the way its lift).
            if back && sides.lifts {
                let way = Run {
                    path: Path::default(),
                    ..run.clone()
                };
                let mark = sim.checkpoint();
                let before = sim.removed;
                simulate(sim, std::slice::from_ref(&way), *pos, entered, floor);
                let cuts = sim.removed > before;
                sim.rollback(&mark);
                if !cuts {
                    return None;
                }
            }
            let mark = sim.checkpoint();
            let after = simulate(sim, std::slice::from_ref(&run), *pos, entered, floor);
            if sim.peak <= floor.limit {
                Some((q, run, after))
            } else {
                sim.rollback(&mark);
                None
            }
        };
        let mut chosen = None;
        if let Some(i) = first {
            chosen = try_link((ready[i], false), Link::Enter, Path::default(), sim);
        }
        if chosen.is_none()
            && let Some(c) = cur
        {
            // Back along the last cut, which is clear, when the straight
            // way is not: the next ring's start is next to the last's.
            let back = out
                .last()
                .filter(|l: &&Run| {
                    !l.path.is_empty() && l.path.end().is_some_and(|e| dist2(e, c) < 1e-9)
                })
                .map(|l: &Run| (l.path.reversed(), l.start));
            for &cand in by_distance.iter().take(8) {
                let q = cand.0;
                if fronts[q].link == Link::Enter {
                    continue;
                }
                let target = start_of(&cand);
                let next = oriented(q, cand.1);
                // Smooth: tangent arcs off the last cut and into this one,
                // the largest radius that keeps clear of the walls and
                // within the limit.
                if let (Some(radius), Some(last)) = (sides.smooth, out.last())
                    && !last.path.is_empty()
                    && !next.path.is_empty()
                    && last.path.end().is_some_and(|e| dist2(e, c) < 1e-9)
                {
                    let leave = last.path.tangent_at(last.path.length());
                    let enter = next.path.tangent_at(0.0);
                    // Down to a sixteenth of the largest where a cut ends
                    // close to a wall: still tangent, where a corner
                    // would make the machine stop or round it itself.
                    for k in 0..5 {
                        let rad = radius / f64::from(1 << k);
                        let Some(way) = smooth_way(c, leave, target, enter, rad) else {
                            continue;
                        };
                        if path_clear(sides.edges, sides.wall, sides.round, &way) {
                            chosen = try_link(cand, Link::Feed, way, sim);
                            if chosen.is_some() {
                                break;
                            }
                        }
                    }
                }
                if chosen.is_none()
                    && way_clear(sides.edges, sides.wall, sides.round, c, target, sides.step)
                {
                    chosen = try_link(cand, Link::Feed, Path::default(), sim);
                }
                if chosen.is_none()
                    && let Some((via, from)) = &back
                    && way_clear(
                        sides.edges,
                        sides.wall,
                        sides.round,
                        *from,
                        target,
                        sides.step,
                    )
                {
                    chosen = try_link(cand, Link::Feed, via.clone(), sim);
                }
                if chosen.is_some() {
                    break;
                }
            }
        }
        if chosen.is_none() {
            // A front is cut back only where the tool stays down: lifted
            // it saves nothing, and the measure starts afresh after a lift
            // (it would hide the turn back at the end of the last cut).
            for &cand in by_distance.iter().filter(|c| !c.1) {
                let link = if fronts[cand.0].link == Link::Enter {
                    Link::Enter
                } else {
                    Link::Lift
                };
                chosen = try_link(cand, link, Path::default(), sim);
                if chosen.is_some() {
                    break;
                }
            }
        }
        let (q, run, after) = match chosen {
            Some(c) => c,
            None => {
                // Over the limit whichever way: the first planned, as
                // planned (the final measure of the path decides).
                let q = *ready.iter().min().expect("a front");
                let run = fronts[q].clone();
                let after = simulate(sim, std::slice::from_ref(&run), *pos, entered, floor);
                (q, run, after)
            }
        };
        *pos = after;
        entered = true;
        taken[q] = true;
        ready.retain(|&x| x != q);
        for &b in &then[q] {
            waits[b] -= 1;
            if waits[b] == 0 && !taken[b] {
                ready.push(b);
            }
        }
        out.push(run);
    }
    out
}

/// Minimum Ramp Diameter's refusal (GitHub #1254): no helix of `min`
/// mm fits the area at `at` (its place given with the refusal, never in
/// the words), at most `fits` mm does.
fn no_helix_fits(min: f64, fits: f64, at: [f64; 3]) -> CamError {
    CamError::new(format!(
        "The helix into this area cannot be made: the Minimum Ramp Diameter is {} mm, and at most {} mm fits here. Use a smaller tool or a smaller Minimum Ramp Diameter.",
        fmt_mm(min),
        fmt_mm(fits),
    ))
    .placed_at(at)
}

/// The runs of an adaptive pocket at one level, `e` the depth a front
/// may cut far from the middle. Each ring of fronts is measured on the
/// material the runs before it left and made again closer to the last
/// (a smaller step) while a stretch of it is over the limit: where a
/// front ends at a wall or an island it also takes the strip beyond its
/// end, and in a channel narrower than the tool the material across is
/// wider than the way the tool center can go, so there the fronts come
/// closer together.
///
/// Each part starts at its deepest node (the farthest from its edge);
/// where the deepest nodes are a line (a rectangle, a slot, a channel),
/// `start` says which of them, and the answer's flag says a part had such
/// a line.
fn plan_pocket(
    op: &PocketOp,
    tool: &Tool,
    room: Room,
    e: f64,
    floor: &Floor,
    start: Start,
) -> Result<(Vec<Run>, bool), CamError> {
    // Kept for a plan again without cutting back (`start` names a point
    // below).
    let from = start;
    // `MITCAD_ADAPTIVE_TIMES`: the seconds from here to each stage.
    let t_plan = std::time::Instant::now();
    let stage = |name: &str| {
        if asked("MITCAD_ADAPTIVE_TIMES") {
            eprintln!("stage {name}: at {:.1}s", t_plan.elapsed().as_secs_f64());
        }
    };
    let mut long_line = false;
    let wall = room.clear;
    let r = tool.radius();
    let ground = Ground::new(&op.region, room.rest);
    let mut sim = Sim::new(ground, r, floor.z, true);
    if let Some(sm) = &mut sim {
        sm.most_brief = most_brief();
    }
    let mut pos: Option<[f64; 3]> = None;
    let shape = region_shape(room.region);
    let edges = path::Edges::of(room.region);
    // Minimum Cutting Radius: every loop's inside corners rounded.
    let mcr = op.adaptive.map_or(0.0, |a| a.min_cutting_radius);
    let walls = rounded_offset(&shape, wall, mcr);
    if is_empty(&walls) {
        // (No room for the tool, or for its cutting radius.)
        if let Some(left) = room.left {
            let at = room
                .region
                .outer
                .vertices
                .first()
                .map_or([0.0; 2], |v| v.pos());
            left.add([at[0], at[1], floor.z]);
            return Ok((Vec::new(), false));
        }
        if mcr > 0.0 && !is_empty(&shape_offset(&shape, wall)) {
            return Err(CamError::new(
                "The minimum cutting radius is too large for the pocket: no corner of that radius fits.",
            ));
        }
        return Err(CamError::new("The tool does not fit into the pocket."));
    }
    let rounded = (mcr > 0.0).then(|| {
        let core = shape_offset(&shape, wall + mcr);
        Rounded {
            core: path::Near::of(&shape_loops(&core, false)),
            area: Area::of_shape(&core),
            radius: mcr,
        }
    });
    let round = rounded.as_ref();
    let (wmin, wmax) = Area::of_shape(&walls)
        .bounds()
        .ok_or_else(|| CamError::new("The tool does not fit into the pocket."))?;
    let span = ((wmax[0] - wmin[0]) * (wmax[1] - wmin[1])).max(1e-6);
    let fine = if floor.walk { fine_grid() } else { 1.0 };
    // (Finer only down to a twentieth of the tool's radius: a light load's
    // grid is fine as it is.)
    let step_of = |e: f64| {
        (fine * e / 4.0)
            .max((e / 4.0).min(r / 20.0))
            .max((span / SOFT_NODES).sqrt())
            .max(1e-3)
    };
    let h = step_of(e);
    // The fronts keep this far inside the walls' loop, so that the grid's
    // coarseness never takes them into a wall: they run through grid nodes
    // inside their area, simplified by a quarter of a grid step, and a
    // straight piece between nodes near a wall curving round an island or
    // a corner bows out by at most h²/8r. Two grid steps (what it was)
    // grew with the engagement and kept the fronts out of slots a little
    // wider than the tool: at 90 degrees a 6 mm tool could not clear a
    // 7 mm slot it cleared at 45.
    let off_walls = |h: f64| 0.3 * h + h * h / (8.0 * r);
    let margin = off_walls(h);
    // Dev knob `MITCAD_ADAPTIVE_WALLGAP` (mm): walked passes keep only this far
    // inside the walls' loop (each step is measured, not run through the
    // grid's nodes), so they finish the walls as they go.
    let margin = match setting("MITCAD_ADAPTIVE_WALLGAP")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
    {
        Some(gap) if floor.walk && gap > 0.0 => margin.min(gap),
        _ => margin,
    };
    // Where tight places are left, a slot too narrow for the first try's
    // fronts stays left: a smaller try, made for another place, would open it
    // and cut it at nearly the tool's full width.
    let margin = match (op.adaptive, room.left) {
        (Some(a), Some(_)) => margin.max(off_walls(step_of(FIRST_TRY * a.radial_depth(r)))),
        _ => margin,
    };
    let climb = op.direction == Direction::Climb;
    let orient = |mut pts: Vec<[f64; 2]>| {
        if !climb {
            pts.reverse();
        }
        pts
    };
    // With a smooth transition, the largest radius of its arcs.
    let smooth = op
        .adaptive
        .filter(|a| a.transition_type == TransitionType::Smooth)
        .map(|_| r);
    let mut runs: Vec<Run> = Vec::new();
    let mut cur = [0.0, 0.0];
    let middle = rounded_offset(&shape, wall + margin, mcr);
    if !is_empty(&middle) {
        let area = Area::of_shape(&middle);
        stage("grid-begins");
        let mut grid = Grid::new(&area, h).ok_or_else(|| {
            CamError::new("The pocket is too large for adaptive clearing with this tool.")
        })?;
        let parts = grid.label();
        stage("grid-made");
        'parts: for c in 0..parts {
            crate::stop::check()?;
            // Stock Contours: where the tool is clear of the stock (its
            // center a radius outside the stock's box) is cleared already;
            // the fronts grow from there in, with no helix.
            let in_air = |p: [f64; 2]| {
                floor.air.is_some_and(
                    |Air {
                         clear: [lo, hi], ..
                     }| {
                        p[0] < lo[0] - r || p[0] > hi[0] + r || p[1] < lo[1] - r || p[1] > hi[1] + r
                    },
                )
            };
            let air_nodes: Vec<usize> = match (ground.rest.and(sim.as_ref()), floor.air) {
                // Rest machining: where the tool stands clear of what the
                // operations before left, and in the air as without it.
                (Some(sm), _) => {
                    let to_left = walk::distance_to(&sm.mat, sm.nx, sm.ny, sm.hm);
                    let clear = |p: [f64; 2]| {
                        let i = ((p[0] - sm.x0) / sm.hm - 0.5).round();
                        let j = ((p[1] - sm.y0) / sm.hm - 0.5).round();
                        if i >= 0.0 && j >= 0.0 && (i as usize) < sm.nx && (j as usize) < sm.ny {
                            to_left[j as usize * sm.nx + i as usize] > r - 1.5 * sm.hm
                        } else {
                            // Past the area's own box (outside the stock).
                            in_air(p) || !sm.material_under(p)
                        }
                    };
                    let nodes: Vec<usize> = (0..grid.comp.len())
                        .filter(|&n| grid.comp[n] == c)
                        .collect();
                    let free: Vec<usize> = nodes
                        .iter()
                        .copied()
                        .filter(|&n| clear(grid.pos(n)))
                        .collect();
                    if free.len() == nodes.len() {
                        // Nothing left in this part.
                        continue 'parts;
                    }
                    free
                }
                (None, Some(_)) => (0..grid.comp.len())
                    .filter(|&n| grid.comp[n] == c && in_air(grid.pos(n)))
                    .collect(),
                (None, None) => Vec::new(),
            };
            let air: Vec<[f64; 2]> = air_nodes.iter().map(|&n| grid.pos(n)).collect();
            let open = !air.is_empty();
            let edge: Vec<(usize, f64)> = grid.boundary(c).into_iter().map(|n| (n, 0.0)).collect();
            let (from_edge, _) = grid.distances(c, &edge);
            let Some(deepest) = (0..grid.comp.len())
                .filter(|&n| grid.comp[n] == c && from_edge[n].is_finite())
                .map(|n| from_edge[n])
                .max_by(f64::total_cmp)
            else {
                continue;
            };
            // The start among the deepest nodes (within half a grid step
            // of the deepest): their middle (the node nearest their mean)
            // or, where they are a line, its end (the node farthest from
            // it). The first deepest node would start anywhere along the
            // line, as the part lies on the grid.
            let top: Vec<usize> = (0..grid.comp.len())
                .filter(|&n| grid.comp[n] == c && from_edge[n] >= deepest - 0.5 * h)
                .collect();
            let mean = top.iter().fold([0.0, 0.0], |acc, &n| {
                let p = grid.pos(n);
                [acc[0] + p[0], acc[1] + p[1]]
            });
            let mean = [mean[0] / top.len() as f64, mean[1] / top.len() as f64];
            let from_mean = |n: usize| dist2(grid.pos(n), mean);
            // Of the places drilled for the tool in this part the one with
            // the most room round it.
            let room_at = |p: [f64; 2]| {
                (edges.distance(p) - wall).min(round.map_or(f64::INFINITY, |rd| rd.room(p)))
            };
            let near = |p: [f64; 2]| {
                (0..grid.comp.len()).any(|n| grid.comp[n] == c && dist2(grid.pos(n), p) <= h)
            };
            let drilled = (op.finish.predrill.iter().copied())
                .filter(|&p| !open && area.contains(p) && near(p))
                .filter(|&p| room_at(p) * 0.9 >= 0.05 * r)
                .max_by(|&a, &b| room_at(a).total_cmp(&room_at(b)));
            let line = top.iter().map(|&n| from_mean(n)).fold(0.0, f64::max) > LINE_STEPS * h;
            // From outside the stock the fronts grow from the air, not
            // from here: nothing to try again from the line's end.
            if line && air.is_empty() && drilled.is_none() && !long_line {
                long_line = true;
                if let Some(told) = floor.line {
                    // (Nobody listening: planned after this one.)
                    let _ = told.send(());
                }
            }
            let seed = if line && start == Start::End {
                *top.iter()
                    .max_by(|&&a, &&b| from_mean(a).total_cmp(&from_mean(b)))
                    .expect("the deepest node")
            } else {
                *top.iter()
                    .min_by(|&&a, &&b| from_mean(a).total_cmp(&from_mean(b)))
                    .expect("the deepest node")
            };
            // The helix that fits the middle, also of a part the tool goes
            // down into elsewhere (for the ways in behind a gap).
            let whole = match op.entry {
                Entry::Helix { radius, .. } => radius.min(room_at(grid.pos(seed)) * 0.9),
                _ => 0.0,
            };
            let m = drilled.unwrap_or(grid.pos(seed));
            let spare = room_at(m);
            let (radius, angle) = match op.entry {
                Entry::Helix { radius, angle } if drilled.is_none() => {
                    (radius.min(spare * 0.9), angle)
                }
                _ => (0.0, 0.0),
            };
            // Minimum Ramp Diameter (GitHub #1254): a helix made
            // smaller than it to fit (or none at all, a plunge) is refused,
            // the place of the area's middle given with the refusal (never
            // in the words). An area entered from outside the stock needs
            // no helix.
            if let (Entry::Helix { .. }, Some(min)) =
                (op.entry, op.adaptive.and_then(|a| a.min_ramp_diameter))
                && !open
                && drilled.is_none()
                && (2.0 * radius < min - 1e-9 || radius < 0.05 * r)
            {
                let at = [m[0], m[1], floor.z];
                if let Some(left) = room.left {
                    left.add_in(at, &walls);
                    continue;
                }
                let fits = 2.0 * (spare * 0.9).max(0.0);
                return Err(no_helix_fits(min, fits, at));
            }
            let radius = if radius >= 0.05 * r && !open {
                radius
            } else {
                0.0
            };
            // Without a helix, a spiral at the floor out from the plunge
            // (or the ramp) opens the middle as far as a helix would: rings
            // straight round the hole would each take far more than the
            // limit's depth per length (mitcad#1859).
            let spiral = if radius > 0.0 {
                0.0
            } else {
                (0.5 * r).min(spare * 0.9)
            };
            let spiral = if spiral >= 0.05 * r && !open {
                spiral
            } else {
                0.0
            };
            let opened = radius.max(spiral);
            let reach = opened.max(1.5 * h);
            let mut sources: Vec<(usize, f64)> = (0..grid.comp.len())
                .filter(|&n| grid.comp[n] == c && dist2(grid.pos(n), m) <= reach)
                .map(|n| (n, dist2(grid.pos(n), m)))
                .collect();
            if open {
                sources = air_nodes.iter().map(|&n| (n, 0.0)).collect();
            }
            if sources.is_empty() {
                sources.push((seed, 0.0));
            }
            let (mut d, mut anchor) = grid.distances(c, &sources);
            let mut dmax = (0..d.len())
                .filter(|&n| grid.comp[n] == c && d[n].is_finite())
                .map(|n| d[n])
                .fold(0.0, f64::max);
            let mut first = true;
            if radius > 0.0 {
                let start = [m[0] + radius, m[1]];
                let helix = Run {
                    start,
                    path: Path::default(),
                    link: Link::Helix(Helix {
                        center: m,
                        radius,
                        angle: helix_angle(angle, radius, floor.cuts.space.max_helix_step),
                        ccw: climb,
                    }),
                    via: Path::default(),
                    back: false,
                };
                if let Some(sm) = &mut sim {
                    pos = simulate(
                        sm,
                        std::slice::from_ref(&helix),
                        pos,
                        !runs.is_empty(),
                        floor,
                    );
                }
                runs.push(helix);
                cur = start;
                first = false;
            }
            if spiral > 0.0 {
                // Measured as the fronts are: made again growing slower
                // while a stretch of it is over the limit (round the
                // plunge's hole the material a step takes is finer than
                // the measure's grid, and can come out above the plan).
                let mut grow = e;
                let opening = loop {
                    let pts = opening_spiral(m, spiral, r, grow, climb);
                    let opening = Run {
                        start: m,
                        path: Path::polyline(&pts),
                        link: match drilled {
                            Some(_) => Link::Drilled,
                            None => Link::Enter,
                        },
                        via: Path::default(),
                        back: false,
                    };
                    let Some(sm) = &mut sim else {
                        break opening;
                    };
                    let mark = sm.checkpoint();
                    let after = simulate(
                        sm,
                        std::slice::from_ref(&opening),
                        pos,
                        !runs.is_empty(),
                        floor,
                    );
                    if sm.peak <= floor.limit || grow < 0.2 * e {
                        pos = after;
                        break opening;
                    }
                    sm.rollback(&mark);
                    grow *= 0.7;
                };
                cur = opening.path.end().unwrap_or(m);
                runs.push(opening);
                first = false;
            }
            let mut grown = false;
            stage("walk-begins");
            // Walked: the part cleared step by step, each step holding the
            // load; the fronts clear it where the walk could not.
            if floor.walk
                && let Some(sm) = &mut sim
            {
                let rooms = walk::Rooms::new(&area, r / 8.0);
                let space = walk::Space {
                    rooms: &rooms,
                    area: &area,
                    edges: &edges,
                    wall,
                    round,
                    grid: &grid,
                    part: c,
                    climb,
                    e: e * walk::TARGET,
                    most: op
                        .adaptive
                        .map_or(f64::INFINITY, |a| walk::allowance() * a.radial_depth(r)),
                    air: floor.air,
                    leave: op.stock_to_leave,
                    ease: floor.ease,
                    whole: None,
                };
                let mut ways_in = 0;
                loop {
                    let entered = !runs.is_empty();
                    let walked =
                        walk::walk_part(sm, &mut pos, &mut cur, &mut first, entered, &space, floor);
                    crate::stop::check()?;
                    match walked {
                        Some(walk::Walked::All(walked)) => {
                            runs.extend(walked);
                            continue 'parts;
                        }
                        Some(walk::Walked::Part(walked, cleared)) => {
                            runs.extend(walked);
                            // Material left where the walk could not go (behind
                            // a gap narrower than a pass across it): a helix at
                            // the far end of what is left, and the walk goes on
                            // from it back towards the ground cleared.
                            let from: Vec<(usize, f64)> = (0..grid.comp.len())
                                .filter(|&n| grid.comp[n] == c && cleared.free(grid.pos(n)))
                                .map(|n| (n, 0.0))
                                .collect();
                            let (to_cleared, _) = grid.distances(c, &from);
                            let helix_in = match op.entry {
                                Entry::Helix {
                                    radius: want,
                                    angle,
                                } if !open && whole > 0.0 && ways_in < MAX_WAYS_IN => {
                                    let min = op
                                        .adaptive
                                        .and_then(|a| a.min_ramp_diameter)
                                        .unwrap_or(0.0);
                                    walk::way_in(
                                        &grid,
                                        c,
                                        &to_cleared,
                                        room_at,
                                        r,
                                        want,
                                        whole,
                                        min,
                                    )
                                    .map(|(m, hr)| (m, hr, angle))
                                }
                                _ => None,
                            };
                            if let Some((m, hr, angle)) = helix_in {
                                let start = [m[0] + hr, m[1]];
                                let helix = Run {
                                    start,
                                    path: Path::default(),
                                    link: Link::Helix(Helix {
                                        center: m,
                                        radius: hr,
                                        angle: helix_angle(
                                            angle,
                                            hr,
                                            floor.cuts.space.max_helix_step,
                                        ),
                                        ccw: climb,
                                    }),
                                    via: Path::default(),
                                    back: false,
                                };
                                pos = simulate(sm, std::slice::from_ref(&helix), pos, true, floor);
                                runs.push(helix);
                                cur = start;
                                first = false;
                                ways_in += 1;
                                continue;
                            }
                            // Else the fronts grow from the ground it cleared
                            // into what is left.
                            if !from.is_empty() {
                                (d, anchor) = grid.distances(c, &from);
                                dmax = (0..d.len())
                                    .filter(|&n| grid.comp[n] == c && d[n].is_finite())
                                    .map(|n| d[n])
                                    .fold(0.0, f64::max);
                                grown = true;
                            }
                        }
                        None => {}
                    }
                    break;
                }
            }
            // The runs of the ring at `rho` (the one before at `prev`), from
            // `cur`; with where they end and whether the first still enters.
            let ring_at = |rho: f64, prev: f64, mut cur: [f64; 2], mut first: bool| {
                let mut out: Vec<Run> = Vec::new();
                let mut ring: Vec<(Vec<[f64; 2]>, bool)> = grid
                    .level_runs(&d, &anchor, &area, c, rho, prev)
                    .into_iter()
                    .map(|(pts, closed)| {
                        let pts = if closed {
                            simplify_closed(&pts, h / 4.0)
                        } else {
                            simplify(&pts, h / 4.0)
                        };
                        (orient(pts), closed)
                    })
                    .filter(|(pts, _)| pts.len() >= 2)
                    .collect();
                while !ring.is_empty() {
                    // The nearest run next; a closed one started at its
                    // point nearest the tool.
                    let mut best = (0, 0, f64::INFINITY);
                    for (i, (pts, closed)) in ring.iter().enumerate() {
                        let candidates = if *closed { pts.len() - 1 } else { 1 };
                        for (k, p) in pts.iter().enumerate().take(candidates.max(1)) {
                            let dd = dist2(*p, cur);
                            if dd < best.2 {
                                best = (i, k, dd);
                            }
                        }
                    }
                    // Bits left in a row by the walk: from the first of the
                    // row, so that each leads on into the next.
                    if grown && in_a_row() > 0.0 && !ring[best.0].1 {
                        best.0 = first_in_row(&ring, best.0, in_a_row() * r);
                    }
                    let (pts, closed) = ring.remove(best.0);
                    let pts = if closed {
                        // Into a closed ring a diameter along from its
                        // nearest point: the link then comes in slantwise
                        // and the cut deepens gradually.
                        let body = &pts[..pts.len() - 1];
                        let k = advance(body, best.1, 2.0 * r);
                        let mut rotated: Vec<[f64; 2]> =
                            body[k..].iter().chain(body[..k].iter()).copied().collect();
                        rotated.push(rotated[0]);
                        rotated
                    } else {
                        pts
                    };
                    // From outside the stock, a part's first cut starts
                    // from the nearest point the tool is clear of it.
                    let pts = match air
                        .iter()
                        .min_by(|a, b| dist2(**a, pts[0]).total_cmp(&dist2(**b, pts[0])))
                    {
                        Some(&a) if first && dist2(a, pts[0]) > 1e-9 => {
                            std::iter::once(a).chain(pts).collect()
                        }
                        _ => pts,
                    };
                    let start = pts[0];
                    let link = if first {
                        Link::Enter
                    } else {
                        let stays = way_clear(&edges, wall, round, cur, start, h / 2.0) && {
                            let n = ((dist2(cur, start) / (h / 2.0)).ceil() as usize).max(1);
                            (0..=n).all(|k| {
                                let t = k as f64 / n as f64;
                                let p = [
                                    cur[0] + (start[0] - cur[0]) * t,
                                    cur[1] + (start[1] - cur[1]) * t,
                                ];
                                grid.value_at(&d, c, p).is_some_and(|v| v <= rho + h)
                            })
                        };
                        if stays { Link::Feed } else { Link::Lift }
                    };
                    first = false;
                    let p = Path::polyline(&pts);
                    cur = p.end().unwrap_or(start);
                    out.push(Run {
                        start,
                        path: p,
                        link,
                        via: Path::default(),
                        back: false,
                    });
                }
                (out, cur, first)
            };
            // The rings are planned in their order, then cut side by side.
            let fronts_from = runs.len();
            let before = sim.as_mut().map(|sm| (sm.checkpoint(), pos));
            let mut prev = if grown { 0.0 } else { opened };
            let mut last_step: Option<f64> = None;
            for _ in 0..100_000 {
                // From outside the fronts grow from a straight edge, not
                // round a hole: the step is the depth.
                let mut step = if open || grown {
                    e
                } else {
                    ring_step(prev, r, e)
                };
                if let Some(l) = last_step {
                    step = step.min(l * 1.5);
                }
                let entered = !runs.is_empty();
                crate::stop::check()?;
                let (rho, ring, cur_after, first_after) = loop {
                    let rho = prev + step;
                    let (ring, cur_after, first_after) = ring_at(rho, prev, cur, first);
                    let Some(sm) = &mut sim else {
                        break (rho, ring, cur_after, first_after);
                    };
                    let mark = sm.checkpoint();
                    let after = simulate(sm, &ring, pos, entered, floor);
                    if sm.peak <= floor.limit || step < 0.02 * e {
                        pos = after;
                        break (rho, ring, cur_after, first_after);
                    }
                    sm.rollback(&mark);
                    step *= 0.6;
                };
                runs.extend(ring);
                cur = cur_after;
                first = first_after;
                last_step = Some(step);
                prev = rho;
                if prev >= dmax {
                    break;
                }
            }
            if let (Some(sm), Some((mark, pos_before))) = (&mut sim, before) {
                sm.rollback(&mark);
                pos = pos_before;
                let fronts = runs.split_off(fronts_from);
                let sides = Sides {
                    edges: &edges,
                    wall,
                    step: h / 2.0,
                    near: 2.0 * r,
                    smooth,
                    round,
                    both_ways: floor.both_ways,
                    lifts: floor.lifts,
                };
                let entered = !runs.is_empty();
                runs.extend(schedule(fronts, sm, &mut pos, entered, &sides, floor));
                if let Some(p) = pos {
                    cur = [p[0], p[1]];
                }
            }
        }
    }
    way_gaps("the-walk", &runs);
    stage("walls-begin");
    // The walls: loops of the exact offsets from the fronts' edge out to
    // the walls, each no deeper than a front; one over the limit (at a
    // corner, or where the fronts left more) gets another halfway first.
    let band = margin + 1.5 * h;
    let count = ((band / (0.6 * e)).ceil() as usize).max(1);
    // The tool's way along the end of the last run, when it ends at `at`.
    let leaving = |runs: &[Run], at: [f64; 2]| {
        runs.last()
            .filter(|l| l.path.end().is_some_and(|e| dist2(e, at) < 1e-9))
            .map(|l| l.path.tangent_at(l.path.length()))
    };
    let wall_runs = |offset: f64, mut cur: [f64; 2], mut first: bool, mut dir: Option<[f64; 2]>| {
        let mut out: Vec<Run> = Vec::new();
        let mut loops: Vec<Contour> = shape_loops(&rounded_offset(&shape, offset, mcr), false)
            .into_iter()
            .map(|l| if climb { l } else { l.reversed() })
            .collect();
        while !loops.is_empty() {
            let i = (0..loops.len())
                .min_by(|&a, &b| {
                    let da = dist2(loops[a].started_near(cur).vertices[0].pos(), cur);
                    let db = dist2(loops[b].started_near(cur).vertices[0].pos(), cur);
                    da.total_cmp(&db)
                })
                .expect("a loop");
            let l = loops.remove(i).started_near(cur);
            let start = l.vertices[0].pos();
            let path = Path::of(&l);
            // From outside the stock: a loop wholly clear of it cuts nothing.
            if let Some(Air {
                clear: [lo, hi], ..
            }) = floor.air
                && path.samples(h).into_iter().all(|p| {
                    p[0] < lo[0] - r || p[0] > hi[0] + r || p[1] < lo[1] - r || p[1] > hi[1] + r
                })
            {
                continue;
            }
            // Smooth: tangent arcs off the last cut and onto the loop, the
            // largest radius that keeps clear of the walls.
            let via = match (smooth, dir) {
                (Some(radius), Some(leave)) if !first => (0..5)
                    .filter_map(|k| {
                        smooth_way(
                            cur,
                            leave,
                            start,
                            path.tangent_at(0.0),
                            radius / f64::from(1 << k),
                        )
                    })
                    .find(|way| path_clear(&edges, wall, round, way)),
                _ => None,
            };
            let link = if first {
                Link::Enter
            } else if via.is_some() || way_clear(&edges, wall, round, cur, start, h / 2.0) {
                Link::Feed
            } else {
                Link::Lift
            };
            first = false;
            dir = Some(path.tangent_at(path.length()));
            out.push(Run {
                start,
                path,
                link,
                via: via.unwrap_or_default(),
                back: false,
            });
            cur = start;
        }
        (out, cur)
    };
    let walls_from = runs.len();
    // Where the last loops, on the walls' own line, begin.
    let mut last_from = runs.len();
    // Offsets still to cut, the innermost last in the list.
    let mut pending: Vec<f64> = (0..count)
        .map(|j| wall + band * j as f64 / count as f64)
        .collect();
    let mut cut_to = wall + band;
    while let Some(offset) = pending.pop() {
        crate::stop::check()?;
        let (ring, cur_after) = wall_runs(offset, cur, runs.is_empty(), leaving(&runs, cur));
        if let Some(sm) = &mut sim {
            let mark = sm.checkpoint();
            let after = simulate(sm, &ring, pos, !runs.is_empty(), floor);
            if sm.peak > floor.limit && cut_to - offset > 0.02 * e {
                sm.rollback(&mark);
                pending.push(offset);
                pending.push((offset + cut_to) / 2.0);
                continue;
            }
            pos = after;
        }
        last_from = runs.len();
        runs.extend(ring);
        cur = cur_after;
        cut_to = offset;
    }
    // Rest machining: down where the floor is cut already, no way in.
    if ground.rest.is_some()
        && let Some(sm) = Sim::new(ground, r, floor.z, false)
    {
        for run in &mut runs {
            if run.link == Link::Enter && !sm.material_under(run.start) {
                run.link = Link::Lift;
            }
        }
    }
    // Minimum Ramp Diameter: a run that goes down by the entry itself
    // (the wall loops of an area too narrow for any front) takes the
    // helix asked for where it fits; where it does not, the entry would
    // ramp or plunge instead, so it is refused as the fronts' helix is,
    // with the largest helix that fits there.
    if let Some(left) = room.left {
        let space = floor.cuts.space;
        let own = |run: &Run| match op.entry {
            Entry::Helix { radius, .. } => {
                floor.air.is_none() && helix_center(&run.path, run.start, radius, space).is_some()
            }
            _ => false,
        };
        (runs, last_from) = only_landed(
            runs,
            walls_from,
            last_from,
            &own,
            ground,
            r,
            floor,
            (left, &walls),
        );
    } else if let (Entry::Helix { radius, .. }, Some(min), None) = (
        op.entry,
        op.adaptive.and_then(|a| a.min_ramp_diameter),
        floor.air,
    ) {
        let space = floor.cuts.space;
        let refused = |run: &Run| {
            let fits = |rad: f64| helix_center(&run.path, run.start, rad, space).is_some();
            let (mut lo, mut hi) = (0.0, radius);
            for _ in 0..30 {
                let mid = 0.5 * (lo + hi);
                if fits(mid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            no_helix_fits(min, 2.0 * lo, [run.start[0], run.start[1], floor.z])
        };
        for run in runs.iter().filter(|run| run.link == Link::Enter) {
            if helix_center(&run.path, run.start, radius, space).is_none() {
                return Err(refused(run));
            }
        }
        // Nor straight down into a small room behind a neck, where only the
        // walls' loops go: no place along the loop, and none beside its
        // start, is cut already.
        if runs.iter().any(|run| run.link == Link::Lift)
            && let Some(mut cut) = Sim::new(ground, r, floor.z, false)
        {
            let mut pos: Option<[f64; 3]> = None;
            for (i, run) in runs.iter().enumerate() {
                if run.link == Link::Lift
                    && cut.material_under(run.start)
                    && run
                        .path
                        .samples(r / 8.0)
                        .iter()
                        .all(|&p| cut.material_under(p))
                    && landing(&cut, run.start, r, &edges, wall, round, h / 2.0, None).is_none()
                {
                    return Err(refused(run));
                }
                pos = simulate(&mut cut, std::slice::from_ref(run), pos, i > 0, floor);
            }
        }
    }
    way_gaps("the-walls", &runs);
    if (refuse_narrow() || room.left.is_some())
        && let Some(a) = &op.adaptive
    {
        let allowed = engagement_of_depth(walk::allowance() * a.radial_depth(r), r);
        let mut tight = Vec::new();
        (runs, last_from) = refuse_tight(
            runs, walls_from, last_from, allowed, ground, r, floor, &mut tight,
        );
        if let Some(left) = room.left {
            for p in tight {
                left.add_tight([p[0], p[1], floor.z]);
            }
        }
        if runs.is_empty() && ground.rest.is_none() && room.left.is_none() {
            return Err(CamError::new(
                "The area is too narrow for this tool to clear within the maximum engagement: use a smaller tool.",
            ));
        }
        way_gaps("the-tight-places", &runs);
    }
    if room.left.is_some() && runs.is_empty() {
        return Ok((runs, long_line));
    }
    if ground.rest.is_some() {
        (runs, last_from) = walls_at_rest(runs, walls_from, last_from, ground, r, floor.z);
        if runs.is_empty() {
            // Nothing left that this tool can take.
            return Ok((runs, long_line));
        }
    }
    // (Before the ways are made again: what a cut eased leaves there, they
    // go round or lift over.)
    if kink_ease() > 0.0 {
        let clear = |w: &Path| path_clear(&edges, wall, round, w);
        // (Not the walls' own loops: their corners are the part's.)
        for run in runs.iter_mut().take(last_from) {
            if run.path.end().is_none_or(|e| dist2(e, run.start) < 1e-3) {
                continue;
            }
            if let Some(path) = ease_kinks(&run.path, kink_ease() * r, &clear) {
                run.path = path;
            }
        }
    }
    stage("crumbs-begin");
    crate::stop::check()?;
    if let Some(thin) = crumb_width()
        && !floor.both_ways
        && let Some(mut sm) = Sim::new(ground, r, floor.z, true)
    {
        // (Of a light load only a share: the next pass takes what is left
        // on top of its own.)
        let load = op.adaptive.as_ref().map(|a| a.radial_depth(r));
        let careful = load.map_or(thin, |l| thin.min(0.3 * l));
        let bold = crumb_share().zip(load).map(|(f, l)| (f * l, l));
        let mut known = KnownWays::new();
        let mut cuts = None;
        let mut trim = |runs: Vec<Run>, sm: &mut Sim, thin: &dyn Fn([f64; 2]) -> f64| {
            let mut runs = runs;
            let mut walls = last_from;
            if let Some(min) = split_thin_length() {
                // (The same passes each time.)
                let cuts = cuts.get_or_insert_with(|| step_cuts(&runs, sm));
                (runs, walls) = split_thin(runs, last_from, cuts, thin, min);
                way_gaps("the-split", &runs);
            }
            drop_crumbs(
                runs,
                walls,
                sm,
                thin,
                &|w| path_clear(&edges, wall, round, w),
                &mut known,
            )
        };
        (runs, last_from) = match bold {
            None => trim(runs, &mut sm, &|_| careful),
            // More is left out, and where a later cut then takes too much
            // on top of its own, only as much as without: trimmed again
            // with those places known, at last carefully everywhere.
            Some((bold, load)) => {
                let allowed = engagement_of_depth(walk::allowance() * load, r);
                let mut spots: Vec<[f64; 2]> = Vec::new();
                let mut done = None;
                for _ in 0..4 {
                    let start = sm.checkpoint();
                    let near = |p: [f64; 2]| spots.iter().any(|&s| dist2(s, p) < 3.0 * r);
                    let some = trim(runs.clone(), &mut sm, &|p| {
                        if near(p) { careful } else { bold }
                    });
                    sm.rollback(&start);
                    stage("crumbs-trimmed");
                    let Some(mut replay) = Sim::new(ground, r, floor.z, false) else {
                        break;
                    };
                    simulate(&mut replay, &some.0, None, false, floor);
                    let known = spots.len();
                    for &(p, v, _) in &replay.trace {
                        if v > allowed && spots.iter().all(|&s| dist2(s, p) > 0.5 * r) {
                            spots.push(p);
                        }
                    }
                    if asked("MITCAD_ADAPTIVE_TIMES") {
                        eprintln!("bold crumbs: {} spots over the load", spots.len() - known);
                    }
                    stage("crumbs-replayed");
                    if replay.peak <= allowed {
                        done = Some(some);
                        break;
                    }
                    // (With no new place it would be trimmed the same again.)
                    if spots.len() == known {
                        break;
                    }
                }
                match done {
                    Some(d) => d,
                    None => trim(runs, &mut sm, &|_| careful),
                }
            }
        };
    }
    if round_links()
        && !floor.both_ways
        && let Some(mut sm) = Sim::new(ground, r, floor.z, true)
    {
        air_to_links(&mut runs, last_from, &mut sm);
    }
    way_gaps("the-crumbs", &runs);
    // Where the tool would come down onto material left at the start of a
    // run (a sliver the fronts left by a wall or an island, at the tool's
    // edge), it comes down beside it on ground cut and goes in at the
    // feed: replayed run by run, the nearest point within a radius whose
    // tool is clear of material and from which the straight way in keeps
    // inside the walls. Found none, it is left as it was (and refused).
    // The replay is the material as the path cuts it, as `quiet_links`
    // measures it: with a Lift Height, a front cut back (Both Ways) whose
    // way to it cuts nothing would be lifted, so the pocket is planned
    // again with every front in the operation's direction, the lifts kept
    // (the plan's own measure keeps this to a rarity: a landing above
    // can clear what the way would have cut).
    stage("replay-begins");
    if let Some(mut replay) = Sim::new(ground, r, floor.z, false) {
        let mut pos: Option<[f64; 3]> = None;
        for i in 0..runs.len() {
            crate::stop::check()?;
            let start = runs[i].start;
            if runs[i].link == Link::Lift
                && (replay.material_under(start)
                    // (With the crumbs trimmed: also a sliver at its very
                    // edge, half a cell of the replay the least.)
                    || (crumb_width().is_some()
                        && replay.material_within(start, r - 0.5 * replay.hm)))
                && let Some(at) = landing(
                    &replay,
                    start,
                    r,
                    &edges,
                    wall,
                    round,
                    h / 2.0,
                    crumb_width().map(|_| runs[i].path.tangent_at(0.0)),
                )
            {
                let mut via = Path::default();
                via.line(at, start);
                runs[i].via = via;
            }
            if round_links() && i > 0 && runs[i].link == Link::Feed && !runs[i].back {
                let before = runs[i - 1].path.end().or(Some(runs[i - 1].start));
                let way = link_way(&runs[i], before);
                // (Only a way that cuts nothing: rounded, it still does.)
                let quiet = |w: &Path| {
                    replay.touches_none(&w.samples(r / 16.0)) && path_clear(&edges, wall, round, w)
                };
                if let Some(way) = round_way(&way, r, &quiet) {
                    runs[i].via = way;
                }
            }
            if runs[i].back && floor.lifts {
                // The way alone, then the cut from its start.
                let way = Run {
                    path: Path::default(),
                    ..runs[i].clone()
                };
                let before = replay.removed;
                pos = simulate(&mut replay, std::slice::from_ref(&way), pos, i > 0, floor);
                if replay.removed <= before {
                    let forward = Floor {
                        both_ways: false,
                        ..*floor
                    };
                    return plan_pocket(op, tool, room, e, &forward, from);
                }
                let cut = Run {
                    link: Link::Feed,
                    via: Path::default(),
                    ..runs[i].clone()
                };
                pos = simulate(&mut replay, std::slice::from_ref(&cut), pos, true, floor);
                continue;
            }
            pos = simulate(&mut replay, &runs[i..=i], pos, i > 0, floor);
        }
    }
    way_gaps("the-replay", &runs);
    stage("done");
    Ok((runs, long_line))
}

/// The toolpath of a pocket cleared adaptively.
pub fn adaptive_pocket(op: &PocketOp, tool: &Tool, a: &Adaptive) -> Result<Toolpath, CamError> {
    adaptive_pocket_in(op, tool, a, Room::of(op, tool))
}

/// The toolpath of a pocket cleared adaptively with the tool's center
/// inside `room`; the operation's region is the material it clears.
pub(crate) fn adaptive_pocket_in(
    op: &PocketOp,
    tool: &Tool,
    a: &Adaptive,
    room: Room,
) -> Result<Toolpath, CamError> {
    adaptive_in(op, tool, a, room, None)
}

/// The toolpath of an adaptive pocket on what `before` left (rest
/// machining): only where material is left on each level's floor, come down
/// to where the floor is cut already, at the same load. No moves where
/// nothing is left that the tool can take.
pub fn pocket_after(
    op: &PocketOp,
    tool: &Tool,
    before: &[EarlierCut],
) -> Result<Toolpath, CamError> {
    super::pocket::check_flat_end(tool)?;
    let made = levels_after(op, tool, before, |part, rest| {
        let room = Room {
            rest: Some(rest),
            ..Room::of(part, tool)
        };
        super::pocket::pocket_in(part, tool, room).map(Some)
    })?;
    Ok(made.unwrap_or_default())
}

/// [`pocket_after`] (the whole pocket after nothing) that, where it would
/// refuse the pocket, leaves the areas too small for the helix or the
/// cutting radius and clears the others: the toolpath and, where the whole
/// was refused, what there is to tell and the refusal. Refused as before
/// where nothing else is to clear, and where a level would run into what
/// was left above it.
pub fn pocket_leaving(
    op: &PocketOp,
    tool: &Tool,
    before: &[EarlierCut],
) -> Result<(Toolpath, Option<(Told, CamError)>), CamError> {
    super::pocket::check_flat_end(tool)?;
    let whole = match before.is_empty() {
        true => super::pocket::pocket(op, tool),
        false => pocket_after(op, tool, before),
    };
    let why = match whole {
        Ok(path) => return Ok((path, None)),
        Err(why) if op.adaptive.is_none() || op.finish.stock_contours.is_some() => return Err(why),
        Err(why) => why,
    };
    let left = Left::default();
    let room = Room {
        left: Some(&left),
        ..Room::of(op, tool)
    };
    let made = match before.is_empty() {
        true => super::pocket::pocket_in(op, tool, room).ok(),
        false => levels_after(op, tool, before, |part, rest| {
            let room = Room {
                rest: Some(rest),
                ..room
            };
            super::pocket::pocket_in(part, tool, room).map(Some)
        })
        .ok()
        .flatten()
        .filter(|path| only_under_cut(op, tool, before, path)),
    };
    match made {
        Some(path) if !path.moves.is_empty() => {
            let told = Told {
                left: left.areas(tool.diameter),
                tight: left.tight_areas(tool.diameter),
                over: left.over(),
                radius: left.radius(),
                floors: Vec::new(),
                farther: None,
            };
            Ok((path, Some((told, why))))
        }
        _ => Err(why),
    }
}

/// Whether no place of the pocket is wider than 2.2 times the tool: there
/// the fronts' rings are planned and not the walk, which wandered on such
/// (69 small pockets, 10 mm tool: 1.5 % slower together than
/// the better of the two in each, 16 s at most).
fn little_wider(op: &PocketOp, tool: &Tool) -> bool {
    const WIDEST: f64 = 2.2;
    let by = 0.5 * WIDEST * tool.diameter + op.stock_to_leave + 1e-3;
    is_empty(&shape_offset(&region_shape(&op.region), by))
}

/// Why the tool cannot go down at `p` to clear `op`, in words; none where
/// it can.
pub fn predrill_unused(op: &PocketOp, tool: &Tool, p: [f64; 2]) -> Option<&'static str> {
    if op.finish.stock_contours.is_some() {
        return Some("the area is entered from outside the stock");
    }
    let r = tool.radius();
    let shape = region_shape(&op.region);
    if !Area::of_shape(&shape).contains(p) {
        return Some("it is outside the area");
    }
    let round = op.adaptive.map_or(0.0, |a| a.min_cutting_radius);
    // (With room to open the hole from there.)
    let wall = r + op.stock_to_leave + 0.06 * r;
    let room = rounded_offset(&shape, wall, round);
    (is_empty(&room) || !Area::of_shape(&room).contains(p))
        .then_some("it is too close to a wall for the tool")
}

/// Where `path` (of `op`, after the operations `before`) goes straight down
/// into material although the entry is a helix: none fits there. On the
/// first level (the others go down in the same places).
pub fn straight_down(
    op: &PocketOp,
    path: &Toolpath,
    tool: &Tool,
    before: &[EarlierCut],
) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    let (Entry::Helix { .. }, None, Ok(levels)) =
        (op.entry, op.finish.stock_contours, op.depths.levels())
    else {
        return out;
    };
    let (z, r) = (levels[0], tool.radius());
    let rest = (!before.is_empty()).then(|| Rest::at(before, z, op.stock_to_leave));
    let Some(mut sim) = Sim::new(Ground::new(&op.region, rest.as_ref()), r, z, false) else {
        return out;
    };
    for (from, m) in path
        .moves
        .iter()
        .map(Move::to)
        .zip(path.moves.iter().skip(1))
    {
        let to = m.to();
        let p = [to[0], to[1]];
        if (to[2] - z).abs() < 1e-9
            && from[2] > z + 1e-3
            && dist2([from[0], from[1]], p) < 1e-6
            && !op.finish.predrill.iter().any(|&q| dist2(q, p) < 1e-6)
            && sim.material_under(p)
            && !out.iter().any(|q| dist2(*q, p) < r)
        {
            out.push(p);
        }
        sim.feed(from, m);
    }
    out
}

/// Whether each level of `path` runs only where the level above it was cut,
/// by it or by the operations before.
fn only_under_cut(op: &PocketOp, tool: &Tool, before: &[EarlierCut], path: &Toolpath) -> bool {
    let Ok(levels) = op.depths.levels() else {
        return false;
    };
    levels[..levels.len().saturating_sub(1)].iter().all(|&z| {
        let deeper = |m: &Move| m.to()[2] < z - 1e-6;
        let first = path
            .moves
            .iter()
            .position(deeper)
            .unwrap_or(path.moves.len());
        let done = Toolpath {
            moves: path.moves[..first].to_vec(),
            ..Toolpath::default()
        };
        let mut cuts = before.to_vec();
        cuts.push(EarlierCut { tool, path: &done });
        let mut above = op.clone();
        above.depths.bottom = z;
        let stands = Rest::at(&cuts, z, op.stock_to_leave);
        let below = Toolpath {
            moves: path.moves[first.saturating_sub(1)..].to_vec(),
            ..Toolpath::default()
        };
        runs_into(&above, tool, None, &stands, &below).is_none()
    })
}

/// [`adaptive_open_sides`] on what `before` left ([`pocket_after`]).
pub fn open_sides_after(
    op: &PocketOp,
    tool: &Tool,
    before: &[EarlierCut],
) -> Result<Option<Toolpath>, CamError> {
    super::pocket::check_flat_end(tool)?;
    let (Some(a), Some(stock)) = (&op.adaptive, op.finish.stock_contours) else {
        return Err(CamError::new(NO_BOX));
    };
    levels_after(op, tool, before, |part, rest| {
        outside_in(part, tool, a, stock, true, Some(rest))
    })
}

/// Each level of `op` on what `before` left there, planned by `plan` (None
/// where one of them has no plan).
fn levels_after(
    op: &PocketOp,
    tool: &Tool,
    before: &[EarlierCut],
    plan: impl Fn(&PocketOp, &Rest) -> Result<Option<Toolpath>, CamError>,
) -> Result<Option<Toolpath>, CamError> {
    if op.adaptive.is_none() {
        return Err(CamError::new(
            "Only an adaptive pocket takes what earlier operations left.",
        ));
    }
    let levels = op.depths.levels()?;
    let rests: Vec<Rest> = levels
        .iter()
        .map(|&z| Rest::at(before, z, op.stock_to_leave))
        .collect();
    let r = tool.radius();
    let map = |i: usize| {
        Sim::new(
            Ground::new(&op.region, Some(&rests[i])),
            r,
            levels[i],
            false,
        )
        .map(|s| s.mat)
    };
    let mut path = Toolpath::default();
    let mut above = op.depths.top;
    let mut i = 0;
    let mut here = map(0);
    while i < levels.len() {
        // The levels below with the same left, as deep: planned once.
        let step = above - levels[i];
        let mut last = i;
        let mut next = None;
        while last + 1 < levels.len() {
            next = map(last + 1);
            if next.is_none()
                || next != here
                || (levels[last] - levels[last + 1] - step).abs() > 1e-9
            {
                break;
            }
            last += 1;
        }
        let mut part = op.clone();
        part.depths = Depths {
            top: above,
            bottom: levels[last],
            step_down: step,
        };
        let Some(made) = plan(&part, &rests[i])? else {
            return Ok(None);
        };
        path.moves.extend(made.moves);
        above = levels[last];
        here = next;
        i = last + 1;
    }
    Ok(Some(path))
}

/// Dev knob `MITCAD_ADAPTIVE_CLIP` = "x0,y0,x1,y1": an
/// adaptive pocket cut only inside that box (to try a large part a piece
/// at a time); with `MITCAD_ADAPTIVE_TRACE` its outline's and islands' boxes
/// are printed.
pub(crate) fn dev_clip(op: &PocketOp) -> Result<Option<PocketOp>, CamError> {
    let Ok(v) = setting("MITCAD_ADAPTIVE_CLIP") else {
        return Ok(None);
    };
    if op.adaptive.is_none() {
        return Ok(None);
    }
    let bx = |c: &Contour| {
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for v in &c.vertices {
            let p = v.pos();
            lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
        (lo, hi)
    };
    if asked("MITCAD_ADAPTIVE_TRACE") {
        eprintln!("clip: outer {:.1?}", bx(&op.region.outer));
        for i in &op.region.islands {
            eprintln!("clip: island {:.1?}", bx(i));
        }
        eprintln!("clip: stock contours {:.1?}", op.finish.stock_contours);
    }
    let n: Vec<f64> = v.split(',').filter_map(|t| t.trim().parse().ok()).collect();
    if n.len() != 4 {
        return Ok(None);
    }
    let (lo, hi) = ([n[0], n[1]], [n[2], n[3]]);
    let mut op = op.clone();
    // With Stock Contours the area runs on past the stock (the tool comes in
    // from there): cut 30 mm past the box, the stock cut at the box.
    let m = if op.finish.stock_contours.is_some() {
        30.0
    } else {
        0.0
    };
    op.region = region_in_box(&op.region, [lo[0] - m, lo[1] - m], [hi[0] + m, hi[1] + m])?;
    if let Some(s) = &mut op.finish.stock_contours {
        *s = [
            [s[0][0].max(lo[0]), s[0][1].max(lo[1])],
            [s[1][0].min(hi[0]), s[1][1].min(hi[1])],
        ];
    }
    Ok(Some(op))
}

/// A region cut off by the box from `lo` to `hi`: the part of its outer
/// outline inside the box, which must be one piece, and its islands that
/// reach into the box.
fn region_in_box(region: &Region, lo: [f64; 2], hi: [f64; 2]) -> Result<Region, CamError> {
    use cavalier_contours::polyline::{BooleanOp, PlineSource};
    let rect = Contour::rectangle(lo, hi);
    let cut = region
        .outer
        .oriented(true)
        .to_pline()
        .boolean(&rect.to_pline(), BooleanOp::And);
    // A piece with no width is no ground: an open side run out along the
    // box's own edge, off it by a rounding (99.99999999999999 at one end,
    // 100.00000000000003 at the other), leaves slivers there.
    let mut pieces: Vec<Contour> = cut
        .pos_plines
        .iter()
        .map(|p| Contour::from_pline(&p.pline))
        .filter(|c| 2.0 * c.area().abs() > 1e-6 * c.length())
        .collect();
    if pieces.len() != 1 || !cut.neg_plines.is_empty() {
        return Err(CamError::new(
            "The area to clear falls apart inside the stock: pick its parts as operations of their own.",
        ));
    }
    let inside = |p: [f64; 2]| p[0] > lo[0] && p[0] < hi[0] && p[1] > lo[1] && p[1] < hi[1];
    let islands = region
        .islands
        .iter()
        .filter(|i| i.vertices.iter().any(|v| inside(v.pos())))
        .cloned()
        .collect();
    Ok(Region::new(pieces.remove(0), islands))
}

/// Stock Contours with adaptive clearing: the region (its outer
/// outline far outside the stock, or open on a side) cleared from outside
/// the stock (its box `stock`) in. The material is the region inside the
/// stock; the tool's center may go out to a radius and a millimetre past
/// it, where it is clear of the stock. The fronts grow in from there, so
/// every depth starts outside the stock and no helix goes down into it.
pub(crate) fn adaptive_outside_in(
    op: &PocketOp,
    tool: &Tool,
    a: &Adaptive,
    stock: [[f64; 2]; 2],
    rest: Option<&Rest>,
) -> Result<Toolpath, CamError> {
    Ok(outside_in(op, tool, a, stock, false, rest)?.expect("planned"))
}

/// Adaptive clearing of an area whose open sides lie on the stock's own
/// edge (the part drops away there and the stock ends): the same material
/// cleared from the air past those sides in, as Stock Contours clears,
/// with no helix down into it. `op.region` is the area run out past those
/// sides (the material is what of it is inside the stock's box
/// `op.finish.stock_contours`). None where a part of the area has no way
/// in from the air (behind a neck narrower than the tool, or not reaching
/// the open side): it would need its own way down.
pub fn adaptive_open_sides(op: &PocketOp, tool: &Tool) -> Result<Option<Toolpath>, CamError> {
    super::pocket::check_flat_end(tool)?;
    let (Some(a), Some(stock)) = (&op.adaptive, op.finish.stock_contours) else {
        return Err(CamError::new(NO_BOX));
    };
    outside_in(op, tool, a, stock, true, None)
}

/// [`adaptive_outside_in`]; with `all_open`, None where a part of the
/// room the tool's center has is not open to the air.
fn outside_in(
    op: &PocketOp,
    tool: &Tool,
    a: &Adaptive,
    stock: [[f64; 2]; 2],
    all_open: bool,
    rest: Option<&Rest>,
) -> Result<Option<Toolpath>, CamError> {
    let [lo, hi] = stock;
    if !(lo[0] < hi[0] && lo[1] < hi[1]) {
        return Err(CamError::new("The stock's outline is empty."));
    }
    let offset = op.finish.stock_offset.unwrap_or(0.0);
    if !(offset.is_finite() && offset >= 0.0) {
        return Err(CamError::new("The stock offset must be zero or more."));
    }
    let clear = tool.radius() + op.stock_to_leave;
    // The fronts keep a margin (under a grid step, see `plan_pocket`; the
    // grid's step is a quarter of the adaptive step or more on a large
    // area) in from the room's edge: the room reaches four grid steps past
    // the tool's room outside the stock, so that the
    // fronts always have nodes in the air to grow from, however large the
    // engagement (at 100 degrees the margin had taken the whole band, and
    // the fronts started from a plunge in the middle).
    let base = tool.radius() + super::pocket_outside::OUTSIDE + offset + clear;
    let span = ((hi[0] - lo[0] + 2.0 * base) * (hi[1] - lo[1] + 2.0 * base)).max(1e-6);
    let h = (a.radial_depth(tool.radius()) / 4.0)
        .max((span / SOFT_NODES).sqrt())
        .max(1e-3);
    let grow = base + 4.0 * h;
    // Something kept must stand in the stock (as for the Pocket's).
    let inside = |p: [f64; 2]| p[0] > lo[0] && p[0] < hi[0] && p[1] > lo[1] && p[1] < hi[1];
    let stands = std::iter::once(&op.region.outer)
        .chain(op.region.islands.iter())
        .any(|c| Path::of(c).samples(1.0).into_iter().any(inside));
    if !stands {
        return Err(CamError::new(
            "Nothing stands in the stock: Stock Contours has nothing to clear round.",
        ));
    }
    let reach = region_in_box(
        &op.region,
        [lo[0] - grow, lo[1] - grow],
        [hi[0] + grow, hi[1] + grow],
    )?;
    // Every part of the room the tool's center has reaches into the air
    // (half the margin past where the tool is clear of the stock).
    if all_open {
        let r = tool.radius();
        let mcr = a.min_cutting_radius;
        let middle = rounded_offset(&region_shape(&reach), clear, mcr);
        let out = r + offset + 0.5 * super::pocket_outside::OUTSIDE;
        let open = |c: &Contour| {
            c.vertices.iter().any(|v| {
                let p = v.pos();
                p[0] < lo[0] - out || p[0] > hi[0] + out || p[1] < lo[1] - out || p[1] > hi[1] + out
            })
        };
        let parts: Vec<Contour> = middle
            .ccw_plines
            .iter()
            .map(|p| Contour::from_pline(&p.polyline))
            .collect();
        if parts.is_empty() || !parts.iter().all(open) {
            return Ok(None);
        }
    }
    // The material is as large as the stock may be, its box grown by the
    // offset: a cut in what the offset allows for keeps to the load too.
    let (lo, hi) = (lo.map(|v| v - offset), hi.map(|v| v + offset));
    let mut inner = op.clone();
    inner.region = region_in_box(&op.region, lo, hi)?;
    inner.finish.stock_contours = None;
    // Down in the air outside the stock, as the Pocket's Stock Contours:
    // a ramp or a helix from there could end over the stock.
    inner.entry = Entry::Plunge;
    let room = Room {
        region: &reach,
        clear,
        width: tool.flat_width(),
        rest,
        left: None,
    };
    // The tool counts as clear of the stock that much farther out.
    let air = Air {
        clear: [lo, hi],
        offset: 0.0,
    };
    adaptive_in(&inner, tool, a, room, Some(air)).map(Some)
}

/// Laps along the walls of a 3D level where what stands there is no thicker
/// than the load, each taking all of it in one go: a stair the deeper level
/// left on a slope, a skin of stock round the part. Along the line the
/// tool's center keeps to (`room`), in the operation's direction, rolled on
/// and off in arcs from floor already clear. `op.region` is the level's
/// material, less what `room.rest` cut of it; what is thicker, and what no
/// lap can roll on to, is left for the plan.
pub(super) fn wall_laps(
    op: &PocketOp,
    tool: &Tool,
    a: &Adaptive,
    stock: Option<[[f64; 2]; 2]>,
    room: Room,
) -> Vec<Path> {
    let (r, z) = (tool.radius(), op.depths.bottom);
    let region = stock.and_then(|[lo, hi]| region_in_box(&op.region, lo, hi).ok());
    let region = region.as_ref().unwrap_or(&op.region);
    let ground = Ground::new(region, room.rest).whole();
    let Some(before) = Sim::new(ground, r, z, false) else {
        return Vec::new();
    };
    let most = walk::allowance() * a.radial_depth(r);
    let middle = shape_offset(&region_shape(room.region), room.clear);
    let inside = shape_offset(&region_shape(room.region), (room.clear - 2e-3).max(0.0));
    let inside = Area::of_shape(&inside);
    let mut sim = before.blank(before.mat.clone());
    // Whether a way, cut on what stands now, takes the load at most all
    // along: over any stretch of it `over` long (a corner's skin on both
    // sides is more for a moment).
    let mut probe = before.blank(before.mat.clone());
    probe.undo = Some(Vec::new());
    let probe = std::cell::RefCell::new(probe);
    let light = |way: &Path, over: f64| {
        let mut probe = probe.borrow_mut();
        let mark = probe.checkpoint();
        let step = way.length() / (3 * cover_steps(way, r)) as f64;
        let window = ((over / step).round() as usize).max(1);
        let took: Vec<f64> = way
            .samples(step)
            .into_iter()
            .map(|p| probe.clear(p))
            .collect();
        probe.rollback(&mark);
        let most = 1.1 * most * step * window as f64;
        // (Where it begins it stands clear, or touches only.)
        let short = took.len() <= window;
        let took = &took[1.min(took.len())..];
        let all = |w: &[f64]| w.iter().sum::<f64>() <= most;
        if short {
            all(took)
        } else {
            took.windows(window).all(all)
        }
    };
    let mut laps = Vec::new();
    for line in middle.ccw_plines.iter().chain(&middle.cw_plines) {
        // The room on the left: the wall, and what stands before it, on the
        // right (climb).
        let climb = op.direction == super::Direction::Climb;
        let whole = Path::of(&Contour::from_pline(&line.polyline));
        let whole = if climb { whole } else { whole.reversed() };
        let len = whole.length();
        if len < r {
            continue;
        }
        let n = 2 * cover_steps(&whole, r);
        let dt = len / n as f64;
        let at = |k: usize| whole.point_at(dt * (k % n) as f64).unwrap_or([0.0; 2]);
        // Two cells in from the tool's edge, as elsewhere, but a skin half a
        // millimetre thick is seen by a large tool, with large cells, too.
        let edge = (2.0 * before.hm).min(0.25).min((0.5 - before.hm).max(0.05));
        let touch: Vec<bool> = (0..n)
            .map(|k| before.material_within(at(k), r - edge))
            .collect();
        if !touch.contains(&true) {
            continue;
        }
        // From where the tool is clear, if anywhere.
        let first = touch.iter().position(|t| !t);
        if first.is_none() {
            sim.clear(at(0));
        }
        let zero = first.unwrap_or(0);
        // How thick a cut it is: what a stretch of a radius removes.
        let window = ((r / dt).round() as usize).max(1);
        let took: Vec<f64> = (0..n).map(|k| sim.clear(at(zero + k + 1))).collect();
        let mut sum = 0.0;
        let mut thin = vec![false; n];
        for k in 0..n {
            sum += took[k];
            if k >= window {
                sum -= took[k - window];
            }
            thin[k] = sum <= most * dt * window as f64;
        }
        // The stretches (from, to) in steps from `zero`: where something
        // stands, no gap longer than the tool's diameter between, up to
        // where it is too thick.
        let more = (r / 2.0 / dt).ceil() as usize;
        let mut spans: Vec<(usize, usize, bool)> = Vec::new();
        let mut k = 0;
        while k < n {
            if !(touch[(zero + k) % n] && thin[k]) {
                k += 1;
                continue;
            }
            let from = k;
            let mut to = k;
            while k < n && thin[k] && k - to <= 4 * window {
                if touch[(zero + k) % n] {
                    to = k;
                }
                k += 1;
            }
            // (Cut short by a thick place, before or after.)
            let cut = (from > 0 && !thin[from - 1]) || (k < n && !thin[k]);
            spans.push((from, to, cut));
        }
        for (from, to, cut) in spans {
            let round = first.is_none() && from == 0 && to + 1 >= n;
            if cut && (to - from) < 6 * window {
                continue;
            }
            let (t0, t1) = if round {
                (0.0, len + 0.3 * r)
            } else {
                let before = if from > 0 && !thin[from - 1] { 0 } else { more };
                let after = if to + 1 < n && !thin[to + 1] { 0 } else { more };
                (
                    dt * (zero + from) as f64 - dt * before as f64,
                    dt * (zero + to + after) as f64,
                )
            };
            let piece = |a: f64, b: f64| -> Path {
                let turn = (a / len).floor() * len;
                let (a, b) = (a - turn, b - turn);
                if b <= len {
                    whole.slice(a, b)
                } else {
                    whole
                        .slice(a, len)
                        .joined(&whole.slice(0.0, (b - len).min(len)))
                }
            };
            // Rolled on from the room's side: a quarter turn.
            let turn = |p: [f64; 2], t: [f64; 2], radius: f64, on: bool| -> (Path, [f64; 2]) {
                let left = if climb { [-t[1], t[0]] } else { [t[1], -t[0]] };
                let center = [p[0] + left[0] * radius, p[1] + left[1] * radius];
                let along = if on { -radius } else { radius };
                let far = [center[0] + t[0] * along, center[1] + t[1] * along];
                let mut path = Path::default();
                let (from, to) = if on { (far, p) } else { (p, far) };
                path.arc(from, to, center, climb);
                (path, far)
            };
            let fits = |path: &Path| path.samples(r / 8.0).iter().all(|&p| inside.contains(p));
            let roll_on = |t0: f64| {
                let p = piece(t0, t0 + dt);
                let (s, t) = (p.start()?, p.tangent_at(0.0));
                [1.0, 0.7, 0.5, 0.35, 0.2].iter().find_map(|&k| {
                    let (path, far) = turn(s, t, k * r, true);
                    let clear = fits(&path) && !before.material_within(far, r - before.hm);
                    (clear && light(&path, 0.5 * r)).then_some(path)
                })
            };
            // A lap all round may begin anywhere, another up to a radius
            // farther along: where it can be rolled on.
            let starts: Vec<f64> = if round {
                (0..12).map(|k| len * f64::from(k) / 12.0).collect()
            } else {
                let most = (t1 - t0 - 2.0 * r).max(0.0);
                (0..3)
                    .map(|k| 0.5 * r * f64::from(k))
                    .filter(|&by| by <= most)
                    .collect()
            };
            // Down beside it, straight on.
            let beside = |t: f64| {
                let clear = !round && !before.material_within(piece(t, t1).start()?, r - before.hm);
                clear.then(Path::default)
            };
            let made = starts.into_iter().find_map(|by| {
                let on = roll_on(t0 + by).or_else(|| beside(t0 + by))?;
                let lap = piece(t0 + by, if round { t1 + by } else { t1 });
                let (end, t) = (lap.end()?, lap.tangent_at(lap.length()));
                let off = [0.5, 0.35, 0.2].iter().find_map(|&k| {
                    let (path, _) = turn(end, t, k * r, false);
                    (fits(&path) && light(&path, 0.5 * r)).then_some(path)
                });
                let lap = if on.is_empty() { lap } else { on.joined(&lap) };
                let lap = match off {
                    Some(off) => lap.joined(&off),
                    None => lap,
                };
                light(&lap, r).then_some(lap)
            });
            laps.extend(made);
        }
    }
    laps
}

/// Whether what `room.rest` left of a 3D level's material is nothing the
/// tool would go to ([`REST_THIN`]).
pub(super) fn nothing_left(
    op: &PocketOp,
    tool: &Tool,
    stock: Option<[[f64; 2]; 2]>,
    room: Room,
) -> bool {
    let region = stock.and_then(|[lo, hi]| region_in_box(&op.region, lo, hi).ok());
    let ground = Ground::new(region.as_ref().unwrap_or(&op.region), room.rest);
    Sim::new(ground, tool.radius(), op.depths.bottom, false)
        .is_some_and(|sim| !sim.mat.contains(&true))
}

/// Whether what `real` leaves on a 3D level is no more than `guess` does:
/// nothing thick enough to go to (but for a crumb) where the guess has none.
pub(super) fn no_more_left(
    op: &PocketOp,
    tool: &Tool,
    stock: Option<[[f64; 2]; 2]>,
    [guess, real]: [&Rest; 2],
) -> bool {
    let (r, z) = (tool.radius(), op.depths.bottom);
    let region = stock.and_then(|[lo, hi]| region_in_box(&op.region, lo, hi).ok());
    let region = region.as_ref().unwrap_or(&op.region);
    let was = Sim::new(Ground::new(region, Some(guess)).whole(), r, z, false);
    let work = Sim::new(Ground::new(region, Some(real)), r, z, false);
    let (Some(was), Some(work)) = (was, work) else {
        return false;
    };
    let more = |n: &usize| work.mat[*n] && !was.mat[*n];
    let area = (0..work.mat.len()).filter(more).count() as f64 * was.hm * was.hm;
    let holds = area <= (REST_THIN * r).powi(2);
    if !holds && asked("MITCAD_ADAPTIVE_TIMES") {
        eprintln!("early {z:.2}: {area:.2} mm2 more left than guessed");
    }
    holds
}

/// Whether `path`, made for a 3D level on what `guess` leaves, is as good on
/// what `real` leaves, which is no more ([`no_more_left`]): the tool comes
/// down onto material nowhere it did not, and no cut goes over the
/// engagement `allowed` that was within it.
pub(super) fn holds(
    op: &PocketOp,
    tool: &Tool,
    stock: Option<[[f64; 2]; 2]>,
    [guess, real]: [&Rest; 2],
    path: &Toolpath,
    allowed: f64,
) -> bool {
    let (r, z) = (tool.radius(), op.depths.bottom);
    let region = stock.and_then(|[lo, hi]| region_in_box(&op.region, lo, hi).ok());
    let region = region.as_ref().unwrap_or(&op.region);
    let sim = |rest| Sim::new(Ground::new(region, Some(rest)).whole(), r, z, false);
    let (Some(mut was), Some(mut is)) = (sim(guess), sim(real)) else {
        return false;
    };
    let times = asked("MITCAD_ADAPTIVE_TIMES");
    let mut at: Option<[f64; 3]> = None;
    for m in &path.moves {
        let to = m.to();
        if let Some(from) = at {
            let p = [to[0], to[1]];
            if to[2] < from[2] - 1e-9
                && (to[2] - z).abs() < 1e-9
                && is.material_under(p)
                && !was.material_under(p)
            {
                if times {
                    eprintln!("early {z:.2}: down onto what is left at {p:.1?}");
                }
                return false;
            }
            was.feed(from, m);
            is.feed(from, m);
        }
        at = Some(to);
    }
    let most = |s: &Sim| s.trace.iter().map(|t| t.1).fold(0.0, f64::max);
    let (now, then) = (most(&is), most(&was));
    if times {
        eprintln!("early {z:.2}: {now:.1} deg at most, {then:.1} guessed");
    }
    now <= allowed || now <= then + 0.5
}

/// Where `path`, of deeper levels, first runs into what `rest` leaves of a
/// 3D level's pocket above it: more than a crumb, a fifth of the radius
/// inside the tool's rim (along the same walls the rim touches what the
/// grid rounds).
pub(super) fn runs_into(
    op: &PocketOp,
    tool: &Tool,
    stock: Option<[[f64; 2]; 2]>,
    rest: &Rest,
    path: &Toolpath,
) -> Option<[f64; 2]> {
    let (r, z) = (tool.radius(), op.depths.bottom);
    let region = stock.and_then(|[lo, hi]| region_in_box(&op.region, lo, hi).ok());
    let ground = Ground::new(region.as_ref().unwrap_or(&op.region), Some(rest));
    let mut sim = Sim::new(ground, 0.8 * r, z, false)?;
    if !sim.mat.contains(&true) {
        return None;
    }
    let mut at: Option<[f64; 3]> = None;
    let mut taken = 0.0;
    for m in &path.moves {
        let to = m.to();
        let from = at.replace(to).unwrap_or(to);
        if from[2].min(to[2]) >= z - 1e-6 {
            continue;
        }
        let mut prev = [from[0], from[1]];
        for q in move_points(from, m, r * 1e-3) {
            let q = [q[0], q[1]];
            let n = ((dist2(prev, q) / (r / 8.0)).ceil() as usize).max(1);
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let p = [
                    prev[0] + (q[0] - prev[0]) * t,
                    prev[1] + (q[1] - prev[1]) * t,
                ];
                taken += sim.clear(p);
                if taken > (0.2 * r).powi(2) {
                    return Some(p);
                }
            }
            prev = q;
        }
    }
    None
}

/// A piece of a floor move, from where it begins.
type Bit = ([f64; 3], Move);

/// `m` from `from` in pieces no longer than `step`, each a line or an arc as
/// it is.
fn in_bits(from: [f64; 3], m: &Move, step: f64, bits: &mut Vec<Bit>) {
    let to = m.to();
    let n = |len: f64| ((len / step).ceil() as usize).max(1);
    match *m {
        Move::Arc {
            center, ccw, feed, ..
        } => {
            let rad = dist2([from[0], from[1]], center);
            let sweep = arc_sweep([from[0], from[1]], [to[0], to[1]], center, ccw);
            let a0 = (from[1] - center[1]).atan2(from[0] - center[0]);
            let n = n(rad * sweep.abs());
            let mut at = from;
            for k in 1..=n {
                let a = a0 + sweep * k as f64 / n as f64;
                let q = if k == n {
                    to
                } else {
                    [center[0] + rad * a.cos(), center[1] + rad * a.sin(), to[2]]
                };
                let bit = Move::Arc {
                    to: q,
                    center,
                    ccw,
                    feed,
                };
                bits.push((at, bit));
                at = q;
            }
        }
        Move::Line { feed, .. } => {
            let n = n(dist2([from[0], from[1]], [to[0], to[1]]));
            let mut at = from;
            for k in 1..=n {
                let s = k as f64 / n as f64;
                let q = if k == n {
                    to
                } else {
                    [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * s)
                };
                bits.push((at, Move::Line { to: q, feed }));
                at = q;
            }
        }
        Move::Rapid { .. } => {}
    }
}

/// The feeds and heights of the ways [`where_it_cuts`] makes.
#[derive(Clone, Copy)]
pub(super) struct Ways {
    pub lift: f64,
    pub over: f64,
    pub plunge: f64,
    pub retract: f64,
    pub clearance: f64,
}

/// `path`, planned for a 3D level as if nothing of it were cut yet, only
/// where it meets what `rest` leaves of the level: the same even rounds,
/// broken off over the floor that is gone. With less standing in its way no
/// cut takes more than it was planned to. None where that would come down on
/// what stands, or go over the engagement `allowed`.
pub(super) fn where_it_cuts(
    op: &PocketOp,
    tool: &Tool,
    stock: Option<[[f64; 2]; 2]>,
    room: Room,
    path: &Toolpath,
    ways: Ways,
    allowed: f64,
) -> Option<Toolpath> {
    let (r, z) = (tool.radius(), op.depths.bottom);
    let on = |v: f64| (v - z).abs() < 1e-6;
    let region = stock.and_then(|[lo, hi]| region_in_box(&op.region, lo, hi).ok());
    let region = region.as_ref().unwrap_or(&op.region);
    let mut work = Sim::new(Ground::new(region, room.rest), r, z, false)?;
    let mut hops = Hops::new(op, tool, stock, room);
    // The rounds: the way down to each and the pieces of its cut.
    let mut rounds: Vec<(Vec<Bit>, Vec<Bit>)> = Vec::new();
    let mut at = path.moves.first()?.to();
    let (mut down, mut cut): (Vec<Bit>, Vec<Bit>) = Default::default();
    for m in &path.moves[1..] {
        if on(at[2]) && on(m.to()[2]) && !matches!(m, Move::Rapid { .. }) {
            in_bits(at, m, r / 8.0, &mut cut);
        } else {
            if !cut.is_empty() {
                rounds.push((std::mem::take(&mut down), std::mem::take(&mut cut)));
            }
            if m.to()[2] < at[2] - 1e-9 && !matches!(m, Move::Rapid { .. }) {
                down.push((at, *m));
            } else {
                down.clear();
            }
        }
        at = m.to();
    }
    if !cut.is_empty() {
        rounds.push((down, cut));
    }
    let long = |bits: &[Bit]| bits.iter().map(|(a, m)| move_length(*a, m)).sum::<f64>();
    let xy = |p: [f64; 3]| [p[0], p[1]];
    // Less than this is a crumb, no cut to go to.
    let crumb = (REST_THIN * r).powi(2);
    let mut b = PathBuilder::new();
    for (down, bits) in &rounds {
        let before = work.removed;
        for (from, m) in down {
            work.feed(*from, m);
        }
        let dug = work.removed - before > crumb;
        // The stretches that take something, those close together in one.
        let took: Vec<f64> = bits.iter().map(|(_, m)| work.clear(xy(m.to()))).collect();
        let mut some: Vec<(usize, usize, f64)> = Vec::new();
        for (k, &t) in took.iter().enumerate().filter(|t| *t.1 > 0.0) {
            match some.last_mut() {
                Some(s) if long(&bits[s.1..k]) < GAP * r => (s.1, s.2) = (k + 1, s.2 + t),
                _ => some.push((k, k + 1, t)),
            }
        }
        some.retain(|s| s.2 > crumb);
        if dug && some.first().is_none_or(|s| s.0 > 0) {
            some.insert(0, (0, 1, 0.0));
        }
        let mut done = 0;
        for (first, last, _) in some {
            // From floor that is clear, and on until it is out again.
            let mut first = first;
            let whole = dug && first == 0;
            let stands = |hops: &Hops, p: [f64; 3]| {
                hops.sim.as_ref().is_none_or(|s| s.material_under(xy(p)))
            };
            let mut lead = 0.0;
            while !whole && first > done && (lead < 0.5 * r || stands(&hops, bits[first].0)) {
                first -= 1;
                lead += move_length(bits[first].0, &bits[first].1);
            }
            let s = bits[first].0;
            let mut last = last;
            let mut out = 0.0;
            while last < bits.len() && out < 0.25 * r {
                out += move_length(bits[last].0, &bits[last].1);
                last += 1;
            }
            let entry = if whole {
                down.first().map_or(s, |d| d.0)
            } else {
                s
            };
            if !whole && stands(&hops, s) {
                return None;
            }
            match b.at() {
                Some(p) if dist2(xy(p), xy(s)) < 1e-6 && on(p[2]) => {}
                Some(p) if !whole && dist2(xy(p), xy(s)) < 40.0 * r && hops.clear(xy(p), xy(s)) => {
                    b.line([p[0], p[1], z + ways.lift], ways.over);
                    b.line([s[0], s[1], z + ways.lift], ways.over);
                    b.line(s, ways.plunge);
                }
                p => {
                    if p.is_some() {
                        b.retract_to(xy(entry), ways.retract);
                    } else {
                        b.rapid([entry[0], entry[1], ways.clearance]);
                        b.rapid([entry[0], entry[1], ways.retract]);
                    }
                    if whole {
                        b.line(entry, ways.plunge);
                        for (_, m) in down {
                            b.go(m);
                        }
                    } else {
                        b.line(s, ways.plunge);
                    }
                }
            }
            if whole && let Some(sim) = &mut hops.sim {
                for (from, m) in down {
                    sim.feed(*from, m);
                }
            }
            for (from, m) in &bits[first..last] {
                b.go(m);
                if let Some(sim) = &mut hops.sim {
                    sim.feed(*from, m);
                }
            }
            done = last;
        }
    }
    let most = |s: &Sim| s.trace.iter().map(|t| t.1).fold(0.0, f64::max);
    let peak = hops.sim.as_ref().map_or(f64::INFINITY, most);
    if asked("MITCAD_ADAPTIVE_TIMES") {
        eprintln!("round {z:.2}: {peak:.1} deg at most of {allowed:.1}");
    }
    let mut made = b.finish();
    joined(&mut made.moves);
    (peak <= allowed && !made.moves.is_empty()).then_some(made)
}

/// The pieces [`in_bits`] made of a move in one again.
fn joined(moves: &mut Vec<Move>) {
    let mut out: Vec<Move> = Vec::with_capacity(moves.len());
    let mut starts: Vec<[f64; 3]> = Vec::new();
    for m in moves.drain(..) {
        let at = out.last().map(Move::to);
        let same = match (out.last(), &m, starts.last()) {
            (
                Some(Move::Arc {
                    center: c,
                    ccw: w,
                    feed: f,
                    to: q,
                }),
                Move::Arc {
                    center,
                    ccw,
                    feed,
                    to,
                },
                Some(s),
            ) => {
                let turned = arc_sweep([s[0], s[1]], [q[0], q[1]], *c, *w).abs()
                    + arc_sweep([q[0], q[1]], [to[0], to[1]], *c, *w).abs();
                c == center && w == ccw && f == feed && turned < 0.9 * TAU
            }
            (Some(Move::Line { to: q, feed: f }), Move::Line { to, feed }, Some(s)) => {
                let (d, e) = (
                    [0, 1, 2].map(|i| q[i] - s[i]),
                    [0, 1, 2].map(|i| to[i] - s[i]),
                );
                let (l, along) = (
                    e.iter().map(|v| v * v).sum::<f64>().sqrt(),
                    [0, 1, 2].iter().map(|&i| d[i] * e[i]).sum::<f64>(),
                );
                let k = along / (l * l).max(1e-12);
                let off = [0, 1, 2].iter().map(|&i| (d[i] - k * e[i]).powi(2));
                f == feed && (0.0..=1.0).contains(&k) && off.sum::<f64>().sqrt() < 1e-6
            }
            _ => false,
        };
        if same {
            out.pop();
        } else {
            starts.push(at.unwrap_or_else(|| m.to()));
        }
        out.push(m);
    }
    *moves = out;
}

/// Cuts of a round no farther apart than this many radii stay one, the tool
/// going on over the floor between them.
const GAP: f64 = 4.0;

/// The engagement an adaptive clearing may reach: its load and the little
/// more its walk may take.
pub(super) fn most_engaged(a: &Adaptive, r: f64) -> f64 {
    engagement_of_depth(walk::allowance() * a.radial_depth(r), r)
}

/// Whether the straight way from `a` to `b` on the floor of a 3D level is
/// clear of what `rest` left of `region`, and in the tool's room `inside`.
pub(super) struct Hops {
    sim: Option<Sim>,
    inside: Area,
}

impl Hops {
    /// Over what stands on the level's floor before it is cut.
    pub(super) fn new(
        op: &PocketOp,
        tool: &Tool,
        stock: Option<[[f64; 2]; 2]>,
        room: Room,
    ) -> Hops {
        let region = stock.and_then(|[lo, hi]| region_in_box(&op.region, lo, hi).ok());
        let ground = Ground::new(region.as_ref().unwrap_or(&op.region), room.rest).whole();
        let inside = shape_offset(&region_shape(room.region), (room.clear - 2e-3).max(0.0));
        Hops {
            sim: Sim::new(ground, tool.radius(), op.depths.bottom, false),
            inside: Area::of_shape(&inside),
        }
    }

    pub(super) fn clear(&self, a: [f64; 2], b: [f64; 2]) -> bool {
        let Some(sim) = &self.sim else { return false };
        let way = Path::polyline(&[a, b]).samples(0.1 * sim.radius);
        way.iter().all(|&p| self.inside.contains(p)) && sim.touches_none(&way)
    }

    /// `path` was cut.
    pub(super) fn cut(&mut self, path: &Path) {
        if let Some(sim) = &mut self.sim {
            for p in path.samples(sim.radius / 32.0) {
                sim.clear(p);
            }
        }
    }
}

/// How far past the stock's box `stock` the tool's center needs room for a
/// 3D level cleared from outside the stock ([`level_from_outside`]): a tool
/// of `radius`, the stock maybe `offset` larger than its box.
pub(super) fn room_outside(a: &Adaptive, radius: f64, stock: [[f64; 2]; 2], offset: f64) -> f64 {
    let [lo, hi] = stock;
    let base = radius + super::pocket_outside::OUTSIDE + offset;
    let span = ((hi[0] - lo[0] + 2.0 * base) * (hi[1] - lo[1] + 2.0 * base)).max(1e-6);
    // As in `outside_in`: four grid steps more, for the fronts to have
    // nodes in the air to grow from.
    let h = (a.radial_depth(radius) / 4.0)
        .max((span / SOFT_NODES).sqrt())
        .max(1e-3);
    base + 4.0 * h
}

/// One level of a 3D roughing cleared from outside the stock in: `room`
/// is exactly where the tool's center may go (never made again from the
/// material, which would close it round islands and corners narrower than
/// the tool), reaching out past the box `stock`; `material` what the tool
/// reaches from there. None where the material falls apart in the box, or
/// `room` does not reach out into the air.
pub(super) fn level_from_outside(
    op: &PocketOp,
    tool: &Tool,
    a: &Adaptive,
    stock: [[f64; 2]; 2],
    offset: f64,
    room: Room,
) -> Option<Result<Toolpath, CamError>> {
    let [lo, hi] = [
        [stock[0][0] - offset, stock[0][1] - offset],
        [stock[1][0] + offset, stock[1][1] + offset],
    ];
    let out = tool.radius() + 0.5 * super::pocket_outside::OUTSIDE;
    let open = room.region.outer.vertices.iter().any(|v| {
        let p = v.pos();
        p[0] < lo[0] - out || p[0] > hi[0] + out || p[1] < lo[1] - out || p[1] > hi[1] + out
    });
    if !open {
        return None;
    }
    let mut inner = op.clone();
    inner.region = region_in_box(&op.region, stock[0], stock[1]).ok()?;
    // Down in the air outside the stock (see `outside_in`).
    inner.entry = Entry::Plunge;
    let air = Air {
        clear: [lo, hi],
        offset,
    };
    Some(adaptive_in(&inner, tool, a, room, Some(air)))
}

/// Where no plan keeps to the load.
const OVERLOADED: &str = "The pocket cannot be cleared within the maximum engagement; allow more engagement or clear it with offset loops.";

/// The toolpath of a pocket cleared adaptively in `room`, from outside
/// the stock's box `air` when given.
fn adaptive_in(
    op: &PocketOp,
    tool: &Tool,
    a: &Adaptive,
    room: Room,
    air: Option<Air>,
) -> Result<Toolpath, CamError> {
    let Some(left) = room.left else {
        return adaptive_at(op, tool, a, room, air);
    };
    with_radius(a, tool.diameter, left, |a, told| {
        let mut op = op.clone();
        op.adaptive = Some(*a);
        let room = Room {
            left: Some(told),
            ..room
        };
        adaptive_at(&op, tool, a, room, air)
    })
}

/// The toolpath `make` gives, which tells what it leaves. Where a wide
/// Minimum Cutting Radius keeps the tool from holding its load, half that
/// radius is taken, twice at most, and told: one tight spot does not refuse
/// a whole part.
fn with_radius(
    a: &Adaptive,
    diameter: f64,
    left: &Left,
    make: impl Fn(&Adaptive, &Left) -> Result<Toolpath, CamError>,
) -> Result<Toolpath, CamError> {
    let told = Left::default();
    let made = make(a, &told);
    let overloaded =
        |made: &Result<Toolpath, CamError>| matches!(made, Err(e) if e.message == OVERLOADED);
    let mut smaller = *a;
    for _ in 0..2 {
        if !overloaded(&made) || smaller.min_cutting_radius <= 0.05 * diameter {
            break;
        }
        smaller.min_cutting_radius *= 0.5;
        let told = Left::default();
        let made = make(&smaller, &told);
        if made.is_ok() {
            told.add_radius(smaller.min_cutting_radius);
            left.add_all(&told);
            return made;
        }
    }
    left.add_all(&told);
    made
}

/// [`adaptive_in`] at the Minimum Cutting Radius given.
fn adaptive_at(
    op: &PocketOp,
    tool: &Tool,
    a: &Adaptive,
    room: Room,
    air: Option<Air>,
) -> Result<Toolpath, CamError> {
    let _maps = KeepMaps::new();
    check_mill(tool, &op.cutting, &op.depths)?;
    op.heights.validate(op.depths.top)?;
    op.entry.validate()?;
    a.validate()?;
    op.region.validate().map_err(CamError::new)?;
    room.region.validate().map_err(CamError::new)?;
    if !(op.stock_to_leave.is_finite() && op.stock_to_leave >= 0.0) {
        return Err(CamError::new("The stock to leave must be zero or more."));
    }
    // Minimum Ramp Diameter: the helix asked for no smaller than it.
    if let (Entry::Helix { radius, .. }, Some(min)) = (op.entry, a.min_ramp_diameter)
        && 2.0 * radius < min - 1e-9
    {
        return Err(CamError::new(
            "The helix is smaller than the Minimum Ramp Diameter: set a larger Helical Ramp Diameter.",
        ));
    }
    let levels = op.depths.levels()?;
    let r = tool.radius();
    let ground = Ground::new(&op.region, room.rest);
    let wall = room.clear;
    // As `pocket_fits`, on the room's outlines indexed.
    let index = RegionIndex::of(room.region);
    let fits =
        |c: [f64; 2], radius: f64| index.inside(c) && index.at_least(c, wall + radius - 1e-6);
    let space = EntrySpace {
        helix_fits: &fits,
        min_ramp: r,
        max_helix_step: a.max_ramp_stepdown,
    };
    let cuts = Cuts {
        heights: op.heights,
        cutting: op.cutting,
        entry: op.entry,
        space: &space,
        ramp_clearance: a.ramp_clearance,
        radius: r,
        lift: a.lift_height,
    };
    let floor = Floor {
        cuts: &cuts,
        top: op.depths.top,
        z: levels[0],
        limit: a.max_engagement - 0.01,
        air,
        both_ways: a.both_ways,
        lifts: a.lift_height > 0.0,
        // Both Ways (cutting the fronts back from their ends) is the
        // rings' (not walked yet; walked with the wave experiment).
        walk: walk::enabled() && (!a.both_ways || walk::wave() > 0.0),
        smooth: a.transition_type == TransitionType::Smooth,
        wave: false,
        ease: &[],
        rest: room.rest.is_some(),
        line: None,
    };
    // One plan, chosen by the pocket's size and never by which is the
    // quicker: by the fronts' rings in a closed pocket little wider than the
    // tool ([`little_wider`]), where the walk wanders; by the walk in any
    // other. The next one only where the one before cannot keep to the
    // limit, as the walk in a slot barely wider than the tool.
    // (walked, along the wave): with the wave experiment on, the wave's
    // walk first (and the only walk for Both Ways).
    let mut ways: Vec<(bool, bool)> = Vec::new();
    if floor.walk && !a.both_ways {
        ways.push((true, false));
    }
    if air.is_none() && room.rest.is_none() && little_wider(op, tool) {
        ways.insert(0, (false, false));
    } else {
        ways.push((false, false));
    }
    if floor.walk && walk::wave() > 0.0 {
        ways.insert(0, (true, true));
    }
    // Dev knob `MITCAD_ADAPTIVE_ONLYWAVE`: only the wave's (or live)
    // plan, for traces and pictures of it alone.
    if ways.first() == Some(&(true, true)) && setting("MITCAD_ADAPTIVE_ONLYWAVE").is_ok() {
        ways.truncate(1);
    }
    let plan_way = |walking: bool, waving: bool| -> Result<Option<Toolpath>, CamError> {
        let floor = Floor {
            walk: walking,
            wave: waving,
            ..floor
        };
        // Dev knob `MITCAD_ADAPTIVE_LIVEE` (links): the live plan's first
        // try at this share of the load (its passes keep to their depth, so
        // less room may do); 0.9 as the others by default.
        let first = if waving && walk::live() {
            setting("MITCAD_ADAPTIVE_LIVEE")
                .ok()
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v > 0.0 && *v <= 1.0)
                .unwrap_or(FIRST_TRY)
        } else {
            FIRST_TRY
        };
        let mut e = a.radial_depth(r) * first;
        let mut ease: Vec<([f64; 2], f64)> = Vec::new();
        let mut eased = 0;
        let mut before = f64::INFINITY;
        // Dev knob `MITCAD_ADAPTIVE_SPECTRY` (on; "0" off): a walked plan's
        // next smaller try (0.95, the usual one after a near miss) planned on
        // a second thread beside each try, used if it is the one wanted (the
        // same plan, sooner).
        // ("2": the 0.7 try, after a larger miss, on a third thread too.)
        let spec_try = floor.walk
            && ease_spots() == 0
            && setting("MITCAD_ADAPTIVE_SPECTRY").map_or(true, |v| v != "0");
        let spec_far = spec_try && setting("MITCAD_ADAPTIVE_SPECTRY").is_ok_and(|v| v == "2");
        #[allow(clippy::type_complexity)]
        let mut pre: Vec<(f64, Result<(Vec<Run>, bool), CamError>)> = Vec::new();
        // Up to 8 tries, each a smaller step: from a large engagement 4 did
        // not get small enough for a slot barely wider than the tool.
        // (A 3D level: the try least over the load, taken where none is
        // within it and it is only a little.)
        let nearly = std::cell::RefCell::new(None::<(f64, Vec<Run>, Toolpath)>);
        'tries: for attempt in 0..TRIES {
            crate::stop::check()?;
            let floor = Floor {
                ease: &ease,
                ..floor
            };
            // Where this try goes over, a little (`MITCAD_ADAPTIVE_EASE`).
            let spots = std::cell::RefCell::new(Vec::<[f64; 2]>::new());
            // From the middle of the deepest nodes; where they are a line in
            // a part, from its end too, the quicker kept (in a slot from the
            // middle the fronts go both ways and the tool crosses the slot
            // between their ends at every ring; in a rectangle the middle is
            // the quicker). Each within the engagement.
            let over = std::cell::Cell::new(f64::INFINITY);
            // The walk may take up to `walk::ALLOWANCE` more than the limit's
            // depth: the engagement of that depth.
            let allowed = if floor.walk {
                engagement_of_depth(walk::allowance() * a.radial_depth(r), r)
            } else {
                a.max_engagement
            };
            // (A 3D level, one of many: a hair over is no reason to make it
            // again.)
            let allowed = allowed + if room.left.is_some() { 0.3 } else { 0.0 };
            let within = |runs: Vec<Run>| {
                let path = emit(&runs, &levels, op.depths.top, &cuts);
                // Dev knob `MITCAD_ADAPTIVE_TRACEENG`: where a try's
                // engagement goes over the limit (each spot once per radius).
                if asked("MITCAD_ADAPTIVE_TRACEENG")
                    && let Some(t) = trace_on(&path, ground, r, levels[0])
                {
                    let mut spots: Vec<([f64; 2], f64, usize)> = Vec::new();
                    for &(p, v, i) in &t {
                        if v <= allowed {
                            continue;
                        }
                        match spots.iter_mut().find(|s| dist2(s.0, p) < r) {
                            Some(s) if v > s.1 => *s = (p, v, i),
                            Some(_) => {}
                            None => spots.push((p, v, i)),
                        }
                    }
                    eprintln!(
                        "try e {e:.3}: limit {allowed:.1}, {} spots over",
                        spots.len()
                    );
                    for (p, v, i) in spots {
                        eprintln!("  over {v:.1} at {:.2?} move {i}", p);
                    }
                }
                // Dev knob `MITCAD_ADAPTIVE_KEEPOVER` (pictures only): keep a try
                // that goes over the limit.
                let keep_over = asked("MITCAD_ADAPTIVE_KEEPOVER");
                match engagement_on(&path, ground, r, levels[0]) {
                    Some(max) if max > allowed && !keep_over => {
                        over.set(over.get().min(max));
                        if ease_spots() > 0
                            && max <= allowed + near_miss()
                            && let Some(t) = trace_on(&path, ground, r, levels[0])
                        {
                            let mut spots = spots.borrow_mut();
                            for (p, v, _) in t {
                                if v > allowed && spots.iter().all(|&s| dist2(s, p) > 0.5 * r) {
                                    spots.push(p);
                                }
                            }
                        }
                        let mut nearly = nearly.borrow_mut();
                        if room.left.is_some() && nearly.as_ref().is_none_or(|n| max < n.0) {
                            *nearly = Some((max, runs, path));
                        }
                        None
                    }
                    _ => Some((runs, path)),
                }
            };
            let times = asked("MITCAD_ADAPTIVE_TIMES");
            let t0 = std::time::Instant::now();
            let ready = pre.iter().position(|(pe, _)| *pe == e);
            let mut from_end = None;
            let planned = match ready {
                Some(k) => {
                    let res = pre.swap_remove(k).1;
                    pre.retain(|(pe, _)| *pe < e);
                    res
                }
                None if spec_try => std::thread::scope(|sc| {
                    pre.clear();
                    let floor = &floor;
                    let nexts: Vec<f64> = if spec_far && near_miss() > 2.0 {
                        vec![e * 0.95, e * 0.95 * 0.95]
                    } else if spec_far {
                        vec![e * 0.95, e * 0.7]
                    } else {
                        vec![e * 0.95]
                    };
                    let hs: Vec<_> = nexts
                        .iter()
                        .map(|&next| {
                            (
                                next,
                                sc.spawn(carried(move || {
                                    plan_pocket(op, tool, room, next, floor, Start::Middle)
                                })),
                            )
                        })
                        .collect();
                    let res = plan_pocket(op, tool, room, e, floor, Start::Middle);
                    for (next, h) in hs {
                        if let Ok(r2) = h.join() {
                            pre.push((next, r2));
                        }
                    }
                    res
                }),
                None => std::thread::scope(|sc| {
                    let (told, tell) = std::sync::mpsc::channel();
                    let floor = &floor;
                    let other = sc.spawn(carried(move || {
                        tell.recv()
                            .ok()
                            .map(|()| plan_pocket(op, tool, room, e, floor, Start::End))
                    }));
                    let first = plan_pocket(
                        op,
                        tool,
                        room,
                        e,
                        &Floor {
                            line: Some(&told),
                            ..*floor
                        },
                        Start::Middle,
                    );
                    drop(told);
                    from_end = other
                        .join()
                        .unwrap_or_else(|e| std::panic::resume_unwind(e));
                    first
                }),
            };
            let (runs, line) = planned?;
            let t1 = std::time::Instant::now();
            let mut best = within(runs);
            if times {
                eprintln!(
                    "plan times (walking {walking} waving {waving} e {e:.3}): plan {:.1}s, measure {:.1}s, line {line}, over {:.1} of {allowed:.1}",
                    (t1 - t0).as_secs_f64(),
                    t1.elapsed().as_secs_f64(),
                    over.get()
                );
            }
            if line {
                let t2 = std::time::Instant::now();
                let (runs, _) = match from_end {
                    Some(made) => made,
                    None => plan_pocket(op, tool, room, e, &floor, Start::End),
                }?;
                if times {
                    eprintln!(
                        "plan times: from the end {:.1}s",
                        t2.elapsed().as_secs_f64()
                    );
                }
                if let Some((runs, path)) = within(runs) {
                    let quicker = best
                        .as_ref()
                        .is_none_or(|(_, b)| plan_time(&path, a) < plan_time(b, a));
                    if quicker {
                        best = Some((runs, path));
                    }
                }
            }
            if best.is_none()
                && attempt + 1 == TRIES
                && let (Some(left), Some((max, runs, path))) = (room.left, nearly.take())
            {
                let share = depth_of_engagement(max, r) / a.radial_depth(r) - 1.0;
                if share <= Left::MOST_OVER {
                    left.add_over(share);
                    best = Some((runs, path));
                }
            }
            match best {
                // The walk measures each step: a path just over the limit
                // needs only a little less.
                // (`MITCAD_ADAPTIVE_EASE`: first less only where it was over; on
                // a 3D level, of many, only while that helps.)
                None if floor.walk
                    && over.get() <= allowed + near_miss()
                    && eased < ease_spots()
                    && (room.left.is_none() || over.get() < before - 0.2)
                    && !spots.borrow().is_empty() =>
                {
                    eased += 1;
                    before = over.get();
                    let spots = spots.into_inner();
                    for p in spots {
                        match ease.iter_mut().find(|q| dist2(q.0, p) < r) {
                            Some(q) => q.1 *= 0.93,
                            None => ease.push((p, 0.93)),
                        }
                    }
                }
                None if floor.walk && over.get() <= allowed + near_miss() => e *= 0.95,
                None => e *= 0.7,
                Some((runs, path)) => {
                    // Of the cuts left out in any try, those where this plan
                    // leaves a place for a smaller tool (one that cuts
                    // nothing too).
                    if let Some(left) = room.left {
                        let tight = left.take_tight();
                        if !tight.is_empty()
                            && let Some(mut cut) = Sim::new(ground, r, levels[0], false)
                        {
                            cut.feed_all(None, &path.moves);
                            let gone: Vec<bool> = cut.mat.iter().map(|m| !m).collect();
                            let inside = walk::distance_to(&gone, cut.nx, cut.ny, cut.hm);
                            for p in tight {
                                if place_under(&cut, &inside, [p[0], p[1]]) {
                                    left.add_tight(p);
                                }
                            }
                        }
                    }
                    if runs.is_empty() {
                        return Ok(Some(Toolpath::default()));
                    }
                    // From outside the stock the tool never comes down onto
                    // it (each level's ways down are the first's).
                    // Nor, after other operations, onto what they left but
                    // by the operation's own entry.
                    let rest = room.rest.is_some();
                    let entries = if air.is_some() {
                        Vec::new()
                    } else {
                        own_entries(&runs)
                    };
                    if (air.is_some() || rest)
                        && let Some(p) = down_but_entries(&path, ground, r, levels[0], &entries)
                    {
                        if walking {
                            break 'tries;
                        }
                        return Err(CamError::new(if rest {
                            DOWN_ONTO_REST
                        } else {
                            DOWN_ONTO_STOCK
                        })
                        .placed_at([p[0], p[1], levels[0]]));
                    }
                    // No-Engagement Feedrate and Lift Height on the
                    // ways that cut nothing.
                    if a.no_engagement_feed.is_some() || a.lift_height > 0.0 {
                        let quiet =
                            quiet_links(&runs, levels[0], op.depths.top, &cuts, ground.whole(), r);
                        // (Both Ways: no front cut back has a way to it that
                        // cuts nothing, `plan_pocket`'s replay saw to it.)
                        debug_assert!(
                            !(floor.lifts
                                && runs.iter().zip(&quiet).any(|(run, &q)| run.back && q))
                        );
                        let fast = a.no_engagement_feed.unwrap_or(cuts.cutting.feed);
                        let spans = match split_lift() {
                            Some(min) if a.lift_height > 0.0 => lift_spans(
                                &runs,
                                levels[0],
                                op.depths.top,
                                &cuts,
                                ground.whole(),
                                r,
                                &quiet,
                                min,
                            ),
                            _ => vec![Vec::new(); runs.len()],
                        };
                        return Ok(Some(emit_with(
                            &runs,
                            &levels,
                            op.depths.top,
                            &cuts,
                            &|i| {
                                if quiet[i] {
                                    (fast, a.lift_height, Vec::new())
                                } else if !spans[i].is_empty() {
                                    (fast, a.lift_height, spans[i].clone())
                                } else {
                                    (cuts.cutting.feed, 0.0, Vec::new())
                                }
                            },
                        )));
                    } else {
                        return Ok(Some(path));
                    }
                }
            }
        }
        Ok(None)
    };
    let mut made = None;
    for (walking, waving) in ways {
        made = plan_way(walking, waving)?;
        if made.is_some() {
            break;
        }
    }
    made.map(|p| match air {
        Some(air) => {
            let fits = |q: [f64; 2]| pocket_fits(room.region, wall, q, 0.0);
            down_beside_the_stock(p, air, r, op.depths.top, op.cutting.feed, &fits)
        }
        None => p,
    })
    .ok_or_else(|| CamError::new(OVERLOADED))
}

/// A closed outline round the rectangle `[ax, bx] x [ay, by]` at
/// `radius`, counter-clockwise, its corners quarter circles about the
/// rectangle's corners (a stadium or a circle where it has no width).
fn rounded_rectangle(ax: f64, bx: f64, ay: f64, by: f64, radius: f64) -> Contour {
    let t = (PI / 8.0).tan();
    let corners = [
        Vertex::new(ax, ay - radius, 0.0),
        Vertex::new(bx, ay - radius, t),
        Vertex::new(bx + radius, ay, 0.0),
        Vertex::new(bx + radius, by, t),
        Vertex::new(bx, by + radius, 0.0),
        Vertex::new(ax, by + radius, t),
        Vertex::new(ax - radius, by, 0.0),
        Vertex::new(ax - radius, ay, t),
    ];
    // A side of no length is left out.
    let vertices = (0..8)
        .filter(|&i| {
            let (v, next) = (corners[i], corners[(i + 1) % 8]);
            v.bulge != 0.0 || (v.x - next.x).hypot(v.y - next.y) > 1e-9
        })
        .map(|i| corners[i])
        .collect();
    Contour::closed(vertices)
}

/// The facing loops from the outside in, each `step` deeper into the
/// rectangle, oriented for the direction.
fn face_loops(min: [f64; 2], max: [f64; 2], r: f64, step: f64, climb: bool) -> Vec<Contour> {
    let half = (max[0] - min[0]).min(max[1] - min[1]) / 2.0;
    let mid = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
    let mut out = Vec::new();
    for k in 0..1_000_000 {
        let a = k as f64 * step;
        if k > 0 && a >= half - 1e-9 {
            break;
        }
        let l = rounded_rectangle(
            (min[0] + a).min(mid[0]),
            (max[0] - a).max(mid[0]),
            (min[1] + a).min(mid[1]),
            (max[1] - a).max(mid[1]),
            r - step,
        );
        // Climb milling with the material inside: clockwise.
        out.push(if climb { l.reversed() } else { l });
    }
    out
}

/// The toolpath of a facing cleared adaptively: loops round the stock
/// from the outside in, coming down outside it.
pub fn adaptive_face(op: &FaceOp, tool: &Tool, a: &Adaptive) -> Result<Toolpath, CamError> {
    check_mill(tool, &op.cutting, &op.depths)?;
    op.heights.validate(op.depths.top)?;
    a.validate()?;
    let levels = op.depths.levels()?;
    let min = [op.min[0].min(op.max[0]), op.min[1].min(op.max[1])];
    let max = [op.min[0].max(op.max[0]), op.min[1].max(op.max[1])];
    if max[0] - min[0] <= 0.0 || max[1] - min[1] <= 0.0 {
        return Err(CamError::new("The area to face is empty."));
    }
    let r = tool.radius();
    let material = Region::new(Contour::rectangle(min, max), vec![]);
    let climb = op.direction == Direction::Climb;
    let mut step = (a.radial_depth(r) * 0.9).min(r * 0.9);
    for _ in 0..4 {
        let loops = face_loops(min, max, r, step, climb);
        let first = loops[0].started_near([min[0] - 2.0 * r - 1.0, (min[1] + max[1]) / 2.0]);
        let s0 = first.vertices[0].pos();
        // Down beside the stock, clear of it, then in slantwise along the
        // first loop's way, the cut deepening over a diameter.
        let t = Path::of(&first).tangent_at(0.0);
        let outside = [
            s0[0] - 2.0 * r * t[0] - (step + 1.0),
            s0[1] - 2.0 * r * t[1],
        ];
        let mut b = PathBuilder::new();
        for &z in &levels {
            b.retract_to(outside, op.heights.clearance);
            b.rapid([outside[0], outside[1], op.heights.approach()]);
            b.line([outside[0], outside[1], z], op.cutting.plunge_feed);
            let mut cur = s0;
            for (k, l) in loops.iter().enumerate() {
                let c = if k == 0 {
                    first.clone()
                } else {
                    // The next loop a diameter along from where it is
                    // nearest: the way there runs slantwise.
                    let near = l.started_near(cur);
                    let lp = Path::of(&near);
                    let ahead = lp
                        .point_at((2.0 * r).min(lp.length() / 2.0))
                        .unwrap_or(near.vertices[0].pos());
                    near.started_near(ahead)
                };
                let start = c.vertices[0].pos();
                b.line([start[0], start[1], z], op.cutting.feed);
                Path::of(&c).cut(&mut b, z, z, op.cutting.feed);
                cur = start;
            }
            b.rapid([cur[0], cur[1], op.heights.clearance]);
        }
        let path = b.finish();
        match engagement(&path, &material, r, levels[0]) {
            Some(m) if m > a.max_engagement => step *= 0.7,
            _ => return Ok(path),
        }
    }
    Err(CamError::new(
        "The face cannot be cleared within the maximum engagement; allow more engagement.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::pocket::pocket_fits;
    use crate::ops::pocket::tests::{Visited, assert_cleared, assert_no_gouge, floor_points};
    use crate::ops::{Depths, Direction, pocket};

    /// How much of `region` is left uncut after `cuts` (mm²).
    fn left_after_cuts(region: &Region, cuts: &[EarlierCut], z: f64) -> f64 {
        let rest = Rest::at(cuts, z, 0.0);
        let sim = Sim::new(Ground::new(region, Some(&rest)).whole(), 3.0, z, false).unwrap();
        sim.mat.iter().filter(|m| **m).count() as f64 * sim.hm * sim.hm
    }

    #[test]
    fn a_wide_bite_shorter_than_a_radius_counts() {
        // A 6 mm tool comes to a lump 1 mm long as wide as itself, with air
        // before and behind it.
        let lump = Region::new(Contour::rectangle([10.0, 0.0], [11.0, 6.0]), vec![]);
        let most = |brief: f64| {
            let mut sim = Sim::new(&lump, 3.0, -1.0, false).unwrap();
            sim.most_brief = brief;
            let m = Move::Line {
                to: [30.0, 3.0, -1.0],
                feed: 1000.0,
            };
            sim.feed([-10.0, 3.0, -1.0], &m);
            sim.peak
        };
        // At most 6 mm2 in a radius of way, `acos(1 - 2/3)` = 70 degrees; over
        // its worst 0.75 mm it is about 3.6 mm wide, 100 degrees.
        assert!(most(0.0) < 75.0, "{}", most(0.0));
        assert!(most(1.0) > 90.0, "{}", most(1.0));
        // Half as much again is let pass there.
        assert!(
            most(1.5) < most(1.0) && most(1.5) > most(0.0),
            "{}",
            most(1.5)
        );
    }

    /// A level planned as if whole, its middle gone already: the same cuts
    /// where something stands, all of it cut, down only where the floor is
    /// clear, and the middle left out.
    #[test]
    fn a_whole_levels_rounds_are_cut_only_where_something_stands() {
        let o = pocket_op(
            Region::new(Contour::rectangle([0.0, 0.0], [90.0, 50.0]), vec![]),
            80.0,
        );
        let z = o.depths.bottom;
        let mut gone = o.clone();
        gone.region = Region::new(Contour::rectangle([30.0, 0.0], [60.0, 50.0]), vec![]);
        let tool = Tool::flat_end_mill(1, 10.0);
        let first = super::super::pocket(&gone, &tool).unwrap();
        let whole = super::super::pocket(&o, &tool).unwrap();
        let before = [EarlierCut {
            tool: &tool,
            path: &first,
        }];
        let rest = Rest::at(&before, z, 0.0);
        let room = Room {
            rest: Some(&rest),
            ..Room::of(&o, &tool)
        };
        let ways = Ways {
            lift: 1.5,
            over: 3000.0,
            plunge: 300.0,
            retract: 5.0,
            clearance: 15.0,
        };
        let path = where_it_cuts(&o, &tool, None, room, &whole, ways, 180.0).unwrap();
        let both = [
            before[0],
            EarlierCut {
                tool: &tool,
                path: &path,
            },
        ];
        let alone = [EarlierCut {
            tool: &tool,
            path: &whole,
        }];
        let (left, usual) = (
            left_after_cuts(&o.region, &both, z),
            left_after_cuts(&o.region, &alone, z),
        );
        assert!(left < usual + 2.0, "{left} left, {usual} by the whole");
        assert_eq!(
            down_onto_material(&path, Ground::new(&o.region, Some(&rest)), 5.0, z),
            None
        );
        let cut = |path: &Toolpath| {
            let ends: Vec<[f64; 3]> = path.moves.iter().map(Move::to).collect();
            let low = |p: [f64; 3]| (p[2] - z).abs() < 1e-6;
            ends.windows(2)
                .zip(&path.moves[1..])
                .filter(|(w, _)| low(w[0]) && low(w[1]))
                .map(|(w, m)| move_length(w[0], m))
                .sum::<f64>()
        };
        let (part, all) = (cut(&path), cut(&whole));
        assert!(part < 0.8 * all, "{part:.0} of {all:.0} mm");
        assert!(part > 0.4 * all, "{part:.0} of {all:.0} mm");
    }

    #[test]
    fn a_smaller_tool_clears_what_a_bigger_one_left_and_no_more() {
        // A 40 x 30 pocket with a slot 9 mm wide out of its side: a 12 mm
        // tool cannot go into the slot nor into the corners.
        let outline = [
            [0.0, 0.0],
            [40.0, 0.0],
            [40.0, 10.0],
            [70.0, 10.0],
            [70.0, 19.0],
            [40.0, 19.0],
            [40.0, 30.0],
            [0.0, 30.0],
        ];
        let o = pocket_op(Region::new(Contour::polygon(&outline), vec![]), 80.0);
        let z = o.depths.bottom;
        let (big, small) = (Tool::flat_end_mill(1, 12.0), Tool::flat_end_mill(2, 6.0));
        let first = super::super::pocket(&o, &big).unwrap();
        let before = [EarlierCut {
            tool: &big,
            path: &first,
        }];
        let second = pocket_after(&o, &small, &before).unwrap();
        // Within the load, measured on what the bigger tool left.
        let most = engagement_after(&second, &before, &o.region, 3.0, z).unwrap();
        assert!(most > 10.0 && most <= 80.0 + 1.0, "{most}");
        // All but what a round tool leaves in the pocket's eight corners.
        let both = [
            before[0],
            EarlierCut {
                tool: &small,
                path: &second,
            },
        ];
        let (was, left) = (
            left_after_cuts(&o.region, &before, z),
            left_after_cuts(&o.region, &both, z),
        );
        assert!(was > 250.0 && left < 15.0, "{was} -> {left}");
        // Quicker than the whole pocket with the small tool, and down only
        // where the floor is cut.
        let whole = super::super::pocket(&o, &small).unwrap();
        assert!(second.duration(5000.0) < 0.6 * whole.duration(5000.0));
        let rest = Rest::at(&before, o.depths.levels().unwrap()[0], 0.0);
        let ground = Ground::new(&o.region, Some(&rest));
        assert_eq!(
            down_onto_material(&second, ground, 3.0, o.depths.levels().unwrap()[0]),
            None
        );
        // After itself nothing is left to do.
        let again = pocket_after(&o, &small, &both).unwrap();
        assert!(again.moves.is_empty(), "{} moves", again.moves.len());
    }

    /// An open pocket with a slot out of its back too narrow for the bigger
    /// tool, both ways and one way, straight and smooth: the smaller tool
    /// takes the slot within the load, down outside the stock or on floor
    /// cut before, by both routes in from the open side.
    #[test]
    fn a_smaller_tool_clears_an_open_pockets_slot_after_a_bigger_one() {
        const STOCK: [[f64; 2]; 2] = [[0.0, 0.0], [60.0, 50.0]];
        let (big, small) = (Tool::flat_end_mill(1, 12.0), Tool::flat_end_mill(2, 6.0));
        // Open on the stock's edge at Y0, the slot 9 mm wide up to Y44; run
        // out past the stock for Stock Contours.
        let outline = |y0: f64| {
            Region::new(
                Contour::polygon(&[
                    [10.0, y0],
                    [50.0, y0],
                    [50.0, 24.0],
                    [34.5, 24.0],
                    [34.5, 44.0],
                    [25.5, 44.0],
                    [25.5, 24.0],
                    [10.0, 24.0],
                ]),
                vec![],
            )
        };
        let inside = outline(0.0);
        for (both_ways, transition_type) in [
            (false, TransitionType::StraightLine),
            (false, TransitionType::Smooth),
            (true, TransitionType::Smooth),
        ] {
            let case = format!("both ways {both_ways}, {transition_type:?}");
            let mut o = pocket_op(outline(-30.0), 80.0);
            o.entry = Entry::Plunge;
            o.finish.stock_contours = Some(STOCK);
            let a = o.adaptive.as_mut().unwrap();
            a.both_ways = both_ways;
            a.transition_type = transition_type;
            a.lift_height = 0.5;
            let first = super::super::pocket(&o, &big).unwrap();
            let before = [EarlierCut {
                tool: &big,
                path: &first,
            }];
            let was = left_after_cuts(&inside, &before, -4.0);
            assert!(was > 150.0, "{case}: {was}");
            let said = left_for_smaller_tool(&o, &first, &big).expect("the slot is said");
            assert!(said.message.contains("tick Rest Machining"), "{said:?}");
            // Its place is where the largest is, on the floor; the person's
            // words have no coordinates (mitcad#6644).
            assert!(inside.outer.contains([said.at[0], said.at[1]]), "{said:?}");
            assert!((said.at[2] + 4.0).abs() < 1e-9, "{said:?}");
            assert!(!said.message.contains(" at X"), "{said:?}");
            assert!(said.detail.contains(" mm wide at X"), "{said:?}");
            let mut edge = o.clone();
            edge.region = outline(-30.0);
            for (route, second) in [
                ("run out", pocket_after(&o, &small, &before).unwrap()),
                (
                    "open side",
                    open_sides_after(&edge, &small, &before)
                        .unwrap()
                        .expect("open to the air"),
                ),
            ] {
                let case = format!("{case}, {route}");
                let most = engagement_after(&second, &before, &inside, 3.0, -4.0).unwrap();
                assert!(most > 10.0 && most <= 80.0 + 1.0, "{case}: {most}");
                let both = [
                    before[0],
                    EarlierCut {
                        tool: &small,
                        path: &second,
                    },
                ];
                let left = left_after_cuts(&inside, &both, -4.0);
                assert!(left < 12.0, "{case}: {was} -> {left}");
                let rest = Rest::at(&before, -4.0, 0.0);
                let ground = Ground::new(&inside, Some(&rest));
                assert_eq!(
                    down_onto_material(&second, ground, 3.0, -4.0),
                    None,
                    "{case}"
                );
                assert_eq!(left_after(&o, &second, &small, &before), None, "{case}");
                // Nothing said of the air outside the stock.
                let whole = super::super::pocket(&o, &small).unwrap();
                assert_eq!(left_for_smaller_tool(&o, &whole, &small), None, "{case}");
                assert_no_gouge(&o.region, 3.0, &second, 0.0);
            }
        }
    }

    /// An area nothing reached before is entered as the operation says (a
    /// plunge was refused as a way down onto what was left); any other way
    /// down onto material still counts.
    #[test]
    fn an_area_no_operation_reached_is_entered_by_the_operations_entry() {
        let area = |x: f64| Region::new(Contour::rectangle([x, 0.0], [x + 36.0, 24.0]), vec![]);
        let (big, small) = (Tool::flat_end_mill(1, 10.0), Tool::flat_end_mill(2, 5.0));
        let first = super::super::pocket(&pocket_op(area(0.0), 80.0), &big).unwrap();
        let before = [EarlierCut {
            tool: &big,
            path: &first,
        }];
        for entry in [
            Entry::Plunge,
            Entry::Ramp { angle: 3.0 },
            Entry::Helix {
                radius: 1.5,
                angle: 3.0,
            },
        ] {
            let mut o = pocket_op(area(100.0), 80.0);
            o.entry = entry;
            let z = o.depths.levels().unwrap()[0];
            let path =
                pocket_after(&o, &small, &before).unwrap_or_else(|e| panic!("{entry:?}: {e}"));
            let both = [
                before[0],
                EarlierCut {
                    tool: &small,
                    path: &path,
                },
            ];
            assert!(left_after_cuts(&o.region, &both, z) < 8.0, "{entry:?}");
            let most = engagement_after(&path, &before, &o.region, 2.5, z).unwrap();
            assert!(most <= 81.0, "{entry:?}: {most}");
            // Never a rapid below the top.
            let mut at = 100.0f64;
            for m in &path.moves {
                let to = m.to()[2];
                assert!(
                    !matches!(m, Move::Rapid { .. }) || at.min(to) >= -1e-9 || to > at,
                    "{entry:?}: a rapid from {at} to {to}"
                );
                at = to;
            }
        }
        // Only the entry's own place is let through.
        let run = |link: Link, x: f64| Run {
            start: [x, 0.0],
            path: Path::default(),
            link,
            via: Path::default(),
            back: false,
        };
        let (enter, lift) = (run(Link::Enter, 1.0), run(Link::Lift, 5.0));
        assert_eq!(own_entries(&[enter.clone(), lift]), vec![[1.0, 0.0]]);
        assert!(own_entries(&[run(Link::Lift, 1.0), enter]).is_empty());
    }

    #[test]
    fn a_level_the_earlier_operation_did_not_reach_is_cleared_whole() {
        let mut o = pocket_op(
            Region::new(Contour::rectangle([0.0, 0.0], [40.0, 30.0]), vec![]),
            80.0,
        );
        o.depths = Depths {
            top: 0.0,
            bottom: -3.0,
            step_down: 3.0,
        };
        let (big, small) = (Tool::flat_end_mill(1, 12.0), Tool::flat_end_mill(2, 6.0));
        let first = super::super::pocket(&o, &big).unwrap();
        let before = [EarlierCut {
            tool: &big,
            path: &first,
        }];
        o.depths.bottom = -6.0;
        let second = pocket_after(&o, &small, &before).unwrap();
        let at = |z: f64| -> f64 {
            let mut at: Option<[f64; 3]> = None;
            let mut l = 0.0;
            for m in &second.moves {
                let to = m.to();
                if let Some(p) = at.replace(to)
                    && (p[2] - z).abs() < 1e-6
                    && (to[2] - z).abs() < 1e-6
                {
                    l += dist2([p[0], p[1]], [to[0], to[1]]);
                }
            }
            l
        };
        // Only the corners at the upper level, the whole floor at the lower.
        assert!(
            at(-3.0) > 1.0 && at(-6.0) > 5.0 * at(-3.0),
            "{} {}",
            at(-3.0),
            at(-6.0)
        );
        let both = [
            before[0],
            EarlierCut {
                tool: &small,
                path: &second,
            },
        ];
        assert!(left_after_cuts(&o.region, &both, -3.0) < 8.0);
        assert!(left_after_cuts(&o.region, &both, -6.0) < 8.0);
    }

    #[test]
    fn a_kink_in_a_cut_is_eased_close_to_the_path() {
        // A line, a kink of 30 degrees, and an arc on from there.
        let (sin, cos) = std::f64::consts::FRAC_PI_6.sin_cos();
        let mut path = Path::default();
        path.line([-3.0, 0.0], [0.0, 0.0]);
        let c = [-5.0 * sin, 5.0 * cos];
        let turn = |t: f64| {
            let d = [-c[0], -c[1]];
            [
                c[0] + d[0] * t.cos() - d[1] * t.sin(),
                c[1] + d[0] * t.sin() + d[1] * t.cos(),
            ]
        };
        path.arc([0.0, 0.0], turn(0.6), c, true);
        let eased = ease_kinks(&path, 0.05, &|_| true).unwrap();
        assert!(eased.length() < path.length());
        assert_eq!((eased.start(), eased.end()), (path.start(), path.end()));
        let mut before: Option<[f64; 2]> = None;
        for (s, l) in eased.segs.iter().zip(&eased.lens) {
            let mut one = Path::default();
            one.push(*s, *l);
            let (on, off) = (one.tangent_at(0.0), one.tangent_at(*l));
            if let Some(b) = before {
                assert!(
                    (b[0] * on[1] - b[1] * on[0]).abs() < 1e-6 && b[0] * on[0] + b[1] * on[1] > 0.0
                );
            }
            before = Some(off);
        }
        let dense = path.samples(0.002);
        for p in eased.samples(0.05) {
            let far = dense.iter().map(|q| dist2(*q, p)).fold(f64::MAX, f64::min);
            assert!(far < 0.06, "{far} off at {p:?}");
        }
        assert!(ease_kinks(&path, 0.05, &|_| false).is_none());
    }

    #[test]
    fn a_way_back_rises_and_comes_down_along_itself() {
        // Out of a cut round a quarter circle, 20 mm along and round into
        // the next: no move straight up or down, never under the floor, at
        // the lift height between, the last quarter millimetre slow.
        let mut way = Path::default();
        way.arc([0.0, 0.0], [2.0, 2.0], [0.0, 2.0], true);
        way.line([2.0, 2.0], [2.0, 22.0]);
        let mut b = PathBuilder::starting_at([0.0, 0.0, -5.0]);
        let whole = way.length();
        hop_along(
            &mut b,
            &way,
            (0.0, whole),
            -5.0,
            (1.6, 1.6),
            [5000.0, 5000.0, 1000.0],
        );
        let moves = b.finish().moves;
        let mut at = [0.0, 0.0, -5.0];
        let mut top = f64::MIN;
        for m in &moves {
            let to = m.to();
            assert!(
                dist2([at[0], at[1]], [to[0], to[1]]) > 0.1,
                "straight up or down at {to:?}"
            );
            assert!(to[2] >= -5.0 - 1e-9 && to[2] <= -3.4 + 1e-9);
            if let Move::Line { feed, .. } | Move::Arc { feed, .. } = *m {
                let slow = at[2] <= -4.75 + 1e-9 && to[2] < at[2];
                assert_eq!(feed, if slow { 1000.0 } else { 5000.0 });
            }
            top = top.max(to[2]);
            at = to;
        }
        assert!((top + 3.4).abs() < 1e-9);
        assert!(dist2([at[0], at[1]], [2.0, 22.0]) < 1e-9 && (at[2] + 5.0).abs() < 1e-9);
        // Too short to go all the way up: lower, no steeper.
        let mut line = Path::default();
        line.line([0.0, 0.0], [1.0, 0.0]);
        let mut b = PathBuilder::starting_at([0.0, 0.0, -5.0]);
        hop_along(
            &mut b,
            &line,
            (0.0, 1.0),
            -5.0,
            (1.6, 1.6),
            [5000.0, 5000.0, 1000.0],
        );
        let top = b
            .finish()
            .moves
            .iter()
            .map(|m| m.to()[2])
            .fold(f64::MIN, f64::max);
        assert!((top + 4.5).abs() < 1e-9, "{top}");
    }

    /// What a path leaves for a smaller tool: the slot it does not go into,
    /// not the corners of the square it clears.
    #[test]
    fn what_is_left_for_a_smaller_tool_is_measured() {
        // A square 40 by 40 with a slot 6 wide and 20 long off its side.
        let outline = [
            [0.0, 0.0],
            [40.0, 0.0],
            [40.0, 17.0],
            [60.0, 17.0],
            [60.0, 23.0],
            [40.0, 23.0],
            [40.0, 40.0],
            [0.0, 40.0],
        ];
        let region = Region::new(Contour::polygon(&outline), vec![]);
        // A 10 mm tool in rows 4 apart over the square alone.
        let mut b = PathBuilder::new();
        b.rapid([5.0, 5.0, 5.0]);
        b.line([5.0, 5.0, -2.0], 100.0);
        let mut y = 5.0;
        while y <= 35.0 + 1e-9 {
            b.line([5.0, y, -2.0], 500.0);
            b.line([35.0, y, -2.0], 500.0);
            b.line([5.0, y, -2.0], 500.0);
            y += 3.0;
        }
        let left = left_areas(&b.finish(), &region, 5.0, -2.0).expect("measured");
        assert_eq!(left.len(), 1, "{left:?}");
        assert!((left[0].area - 120.0).abs() < 6.0, "{left:?}");
        assert!((left[0].width - 6.0).abs() < 0.5, "{left:?}");
        assert!(
            left[0].at[0] > 42.0 && (left[0].at[1] - 20.0).abs() < 0.5,
            "{left:?}"
        );
    }

    /// A channel much narrower than the tool is told of too, dead or from
    /// one room to another, with stock left on the walls as without; what a
    /// round tool leaves in the corners, square, blunt or rounded, is not.
    #[test]
    fn a_channel_narrower_than_the_tools_radius_is_told_of() {
        let tool = Tool::flat_end_mill(1, 6.0);
        // A room 24 by 20 with a channel 1.2 wide (0.4 of the radius) and
        // `long` out of its side.
        let with = |long: f64| {
            Region::new(
                Contour::polygon(&[
                    [0.0, 0.0],
                    [24.0, 0.0],
                    [24.0, 9.4],
                    [24.0 + long, 9.4],
                    [24.0 + long, 10.6],
                    [24.0, 10.6],
                    [24.0, 20.0],
                    [0.0, 20.0],
                ]),
                vec![],
            )
        };
        for leave in [0.0, 0.2] {
            let mut o = pocket_op(with(8.0), 80.0);
            o.stock_to_leave = leave;
            let path = super::super::pocket(&o, &tool).unwrap();
            let said = left_for_smaller_tool(&o, &path, &tool).expect("the channel is said");
            assert!(
                said.message.contains("1 place too tight"),
                "{leave}: {said:?}"
            );
            let left = left_on(&path, (&o.region).into(), 3.0, -4.0, leave).unwrap();
            let told: Vec<_> = left.iter().filter(|a| a.channel).collect();
            assert_eq!(told.len(), 1, "{leave}: {left:?}");
            assert!((told[0].width - 1.2).abs() < 0.35, "{leave}: {left:?}");
            assert!(told[0].at[0] > 23.0, "{leave}: {left:?}");
            // A mere nick is none.
            o.region = with(0.8);
            let path = super::super::pocket(&o, &tool).unwrap();
            assert_eq!(left_for_smaller_tool(&o, &path, &tool), None, "{leave}");
        }
        // Corners: square, blunt, and rounded less than the tool.
        let quarter = 22.5f64.to_radians().tan();
        let rounded = Contour::closed(vec![
            Vertex::line(1.0, 0.0),
            Vertex::new(23.0, 0.0, quarter),
            Vertex::line(24.0, 1.0),
            Vertex::new(24.0, 19.0, quarter),
            Vertex::line(23.0, 20.0),
            Vertex::new(1.0, 20.0, quarter),
            Vertex::line(0.0, 19.0),
            Vertex::new(0.0, 1.0, quarter),
        ]);
        let blunt = [
            [6.0, 0.0],
            [18.0, 0.0],
            [24.0, 10.0],
            [18.0, 20.0],
            [6.0, 20.0],
            [0.0, 10.0],
        ];
        for outline in [
            Contour::rectangle([0.0; 2], [24.0, 20.0]),
            Contour::polygon(&blunt),
            rounded,
        ] {
            let o = pocket_op(Region::new(outline, vec![]), 80.0);
            let path = super::super::pocket(&o, &tool).unwrap();
            assert_eq!(
                left_for_smaller_tool(&o, &path, &tool),
                None,
                "{:?}",
                o.region
            );
        }
    }

    /// The most a path planned at `limit` may measure: the walk may take
    /// its allowance more than the limit's depth.
    fn within_limit(limit: f64, r: f64) -> f64 {
        if walk::enabled() {
            let depth = r * (1.0 - limit.to_radians().cos());
            engagement_of_depth(walk::allowance() * depth, r) + 1e-9
        } else {
            limit
        }
    }

    /// Where no load is measured it is said: a 6 mm tool's areas over
    /// about 184 mm square.
    #[test]
    fn an_area_too_large_to_measure_is_known() {
        let tool = Tool::flat_end_mill(1, 6.0);
        for (side, large) in [(180.0, false), (186.0, true)] {
            let region = Region::new(Contour::rectangle([0.0, 0.0], [side; 2]), vec![]);
            let op = pocket_op(region.clone(), 45.0);
            assert_eq!(too_large_to_measure(&op, &tool), large, "{side}");
            assert_eq!(
                engagement(&Toolpath::default(), &region, 3.0, -4.0).is_none(),
                large
            );
        }
        // Of one that reaches out past the stock only what is in it counts.
        let region = Region::new(Contour::rectangle([-100.0; 2], [100.0; 2]), vec![]);
        let mut op = pocket_op(region, 45.0);
        op.finish.stock_contours = Some([[0.0; 2], [50.0; 2]]);
        assert!(!too_large_to_measure(&op, &tool));
    }

    /// The straight plunges from the retract height to the floor (the way
    /// to a run through the air).
    fn lifts(p: &Toolpath, retract: f64, floor: f64) -> usize {
        p.moves
            .windows(2)
            .filter(|w| {
                let (a, b) = (w[0].to(), w[1].to());
                matches!(w[1], Move::Line { .. })
                    && a[0] == b[0]
                    && a[1] == b[1]
                    && (a[2] - retract).abs() < 1e-9
                    && (b[2] - floor).abs() < 1e-9
            })
            .count()
    }

    fn cutting() -> Cutting {
        Cutting {
            spindle_rpm: 18000.0,
            feed: 1500.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        }
    }

    fn pocket_op(region: Region, max_engagement: f64) -> PocketOp {
        PocketOp {
            region,
            stepover: None,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -4.0,
                step_down: 4.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            stock_to_leave: 0.0,
            cutting: cutting(),
            entry: Entry::Helix {
                radius: 2.0,
                angle: 3.0,
            },
            adaptive: Some(Adaptive {
                max_engagement,
                ..Default::default()
            }),
            finish: Default::default(),
        }
    }

    /// Entered by a plunge or a ramp, an adaptive pocket opens its middle
    /// by a spiral at the floor and stays within the engagement there too
    /// (mitcad#1859: rings straight round the plunge's hole went over it,
    /// and the pocket was refused).
    #[test]
    fn an_adaptive_pocket_entered_by_a_plunge_or_a_ramp_stays_within_the_engagement() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let island = Contour::circle([20.0, 12.0], 4.0);
        for region in [
            Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![]),
            Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![island]),
        ] {
            for entry in [Entry::Plunge, Entry::Ramp { angle: 3.0 }] {
                let mut o = pocket_op(region.clone(), 45.0);
                o.entry = entry;
                let p = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap())
                    .unwrap_or_else(|e| panic!("{entry:?}: {}", e.message));
                let e = engagement(&p, &region, 3.0, -4.0).unwrap();
                assert!(e <= within_limit(45.0, 3.0), "{entry:?}: engagement {e}");
                assert_cleared(&region, &tool, &p, -4.0);
                assert_no_gouge(&region, 3.0, &p, 0.0);
            }
        }
    }

    /// Predrill Positions: a closed area with one goes down there, straight
    /// at the plunge feed from the approach height, on every level, with no
    /// helix, and is cleared; the area without one gets its helix.
    #[test]
    fn a_closed_area_is_entered_where_it_is_drilled() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let mut op = pocket_op(
            Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![]),
            45.0,
        );
        op.depths = Depths {
            top: 0.0,
            bottom: -8.0,
            step_down: 4.0,
        };
        let plain = pocket(&op, &tool).unwrap();
        let hole = [9.0, 8.0];
        op.finish.predrill = vec![[5.0, 12.0], hole, [60.0, 5.0]];
        for smooth in [TransitionType::StraightLine, TransitionType::Smooth] {
            op.adaptive.as_mut().unwrap().transition_type = smooth;
            let path = pocket(&op, &tool).unwrap();
            for (z, up) in [(-4.0, 0.0), (-8.0, -4.0)] {
                assert_cleared(&op.region, &tool, &path, z);
                // Below the level above only straight down at the hole.
                let down: Vec<([f64; 3], &Move)> = (path.moves.iter())
                    .map(Move::to)
                    .zip(path.moves.iter().skip(1))
                    .filter(|(a, m)| a[2] > up - 1e-9 && m.to()[2] < up - 1e-9)
                    .collect();
                let (from, first) = down[0];
                let to = first.to();
                assert!(dist2([to[0], to[1]], hole) < 1e-9 && to[2] == z, "{to:?}");
                assert!(dist2([from[0], from[1]], hole) < 1e-9);
                assert_eq!(from[2], op.heights.approach());
                assert!(
                    matches!(first, Move::Line { feed, .. } if *feed == op.cutting.plunge_feed)
                );
            }
            assert_no_gouge(&op.region, 3.0, &path, 0.0);
            assert!(engagement(&path, &op.region, 3.0, -4.0).unwrap() <= 47.0);
            assert!(straight_down(&op, &path, &tool, &[]).is_empty());
        }
        // Not used: outside the area, too close to a wall, from outside.
        assert_eq!(predrill_unused(&op, &tool, hole), None);
        let why = |p| predrill_unused(&op, &tool, p).unwrap();
        assert!(why([60.0, 5.0]).contains("outside the area"));
        assert!(why([3.05, 12.0]).contains("too close to a wall"));
        op.finish.predrill = vec![[60.0, 5.0], [3.05, 12.0]];
        op.adaptive.as_mut().unwrap().transition_type = TransitionType::StraightLine;
        assert_eq!(pocket(&op, &tool).unwrap().moves, plain.moves);
        op.finish.stock_contours = Some([[0.0, 0.0], [40.0, 25.0]]);
        assert!(
            predrill_unused(&op, &tool, hole)
                .unwrap()
                .contains("outside the stock")
        );
    }

    /// Two areas joined by a neck narrower than the tool, the second too
    /// narrow for the helix asked for: it is left and told, the first is
    /// cleared as by itself; alone, it is refused as before. After another
    /// operation too, on each level.
    #[test]
    fn an_area_too_small_for_the_helix_is_left_and_the_others_cleared() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let with = |points: &[[f64; 2]]| {
            let mut o = pocket_op(Region::new(Contour::polygon(points), vec![]), 45.0);
            o.adaptive.as_mut().unwrap().min_ramp_diameter = Some(3.0);
            o
        };
        let both = with(&[
            [0.0, 0.0],
            [40.0, 0.0],
            [40.0, 10.0],
            [44.0, 10.0],
            [44.0, 8.0],
            [80.0, 8.0],
            [80.0, 16.0],
            [44.0, 16.0],
            [44.0, 14.0],
            [40.0, 14.0],
            [40.0, 25.0],
            [0.0, 25.0],
        ]);
        assert!(pocket(&both, &tool).is_err());
        let (path, told) = pocket_leaving(&both, &tool, &[]).unwrap();
        let (told, why) = told.expect("told");
        assert!(
            why.message.contains("Minimum Ramp Diameter is 3 mm"),
            "{why:?}"
        );
        assert_eq!(told.left.len(), 1, "{told:?}");
        assert!(
            told.left[0][0] > 44.0 && told.left[0][2] == -4.0,
            "{told:?}"
        );
        assert!(path.moves.iter().all(|m| m.to()[0] < 40.0));
        let first = with(&[[0.0, 0.0], [40.0, 0.0], [40.0, 25.0], [0.0, 25.0]]);
        assert_cleared(&first.region, &tool, &path, -4.0);
        assert_no_gouge(&both.region, 3.0, &path, 0.0);
        // Told in the words of what a smaller tool is to clear, too.
        assert!(left_for_smaller_tool(&both, &path, &tool).is_some());
        // Nothing to tell where it is not refused, and nothing changed.
        let (plain, told) = pocket_leaving(&first, &tool, &[]).unwrap();
        assert!(told.is_none());
        assert_eq!(plain.moves, pocket(&first, &tool).unwrap().moves);
        // The small one alone: refused as before.
        let small = with(&[[44.0, 8.0], [80.0, 8.0], [80.0, 16.0], [44.0, 16.0]]);
        let e = pocket_leaving(&small, &tool, &[]).unwrap_err();
        assert_eq!(e.message, pocket(&small, &tool).unwrap_err().message);
        // After an operation that cut a strip of the first one, on two levels.
        let mut deep = both.clone();
        deep.depths = Depths {
            top: 0.0,
            bottom: -8.0,
            step_down: 4.0,
        };
        let mut strip = first.clone();
        strip.region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 12.0]), vec![]);
        let cut = pocket(&strip, &tool).unwrap();
        let before = [EarlierCut {
            tool: &tool,
            path: &cut,
        }];
        let (path, told) = pocket_leaving(&deep, &tool, &before).unwrap();
        // (Seen from above: the one area, though left on both levels.)
        assert_eq!(told.expect("told").0.left.len(), 1);
        assert!(path.moves.iter().all(|m| m.to()[0] < 40.0));
        assert!(path.moves.iter().any(|m| m.to()[2] < -7.9));
    }

    /// A wall loop whose way begins at the end of one left out is not run to
    /// at the feed from where the tool then is: it comes down where the tool
    /// stands clear, and what is left out is told.
    #[test]
    fn a_loop_after_one_left_out_comes_down_of_its_own() {
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![]);
        let op = pocket_op(region.clone(), 45.0);
        let room = Room::of(&op, &Tool::flat_end_mill(1, 6.0));
        let fits = |c: [f64; 2], radius: f64| pocket_fits(room.region, room.clear, c, radius);
        let space = EntrySpace {
            helix_fits: &fits,
            min_ramp: 3.0,
            max_helix_step: None,
        };
        let cuts = Cuts {
            heights: op.heights,
            cutting: op.cutting,
            entry: Entry::Plunge,
            space: &space,
            ramp_clearance: 0.0,
            radius: 3.0,
            lift: 0.0,
        };
        let floor = Floor {
            cuts: &cuts,
            top: 0.0,
            z: -4.0,
            limit: 180.0,
            air: None,
            both_ways: false,
            lifts: false,
            walk: false,
            smooth: false,
            wave: false,
            ease: &[],
            rest: false,
            line: None,
        };
        let run = |x: [f64; 2], y: f64, link: Link| Run {
            start: [x[0], y],
            path: Path::polyline(&[[x[0], y], [x[1], y]]),
            link,
            via: Path::default(),
            back: false,
        };
        // A front along the middle, a loop with a way down of its own, which
        // is left out, and one that began where that one ended.
        let runs = vec![
            run([3.0, 20.0], 12.5, Link::Drilled),
            run([20.0, 36.0], 4.0, Link::Enter),
            run([36.0, 3.0], 12.5, Link::Feed),
        ];
        let mut out = Vec::new();
        let (kept, last) = refuse_tight(runs, 1, 3, 180.0, (&region).into(), 3.0, &floor, &mut out);
        assert_eq!((kept.len(), last), (2, 2));
        assert_eq!(kept[1].link, Link::Lift);
        assert!(kept[1].start[0] <= 20.5, "{:?}", kept[1].start);
        assert_eq!(out[0], [28.0, 4.0]);
    }

    /// Minimum Ramp Diameter (GitHub #1254): where the helix has to
    /// shrink below it to fit, generating is refused in words, the area's
    /// place given with it and the diameters in the words (no
    /// coordinates); a helix asked for smaller than it is refused; where it
    /// fits, or left out, the toolpath is what it was.
    #[test]
    fn a_helix_smaller_than_the_minimum_ramp_diameter_is_refused() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let with = |region: &Region, min: Option<f64>| {
            let mut o = pocket_op(region.clone(), 45.0);
            o.adaptive.as_mut().unwrap().min_ramp_diameter = min;
            adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap())
        };
        // 25 mm wide: the 4 mm helix fits as it is.
        let wide = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![]);
        let plain = with(&wide, None).unwrap();
        assert_eq!(with(&wide, Some(4.0)).unwrap().moves, plain.moves);
        // 8 mm wide: the helix shrinks to fit the 1 mm or less to spare.
        let slot = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 8.0]), vec![]);
        let shrunk = with(&slot, None).unwrap();
        assert_eq!(with(&slot, Some(1.5)).unwrap().moves, shrunk.moves);
        let refused = with(&slot, Some(3.0)).unwrap_err();
        let fits: f64 = refused
            .message
            .strip_prefix("The helix into this area cannot be made: the Minimum Ramp Diameter is 3 mm, and at most ")
            .and_then(|rest| rest.strip_suffix(" mm fits here. Use a smaller tool or a smaller Minimum Ramp Diameter."))
            .and_then(|d| d.parse().ok())
            .unwrap_or_else(|| panic!("{}", refused.message));
        // The 1 mm or less to spare, 90 % of it the helix's radius.
        assert!(fits > 1.5 && fits <= 1.8 + 1e-9, "{fits}");
        let at = refused.at.expect("the area's place");
        assert!(
            (at[1] - 4.0).abs() < 0.5 && at[0] > 0.0 && at[0] < 40.0,
            "{at:?}"
        );
        assert_eq!(at[2], -4.0);
        // Far too narrow for any helix (it would plunge): refused too.
        let tight = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 6.4]), vec![]);
        // Where a helix fits there is no way straight down; a hole hardly
        // wider than the tool has one without the minimum, and it is told.
        let told = |region: &Region, path: &Toolpath| {
            straight_down(&pocket_op(region.clone(), 45.0), path, &tool, &[])
        };
        assert!(told(&wide, &plain).is_empty());
        let hole = Region::new(Contour::circle([10.0, 5.0], 3.1), vec![]);
        let at = told(&hole, &with(&hole, None).unwrap());
        assert!(at.len() == 1 && dist2(at[0], [10.0, 5.0]) < 0.2, "{at:?}");
        let plunged = with(&tight, Some(1.0)).unwrap_err();
        assert!(
            plunged.message.contains("Minimum Ramp Diameter is 1 mm"),
            "{}",
            plunged.message
        );
        assert!(plunged.at.is_some());
        // A room hardly wider than the tool behind a neck it does not go
        // through: only the walls' loop goes there, from above.
        let neck = (1.0f64 / 3.03).asin();
        let x = 48.0 - 3.03 * neck.cos();
        // (Two arcs: one is at most half a circle.)
        let around = ((std::f64::consts::PI - neck) / 4.0).tan();
        let mut outline: Vec<Vertex> = [
            [0.0, 0.0],
            [40.0, 0.0],
            [40.0, 11.5],
            [x, 11.5],
            [51.03, 12.5],
            [x, 13.5],
            [40.0, 13.5],
            [40.0, 25.0],
            [0.0, 25.0],
        ]
        .iter()
        .map(|p| Vertex::line(p[0], p[1]))
        .collect();
        outline[3].bulge = around;
        outline[4].bulge = around;
        let behind = Region::new(Contour::closed(outline), vec![]);
        let at = told(&behind, &with(&behind, None).unwrap());
        assert!(at.len() == 1 && at[0][0] > 45.0, "{at:?}");
        let plunged = with(&behind, Some(1.0)).unwrap_err();
        assert!(
            plunged.message.contains("Minimum Ramp Diameter is 1 mm"),
            "{}",
            plunged.message
        );
        assert!(plunged.at.is_some_and(|at| at[0] > 45.0));
        // Left for a smaller tool, the rest cleared.
        let mut o = pocket_op(behind, 45.0);
        o.adaptive.as_mut().unwrap().min_ramp_diameter = Some(1.0);
        let (path, left) = pocket_leaving(&o, &tool, &[]).unwrap();
        assert_eq!(left.expect("told").0.left.len(), 1);
        assert!(path.moves.iter().all(|m| m.to()[0] < 40.0));
        // The helix asked for is smaller than the minimum itself.
        let small = with(&wide, Some(5.0)).unwrap_err();
        assert_eq!(
            small.message,
            "The helix is smaller than the Minimum Ramp Diameter: set a larger Helical Ramp Diameter.",
        );
        // Entered by a plunge, there is no helix to refuse.
        let mut o = pocket_op(slot.clone(), 45.0);
        o.entry = Entry::Plunge;
        o.adaptive.as_mut().unwrap().min_ramp_diameter = Some(3.0);
        assert!(adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap()).is_ok());
        let bad = Adaptive {
            min_ramp_diameter: Some(0.0),
            ..Default::default()
        };
        assert!(bad.validate().is_err());
        let json = |a: Adaptive| serde_json::to_value(a).unwrap();
        let set = Adaptive {
            min_ramp_diameter: Some(3.0),
            ..Default::default()
        };
        assert_eq!(json(set)["min_ramp_diameter"], 3.0);
        assert!(json(Adaptive::default()).get("min_ramp_diameter").is_none());
    }

    /// Maximum Ramp Stepdown: no turn of the helix goes down
    /// more than it. Ramp Clearance Height: the helix starts that
    /// far above the top. Left out, the toolpath is what it was.
    #[test]
    fn the_helix_keeps_to_the_maximum_ramp_stepdown_and_starts_at_the_ramp_clearance() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![]);
        let with = |step: Option<f64>, clearance: f64| {
            let mut o = pocket_op(region.clone(), 45.0);
            let a = o.adaptive.as_mut().unwrap();
            a.max_ramp_stepdown = step;
            a.ramp_clearance = clearance;
            adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap()).unwrap()
        };
        // The helix's turns (arcs going down), from where each starts.
        let turns = |p: &Toolpath| {
            let mut out = Vec::new();
            for w in p.moves.windows(2) {
                if let Move::Arc { to, .. } = w[1]
                    && to[2] < w[0].to()[2] - 1e-9
                {
                    out.push((w[0].to()[2], to[2]));
                }
            }
            out
        };
        let plain = with(None, 0.0);
        // 2 mm radius at 3 degrees: at most 0.659 mm a turn, 4 mm in 7.
        let wide = turns(&plain);
        assert!(wide.iter().all(|(a, b)| a - b > 0.5), "{wide:?}");
        assert_eq!(wide[0].0, 0.0, "starts at the top");
        let fine = with(Some(0.25), 0.0);
        let t = turns(&fine);
        assert!(t.len() > wide.len());
        assert!(t.iter().all(|(a, b)| a - b <= 0.25 + 1e-9), "{t:?}");
        assert_eq!(t.last().unwrap().1, -4.0);
        // A turn steeper than 0.659 mm changes nothing.
        assert_eq!(with(Some(1.0), 0.0).moves, plain.moves);
        let high = with(None, 1.0);
        let t = turns(&high);
        assert_eq!(t[0].0, 1.0, "starts 1 mm above the top");
        assert_eq!(t.last().unwrap().1, -4.0);
        assert!(engagement(&high, &region, 3.0, -4.0).unwrap() <= within_limit(45.0, 3.0));
        // Never above the retract height (2 mm).
        assert_eq!(turns(&with(None, 5.0))[0].0, 2.0);
        for bad in [
            Adaptive {
                max_ramp_stepdown: Some(0.0),
                ..Default::default()
            },
            Adaptive {
                ramp_clearance: -1.0,
                ..Default::default()
            },
        ] {
            assert!(bad.validate().is_err());
        }
        let json = serde_json::to_value(Adaptive::default()).unwrap();
        assert!(json.get("max_ramp_stepdown").is_none() && json.get("ramp_clearance").is_none());
    }

    #[test]
    fn an_opening_spiral_grows_by_the_depth_per_length() {
        let (r, e) = (3.0, 0.8);
        let pts = opening_spiral([5.0, 5.0], 1.5, r, e, true);
        assert_eq!(pts[0], [5.0, 5.0]);
        let mut prev = dist2(pts[1], [5.0, 5.0]);
        let mut along = 0.0;
        for w in pts[1..].windows(2) {
            let rho = dist2(w[1], [5.0, 5.0]);
            let l = dist2(w[0], w[1]);
            along += l;
            // Never faster than the material a cut e deep takes.
            assert!(
                rho - prev <= e * l / (2.0 * PI * (prev + r)) + 1e-12,
                "{rho} after {prev} over {l}"
            );
            assert!(rho <= 1.5 + 1e-12);
            prev = rho;
        }
        assert!((prev - 1.5).abs() < 1e-12);
        // About the length the growth needs: pi ((R + r)^2 - (rho0 + r)^2) / e.
        let need = PI * ((1.5 + r).powi(2) - (e / 100.0 + r).powi(2)) / e;
        assert!(
            along > need && along < 1.1 * need + 2.0 * PI * 1.5,
            "{along} against {need}"
        );
    }

    /// Clearing the tool's disk takes exactly the cells whose middles lie
    /// in it, in their order (rows, then along them), wherever the disk is:
    /// on the grid's lines and off them, over its edges and outside it, on
    /// whole material and on cleared ground (mitcad#6058: rows and blocks
    /// of cells are skipped).
    #[test]
    fn clearing_a_disk_takes_the_cells_whose_middles_lie_in_it() {
        let island = Contour::circle([9.0, 5.0], 1.7);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [14.0, 9.0]), vec![island]);
        let r = 3.0;
        let mut sim = Sim::new(&region, r, -4.0, true).unwrap();
        let mut mat = sim.mat.clone();
        let mut order: Vec<usize> = Vec::new();
        let hm = sim.hm;
        let mut places = vec![
            [0.0, 0.0],
            [sim.x0 + 60.0 * hm, sim.y0 + 60.0 * hm],
            [sim.x0 + 60.5 * hm, sim.y0 + 60.5 * hm],
            [14.0, 9.0],
            [-r, 4.0],
            [-r + 0.5 * hm, 4.0],
            [7.0, 9.0 + r - 0.1 * hm],
            [-50.0, 4.0],
            [50.0, 4.0],
            [7.0, -50.0],
            [7.0, 50.0],
        ];
        // And along a line slanting over the material, a cut's steps.
        places.extend((0..60).map(|k| {
            let t = f64::from(k);
            [-2.0 + 0.317 * t, 1.0 + 0.1234 * t]
        }));
        let mut taken = 0;
        for p in places {
            let before = order.len();
            for (n, cell) in mat.iter_mut().enumerate() {
                let c = sim.center(n % sim.nx, n / sim.nx);
                if *cell && (c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2) <= r * r {
                    *cell = false;
                    order.push(n);
                }
            }
            let removed = sim.clear(p);
            assert_eq!(
                removed,
                (order.len() - before) as f64 * hm * hm,
                "the area at {p:?}"
            );
            assert!(sim.mat == mat, "other cells cleared at {p:?}");
            assert!(sim.undo.as_ref() == Some(&order), "another order at {p:?}");
            taken += usize::from(order.len() > before);
        }
        assert!(taken > 20, "{taken} places cut");
        assert!(mat.iter().any(|&m| m), "material is left");
    }

    #[test]
    fn a_straight_cut_measures_its_depth() {
        // A 6 mm tool along the edge of a plate, 0.6 mm into it.
        let material = Region::new(Contour::rectangle([0.0, 0.0], [60.0, 30.0]), vec![]);
        let path = Toolpath {
            moves: vec![
                Move::Rapid {
                    to: [-5.0, -2.4, 5.0],
                },
                Move::Line {
                    to: [-5.0, -2.4, -1.0],
                    feed: 300.0,
                },
                Move::Line {
                    to: [65.0, -2.4, -1.0],
                    feed: 1000.0,
                },
            ],
            ..Toolpath::default()
        };
        let e = engagement(&path, &material, 3.0, -1.0).unwrap();
        let expected = engagement_of_depth(0.6, 3.0);
        assert!((e - expected).abs() < 2.0, "{e} against {expected}");
        assert!((expected - 36.87).abs() < 0.01);
    }

    #[test]
    fn ring_steps_grow_to_the_depth() {
        let (r, e) = (3.0, 0.8);
        assert!((ring_step(0.0, r, e) - 0.2).abs() < 1e-12);
        let s = ring_step(1.0, r, e);
        // The ring's outer sweep removes e per length.
        let removed = ((1.0 + s + r).powi(2) - (1.0 + r).powi(2)) / (2.0 * (1.0 + s));
        assert!((removed - e).abs() < 1e-9);
        assert!(ring_step(1e6, r, e) > 0.99 * e);
    }

    #[test]
    fn an_adaptive_pocket_with_an_island_stays_within_the_engagement() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let island = Contour::circle([20.0, 12.0], 4.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![island]);
        let o = pocket_op(region.clone(), 45.0);
        let p = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap()).unwrap();
        let e = engagement(&p, &region, 3.0, -4.0).unwrap();
        assert!(e <= within_limit(45.0, 3.0), "engagement {e}");
        assert!(e > 20.0, "the tool cuts: {e}");
        assert_cleared(&region, &tool, &p, -4.0);
        assert_no_gouge(&region, 3.0, &p, 0.0);
        // Each side of the island is cut ring after ring: the tool goes up
        // only where the fronts split and join, not at every ring.
        let lifts = lifts(&p, 2.0, -4.0);
        // (11 since a stretch of the measure ends at a lift: the path is
        // shorter and quicker than with the 7 before; 15 since the fronts
        // come closer to the walls, as quick: they split nearer the
        // island; 18 since the distances are the same in every direction
        // and the fronts round: 2 % shorter, as quick.)
        assert!(lifts <= 18, "{lifts} lifts");
        // It comes down by a helix, never by a plunge into the floor.
        assert!(
            p.moves
                .iter()
                .any(|m| matches!(m, Move::Arc { to, .. } if to[2] < -1e-9 && to[2] > -4.0))
        );
        // The same pocket by offset loops engages far more at its corners.
        let mut offset = o.clone();
        offset.adaptive = None;
        offset.stepover = Some(3.0);
        let q = super::super::pocket::pocket(&offset, &tool).unwrap();
        assert!(engagement(&q, &region, 3.0, -4.0).unwrap() > 60.0);
    }

    #[test]
    fn an_adaptive_pocket_runs_conventional_and_keeps_stock() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [30.0, 20.0]), vec![]);
        let mut o = pocket_op(region.clone(), 60.0);
        o.direction = Direction::Conventional;
        o.stock_to_leave = 0.5;
        let p = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap())
            .unwrap_or_else(|e| panic!("{}", e.message));
        assert_no_gouge(&region, 3.5, &p, 0.0);
        assert!(engagement(&p, &region, 3.0, -4.0).unwrap() <= 60.0);
    }

    #[test]
    fn adaptive_facing_comes_in_from_outside_within_the_engagement() {
        let tool = Tool::flat_end_mill(1, 10.0);
        let op = FaceOp {
            min: [0.0, 0.0],
            max: [60.0, 30.0],
            depths: Depths {
                top: 1.0,
                bottom: 0.0,
                step_down: 1.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 3.0,
                feed: None,
            },
            stepover: None,
            cutting: cutting(),
            direction: Direction::Climb,
            along_y: false,
            one_way: false,
            adaptive: Some(Adaptive {
                max_engagement: 40.0,
                ..Default::default()
            }),
        };
        let p = adaptive_face(&op, &tool, op.adaptive.as_ref().unwrap()).unwrap();
        let material = Region::new(Contour::rectangle([0.0, 0.0], [60.0, 30.0]), vec![]);
        let e = engagement(&p, &material, 5.0, 0.0).unwrap();
        assert!(e <= 40.0 && e > 25.0, "engagement {e}");
        // The plunge is beside the stock, clear of it.
        let plunge = p
            .moves
            .iter()
            .find(|m| matches!(m, Move::Line { to, .. } if to[2] == 0.0))
            .unwrap()
            .to();
        assert!(plunge[0] <= -5.0 - 1.0 + 1e-9);
        // Nothing is left: every point of the area within the tool's
        // radius of the path at the floor.
        let visited = Visited::of(floor_points(&p, 0.0), 5.0);
        let mut x = 0.0;
        while x <= 60.0 {
            let mut y = 0.0;
            while y <= 30.0 {
                assert!(visited.near([x, y]), "material left at ({x}, {y})");
                y += 0.5;
            }
            x += 0.5;
        }
    }

    #[test]
    fn a_rounded_rectangle_without_width_is_a_stadium() {
        let c = rounded_rectangle(5.0, 15.0, 3.0, 3.0, 2.0);
        assert!(c.validate().is_ok());
        assert!((c.area() - (20.0 * 2.0 + PI * 4.0)).abs() < 1e-9);
        let o = rounded_rectangle(5.0, 5.0, 3.0, 3.0, 2.0);
        assert!((o.area() - PI * 4.0).abs() < 1e-9);
    }

    /// A small arc that bows 0.05 mm into the wall between its ends, which
    /// both keep off it, is not clear; along the wall's own line a way is.
    #[test]
    fn an_arc_that_bows_into_the_wall_is_not_clear() {
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![]);
        let edges = path::Edges::of(&region);
        let bows = |lowest: f64| {
            let center = [10.0, lowest + 0.2];
            let at = |degrees: f64| {
                let (sin, cos) = degrees.to_radians().sin_cos();
                [center[0] + 0.2 * cos, center[1] + 0.2 * sin]
            };
            let mut way = Path::default();
            way.arc(at(-140.0), at(-40.0), center, true);
            assert!(way.start().unwrap()[1] > 3.02 && way.end().unwrap()[1] > 3.02);
            way
        };
        assert!(!path_clear(&edges, 3.0, None, &bows(2.95)));
        assert!(path_clear(&edges, 3.0, None, &bows(3.0)));
        let along = Path::polyline(&[[5.0, 3.0], [30.0, 3.0]]);
        assert!(path_clear(&edges, 3.0, None, &along));
        assert!(!path_clear(&edges, 3.001, None, &along));
    }

    /// A way down from above the material beside the stock's box, the
    /// tool's edge over it by a hair, goes down clear of it and in at the
    /// feed; one clear of it, one well over it (on ground cut before), one
    /// that starts below the top and one with no room outside stay.
    #[test]
    fn a_way_down_beside_the_stock_is_clear_of_it() {
        let air = Air {
            clear: [[0.0, 0.0], [40.0, 25.0]],
            offset: 0.0,
        };
        let rapid = |x: f64, y: f64, z: f64| Move::Rapid { to: [x, y, z] };
        let line = |x: f64, y: f64, z: f64, feed: f64| Move::Line {
            to: [x, y, z],
            feed,
        };
        let path = |x: f64, y: f64, from: f64| Toolpath {
            moves: vec![
                rapid(x, y, 15.0),
                rapid(x, y, from),
                line(x, y, -4.0, 250.0),
                line(20.0, y, -4.0, 1000.0),
            ],
            ..Default::default()
        };
        let made = |p: &Toolpath, fits: bool| {
            down_beside_the_stock(p.clone(), air, 5.0, 0.0, 1000.0, &|_| fits)
        };
        let over = path(-4.8, 12.0, 1.0);
        let moves = made(&over, true).moves;
        let want = [
            rapid(-5.01, 12.0, 15.0),
            rapid(-5.01, 12.0, 1.0),
            line(-5.01, 12.0, -4.0, 250.0),
            line(-4.8, 12.0, -4.0, 1000.0),
            line(20.0, 12.0, -4.0, 1000.0),
        ];
        assert_eq!(moves.len(), want.len());
        for (m, w) in moves.iter().zip(&want) {
            assert!(
                dist2([m.to()[0], m.to()[1]], [w.to()[0], w.to()[1]]) < 1e-9,
                "{m:?}"
            );
            assert_eq!(m.to()[2], w.to()[2]);
            assert_eq!(std::mem::discriminant(m), std::mem::discriminant(w));
            if let (Move::Line { feed: a, .. }, Move::Line { feed: b, .. }) = (m, w) {
                assert_eq!(a, b);
            }
        }
        // By a corner: straight out from it.
        let q = made(&path(43.0, 28.8, 1.0), true).moves[0].to();
        assert!(
            (dist2([q[0], q[1]], [40.0, 25.0]) - 5.01).abs() < 1e-9,
            "{q:?}"
        );
        assert_eq!(made(&over, false).moves, over.moves);
        for (x, y, z) in [(-5.0, 12.0, 1.0), (-3.0, 12.0, 1.0), (9.0, 12.0, 1.0)] {
            let p = path(x, y, z);
            assert_eq!(made(&p, true).moves, p.moves, "{x} {y}");
        }
        let mut hop = path(-4.8, 12.0, 1.0);
        hop.moves.splice(0..2, [line(-4.8, 12.0, -3.0, 1000.0)]);
        assert_eq!(made(&hop, true).moves, hop.moves);
    }

    /// Where a wide cutting radius leaves no plan within the load, half of
    /// it is taken, and told; nothing is told of the tries given up, and
    /// no other refusal is tried again.
    #[test]
    fn a_smaller_cutting_radius_is_taken_and_told_where_the_load_needs_it() {
        let wide = Adaptive {
            min_cutting_radius: 3.0,
            ..Default::default()
        };
        let made_up_to = |most: f64, why: &'static str| {
            let left = Left::default();
            let tried = std::cell::RefCell::new(Vec::new());
            let made = with_radius(&wide, 10.0, &left, |a, told| {
                tried.borrow_mut().push(a.min_cutting_radius);
                told.add([a.min_cutting_radius, 0.0, 0.0]);
                match a.min_cutting_radius <= most {
                    true => Ok(Toolpath::default()),
                    false => Err(CamError::new(why)),
                }
            });
            let places: Vec<f64> = left.places(0.1).iter().map(|p| p[0]).collect();
            (made.is_ok(), tried.into_inner(), left.radius(), places)
        };
        assert_eq!(
            made_up_to(3.0, OVERLOADED),
            (true, vec![3.0], None, vec![3.0])
        );
        assert_eq!(
            made_up_to(1.5, OVERLOADED),
            (true, vec![3.0, 1.5], Some(1.5), vec![1.5])
        );
        // Twice at most, then refused as asked for.
        assert_eq!(
            made_up_to(0.1, OVERLOADED),
            (false, vec![3.0, 1.5, 0.75], None, vec![3.0])
        );
        assert_eq!(
            made_up_to(1.5, "The tool does not fit."),
            (false, vec![3.0], None, vec![3.0])
        );
    }

    /// A pocket refused at the default engagement, with the words that ask
    /// for more, is cleared once the limit is raised, and within the
    /// raised limit (mitcad#2824, GitHub mitcad/Mitcad#880: Adaptive
    /// Clearing's panel now sets the limit). The reported case first: a
    /// 40 x 30 pocket 6 deep with a 10 x 10 island whose long sides leave
    /// a 10 mm flat end mill exactly its diameter, entered by a plunge as
    /// the operation's default is. The limits tried go up until one clears
    /// the pocket; one case must be cleared so. The same at a 6 mm tool's
    /// scale runs the same code, so it is tried only where the reported
    /// one was not cleared (mitcad#6058).
    #[test]
    fn a_pocket_refused_at_the_default_engagement_is_cleared_with_more() {
        const REFUSED: &str = "The pocket cannot be cleared within the maximum engagement; allow more engagement or clear it with offset loops.";
        let island_pocket = |scale: f64| {
            Region::new(
                Contour::rectangle([0.0, 0.0], [40.0 * scale, 30.0 * scale]),
                vec![Contour::rectangle(
                    [15.0 * scale, 10.0 * scale],
                    [25.0 * scale, 20.0 * scale],
                )],
            )
        };
        let cases = [(10.0, island_pocket(1.0)), (6.0, island_pocket(0.6))];
        let mut cleared = Vec::new();
        for (diameter, region) in cases {
            let tool = Tool::flat_end_mill(1, diameter);
            let mut o = pocket_op(region.clone(), 45.0);
            o.entry = Entry::Plunge;
            o.depths = Depths {
                top: 0.0,
                bottom: -6.0 * diameter / 10.0,
                step_down: diameter,
            };
            let floor = o.depths.bottom;
            match adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap()) {
                Err(e) => assert_eq!(e.message, REFUSED, "{diameter} mm"),
                Ok(_) => continue,
            }
            for limit in [60.0, 90.0, 120.0, 150.0, 175.0] {
                let a = Adaptive {
                    max_engagement: limit,
                    ..Default::default()
                };
                o.adaptive = Some(a);
                let Ok(p) = adaptive_pocket(&o, &tool, &a) else {
                    continue;
                };
                let measured = engagement(&p, &region, tool.radius(), floor).unwrap();
                assert!(
                    measured <= within_limit(limit, tool.radius()),
                    "{diameter} mm at {limit}: engagement {measured}"
                );
                assert_no_gouge(&region, tool.radius(), &p, 0.0);
                cleared.push((diameter, limit, measured));
                break;
            }
            if !cleared.is_empty() {
                break;
            }
        }
        assert!(
            !cleared.is_empty(),
            "no pocket refused at 45 degrees was cleared with a higher limit"
        );
    }

    /// A stretch of the measure ends where the tool goes up: two cuts
    /// with a lift between them measure as each does alone (the first
    /// stretch of the second counted once it is a radius long), never as
    /// the end of one and the start of the other together.
    #[test]
    fn a_stretch_of_the_measure_never_spans_a_lift() {
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 20.0]), vec![]);
        let first = |b: &mut PathBuilder| {
            b.rapid([-5.0, -2.5, 5.0]);
            b.line([-5.0, -2.5, -4.0], 300.0);
            b.line([45.0, -2.5, -4.0], 1500.0);
        };
        let second = |b: &mut PathBuilder| {
            b.rapid([45.0, 22.5, 5.0]);
            b.line([45.0, 22.5, -4.0], 300.0);
            b.line([-5.0, 22.5, -4.0], 1500.0);
        };
        let trace = |parts: &[&dyn Fn(&mut PathBuilder)]| {
            let mut b = PathBuilder::new();
            for part in parts {
                part(&mut b);
            }
            engagement_trace(&b.finish(), &region, 3.0, -4.0)
                .unwrap()
                .into_iter()
                .map(|(p, e, _)| (p, e))
                .collect::<Vec<_>>()
        };
        let both = trace(&[&first, &second]);
        let mut apart = trace(&[&first]);
        apart.extend(trace(&[&second]));
        assert!(!apart.is_empty());
        assert_eq!(both, apart);
    }

    /// From a plunge, the spiral opening the middle is measured as the
    /// fronts are and grows slower where it would go over the limit: at a
    /// low engagement it went over on its own (21.0 degrees for an 8 mm
    /// tool at 20 here; 40 of 45 such pockets of 6 to 16 mm tools at 15 to
    /// 24 degrees), so the pocket was not cleared on the first try and took
    /// several times as long, or was refused.
    #[test]
    fn a_pocket_entered_by_a_plunge_at_a_low_engagement_is_cleared_on_the_first_try() {
        let tool = Tool::flat_end_mill(1, 8.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 40.0]), vec![]);
        let mut op = pocket_op(region.clone(), 20.0);
        op.entry = Entry::Plunge;
        let a = op.adaptive.unwrap();
        let room = Room::of(&op, &tool);
        let r = tool.radius();
        let fits = |c: [f64; 2], radius: f64| pocket_fits(room.region, room.clear, c, radius);
        let space = EntrySpace {
            helix_fits: &fits,
            min_ramp: r,
            max_helix_step: None,
        };
        let cuts = Cuts {
            heights: op.heights,
            cutting: op.cutting,
            entry: op.entry,
            space: &space,
            ramp_clearance: 0.0,
            radius: r,
            lift: 0.0,
        };
        let levels = op.depths.levels().unwrap();
        let floor = Floor {
            cuts: &cuts,
            top: op.depths.top,
            z: levels[0],
            limit: a.max_engagement - 0.01,
            air: None,
            both_ways: false,
            lifts: false,
            // The rings' entry (the walk measures each step and its plan
            // is checked as a whole: see the next test).
            walk: false,
            smooth: false,
            wave: false,
            ease: &[],
            rest: false,
            line: None,
        };
        let (runs, _) = plan_pocket(
            &op,
            &tool,
            room,
            a.radial_depth(r) * 0.9,
            &floor,
            Start::Middle,
        )
        .unwrap();
        let p = emit(&runs, &levels, op.depths.top, &cuts);
        let e = engagement(&p, &region, r, -4.0).unwrap();
        assert!(e <= 20.0, "engagement {e}");
        assert_cleared(&region, &tool, &p, -4.0);
        assert_no_gouge(&region, r, &p, 0.0);
    }

    /// A pocket walked at a low engagement (where a cell of the grid is
    /// much of the depth) keeps to the limit, with the allowance.
    #[test]
    fn a_pocket_walked_at_a_low_engagement_keeps_to_the_limit() {
        let tool = Tool::flat_end_mill(1, 8.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 40.0]), vec![]);
        let mut op = pocket_op(region.clone(), 20.0);
        op.entry = Entry::Plunge;
        let p = adaptive_pocket(&op, &tool, op.adaptive.as_ref().unwrap()).unwrap();
        let r = tool.radius();
        let e = engagement(&p, &region, r, -4.0).unwrap();
        assert!(e <= within_limit(20.0, r), "engagement {e}");
        assert!(
            e > 15.0,
            "engagement {e}: the walk cut well under the limit"
        );
        assert_cleared(&region, &tool, &p, -4.0);
        assert_no_gouge(&region, r, &p, 0.0);
    }

    /// The sharp turns of a path where the tool stays down at `z`: the way
    /// changing by more than 60 degrees from one move to the next (an arc
    /// taken by its tangents at both ends).
    fn sharp_turns(p: &Toolpath, z: f64) -> usize {
        let mut sharp = 0;
        let mut prev: Option<[f64; 2]> = None;
        let mut at = [0.0f64; 3];
        for m in &p.moves {
            let to = m.to();
            let floor = (to[2] - z).abs() < 1e-9 && (at[2] - z).abs() < 1e-9;
            let d = dist2([at[0], at[1]], [to[0], to[1]]);
            let ends = match m {
                Move::Arc { center, ccw, .. } if floor => {
                    let tangent = |p: [f64; 3]| {
                        let r = [p[0] - center[0], p[1] - center[1]];
                        let n = r[0].hypot(r[1]);
                        if *ccw {
                            [-r[1] / n, r[0] / n]
                        } else {
                            [r[1] / n, -r[0] / n]
                        }
                    };
                    Some((tangent(at), tangent(to)))
                }
                _ if floor && d > 1e-9 => {
                    let v = [(to[0] - at[0]) / d, (to[1] - at[1]) / d];
                    Some((v, v))
                }
                _ => None,
            };
            if let (Some(a), Some((b, _))) = (prev, ends)
                && a[0] * b[0] + a[1] * b[1] < 0.5
            {
                sharp += 1;
            }
            prev = if floor {
                ends.map(|e| e.1).or(prev)
            } else {
                None
            };
            at = to;
        }
        sharp
    }

    /// Which plan a pocket gets goes by its size: the rings where it is
    /// closed and nowhere wider than 2.2 times the tool, else the walk,
    /// also where the other would be the quicker.
    #[test]
    fn a_pocket_little_wider_than_the_tool_is_cleared_by_the_rings() {
        let tool = Tool::flat_end_mill(1, 10.0);
        let square = |side: f64| Region::new(Contour::rectangle([0.0, 0.0], [side, side]), vec![]);
        for (side, rings) in [(18.0, true), (22.0, true), (23.0, false), (40.0, false)] {
            let o = pocket_op(square(side), 53.0);
            assert_eq!(little_wider(&o, &tool), rings, "{side}");
            let a = o.adaptive.as_ref().unwrap();
            let made = adaptive_pocket(&o, &tool, a).unwrap();
            walk::force(Some(false));
            let by_rings = adaptive_pocket(&o, &tool, a).unwrap();
            walk::force(None);
            assert_eq!(made.moves == by_rings.moves, rings, "{side}");
        }
        // An L whose arms are narrow is wider at its corner.
        let l = [
            [0.0, 0.0],
            [60.0, 0.0],
            [60.0, 21.0],
            [21.0, 21.0],
            [21.0, 60.0],
            [0.0, 60.0],
        ];
        let l = Contour::closed(l.iter().map(|p| Vertex::line(p[0], p[1])).collect());
        assert!(!little_wider(
            &pocket_op(Region::new(l, vec![]), 53.0),
            &tool
        ));
        // The stock left at the walls narrows it.
        let mut o = pocket_op(square(23.0), 53.0);
        o.stock_to_leave = 0.5;
        assert!(little_wider(&o, &tool));
    }

    /// Transition Type Smooth: the tool goes from cut to cut in
    /// arcs tangent to both, so where it stays down it turns sharply far
    /// less often (the turns left are the cuts' own, where a front meets
    /// a wall or an island), still within the engagement, clearing the
    /// pocket without touching its walls. Left out it is the straight
    /// line older designs cut, and only "smooth" is written.
    #[test]
    fn a_smooth_transition_joins_the_cuts_in_tangent_arcs() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let island = Contour::circle([20.0, 12.0], 4.0);
        for region in [
            Region::new(Contour::rectangle([0.0, 0.0], [50.0, 30.0]), vec![]),
            Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![island]),
        ] {
            let straight = pocket_op(region.clone(), 45.0);
            let mut smooth = straight.clone();
            smooth.adaptive.as_mut().unwrap().transition_type = TransitionType::Smooth;
            // Walked and by the rings alone, each against the same
            // way with straight lines.
            for walked in [true, false] {
                walk::force(Some(walked));
                let a =
                    adaptive_pocket(&straight, &tool, straight.adaptive.as_ref().unwrap()).unwrap();
                let b = adaptive_pocket(&smooth, &tool, smooth.adaptive.as_ref().unwrap()).unwrap();
                walk::force(None);
                let e = engagement(&b, &region, 3.0, -4.0).unwrap();
                assert!(e <= within_limit(45.0, 3.0), "engagement {e}");
                assert_cleared(&region, &tool, &b, -4.0);
                assert_no_gouge(&region, 3.0, &b, 0.0);
                let (sa, sb) = (sharp_turns(&a, -4.0), sharp_turns(&b, -4.0));
                assert!(
                    sb * 10 < sa * 6,
                    "walked {walked}: {sb} sharp turns smooth, {sa} straight"
                );
                // A little longer for it: the arcs go round, and the walk's
                // cuts come in aimed (more, shorter passes: 3 % on the bench,
                // 12 % in this small pocket); 27 % with the bend before the
                // walls, on by default.
                assert!(
                    b.cut_length() < a.cut_length() * 1.3,
                    "walked {walked}: {} smooth, {} straight",
                    b.cut_length(),
                    a.cut_length()
                );
            }
        }
        let json = |a: Adaptive| serde_json::to_value(a).unwrap();
        assert_eq!(
            json(Adaptive::default()),
            serde_json::json!({"max_engagement": 45.0})
        );
        let smooth = Adaptive {
            transition_type: TransitionType::Smooth,
            ..Default::default()
        };
        assert_eq!(json(smooth)["transition_type"], "smooth");
        let read: Adaptive =
            serde_json::from_value(serde_json::json!({"transition_type": "smooth"})).unwrap();
        assert_eq!(read, smooth);
    }

    /// Stock Contours with adaptive clearing: the ground round a
    /// boss cleared out to the stock from outside it in. Each depth starts
    /// with the tool clear of the stock (no helix down into it), the
    /// fronts grow in from there within the engagement, the ground is
    /// cleared and the boss untouched, and no loop runs round in the air.
    /// Where the tool goes up between fronts it comes down again on a cut
    /// already made at that depth, never onto material.
    #[test]
    fn stock_contours_clears_round_a_boss_from_outside_the_stock_in() {
        const STOCK: [[f64; 2]; 2] = [[0.0, 0.0], [60.0, 40.0]];
        let tool = Tool::flat_end_mill(1, 6.0);
        let r = tool.radius();
        let boss = Contour::rectangle([20.0, 15.0], [40.0, 25.0]);
        let second = Contour::rectangle([46.0, 26.0], [54.0, 34.0]);
        let [flo, fhi] = super::super::pocket_outside::far_box(STOCK, r);
        let mut o = pocket_op(
            Region::new(
                Contour::rectangle(flo, fhi),
                vec![boss.clone(), second.clone()],
            ),
            45.0,
        );
        o.entry = Entry::Plunge;
        o.depths.step_down = 2.0;
        o.finish.stock_contours = Some(STOCK);
        o.adaptive.as_mut().unwrap().transition_type = TransitionType::Smooth;
        let p = super::super::pocket::pocket(&o, &tool).unwrap();
        let material = Region::new(
            Contour::rectangle(STOCK[0], STOCK[1]),
            vec![boss.clone(), second.clone()],
        );
        let e = engagement(&p, &material, r, -2.0).unwrap();
        // Replayed at the first depth: nothing under the tool where it
        // comes down to it.
        let mut sim = Sim::new(&material, r, -2.0, false).unwrap();
        let mut from: Option<[f64; 3]> = None;
        let mut downs = 0;
        for m in &p.moves {
            let to = m.to();
            if let Some(f) = from {
                if to[2] < f[2] - 1e-9 && (to[2] + 2.0).abs() < 1e-9 {
                    downs += 1;
                    let left = (0..sim.nx * sim.ny)
                        .filter(|&n| sim.mat[n])
                        .filter(|&n| {
                            let c = sim.center(n % sim.nx, n / sim.nx);
                            dist2(c, [to[0], to[1]]) < r - 2.0 * sim.hm
                        })
                        .count();
                    assert_eq!(left, 0, "down onto material at {to:?}");
                }
                sim.feed(f, m);
            }
            from = Some(to);
        }
        assert!(downs >= 1);
        assert!(e <= within_limit(45.0, r), "engagement {e}");
        assert_cleared(&material, &tool, &p, -4.0);
        let clear_of_stock = |q: [f64; 3]| {
            q[0] <= STOCK[0][0] - r
                || q[0] >= STOCK[1][0] + r
                || q[1] <= STOCK[0][1] - r
                || q[1] >= STOCK[1][1] + r
        };
        let mut at = [0.0, 0.0, 100.0];
        let mut first_down = Vec::new();
        let mut levels_started = Vec::new();
        for m in &p.moves {
            let to = m.to();
            // The first way down to each floor: clear of the stock.
            if to[2] < at[2] - 1e-9 && to[2] < 0.0 && !levels_started.contains(&to[2].to_bits()) {
                levels_started.push(to[2].to_bits());
                first_down.push(at);
                assert!(clear_of_stock(at), "first way down to {} at {at:?}", to[2]);
            }
            // Never into a boss.
            if to[2] < 0.0 {
                let d = boss
                    .distance_to([to[0], to[1]])
                    .min(second.distance_to([to[0], to[1]]));
                assert!(d >= r - 1e-6, "into the boss at {to:?}");
            }
            assert!(
                !matches!(m, Move::Arc { to, .. } if to[2] < at[2] - 1e-9),
                "a helix"
            );
            at = to;
        }
        assert_eq!(levels_started.len(), 2, "two depths");
        // No loop round the stock in the air: the tool stays within a
        // radius and a bit of the stock.
        let reach = r + super::super::pocket_outside::OUTSIDE + r + 0.1;
        assert!(p.moves.iter().all(|m| {
            let q = m.to();
            q[0] > STOCK[0][0] - reach
                && q[0] < STOCK[1][0] + reach
                && q[1] > STOCK[0][1] - reach
                && q[1] < STOCK[1][1] + reach
        }));
    }

    /// Stock Contours at a large engagement (the user's T217 bar: Optimal
    /// Load 3 mm on a 5 mm tool, 101 degrees): the fronts of an open
    /// pocket still grow from outside the stock. The margin the fronts keep off the room's edge
    /// grows with the step, and had taken the whole band outside the
    /// stock, so the fronts started from a plunge in the middle (refused).
    #[test]
    fn stock_contours_at_a_large_engagement_still_comes_in_from_outside() {
        const STOCK: [[f64; 2]; 2] = [[0.0, 0.0], [60.0, 40.0]];
        let tool = Tool::flat_end_mill(1, 6.0);
        let r = tool.radius();
        // An open pocket: the part's wall at X40, open on the other sides.
        let [flo, fhi] = super::super::pocket_outside::far_box(STOCK, r);
        for engagement_limit in [100.0, 120.0] {
            let mut o = pocket_op(
                Region::new(Contour::rectangle(flo, [40.0, fhi[1]]), vec![]),
                engagement_limit,
            );
            o.entry = Entry::Plunge;
            o.finish.stock_contours = Some(STOCK);
            let p = super::super::pocket::pocket(&o, &tool)
                .unwrap_or_else(|e| panic!("{engagement_limit}: {}", e.message));
            let material = Region::new(Contour::rectangle(STOCK[0], [40.0, STOCK[1][1]]), vec![]);
            let e = engagement(&p, &material, r, -4.0).unwrap();
            assert!(e <= engagement_limit, "engagement {e}");
            let first_down = p
                .moves
                .windows(2)
                .find(|w| w[1].to()[2] < w[0].to()[2] - 1e-9 && w[1].to()[2] < 0.0)
                .map(|w| w[0].to())
                .unwrap();
            assert!(
                first_down[0] <= STOCK[0][0] - r
                    || first_down[0] >= STOCK[1][0] + r
                    || first_down[1] <= STOCK[0][1] - r
                    || first_down[1] >= STOCK[1][1] + r,
                "{engagement_limit}: first way down at {first_down:?}"
            );
        }
    }

    /// Stock Contours' areas are entered from outside the stock, with no
    /// helix (GitHub #1254): a Minimum Ramp Diameter no helix there could
    /// meet refuses nothing, and the toolpath is the one without it.
    #[test]
    fn stock_contours_need_no_minimum_ramp_diameter() {
        const STOCK: [[f64; 2]; 2] = [[0.0, 0.0], [60.0, 40.0]];
        let tool = Tool::flat_end_mill(1, 6.0);
        let [flo, fhi] = super::super::pocket_outside::far_box(STOCK, tool.radius());
        let boss = Contour::rectangle([20.0, 15.0], [40.0, 25.0]);
        let path = |min: Option<f64>| {
            let mut o = pocket_op(
                Region::new(Contour::rectangle(flo, fhi), vec![boss.clone()]),
                45.0,
            );
            o.entry = Entry::Helix {
                radius: 10.0,
                angle: 3.0,
            };
            o.finish.stock_contours = Some(STOCK);
            o.adaptive.as_mut().unwrap().min_ramp_diameter = min;
            super::super::pocket::pocket(&o, &tool).unwrap_or_else(|e| panic!("{}", e.message))
        };
        assert_eq!(path(Some(20.0)).moves, path(None).moves);
    }

    /// The check behind Stock Contours: a way down onto material not cut
    /// yet at the floor is found, one onto ground cut there or clear of
    /// the material is not.
    #[test]
    fn a_way_down_onto_material_is_found() {
        let material = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 20.0]), vec![]);
        let path = |downs: &[[f64; 2]]| {
            let mut b = PathBuilder::new();
            // A cut along the bottom edge first.
            b.rapid([-5.0, 1.0, 5.0]);
            b.line([-5.0, 1.0, -4.0], 300.0);
            b.line([45.0, 1.0, -4.0], 1000.0);
            for d in downs {
                b.rapid([d[0], d[1], 5.0]);
                b.line([d[0], d[1], -4.0], 300.0);
            }
            b.finish()
        };
        assert_eq!(
            down_onto_material(&path(&[[20.0, 1.0], [-5.0, 15.0]]), &material, 3.0, -4.0),
            None
        );
        assert_eq!(
            down_onto_material(&path(&[[20.0, 1.0], [20.0, 10.0]]), &material, 3.0, -4.0),
            Some([20.0, 10.0])
        );
    }

    /// Stock Offset with Stock Contours: the tool comes down that
    /// much farther outside the stock, the Pocket's and adaptive
    /// clearing's alike.
    #[test]
    fn a_stock_offset_comes_down_farther_outside_the_stock() {
        const STOCK: [[f64; 2]; 2] = [[0.0, 0.0], [60.0, 40.0]];
        let tool = Tool::flat_end_mill(1, 6.0);
        let r = tool.radius();
        let boss = Contour::rectangle([20.0, 15.0], [40.0, 25.0]);
        for adaptive in [true, false] {
            for offset in [None, Some(5.0)] {
                let [flo, fhi] = super::super::pocket_outside::far_box(STOCK, r + 5.0);
                let mut o = pocket_op(
                    Region::new(Contour::rectangle(flo, fhi), vec![boss.clone()]),
                    45.0,
                );
                if !adaptive {
                    o.adaptive = None;
                }
                o.entry = Entry::Plunge;
                o.finish.stock_contours = Some(STOCK);
                o.finish.stock_offset = offset;
                let p = super::super::pocket::pocket(&o, &tool).unwrap();
                let clear = r + offset.unwrap_or(0.0);
                // Each depth's first way down (an adaptive lift later
                // comes down on ground cut at that depth).
                let mut at = [0.0, 0.0, 100.0];
                let mut floors: Vec<u64> = Vec::new();
                let mut downs = 0;
                for m in &p.moves {
                    let to = m.to();
                    if !matches!(m, Move::Rapid { .. })
                        && to[2] < at[2] - 1e-9
                        && !floors.contains(&to[2].to_bits())
                    {
                        floors.push(to[2].to_bits());
                        downs += 1;
                        let out = (STOCK[0][0] - to[0])
                            .max(to[0] - STOCK[1][0])
                            .max(STOCK[0][1] - to[1])
                            .max(to[1] - STOCK[1][1]);
                        assert!(
                            out >= clear - 1e-6,
                            "{adaptive} {offset:?}: down {out} outside at {to:?}"
                        );
                    }
                    at = to;
                }
                assert!(downs >= 1);
            }
        }
        let mut o = pocket_op(
            Region::new(
                Contour::rectangle([-100.0, -100.0], [160.0, 140.0]),
                vec![boss],
            ),
            45.0,
        );
        o.finish.stock_contours = Some(STOCK);
        o.finish.stock_offset = Some(-1.0);
        assert!(super::super::pocket::pocket(&o, &tool).is_err());
    }

    /// The stock may be larger than its box by the Stock Offset: what is
    /// there is cut within the load as well, not in one go with the skin of
    /// the box (0.8 mm here, 3.8 mm with the offset).
    #[test]
    fn a_stock_offset_is_cut_within_the_load() {
        const STOCK: [[f64; 2]; 2] = [[-0.8, -0.8], [40.8, 40.8]];
        let tool = Tool::flat_end_mill(1, 10.0);
        let r = tool.radius();
        // 1 mm wide.
        let load = engagement_of_depth(1.0, r);
        let boss = Contour::rectangle([0.0, 0.0], [40.0, 40.0]);
        let [flo, fhi] = super::super::pocket_outside::far_box(STOCK, r + 3.0);
        let mut o = pocket_op(
            Region::new(Contour::rectangle(flo, fhi), vec![boss.clone()]),
            load,
        );
        o.entry = Entry::Plunge;
        o.finish.stock_contours = Some(STOCK);
        o.finish.stock_offset = Some(3.0);
        let p = super::super::pocket::pocket(&o, &tool).unwrap();
        let larger = Region::new(Contour::rectangle([-3.8, -3.8], [43.8, 43.8]), vec![boss]);
        let e = engagement(&p, &larger, r, -4.0).unwrap();
        assert!(e > 0.0 && e <= within_limit(load, r), "engagement {e}");
        // The larger stock round the boss, narrower than the tool: a point
        // of it is cleared where the tool came within its radius.
        let ways = floor_points(&p, -4.0);
        let mut checked = 0;
        for i in 0..=95 {
            for j in 0..=95 {
                let q = [f64::from(i) * 0.5 - 3.75, f64::from(j) * 0.5 - 3.75];
                let on_boss = q.iter().all(|&v| (-0.2..=40.2).contains(&v));
                if on_boss {
                    continue;
                }
                checked += 1;
                assert!(
                    ways.iter()
                        .any(|w| (w[0] - q[0]).hypot(w[1] - q[1]) <= r + 1e-6),
                    "material left at {q:?}"
                );
            }
        }
        assert!(checked > 0);
    }

    /// Stock Contours where the open side is on the stock's edge: the
    /// open side run out along that edge, a rounding off it at each end,
    /// leaves slivers with no width when cut to the stock, which are no
    /// part of the area (it was refused as falling apart). The pocket is
    /// cleared from outside the stock within the engagement.
    #[test]
    fn stock_contours_with_the_open_side_on_the_stock_edge_is_one_area() {
        const STOCK: [[f64; 2]; 2] = [[0.0, 0.0], [60.0, 40.0]];
        let tool = Tool::flat_end_mill(1, 6.0);
        let r = tool.radius();
        let outer = Contour::closed(vec![
            Vertex::new(60.0, 30.0, 0.0),
            Vertex::new(10.0, 30.0, 0.0),
            Vertex::new(10.0, 10.0, 0.0),
            Vertex::new(60.0, 10.0, 0.0),
            Vertex::new(59.99999999999999, -100.0, 0.0),
            Vertex::new(200.0, -100.0, 0.0),
            Vertex::new(200.0, 140.0, 0.0),
            Vertex::new(60.00000000000003, 140.0, 0.0),
        ]);
        let mut o = pocket_op(Region::new(outer, vec![]), 45.0);
        o.entry = Entry::Plunge;
        o.depths.step_down = 2.0;
        o.finish.stock_contours = Some(STOCK);
        let p = super::super::pocket::pocket(&o, &tool).unwrap();
        let material = Region::new(Contour::rectangle([10.0, 10.0], [60.0, 30.0]), vec![]);
        let e = engagement(&p, &material, r, -2.0).unwrap();
        assert!(e <= within_limit(45.0, r), "engagement {e}");
        assert_cleared(&material, &tool, &p, -4.0);
    }

    /// From the open sides: a pocket open on the stock's edge (its outline
    /// run out past it) is cleared from the air in: every way down is
    /// outside the stock, within the engagement, all cleared. With a part
    /// behind a neck narrower than the tool (no way in from the air) there
    /// is no plan from the open sides.
    #[test]
    fn a_pocket_open_on_the_stock_edge_is_cleared_from_the_air() {
        const STOCK: [[f64; 2]; 2] = [[0.0, 0.0], [60.0, 40.0]];
        let tool = Tool::flat_end_mill(1, 6.0);
        let r = tool.radius();
        let open = Contour::closed(vec![
            Vertex::new(200.0, 30.0, 0.0),
            Vertex::new(30.0, 30.0, 0.0),
            Vertex::new(30.0, 10.0, 0.0),
            Vertex::new(200.0, 10.0, 0.0),
        ]);
        let mut o = pocket_op(Region::new(open, vec![]), 45.0);
        o.depths.step_down = 2.0;
        o.finish.stock_contours = Some(STOCK);
        let p = adaptive_open_sides(&o, &tool)
            .unwrap()
            .expect("open to the air");
        let mut at = [0.0, 0.0, f64::INFINITY];
        let mut downs = 0;
        for m in &p.moves {
            let to = m.to();
            if !matches!(m, Move::Rapid { .. }) && to[2] < at[2] - 1e-9 && to[2] < -1e-9 {
                downs += 1;
                assert!(to[0] >= STOCK[1][0] + r, "down in the stock at {to:?}");
            }
            at = to;
        }
        assert!(downs >= 2, "{downs} ways down");
        let material = Region::new(Contour::rectangle([30.0, 10.0], [60.0, 30.0]), vec![]);
        let e = engagement(&p, &material, r, -2.0).unwrap();
        assert!(e <= within_limit(45.0, r), "engagement {e}");
        assert_cleared(&material, &tool, &p, -4.0);
        // A pocket X5 to 25 behind a neck 4 wide (Y18 to 22) from it.
        let necked = Contour::closed(vec![
            Vertex::new(200.0, 30.0, 0.0),
            Vertex::new(30.0, 30.0, 0.0),
            Vertex::new(30.0, 22.0, 0.0),
            Vertex::new(25.0, 22.0, 0.0),
            Vertex::new(25.0, 30.0, 0.0),
            Vertex::new(5.0, 30.0, 0.0),
            Vertex::new(5.0, 10.0, 0.0),
            Vertex::new(25.0, 10.0, 0.0),
            Vertex::new(25.0, 18.0, 0.0),
            Vertex::new(30.0, 18.0, 0.0),
            Vertex::new(30.0, 10.0, 0.0),
            Vertex::new(200.0, 10.0, 0.0),
        ]);
        o.region = Region::new(necked, vec![]);
        assert!(adaptive_open_sides(&o, &tool).unwrap().is_none());
    }

    /// Minimum Cutting Radius: the tool's center never turns
    /// tighter than the radius in an inside corner. In a square-cornered
    /// pocket (with and without an island) it keeps a corner's arc away
    /// from each corner (√2·(r + R) − R from it, against √2·r without),
    /// clears everything else within the engagement without touching the
    /// walls, turns sharply less often at the floor, and leaves the
    /// corners' material for another operation. 0 is the path older
    /// designs cut (and is not written); too large a radius and a
    /// negative one are refused in words.
    /// No-Engagement Feedrate: the ways from cut to cut where the
    /// tool stays down go at it only where they cut nothing (replayed: the
    /// material is the same before and after each such move); the path is
    /// otherwise the same move for move; left out, nothing changes and it
    /// is not written; 0 or less is refused.
    #[test]
    fn the_no_engagement_feedrate_is_only_on_ways_that_cut_nothing() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let r = tool.radius();
        let island = Contour::circle([20.0, 12.0], 4.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![island]);
        for transition in [TransitionType::StraightLine, TransitionType::Smooth] {
            let mut slow = pocket_op(region.clone(), 45.0);
            slow.adaptive.as_mut().unwrap().transition_type = transition;
            let mut fast = slow.clone();
            fast.adaptive.as_mut().unwrap().no_engagement_feed = Some(4000.0);
            let a = adaptive_pocket(&slow, &tool, slow.adaptive.as_ref().unwrap()).unwrap();
            let b = adaptive_pocket(&fast, &tool, fast.adaptive.as_ref().unwrap()).unwrap();
            assert_eq!(a.moves.len(), b.moves.len());
            let feed = |m: &Move| match *m {
                Move::Line { feed, .. } | Move::Arc { feed, .. } => feed,
                Move::Rapid { .. } => 0.0,
            };
            let mut quick = 0;
            for (ma, mb) in a.moves.iter().zip(&b.moves) {
                assert_eq!(ma.to(), mb.to());
                if feed(mb) == 4000.0 {
                    quick += 1;
                    assert_eq!(feed(ma), 1500.0, "only cutting-feed moves change");
                } else {
                    assert_eq!(feed(ma), feed(mb));
                }
            }
            assert!(quick > 10, "{transition:?}: {quick} moves at the fast feed");
            let mut sim = Sim::new(&region, r, -4.0, false).unwrap();
            let mut at: Option<[f64; 3]> = None;
            for m in &b.moves {
                if let Some(from) = at {
                    let before = sim.mat.iter().filter(|&&c| c).count();
                    sim.feed(from, m);
                    if feed(m) == 4000.0 {
                        let after = sim.mat.iter().filter(|&&c| c).count();
                        assert_eq!(
                            before,
                            after,
                            "{transition:?}: a fast move cut at {:?}",
                            m.to()
                        );
                    }
                }
                at = Some(m.to());
            }
        }
        let bad = Adaptive {
            no_engagement_feed: Some(0.0),
            ..Default::default()
        };
        assert!(bad.validate().is_err());
        let json = |a: Adaptive| serde_json::to_value(a).unwrap();
        assert_eq!(
            json(Adaptive::default()),
            serde_json::json!({"max_engagement": 45.0})
        );
        let set = Adaptive {
            no_engagement_feed: Some(4000.0),
            ..Default::default()
        };
        assert_eq!(json(set)["no_engagement_feed"], 4000.0);
    }

    /// Direction Both Ways (GitHub #1254): in the 60 x 30 pocket at
    /// 30 degrees the fronts cut from their end back leave far less way at
    /// the floor that cuts nothing, within the engagement, the pocket
    /// cleared and no gouge; off, it is left out of the file.
    /// In development: the walk against the fronts (`cargo test walk_dev --
    /// --nocapture --ignored`).
    #[test]
    #[ignore]
    fn walk_dev_compare() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let r = tool.radius();
        let shapes = [
            (
                "rect 60x30",
                Region::new(Contour::rectangle([0.0, 0.0], [60.0, 30.0]), vec![]),
            ),
            (
                "island",
                Region::new(
                    Contour::rectangle([0.0, 0.0], [70.0, 50.0]),
                    vec![Contour::circle([35.0, 25.0], 10.0)],
                ),
            ),
            (
                "L",
                Region::new(
                    Contour::polygon(&[
                        [0.0, 0.0],
                        [60.0, 0.0],
                        [60.0, 20.0],
                        [20.0, 20.0],
                        [20.0, 60.0],
                        [0.0, 60.0],
                    ]),
                    vec![],
                ),
            ),
        ];
        let only = std::env::var("WALK_ONLY").unwrap_or_default();
        for (name, region) in shapes {
            if !name.contains(only.as_str()) {
                continue;
            }
            for eng in [45.0, 70.0] {
                if std::env::var("WALK_ENG").is_ok_and(|v| v != format!("{eng}")) {
                    continue;
                }
                let o = pocket_op(region.clone(), eng);
                for on in [false, true] {
                    walk::force(Some(on));
                    let t = std::time::Instant::now();
                    let p = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap());
                    let ms = t.elapsed().as_millis();
                    match p {
                        Ok(p) => {
                            let e = engagement(&p, &region, r, -4.0).unwrap();
                            let left = std::panic::catch_unwind(|| {
                                assert_cleared(&region, &tool, &p, -4.0)
                            })
                            .is_ok();
                            let gouge =
                                std::panic::catch_unwind(|| assert_no_gouge(&region, r, &p, 0.0))
                                    .is_ok();
                            eprintln!(
                                "{name:12} {eng:3} {}: {:6.2} min  eng {e:5.1}  lifts {:3}  cleared {left} no-gouge {gouge}  {ms} ms",
                                if on { "walk " } else { "rings" },
                                p.duration(5000.0),
                                lifts(&p, o.heights.retract, -4.0),
                            );
                        }
                        Err(err) => eprintln!("{name:12} {eng:3} {on}: {err}"),
                    }
                }
            }
        }
        walk::force(None);
    }

    #[test]
    fn both_ways_cuts_fronts_back_instead_of_going_back_over_cleared_ground() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let r = tool.radius();
        let region = Region::new(Contour::rectangle([0.0, 0.0], [60.0, 30.0]), vec![]);
        // The length the tool goes at the floor cutting nothing.
        let idle = |p: &Toolpath| {
            let mut sim = Sim::new(&region, r, -4.0, false).unwrap();
            let mut at: Option<[f64; 3]> = None;
            let mut len = 0.0;
            for m in &p.moves {
                if let Some(from) = at {
                    let before = sim.removed;
                    sim.feed(from, m);
                    let to = m.to();
                    if (from[2] + 4.0).abs() < 1e-9
                        && (to[2] + 4.0).abs() < 1e-9
                        && sim.removed == before
                    {
                        len += ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2)).sqrt();
                    }
                }
                at = Some(m.to());
            }
            len
        };
        let mut o = pocket_op(region.clone(), 30.0);
        let one_way = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap()).unwrap();
        o.adaptive.as_mut().unwrap().both_ways = true;
        let both = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap()).unwrap();
        let (a, b) = (idle(&one_way), idle(&both));
        assert!(
            b < 0.7 * a,
            "idle at the floor: one way {a:.0} mm, both ways {b:.0} mm"
        );
        assert!(engagement(&both, &region, r, -4.0).unwrap() <= 30.0);
        assert_cleared(&region, &tool, &both, -4.0);
        assert_no_gouge(&region, r, &both, 0.0);
        // Off, it is left out of the file; on, it is kept.
        let json = |a: Adaptive| serde_json::to_value(a).unwrap();
        assert!(json(Adaptive::default()).get("both_ways").is_none());
        let on = Adaptive {
            both_ways: true,
            ..Default::default()
        };
        assert_eq!(json(on)["both_ways"], true);
    }

    /// Both Ways at 30, 45 and 70 degrees, straight and smooth, with and
    /// without a Lift Height: within the engagement, cleared, no gouge, no
    /// rapid across the stock; only open fronts are cut back, never an
    /// area's first one (after its helix), each reached at the floor; with
    /// a Lift Height no front cut back has a way to it that cuts nothing
    /// (it would be lifted).
    #[test]
    fn both_ways_keeps_to_the_engagement_and_stays_down() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let r = tool.radius();
        let region = Region::new(Contour::rectangle([0.0, 0.0], [60.0, 30.0]), vec![]);
        for limit in [30.0, 45.0, 70.0] {
            for smooth in [false, true] {
                for lift in [0.0, 0.2] {
                    let case = format!("{limit} degrees, smooth {smooth}, lift {lift}");
                    let mut o = pocket_op(region.clone(), limit);
                    let a = o.adaptive.as_mut().unwrap();
                    a.both_ways = true;
                    a.lift_height = lift;
                    if smooth {
                        a.transition_type = TransitionType::Smooth;
                    }
                    let a = o.adaptive.unwrap();
                    let p = adaptive_pocket(&o, &tool, &a).unwrap();
                    let most = engagement(&p, &region, r, -4.0).unwrap();
                    assert!(most <= limit, "{case}: {most}");
                    assert_cleared(&region, &tool, &p, -4.0);
                    assert_no_gouge(&region, r, &p, 0.0);
                    let mut at = [0.0, 0.0, 100.0];
                    for m in &p.moves {
                        let to = m.to();
                        if matches!(m, Move::Rapid { .. })
                            && dist2([at[0], at[1]], [to[0], to[1]]) > 1e-9
                        {
                            assert!(at[2] >= 0.0 && to[2] >= 0.0, "{case}: rapid to {to:?}");
                        }
                        at = to;
                    }
                    // The plan of the first try, as the path is made of it.
                    let room = Room::of(&o, &tool);
                    let fits =
                        |c: [f64; 2], radius: f64| pocket_fits(room.region, room.clear, c, radius);
                    let space = EntrySpace {
                        helix_fits: &fits,
                        min_ramp: r,
                        max_helix_step: None,
                    };
                    let cuts = Cuts {
                        heights: o.heights,
                        cutting: o.cutting,
                        entry: o.entry,
                        space: &space,
                        ramp_clearance: 0.0,
                        radius: r,
                        lift: 0.0,
                    };
                    let floor = Floor {
                        cuts: &cuts,
                        top: 0.0,
                        z: -4.0,
                        limit: limit - 0.01,
                        air: None,
                        both_ways: true,
                        lifts: lift > 0.0,
                        walk: false,
                        smooth: false,
                        wave: false,
                        ease: &[],
                        rest: false,
                        line: None,
                    };
                    let runs = plan_pocket(
                        &o,
                        &tool,
                        room,
                        a.radial_depth(r) * 0.9,
                        &floor,
                        Start::Middle,
                    )
                    .unwrap()
                    .0;
                    let quiet = quiet_links(&runs, -4.0, 0.0, &cuts, (&region).into(), r);
                    for (i, run) in runs.iter().enumerate().filter(|(_, run)| run.back) {
                        assert_eq!(run.link, Link::Feed, "{case}: front {i}");
                        assert!(
                            run.path.end().is_some_and(|e| dist2(e, run.start) > 1e-9),
                            "{case}: a closed ring cut back"
                        );
                        assert!(
                            i > 0 && !matches!(runs[i - 1].link, Link::Helix(_) | Link::Enter),
                            "{case}: an area's first front cut back"
                        );
                        assert!(!(lift > 0.0 && quiet[i]), "{case}: front {i} lifted");
                    }
                    if limit == 30.0 && lift == 0.0 {
                        assert!(runs.iter().any(|run| run.back), "{case}: none cut back");
                    }
                }
            }
        }
    }

    /// Ramp Clearance Height with a zig-zag ramp (GitHub #1254): the
    /// ramp starts that far above the top, at most at the retract height,
    /// and keeps to its angle all the way down; left out, at the top.
    #[test]
    fn a_zig_zag_ramp_starts_at_the_ramp_clearance() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![]);
        let slope = 3f64.to_radians().tan();
        for (clearance, starts) in [(0.0, 0.0), (1.0, 1.0), (5.0, 2.0)] {
            let mut o = pocket_op(region.clone(), 45.0);
            o.entry = Entry::Ramp { angle: 3.0 };
            o.adaptive.as_mut().unwrap().ramp_clearance = clearance;
            let p = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap()).unwrap();
            // The moves going down while going sideways: the ramp's legs.
            let legs: Vec<([f64; 3], [f64; 3])> = p
                .moves
                .windows(2)
                .map(|w| (w[0].to(), w[1].to()))
                .filter(|(a, b)| b[2] < a[2] - 1e-9 && dist2([a[0], a[1]], [b[0], b[1]]) > 1e-9)
                .collect();
            assert!(!legs.is_empty(), "{clearance}");
            assert!(
                (legs[0].0[2] - starts).abs() < 1e-9,
                "{clearance}: {:?}",
                legs[0]
            );
            assert_eq!(legs.last().unwrap().1[2], -4.0);
            for (a, b) in &legs {
                let run = dist2([a[0], a[1]], [b[0], b[1]]);
                assert!(
                    a[2] - b[2] <= run * slope + 1e-9,
                    "{clearance}: {a:?} {b:?}"
                );
            }
            assert!(engagement(&p, &region, 3.0, -4.0).unwrap() <= within_limit(45.0, 3.0));
        }
    }

    /// Lift Height: on the ways that cut nothing the tool goes up
    /// off the floor, over and down again at the plunge feed onto ground
    /// that is cut (replayed: nothing removed going down); the cuts are
    /// the same; with or without the No-Engagement Feedrate (without it
    /// the lifted ways go at the cutting feed); left out it is not
    /// written; less than 0 is refused.
    #[test]
    fn a_lift_height_lifts_the_ways_that_cut_nothing() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let r = tool.radius();
        let island = Contour::circle([20.0, 12.0], 4.0);
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![island]);
        for fast in [Some(4000.0), None] {
            let mut o = pocket_op(region.clone(), 45.0);
            o.adaptive.as_mut().unwrap().transition_type = TransitionType::Smooth;
            let plain = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap()).unwrap();
            let a = o.adaptive.as_mut().unwrap();
            a.no_engagement_feed = fast;
            a.lift_height = 0.2;
            let p = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap()).unwrap();
            let lifted = p
                .moves
                .iter()
                .filter(|m| (m.to()[2] + 3.8).abs() < 1e-9)
                .count();
            assert!(lifted > 10, "{fast:?}: {lifted} lifted moves");
            let feed = |m: &Move| match *m {
                Move::Line { feed, .. } | Move::Arc { feed, .. } => feed,
                Move::Rapid { .. } => 0.0,
            };
            for m in p.moves.iter().filter(|m| (m.to()[2] + 3.8).abs() < 1e-9) {
                assert_eq!(feed(m), fast.unwrap_or(1500.0));
            }
            // The cuts at the floor are the same as without the lift.
            let floor = |t: &Toolpath| {
                t.moves
                    .iter()
                    .filter(|m| (m.to()[2] + 4.0).abs() < 1e-9 && feed(m) == 1500.0)
                    .map(|m| m.to())
                    .collect::<Vec<_>>()
            };
            let (fp, fq) = (floor(&plain), floor(&p));
            assert!(fq.iter().all(|q| fp.contains(q)));
            // Replayed: going down from the lift removes nothing.
            let mut sim = Sim::new(&region, r, -4.0, false).unwrap();
            let mut at: Option<[f64; 3]> = None;
            let mut downs = 0;
            for m in &p.moves {
                if let Some(from) = at {
                    let before = sim.removed;
                    sim.feed(from, m);
                    if (from[2] + 3.8).abs() < 1e-9 && (m.to()[2] + 4.0).abs() < 1e-9 {
                        downs += 1;
                        assert_eq!(feed(m), 300.0, "down at the plunge feed");
                        assert_eq!(sim.removed, before, "down onto material at {:?}", m.to());
                    }
                }
                at = Some(m.to());
            }
            assert!(downs > 3);
            assert!(engagement(&p, &region, r, -4.0).unwrap() <= within_limit(45.0, r));
            assert_no_gouge(&region, r, &p, 0.0);
        }
        let bad = Adaptive {
            lift_height: -0.1,
            ..Default::default()
        };
        assert!(bad.validate().is_err());
        let json = |a: Adaptive| serde_json::to_value(a).unwrap();
        assert_eq!(
            json(Adaptive::default()),
            serde_json::json!({"max_engagement": 45.0})
        );
        let set = Adaptive {
            lift_height: 0.2,
            ..Default::default()
        };
        assert_eq!(json(set)["lift_height"], 0.2);
    }

    /// A slot a little wider than the tool off a pocket is cleared at a
    /// large engagement as at a small one, within it, without touching
    /// the walls (the fronts kept two grid steps off the walls, a margin
    /// that grew with the engagement: at 90 degrees a 6 mm tool refused
    /// slots of 6.5 and 7 mm it cleared at 45, and 6.2 at both).
    #[test]
    fn a_slot_a_little_wider_than_the_tool_is_cleared_at_any_engagement() {
        let tool = Tool::flat_end_mill(1, 6.0);
        for w in [6.2, 6.5, 7.0] {
            let (y0, y1) = (15.0 - w / 2.0, 15.0 + w / 2.0);
            let outer = Contour::polygon(&[
                [0.0, 0.0],
                [30.0, 0.0],
                [30.0, y0],
                [50.0, y0],
                [50.0, y1],
                [30.0, y1],
                [30.0, 30.0],
                [0.0, 30.0],
            ]);
            let region = Region::new(outer, vec![]);
            for limit in [45.0, 90.0] {
                let o = pocket_op(region.clone(), limit);
                let p = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap())
                    .unwrap_or_else(|e| panic!("slot {w} at {limit}: {}", e.message));
                let e = engagement(&p, &region, 3.0, -4.0).unwrap();
                assert!(e <= limit, "slot {w} at {limit}: engagement {e}");
                assert_no_gouge(&region, 3.0, &p, 0.0);
                assert_cleared(&region, &tool, &p, -4.0);
            }
        }
    }

    /// The user's two-boss test (8 mm tool, Optimal Load 3 mm = 75
    /// degrees, 0.2 mm to leave, Stock Contours): with 3 mm more stock at
    /// the sides, or a 3 mm Stock Offset, a way down between fronts came
    /// onto a sliver they left by a boss (2 grid cells at the tool's edge)
    /// and the operation was refused. The tool now comes down beside it on
    /// ground cut and goes in at the feed: replayed, nothing is under the
    /// tool where it comes down to the floor, and the rest holds.
    #[test]
    fn a_way_down_onto_a_sliver_comes_down_beside_it() {
        let tool = Tool::flat_end_mill(1, 8.0);
        let r = tool.radius();
        let bosses = [
            Contour::circle([118.0, 63.0], 20.62),
            Contour::circle([33.0, 63.0], 20.0),
        ];
        for (stock, offset) in [
            ([[0.0, 0.0], [156.0, 106.0]], 0.0),
            ([[3.0, 3.0], [153.0, 103.0]], 3.0),
        ] {
            let [flo, fhi] = super::super::pocket_outside::far_box(stock, r);
            let mut o = pocket_op(
                Region::new(Contour::rectangle(flo, fhi), bosses.to_vec()),
                75.52,
            );
            o.entry = Entry::Plunge;
            o.depths = Depths {
                top: 0.0,
                bottom: -10.0,
                step_down: 10.0,
            };
            o.stock_to_leave = 0.2;
            o.finish.stock_contours = Some(stock);
            o.finish.stock_offset = Some(offset);
            o.adaptive.as_mut().unwrap().transition_type = TransitionType::Smooth;
            let p = super::super::pocket::pocket(&o, &tool)
                .unwrap_or_else(|e| panic!("{stock:?} offset {offset}: {}", e.message));
            let material = Region::new(Contour::rectangle(stock[0], stock[1]), bosses.to_vec());
            let mut sim = Sim::new(&material, r, -10.0, false).unwrap();
            let mut at: Option<[f64; 3]> = None;
            for m in &p.moves {
                if let Some(from) = at {
                    let to = m.to();
                    if to[2] < from[2] - 1e-9 && (to[2] + 10.0).abs() < 1e-9 {
                        assert!(
                            !sim.material_under([to[0], to[1]]),
                            "{stock:?} offset {offset}: down onto material at {to:?}"
                        );
                    }
                    sim.feed(from, m);
                }
                at = Some(m.to());
            }
            assert!(engagement(&p, &material, r, -10.0).unwrap() <= within_limit(75.52, r));
            for b in &bosses {
                assert!(p.moves.iter().all(|m| {
                    let q = m.to();
                    q[2] >= 0.0 || b.distance_to([q[0], q[1]]) >= r + 0.2 - 1e-6
                }));
            }
        }
    }

    #[test]
    fn an_engagement_under_a_degree_is_refused() {
        let at = |max_engagement: f64| Adaptive {
            max_engagement,
            ..Default::default()
        };
        assert!(at(1.0).validate().is_ok());
        let e = at(0.01).validate().unwrap_err();
        assert!(e.message.contains("under 1 degree"), "{e}");
    }

    #[test]
    fn a_minimum_cutting_radius_rounds_the_inside_corners() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let (r, mcr) = (3.0, 2.0);
        let island = Contour::circle([20.0, 12.0], 4.0);
        let corners = [[0.0, 0.0], [40.0, 0.0], [40.0, 25.0], [0.0, 25.0]];
        let nearest_corner = |p: &Toolpath| {
            crate::ops::pocket::tests::floor_points(p, -4.0)
                .into_iter()
                .flat_map(|q| corners.map(|c| dist2(q, c)))
                .fold(f64::INFINITY, f64::min)
        };
        for region in [
            Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![]),
            Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![island]),
        ] {
            let sharp = pocket_op(region.clone(), 45.0);
            let mut round = sharp.clone();
            round.adaptive.as_mut().unwrap().min_cutting_radius = mcr;
            let a = adaptive_pocket(&sharp, &tool, sharp.adaptive.as_ref().unwrap()).unwrap();
            let b = adaptive_pocket(&round, &tool, round.adaptive.as_ref().unwrap()).unwrap();
            let e = engagement(&b, &region, r, -4.0).unwrap();
            assert!(e <= within_limit(45.0, r), "engagement {e}");
            assert_no_gouge(&region, r, &b, 0.0);
            let (na, nb) = (nearest_corner(&a), nearest_corner(&b));
            assert!(na < 2f64.sqrt() * r + 0.3, "without: {na} from a corner");
            let keep = 2f64.sqrt() * (r + mcr) - mcr;
            assert!(nb > keep - 0.05, "with: {nb} from a corner, {keep} wanted");
            // Everything the rounded room lets the tool reach is cleared.
            let reach = rounded_offset(&region_shape(&region), r, mcr);
            let inside = Area::of_shape(&reach);
            let pts = crate::ops::pocket::tests::floor_points(&b, -4.0);
            let mut checked = 0;
            for i in 0..=80 {
                for j in 0..=50 {
                    let q = [i as f64 * 0.5, j as f64 * 0.5];
                    if inside.contains(q) {
                        checked += 1;
                        assert!(
                            pts.iter().any(|p| dist2(*p, q) <= r + 1e-6),
                            "material left at {q:?}"
                        );
                    }
                }
            }
            assert!(checked > 100);
            let (sa, sb) = (sharp_turns(&a, -4.0), sharp_turns(&b, -4.0));
            assert!(sb < sa, "{sb} sharp turns rounded, {sa} sharp");
        }
        // Refused: no corner of the radius fits; a negative radius.
        let mut big = pocket_op(
            Region::new(Contour::rectangle([0.0, 0.0], [40.0, 25.0]), vec![]),
            45.0,
        );
        big.adaptive.as_mut().unwrap().min_cutting_radius = 10.0;
        let err = adaptive_pocket(&big, &tool, big.adaptive.as_ref().unwrap()).unwrap_err();
        assert!(
            err.message.contains("minimum cutting radius"),
            "{}",
            err.message
        );
        let negative = Adaptive {
            min_cutting_radius: -1.0,
            ..Default::default()
        };
        assert!(negative.validate().is_err());
        // Written only when set.
        let json = |a: Adaptive| serde_json::to_value(a).unwrap();
        assert_eq!(
            json(Adaptive::default()),
            serde_json::json!({"max_engagement": 45.0})
        );
        let set = Adaptive {
            min_cutting_radius: mcr,
            ..Default::default()
        };
        assert_eq!(json(set)["min_cutting_radius"], 2.0);
        let read: Adaptive =
            serde_json::from_value(serde_json::json!({"min_cutting_radius": 2.0})).unwrap();
        assert_eq!(read, set);
    }

    /// The grid of `region` at step `h`, its first part labelled.
    fn grid_of(region: &Region, h: f64) -> (Grid, Area) {
        let area = Area::of_shape(&region_shape(region));
        let mut grid = Grid::new(&area, h).unwrap();
        assert_eq!(grid.label(), 1);
        (grid, area)
    }

    /// The node nearest `p`.
    fn node_at(grid: &Grid, p: [f64; 2]) -> usize {
        (0..grid.comp.len())
            .min_by(|&a, &b| dist2(grid.pos(a), p).total_cmp(&dist2(grid.pos(b), p)))
            .unwrap()
    }

    /// The distances are the same in every direction: from one node in
    /// the open they are the straight distances (the rings round it are
    /// circles, not the 16-sided polygons of steps in 16 directions, up to
    /// 2.5 % too long between them), and round an island the way bends
    /// round it: two tangents and the arc between, within a grid step.
    #[test]
    fn the_distances_are_straight_in_the_open_and_bend_round_an_island() {
        let h = 0.5;
        let open = Region::new(Contour::rectangle([-50.0, -50.0], [50.0, 50.0]), vec![]);
        let (grid, _) = grid_of(&open, h);
        let s = node_at(&grid, [0.0, 0.0]);
        let (d, _) = grid.distances(0, &[(s, 0.0)]);
        let mut worst: f64 = 0.0;
        for n in (0..d.len()).filter(|&n| grid.comp[n] == 0) {
            worst = worst.max((d[n] - dist2(grid.pos(n), grid.pos(s))).abs());
        }
        assert!(worst < 1e-9, "off the straight distance by {worst}");

        let island = Region::new(
            Contour::rectangle([-50.0, -50.0], [50.0, 50.0]),
            vec![Contour::circle([0.0, 0.0], 10.0)],
        );
        let (grid, _) = grid_of(&island, h);
        let s = node_at(&grid, [-30.0, 0.0]);
        let (d, _) = grid.distances(0, &[(s, 0.0)]);
        let t = node_at(&grid, [30.0, 0.0]);
        // Tangent, arc, tangent; the straight line goes through the island.
        let tangent = (30.0f64 * 30.0 - 10.0 * 10.0).sqrt();
        let round = 2.0 * tangent + 10.0 * (PI - 2.0 * (10.0f64 / 30.0).acos());
        assert!(
            (d[t] - round).abs() < h,
            "{} round the island, not {round}",
            d[t]
        );
        // Off to the side, where the island does not hide the source, it
        // is the straight distance again.
        let side = node_at(&grid, [30.0, 40.0]);
        let straight = dist2(grid.pos(side), grid.pos(s));
        assert!(
            (d[side] - straight).abs() < 1e-9,
            "{} not {straight}",
            d[side]
        );
        // Never shorter than the way round, by more than a grid step.
        for n in (0..d.len()).filter(|&n| grid.comp[n] == 0) {
            assert!(d[n] >= dist2(grid.pos(n), grid.pos(s)) - 1e-9);
        }
    }

    /// A ring of the distances from a node is a circle, its last one
    /// along the area's edge too: where a cell reaches outside the area
    /// the level is found past the inside node, as far as the edge, not
    /// left on the node a grid step short of it in steps.
    #[test]
    fn a_ring_is_a_circle_up_to_the_edge_of_the_area() {
        let h = 0.5;
        let region = Region::new(Contour::circle([0.0, 0.0], 40.0), vec![]);
        let (grid, area) = grid_of(&region, h);
        let s = node_at(&grid, [0.0, 0.0]);
        let m = grid.pos(s);
        let (d, anchor) = grid.distances(0, &[(s, 0.0)]);
        for rho in [10.0, 25.0, 39.8] {
            let runs = grid.level_runs(&d, &anchor, &area, 0, rho, 0.0);
            assert!(!runs.is_empty());
            for (pts, _) in runs {
                for p in pts {
                    assert!(area.contains(p) || dist2(p, [0.0, 0.0]) <= 40.0 + 1e-6);
                    let off = (dist2(p, m) - rho).abs();
                    // Linear between nodes on a circle of radius rho: the
                    // sag of a grid step's chord.
                    assert!(
                        off < h * h / rho + 1e-6,
                        "{p:?} off the ring {rho} by {off}"
                    );
                }
            }
        }
    }

    /// In a rectangle the deepest nodes are a line along its middle: the
    /// clearing starts in the middle of it, wherever the grid's nodes
    /// fall, not at one end of it (which end hung on how the part lay on
    /// the machine, and from there the far end took far longer).
    #[test]
    fn a_rectangle_is_cleared_from_its_middle() {
        let tool = Tool::flat_end_mill(1, 10.0);
        for (lo, hi) in [
            ([-35.0, -25.0], [35.0, 25.0]),
            ([-35.3, -25.1], [34.7, 24.9]),
        ] {
            let region = Region::new(Contour::rectangle(lo, hi), vec![]);
            let o = pocket_op(region.clone(), 45.0);
            let p = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap()).unwrap();
            let middle = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
            let helix = p
                .moves
                .iter()
                .find_map(|m| match m {
                    Move::Arc { to, center, .. } if to[2] < -1e-9 => Some(*center),
                    _ => None,
                })
                .expect("a helix");
            assert!(
                dist2(helix, middle) < 1.0,
                "the helix at {helix:?}, the middle at {middle:?}"
            );
        }
    }

    /// A slot barely wider than the tool is cleared from one end: from
    /// the middle of its deepest line the fronts went both ways and the
    /// tool crossed the slot between their ends at every ring (4000 mm of
    /// travel in place of 600). Planned from the line's middle and from
    /// its end, the quicker is kept; at 0 and 45 degrees.
    #[test]
    fn a_slot_barely_wider_than_the_tool_is_cleared_from_one_end() {
        let tool = Tool::flat_end_mill(1, 6.0);
        for angle in [0.0f64, 45.0] {
            let (s, c) = angle.to_radians().sin_cos();
            let at = |x: f64, y: f64, bulge: f64| Vertex::new(c * x - s * y, s * x + c * y, bulge);
            let slot = Contour::closed(vec![
                at(26.9, -3.1, 1.0),
                at(26.9, 3.1, 0.0),
                at(-26.9, 3.1, 1.0),
                at(-26.9, -3.1, 0.0),
            ]);
            let region = Region::new(slot, vec![]);
            let o = pocket_op(region.clone(), 45.0);
            let p = adaptive_pocket(&o, &tool, o.adaptive.as_ref().unwrap()).unwrap();
            assert!(p.cut_length() < 900.0, "{angle}°: {} mm", p.cut_length());
            assert!(engagement(&p, &region, 3.0, -4.0).unwrap() <= 45.0);
            assert_no_gouge(&region, 3.0, &p, 0.0);
        }
    }

    /// A skin along a wall with a lump standing before it: whatever lap is
    /// made takes no more than the load, its way on and off too.
    #[test]
    fn a_wall_lap_rolls_on_and_off_within_the_load() {
        let rect = |lo, hi| Region::new(Contour::rectangle(lo, hi), vec![]);
        let tool = Tool::flat_end_mill(1, 10.0);
        let a = Adaptive::default();
        let load = a.radial_depth(5.0);
        let o = pocket_op(rect([0.0, 0.0], [60.0, 60.0]), a.max_engagement);
        let z = o.depths.bottom;
        let middle = rect([5.0, 5.0], [55.0, 55.0]);
        let mut made = 0;
        for x in [6.0, 14.0, 21.0, 30.0, 38.0, 45.0] {
            for y in [2.0, 6.0, 9.0] {
                let rest = Rest::at(&[], z, 0.0).guess(
                    vec![rect([0.0, 0.6 * load], [60.0, 60.0])],
                    vec![rect([x, y], [x + 7.0, y + 11.0])],
                );
                let room = Room {
                    region: &middle,
                    clear: 0.01,
                    width: 10.0,
                    rest: Some(&rest),
                    left: None,
                };
                let laps = wall_laps(&o, &tool, &a, None, room);
                made += laps.len();
                for lap in laps {
                    let ground = Ground::new(&o.region, Some(&rest)).whole();
                    let mut sim = Sim::new(ground, 5.0, z, false).unwrap();
                    let took: Vec<f64> = lap
                        .samples(0.25)
                        .into_iter()
                        .map(|p| sim.clear(p))
                        .collect();
                    assert!(took[0] < 0.5, "down onto {} mm2", took[0]);
                    for w in took[1..].windows(20) {
                        let wide = w.iter().sum::<f64>() / 5.0;
                        assert!(wide < 1.2 * load, "{wide} mm wide, the lump at {x} {y}");
                    }
                }
            }
        }
        assert!(made >= 5, "{made} laps");
    }

    /// A line cleared at once leaves what no disk along it reaches, and
    /// nothing one does.
    #[test]
    fn a_cleared_line_is_all_the_disk_sweeps() {
        let region = Region::new(Contour::rectangle([0.0, 0.0], [40.0, 30.0]), vec![]);
        for (a, b) in [
            ([8.0, 9.0], [30.0, 21.0]),
            ([30.0, 8.0], [9.0, 8.0]),
            ([12.0, 25.0], [12.0, 6.0]),
            ([20.0, 15.0], [20.0, 15.0]),
            ([-3.0, 28.0], [6.0, 33.0]),
        ] {
            let mut sim = Sim::new(&region, 3.0, -1.0, false).unwrap();
            let before = sim.mat.clone();
            sim.clear_lines(&[(3.0, a, b)]);
            for (n, &was) in before.iter().enumerate().filter(|(_, m)| **m) {
                let c = [
                    sim.x0 + ((n % sim.nx) as f64 + 0.5) * sim.hm,
                    sim.y0 + ((n / sim.nx) as f64 + 0.5) * sim.hm,
                ];
                let d = super::super::zlevel::segment_distance(c, a, b);
                if (d - 3.0).abs() > 1e-9 {
                    assert_eq!(sim.mat[n], was && d > 3.0, "{c:?}, {d} from {a:?} {b:?}");
                }
            }
        }
    }
}
