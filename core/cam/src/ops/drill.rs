// SPDX-License-Identifier: MIT
//! Drilling: straight down at points, in pecks when asked. The moves are
//! written out here, so that the checks and the simulation see them and
//! every controller can run them; the toolpath also records them as one
//! drilling cycle, which a post-processor writes as a canned cycle (G81,
//! G83, G73) where the controller has one and the settings ask for it
//! (docs/cam.md, "Canned drilling cycles").

use serde::{Deserialize, Serialize};

use super::{Depths, Heights};
use crate::CamError;
use crate::spindle::{PartShape, SpindleAssembly, SpindleModel};
use crate::tool::{Cutting, Tool};
use crate::toolpath::P3;
use crate::toolpath::{CycleKind, DrillCycle, PathBuilder, Toolpath};

/// A drilling operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrillOp {
    /// The hole centers.
    pub points: Vec<[f64; 2]>,
    /// From the top to the bottom of the hole (the tip's Z);
    /// `step_down` is the peck depth when `peck`.
    pub depths: Depths,
    pub heights: Heights,
    /// Pecks of `depths.step_down`, back up to the retract height between
    /// them to clear the chips.
    #[serde(default)]
    pub peck: bool,
    /// With `peck`: back off a little after each peck to break the chip
    /// instead of going out of the hole.
    #[serde(default)]
    pub chip_break: bool,
    /// Whether a post-processor may write the holes as a canned cycle
    /// (when its settings ask for cycles and the controller has them).
    #[serde(default = "yes")]
    pub canned_cycle: bool,
    pub cutting: Cutting,
    /// Seconds at the bottom of each hole without pecks (H2a: spot
    /// drilling, counterboring; G82). Zero: none.
    #[serde(default)]
    pub dwell: f64,
    /// With `peck` (H2a): each peck after the first this much shorter,
    /// down to `min_peck` (the panel's Pecking Depth Reduction and Minimum
    /// Pecking Depth). The pecks then differ, which a canned cycle's one
    /// peck depth can't say: the moves are written.
    #[serde(default)]
    pub peck_reduction: f64,
    #[serde(default)]
    pub min_peck: f64,
    /// The order the holes are drilled in (idea I14); nearest first when
    /// left out.
    #[serde(default, skip_serializing_if = "HoleOrder::is_nearest")]
    pub order: HoleOrder,
    /// Tapping (H2b): each hole tapped at the spindle speed times the
    /// pitch, in and out, as the controller's tapping cycle; none: drilled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tap: Option<Tapping>,
    /// Reaming or boring (H2c): how the tool comes out of each hole; none:
    /// a drilling's rapid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bore: Option<BoreOut>,
}

/// How a reaming or boring comes out of the hole (H2c).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoreOut {
    /// At the feed, as it went in (G85, with a dwell G89).
    Feed,
    /// At the rapid rate, the spindle turning on: no post stops it (never
    /// G86), whatever the name says.
    StopSpindle,
}

/// How a drilling taps its holes (H2b).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tapping {
    /// The tap's pitch (mm per turn).
    pub pitch: f64,
    /// A left-hand thread: the spindle turns counter-clockwise going in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left_hand: bool,
    /// Rigid tapping (the feed locked to the spindle); else a floating
    /// holder, which the dwell at the bottom serves.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rigid: bool,
}

/// The order a drilling's holes are drilled in (idea I14).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoleOrder {
    /// The nearest hole next, from the work zero (as always).
    #[default]
    Nearest,
    /// In rows along X, from the lowest Y up, each row the other way
    /// (holes within 0.5 mm in Y are one row).
    Rows,
    /// As the holes were picked.
    Picked,
}

impl HoleOrder {
    pub fn is_nearest(&self) -> bool {
        *self == HoleOrder::Nearest
    }
}

/// How far apart in Y two holes may be and be in one row.
const ROW_TOLERANCE: f64 = 0.5;

/// The holes in the order they are drilled.
fn hole_order(points: &[[f64; 2]], order: HoleOrder) -> Vec<[f64; 2]> {
    match order {
        HoleOrder::Picked => points.to_vec(),
        HoleOrder::Nearest => {
            let mut left: Vec<[f64; 2]> = points.to_vec();
            let mut at = [0.0, 0.0];
            let mut out = Vec::with_capacity(left.len());
            while !left.is_empty() {
                let i = (0..left.len())
                    .min_by(|&a, &c| {
                        let da = (left[a][0] - at[0]).hypot(left[a][1] - at[1]);
                        let dc = (left[c][0] - at[0]).hypot(left[c][1] - at[1]);
                        da.total_cmp(&dc)
                    })
                    .expect("a hole");
                at = left.remove(i);
                out.push(at);
            }
            out
        }
        HoleOrder::Rows => {
            let mut sorted: Vec<[f64; 2]> = points.to_vec();
            sorted.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
            let mut rows: Vec<Vec<[f64; 2]>> = Vec::new();
            for p in sorted {
                match rows.last_mut() {
                    Some(row) if (p[1] - row[0][1]).abs() <= ROW_TOLERANCE => row.push(p),
                    _ => rows.push(vec![p]),
                }
            }
            let mut out = Vec::new();
            for (k, mut row) in rows.into_iter().enumerate() {
                row.sort_by(|a, b| a[0].total_cmp(&b[0]));
                if k % 2 == 1 {
                    row.reverse();
                }
                out.extend(row);
            }
            out
        }
    }
}

fn yes() -> bool {
    true
}

/// How far a chip-breaking peck backs off (mm).
pub const CHIP_BREAK: f64 = 0.5;

/// The shortest peck there is (mm), whatever the minimum asked.
pub const SHORTEST_PECK: f64 = 0.05;

/// The depths each peck goes to with a reduction (H2a): the first
/// `step_down` below the top, each next `reduction` shorter but no shorter
/// than `min_peck` (nor [`SHORTEST_PECK`]), the last at the bottom.
pub fn reduced_levels(
    depths: &Depths,
    reduction: f64,
    min_peck: f64,
) -> Result<Vec<f64>, CamError> {
    if !(depths.step_down.is_finite() && depths.step_down > 0.0) {
        return Err(CamError::new("The peck depth must be more than zero."));
    }
    if !(reduction.is_finite() && reduction >= 0.0 && min_peck.is_finite() && min_peck >= 0.0) {
        return Err(CamError::new(
            "The pecking depth reduction and the minimum pecking depth must be zero or more.",
        ));
    }
    if depths.bottom >= depths.top {
        return Err(CamError::new("The bottom must be below the top."));
    }
    let shortest = min_peck.max(SHORTEST_PECK);
    let mut peck = depths.step_down.max(shortest);
    let mut z = depths.top;
    let mut levels = Vec::new();
    loop {
        z -= peck;
        if z <= depths.bottom + 1e-9 {
            levels.push(depths.bottom);
            return Ok(levels);
        }
        levels.push(z);
        peck = (peck - reduction).max(shortest);
    }
}

/// How far the tool keeps from anything on a hop between holes at the
/// retract height (mm), above it and beside it (B1).
pub const HOP_MARGIN: f64 = 1.0;

/// The radius a holder nobody described is taken to have (mm), from the
/// gauge line up: about an ER32 nut or a BT40 flange.
pub const UNKNOWN_HOLDER_RADIUS: f64 = 25.0;

/// Whether the tool may go from one hole to the next along the retract
/// height instead of up to the clearance height (B1). The obstacles are
/// what the tool must not meet, in work coordinates: the stock as it is
/// before anything is cut (stock only loses material, and the drilling
/// may run on its own) and the fixtures. A hop stays low only when every
/// obstacle taller than the retract height less [`HOP_MARGIN`] keeps
/// [`HOP_MARGIN`] away from each part of the tool and its holder that
/// comes down as low as that obstacle's top.
#[derive(Clone, Debug, Default)]
pub struct HopCheck {
    obstacles: Vec<[P3; 3]>,
    /// The tool's parts: (their bottom above the tip, their widest
    /// radius), lowest first.
    reach: Vec<(f64, f64)>,
}

impl HopCheck {
    /// The check for `tool` in `model`'s holder or spindle nose (none
    /// known: a holder [`UNKNOWN_HOLDER_RADIUS`] wide from the gauge line
    /// up) among `obstacles`.
    pub fn new(obstacles: Vec<[P3; 3]>, model: &SpindleModel, tool: &Tool) -> HopCheck {
        let mut reach: Vec<(f64, f64)> = SpindleAssembly::new(model, tool)
            .parts
            .iter()
            .flat_map(|part| -> Vec<(f64, f64)> {
                match &part.shape {
                    PartShape::Revolved { sections } => sections
                        .iter()
                        .map(|s| (s.z0.min(s.z1), s.r0.max(s.r1) + part.margin))
                        .collect(),
                    PartShape::Mesh { triangles } => {
                        let low = triangles
                            .iter()
                            .flatten()
                            .map(|p| p[2])
                            .fold(f64::INFINITY, f64::min);
                        let wide = triangles
                            .iter()
                            .flatten()
                            .map(|p| p[0].hypot(p[1]))
                            .fold(0.0, f64::max);
                        if low.is_finite() {
                            vec![(low, wide + part.margin)]
                        } else {
                            Vec::new()
                        }
                    }
                }
            })
            .collect();
        if model.parts.is_empty() {
            reach.push((tool.length.max(0.0), UNKNOWN_HOLDER_RADIUS));
        }
        reach.push((0.0, tool.radius().max(0.0)));
        reach.sort_by(|a, b| a.0.total_cmp(&b.0));
        HopCheck { obstacles, reach }
    }

    /// The widest part of the tool that comes down to `height` above the
    /// tip.
    fn radius_up_to(&self, height: f64) -> f64 {
        self.reach
            .iter()
            .take_while(|(bottom, _)| *bottom <= height)
            .map(|(_, r)| *r)
            .fold(0.0, f64::max)
    }

    /// Whether the tool's tip may go straight from `from` to `to` at the
    /// height `z`.
    pub fn clear(&self, from: [f64; 2], to: [f64; 2], z: f64) -> bool {
        self.obstacles.iter().all(|t| {
            let top = t[0][2].max(t[1][2]).max(t[2][2]);
            if top <= z - HOP_MARGIN {
                return true;
            }
            let r = self.radius_up_to(top - z + HOP_MARGIN) + HOP_MARGIN;
            let lo = [
                t[0][0].min(t[1][0]).min(t[2][0]),
                t[0][1].min(t[1][1]).min(t[2][1]),
            ];
            let hi = [
                t[0][0].max(t[1][0]).max(t[2][0]),
                t[0][1].max(t[1][1]).max(t[2][1]),
            ];
            // Far off the hop's box: no need to measure.
            if (0..2).any(|k| lo[k] > from[k].max(to[k]) + r || hi[k] < from[k].min(to[k]) - r) {
                return true;
            }
            segment_triangle_distance(from, to, t) >= r
        })
    }
}

/// The distance in X and Y between the segment `a`-`b` and the triangle
/// `t` seen from above (zero where they overlap).
fn segment_triangle_distance(a: [f64; 2], b: [f64; 2], t: &[P3; 3]) -> f64 {
    let v = [[t[0][0], t[0][1]], [t[1][0], t[1][1]], [t[2][0], t[2][1]]];
    if inside_triangle(a, &v) || inside_triangle(b, &v) {
        return 0.0;
    }
    (0..3)
        .map(|i| segment_distance(a, b, v[i], v[(i + 1) % 3]))
        .fold(f64::INFINITY, f64::min)
}

fn cross(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Whether `p` is inside (or on) a triangle of some area.
fn inside_triangle(p: [f64; 2], v: &[[f64; 2]; 3]) -> bool {
    if cross(v[0], v[1], v[2]).abs() <= 1e-12 {
        return false;
    }
    let d = [
        cross(v[0], v[1], p),
        cross(v[1], v[2], p),
        cross(v[2], v[0], p),
    ];
    d.iter().all(|x| *x >= 0.0) || d.iter().all(|x| *x <= 0.0)
}

fn point_segment_distance(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    let s = if len2 > 0.0 {
        (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - s * ab[0]).hypot(p[1] - a[1] - s * ab[1])
}

/// The distance between two segments in the plane (zero where they
/// cross).
fn segment_distance(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> f64 {
    let d1 = cross(a, b, c);
    let d2 = cross(a, b, d);
    let d3 = cross(c, d, a);
    let d4 = cross(c, d, b);
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return 0.0;
    }
    point_segment_distance(a, c, d)
        .min(point_segment_distance(b, c, d))
        .min(point_segment_distance(c, a, b))
        .min(point_segment_distance(d, a, b))
}

/// The toolpath of a drilling operation (plunges at the plunge feed),
/// up to the clearance height between holes.
pub fn drill(op: &DrillOp, tool: &Tool) -> Result<Toolpath, CamError> {
    drill_with(op, tool, None)
}

/// [`drill`], with the hops between holes along the retract height where
/// `hops` finds the way clear (B1); up to the clearance height elsewhere
/// and after the last hole.
pub fn drill_with(
    op: &DrillOp,
    tool: &Tool,
    hops: Option<&HopCheck>,
) -> Result<Toolpath, CamError> {
    tool.validate().map_err(CamError::new)?;
    op.cutting.validate().map_err(CamError::new)?;
    op.heights.validate(op.depths.top)?;
    if op.points.is_empty() {
        return Err(CamError::new("The drilling has no holes."));
    }
    if op
        .points
        .iter()
        .any(|p| !(p[0].is_finite() && p[1].is_finite()))
    {
        return Err(CamError::new("A hole's position is not a number."));
    }
    // A hole deeper than the flutes is the model's note, not a refusal.
    if !(op.dwell.is_finite() && op.dwell >= 0.0) {
        return Err(CamError::new("The dwell must be zero or more seconds."));
    }
    if op.peck && op.dwell > 0.0 {
        return Err(CamError::new(
            "A dwell at the bottom is for drilling in one go, not with pecks.",
        ));
    }
    if let Some(tap) = &op.tap {
        return tap_holes(op, tap, hops);
    }
    if op.bore.is_some() && op.peck {
        return Err(CamError::new(
            "A reamer or a boring bar goes in and out in one go: no pecks.",
        ));
    }
    let reduced = op.peck && op.peck_reduction > 0.0;
    let levels = if reduced {
        reduced_levels(&op.depths, op.peck_reduction, op.min_peck)?
    } else if op.peck {
        op.depths.levels()?
    } else {
        if op.depths.bottom >= op.depths.top {
            return Err(CamError::new("The bottom must be below the top."));
        }
        vec![op.depths.bottom]
    };
    let feed = op.cutting.plunge_feed;
    let chip_break = op.peck && op.chip_break;
    let mut b = PathBuilder::new();
    let mut dwells: Vec<crate::toolpath::Dwell> = Vec::new();
    let mut order: Vec<[f64; 2]> = Vec::new();
    // In the order asked (idea I14): the nearest hole next by default.
    let mut at = [0.0, 0.0];
    for p in hole_order(&op.points, op.order) {
        // After a hole the tool is at the retract height above it: on
        // along it where the way is clear (B1), else up and over.
        let low = !order.is_empty() && hops.is_some_and(|h| h.clear(at, p, op.heights.retract));
        order.push(p);
        if low {
            b.rapid([p[0], p[1], op.heights.retract]);
        } else {
            b.retract_to(p, op.heights.clearance);
            b.rapid([p[0], p[1], op.heights.retract]);
        }
        let mut done = op.heights.retract;
        for (k, &z) in levels.iter().enumerate() {
            if chip_break {
                // Straight on from where the last peck backed off to.
                b.line([p[0], p[1], z], feed);
                if k + 1 < levels.len() {
                    b.rapid([p[0], p[1], (z + CHIP_BREAK).min(op.heights.retract)]);
                }
                continue;
            }
            if done < op.heights.retract {
                // Back into the hole fast to just above where the last
                // peck ended.
                b.rapid([p[0], p[1], (done + 0.5).min(op.heights.retract)]);
            }
            b.line([p[0], p[1], z], feed);
            if op.dwell > 0.0 {
                dwells.push(crate::toolpath::Dwell {
                    after: b.len() - 1,
                    seconds: op.dwell,
                });
            }
            done = z;
            // Out at the feed when reaming or boring (H2c), else fast.
            if op.bore == Some(BoreOut::Feed) {
                b.line([p[0], p[1], op.heights.retract], feed);
            } else {
                b.rapid([p[0], p[1], op.heights.retract]);
            }
        }
        if chip_break {
            b.rapid([p[0], p[1], op.heights.retract]);
        }
        at = p;
    }
    let end = b.at().expect("the tool is placed");
    b.rapid([end[0], end[1], op.heights.clearance]);
    let mut path = b.finish();
    path.dwells = dwells;
    // Pecks of differing depths have no canned cycle (H2a).
    if op.canned_cycle && !reduced {
        // Everything after the first rapid (to above the first hole at the
        // clearance height) is the cycle.
        let kind = match (op.peck, chip_break) {
            // H2c.
            (false, _) if op.bore == Some(BoreOut::StopSpindle) => CycleKind::BoreStop,
            (false, _) if op.bore == Some(BoreOut::Feed) && op.dwell > 0.0 => CycleKind::BoreDwell,
            (false, _) if op.bore == Some(BoreOut::Feed) => CycleKind::Ream,
            (false, _) if op.dwell > 0.0 => CycleKind::Dwell,
            (false, _) => CycleKind::Drill,
            (true, false) => CycleKind::Peck,
            (true, true) => CycleKind::ChipBreak,
        };
        let peck = if op.peck {
            (op.depths.top - op.depths.bottom) / levels.len() as f64
        } else {
            0.0
        };
        path.cycles.push(DrillCycle {
            first: 1,
            count: path.moves.len() - 1,
            kind,
            holes: order,
            clearance: op.heights.clearance,
            retract: op.heights.retract,
            bottom: op.depths.bottom,
            peck,
            feed,
            dwell: op.dwell,
            pitch: 0.0,
            rigid: false,
        });
    }
    Ok(path)
}

/// The toolpath of a tapping drilling (H2b), checked as [`drill_with`]
/// checks: at each hole down from the retract height to the bottom and
/// back up, both at the spindle speed times the pitch (the spindle turns
/// the other way coming out), between holes as a drilling goes. Always a
/// tapping cycle: a post writes it as the controller's cycle or refuses.
fn tap_holes(op: &DrillOp, tap: &Tapping, hops: Option<&HopCheck>) -> Result<Toolpath, CamError> {
    if !(tap.pitch.is_finite() && tap.pitch > 0.0) {
        return Err(CamError::new("The tap's pitch must be more than zero."));
    }
    if op.peck {
        return Err(CamError::new(
            "A tap goes in and out in one go: tapping takes no pecks.",
        ));
    }
    if !(op.cutting.spindle_rpm.is_finite() && op.cutting.spindle_rpm > 0.0) {
        return Err(CamError::new(
            "Tapping needs a spindle speed: the feed is the speed times the pitch.",
        ));
    }
    if op.depths.bottom >= op.depths.top {
        return Err(CamError::new("The bottom must be below the top."));
    }
    if op.depths.bottom >= op.heights.retract {
        return Err(CamError::new(
            "The bottom must be below the retract height.",
        ));
    }
    // The programs give the speed in whole turns: the feed is that speed's.
    let speed = op.cutting.spindle_rpm.round();
    if speed < 1.0 {
        return Err(CamError::new(
            "Tapping needs a spindle speed of at least one turn a minute.",
        ));
    }
    let feed = speed * tap.pitch;
    let mut b = PathBuilder::new();
    let order = hole_order(&op.points, op.order);
    // A tapping cycle has one height between all its holes, and a tap is
    // never written as moves: along the Retract Height only when every way
    // is clear there.
    let low = hops.is_some_and(|h| {
        order
            .windows(2)
            .all(|w| h.clear(w[0], w[1], op.heights.retract))
    });
    for (k, p) in order.iter().copied().enumerate() {
        if low && k > 0 {
            b.rapid([p[0], p[1], op.heights.retract]);
        } else {
            b.retract_to(p, op.heights.clearance);
            b.rapid([p[0], p[1], op.heights.retract]);
        }
        b.line([p[0], p[1], op.depths.bottom], feed);
        b.line([p[0], p[1], op.heights.retract], feed);
    }
    let end = b.at().expect("the tool is placed");
    b.rapid([end[0], end[1], op.heights.clearance]);
    let mut path = b.finish();
    path.cycles.push(DrillCycle {
        first: 1,
        count: path.moves.len() - 1,
        kind: if tap.left_hand {
            CycleKind::TapLeft
        } else {
            CycleKind::Tap
        },
        holes: order,
        clearance: op.heights.clearance,
        retract: op.heights.retract,
        bottom: op.depths.bottom,
        peck: 0.0,
        feed,
        dwell: if tap.rigid { 0.0 } else { op.dwell },
        pitch: tap.pitch,
        rigid: tap.rigid,
    });
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolpath::Move;

    fn op(peck: bool) -> DrillOp {
        DrillOp {
            dwell: 0.0,
            min_peck: 0.0,
            peck_reduction: 0.0,
            points: vec![[30.0, 0.0], [10.0, 0.0]],
            depths: Depths {
                top: 0.0,
                bottom: -9.0,
                step_down: 3.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            peck,
            chip_break: false,
            canned_cycle: true,
            cutting: Cutting {
                spindle_rpm: 3000.0,
                feed: 200.0,
                plunge_feed: 150.0,
                ramp_feed: None,
            },
            order: Default::default(),
            tap: None,
            bore: None,
        }
    }

    #[test]
    fn holes_are_drilled_nearest_first_in_one_go() {
        let mut t = Tool::flat_end_mill(5, 5.0);
        t.shape = crate::tool::ToolShape::Drill { point_angle: 118.0 };
        let p = drill(&op(false), &t).unwrap();
        let cuts: Vec<[f64; 3]> = p
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Line { .. }))
            .map(|m| m.to())
            .collect();
        assert_eq!(cuts, vec![[10.0, 0.0, -9.0], [30.0, 0.0, -9.0]]);
        assert_eq!(p.moves.last().unwrap().to()[2], 10.0);
    }

    #[test]
    fn pecks_retract_and_come_back_above_the_last_depth() {
        let t = Tool::flat_end_mill(5, 5.0);
        let p = drill(&op(true), &t).unwrap();
        let first_hole: Vec<Move> = p.moves.iter().take(9).cloned().collect();
        assert_eq!(
            first_hole,
            vec![
                Move::Rapid {
                    to: [10.0, 0.0, 10.0]
                },
                Move::Rapid {
                    to: [10.0, 0.0, 2.0]
                },
                Move::Line {
                    to: [10.0, 0.0, -3.0],
                    feed: 150.0
                },
                Move::Rapid {
                    to: [10.0, 0.0, 2.0]
                },
                Move::Rapid {
                    to: [10.0, 0.0, -2.5]
                },
                Move::Line {
                    to: [10.0, 0.0, -6.0],
                    feed: 150.0
                },
                Move::Rapid {
                    to: [10.0, 0.0, 2.0]
                },
                Move::Rapid {
                    to: [10.0, 0.0, -5.5]
                },
                Move::Line {
                    to: [10.0, 0.0, -9.0],
                    feed: 150.0
                },
            ]
        );
    }

    /// A box's top and sides as triangles (what the hop check reads).
    fn block(min: P3, max: P3) -> Vec<[P3; 3]> {
        let c = |x: f64, y: f64, z: f64| [x, y, z];
        let (a, b) = (min, max);
        let quad = |p: [P3; 4]| vec![[p[0], p[1], p[2]], [p[0], p[2], p[3]]];
        [
            quad([
                c(a[0], a[1], b[2]),
                c(b[0], a[1], b[2]),
                c(b[0], b[1], b[2]),
                c(a[0], b[1], b[2]),
            ]),
            quad([
                c(a[0], a[1], a[2]),
                c(b[0], a[1], a[2]),
                c(b[0], a[1], b[2]),
                c(a[0], a[1], b[2]),
            ]),
            quad([
                c(a[0], b[1], a[2]),
                c(b[0], b[1], a[2]),
                c(b[0], b[1], b[2]),
                c(a[0], b[1], b[2]),
            ]),
            quad([
                c(a[0], a[1], a[2]),
                c(a[0], b[1], a[2]),
                c(a[0], b[1], b[2]),
                c(a[0], a[1], b[2]),
            ]),
            quad([
                c(b[0], a[1], a[2]),
                c(b[0], b[1], a[2]),
                c(b[0], b[1], b[2]),
                c(b[0], a[1], b[2]),
            ]),
        ]
        .concat()
    }

    fn row_of_three() -> DrillOp {
        let mut o = op(false);
        o.points = vec![[30.0, 0.0], [10.0, 0.0], [50.0, 0.0]];
        o
    }

    fn drill_tool() -> Tool {
        // 5 mm: flutes 15 mm, 20 mm out of the holder.
        let mut t = Tool::flat_end_mill(5, 5.0);
        t.shape = crate::tool::ToolShape::Drill { point_angle: 118.0 };
        t
    }

    /// The heights the tool goes across at between holes, in order.
    fn hop_heights(p: &Toolpath) -> Vec<f64> {
        // The first move comes in from wherever the tool was.
        std::iter::once(p.moves[0].to()[2])
            .chain(p.moves.windows(2).filter_map(|w| {
                let (a, b) = (w[0].to(), w[1].to());
                ((a[0] - b[0]).abs() > 1e-9 || (a[1] - b[1]).abs() > 1e-9).then_some(b[2])
            }))
            .collect()
    }

    const STOCK: (P3, P3) = ([-20.0, -20.0, -30.0], [80.0, 20.0, 0.0]);

    #[test]
    fn over_a_flat_stock_the_tool_goes_from_hole_to_hole_at_the_retract_height() {
        let t = drill_tool();
        let check = HopCheck::new(block(STOCK.0, STOCK.1), &SpindleModel::default(), &t);
        let p = drill_with(&row_of_three(), &t, Some(&check)).unwrap();
        // To the first hole at the clearance height, then along at 2.
        assert_eq!(hop_heights(&p), vec![10.0, 2.0, 2.0]);
        assert_eq!(p.moves.last().unwrap().to(), [50.0, 0.0, 10.0]);
        // The same holes, the same cuts.
        let cuts = |p: &Toolpath| -> Vec<Move> {
            p.moves
                .iter()
                .filter(|m| matches!(m, Move::Line { .. }))
                .cloned()
                .collect()
        };
        let old = drill(&row_of_three(), &t).unwrap();
        assert_eq!(cuts(&p), cuts(&old));
        assert_eq!(hop_heights(&old), vec![10.0, 10.0, 10.0]);
        assert_eq!(p.cycles[0].holes, old.cycles[0].holes);
    }

    #[test]
    fn a_clamp_between_two_holes_sends_the_tool_up_and_over_it_only_there() {
        let t = drill_tool();
        let mut obstacles = block(STOCK.0, STOCK.1);
        obstacles.extend(block([18.0, -5.0, -10.0], [22.0, 5.0, 15.0]));
        let check = HopCheck::new(obstacles, &SpindleModel::default(), &t);
        let p = drill_with(&row_of_three(), &t, Some(&check)).unwrap();
        assert_eq!(hop_heights(&p), vec![10.0, 10.0, 2.0]);
    }

    #[test]
    fn stock_within_the_margin_of_the_retract_height_keeps_the_hops_up() {
        let t = drill_tool();
        // Holes on a floor 10 mm down, stock not cut: the old program.
        let mut o = row_of_three();
        o.depths.top = -10.0;
        o.depths.bottom = -14.0;
        o.heights.retract = -8.0;
        let check = HopCheck::new(block(STOCK.0, STOCK.1), &SpindleModel::default(), &t);
        assert_eq!(
            drill_with(&o, &t, Some(&check)).unwrap(),
            drill(&o, &t).unwrap()
        );
        // Stock 1.5 mm under the retract height clears; 0.5 mm doesn't.
        let o = row_of_three();
        let near = |top: f64| {
            let c = HopCheck::new(
                block(STOCK.0, [STOCK.1[0], STOCK.1[1], top]),
                &SpindleModel::default(),
                &t,
            );
            hop_heights(&drill_with(&o, &t, Some(&c)).unwrap())
        };
        assert_eq!(near(0.5), vec![10.0, 2.0, 2.0]);
        assert_eq!(near(1.5), vec![10.0, 10.0, 10.0]);
    }

    #[test]
    fn the_holder_counts_where_an_obstacle_reaches_up_to_it() {
        let t = drill_tool();
        let holder = SpindleModel::from_holder("H", &[[10.0, 0.0], [10.0, 40.0]]).unwrap();
        let heights = |clamp_top: f64, y: f64, model: &SpindleModel| {
            let mut obstacles = block(STOCK.0, STOCK.1);
            obstacles.extend(block([15.0, y, -10.0], [25.0, y + 4.0, clamp_top]));
            let c = HopCheck::new(obstacles, model, &t);
            hop_heights(&drill_with(&row_of_three(), &t, Some(&c)).unwrap())
        };
        // A low clamp 10 mm beside the way: only the drill comes down to
        // its top, 3.5 mm wide with the margin.
        assert_eq!(heights(15.0, 10.0, &holder), vec![10.0, 2.0, 2.0]);
        assert_eq!(
            heights(15.0, 10.0, &SpindleModel::default()),
            vec![10.0, 2.0, 2.0]
        );
        // A tall one up to the holder (from 20 mm above the tip): 11 mm
        // with the margin reaches it at 10 mm, not at 15 mm.
        assert_eq!(heights(30.0, 10.0, &holder), vec![10.0, 10.0, 2.0]);
        assert_eq!(heights(30.0, 15.0, &holder), vec![10.0, 2.0, 2.0]);
        // A holder nobody described is taken 25 mm wide: the clamp is
        // 15.8 mm from the second hop too.
        assert_eq!(
            heights(30.0, 15.0, &SpindleModel::default()),
            vec![10.0, 10.0, 10.0]
        );
    }

    #[test]
    fn pecks_and_chip_breaks_hop_from_where_the_hole_ends() {
        let t = drill_tool();
        let check = HopCheck::new(block(STOCK.0, STOCK.1), &SpindleModel::default(), &t);
        for chip_break in [false, true] {
            let mut o = row_of_three();
            o.peck = true;
            o.chip_break = chip_break;
            let p = drill_with(&o, &t, Some(&check)).unwrap();
            assert_eq!(hop_heights(&p), vec![10.0, 2.0, 2.0], "{chip_break}");
            // Never deeper than the retract height going across.
            for w in p.moves.windows(2) {
                let (a, b) = (w[0].to(), w[1].to());
                if (a[0] - b[0]).abs() > 1e-9 {
                    assert!(a[2] >= 2.0 && b[2] >= 2.0, "{a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_hole_deeper_than_the_flutes_is_drilled() {
        // The model notes it and does not refuse it.
        let mut t = Tool::flat_end_mill(5, 2.0);
        t.flute_length = 5.0;
        assert!(drill(&op(false), &t).is_ok());
    }

    #[test]
    fn chip_breaking_pecks_back_off_a_little_and_the_holes_are_one_cycle() {
        let t = Tool::flat_end_mill(5, 5.0);
        let mut o = op(true);
        o.chip_break = true;
        let p = drill(&o, &t).unwrap();
        let first_hole: Vec<[f64; 3]> = p.moves.iter().take(8).map(|m| m.to()).collect();
        assert_eq!(
            first_hole,
            vec![
                [10.0, 0.0, 10.0],
                [10.0, 0.0, 2.0],
                [10.0, 0.0, -3.0],
                [10.0, 0.0, -2.5],
                [10.0, 0.0, -6.0],
                [10.0, 0.0, -5.5],
                [10.0, 0.0, -9.0],
                [10.0, 0.0, 2.0],
            ]
        );
        assert_eq!(
            p.cycles,
            vec![DrillCycle {
                dwell: 0.0,
                first: 1,
                count: p.moves.len() - 1,
                kind: CycleKind::ChipBreak,
                holes: vec![[10.0, 0.0], [30.0, 0.0]],
                clearance: 10.0,
                retract: 2.0,
                bottom: -9.0,
                peck: 3.0,
                feed: 150.0,
                pitch: 0.0,
                rigid: false,
            }]
        );
        assert_eq!(
            drill(&op(false), &t).unwrap().cycles[0].kind,
            CycleKind::Drill
        );
        assert_eq!(
            drill(&op(true), &t).unwrap().cycles[0].kind,
            CycleKind::Peck
        );
        o.canned_cycle = false;
        assert!(drill(&o, &t).unwrap().cycles.is_empty());
    }

    #[test]
    fn holes_go_in_rows_or_as_picked_when_asked() {
        // Idea I14: two rows of three, picked jumbled.
        let picked = vec![
            [20.0, 10.0],
            [0.0, 0.2],
            [10.0, 10.1],
            [20.0, 0.0],
            [0.0, 10.0],
            [10.0, 0.0],
        ];
        assert_eq!(hole_order(&picked, HoleOrder::Picked), picked);
        assert_eq!(
            hole_order(&picked, HoleOrder::Rows),
            vec![
                [0.0, 0.2],
                [10.0, 0.0],
                [20.0, 0.0],
                [20.0, 10.0],
                [10.0, 10.1],
                [0.0, 10.0]
            ],
            "the first row along +X, the next back"
        );
        // Nearest first from the work zero, as always.
        assert_eq!(hole_order(&picked, HoleOrder::Nearest)[0], [0.0, 0.2]);
    }
}
