// SPDX-License-Identifier: MIT
//! Helical Bore: round holes and round pockets milled to size down a
//! helix (mitcad#6014). In each hole, from its top, the tool goes round
//! and round going down steadily to the bottom, then once round level
//! there. A hole too wide for one ring is cleared from the middle out:
//! the first helix is small enough to leave no core, each next one a
//! stepover wider, every one from the top to the bottom. The finishing
//! pass, when asked for, is one more helix at the wall, after the
//! roughing's. The moves are whole turns (helical arcs), so a program
//! has one line a turn where the controller takes them.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::pocket::DEFAULT_STEPOVER_SHARE;
use super::{Depths, Direction, Heights, check_mill};
use crate::CamError;
use crate::tool::{Cutting, Tool};
use crate::toolpath::{MIN_ARC_CHORD, PathBuilder, Toolpath};

/// The stock a finishing pass takes when none is given (mm): never more
/// than a quarter of the room between the tool and the wall, so that a
/// hole a little wider than the tool still has its roughing.
pub const DEFAULT_FINISH_STOCK: f64 = 0.1;

/// The most turns one helix makes.
pub const MAX_TURNS: usize = 10_000;

/// The share of the flat of the tool's end the first helix's radius is at
/// most: under one half of its width it leaves no core standing.
const FIRST_SHARE: f64 = 0.45;

/// The smallest circle the tool center goes round (its radius, mm): the
/// shortest arc the programs write ([`MIN_ARC_CHORD`]).
const MIN_RADIUS: f64 = MIN_ARC_CHORD;

/// A hole to bore.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoreHole {
    pub center: [f64; 2],
    /// The finished diameter (mm).
    pub diameter: f64,
    /// Z of its floor (of the cut's end in a through hole).
    pub bottom: f64,
}

/// The finishing pass at the wall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BoreFinish {
    /// What the roughing leaves on the wall for it (mm); none:
    /// [`DEFAULT_FINISH_STOCK`], less in a hole hardly wider than the tool.
    #[serde(default)]
    pub stock: Option<f64>,
    /// Its feed (mm/min); none: the cutting feed.
    #[serde(default)]
    pub feed: Option<f64>,
}

/// A helical bore operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HelicalBoreOp {
    pub holes: Vec<BoreHole>,
    /// Z the helices start at: the material's top.
    pub top: f64,
    pub heights: Heights,
    pub cutting: Cutting,
    /// The most a turn goes down (mm), at most the flutes' length.
    pub pitch: f64,
    /// The steepest the tool center goes down (degrees from level); none:
    /// the pitch alone.
    #[serde(default)]
    pub angle: Option<f64>,
    /// How much wider each next helix is (its radius, mm); none: 40 % of
    /// the width the tool's end cuts flat.
    #[serde(default)]
    pub stepover: Option<f64>,
    #[serde(default)]
    pub direction: Direction,
    /// Material left on the walls (mm).
    #[serde(default)]
    pub stock_to_leave: f64,
    /// The finishing pass; none: the roughing cuts to the wall.
    #[serde(default)]
    pub finish: Option<BoreFinish>,
}

/// The radii the tool center goes round in one hole.
#[derive(Clone, Debug, PartialEq)]
pub struct BoreRings {
    /// The roughing's, from the middle out.
    pub rough: Vec<f64>,
    /// The finishing pass's.
    pub finish: Option<f64>,
}

impl HelicalBoreOp {
    /// The stock the roughing leaves for the finishing pass when the tool
    /// center has `room` (mm) from a hole's middle to its wall pass; zero
    /// without a finishing pass.
    pub fn finish_stock(&self, room: f64) -> f64 {
        self.finish.map_or(0.0, |f| {
            f.stock
                .unwrap_or_else(|| DEFAULT_FINISH_STOCK.min(room / 4.0))
        })
    }

    /// The helices of a hole of `diameter`, refused in words when the
    /// tool does not fit.
    pub fn rings(&self, tool: &Tool, diameter: f64) -> Result<BoreRings, CamError> {
        let room = (diameter - tool.diameter) / 2.0;
        if !(room.is_finite() && room >= MIN_RADIUS) {
            return Err(CamError::new(
                "The tool is as wide as the hole or wider: a helical bore needs a tool narrower than the hole.",
            ));
        }
        let wall = room - self.stock_to_leave;
        if wall < MIN_RADIUS {
            return Err(CamError::new(
                "The stock to leave takes all the room beside the tool in a hole: make it smaller or choose a narrower tool.",
            ));
        }
        let rough = wall - self.finish_stock(wall);
        if rough < MIN_RADIUS {
            return Err(CamError::new(
                "The finishing pass's stock takes all the room beside the tool in a hole: make it smaller or choose a narrower tool.",
            ));
        }
        let flat = tool.flat_width();
        let first = rough.min(flat * FIRST_SHARE);
        let stepover = self.stepover.unwrap_or(flat * DEFAULT_STEPOVER_SHARE);
        let more = ((rough - first) / stepover - 1e-9).ceil().max(0.0);
        if more > MAX_TURNS as f64 {
            return Err(CamError::new(
                "The stepover is too small for the hole: make it larger.",
            ));
        }
        let more = more as usize;
        Ok(BoreRings {
            rough: (0..=more)
                .map(|i| {
                    if i == more {
                        rough
                    } else {
                        first + (rough - first) * i as f64 / more as f64
                    }
                })
                .collect(),
            finish: self.finish.map(|_| wall),
        })
    }

    /// How many turns of the tool center's `radius` go down `depth`: as
    /// few as the pitch and the angle let, the same depth each.
    fn turns(&self, radius: f64, depth: f64) -> Result<usize, CamError> {
        let most = self.angle.map_or(self.pitch, |a| {
            self.pitch.min(TAU * radius * a.to_radians().tan())
        });
        let n = depth / most;
        if !(n.is_finite() && n <= MAX_TURNS as f64) {
            return Err(CamError::new(
                "The helix would need too many turns in a hole: make the ramping angle or the pitch larger, or choose a narrower tool.",
            ));
        }
        Ok((n - 1e-9).ceil().max(1.0) as usize)
    }

    fn validate(&self, tool: &Tool) -> Result<(), CamError> {
        if self.holes.is_empty() {
            return Err(CamError::new("The helical bore has no holes."));
        }
        if self
            .holes
            .iter()
            .any(|h| !(h.center.iter().all(|c| c.is_finite()) && h.diameter.is_finite()))
        {
            return Err(CamError::new("A hole's position or size is not a number."));
        }
        if !(self.pitch.is_finite() && self.pitch > 0.0) {
            return Err(CamError::new("The pitch must be more than zero."));
        }
        if self.pitch > tool.flute_length + 1e-9 {
            return Err(CamError::new(
                "Each turn of the helix goes deeper than the tool's flutes are long: make the pitch smaller.",
            ));
        }
        if self
            .angle
            .is_some_and(|a| !(a.is_finite() && a > 0.0 && a < 90.0))
        {
            return Err(CamError::new(
                "The ramping angle must be more than 0 and less than 90 degrees.",
            ));
        }
        for hole in &self.holes {
            let depths = Depths {
                top: self.top,
                bottom: hole.bottom,
                step_down: self.pitch,
            };
            check_mill(tool, &self.cutting, &depths)?;
            // (Its refusals: a bottom not below the top, not a number.)
            if !(self.top.is_finite() && hole.bottom.is_finite()) {
                return Err(CamError::new("The depths must be numbers."));
            }
            if hole.bottom >= self.top - 1e-9 {
                return Err(CamError::new("The bottom must be below the top."));
            }
        }
        self.heights.validate(self.top)?;
        let flat = tool.flat_width();
        if flat * FIRST_SHARE < MIN_RADIUS {
            return Err(CamError::new(
                "The tool's end has no flat to clear the hole's floor with: choose a flat end mill or a smaller corner radius.",
            ));
        }
        if let Some(s) = self.stepover {
            if !(s.is_finite() && s > 0.0) {
                return Err(CamError::new("The stepover must be more than zero."));
            }
            if s > flat + 1e-9 {
                return Err(CamError::new(
                    "The stepover must not be more than the width the tool's end cuts flat.",
                ));
            }
        }
        if !self.stock_to_leave.is_finite() {
            return Err(CamError::new("The stock to leave must be a number."));
        }
        if let Some(finish) = &self.finish {
            if finish.stock.is_some_and(|s| !(s.is_finite() && s > 0.0)) {
                return Err(CamError::new(
                    "The finishing pass's stock must be more than zero.",
                ));
            }
            if finish.feed.is_some_and(|f| !(f.is_finite() && f > 0.0)) {
                return Err(CamError::new(
                    "The finishing pass's feed must be more than zero.",
                ));
            }
        }
        Ok(())
    }

    /// The holes in cutting order: the nearest next, from the work zero.
    fn nearest_first(&self) -> Vec<BoreHole> {
        let mut left = self.holes.clone();
        let mut out = Vec::with_capacity(left.len());
        let mut at = [0.0, 0.0];
        let far = |a: [f64; 2], h: &BoreHole| (h.center[0] - a[0]).hypot(h.center[1] - a[1]);
        while let Some(i) =
            (0..left.len()).min_by(|&a, &b| far(at, &left[a]).total_cmp(&far(at, &left[b])))
        {
            let hole = left.remove(i);
            at = hole.center;
            out.push(hole);
        }
        out
    }
}

/// One helix of the tool center's `radius` in `hole` from the top down,
/// the level turn at the bottom, and off the wall to the hole's middle.
/// The tool is above the helix's start.
fn helix(
    b: &mut PathBuilder,
    op: &HelicalBoreOp,
    hole: &BoreHole,
    radius: f64,
    feed: f64,
) -> Result<(), CamError> {
    let [cx, cy] = hole.center;
    let start = [cx + radius, cy];
    // Climb milling a hole's wall runs counter-clockwise inside it.
    let ccw = op.direction == Direction::Climb;
    let depth = op.top - hole.bottom;
    let turns = op.turns(radius, depth)?;
    // Down no faster than the tool plunges.
    let drop = depth / turns as f64;
    let down = drop / drop.hypot(TAU * radius);
    let slowed = feed.min(op.cutting.plunge_feed / down);
    b.line([start[0], start[1], op.top], op.cutting.plunge_feed);
    for i in 1..=turns {
        let z = if i == turns {
            hole.bottom
        } else {
            op.top - depth * i as f64 / turns as f64
        };
        b.arc([start[0], start[1], z], hole.center, ccw, slowed);
    }
    b.arc([start[0], start[1], hole.bottom], hole.center, ccw, feed);
    // Off the wall in a half circle to the middle, which this helix or the
    // one before it cleared.
    let middle = [cx, cy, hole.bottom];
    b.arc(middle, [cx + radius / 2.0, cy], ccw, feed);
    Ok(())
}

/// The toolpath of a helical bore: hole by hole, the nearest next.
pub fn helical_bore(op: &HelicalBoreOp, tool: &Tool) -> Result<Toolpath, CamError> {
    tool.validate().map_err(CamError::new)?;
    op.validate(tool)?;
    let mut b = PathBuilder::new();
    for hole in op.nearest_first() {
        crate::stop::check()?;
        let placed = |e: CamError| e.placed_at([hole.center[0], hole.center[1], op.top]);
        let rings = op.rings(tool, hole.diameter).map_err(placed)?;
        let finish_feed = op.finish.and_then(|f| f.feed).unwrap_or(op.cutting.feed);
        let passes = rings
            .rough
            .iter()
            .map(|r| (*r, op.cutting.feed))
            .chain(rings.finish.map(|r| (r, finish_feed)));
        for (k, (radius, feed)) in passes.enumerate() {
            let start = [hole.center[0] + radius, hole.center[1]];
            // Between holes up to the clearance height, within one up to
            // the retract height.
            let travel = if k == 0 {
                op.heights.clearance
            } else {
                op.heights.retract
            };
            b.retract_to(start, travel);
            b.rapid([start[0], start[1], op.heights.approach()]);
            helix(&mut b, op, &hole, radius, feed).map_err(placed)?;
        }
        b.retract_to(hole.center, op.heights.clearance);
    }
    Ok(b.finish())
}

#[cfg(test)]
#[path = "helical_bore_tests.rs"]
mod tests;
