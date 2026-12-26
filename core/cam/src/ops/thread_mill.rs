// SPDX-License-Identifier: MIT
//! Thread Milling: a thread cut with a thread mill going round the hole or
//! the boss on the thread's own helix (docs/cam.md, "Thread Milling").
//!
//! A single-form mill (one row of teeth) goes round and round along the
//! whole thread; a mill with several rows of teeth of the thread's pitch
//! cuts as many threads as it has rows in one turn, then goes on by them.
//! The depth is reached in passes on the same helix, each deeper than the
//! one before.
//!
//! **Which way it winds.** A cutter turning clockwise climbs round the
//! inside counter-clockwise and round the outside clockwise; conventional
//! cutting and a left-hand cutter (turning counter-clockwise) turn that
//! round. Round counter-clockwise a right-hand thread goes up, a left-hand
//! one down; round clockwise the other way. So a right-hand thread in a
//! hole is climb milled from the bottom up.
//!
//! **The lead.** Inside, the tool comes down in the middle of the drilled
//! hole and reaches the wall in a half circle from the middle: along it
//! the distance to the axis grows steadily from nothing while the angle
//! round the axis turns a quarter, so the height follows the thread's helix
//! exactly and no mark is left where the cut starts. Outside, it comes down
//! beside the boss and rolls onto it in a half circle of its own. The same
//! way back.
//!
//! Heights are of the tool's end: no tooth is ever below the thread's
//! bottom.

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use super::{Direction, Heights};
use crate::CamError;
use crate::tool::{Cutting, Tool};
use crate::toolpath::{MIN_ARC_CHORD, PathBuilder, Toolpath};

/// The most passes a thread is cut in, the spring passes not counted.
pub const MAX_THREAD_PASSES: u32 = 50;
/// The most turns one pass makes.
const MAX_TURNS: f64 = 2_000.0;
/// The clearance to the boss where the tool comes down beside it (mm), at
/// least.
const BESIDE: f64 = 1.0;

/// A thread to mill: a hole's or a boss's axis and the thread's two ends.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadPlace {
    pub center: [f64; 2],
    /// Z of the thread's upper end (a hole's mouth, a counterbore's floor).
    pub top: f64,
    /// Z the teeth go down to.
    pub bottom: f64,
}

/// How the depth is shared among the passes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadSchedule {
    /// Every pass goes in by the same.
    #[default]
    Equal,
    /// Every pass cuts the same area of the groove: the first deep, the
    /// later ones less (the depth grows with the square root).
    ConstantArea,
}

/// A thread milling operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThreadMillOp {
    pub places: Vec<ThreadPlace>,
    /// In holes; false: round bosses.
    pub inside: bool,
    /// The diameter the thread starts from (mm): the minor diameter inside,
    /// the major one outside.
    pub crest: f64,
    /// How deep (radius, mm) the cutter's tip goes from there.
    pub depth: f64,
    pub pitch: f64,
    /// More than one: a thread of several starts, `pitch` apart.
    #[serde(default = "one")]
    pub starts: u32,
    #[serde(default)]
    pub left_hand: bool,
    /// The passes to the depth, at least one.
    #[serde(default = "one")]
    pub passes: u32,
    #[serde(default)]
    pub schedule: ThreadSchedule,
    /// More passes at the full depth.
    #[serde(default)]
    pub spring_passes: u32,
    /// Left on the depth (radius, mm; negative: cut deeper).
    #[serde(default)]
    pub allowance: f64,
    pub heights: Heights,
    /// The feed is the cutting edge's: in a hole the tool's middle goes
    /// round slower.
    pub cutting: Cutting,
    #[serde(default)]
    pub direction: Direction,
    /// The height of the toothed part (mm) of a mill with several rows of
    /// the thread's pitch; none: one row.
    #[serde(default)]
    pub teeth: Option<f64>,
    /// A left-hand cutter, the spindle turning counter-clockwise.
    #[serde(default)]
    pub left_cut: bool,
}

fn one() -> u32 {
    1
}

impl ThreadMillOp {
    /// How far the thread goes along the axis in one turn.
    pub fn lead(&self) -> f64 {
        self.pitch * f64::from(self.starts)
    }

    /// Whether the tool goes round counter-clockwise, seen from above.
    pub fn ccw(&self) -> bool {
        let climb = self.direction == Direction::Climb;
        (climb == self.inside) != self.left_cut
    }

    /// Whether it cuts from the bottom up.
    pub fn upward(&self) -> bool {
        self.ccw() != self.left_hand
    }

    /// How deep each pass goes (radius, from the crest), the spring passes
    /// at the end.
    pub fn pass_depths(&self) -> Vec<f64> {
        let full = self.depth - self.allowance;
        let n = self.passes.max(1);
        (1..=n)
            .map(|i| {
                let share = f64::from(i) / f64::from(n);
                full * match self.schedule {
                    ThreadSchedule::Equal => share,
                    ThreadSchedule::ConstantArea => share.sqrt(),
                }
            })
            .chain((0..self.spring_passes).map(|_| full))
            .collect()
    }

    /// The radius the tool's middle goes round at with the tip `depth` in.
    pub fn radius(&self, tool: &Tool, depth: f64) -> f64 {
        if self.inside {
            self.crest / 2.0 + depth - tool.radius()
        } else {
            self.crest / 2.0 - depth + tool.radius()
        }
    }

    /// How far from the axis (on its X+ side) the middle of `tool` comes
    /// down for its first and its last pass.
    pub fn comes_down_at(&self, tool: &Tool) -> [f64; 2] {
        let depths = self.pass_depths();
        let at = |depth: Option<&f64>| {
            let radius = self.radius(tool, depth.copied().unwrap_or(self.depth));
            lead_arc(self, tool, radius).down
        };
        [at(depths.first()), at(depths.last())]
    }

    /// The feed of the tool's middle round `radius`: inside slower, so that
    /// the cutting edge has the feed given.
    pub fn center_feed(&self, tool: &Tool, radius: f64) -> f64 {
        if self.inside {
            self.cutting.feed * radius / (radius + tool.radius())
        } else {
            self.cutting.feed
        }
    }

    /// The turns of the helix, of every start, that the tool's rows of
    /// teeth cut in one turn: none for a mill with fewer rows than the
    /// thread has starts, which cuts one start at a time.
    fn turns_covered(&self) -> u32 {
        // (A toothed part of a whole number of pitches, less a hair.)
        let rows = self
            .teeth
            .map_or(1.0, |t| (t / self.pitch + 1e-6).floor().max(1.0));
        (rows / f64::from(self.starts)).floor().min(1e6) as u32
    }

    /// The tool's lowest height and its turns for each time it goes to the
    /// wall, bottom first: once along the whole thread, or once every so
    /// many threads for a mill of several rows.
    fn stations(&self, place: &ThreadPlace) -> Result<Vec<(f64, f64)>, CamError> {
        let lead = self.lead();
        // The upper tooth's half that stands over the tool's end is out of
        // the thread at the top.
        let rise = place.top + self.pitch / 2.0 - place.bottom;
        let many = || {
            CamError::new("The thread has too many turns: check its pitch and how deep it goes.")
        };
        let along = |low: f64| {
            // The leads take a quarter turn each.
            let left = rise - (low - place.bottom);
            let turns = ((left / lead - 0.5) - 1e-6).ceil().max(1.0);
            if turns > MAX_TURNS {
                return Err(many());
            }
            Ok((low, turns))
        };
        match self.turns_covered() {
            // One start after the other.
            0 => (0..self.starts)
                .map(|i| along(place.bottom + self.pitch * f64::from(i)))
                .collect(),
            1 => Ok(vec![along(place.bottom)?]),
            covered => {
                let step = f64::from(covered) * lead;
                let times = ((rise - lead / 2.0) / step - 1e-6).ceil().max(1.0);
                if times > MAX_TURNS {
                    return Err(many());
                }
                Ok((0..times as usize)
                    .map(|i| (place.bottom + step * i as f64, 1.0))
                    .collect())
            }
        }
    }

    fn validate(&self, tool: &Tool) -> Result<(), CamError> {
        let refuse = |words: &str| Err(CamError::new(words));
        tool.validate().map_err(CamError::new)?;
        self.cutting.validate().map_err(CamError::new)?;
        if self.places.is_empty() {
            return refuse("The thread milling has no holes or bosses.");
        }
        if !(self.crest.is_finite() && self.crest > 0.0) {
            return refuse("The thread's diameter must be more than zero.");
        }
        if !(self.pitch.is_finite() && self.pitch > 0.0) {
            return refuse("The thread's pitch must be more than zero.");
        }
        if self.starts == 0 {
            return refuse("A thread has at least one start.");
        }
        if !(self.depth.is_finite() && self.depth > 0.0) {
            return refuse("The thread's depth must be more than zero.");
        }
        if !self.allowance.is_finite() {
            return refuse("The allowance must be a number.");
        }
        if self.depth - self.allowance <= 0.0 {
            return refuse("The allowance leaves nothing of the thread to cut: make it smaller.");
        }
        if self.passes == 0 || self.passes > MAX_THREAD_PASSES {
            return refuse("The number of passes must be from 1 to 50.");
        }
        if self.spring_passes > MAX_THREAD_PASSES {
            return refuse("The spring passes must be at most 50.");
        }
        if let Some(teeth) = self.teeth
            && !(teeth.is_finite() && teeth > 0.0)
        {
            return refuse("The thread mill's teeth length must be more than zero.");
        }
        if self.inside {
            if tool.diameter >= self.crest - 1e-9 {
                return refuse(
                    "The thread mill is as wide as the thread's hole or wider: it cannot go down in it. Choose a narrower one.",
                );
            }
            let first = self.radius(tool, self.pass_depths()[0]);
            if first < 2.0 * MIN_ARC_CHORD {
                return refuse(
                    "The thread mill has no room to go round in the thread's hole: choose a narrower one.",
                );
            }
        } else if self.depth - self.allowance >= self.crest / 2.0 {
            return refuse(
                "The thread is as deep as the boss is thick: check its diameter and depth.",
            );
        }
        for place in &self.places {
            if !(place.center.iter().all(|c| c.is_finite())
                && place.top.is_finite()
                && place.bottom.is_finite())
            {
                return refuse("A thread's position or depth is not a number.");
            }
            if place.bottom >= place.top - 1e-9 {
                return refuse("The thread's bottom must be below its top.");
            }
            self.heights.validate(place.top)?;
        }
        Ok(())
    }

    /// The places in cutting order: the nearest next, from the work zero.
    fn nearest_first(&self) -> Vec<ThreadPlace> {
        let mut left = self.places.clone();
        let mut out = Vec::with_capacity(left.len());
        let mut at = [0.0, 0.0];
        let far = |a: [f64; 2], h: &ThreadPlace| (h.center[0] - a[0]).hypot(h.center[1] - a[1]);
        while let Some(i) =
            (0..left.len()).min_by(|&a, &b| far(at, &left[a]).total_cmp(&far(at, &left[b])))
        {
            let place = left.remove(i);
            at = place.center;
            out.push(place);
        }
        out
    }
}

/// Where the tool leaves its way down for the wall, and the half circle's
/// middle between them; the wall point is on the axis' X+ side.
struct LeadArc {
    /// The way down's X from the axis.
    down: f64,
    /// The half circle's middle's X from the axis.
    middle: f64,
    ccw: bool,
    /// How far along the axis the half circle goes, along with the helix.
    rise: f64,
}

fn lead_arc(op: &ThreadMillOp, tool: &Tool, radius: f64) -> LeadArc {
    let lead = op.lead();
    if op.inside {
        LeadArc {
            down: 0.0,
            middle: radius / 2.0,
            ccw: op.ccw(),
            rise: lead / 4.0,
        }
    } else {
        let depth = op.crest / 2.0 + tool.radius() - radius;
        let a = (tool.radius() / 2.0).max((depth + BESIDE) / 2.0);
        LeadArc {
            down: radius + 2.0 * a,
            middle: radius + a,
            ccw: !op.ccw(),
            // As steep as the helix where the two meet.
            rise: PI * a * lead / (TAU * radius),
        }
    }
}

/// One turn or more at the wall from the lowest height `low`: down (or up)
/// the middle, onto the wall, round, and off it again.
fn cut(
    b: &mut PathBuilder,
    op: &ThreadMillOp,
    tool: &Tool,
    place: &ThreadPlace,
    radius: f64,
    (low, turns): (f64, f64),
    down_feed: f64,
) {
    let [cx, cy] = place.center;
    let lead = op.lead();
    let arc = lead_arc(op, tool, radius);
    let feed = op.center_feed(tool, radius);
    let high = low + 2.0 * arc.rise + turns * lead;
    let (from, way) = if op.upward() {
        (low, 1.0)
    } else {
        (high, -1.0)
    };
    let ccw = op.ccw();
    let down = [cx + arc.down, cy];
    let middle = [cx + arc.middle, cy];
    let wall = [cx + radius, cy];
    b.line([down[0], down[1], from], down_feed);
    let mut z = from + way * arc.rise;
    b.arc([wall[0], wall[1], z], middle, arc.ccw, feed);
    for _ in 0..turns as usize {
        z += way * lead;
        b.arc([wall[0], wall[1], z], [cx, cy], ccw, feed);
    }
    b.arc(
        [down[0], down[1], z + way * arc.rise],
        middle,
        arc.ccw,
        feed,
    );
}

/// The toolpath of a thread milling: thread by thread, the nearest next.
pub fn thread_mill(op: &ThreadMillOp, tool: &Tool) -> Result<Toolpath, CamError> {
    op.validate(tool)?;
    let mut b = PathBuilder::new();
    for place in op.nearest_first() {
        crate::stop::check()?;
        let stations = op
            .stations(&place)
            .map_err(|e| e.placed_at([place.center[0], place.center[1], place.top]))?;
        for (k, depth) in op.pass_depths().into_iter().enumerate() {
            let radius = op.radius(tool, depth);
            let arc = lead_arc(op, tool, radius);
            let beside = [place.center[0] + arc.down, place.center[1]];
            if k == 0 {
                b.retract_to(beside, op.heights.clearance);
                b.rapid([beside[0], beside[1], op.heights.approach()]);
            }
            // Down where nothing is known to be cut at the plunge feed; in
            // the later passes where the tool has been already.
            let down_feed = if k == 0 {
                op.cutting.plunge_feed
            } else {
                op.cutting.feed.max(op.cutting.plunge_feed)
            };
            let mut order = stations.clone();
            if !op.upward() {
                order.reverse();
            }
            for station in order {
                cut(&mut b, op, tool, &place, radius, station, down_feed);
            }
        }
        let end = b.at().map_or(place.center, |p| [p[0], p[1]]);
        b.retract_to(end, op.heights.clearance);
    }
    Ok(b.finish())
}

#[cfg(test)]
#[path = "thread_mill_tests.rs"]
mod tests;
