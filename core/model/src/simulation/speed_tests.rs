// SPDX-License-Identifier: MIT
//! Speed and Cancel of a study's solve on a part of 100 000 to 300 000
//! unknowns (mitcad#1335 section 15, criterion 3; mitcad#3330). Run on
//! request only, never in every check (they take tens of seconds in a
//! debug build): in a release build,
//!
//! ```text
//! cargo test -p mitcad-model --release simulation::speed_tests -- --ignored --nocapture
//! ```
//!
//! The first test meshes and solves the part, prints how long each took and
//! asserts criterion 3's limit: under 10 s together (mitcad#5180; the
//! limit is the reference machine's, the Windows build VM, so a slower
//! machine's failure says by how much); the others cancel a solve while it
//! meshes and while it solves and assert that it stops within a second.
//! How to run them on the reference machine: `tools/mesher-reference/README.md`,
//! "Speed (criterion 3)".

use std::sync::Arc;
use std::time::{Duration, Instant};

use mitcad_fea::Stage;

use super::tests::{box_analysis, steel, study};
use crate::document::{JobBody, SimulationResults, SimulationSolveJob};

/// The part: a bar 100 × 40 × 20 mm meshed at 2.5 mm, about 150 000
/// unknowns, fixed at one end and loaded at the other (the study of
/// `tests::study`).
fn part_job(key: &str) -> SimulationSolveJob {
    SimulationSolveJob::with_bodies(
        study(),
        key.to_owned(),
        vec![JobBody::ToMesh {
            name: "Bracket".to_owned(),
            material: steel(),
            body: Box::new(box_analysis([100.0, 40.0, 20.0], 2.5)),
            kept: None,
        }],
        None,
        Arc::new(SimulationResults::default()),
    )
}

#[test]
#[ignore = "on request: meshes and solves a part of 100 000 to 300 000 unknowns"]
fn a_typical_part_is_meshed_and_solved() {
    let job = part_job("speed");
    let started = Instant::now();
    let mut meshed: Option<Duration> = None;
    let report = std::thread::scope(|scope| {
        let running = scope.spawn(|| job.run());
        while !running.is_finished() {
            if meshed.is_none() && !matches!(job.progress().0, None | Some(Stage::Mesh)) {
                meshed = Some(started.elapsed());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        running.join().expect("the solve ends")
    })
    .expect("meshes and solves");
    let total = started.elapsed();
    let dofs = report.results.solution.dofs;
    println!(
        "{} nodes, {} elements, {dofs} unknowns: meshed in {:.2} s, meshed and solved in {:.2} s",
        report.results.mesh.nodes.len(),
        report.results.mesh.elements.len(),
        meshed.unwrap_or(total).as_secs_f64(),
        total.as_secs_f64()
    );
    assert!(
        (100_000..=300_000).contains(&dofs),
        "a typical part: {dofs} unknowns"
    );
    // Criterion 3 (mitcad#5180): meshed and solved in under 10 s.
    assert!(
        total < LIMIT,
        "meshed and solved in {:.2} s, over the {} s limit",
        total.as_secs_f64(),
        LIMIT.as_secs()
    );
}

/// Criterion 3's limit of a typical part's mesh and solve.
const LIMIT: Duration = Duration::from_secs(10);

/// The stages in the order a solve passes them.
fn rank(stage: Stage) -> usize {
    match stage {
        Stage::Mesh => 0,
        Stage::Check => 1,
        Stage::Assembly => 2,
        Stage::Factorisation => 3,
        Stage::Solve => 4,
        Stage::Recovery => 5,
        // A topology optimisation's iterations (mitcad#3281).
        Stage::Optimise => 4,
    }
}

/// Starts the part's solve, cancels it once it has reached `stage` and
/// returns how long it took to stop.
fn cancel_at(stage: Stage) -> Duration {
    let job = part_job("cancel");
    std::thread::scope(|scope| {
        let running = scope.spawn(|| job.run());
        while job.progress().0.is_none_or(|now| rank(now) < rank(stage)) {
            assert!(
                !running.is_finished(),
                "the solve ended before the stage {stage:?}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        let asked = Instant::now();
        job.cancel();
        let outcome = running.join().expect("the solve ends");
        let stopped = asked.elapsed();
        let error = outcome.expect_err("cancelled");
        assert!(
            error.ends_with("cancelled") || error.ends_with("canceled"),
            "{error}"
        );
        stopped
    })
}

#[test]
#[ignore = "on request: cancels the meshing of a part of 100 000 to 300 000 unknowns"]
fn cancel_stops_the_meshing_within_a_second() {
    let stopped = cancel_at(Stage::Mesh);
    println!("stopped {:.3} s after Cancel", stopped.as_secs_f64());
    assert!(stopped < Duration::from_secs(1), "{stopped:?}");
}

#[test]
#[ignore = "on request: cancels the solve of a part of 100 000 to 300 000 unknowns"]
fn cancel_stops_the_solve_within_a_second() {
    for stage in [Stage::Assembly, Stage::Factorisation, Stage::Solve] {
        let stopped = cancel_at(stage);
        println!(
            "{stage:?}: stopped {:.3} s after Cancel",
            stopped.as_secs_f64()
        );
        assert!(stopped < Duration::from_secs(1), "{stage:?}: {stopped:?}");
    }
}
