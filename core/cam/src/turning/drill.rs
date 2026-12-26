// SPDX-License-Identifier: MIT
//! Drilling on the spindle's axis: the part turns, the drill stands still
//! in a static holder on the turret at X 0 and feeds along Z. Its moves
//! are written out, pecks too: a lathe program runs in the XZ plane (G18),
//! where LinuxCNC's drilling cycles drill along Y. A tap goes in and out
//! in step with the spindle ([`TurnMove::Tap`]), which reverses at the
//! thread's end.

use serde::{Deserialize, Serialize};

use super::tool::{TurningTool, TurningToolKind};
use super::{TurnMove, TurnPart, TurnPath, TurnSpindle, TurningProgramOp};
use crate::CamError;
use crate::program::SpindleDirection;

/// How far a chip-breaking peck backs off, and how far above the last
/// peck's bottom the rapid back into the hole stops (mm).
const BACK_OFF: f64 = 0.5;

/// How far past the part's back a through bore is drilled when no depth is
/// given: a boring bar's nose goes past it too.
const PAST_BACK: f64 = 2.0;

/// The most pecks one hole takes.
const MOST_PECKS: usize = 1000;

/// How the drill comes back on its way down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Pecking {
    /// Down in one go.
    #[default]
    None,
    /// A little back after every `depth`, to break the chip.
    ChipBreak { depth: f64 },
    /// Out of the hole after every `depth`, to clear the chips.
    FullRetract { depth: f64 },
}

/// Drilling on center down to `z` (work Z): the drill's full diameter gets
/// there, its point goes deeper; with `tip` the point itself stops there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrillOp {
    pub z: f64,
    #[serde(default)]
    pub tip: bool,
    #[serde(default)]
    pub peck: Pecking,
    pub clearance: f64,
    /// mm/rev.
    pub feed: f64,
}

/// A hole on the axis: `radius` wide down to `z` (work Z), its point below.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrilledHole {
    pub radius: f64,
    pub z: f64,
}

/// How far a drill's point, flat `tip_diameter` wide, stands out in front
/// of its full diameter.
pub fn point_length(diameter: f64, point_angle: f64, tip_diameter: f64) -> f64 {
    if point_angle >= 180.0 - 1e-9 {
        return 0.0;
    }
    0.5 * (diameter - tip_diameter) / (0.5 * point_angle).to_radians().tan()
}

/// Where to drill for the part's own bore (work Z), and whether the drill's
/// point stops there: past the part's back with the full diameter for a
/// through bore, the point at the bottom of a blind one, so that it does
/// not cut into the floor. None without a bore.
pub fn bore_bottom(part: &TurnPart) -> Option<(f64, bool)> {
    let bottom = part.inside.iter().map(|v| v.z).reduce(f64::min)?;
    if bottom <= part.back_z() + 1e-6 {
        Some((part.back_z() - PAST_BACK, false))
    } else {
        Some((bottom, true))
    }
}

fn err(text: impl Into<String>) -> CamError {
    CamError::new(text)
}

fn positive(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// The drill's size, or a refusal for another tool.
fn size(tool: &TurningTool) -> Result<(f64, f64), CamError> {
    match tool.kind {
        TurningToolKind::Drill {
            diameter,
            point_angle,
            tip_diameter,
        } => Ok((diameter, point_length(diameter, point_angle, tip_diameter))),
        _ => Err(err(
            "Drilling on center needs a drill, a spot drill, a countersink or a reamer.",
        )),
    }
}

impl DrillOp {
    /// Where the drill's point stops (work Z).
    pub fn tip_z(&self, tool: &TurningTool) -> Result<f64, CamError> {
        let (_, point) = size(tool)?;
        Ok(if self.tip { self.z } else { self.z - point })
    }

    /// The hole it leaves: as wide as the drill down to where its full
    /// diameter gets; none where only its point goes into the stock.
    pub fn hole(
        &self,
        part: &TurnPart,
        tool: &TurningTool,
    ) -> Result<Option<DrilledHole>, CamError> {
        let (diameter, point) = size(tool)?;
        let z = if self.tip { self.z + point } else { self.z };
        let face = part.stock_face.max(part.face_z());
        Ok((z < face - 1e-9).then_some(DrilledHole {
            radius: 0.5 * diameter,
            z,
        }))
    }
}

/// The drilling's moves. The drill comes to the front of the stock outside
/// it, goes to the axis there, down, and the same way back: it moves along
/// X only in front of the stock, whatever was cut before.
pub fn drill(part: &TurnPart, op: &DrillOp, tool: &TurningTool) -> Result<TurnPath, CamError> {
    part.validate().map_err(err)?;
    let (diameter, _) = size(tool)?;
    if !(positive(op.clearance) && positive(op.feed)) {
        return Err(err(
            "Drilling on center needs a clearance and a feed above zero.",
        ));
    }
    if diameter >= 2.0 * part.stock_radius {
        return Err(err("The drill is as wide as the stock."));
    }
    let bottom = op.tip_z(tool)?;
    let face = part.stock_face.max(part.face_z());
    if !(bottom.is_finite() && bottom < face - 1e-9) {
        return Err(err(
            "The hole's bottom is in front of the stock: give a Z behind its face.",
        ));
    }
    let above = face + op.clearance;
    let outside = part.stock_radius + 0.5 * diameter + op.clearance;
    let (step, full) = match op.peck {
        Pecking::None => (f64::INFINITY, false),
        Pecking::ChipBreak { depth } => (depth, false),
        Pecking::FullRetract { depth } => (depth, true),
    };
    if step.is_nan() || step <= 0.0 {
        return Err(err("The peck depth must be above zero."));
    }
    let total = face - bottom;
    if total / step > MOST_PECKS as f64 {
        return Err(err(
            "The peck depth is too small for the hole: it takes more than 1000 pecks.",
        ));
    }
    let mut moves = vec![
        TurnMove::Rapid {
            to: [outside, above],
        },
        TurnMove::Rapid { to: [0.0, above] },
    ];
    // Pecks counted from the stock's face, the last one what is left.
    let pecks = ((total / step - 1e-9).ceil() as usize).max(1);
    for k in 1..=pecks {
        let z = if k == pecks {
            bottom
        } else {
            face - step * k as f64
        };
        moves.push(TurnMove::Line {
            to: [0.0, z],
            feed: op.feed,
        });
        if k < pecks {
            // Never above the clearance, nor back down to uncut metal.
            let back = (z + BACK_OFF).min(above);
            if full {
                moves.push(TurnMove::Rapid { to: [0.0, above] });
            }
            moves.push(TurnMove::Rapid { to: [0.0, back] });
        }
    }
    moves.push(TurnMove::Rapid { to: [0.0, above] });
    moves.push(TurnMove::Rapid {
        to: [outside, above],
    });
    Ok(TurnPath { moves, cycle: None })
}

/// Tapping on center: the tap's end goes to `z` (work Z).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TapOp {
    pub z: f64,
    pub clearance: f64,
}

/// How many pitches in front of the stock a tap starts at least, for its
/// feed to get in step with the spindle in the air.
const PITCHES_IN_FRONT: f64 = 3.0;

/// The tapping's moves: to the axis in front of the stock as a drill goes
/// there, in to `op.z` and out again in step with the spindle, and away.
/// It moves along X only with the tap out of the part.
pub fn tap(part: &TurnPart, op: &TapOp, tool: &TurningTool) -> Result<TurnPath, CamError> {
    part.validate().map_err(err)?;
    let TurningToolKind::Tap {
        diameter, pitch, ..
    } = tool.kind
    else {
        return Err(err("Tapping on center needs a tap."));
    };
    if !positive(op.clearance) {
        return Err(err("Tapping on center needs a clearance above zero."));
    }
    if diameter >= 2.0 * part.stock_radius {
        return Err(err("The tap is as wide as the stock."));
    }
    let face = part.stock_face.max(part.face_z());
    if !(op.z.is_finite() && op.z < face - 1e-9) {
        return Err(err(
            "The thread's end is in front of the stock: give a Z behind its face.",
        ));
    }
    let above = face + op.clearance.max(PITCHES_IN_FRONT * pitch);
    let outside = part.stock_radius + 0.5 * diameter + op.clearance;
    Ok(TurnPath {
        moves: vec![
            TurnMove::Rapid {
                to: [outside, above],
            },
            TurnMove::Rapid { to: [0.0, above] },
            TurnMove::Tap {
                to: [0.0, op.z],
                pitch,
            },
            TurnMove::Tap {
                to: [0.0, above],
                pitch,
            },
            TurnMove::Rapid {
                to: [outside, above],
            },
        ],
        cycle: None,
    })
}

/// Refuses an operation that would break its tap or tap without one: a
/// tap only taps, at a constant speed and the way its hand cuts, straight
/// in along the axis at its own pitch and straight back out; no other
/// tool taps.
pub(super) fn check_tapping(op: &TurningProgramOp) -> Result<(), CamError> {
    let refuse = |what: &str| Err(err(format!("{}: {what}", op.name)));
    let moves = &op.path.moves;
    let TurningToolKind::Tap {
        pitch, left_hand, ..
    } = op.tool.kind
    else {
        return if moves.iter().any(|m| matches!(m, TurnMove::Tap { .. })) {
            refuse("only a tap taps.")
        } else {
            Ok(())
        };
    };
    if !matches!(op.spindle, TurnSpindle::Rpm { .. }) {
        return refuse("tapping needs a constant spindle speed.");
    }
    let hand = if left_hand {
        SpindleDirection::Ccw
    } else {
        SpindleDirection::Cw
    };
    if op.direction != hand {
        return refuse("the spindle turns the wrong way for the tap's hand.");
    }
    if op.sub {
        return refuse("a tap taps on the main spindle only.");
    }
    let mut from = None;
    let mut i = 0;
    while i < moves.len() {
        let out = match (moves[i], moves.get(i + 1)) {
            (TurnMove::Rapid { to }, _) => {
                from = Some(to);
                i += 1;
                continue;
            }
            (TurnMove::Tap { to, pitch: p }, Some(&TurnMove::Tap { to: out, pitch: q })) => (from
                == Some(out)
                && out[0].abs() < 1e-9
                && to[0].abs() < 1e-9
                && to[1] < out[1]
                && (p - pitch).abs() < 1e-9
                && (q - pitch).abs() < 1e-9)
                .then_some(out),
            _ => None,
        };
        if out.is_none() {
            return refuse("a tap goes straight in along the axis at its pitch and straight out.");
        }
        i += 2;
    }
    Ok(())
}

/// The part with the bore an operation inside it starts from, after
/// earlier drillings left `holes`: the widest of them that is deep enough
/// for the moves `cut` makes from it, so that a bar never goes past the
/// bottom of the hole it starts in; else the stock's own bore. Where `cut`
/// refuses each hole, the widest: its reason is the one to say.
pub fn in_drilled(
    part: &TurnPart,
    holes: &[DrilledHole],
    cut: impl Fn(&TurnPart) -> Result<TurnPath, CamError>,
) -> Result<TurnPart, CamError> {
    let mut wider: Vec<DrilledHole> = holes
        .iter()
        .copied()
        .filter(|h| h.radius > part.stock_inner_radius + 1e-9 && h.radius < part.stock_radius)
        .collect();
    wider.sort_by(|a, b| b.radius.total_cmp(&a.radius));
    let mut short: Option<DrilledHole> = None;
    let mut refused: Option<TurnPart> = None;
    for hole in wider {
        let with = TurnPart {
            stock_inner_radius: hole.radius,
            ..part.clone()
        };
        match cut(&with) {
            Ok(path) => {
                let lowest = path.bounds().map_or(f64::INFINITY, |(min, _)| min[1]);
                if lowest >= hole.z - 1e-6 {
                    return Ok(with);
                }
                short.get_or_insert(hole);
            }
            Err(_) => {
                refused.get_or_insert(with);
            }
        }
    }
    if part.stock_inner_radius > 0.0 {
        return Ok(part.clone());
    }
    if let Some(hole) = short {
        let z = crate::post::number(hole.z, 3);
        return Err(err(format!(
            "The drilled hole is not deep enough for the boring bar: its full diameter ends at Z {z} mm. Drill deeper, or stop the boring there."
        ))
        .detailed(format!(
            "The drilled hole is not deep enough for the boring bar: its full diameter ends at Z {z}. Drill deeper, or stop the boring there."
        )));
    }
    Ok(refused.unwrap_or_else(|| part.clone()))
}
