// SPDX-License-Identifier: MIT
//! The Simulate workspace's contact UI test's study in the solver (mitcad#3722,
//! tools/ui-scripts/simulate-contact.json): a 40 × 40 × 10 plate fixed at
//! one side, a 10 × 10 × 40 block standing on its middle with a friction
//! contact (coefficient 0.2), a bolt connector from the block's top to the
//! plate's top preloaded by a force, and a pressure on the block's top.
//! The preload's and the load case's solve must end, and in time: with
//! sliding points the friction's unsymmetric system was solved by a sparse
//! LU that stayed at factorizing for minutes on the UI test's mesh.
//!
//! The statics: the connector stands upright (both ends' centroids at
//! x = y = 20), so in the preload the contact carries the bolt's force,
//! and in the load case the bolt's force and the pressure's together.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use mitcad_fea::bolts::{Bolt, BoltKind, Preload};
use mitcad_fea::contact_analysis::{ContactSolution, PRELOAD_CASE};
use mitcad_fea::{
    ContactKind, ContactSettings, Control, FeaError, Load, LoadCase, LoadKind, SolverChoice,
    SolverSettings, StaticProblem, SupportKind, solve_contact_static,
};

use crate::blocks::{block, join};
use crate::setup::{STEEL_E, contact, material, problem, relative, support};

const PRELOAD: f64 = 10_000.0;
const PRESSURE: f64 = 10.0;
/// The block's 10 × 10 top.
const TOP: f64 = 100.0;
/// The solve's time limit: a few seconds' work in a test build, with room
/// for a busy machine.
const LIMIT: Duration = Duration::from_secs(120);

/// The plate (tags 0 to 5) fixed at x = 0, the block (tags 6 to 11) on
/// it, their meshes not matching (5 mm cells on the plate, 2.5 mm across
/// the block, its sides at 15 and 25).
fn study() -> (StaticProblem, Vec<Bolt>) {
    meshed(
        [8, 8, 2],
        [4, 4, 8],
        ContactKind::Friction { coefficient: 0.2 },
    )
}

/// The same with the plate and the block of these cells and a contact of
/// this kind.
fn meshed(
    plate: [usize; 3],
    standing: [usize; 3],
    kind: ContactKind,
) -> (StaticProblem, Vec<Bolt>) {
    let mesh = join(vec![
        block([0.0, 0.0, 0.0], [40.0, 40.0, 10.0], plate),
        block([15.0, 15.0, 10.0], [10.0, 10.0, 40.0], standing),
    ]);
    let mut setup = problem(
        mesh,
        &[("Plate", 0), ("Block", 0)],
        vec![material("Shop steel", STEEL_E, 0.3)],
    );
    setup.supports = vec![support("Fixed1", &[0], SupportKind::Fixed)];
    setup.contacts = vec![contact("Contact1", kind, &[10], &[5], 0.01)];
    setup.loads = vec![Load {
        name: "Pressure1".to_string(),
        kind: LoadKind::Pressure {
            faces: vec![11],
            pressure: PRESSURE,
        },
    }];
    setup.load_cases = vec![LoadCase {
        name: "Load case 1".to_string(),
        loads: vec![(0, 1.0)],
    }];
    // The connector of the Bolt Preload panel's default diameter (8 mm).
    let bolts = vec![Bolt {
        name: "Bolt1".to_string(),
        kind: BoltKind::Connector {
            ends: [vec![11], vec![5]],
            area: std::f64::consts::PI * 16.0,
            youngs_modulus: STEEL_E,
            expansion: None,
        },
        preload: Preload::Force(PRELOAD),
    }];
    (setup, bolts)
}

/// Solves on a thread of its own with the study's default solver settings
/// (as the app does); past [`LIMIT`] the solve is cancelled and the test
/// fails.
fn solve_in_time(setup: &StaticProblem, bolts: &[Bolt]) -> ContactSolution {
    let cancel = AtomicBool::new(false);
    let (sender, receiver) = mpsc::channel::<Result<ContactSolution, FeaError>>();
    std::thread::scope(|scope| {
        let flag = &cancel;
        scope.spawn(move || {
            let control = Control::none().with_cancel(flag);
            let solved = solve_contact_static(
                setup,
                bolts,
                None,
                &ContactSettings::default(),
                &SolverSettings::default(),
                &control,
            );
            // The receiver is gone only after a timeout's failure.
            let _ = sender.send(solved);
        });
        match receiver.recv_timeout(LIMIT) {
            Ok(solved) => solved.expect("the study solves"),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                cancel.store(true, Ordering::Relaxed);
                panic!("the solve did not end in {} s", LIMIT.as_secs());
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("the solve's thread ended without a result")
            }
        }
    })
}

/// The bolt's force and the contact's normal force of a case.
fn case_values(solved: &ContactSolution, name: &str) -> (f64, f64) {
    let case = solved
        .contact
        .cases
        .iter()
        .find(|c| c.load_case == name)
        .unwrap_or_else(|| panic!("a case {name}"));
    assert_eq!(case.contacts.len(), 1);
    (case.bolts[0].force, case.contacts[0].normal_force)
}

#[test]
fn plate_and_block_with_friction_and_a_bolt_connector_solve_in_time() {
    let (setup, bolts) = study();
    let solved = solve_in_time(&setup, &bolts);
    let names: Vec<&str> = solved
        .solution
        .cases
        .iter()
        .map(|c| c.load_case.as_str())
        .collect();
    assert_eq!(names, [PRELOAD_CASE, "Load case 1"]);
    // The preload: the connector pulls with its force, the contact pushes
    // the block back with the same.
    let (force, pressed) = case_values(&solved, PRELOAD_CASE);
    assert!(relative(force, PRELOAD) < 1e-9, "preload {force}");
    assert!(
        relative(pressed, PRELOAD) < 1e-4,
        "contact force {pressed} under the preload {PRELOAD}"
    );
    // The load case: the block held by the contact against the locked
    // bolt's force and the pressure.
    let (force, pressed) = case_values(&solved, "Load case 1");
    let expected = force + PRESSURE * TOP;
    assert!(force > 0.0, "bolt force {force}");
    assert!(
        relative(pressed, expected) < 1e-4,
        "contact force {pressed}, bolt and pressure {expected}"
    );
    // Path dependent: in the automatic four load steps.
    for case in &solved.contact.cases {
        assert_eq!(case.steps, 4, "{}", case.load_case);
    }
    // A work cap (mitcad#6543): the bodies are factorised once, not for
    // each change of the contact, which made at least two in each of the
    // eight load steps.
    assert!(
        solved.factorisations.len() < 8,
        "{:#?}",
        solved.factorisations
    );
}

/// The one factorisation's results are those of each iteration's own matrix
/// (mitcad#6543), which the iterative solver takes: a small mesh of the
/// same plate, block and connector, the contact sticking (its system is
/// symmetric, as the iterative solver needs).
#[test]
fn one_factorisation_gives_the_results_of_each_iterations_matrix() {
    let (setup, bolts) = meshed([4, 4, 1], [2, 2, 2], ContactKind::Separating);
    let solve = |choice: SolverChoice| {
        solve_contact_static(
            &setup,
            &bolts,
            None,
            &ContactSettings::default(),
            &SolverSettings {
                choice,
                ..SolverSettings::default()
            },
            &Control::none(),
        )
        .expect("solves")
    };
    let once = solve(SolverChoice::Direct);
    let each = solve(SolverChoice::Iterative);
    // The faces lie on each other, their gaps rounding: every point starts
    // closed, so that no iteration leaves the block to hinge on a few of
    // them, which the one factorisation cannot solve.
    assert_eq!(once.factorisations.len(), 1, "{:#?}", once.factorisations);
    assert!(
        each.factorisations.len() >= 16,
        "{:#?}",
        each.factorisations
    );
    for (a, b) in once.solution.cases.iter().zip(&each.solution.cases) {
        let largest = b
            .displacement
            .iter()
            .flatten()
            .fold(0.0f64, |most, u| most.max(u.abs()));
        assert!(largest > 0.0);
        for (u, w) in a
            .displacement
            .iter()
            .flatten()
            .zip(b.displacement.iter().flatten())
        {
            assert!((u - w).abs() < 1e-5 * largest, "{u} and {w}");
        }
    }
    for name in [PRELOAD_CASE, "Load case 1"] {
        let (a, b) = (case_values(&once, name), case_values(&each, name));
        assert!(relative(a.0, b.0) < 1e-5, "bolt {} and {}", a.0, b.0);
        assert!(relative(a.1, b.1) < 1e-5, "contact {} and {}", a.1, b.1);
    }
}
