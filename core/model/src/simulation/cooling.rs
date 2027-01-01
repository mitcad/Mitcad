// SPDX-License-Identifier: MIT
//! Cooling studies (mitcad#6431): the temperatures of bodies that give their
//! heat to still or moving air. The solver is the airflow study's
//! (`mitcad-flow`) with heat in its air and in the bodies: no mesh, no supports
//! and no loads. Bodies conduct by their materials.
//!
//! Values are in the file form's units: °C, W, m/s, m, a fan's flow in m³/h
//! and its pressure in Pa.

use mitcad_flow::cooling::{WarmAir, opening_problem};
use mitcad_flow::{BodyHeat, CooledBody, CoolingProblem, Detail, Opening, OpeningKind};
use serde::{Deserialize, Serialize};

use super::airflow::StudyDetail;
use super::thermal::ABSOLUTE_ZERO;
use super::{SimulationStudy, StudyBody, StudyKind};
use crate::features::OccurrencePath;
use crate::fingerprint::Fingerprint;
use crate::ids::BodyUid;
use crate::material::MaterialClass;
use crate::topo::FaceName;
use crate::transform::Transform;

/// Cubic metres an hour in one a second.
pub const M3_H: f64 = 3600.0;

/// What a cooling study is set up with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StudyCooling {
    /// The surrounding air's temperature, which walls and things around have
    /// too (°C).
    pub ambient: f64,
    /// The height over the sea that thins the air (m).
    pub height: f64,
    /// A wind; none: still air.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wind: Option<CoolingWind>,
    /// Where things fall to, in the design; any length. Warm air rises the
    /// other way.
    pub down: [f64; 3],
    /// The bodies that are heated or held at a temperature.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub heat: Vec<CoolingHeat>,
    /// The emissivities of bodies whose surface is not as their material's
    /// class has it ([`default_emissivity`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub emissivities: Vec<CoolingEmissivity>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fans: Vec<CoolingFan>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub vents: Vec<CoolingVent>,
    pub detail: StudyDetail,
    /// The cells' size at the bodies in place of the detail's (mm).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell_size: Option<f64>,
}

impl Default for StudyCooling {
    fn default() -> Self {
        Self {
            ambient: 20.0,
            height: 0.0,
            wind: None,
            down: [0.0, 0.0, -1.0],
            heat: Vec::new(),
            emissivities: Vec::new(),
            fans: Vec::new(),
            vents: Vec::new(),
            detail: StudyDetail::default(),
            cell_size: None,
        }
    }
}

/// A steady wind.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoolingWind {
    /// Where it blows to, in the design; any length.
    pub direction: [f64; 3],
    /// m/s.
    pub speed: f64,
}

/// A body of the study that is heated (`power`, W, made evenly in it) or held
/// at a `temperature` (°C): one of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoolingHeat {
    pub body: BodyUid,
    /// The placement, when the study has the body in several; none: each of
    /// them.
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
}

impl CoolingHeat {
    /// Whether it is this body's of the study.
    pub(super) fn is_of(&self, body: &StudyBody) -> bool {
        self.body == body.body && (self.occurrence.is_empty() || self.occurrence == body.occurrence)
    }
}

/// The share of a black surface's heat a body radiates (0 to 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoolingEmissivity {
    pub body: BodyUid,
    pub emissivity: f64,
}

/// A fan: a flat face of a body through which it blows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoolingFan {
    pub name: String,
    pub face: FaceName,
    /// The placement of the face's body, when the study has it in several;
    /// none: the first.
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    /// Its curve: rows of a flow (m³/h) and the pressure there (Pa), the flow
    /// rising. None with `study`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<[f64; 2]>,
    /// The fan study that gives the curve (mitcad#8138).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub study: Option<String>,
    /// Blows into the face, not out of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inward: bool,
}

/// A vent: a flat face of a body with holes in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoolingVent {
    pub name: String,
    pub face: FaceName,
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    /// The share of the face that is open (above 0, at most 1).
    pub open: f64,
}

/// The emissivity of a body by its material's class: a bare metal's, a little
/// oxidised, and what plastics, wood and paint have.
pub fn default_emissivity(class: MaterialClass) -> f64 {
    match class {
        MaterialClass::Metal => 0.2,
        _ => 0.9,
    }
}

/// A fan or a vent of a study, in the solver's order: the fans first.
pub struct StudyOpening<'a> {
    pub name: &'a str,
    pub face: &'a FaceName,
    pub occurrence: &'a OccurrencePath,
    pub kind: OpeningKind,
}

impl StudyCooling {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The solver's detail.
    pub fn detail(&self) -> Detail {
        match (self.cell_size, self.detail) {
            (Some(size), _) => Detail::Cell(size),
            (None, StudyDetail::Quick) => Detail::Quick,
            (None, StudyDetail::Normal) => Detail::Normal,
            (None, StudyDetail::Fine) => Detail::Fine,
        }
    }

    /// What heats a body of the study.
    pub fn heat_of(&self, body: &StudyBody) -> BodyHeat {
        // One of the body's own placement before one of all of them.
        let own = |heat: &&CoolingHeat| heat.is_of(body) && !heat.occurrence.is_empty();
        let found = self
            .heat
            .iter()
            .find(own)
            .or_else(|| self.heat.iter().find(|heat| heat.is_of(body)));
        match found {
            Some(CoolingHeat {
                power: Some(power), ..
            }) => BodyHeat::Power(*power),
            Some(CoolingHeat {
                temperature: Some(held),
                ..
            }) => BodyHeat::Held(*held),
            _ => BodyHeat::None,
        }
    }

    /// A body's emissivity: the study's, else its material's class'.
    pub fn emissivity_of(&self, body: BodyUid, class: MaterialClass) -> f64 {
        self.emissivities
            .iter()
            .find(|e| e.body == body)
            .map_or_else(|| default_emissivity(class), |e| e.emissivity)
    }

    /// The fans that take their curve from a fan study, each with its name.
    pub fn fan_studies(&self) -> impl Iterator<Item = (&CoolingFan, &str)> {
        self.fans
            .iter()
            .filter_map(|fan| Some((fan, fan.study.as_deref()?)))
    }

    /// The fans and vents in the solver's order.
    pub fn openings(&self) -> Vec<StudyOpening<'_>> {
        let fans = self.fans.iter().map(|fan| StudyOpening {
            name: &fan.name,
            face: &fan.face,
            occurrence: &fan.occurrence,
            kind: OpeningKind::Fan {
                curve: fan.curve.iter().map(|[q, p]| [q / M3_H, *p]).collect(),
                inward: fan.inward,
            },
        });
        let vents = self.vents.iter().map(|vent| StudyOpening {
            name: &vent.name,
            face: &vent.face,
            occurrence: &vent.occurrence,
            kind: OpeningKind::Vent { open: vent.open },
        });
        fans.chain(vents).collect()
    }

    /// The solver's problem.
    pub fn problem(&self, bodies: Vec<CooledBody>, openings: Vec<Opening>) -> CoolingProblem {
        CoolingProblem {
            bodies,
            openings,
            ambient: self.ambient,
            height: self.height,
            wind: self.wind.map(|wind| (wind.direction, wind.speed)),
            down: self.down,
            detail: self.detail(),
        }
    }

    /// Why the cooling cannot be kept with its study, if it cannot.
    pub(super) fn check(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        if study.kind != StudyKind::Cooling {
            return if self.is_default() {
                Ok(())
            } else {
                Err(format!(
                    "{name}: only a cooling study takes heat in moving air"
                ))
            };
        }
        let refuse = |why: &str| Err(format!("{name}: {why}"));
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let long = |v: &[f64; 3]| positive(v.iter().map(|v| v * v).sum::<f64>().sqrt());
        if !(self.ambient.is_finite() && self.ambient > ABSOLUTE_ZERO) {
            return refuse("the air's temperature must be above absolute zero");
        }
        if !self.height.is_finite() {
            return refuse("the height above the sea must be finite");
        }
        if !long(&self.down) {
            return refuse("the study needs a direction things fall to");
        }
        if let Some(wind) = &self.wind {
            if !long(&wind.direction) {
                return refuse("the wind needs a direction");
            }
            if !positive(wind.speed) {
                return refuse("the wind's speed must be positive");
            }
        }
        if self.cell_size.is_some_and(|size| !positive(size)) {
            return refuse("the cell size must be positive");
        }
        for (i, heat) in self.heat.iter().enumerate() {
            if !study.bodies.iter().any(|body| heat.is_of(body)) {
                return refuse("a heat names a body that is not in the study");
            }
            if self.heat[..i]
                .iter()
                .any(|h| h.body == heat.body && h.occurrence == heat.occurrence)
            {
                return refuse("a body is heated twice");
            }
            match (heat.power, heat.temperature) {
                (Some(power), None) if power.is_finite() => {}
                (None, Some(held)) if held.is_finite() && held > ABSOLUTE_ZERO => {}
                (Some(_), None) => return refuse("a body's heat is not a number"),
                (None, Some(_)) => {
                    return refuse("a held temperature must be above absolute zero");
                }
                _ => {
                    return refuse("a body takes either its heat or a held temperature");
                }
            }
        }
        for (i, own) in self.emissivities.iter().enumerate() {
            if !study.bodies.iter().any(|body| body.body == own.body) {
                return refuse("an emissivity names a body that is not in the study");
            }
            if self.emissivities[..i].iter().any(|e| e.body == own.body) {
                return refuse("a body has two emissivities");
            }
            if !(0.0..=1.0).contains(&own.emissivity) {
                return refuse("an emissivity must be from 0 to 1");
            }
        }
        let openings = self.openings();
        if openings.len() > mitcad_flow::heat::MOST_ZONES {
            return Err(format!(
                "{name}: a study takes at most {} fans and vents together",
                mitcad_flow::heat::MOST_ZONES
            ));
        }
        for (i, opening) in openings.iter().enumerate() {
            let label = opening.name;
            if label.trim().is_empty() {
                return refuse("a fan or a vent needs a name");
            }
            if openings[..i].iter().any(|o| o.name == label) {
                return Err(format!("{name}: {label} is listed more than once"));
            }
            if openings[..i]
                .iter()
                .any(|o| o.face == opening.face && o.occurrence == opening.occurrence)
            {
                return Err(format!(
                    "{name}: {label}: its face has a fan or a vent already"
                ));
            }
            match self.fans.get(i).map(|fan| (&fan.study, &fan.curve)) {
                Some((Some(source), curve)) => {
                    if !curve.is_empty() {
                        return Err(format!(
                            "{name}: {label}: a fan takes either a curve or a fan study"
                        ));
                    }
                    if source.trim().is_empty() {
                        return Err(format!("{name}: {label}: the fan study has no name"));
                    }
                }
                _ => {
                    if let Some(why) = opening_problem(&opening.kind) {
                        return Err(format!("{name}: {label}: {why}"));
                    }
                }
            }
        }
        Ok(())
    }

    /// What keeps the study from being solved, in words, as far as its own
    /// values tell.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let heated = |heat: &CoolingHeat| {
            heat.temperature.is_some() || heat.power.is_some_and(|power| power != 0.0)
        };
        if !self.heat.iter().any(heated) {
            problems.push(
                "nothing heats the bodies: give one its heat or a held temperature".to_owned(),
            );
        }
        match WarmAir::at(self.height, self.ambient) {
            Err(why) => problems.push(why),
            Ok(air) => {
                let mach = self.wind.map_or(0.0, |wind| wind.speed / air.air.sound);
                if mach > mitcad_flow::problem::MOST_MACH {
                    problems.push(format!(
                        "the wind is {mach:.2} times as fast as sound: the cooling study holds the air at one density, which is right up to {} times",
                        mitcad_flow::problem::MOST_MACH
                    ));
                }
            }
        }
        problems
    }
}

/// What a body's temperature depends on besides its shape and place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoolingBody {
    pub body: BodyUid,
    pub version: u128,
    /// W/(m·K).
    pub conductivity: f64,
    pub emissivity: f64,
}

/// The key of a cooling study's results: its values, its bodies' shapes, where
/// they stand, and what they conduct and radiate.
pub fn cooling_key(study: &SimulationStudy, bodies: &[CoolingBody], at: &[Transform]) -> String {
    let mut fingerprint = Fingerprint::new("simulation-cooling-v1");
    fingerprint.u64(u64::from(mitcad_flow::cooling_store::VERSION));
    fingerprint.u64(u64::from(mitcad_flow::store::VERSION));
    fingerprint.str(super::cache::SOURCE);
    let values = serde_json::to_string(&study.cooling).expect("a cooling always serializes");
    fingerprint.str(&values);
    fingerprint.u64(bodies.len() as u64);
    for ((own, body), placement) in bodies.iter().zip(&study.bodies).zip(at) {
        fingerprint.str(&own.body.to_string());
        // Which placement a heat or a fan means.
        fingerprint.str(&body.occurrence.to_string());
        fingerprint.bytes(&own.version.to_le_bytes());
        let numbers = [own.conductivity, own.emissivity];
        for value in placement
            .linear
            .iter()
            .flatten()
            .chain(&placement.translation)
            .chain(&numbers)
        {
            fingerprint.bytes(&value.to_bits().to_le_bytes());
        }
    }
    format!("{:032x}", fingerprint.finish())
}
