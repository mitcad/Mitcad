// SPDX-License-Identifier: MIT
//! The load steps (mitcad#1335 section 11): a load the structure cannot
//! carry stops the analysis with the steps solved so far and a plain
//! message; the results file keeps the steps.

use crate::bar::{SIDE, bilinear, pulled_bar};
use crate::common::{YIELD, close, direct};

use mitcad_fea::store::{self, StoredResults};
use mitcad_fea::{Control, NonlinearResults, NonlinearSettings, solve_nonlinear};

/// A perfectly plastic bar pulled by 1.25 times the force that yields it:
/// the load is carried to 80 % and no further.
#[test]
fn load_beyond_the_limit_stops_in_words() {
    let area = SIDE * SIDE;
    let force = 1.25 * YIELD * area;
    let setup = pulled_bar([2, 1, 1], force);
    let settings = NonlinearSettings {
        large_displacements: false,
        steps: 5,
        max_bisections: 3,
        ..NonlinearSettings::default()
    };
    let solution = solve_nonlinear(
        &setup,
        &bilinear(0.0),
        &settings,
        &direct(),
        &Control::none(),
    )
    .expect("the steps before the limit are kept");
    let summary = &solution.summary;
    let why = summary.stopped.as_deref().expect("it stops");
    assert!(
        why.contains("only to 80 % of its full value") && why.contains("to 82.5 %"),
        "{why}"
    );
    assert_eq!(summary.factors.len(), 4);
    assert!(close(*summary.factors.last().expect("a step"), 0.8, 1e-12));
    // The last step tried and its three halvings failed.
    let failed: Vec<f64> = summary
        .increments
        .iter()
        .filter(|i| !i.converged)
        .map(|i| i.to)
        .collect();
    assert_eq!(failed.len(), 4, "{:?}", summary.increments);
    assert!(close(failed[3], 0.825, 1e-12));
    let last = solution.steps.cases.last().expect("a step");
    let end = last
        .reactions
        .iter()
        .find(|r| r.support == "End")
        .expect("the end's reaction");
    assert!(close(end.force[0], -0.8 * force, 1e-5), "{:?}", end.force);
}

/// A nonlinear analysis' steps, factors, history and plastic strains are
/// read back from its results file as they were written.
#[test]
fn results_file_keeps_the_steps() {
    let area = SIDE * SIDE;
    let setup = pulled_bar([1, 1, 1], 1.25 * YIELD * area);
    let settings = NonlinearSettings {
        large_displacements: false,
        steps: 5,
        max_bisections: 1,
        ..NonlinearSettings::default()
    };
    let solution = solve_nonlinear(
        &setup,
        &bilinear(0.0),
        &settings,
        &direct(),
        &Control::none(),
    )
    .expect("solves to the limit");
    let results = StoredResults {
        key: "nonlinear".to_string(),
        mesh: setup.mesh.clone(),
        bodies: vec!["Bar".to_string()],
        mesh_info: String::new(),
        solution: solution.steps.clone(),
        eigen: None,
        thermal: None,
        nonlinear: Some(NonlinearResults {
            summary: solution.summary.clone(),
            plastic_strain: solution.plastic_strain.clone(),
        }),
        contact: None,
        structural: None,
        topology: None,
        printed: None,
        vibration: None,
        impact: None,
    };
    let read = store::decode(&store::encode(&results)).expect("reads back");
    assert_eq!(read, results);
    assert!(
        read.nonlinear
            .expect("its section")
            .summary
            .stopped
            .is_some()
    );
}
