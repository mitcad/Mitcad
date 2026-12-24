// SPDX-License-Identifier: MIT
//! Turning tools: an insert in a holder on a turret station.

use serde::{Deserialize, Serialize};

/// What a turning tool cuts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TurningToolKind {
    /// Turning and facing of outside diameters: a nose radius, cutting
    /// towards the chuck.
    Turning,
    /// Boring of inside diameters: a bar no thicker than `bar_diameter`, so
    /// that it fits bores above that.
    Boring { bar_diameter: f64 },
    /// A grooving insert `width` wide; `inside` for bores.
    Grooving {
        width: f64,
        #[serde(default)]
        inside: bool,
    },
    /// A parting blade `width` wide.
    Parting { width: f64 },
    /// A threading insert with its included `angle` (degrees, 60 for
    /// metric and unified threads); `inside` for bores.
    Threading {
        angle: f64,
        #[serde(default)]
        inside: bool,
    },
    /// A drill, spot or centre drill, countersink or reamer in a static
    /// holder on the spindle's axis, the part turning ([`super::drill`]):
    /// its controlled point is its tip, `point_angle` the tip's included
    /// angle (180 for a flat one), `tip_diameter` a countersink's flat.
    Drill {
        diameter: f64,
        point_angle: f64,
        #[serde(default)]
        tip_diameter: f64,
    },
    /// A tap in a static holder on the spindle's axis, the part turning
    /// ([`super::drill::tap`]): its controlled point is its end, `drill`
    /// the diameter of the hole it cuts its thread in.
    Tap {
        diameter: f64,
        pitch: f64,
        #[serde(default)]
        left_hand: bool,
        drill: f64,
    },
    /// A driven milling tool or drill on its station (mitcad#2067): it
    /// cuts in a live tool operation ([`super::live::LiveOp`]), whose
    /// cutter it carries; it takes no part in turning.
    Live,
}

/// A turning tool. Its `number` is its turret station; `offset` the
/// controller's offset number (the station's when 0).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TurningTool {
    pub number: u32,
    #[serde(default)]
    pub offset: u32,
    pub name: String,
    pub kind: TurningToolKind,
    /// The insert's nose radius (mm), 0 for a sharp corner. A grooving or
    /// parting insert's corners have it too.
    #[serde(default)]
    pub nose_radius: f64,
    /// How deep the insert can cut in one pass (radius, mm); a grooving
    /// insert's reach.
    pub max_depth: f64,
    /// A turning tool's or boring bar's back angle (degrees from the Z
    /// axis, mitcad#2503): how steeply its trailing edge rises behind the
    /// nose, from its insert and holder. Unknown (`None`), the simulation
    /// takes the edge behind the nose as flat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_angle: Option<f64>,
}

impl TurningTool {
    /// The offset number written with the station (`T0101`).
    pub fn offset_number(&self) -> u32 {
        if self.offset == 0 {
            self.number
        } else {
            self.offset
        }
    }

    /// Whether it cuts inside a bore.
    pub fn inside(&self) -> bool {
        match self.kind {
            TurningToolKind::Boring { .. } => true,
            TurningToolKind::Grooving { inside, .. }
            | TurningToolKind::Threading { inside, .. } => inside,
            TurningToolKind::Turning
            | TurningToolKind::Parting { .. }
            | TurningToolKind::Drill { .. }
            | TurningToolKind::Tap { .. }
            | TurningToolKind::Live => false,
        }
    }

    /// The width of a grooving or parting insert; 0 for the others.
    pub fn width(&self) -> f64 {
        match self.kind {
            TurningToolKind::Grooving { width, .. } | TurningToolKind::Parting { width } => width,
            _ => 0.0,
        }
    }

    /// The kind in words, for messages and default names.
    pub fn words(&self) -> &'static str {
        match self.kind {
            TurningToolKind::Turning => "turning tool",
            TurningToolKind::Boring { .. } => "boring bar",
            TurningToolKind::Grooving { .. } => "grooving tool",
            TurningToolKind::Parting { .. } => "parting tool",
            TurningToolKind::Threading { .. } => "threading tool",
            TurningToolKind::Drill { .. } => "drill",
            TurningToolKind::Tap { .. } => "tap",
            TurningToolKind::Live => "live tool",
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let n = self.number;
        if !(1..=99).contains(&n) {
            return Err("A turret station must be from 1 to 99.".to_owned());
        }
        if self.offset > 99 {
            return Err(format!("Tool {n}'s offset number must be from 1 to 99."));
        }
        if !(self.nose_radius.is_finite() && self.nose_radius >= 0.0) {
            return Err(format!("Tool {n}'s nose radius must be zero or more."));
        }
        if !(self.max_depth.is_finite() && self.max_depth > 0.0) {
            return Err(format!("Tool {n} needs a depth of cut above zero."));
        }
        if let Some(b) = self.back_angle
            && !(b.is_finite() && (0.0..90.0).contains(&b))
        {
            return Err(format!(
                "Tool {n}'s back angle must be from 0 to 90 degrees."
            ));
        }
        match self.kind {
            TurningToolKind::Boring { bar_diameter } => {
                if !(bar_diameter.is_finite() && bar_diameter > 0.0) {
                    return Err(format!("Tool {n}'s bar needs a diameter above zero."));
                }
            }
            TurningToolKind::Grooving { width, .. } | TurningToolKind::Parting { width } => {
                if !(width.is_finite() && width > 0.0 && 2.0 * self.nose_radius <= width) {
                    return Err(format!(
                        "Tool {n}'s insert needs a width above zero and at least twice its corner radius."
                    ));
                }
            }
            TurningToolKind::Threading { angle, .. } => {
                if !(angle > 0.0 && angle < 120.0) {
                    return Err(format!(
                        "Tool {n}'s thread angle must be between 0 and 120 degrees."
                    ));
                }
            }
            TurningToolKind::Drill {
                diameter,
                point_angle,
                tip_diameter,
            } => {
                if !(tip_diameter >= 0.0 && tip_diameter < diameter) {
                    return Err(format!(
                        "Tool {n}'s tip diameter must be from 0 to below its diameter."
                    ));
                }
                if !(diameter.is_finite() && diameter > 0.0) {
                    return Err(format!("Tool {n} needs a diameter above zero."));
                }
                if !(point_angle > 0.0 && point_angle <= 180.0) {
                    return Err(format!(
                        "Tool {n}'s point angle must be above 0 and at most 180 degrees."
                    ));
                }
            }
            TurningToolKind::Tap {
                diameter,
                pitch,
                drill,
                ..
            } => {
                if !(diameter.is_finite() && diameter > 0.0) {
                    return Err(format!("Tool {n} needs a diameter above zero."));
                }
                if !(pitch.is_finite() && pitch > 0.0 && pitch < diameter) {
                    return Err(format!(
                        "Tool {n}'s pitch must be above zero and below its diameter."
                    ));
                }
                if !(drill > 0.0 && drill <= diameter) {
                    return Err(format!(
                        "Tool {n}'s tap drill must be above zero and at most its diameter."
                    ));
                }
            }
            TurningToolKind::Turning | TurningToolKind::Live => {}
        }
        Ok(())
    }
}
