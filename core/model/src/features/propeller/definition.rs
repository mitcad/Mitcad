// SPDX-License-Identifier: MIT
//! The parts of a propeller's definition (mitcad#7254): the blade's
//! stations with their sections, the tip that closes the blade and the
//! transition into the hub, each generic over how a value refers to its
//! parameter as every definition is.
//!
//! A station keeps its `id` for as long as it exists, and its values' slots
//! are named after it (`stations[s2].chord`): a station put in, taken out
//! or moved leaves the other stations' parameters, with their names,
//! formulas and dependents, as they are.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::parameters::ParamId;
use crate::sketch::airfoil::AirfoilProfile;

/// The most stations of a blade.
pub const MAX_STATIONS: usize = 40;

/// Which way the propeller turns, seen from behind: looking the way it
/// pulls, along the placement's normal; of a wind turbine looking into the
/// wind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rotation {
    #[default]
    Clockwise,
    Counterclockwise,
}

impl Rotation {
    pub(in crate::features) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// +1 when it turns by the right-hand rule about the direction it
    /// pulls in, -1 when against it.
    pub(in crate::features) fn sign(self) -> f64 {
        match self {
            Self::Clockwise => 1.0,
            Self::Counterclockwise => -1.0,
        }
    }
}

/// What the blades are for (mitcad#8139). Every station, chord, angle and
/// profile means the same for both; only the profiles' camber is turned over:
/// a propeller's blade bulges the way it pulls, a wind turbine's away from
/// the wind, which comes from there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropellerUse {
    /// A motor turns it and it pulls along the placement's normal.
    #[default]
    Propeller,
    /// The wind turns it, and blows against the placement's normal.
    WindTurbine,
}

impl PropellerUse {
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The bodies the feature makes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropellerOutput {
    /// The hub and every blade as one solid.
    #[default]
    Joined,
    /// The hub, then each blade, a body each; the blades end on the hub's
    /// surface.
    Separate,
    /// The first blade alone, ending where the hub's surface would be.
    SingleBlade,
}

impl PropellerOutput {
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The section at a station.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BladeSection<P = ParamId> {
    /// A round shank, its center on the blade's axis.
    Circle { diameter: P },
    /// `chord` wide in the direction of the blade's chord and `thickness`
    /// across it, its center on the blade's axis.
    Ellipse { chord: P, thickness: P },
    /// An airfoil; without a profile of its own the propeller's.
    Airfoil {
        chord: P,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        profile: Option<Box<AirfoilProfile<P>>>,
    },
    /// A plate of the same thickness all along, bent to a height of
    /// `camber_ratio` (left out: flat) at `camber_position_ratio` of the
    /// chord (left out: its middle): mitcad#8138.
    Plate {
        chord: P,
        thickness: P,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        camber_ratio: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        camber_position_ratio: Option<P>,
    },
}

impl<P> BladeSection<P> {
    fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<BladeSection<Q>, E> {
        Ok(match self {
            Self::Circle { diameter } => BladeSection::Circle {
                diameter: f(&format!("{prefix}.diameter"), diameter)?,
            },
            Self::Ellipse { chord, thickness } => BladeSection::Ellipse {
                chord: f(&format!("{prefix}.chord"), chord)?,
                thickness: f(&format!("{prefix}.thickness"), thickness)?,
            },
            Self::Airfoil { chord, profile } => BladeSection::Airfoil {
                chord: f(&format!("{prefix}.chord"), chord)?,
                profile: profile
                    .as_ref()
                    .map(|p| p.map_params(&format!("{prefix}.profile"), f).map(Box::new))
                    .transpose()?,
            },
            Self::Plate {
                chord,
                thickness,
                camber_ratio,
                camber_position_ratio,
            } => BladeSection::Plate {
                chord: f(&format!("{prefix}.chord"), chord)?,
                thickness: f(&format!("{prefix}.thickness"), thickness)?,
                camber_ratio: option(prefix, "camber_ratio", camber_ratio.as_ref(), f)?,
                camber_position_ratio: option(
                    prefix,
                    "camber_position_ratio",
                    camber_position_ratio.as_ref(),
                    f,
                )?,
            },
        })
    }

    pub fn is_circle(&self) -> bool {
        matches!(self, Self::Circle { .. })
    }

    /// A circle or an ellipse.
    pub fn is_round(&self) -> bool {
        matches!(self, Self::Circle { .. } | Self::Ellipse { .. })
    }
}

/// A section of the blade at a distance from the propeller's axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BladeStation<P = ParamId> {
    /// `s1`, `s2`, …: unique in the propeller and kept through every edit.
    /// A definition that leaves it out gets the next free number
    /// ([`number_stations`]).
    pub id: String,
    /// What the user calls it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// From the propeller's axis; or `radius_ratio`.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    /// The same as a share of the propeller's outer radius, so that the
    /// station moves with the diameter.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub radius_ratio: Option<P>,
    pub section: BladeSection<P>,
    /// The chord's angle to the plane of rotation, positive with the
    /// leading edge ahead in the direction the propeller pulls, or into a
    /// wind turbine's wind. Of every
    /// station that is no circle, and of none with a constant `pitch`.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub blade_angle: Option<P>,
    /// How far the section lies behind the blade's straight axis in the
    /// plane of rotation, against the way the blade moves; negative: ahead.
    /// Left out: 0 (mitcad#8138).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub sweep: Option<P>,
    /// How far it lies along the shaft, the way the propeller pulls;
    /// negative: the other way. Left out: 0.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub lean: Option<P>,
}

impl<P> BladeStation<P> {
    pub(super) fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<BladeStation<Q>, E> {
        let prefix = format!("stations[{}]", self.id);
        let radius = option(&prefix, "radius", self.radius.as_ref(), f)?;
        let radius_ratio = option(&prefix, "radius_ratio", self.radius_ratio.as_ref(), f)?;
        Ok(BladeStation {
            id: self.id.clone(),
            name: self.name.clone(),
            radius,
            radius_ratio,
            section: self.section.map_params(&prefix, f)?,
            blade_angle: option(&prefix, "blade_angle", self.blade_angle.as_ref(), f)?,
            sweep: option(&prefix, "sweep", self.sweep.as_ref(), f)?,
            lean: option(&prefix, "lean", self.lean.as_ref(), f)?,
        })
    }

    /// What messages call it: its name, else its place among the stations.
    pub fn label(&self, index: usize) -> String {
        match &self.name {
            Some(name) if !name.trim().is_empty() => name.trim().to_owned(),
            _ => format!("{}", index + 1),
        }
    }
}

fn option<P, Q, E>(
    prefix: &str,
    field: &str,
    value: Option<&P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<Q>, E> {
    value
        .map(|value| f(&format!("{prefix}.{field}"), value))
        .transpose()
}

/// How the blade ends outside its stations. `length` is measured along the
/// blade's axis and lies within the diameter; `chord_reference_ratio` is the
/// point of the chord that keeps its place while the chord shortens, from
/// the leading edge (left out: 0.5; 0.25 is the quarter chord).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BladeTip<P = ParamId> {
    /// Square to the blade's axis.
    #[default]
    Flat,
    /// On the cylinder of the diameter about the shaft's axis, so that the
    /// gap to a round duct is the same along the whole tip (mitcad#8138).
    Cylindrical,
    /// Square, with its two corners rounded by about `length`.
    Rounded {
        length: P,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        chord_reference_ratio: Option<P>,
    },
    /// Half an ellipse of half axis `length`, to a point.
    Elliptical {
        length: P,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        chord_reference_ratio: Option<P>,
    },
    /// Turning back towards the trailing edge by `rake_angle` at its end,
    /// where the chord is `end_chord_ratio` of the chord it starts with.
    Raked {
        length: P,
        rake_angle: P,
        end_chord_ratio: P,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        chord_reference_ratio: Option<P>,
    },
    /// Two arcs that meet in a point.
    Pointed {
        length: P,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        chord_reference_ratio: Option<P>,
    },
}

impl<P> BladeTip<P> {
    pub(super) fn is_flat(&self) -> bool {
        matches!(self, Self::Flat)
    }

    pub(in crate::features) fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<BladeTip<Q>, E> {
        const REFERENCE: &str = "chord_reference_ratio";
        Ok(match self {
            Self::Flat => BladeTip::Flat,
            Self::Cylindrical => BladeTip::Cylindrical,
            Self::Rounded {
                length,
                chord_reference_ratio,
            } => BladeTip::Rounded {
                length: f("tip.length", length)?,
                chord_reference_ratio: option("tip", REFERENCE, chord_reference_ratio.as_ref(), f)?,
            },
            Self::Elliptical {
                length,
                chord_reference_ratio,
            } => BladeTip::Elliptical {
                length: f("tip.length", length)?,
                chord_reference_ratio: option("tip", REFERENCE, chord_reference_ratio.as_ref(), f)?,
            },
            Self::Raked {
                length,
                rake_angle,
                end_chord_ratio,
                chord_reference_ratio,
            } => BladeTip::Raked {
                length: f("tip.length", length)?,
                rake_angle: f("tip.rake_angle", rake_angle)?,
                end_chord_ratio: f("tip.end_chord_ratio", end_chord_ratio)?,
                chord_reference_ratio: option("tip", REFERENCE, chord_reference_ratio.as_ref(), f)?,
            },
            Self::Pointed {
                length,
                chord_reference_ratio,
            } => BladeTip::Pointed {
                length: f("tip.length", length)?,
                chord_reference_ratio: option("tip", REFERENCE, chord_reference_ratio.as_ref(), f)?,
            },
        })
    }
}

/// The blade swelling towards the hub: at the hub's surface every section
/// is `growth_ratio` times as large as its station has it, and `length`
/// farther out as large as it has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HubTransition<P = ParamId> {
    pub length: P,
    pub growth_ratio: P,
}

impl<P> HubTransition<P> {
    pub(super) fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<HubTransition<Q>, E> {
        Ok(HubTransition {
            length: f("transition.length", &self.length)?,
            growth_ratio: f("transition.growth_ratio", &self.growth_ratio)?,
        })
    }
}

/// Whether a station's id is one a parameter's slot can be named after.
pub(super) fn valid_id(id: &str) -> bool {
    id.len() <= 32
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// The next free id of the form `s<number>`, above every one in `ids`.
pub fn next_station_id<'a>(ids: impl IntoIterator<Item = &'a str>) -> String {
    let last = ids
        .into_iter()
        .filter_map(|id| id.strip_prefix('s')?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("s{}", last.saturating_add(1))
}

/// Gives the stations of a propeller or a fan read without ids theirs, in their
/// order: the ones there are stay.
pub(in crate::features) fn number_stations(def: &mut Map<String, Value>) {
    if !matches!(
        def.get("type").and_then(Value::as_str),
        Some("propeller" | "fan")
    ) {
        return;
    }
    let Some(Value::Array(stations)) = def.get_mut("stations") else {
        return;
    };
    let mut ids: BTreeSet<String> = stations
        .iter()
        .filter_map(|s| s.get("id")?.as_str().map(str::to_owned))
        .collect();
    for station in stations {
        if let Value::Object(station) = station
            && !station.contains_key("id")
        {
            let id = next_station_id(ids.iter().map(String::as_str));
            station.insert("id".to_owned(), json!(id));
            ids.insert(id);
        }
    }
}
