// SPDX-License-Identifier: MIT
//! What an impact analysis refuses, in words that say what to do.

use mitcad_fea::contacts::{Contact, ContactKind};
use mitcad_fea::impact::{Ball, Floor};
use mitcad_fea::{BodyLaw, ImpactProblem, SupportKind, precheck_impact};

use crate::common::{both, material, plane, problem, shifted};
use crate::support::block;

fn falling() -> ImpactProblem {
    let mut falling = problem(
        block([10.0; 3], [1, 1, 1]),
        1,
        material(2000.0, 0.3, 1e-9),
        None,
    );
    falling.velocities = vec![[0.0, 0.0, -1000.0]];
    falling.floor = Some(Floor {
        normal: [0.0, 0.0, 1.0],
        friction: 0.1,
    });
    falling
}

#[track_caller]
fn refused(change: impl FnOnce(&mut ImpactProblem), words: &str) {
    let mut problem = falling();
    precheck_impact(&problem).expect("good as it is");
    change(&mut problem);
    let why = precheck_impact(&problem)
        .expect_err("it must be refused")
        .to_string();
    assert!(why.contains(words), "“{why}” does not say “{words}”");
}

#[test]
fn a_problem_that_cannot_be_solved_says_why() {
    refused(|p| p.materials[0].density = None, "density not given");
    refused(|p| p.materials[0].density = Some(0.0), "must be above 0");
    refused(|p| p.velocities.clear(), "the time to solve must be given");
    refused(|p| p.settings.end = Some(0.0), "must be above 0");
    refused(|p| p.settings.frames = 0, "keeps 1 to");
    refused(|p| p.settings.friction = -0.1, "must not be negative");
    refused(
        |p| {
            p.floor = Some(Floor {
                normal: [0.0; 3],
                friction: 0.0,
            });
        },
        "the floor has no direction",
    );
    refused(
        |p| {
            p.laws = vec![BodyLaw {
                breaking: Some(0.1),
                ..BodyLaw::default()
            }];
        },
        "it must yield first",
    );
    refused(
        |p| {
            let mut moving = plane("Push", 0);
            moving.kind = SupportKind::Displacement {
                axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                values: [Some(1.0), None, None],
            };
            p.supports = vec![moving];
        },
        "support Push moves the bodies",
    );
    refused(
        |p| {
            p.ball = Some(Ball {
                mass: 1e-4,
                radius: 2.0,
                at: [500.0, 0.0, 0.0],
                velocity: [0.0, 0.0, -100.0],
            });
        },
        "flies past the bodies",
    );
}

#[test]
fn a_bond_across_a_gap_is_refused() {
    let mesh = both(
        block([10.0; 3], [1, 1, 1]),
        shifted(block([10.0; 3], [1, 1, 1]), 13.0),
    );
    let mut apart = problem(mesh, 2, material(2000.0, 0.3, 1e-9), Some(1e-5));
    apart.velocities = vec![[1.0, 0.0, 0.0]; 2];
    apart.contacts = vec![Contact {
        name: "Glue".to_owned(),
        kind: ContactKind::Bonded,
        sides: [vec![1], vec![100]],
        tolerance: 0.1,
        conductance: None,
    }];
    let why = mitcad_fea::solve_impact(&apart, &mitcad_fea::Control::none())
        .expect_err("nothing to bond")
        .to_string();
    assert!(why.contains("contact Glue") && why.contains("nothing is bonded"));
}
