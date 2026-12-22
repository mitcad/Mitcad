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

use super::contour::shape_loops;
use super::entry::{Entry, EntrySpace, Helix, enter, helix_angle, helix_center};
use super::face::FaceOp;
use super::path::{self, Area, Path, RegionIndex, dist2};
use super::pocket::{PocketOp, Room, is_empty, region_shape, shape_offset};
use super::{Direction, Heights, check_mill};
use crate::CamError;
use crate::geom::{Contour, Region, Segment, Vertex};
use crate::tool::{Cutting, Tool, fmt_mm};
use crate::toolpath::{Move, PathBuilder, Toolpath, move_points};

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
        }
    }
}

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

/// The finest grid the measure and the fronts use, in nodes.
const MAX_NODES: usize = 6_000_000;
/// The grid the fronts aim at, in nodes, on large pockets.
const SOFT_NODES: f64 = 1_500_000.0;
/// Where the deepest nodes of a part reach farther than this many grid
/// steps from their middle, they are a line (a rectangle's, a slot's), and
/// a pocket is planned from the line's middle and from its end, the
/// quicker kept.
const LINE_STEPS: f64 = 4.0;
/// The rapid rate (mm/min) the planner times toolpaths at, to keep the
/// quicker of two: the machine's own is not known here.
const PLAN_RAPID: f64 = 5000.0;
/// Which of a line of deepest nodes a part starts at
/// ([`plan_pocket`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    Middle,
    End,
}
/// A value no distance reaches: outside the area.
const BIG: f64 = 1e18;
/// Stock Contours' refusal where a way down would land on uncut stock
/// (the place goes with it, never into the words).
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
    engagement_trace(path, material, radius, z).map(|t| t.iter().map(|s| s.1).fold(0.0, f64::max))
}

/// The engagement measured along the cuts at the floor: per step of an
/// eighth of the radius, where the tool is, the engagement of the last
/// stretch of a radius (once there is one) and the move's index.
fn engagement_trace(
    path: &Toolpath,
    material: &Region,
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
    /// The cells cleared, in order, when they may be put back.
    undo: Option<Vec<usize>>,
    trace: Vec<([f64; 2], f64, usize)>,
    /// The highest engagement since the last checkpoint.
    peak: f64,
    /// The index of the move being fed.
    moves: usize,
    /// The material removed so far (mm²).
    removed: f64,
}

/// A state of a [`Sim`] to go back to.
struct Checkpoint {
    undo: usize,
    window: VecDeque<(f64, f64)>,
    wl: f64,
    wa: f64,
    trace: usize,
    moves: usize,
    removed: f64,
}

impl Sim {
    fn new(material: &Region, radius: f64, z: f64, undoable: bool) -> Option<Sim> {
        let area = Area::of_region(material);
        let (min, max) = area.bounds()?;
        let hm = radius / 40.0;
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
            undo: undoable.then(Vec::new),
            trace: Vec::new(),
            peak: 0.0,
            moves: 0,
            removed: 0.0,
        };
        let mat: Vec<bool> = (0..nx * ny)
            .map(|n| area.contains(sim.center(n % nx, n / nx)))
            .collect();
        sim.mat = mat;
        Some(sim)
    }

    fn center(&self, i: usize, j: usize) -> [f64; 2] {
        [
            self.x0 + (i as f64 + 0.5) * self.hm,
            self.y0 + (j as f64 + 0.5) * self.hm,
        ]
    }

    /// Clears the tool's disk at `p`; the area it removed.
    fn clear(&mut self, p: [f64; 2]) -> f64 {
        let (radius, hm) = (self.radius, self.hm);
        let i0 = ((p[0] - radius - self.x0) / hm).floor().max(0.0) as usize;
        let j0 = ((p[1] - radius - self.y0) / hm).floor().max(0.0) as usize;
        let i1 = (((p[0] + radius - self.x0) / hm).ceil().max(0.0) as usize).min(self.nx);
        let j1 = (((p[1] + radius - self.y0) / hm).ceil().max(0.0) as usize).min(self.ny);
        let r2 = radius * radius;
        let mut count = 0usize;
        for j in j0..j1 {
            for i in i0..i1 {
                let n = j * self.nx + i;
                if self.mat[n] {
                    let c = self.center(i, j);
                    if (c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2) <= r2 {
                        self.mat[n] = false;
                        if let Some(u) = &mut self.undo {
                            u.push(n);
                        }
                        count += 1;
                    }
                }
            }
        }
        count as f64 * hm * hm
    }

    /// A move from `from`: a cut at the floor is measured, a move down to
    /// it (a plunge, a ramp, a helix) only clears what is under it.
    fn feed(&mut self, from: [f64; 3], m: &Move) {
        if matches!(m, Move::Rapid { .. }) {
            // Up out of the cut: a stretch never spans a lift.
            self.window.clear();
            self.wl = 0.0;
            self.wa = 0.0;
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
        let i0 = ((p[0] - reach - self.x0) / self.hm).floor().max(0.0) as usize;
        let j0 = ((p[1] - reach - self.y0) / self.hm).floor().max(0.0) as usize;
        let i1 = (((p[0] + reach - self.x0) / self.hm).ceil().max(0.0) as usize).min(self.nx);
        let j1 = (((p[1] + reach - self.y0) / self.hm).ceil().max(0.0) as usize).min(self.ny);
        (j0..j1).any(|j| {
            (i0..i1).any(|i| self.mat[j * self.nx + i] && dist2(self.center(i, j), p) < reach)
        })
    }

    fn checkpoint(&mut self) -> Checkpoint {
        self.peak = 0.0;
        Checkpoint {
            undo: self.undo.as_ref().map_or(0, Vec::len),
            window: self.window.clone(),
            wl: self.wl,
            wa: self.wa,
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
}

/// The runs at every level.
fn emit(runs: &[Run], levels: &[f64], top: f64, c: &Cuts) -> Toolpath {
    emit_with(runs, levels, top, c, &|_| (c.cutting.feed, 0.0))
}

/// The runs at every level, the way from cut to cut where the tool stays
/// down of run `i` at the feed and lifted by the height `link(i)` gives.
fn emit_with(
    runs: &[Run],
    levels: &[f64],
    top: f64,
    c: &Cuts,
    link: &dyn Fn(usize) -> (f64, f64),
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
fn emit_run(
    b: &mut PathBuilder,
    run: &Run,
    top: f64,
    z: f64,
    entered: bool,
    c: &Cuts,
    (link_feed, lift): (f64, f64),
) {
    let s = run.start;
    let plunge = c.cutting.plunge_feed;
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
            h.cut(b, s, ramp_top, z, plunge);
        }
        Link::Enter => {
            b.retract_to(s, hop);
            b.rapid([s[0], s[1], c.heights.approach()]);
            enter(b, &c.entry, &run.path, ramp_top, z, plunge, c.space);
        }
        Link::Feed if lift > 0.0 => {
            // Up off the floor, over, and down onto the next cut's start.
            if let Some(at) = b.at() {
                b.line([at[0], at[1], z + lift], link_feed);
            }
            run.via.cut(b, z + lift, z + lift, link_feed);
            b.line([s[0], s[1], z + lift], link_feed);
            b.line([s[0], s[1], z], plunge);
        }
        Link::Feed => {
            run.via.cut(b, z, z, link_feed);
            b.line([s[0], s[1], z], link_feed);
        }
        Link::Lift => match run.via.start() {
            // Down beside the start, on ground cut, and in at the feed.
            Some(at) => {
                b.retract_to(at, c.heights.retract);
                b.rapid([at[0], at[1], c.heights.approach()]);
                b.line([at[0], at[1], z], plunge);
                run.via.cut(b, z, z, c.cutting.feed);
                b.line([s[0], s[1], z], c.cutting.feed);
            }
            None => {
                b.retract_to(s, c.heights.retract);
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
    core: Vec<Contour>,
    area: Area,
    radius: f64,
}

impl Rounded {
    /// How far the tool's center at `p` may still go before it leaves the
    /// rounded area (negative outside it).
    fn room(&self, p: [f64; 2]) -> f64 {
        let d = path::distance_to(&self.core, p);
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
    region: &RegionIndex,
    clear: f64,
    round: Option<&Rounded>,
    a: [f64; 2],
    b: [f64; 2],
    step: f64,
) -> bool {
    let n = ((dist2(a, b) / step).ceil() as usize).max(1);
    let between = (clear + step * step / (4.0 * clear.max(step)))
        .max((clear * clear + step * step / 4.0).sqrt());
    (0..=n).all(|k| {
        let t = k as f64 / n as f64;
        let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let need = if k == 0 || k == n {
            clear - 1e-6
        } else {
            between
        };
        region.inside(p)
            && region.at_least(p, need)
            && round.is_none_or(|rd| rd.room(p) >= need - clear)
    })
}

/// Whether the tool's center keeps `clear` inside the region all along
/// `way` (checked every `step`).
fn path_clear(
    region: &RegionIndex,
    clear: f64,
    round: Option<&Rounded>,
    way: &Path,
    step: f64,
) -> bool {
    way.samples(step).into_iter().all(|p| {
        region.inside(p)
            && region.at_least(p, clear - 1e-6)
            && round.is_none_or(|rd| rd.room(p) >= -1e-6)
    })
}

/// The shortest way from `a` going along `ta` to `b` going along `tb` (unit
/// tangents) in an arc of `radius`, a straight line and an arc of
/// `radius`, each arc turning either way (a Dubins path), neither arc
/// going round more than a little over half a turn; none when no such
/// way joins them.
fn smooth_way(a: [f64; 2], ta: [f64; 2], b: [f64; 2], tb: [f64; 2], radius: f64) -> Option<Path> {
    let left = |t: [f64; 2]| [-t[1], t[0]];
    let mut best: Option<(f64, Path)> = None;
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
            let len = way.length();
            if best.as_ref().is_none_or(|(l, _)| len < *l) {
                best = Some((len, way));
            }
        }
    }
    best.map(|(_, way)| way)
}

/// Where `path` comes down to the floor `z` onto `material` a tool of
/// `radius` has not cut yet there (a little inside its edge), if it does.
fn down_onto_material(path: &Toolpath, material: &Region, radius: f64, z: f64) -> Option<[f64; 2]> {
    let mut sim = Sim::new(material, radius, z, false)?;
    let mut at: Option<[f64; 3]> = None;
    for m in &path.moves {
        let to = m.to();
        if let Some(from) = at {
            if to[2] < from[2] - 1e-9
                && (to[2] - z).abs() < 1e-9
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

/// The nearest point to `start` (within the tool's radius `r`) where the
/// tool comes down clear of the material left on `sim`, inside the walls'
/// room (`wall` from `region`'s outlines, the rounded area when given) and
/// with the straight way from it to `start` inside it too.
fn landing(
    sim: &Sim,
    start: [f64; 2],
    r: f64,
    region: &RegionIndex,
    wall: f64,
    round: Option<&Rounded>,
    step: f64,
) -> Option<[f64; 2]> {
    for k in 1..=16 {
        let d = r * f64::from(k) / 16.0;
        for a in 0..32 {
            let t = TAU * f64::from(a) / 32.0;
            let p = [start[0] + d * t.cos(), start[1] + d * t.sin()];
            if region.inside(p)
                && region.at_least(p, wall - 1e-6)
                && round.is_none_or(|rd| rd.room(p) >= -1e-6)
                && !sim.material_within(p, r)
                && way_clear(region, wall, round, p, start, step)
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
fn quiet_links(
    runs: &[Run],
    z: f64,
    top: f64,
    c: &Cuts,
    material: &Region,
    radius: f64,
) -> Vec<bool> {
    let mut quiet = vec![false; runs.len()];
    let Some(mut sim) = Sim::new(material, radius, z, false) else {
        return quiet;
    };
    let path = emit_with(runs, &[z], top, c, &|i| (-((i + 1) as f64), 0.0));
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
    quiet
}

/// Where an adaptive pocket's plan is measured: its first level (`z`,
/// the material's top `top`), cut with `cuts`, against `limit` degrees.
#[derive(Clone, Copy)]
struct Floor<'a> {
    cuts: &'a Cuts<'a>,
    top: f64,
    z: f64,
    limit: f64,
    /// Stock Contours: the stock's box (lowest and highest corner), the
    /// material inside it, the tool clear of it a radius outside.
    air: Option<[[f64; 2]; 2]>,
    /// Both Ways: an open front may be cut from its end back.
    both_ways: bool,
    /// Lift Height: the ways that cut nothing are lifted (so a front is
    /// cut back only where the way to it cuts).
    lifts: bool,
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
            (floor.cuts.cutting.feed, 0.0),
        );
        entered = true;
    }
    sim.feed_all(pos, &b.finish().moves)
}

/// What the order of a part's fronts keeps to: the way between them clear
/// of the walls (`wall` from the region's outlines, checked every `step`),
/// and every front after those within `near` of it planned before it.
struct Sides<'a> {
    region: &'a RegionIndex,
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
                        if path_clear(sides.region, sides.wall, sides.round, &way, sides.step) {
                            chosen = try_link(cand, Link::Feed, way, sim);
                            if chosen.is_some() {
                                break;
                            }
                        }
                    }
                }
                if chosen.is_none()
                    && way_clear(sides.region, sides.wall, sides.round, c, target, sides.step)
                {
                    chosen = try_link(cand, Link::Feed, Path::default(), sim);
                }
                if chosen.is_none()
                    && let Some((via, from)) = &back
                    && way_clear(
                        sides.region,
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
        "The helix into this area cannot be made: the Minimum Ramp Diameter is {} mm, and at most {} mm fits here.",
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
    let mut long_line = false;
    let wall = room.clear;
    let r = tool.radius();
    let mut sim = Sim::new(&op.region, r, floor.z, true);
    let mut pos: Option<[f64; 3]> = None;
    let shape = region_shape(room.region);
    // The room's outlines indexed for the ways' checks, point by point.
    let index = RegionIndex::of(room.region);
    // Minimum Cutting Radius: every loop's inside corners rounded.
    let mcr = op.adaptive.map_or(0.0, |a| a.min_cutting_radius);
    let walls = rounded_offset(&shape, wall, mcr);
    if is_empty(&walls) {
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
            core: shape_loops(&core, false),
            area: Area::of_shape(&core),
            radius: mcr,
        }
    });
    let round = rounded.as_ref();
    let (wmin, wmax) = Area::of_shape(&walls)
        .bounds()
        .ok_or_else(|| CamError::new("The tool does not fit into the pocket."))?;
    let span = ((wmax[0] - wmin[0]) * (wmax[1] - wmin[1])).max(1e-6);
    let h = (e / 4.0).max((span / SOFT_NODES).sqrt()).max(1e-3);
    // The fronts keep this far inside the walls' loop, so that the grid's
    // coarseness never takes them into a wall: they run through grid nodes
    // inside their area, simplified by a quarter of a grid step, and a
    // straight piece between nodes near a wall curving round an island or
    // a corner bows out by at most h²/8r. Two grid steps (what it was)
    // grew with the engagement and kept the fronts out of slots a little
    // wider than the tool: at 90 degrees a 6 mm tool could not clear a
    // 7 mm slot it cleared at 45.
    let margin = 0.3 * h + h * h / (8.0 * r);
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
        let mut grid = Grid::new(&area, h).ok_or_else(|| {
            CamError::new("The pocket is too large for adaptive clearing with this tool.")
        })?;
        let parts = grid.label();
        for c in 0..parts {
            // Stock Contours: where the tool is clear of the stock (its
            // center a radius outside the stock's box) is cleared already;
            // the fronts grow from there in, with no helix.
            let air_nodes: Vec<usize> = match floor.air {
                Some([lo, hi]) => (0..grid.comp.len())
                    .filter(|&n| grid.comp[n] == c)
                    .filter(|&n| {
                        let p = grid.pos(n);
                        p[0] < lo[0] - r || p[0] > hi[0] + r || p[1] < lo[1] - r || p[1] > hi[1] + r
                    })
                    .collect(),
                None => Vec::new(),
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
            let line = top.iter().map(|&n| from_mean(n)).fold(0.0, f64::max) > LINE_STEPS * h;
            // From outside the stock the fronts grow from the air, not
            // from here: nothing to try again from the line's end.
            long_line |= line && air.is_empty();
            let seed = if line && start == Start::End {
                *top.iter()
                    .max_by(|&&a, &&b| from_mean(a).total_cmp(&from_mean(b)))
                    .expect("the deepest node")
            } else {
                *top.iter()
                    .min_by(|&&a, &&b| from_mean(a).total_cmp(&from_mean(b)))
                    .expect("the deepest node")
            };
            let m = grid.pos(seed);
            let spare =
                (index.distance(m) - wall).min(round.map_or(f64::INFINITY, |rd| rd.room(m)));
            let (radius, angle) = match op.entry {
                Entry::Helix { radius, angle } => (radius.min(spare * 0.9), angle),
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
                && (2.0 * radius < min - 1e-9 || radius < 0.05 * r)
            {
                let fits = 2.0 * (spare * 0.9).max(0.0);
                return Err(no_helix_fits(min, fits, [m[0], m[1], floor.z]));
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
            let (d, anchor) = grid.distances(c, &sources);
            let dmax = (0..d.len())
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
                        link: Link::Enter,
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
                        let stays = way_clear(&index, wall, round, cur, start, h / 2.0) && {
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
            let mut prev = opened;
            let mut last_step: Option<f64> = None;
            for _ in 0..100_000 {
                // From outside the fronts grow from a straight edge, not
                // round a hole: the step is the depth.
                let mut step = if open { e } else { ring_step(prev, r, e) };
                if let Some(l) = last_step {
                    step = step.min(l * 1.5);
                }
                let entered = !runs.is_empty();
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
                    region: &index,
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
            if let Some([lo, hi]) = floor.air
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
                    .find(|way| path_clear(&index, wall, round, way, h / 2.0)),
                _ => None,
            };
            let link = if first {
                Link::Enter
            } else if via.is_some() || way_clear(&index, wall, round, cur, start, h / 2.0) {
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
    // Offsets still to cut, the innermost last in the list.
    let mut pending: Vec<f64> = (0..count)
        .map(|j| wall + band * j as f64 / count as f64)
        .collect();
    let mut cut_to = wall + band;
    while let Some(offset) = pending.pop() {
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
        runs.extend(ring);
        cur = cur_after;
        cut_to = offset;
    }
    // Minimum Ramp Diameter: a run that goes down by the entry itself
    // (the wall loops of an area too narrow for any front) takes the
    // helix asked for where it fits; where it does not, the entry would
    // ramp or plunge instead, so it is refused as the fronts' helix is,
    // with the largest helix that fits there.
    if let (Entry::Helix { radius, .. }, Some(min), None) = (
        op.entry,
        op.adaptive.and_then(|a| a.min_ramp_diameter),
        floor.air,
    ) {
        let space = floor.cuts.space;
        for run in runs.iter().filter(|run| run.link == Link::Enter) {
            let fits = |rad: f64| helix_center(&run.path, run.start, rad, space).is_some();
            if fits(radius) {
                continue;
            }
            let (mut lo, mut hi) = (0.0, radius);
            for _ in 0..30 {
                let mid = 0.5 * (lo + hi);
                if fits(mid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            return Err(no_helix_fits(
                min,
                2.0 * lo,
                [run.start[0], run.start[1], floor.z],
            ));
        }
    }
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
    if let Some(mut replay) = Sim::new(&op.region, r, floor.z, false) {
        let mut pos: Option<[f64; 3]> = None;
        for i in 0..runs.len() {
            let start = runs[i].start;
            if runs[i].link == Link::Lift
                && replay.material_under(start)
                && let Some(at) = landing(&replay, start, r, &index, wall, round, h / 2.0)
            {
                let mut via = Path::default();
                via.line(at, start);
                runs[i].via = via;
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
    let mut pieces: Vec<Contour> = cut
        .pos_plines
        .iter()
        .map(|p| Contour::from_pline(&p.pline))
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
) -> Result<Toolpath, CamError> {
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
    };
    // The tool counts as clear of the stock that much farther out.
    let air = [
        [lo[0] - offset, lo[1] - offset],
        [hi[0] + offset, hi[1] + offset],
    ];
    adaptive_in(&inner, tool, a, room, Some(air))
}

/// The toolpath of a pocket cleared adaptively in `room`, from outside
/// the stock's box `air` when given.
fn adaptive_in(
    op: &PocketOp,
    tool: &Tool,
    a: &Adaptive,
    room: Room,
    air: Option<[[f64; 2]; 2]>,
) -> Result<Toolpath, CamError> {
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
    };
    let floor = Floor {
        cuts: &cuts,
        top: op.depths.top,
        z: levels[0],
        limit: a.max_engagement - 0.01,
        air,
        both_ways: a.both_ways,
        lifts: a.lift_height > 0.0,
    };
    let mut e = a.radial_depth(r) * 0.9;
    // Up to 8 tries, each a smaller step: from a large engagement 4 did
    // not get small enough for a slot barely wider than the tool.
    for _ in 0..8 {
        // From the middle of the deepest nodes; where they are a line in
        // a part, from its end too, the quicker kept (in a slot from the
        // middle the fronts go both ways and the tool crosses the slot
        // between their ends at every ring; in a rectangle the middle is
        // the quicker). Each within the engagement.
        let within = |runs: Vec<Run>| {
            let path = emit(&runs, &levels, op.depths.top, &cuts);
            match engagement(&path, &op.region, r, levels[0]) {
                Some(max) if max > a.max_engagement => None,
                _ => Some((runs, path)),
            }
        };
        let (runs, line) = plan_pocket(op, tool, room, e, &floor, Start::Middle)?;
        let mut best = within(runs);
        if line {
            let (runs, _) = plan_pocket(op, tool, room, e, &floor, Start::End)?;
            if let Some((runs, path)) = within(runs) {
                let quicker = best
                    .as_ref()
                    .is_none_or(|(_, b)| path.duration(PLAN_RAPID) < b.duration(PLAN_RAPID));
                if quicker {
                    best = Some((runs, path));
                }
            }
        }
        match best {
            None => e *= 0.7,
            Some((runs, path)) => {
                // From outside the stock the tool never comes down onto
                // it (each level's ways down are the first's).
                if air.is_some()
                    && let Some(p) = down_onto_material(&path, &op.region, r, levels[0])
                {
                    return Err(CamError::new(DOWN_ONTO_STOCK).placed_at([p[0], p[1], levels[0]]));
                }
                // No-Engagement Feedrate and Lift Height on the
                // ways that cut nothing.
                if a.no_engagement_feed.is_some() || a.lift_height > 0.0 {
                    let quiet = quiet_links(&runs, levels[0], op.depths.top, &cuts, &op.region, r);
                    // (Both Ways: no front cut back has a way to it that
                    // cuts nothing, `plan_pocket`'s replay saw to it.)
                    debug_assert!(
                        !(floor.lifts && runs.iter().zip(&quiet).any(|(run, &q)| run.back && q))
                    );
                    let fast = a.no_engagement_feed.unwrap_or(cuts.cutting.feed);
                    return Ok(emit_with(&runs, &levels, op.depths.top, &cuts, &|i| {
                        if quiet[i] {
                            (fast, a.lift_height)
                        } else {
                            (cuts.cutting.feed, 0.0)
                        }
                    }));
                }
                return Ok(path);
            }
        }
    }
    Err(CamError::new(
        "The pocket cannot be cleared within the maximum engagement; allow more engagement or clear it with offset loops.",
    ))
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
    use crate::ops::pocket::tests::{assert_cleared, assert_no_gouge};
    use crate::ops::{Depths, Direction};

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
                assert!(e <= 45.0, "{entry:?}: engagement {e}");
                assert_cleared(&region, &tool, &p, -4.0);
                assert_no_gouge(&region, 3.0, &p, 0.0);
            }
        }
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
            .and_then(|rest| rest.strip_suffix(" mm fits here."))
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
        let plunged = with(&tight, Some(1.0)).unwrap_err();
        assert!(
            plunged.message.contains("Minimum Ramp Diameter is 1 mm"),
            "{}",
            plunged.message
        );
        assert!(plunged.at.is_some());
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
        assert!(engagement(&high, &region, 3.0, -4.0).unwrap() <= 45.0);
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
        assert!(e <= 45.0, "engagement {e}");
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
        let pts = crate::ops::pocket::tests::floor_points(&p, 0.0);
        let mut x = 0.0;
        while x <= 60.0 {
            let mut y = 0.0;
            while y <= 30.0 {
                assert!(
                    pts.iter().any(|q| (q[0] - x).hypot(q[1] - y) <= 5.0 + 1e-6),
                    "material left at ({x}, {y})"
                );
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

    /// A pocket refused at the default engagement, with the words that ask
    /// for more, is cleared once the limit is raised, and within the
    /// raised limit (mitcad#2824, GitHub mitcad/Mitcad#880: Adaptive
    /// Clearing's panel now sets the limit). The reported case first: a
    /// 40 x 30 pocket 6 deep with a 10 x 10 island whose long sides leave
    /// a 10 mm flat end mill exactly its diameter, entered by a plunge as
    /// the operation's default is; then the same at a 6 mm tool's scale.
    /// The limits tried go up until one clears the pocket; at least one
    /// case must be cleared so.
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
                    measured <= limit,
                    "{diameter} mm at {limit}: engagement {measured}"
                );
                assert_no_gouge(&region, tool.radius(), &p, 0.0);
                cleared.push((diameter, limit, measured));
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
            let a = adaptive_pocket(&straight, &tool, straight.adaptive.as_ref().unwrap()).unwrap();
            let b = adaptive_pocket(&smooth, &tool, smooth.adaptive.as_ref().unwrap()).unwrap();
            let e = engagement(&b, &region, 3.0, -4.0).unwrap();
            assert!(e <= 45.0, "engagement {e}");
            assert_cleared(&region, &tool, &b, -4.0);
            assert_no_gouge(&region, 3.0, &b, 0.0);
            let (sa, sb) = (sharp_turns(&a, -4.0), sharp_turns(&b, -4.0));
            assert!(sb * 10 < sa * 6, "{sb} sharp turns smooth, {sa} straight");
            // A little longer for it: the arcs go round.
            assert!(b.moves.len() < a.moves.len() * 13 / 10);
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
        assert!(e <= 45.0, "engagement {e}");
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
                    };
                    let floor = Floor {
                        cuts: &cuts,
                        top: 0.0,
                        z: -4.0,
                        limit: limit - 0.01,
                        air: None,
                        both_ways: true,
                        lifts: lift > 0.0,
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
                    let quiet = quiet_links(&runs, -4.0, 0.0, &cuts, &region, r);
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
            assert!(engagement(&p, &region, 3.0, -4.0).unwrap() <= 45.0);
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
            assert!(engagement(&p, &region, r, -4.0).unwrap() <= 45.0);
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
            assert!(engagement(&p, &material, r, -10.0).unwrap() <= 75.52);
            for b in &bosses {
                assert!(p.moves.iter().all(|m| {
                    let q = m.to();
                    q[2] >= 0.0 || b.distance_to([q[0], q[1]]) >= r + 0.2 - 1e-6
                }));
            }
        }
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
            assert!(e <= 45.0, "engagement {e}");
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
}
