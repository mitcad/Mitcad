// SPDX-License-Identifier: MIT
//! Modal and linear buckling studies (mitcad#1335 section 8, mitcad#3276):
//! their settings in the study (`"eigen"` in the file form) and their
//! solve through `mitcad-fea` ([`mitcad_fea::solve_modal`],
//! [`mitcad_fea::solve_buckling`]).
//!
//! - A **modal** study computes the N lowest modes (by default 8) or every
//!   mode in a frequency range, optionally about the static state of a
//!   load case (prestress). It needs no supports (free bodies vibrate with
//!   their rigid modes at about 0 Hz) and no loads unless it is
//!   prestressed; every body's material needs a density.
//! - A **buckling** study computes the N load multipliers smallest in size
//!   (by default 4) of a load case: its supports and loads as a static
//!   study's.

use serde::{Deserialize, Serialize};

use super::problem::{SizedBy, solve_error};
use super::{SimulationStudy, StudyKind, SupportSpec};
use mitcad_fea::{
    BucklingSettings, Control, EigenSolution, ModalSettings, ModeRequest, SolverSettings,
    StaticProblem,
};

/// The modes a modal study computes by default.
pub const DEFAULT_MODES: usize = 8;
/// The load multipliers a buckling study computes by default.
pub const DEFAULT_BUCKLING_MODES: usize = 4;

/// What a modal or buckling study computes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EigenSettings {
    /// How many modes (modal) or load multipliers (buckling); none: 8 and
    /// 4. A modal study with a frequency range computes every mode in it
    /// instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modes: Option<usize>,
    /// Modal: the lowest frequency of the range (Hz); none: 0 when a
    /// highest one is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_frequency: Option<f64>,
    /// Modal: the highest frequency of the range (Hz); none: no range,
    /// the lowest modes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_frequency: Option<f64>,
    /// Modal: the load case whose static state prestresses the model
    /// (none: no prestress). Buckling: the load case that buckles it
    /// (none: the study's first load case, or every load when it has no
    /// cases).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_case: Option<String>,
}

impl EigenSettings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Why the settings cannot be kept for `study`, in words.
    pub fn check(&self, study: &SimulationStudy) -> Result<(), String> {
        let name = &study.name;
        let limit = mitcad_fea::modal::MAX_MODES;
        if let Some(modes) = self.modes
            && !(1..=limit).contains(&modes)
        {
            return Err(format!(
                "{name}: a study computes 1 to {limit} modes, not {modes}"
            ));
        }
        let finite = |value: Option<f64>| value.is_none_or(|v| v.is_finite() && v >= 0.0);
        if !finite(self.min_frequency) || !finite(self.max_frequency) {
            return Err(format!(
                "{name}: the frequencies must be 0 or more and finite"
            ));
        }
        match (self.min_frequency, self.max_frequency) {
            (Some(_), None) => {
                return Err(format!(
                    "{name}: the frequency range needs its highest frequency"
                ));
            }
            (min, Some(max)) if min.unwrap_or(0.0) >= max => {
                return Err(format!(
                    "{name}: the frequency range's lowest frequency must be below its highest"
                ));
            }
            _ => {}
        }
        if study.kind == StudyKind::Buckling && self.max_frequency.is_some() {
            return Err(format!("{name}: a buckling study has no frequency range"));
        }
        if let Some(case) = &self.load_case
            && !study.load_cases.iter().any(|c| c.name == *case)
        {
            return Err(format!("{name}: there is no load case {case}"));
        }
        Ok(())
    }
}

/// The index of the study's load case `name` in the solver's cases (the
/// study's cases in order, or the one case of every load when it has
/// none).
fn case_index(study: &SimulationStudy, name: Option<&str>) -> Result<usize, String> {
    match name {
        None => Ok(0),
        Some(name) => study
            .load_cases
            .iter()
            .position(|c| c.name == name)
            .ok_or_else(|| format!("there is no load case {name}")),
    }
}

/// Solves a modal or buckling study's problem.
pub fn solve(
    study: &SimulationStudy,
    problem: &StaticProblem,
    settings: &SolverSettings,
    control: &Control,
) -> Result<EigenSolution, String> {
    let eigen = &study.eigen;
    match study.kind {
        StudyKind::Modal => {
            let modes = match eigen.max_frequency {
                Some(max) => ModeRequest::Range {
                    min: eigen.min_frequency.unwrap_or(0.0),
                    max,
                },
                None => ModeRequest::Lowest(eigen.modes.unwrap_or(DEFAULT_MODES)),
            };
            let prestress = match &eigen.load_case {
                Some(name) => Some(case_index(study, Some(name))?),
                None => None,
            };
            mitcad_fea::solve_modal(
                problem,
                &ModalSettings { modes, prestress },
                settings,
                control,
            )
            .map_err(|e| solve_error(e, SizedBy::Elements))
        }
        StudyKind::Buckling => {
            let load_case = case_index(study, eigen.load_case.as_deref())?;
            mitcad_fea::solve_buckling(
                problem,
                &BucklingSettings {
                    modes: eigen.modes.unwrap_or(DEFAULT_BUCKLING_MODES),
                    load_case,
                },
                settings,
                control,
            )
            .map_err(|e| solve_error(e, SizedBy::Elements))
        }
        StudyKind::Static => Err(format!("{} is a static study", study.name)),
        StudyKind::Thermal | StudyKind::ThermalStress => {
            Err(format!("{} is a thermal study", study.name))
        }
        StudyKind::Nonlinear => Err(format!("{} is a nonlinear study", study.name)),
        StudyKind::Topology => Err(format!("{} is a topology optimization", study.name)),
        StudyKind::PrintStrength => Err(format!("{} is a print strength study", study.name)),
        StudyKind::Propeller => Err(format!("{} is a propeller study", study.name)),
        StudyKind::Airflow => Err(format!("{} is an external flow study", study.name)),
        StudyKind::Pump => Err(format!("{} is a pump study", study.name)),
        StudyKind::Aerodynamics => Err(format!("{} is an aircraft study", study.name)),
        StudyKind::Fatigue => Err(format!("{} is a fatigue study", study.name)),
        StudyKind::Vibration => Err(format!("{} is a vibration study", study.name)),
        StudyKind::Drop => Err(format!("{} is a drop test", study.name)),
        StudyKind::Cooling => Err(format!("{} is a cooling study", study.name)),
    }
}

/// What keeps a modal or buckling study from being solved besides its
/// bodies and entities, in words: a buckling study without supports or
/// loads, a prestress without supports.
pub fn problems(study: &SimulationStudy) -> Vec<String> {
    let mut problems = Vec::new();
    match study.kind {
        StudyKind::Modal => {
            if study.eigen.load_case.is_some() && study.supports.is_empty() {
                problems.push("a prestressed study needs supports".to_owned());
            }
            if study.eigen.load_case.is_some() && study.loads.is_empty() {
                problems.push("a prestressed study needs loads".to_owned());
            }
        }
        StudyKind::Buckling => {
            if study.supports.is_empty() {
                problems.push("the study has no supports".to_owned());
            }
            if study.loads.is_empty() {
                problems.push("the study has no loads".to_owned());
            }
        }
        StudyKind::Static
        | StudyKind::Thermal
        | StudyKind::ThermalStress
        | StudyKind::Nonlinear
        | StudyKind::Topology
        | StudyKind::PrintStrength
        | StudyKind::Propeller
        | StudyKind::Airflow
        | StudyKind::Pump
        | StudyKind::Aerodynamics
        | StudyKind::Fatigue
        | StudyKind::Vibration
        | StudyKind::Drop
        | StudyKind::Cooling => {}
    }
    problems
}

/// What a modal, buckling or vibration study's check says besides its problems: with a
/// frictionless support the modes that move across it are left out, among
/// them the sway of a part of which only one half is modeled.
pub fn notes(study: &SimulationStudy) -> Vec<String> {
    let seeks_modes = matches!(
        study.kind,
        StudyKind::Modal | StudyKind::Buckling | StudyKind::Vibration
    );
    let slides = study
        .supports
        .iter()
        .any(|support| matches!(support.kind, SupportSpec::Frictionless));
    if seeks_modes && slides {
        vec![
            "modes that move across a frictionless support are not found: where it stands for the other half of a part, model the whole part"
                .to_owned(),
        ]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::simulation::problem::{BodyInput, build_problem, solver_settings};
    use crate::simulation::tests::body_input;
    use mitcad_fea::EigenKind;

    /// A study of one meshed body solved (as `solve_meshed` does, without
    /// the results file).
    fn solved(study: &SimulationStudy, body: BodyInput) -> EigenSolution {
        let problem = build_problem(study, vec![body]).expect("a problem");
        solve(study, &problem, &solver_settings(study), &Control::none()).expect("solves")
    }

    fn modal_json() -> serde_json::Value {
        json!({
            "name": "Vibration",
            "kind": "modal",
            "bodies": [{"body": "F1.b0"}],
            "eigen": {"modes": 8}
        })
    }

    #[test]
    fn the_file_form_reads_writes_and_checks() {
        let study: SimulationStudy = serde_json::from_value(modal_json()).unwrap();
        assert_eq!(study.kind, StudyKind::Modal);
        assert_eq!(study.eigen.modes, Some(8));
        study.check().unwrap();
        let written = serde_json::to_value(&study).unwrap();
        assert_eq!(written["eigen"], json!({"modes": 8}));
        assert_eq!(written["kind"], json!("modal"));
        // A static study writes no eigen settings.
        let plain = SimulationStudy::new("Plain", study.bodies.clone());
        assert!(serde_json::to_value(&plain).unwrap().get("eigen").is_none());
        let refused = |change: &dyn Fn(&mut SimulationStudy)| {
            let mut study = study.clone();
            change(&mut study);
            study.check().unwrap_err()
        };
        assert_eq!(
            refused(&|s| s.eigen.modes = Some(0)),
            "Vibration: a study computes 1 to 200 modes, not 0"
        );
        assert_eq!(
            refused(&|s| s.eigen.min_frequency = Some(10.0)),
            "Vibration: the frequency range needs its highest frequency"
        );
        assert_eq!(
            refused(&|s| {
                s.eigen.min_frequency = Some(500.0);
                s.eigen.max_frequency = Some(100.0);
            }),
            "Vibration: the frequency range's lowest frequency must be below its highest"
        );
        assert_eq!(
            refused(&|s| {
                s.kind = StudyKind::Buckling;
                s.eigen.max_frequency = Some(100.0);
            }),
            "Vibration: a buckling study has no frequency range"
        );
        assert_eq!(
            refused(&|s| s.eigen.load_case = Some("Wind".to_owned())),
            "Vibration: there is no load case Wind"
        );
    }

    #[test]
    fn what_keeps_a_study_from_solving() {
        let mut study: SimulationStudy = serde_json::from_value(modal_json()).unwrap();
        // Free bodies vibrate: a modal study needs no supports and no loads.
        assert!(problems(&study).is_empty());
        study.eigen.load_case = Some("Preload".to_owned());
        assert_eq!(
            problems(&study),
            [
                "a prestressed study needs supports",
                "a prestressed study needs loads"
            ]
        );
        study.kind = StudyKind::Buckling;
        study.eigen.load_case = None;
        assert_eq!(
            problems(&study),
            ["the study has no supports", "the study has no loads"]
        );
    }

    #[test]
    fn half_a_part_on_a_symmetry_plane_is_noted() {
        let mut study: SimulationStudy = serde_json::from_value(modal_json()).unwrap();
        let hold = |kind: &str| -> crate::simulation::StudySupport {
            serde_json::from_value(json!({"name": "Plane", "faces": ["F1:side3"], "type": kind}))
                .unwrap()
        };
        study.supports = vec![hold("fixed")];
        assert!(notes(&study).is_empty());
        study.supports.push(hold("frictionless"));
        for kind in [StudyKind::Modal, StudyKind::Buckling] {
            study.kind = kind;
            let told = notes(&study);
            assert_eq!(told.len(), 1);
            assert!(told[0].contains("model the whole part"), "{told:?}");
        }
        study.kind = StudyKind::Static;
        assert!(notes(&study).is_empty());
    }

    /// A free block's modal study: its six rigid modes first, marked, the
    /// modes as cases named Mode 1, Mode 2, ...
    #[test]
    fn a_modal_study_is_solved() {
        let study: SimulationStudy = serde_json::from_value(modal_json()).unwrap();
        let results = solved(&study, body_input("Block", [40.0, 10.0, 10.0]));
        let eigen = results.summary;
        assert_eq!(eigen.kind, EigenKind::Modal);
        assert_eq!(eigen.modes.len(), 8);
        assert!(eigen.modes[..6].iter().all(|m| m.rigid));
        assert!(
            eigen.modes[6..]
                .iter()
                .all(|m| !m.rigid && m.frequency() > 0.0)
        );
        let names: Vec<&str> = results
            .shapes
            .cases
            .iter()
            .map(|c| c.load_case.as_str())
            .collect();
        assert_eq!(names[0], "Mode 1");
        assert_eq!(names[7], "Mode 8");
    }

    /// A post fixed at its foot and pushed down at its top buckles at a
    /// positive multiplier; its load case is named.
    #[test]
    fn a_buckling_study_is_solved() {
        let study: SimulationStudy = serde_json::from_value(json!({
            "name": "Post",
            "kind": "buckling",
            "bodies": [{"body": "F1.b0"}],
            "supports": [{"name": "Foot", "faces": ["F1:left"], "type": "fixed"}],
            "loads": [{"name": "Push", "faces": ["F1:right"], "type": "force", "force": [-1000.0, 0.0, 0.0]}],
            "eigen": {"modes": 2}
        }))
        .unwrap();
        study.check().unwrap();
        let eigen = solved(&study, body_input("Post", [40.0, 10.0, 10.0])).summary;
        assert_eq!(eigen.kind, EigenKind::Buckling);
        assert_eq!(eigen.modes.len(), 2);
        assert!(
            eigen
                .modes
                .iter()
                .all(|m| m.eigenvalue > 0.0 && !m.reversed())
        );
        assert_eq!(eigen.load_case.as_deref(), Some("Load case 1"));
    }
}
