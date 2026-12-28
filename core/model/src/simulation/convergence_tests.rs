// SPDX-License-Identifier: MIT
//! Mesh convergence in a study's solve (mitcad#3330): the setting's file
//! form and refusals, and a cantilever meshed by the analysis mesher,
//! refined everywhere and where the error is large until its tip
//! deflection settles, the history kept with the results.

use std::sync::Arc;

use serde_json::json;

use super::convergence::{ConvergenceRefinement, ConvergenceWatch, StudyConvergence};
use super::tests::{box_analysis, steel, study};
use super::*;
use crate::document::{JobBody, SimulationResults, SimulationSolveJob};

#[test]
fn the_convergence_setting_reads_writes_back_and_is_checked() {
    let mut value = serde_json::to_value(study()).unwrap();
    value["convergence"] =
        json!({"refinement": "local", "watch": "probe", "probe": [40.0, 5.0, 5.0]});
    let read: SimulationStudy = serde_json::from_value(value.clone()).unwrap();
    let convergence = read.convergence.expect("read");
    assert_eq!(convergence.refinement, ConvergenceRefinement::Local);
    assert_eq!(convergence.watch, ConvergenceWatch::Probe);
    assert_eq!(convergence.tolerance, 0.02);
    assert_eq!(convergence.max_solves, 5);
    read.check().expect("a valid study");
    let written = serde_json::to_value(&read).unwrap();
    assert_eq!(written["convergence"]["probe"], json!([40.0, 5.0, 5.0]));
    // None: not written at all.
    assert!(
        serde_json::to_value(study())
            .unwrap()
            .get("convergence")
            .is_none()
    );

    let refused = |convergence: StudyConvergence, kind: StudyKind| {
        let mut s = study();
        s.convergence = Some(convergence);
        s.kind = kind;
        s.check().unwrap_err()
    };
    let probe_without_point = StudyConvergence {
        watch: ConvergenceWatch::Probe,
        ..StudyConvergence::default()
    };
    assert_eq!(
        refused(probe_without_point, StudyKind::Static),
        "Bracket: the convergence probe needs a point"
    );
    let one_solve = StudyConvergence {
        max_solves: 1,
        ..StudyConvergence::default()
    };
    assert_eq!(
        refused(one_solve, StudyKind::Static),
        "Bracket: mesh convergence needs from 2 to 10 solves"
    );
    let no_tolerance = StudyConvergence {
        tolerance: 0.0,
        ..StudyConvergence::default()
    };
    assert_eq!(
        refused(no_tolerance, StudyKind::Static),
        "Bracket: the convergence tolerance must be between 0 and 100 %"
    );
    let mut modal = study();
    modal.kind = StudyKind::Modal;
    modal.loads.clear();
    modal.load_cases.clear();
    modal.convergence = Some(StudyConvergence::default());
    assert!(
        modal
            .check()
            .unwrap_err()
            .ends_with("mesh convergence is for static and thermal stress studies"),
        "{:?}",
        modal.check()
    );
}

/// Solves the cantilever box with convergence; the results and their
/// history.
fn converge_box(
    convergence: StudyConvergence,
) -> (Arc<mitcad_fea::store::StoredResults>, serde_json::Value) {
    let mut setup = study();
    setup.convergence = Some(convergence);
    let job = SimulationSolveJob::with_bodies(
        setup,
        "c1".to_owned(),
        vec![JobBody::ToMesh {
            name: "Bracket".to_owned(),
            material: steel(),
            body: Box::new(box_analysis([40.0, 10.0, 10.0], 10.0)),
            kept: None,
        }],
        None,
        Arc::new(SimulationResults::default()),
    );
    let report = job.run().expect("meshes, solves and refines");
    let info: serde_json::Value = serde_json::from_str(&report.results.mesh_info).expect("JSON");
    let history = info["convergence"].clone();
    assert!(history.is_object(), "{info}");
    // The mesh's checks are the last mesh's.
    assert_eq!(
        info["bodies"][0]["elements"].as_u64(),
        Some(report.results.mesh.elements.len() as u64)
    );
    (report.results, history)
}

/// Each solve's mesh finer than the one before, the last one the results'
/// and its change within the study's `tolerance` when it converged.
fn check_history(
    results: &mitcad_fea::store::StoredResults,
    history: &serde_json::Value,
    tolerance: f64,
    max_solves: usize,
) {
    let steps = history["steps"].as_array().expect("steps");
    assert!(steps.len() >= 2 && steps.len() <= max_solves, "{history}");
    for pair in steps.windows(2) {
        assert!(
            pair[1]["elements"].as_u64() > pair[0]["elements"].as_u64(),
            "each mesh finer: {history}"
        );
        assert!(pair[1]["change"].as_f64().is_some());
    }
    assert!(steps[0]["change"].is_null());
    let last = steps.last().unwrap();
    assert_eq!(
        last["nodes"].as_u64(),
        Some(results.mesh.nodes.len() as u64)
    );
    if history["converged"] == json!(true) {
        assert!(last["change"].as_f64().unwrap() <= tolerance, "{history}");
    } else {
        assert_eq!(steps.len(), max_solves, "{history}");
    }
    // The watched value: the largest displacement of the last solve.
    let (_, largest) = results.solution.cases[0].max_displacement();
    assert!(
        (last["value"].as_f64().unwrap() - largest).abs() <= 1e-12 * largest.abs(),
        "{history}"
    );
}

#[test]
fn a_study_with_convergence_refines_everywhere_until_it_settles() {
    // A wide tolerance, which the box meets before its last solve: one that
    // did not reach the solver would go on to the fourth.
    let convergence = StudyConvergence {
        watch: ConvergenceWatch::MaxDisplacement,
        tolerance: 0.2,
        max_solves: 4,
        ..StudyConvergence::default()
    };
    let (results, history) = converge_box(convergence);
    assert_eq!(history["refinement"], "global");
    check_history(&results, &history, 0.2, 4);
    assert_eq!(history["converged"], json!(true), "{history}");
    assert!(history["steps"].as_array().unwrap().len() < 4, "{history}");
}

#[test]
fn a_study_with_convergence_refines_where_the_error_is_large() {
    let convergence = StudyConvergence {
        refinement: ConvergenceRefinement::Local,
        watch: ConvergenceWatch::MaxDisplacement,
        max_solves: 3,
        ..StudyConvergence::default()
    };
    let (results, history) = converge_box(convergence);
    assert_eq!(history["refinement"], "local");
    check_history(&results, &history, 0.02, 3);
    // The estimated error falls as the mesh is refined.
    let steps = history["steps"].as_array().unwrap();
    let first = steps[0]["error"].as_f64().unwrap();
    let last = steps.last().unwrap()["error"].as_f64().unwrap();
    assert!(last < first, "{history}");
}

#[test]
fn a_meshed_body_cannot_converge() {
    let mut setup = study();
    setup.convergence = Some(StudyConvergence::default());
    let job = SimulationSolveJob::new(
        setup,
        "c2".to_owned(),
        vec![super::tests::body_input("Bracket", [40.0, 10.0, 10.0])],
        None,
        Arc::new(SimulationResults::default()),
    );
    assert_eq!(
        job.run().unwrap_err(),
        "Bracket: mesh convergence needs the geometry of body Bracket to mesh it again"
    );
}
