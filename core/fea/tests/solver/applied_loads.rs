// SPDX-License-Identifier: MIT
//! The sum of a load case's loads beside its reactions (mitcad#6149): the
//! two are equal and opposite in every case, force and moment, whatever
//! the load and its factor.

use crate::support;

use mitcad_fea::{
    Applied, BodySetup, Control, Load, LoadCase, LoadKind, Material, Selection, SolverSettings,
    StaticProblem, Support, SupportKind, Target, solve_static,
};
use mitcad_vec3 as v3;
use support::block;

/// A bar with its end at X = 0 held.
fn bar(loads: Vec<Load>, load_cases: Vec<LoadCase>) -> StaticProblem {
    StaticProblem {
        mesh: block([20.0, 10.0, 10.0], [2, 1, 1]),
        bodies: vec![BodySetup {
            name: "Bar".to_string(),
            material: 0,
        }],
        materials: vec![Material {
            name: "Steel".to_string(),
            youngs_modulus: Some(210_000.0),
            poisson_ratio: Some(0.3),
            density: Some(7.85e-9),
            yield_strength: None,
        }],
        supports: vec![Support {
            name: "Wall".to_string(),
            selection: Selection::faces(&[0]),
            kind: SupportKind::Fixed,
        }],
        loads,
        load_cases,
        contacts: Vec::new(),
    }
}

fn force(name: &str, face: u32, force: [f64; 3]) -> Load {
    Load {
        name: name.to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![face]),
            force,
        },
    }
}

/// Per load case the loads' sum, checked against the reactions' sum.
fn applied(problem: &StaticProblem) -> Vec<Applied> {
    let solved =
        solve_static(problem, &SolverSettings::default(), &Control::none()).expect("solves");
    solved
        .cases
        .iter()
        .map(|case| {
            let mut force = case.applied.force;
            let mut moment = case.applied.moment;
            let size = v3::norm(force).max(1e-3);
            for reaction in &case.reactions {
                force = v3::add(force, reaction.force);
                moment = v3::add(moment, reaction.moment);
            }
            assert!(v3::norm(force) < 1e-6 * size, "{force:?}");
            assert!(v3::norm(moment) < 1e-5 * size * 20.0, "{moment:?}");
            case.applied
        })
        .collect()
}

fn close(a: [f64; 3], b: [f64; 3], within: f64) {
    assert!(v3::distance(a, b) < within, "{a:?} and {b:?}");
}

#[test]
fn each_load_case_has_its_own_sum() {
    let problem = bar(
        vec![
            force("Down", 1, [0.0, 0.0, -100.0]),
            force("Along", 1, [50.0, 0.0, 0.0]),
        ],
        vec![
            LoadCase {
                name: "Working".to_string(),
                loads: vec![(0, 1.0)],
            },
            LoadCase {
                name: "Limit".to_string(),
                loads: vec![(0, 1.5), (1, -2.0)],
            },
        ],
    );
    let sums = applied(&problem);
    close(sums[0].force, [0.0, 0.0, -100.0], 1e-9);
    // At (20, 5, 5) about the origin.
    close(sums[0].moment, [-500.0, 2000.0, 0.0], 1e-6);
    close(sums[1].force, [-100.0, 0.0, -150.0], 1e-9);
}
