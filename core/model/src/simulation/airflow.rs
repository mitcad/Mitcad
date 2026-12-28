// SPDX-License-Identifier: MIT
//! Airflow studies (mitcad#6076; External Flow in the app since
//! mitcad#7164): the bodies stand still in a steady flow of any fluid,
//! and the solver `mitcad-flow` gives the drag, the lift and the flow
//! around them. The study needs no materials, supports, loads or mesh: the
//! wind is all it is set up with.

use mitcad_flow::{Air, Detail, Problem};
use serde::{Deserialize, Serialize};

use super::{SimulationStudy, StudyKind};
use crate::fingerprint::Fingerprint;
use crate::ids::BodyUid;
use crate::transform::Transform;

/// The wind of an airflow study.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StudyAirflow {
    /// Where the wind blows to, in the design; any length.
    pub direction: [f64; 3],
    /// m/s.
    pub speed: f64,
    pub fluid: StudyFluid,
    /// The air's or the water's temperature (°C).
    pub temperature: f64,
    /// The height over the sea that thins the air (m).
    pub height: f64,
    /// The gap from the bodies down to a ground that moves with the wind
    /// (mm); none: open air.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ground: Option<f64>,
    pub detail: StudyDetail,
    /// The cells' size at the bodies in place of the detail's (mm).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell_size: Option<f64>,
}

impl Default for StudyAirflow {
    fn default() -> Self {
        Self {
            direction: [1.0, 0.0, 0.0],
            speed: 10.0,
            fluid: StudyFluid::default(),
            temperature: 15.0,
            height: 0.0,
            ground: None,
            detail: StudyDetail::default(),
            cell_size: None,
        }
    }
}

/// What blows: `air`, `water`, or a fluid by its density and viscosity.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StudyFluid {
    Named(NamedFluid),
    Own(OwnFluid),
}

impl Default for StudyFluid {
    fn default() -> Self {
        Self::Named(NamedFluid::Air)
    }
}

/// A fluid whose values follow its temperature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NamedFluid {
    Air,
    Water,
}

/// A fluid of one density.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnFluid {
    /// kg/m³.
    pub density: f64,
    /// Pa·s.
    pub viscosity: f64,
}

/// How many cells lie across the bodies' middle dimension.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudyDetail {
    /// 40.
    Quick,
    /// 64.
    #[default]
    Normal,
    /// 100.
    Fine,
}

impl StudyAirflow {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The fluid's density, viscosity and speed of sound, or why it has
    /// none at this temperature and height.
    pub fn fluid(&self) -> Result<Air, String> {
        match self.fluid {
            StudyFluid::Named(NamedFluid::Air) => Air::at(self.height, self.temperature),
            StudyFluid::Named(NamedFluid::Water) => mitcad_flow::water(self.temperature),
            StudyFluid::Own(own) => Ok(Air {
                density: own.density,
                viscosity: own.viscosity,
                sound: if own.density < GAS {
                    GAS_SOUND
                } else {
                    LIQUID_SOUND
                },
            }),
        }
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

    /// The solver's problem of the bodies' closed surfaces in the design.
    pub fn problem(&self, bodies: Vec<Vec<[[f64; 3]; 3]>>) -> Result<Problem, String> {
        Ok(Problem {
            bodies,
            direction: self.direction,
            speed: self.speed,
            fluid: self.fluid()?,
            ground: self.ground,
            detail: self.detail(),
        })
    }

    /// Why the wind cannot be kept with its study, if it cannot.
    pub(super) fn check(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        if study.kind != StudyKind::Airflow {
            return if self.is_default() {
                Ok(())
            } else {
                Err(format!(
                    "{name}: only an external flow study takes an incoming flow"
                ))
            };
        }
        let refuse = |why: &str| Err(format!("{name}: {why}"));
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let length = self.direction.iter().map(|v| v * v).sum::<f64>().sqrt();
        if !positive(length) {
            return refuse("the flow needs a direction");
        }
        if !positive(self.speed) {
            return refuse("the flow's speed must be positive");
        }
        if !self.temperature.is_finite() || !self.height.is_finite() {
            return refuse("the temperature and the height must be finite");
        }
        if let StudyFluid::Own(own) = self.fluid
            && !(positive(own.density) && positive(own.viscosity))
        {
            return refuse("the fluid's density and viscosity must be positive");
        }
        if self.ground.is_some_and(|gap| !positive(gap)) {
            return refuse("the gap to the ground must be positive");
        }
        if self.cell_size.is_some_and(|size| !positive(size)) {
            return refuse("the cell size must be positive");
        }
        Ok(())
    }

    /// What keeps the study from being solved, in words, as far as the wind
    /// alone tells.
    pub fn problems(&self) -> Vec<String> {
        match self.fluid() {
            Err(why) => vec![why],
            Ok(fluid) => {
                let mach = self.speed / fluid.sound;
                if mach > mitcad_flow::problem::MOST_MACH {
                    vec![format!(
                        "the flow is {mach:.2} times as fast as sound: the external flow study holds the fluid at one density, which is right up to {} times",
                        mitcad_flow::problem::MOST_MACH
                    )]
                } else {
                    Vec::new()
                }
            }
        }
    }
}

/// A fluid given by its numbers is a gas below this density (kg/m³), and
/// takes air's speed of sound at 15 °C (m/s), else water's at 20 °C.
const GAS: f64 = 50.0;
const GAS_SOUND: f64 = 340.0;
const LIQUID_SOUND: f64 = 1482.0;

/// The key of an airflow study's results: its wind, its bodies' shapes and
/// where they stand. Its name, materials, supports and loads change
/// nothing.
pub fn airflow_key(
    study: &SimulationStudy,
    bodies: &[(BodyUid, u128)],
    at: &[Transform],
) -> String {
    let mut fingerprint = Fingerprint::new("simulation-airflow-v1");
    fingerprint.u64(u64::from(mitcad_flow::store::VERSION));
    fingerprint.str(super::cache::SOURCE);
    let wind = serde_json::to_string(&study.airflow).expect("a wind always serializes");
    fingerprint.str(&wind);
    fingerprint.u64(bodies.len() as u64);
    for ((body, version), placement) in bodies.iter().zip(at) {
        fingerprint.str(&body.to_string());
        fingerprint.bytes(&version.to_le_bytes());
        for value in placement
            .linear
            .iter()
            .flatten()
            .chain(&placement.translation)
        {
            fingerprint.bytes(&value.to_bits().to_le_bytes());
        }
    }
    format!("{:032x}", fingerprint.finish())
}
