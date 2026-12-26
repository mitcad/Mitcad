// SPDX-License-Identifier: MIT
//! A print strength study's infill optimisation (mitcad#6068): its settings
//! (`"infill"` in the study's file form) and its solve through
//! [`mitcad_fea::topology::infill`], whose module says the method and its
//! sources.
//!
//! The study's one body is optimised with the study's own print values as
//! the mass budget; each wall count tried and the uniform infill of the
//! same mass are analysed as printed on the study's mesh
//! ([`mitcad_fea::printed`]) for their two safety factors, and the chosen
//! print's analysis is the study's results.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use mitcad_fea::printed::{
    PrintLayout, PrintedResults, PrintedSafety, element_infills, infill_carries, infill_law,
    zoned_materials,
};
use mitcad_fea::topology::infill::{
    DEFAULT_CAP, DEFAULT_FLOOR, DEFAULT_ITERATIONS, DEFAULT_LEVELS, InfillProgress, InfillSettings,
    PrintToCheck, optimise_infill,
};
use mitcad_fea::{Control, FeaError, SolverSettings, StaticProblem, StaticSolution};

use super::printed::PrintedInputs;
use super::problem::{SizedBy, solve_error};
use super::{LoadSpec, SimulationStudy, SupportSpec};

/// The most design iterations a study may ask for.
pub const MAX_ITERATIONS: usize = 1000;

/// A print strength study's infill optimisation: what is given here is the
/// study's, every other the default. Densities are in percent as the print
/// settings give them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StudyInfill {
    /// The mean infill density aimed at with the study's own wall loops;
    /// none: the study's infill density.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
    /// The levels the density is printed in, 2 to 5; none: 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levels: Option<usize>,
    /// The lowest density; none: 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<f64>,
    /// The highest density; none: 70.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap: Option<f64>,
    /// The smallest member, mm; none: twice the line width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_size: Option<f64>,
    /// The fewest and most wall loops tried (the same: kept); none: the
    /// study's own count to twice it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_loops: Option<[u32; 2]>,
    /// The voxels' side, mm; none: the part's box in about 60 000 voxels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voxel_size: Option<f64>,
    /// The most design iterations per wall count; none: 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_iterations: Option<usize>,
}

impl StudyInfill {
    /// Why the settings cannot be kept for the study `name`, whatever its
    /// print is.
    pub fn check(&self, name: &str) -> Result<(), String> {
        let percent = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0 && v <= 100.0);
        if !(percent(self.target) && percent(self.floor) && percent(self.cap)) {
            return Err(format!(
                "{name}: an infill density must be more than 0 and at most 100 %"
            ));
        }
        let (floor, cap) = (
            self.floor.unwrap_or(100.0 * DEFAULT_FLOOR),
            self.cap.unwrap_or(100.0 * DEFAULT_CAP),
        );
        if floor >= cap {
            return Err(format!(
                "{name}: the lowest infill density {floor} % must be below the highest {cap} %"
            ));
        }
        if self
            .levels
            .is_some_and(|l| !mitcad_fea::topology::infill::LEVELS.contains(&l))
        {
            return Err(format!("{name}: the infill takes 2 to 5 levels"));
        }
        let positive = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
        if !positive(self.member_size) {
            return Err(format!("{name}: the minimum member size must be positive"));
        }
        if !positive(self.voxel_size) {
            return Err(format!("{name}: the voxel size must be positive"));
        }
        if self.wall_loops.is_some_and(|[from, to]| from > to) {
            return Err(format!(
                "{name}: the wall loops to try must go from fewer to more"
            ));
        }
        if self
            .max_iterations
            .is_some_and(|n| !(1..=MAX_ITERATIONS).contains(&n))
        {
            return Err(format!(
                "{name}: an infill optimization takes 1 to {MAX_ITERATIONS} iterations"
            ));
        }
        Ok(())
    }

    /// The settings the solve takes for a print.
    pub fn settings(&self, layout: &PrintLayout) -> InfillSettings {
        let share = |v: Option<f64>, default: f64| v.map_or(default, |v| v / 100.0);
        let base = InfillSettings::of(layout);
        InfillSettings {
            target: share(self.target, layout.infill_density),
            levels: self.levels.unwrap_or(DEFAULT_LEVELS),
            floor: share(self.floor, DEFAULT_FLOOR),
            cap: share(self.cap, DEFAULT_CAP),
            member_size: self.member_size,
            wall_loops: self.wall_loops.unwrap_or(base.wall_loops),
            voxel_size: self.voxel_size,
            max_iterations: self.max_iterations.unwrap_or(DEFAULT_ITERATIONS),
            ..base
        }
    }
}

/// What keeps a study's infill from being optimised with its print, in
/// words.
pub fn problems(study: &SimulationStudy, layout: Option<&PrintLayout>) -> Vec<String> {
    let mut out = Vec::new();
    let Some(infill) = &study.infill else {
        return out;
    };
    if study.bodies.len() > 1 {
        out.push(
            "an infill optimization takes a study of one body: its zones are that body's"
                .to_owned(),
        );
    }
    if layout.is_some_and(|l| !infill_carries(infill_law(&l.infill_pattern).0)) {
        out.push(
            "the infill pattern carries no load, so there is nothing to optimize: choose another, such as gyroid or cubic"
                .to_owned(),
        );
    }
    for load in &study.loads {
        if matches!(load.kind, LoadSpec::Gravity { .. }) {
            out.push(format!(
                "load {}: an infill optimization takes no gravity, as the part's weight changes with its infill",
                load.name
            ));
        }
        // mitcad#6074.
        if matches!(load.kind, LoadSpec::Rotation { .. }) {
            out.push(format!(
                "load {}: an infill optimization takes no rotation, as the part's weight changes with its infill",
                load.name
            ));
        }
    }
    for support in &study.supports {
        if let SupportSpec::Displacement { x, y, z, .. } = &support.kind
            && [x, y, z].iter().any(|v| v.is_some_and(|v| v != 0.0))
        {
            out.push(format!(
                "support {}: an infill optimization's supports hold at 0: they do not move",
                support.name
            ));
        }
    }
    // mitcad#6151.
    out.extend(super::conditions::refused_by_optimization(
        study,
        "an infill optimization",
    ));
    if let Some(layout) = layout
        && let Err(why) = infill.settings(layout).check()
    {
        out.push(why);
    }
    out
}

/// The chosen print's analysis: its solution and its printed part, with
/// what the optimisation found.
pub(super) fn solve_optimised(
    problem: &StaticProblem,
    solver: &SolverSettings,
    inputs: &PrintedInputs,
    settings: &InfillSettings,
    control: &Control,
    live: &Mutex<Option<InfillProgress>>,
) -> Result<(StaticSolution, PrintedResults), String> {
    let body = inputs
        .bodies
        .first()
        .ok_or("the study has no printed material")?;
    // The stiffest count's analysis so far.
    let mut kept: Option<(StaticSolution, PrintedResults)> = None;
    let mut settings = settings.clone();
    settings.memory_limit = solver.memory_limit;
    // The checks report no progress of their own: the search's goes on.
    let mut check = |print: &PrintToCheck| -> Result<(f64, f64), FeaError> {
        control.check()?;
        let (law, _) = infill_law(&print.layout.infill_pattern);
        let infills = print.field.map_or_else(Vec::new, |field| {
            element_infills(&problem.mesh, law, &|p| field.at(p))
        });
        let (materials, printed) =
            zoned_materials(&problem.mesh, print.layout, &inputs.bodies, &infills)
                .map_err(FeaError::Setup)?;
        let quiet = Control::none().with_gpu(control.gpu_allowed());
        let solution = mitcad_fea::solve_static_with_materials(problem, &materials, solver, &quiet)
            .map_err(|e| match e {
                // On the study's mesh, not the search's voxels.
                FeaError::TooLarge { .. } => FeaError::Setup(solve_error(e, SizedBy::Elements)),
                other => other,
            })?;
        let lowest = |which| {
            printed
                .min_safety(&problem.mesh, &solution.cases, which)
                .map_or(mitcad_fea::printed::SAFETY_CAP, |(_, _, value)| value)
        };
        let found = (
            lowest(PrintedSafety::Material),
            lowest(PrintedSafety::Layer),
        );
        if print.leading {
            kept = Some((solution, printed));
        }
        Ok(found)
    };
    let observer = |progress: &InfillProgress| {
        let mut slot = match live.lock() {
            Ok(slot) => slot,
            Err(poisoned) => poisoned.into_inner(),
        };
        *slot = Some(progress.clone());
    };
    let results = optimise_infill(
        problem,
        &inputs.layout,
        body,
        &settings,
        control,
        &mut check,
        &observer,
    )
    .map_err(|e| solve_error(e, SizedBy::InfillVoxels))?;
    let (solution, mut printed) = kept.ok_or("no wall count was analysed")?;
    printed.optimised = Some(Box::new(results));
    Ok((solution, printed))
}

/// Whether the results' search was stopped by the user before its last
/// wall count: current, but solved again on Solve.
pub fn infill_stopped(results: &mitcad_fea::store::StoredResults) -> bool {
    results
        .printed
        .as_ref()
        .and_then(|p| p.optimised.as_deref())
        .is_some_and(|o| o.stopped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> PrintLayout {
        PrintLayout {
            layer_height: 0.2,
            line_width: 0.45,
            wall_loops: 2,
            top_layers: 4,
            bottom_layers: 3,
            infill_density: 0.2,
            infill_pattern: "gyroid".to_owned(),
            build: [0.0, 0.0, 1.0],
        }
    }

    #[test]
    fn the_defaults_are_the_references_and_the_studys_print() {
        let settings = StudyInfill::default().settings(&layout());
        assert_eq!(settings.target, 0.2);
        assert_eq!(settings.levels, 3);
        assert_eq!((settings.floor, settings.cap), (0.10, 0.70));
        assert_eq!(settings.wall_loops, [2, 4]);
        assert_eq!(settings.member_size, None);
        let own = StudyInfill {
            target: Some(30.0),
            cap: Some(60.0),
            wall_loops: Some([3, 3]),
            ..StudyInfill::default()
        };
        let settings = own.settings(&layout());
        assert_eq!((settings.target, settings.cap), (0.3, 0.6));
        assert_eq!(settings.wall_loops, [3, 3]);
    }

    #[test]
    fn the_settings_are_checked_in_words() {
        assert!(StudyInfill::default().check("P").is_ok());
        let refused = |infill: StudyInfill| infill.check("P").unwrap_err();
        assert_eq!(
            refused(StudyInfill {
                floor: Some(80.0),
                ..StudyInfill::default()
            }),
            "P: the lowest infill density 80 % must be below the highest 70 %"
        );
        assert_eq!(
            refused(StudyInfill {
                levels: Some(1),
                ..StudyInfill::default()
            }),
            "P: the infill takes 2 to 5 levels"
        );
        assert_eq!(
            refused(StudyInfill {
                wall_loops: Some([3, 2]),
                ..StudyInfill::default()
            }),
            "P: the wall loops to try must go from fewer to more"
        );
        assert!(
            refused(StudyInfill {
                target: Some(0.0),
                ..StudyInfill::default()
            })
            .contains("more than 0")
        );
    }

    #[test]
    fn the_file_form_reads_and_writes_back() {
        let value = serde_json::json!({"target": 25.0, "levels": 4, "wall_loops": [2, 5]});
        let infill: StudyInfill = serde_json::from_value(value.clone()).expect("reads");
        assert_eq!(serde_json::to_value(&infill).expect("writes"), value);
        assert!(serde_json::from_value::<StudyInfill>(serde_json::json!({"penalty": 3})).is_err());
    }
}
