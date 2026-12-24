// SPDX-License-Identifier: MIT
//! An elastic support and a mass at a point on a solid body analysed with
//! beams and shells (mitcad#6151): the same as in an analysis of solids.

use mitcad_fea::{
    BodySetup, Load, LoadKind, Selection, StructuralLoad, StructuralProblem, StructuralSupport,
    Support, SupportKind,
};

use crate::common::{relative, solve, steel};
use crate::support::block;

/// A block on an elastic support sinks by its own weight and the mass'
/// over the stiffness.
#[test]
fn a_solid_block_on_an_elastic_support() {
    let size = [40.0, 20.0, 10.0];
    let gravity = 9806.65;
    let mass = 2e-3;
    let problem = StructuralProblem {
        materials: vec![steel()],
        mesh: block(size, [3, 2, 1]),
        bodies: vec![BodySetup {
            name: "Block".to_owned(),
            material: 0,
        }],
        supports: vec![StructuralSupport::Solid(Support {
            name: "Rubber".to_owned(),
            selection: Selection::faces(&[4]),
            kind: SupportKind::Elastic {
                stiffness: 5.0,
                per_area: false,
                every_direction: true,
            },
        })],
        loads: vec![
            StructuralLoad::Gravity {
                name: "Gravity".to_owned(),
                acceleration: [0.0, 0.0, -gravity],
            },
            StructuralLoad::Solid(Load {
                name: "Motor".to_owned(),
                kind: LoadKind::PointMass {
                    faces: vec![5],
                    point: [20.0, 10.0, 25.0],
                    mass,
                    inertia: [[0.0; 3]; 3],
                },
            }),
        ],
        ..StructuralProblem::default()
    };
    let solution = solve(&problem);
    let weight = (7.85e-9 * size[0] * size[1] * size[2] + mass) * gravity;
    let case = &solution.cases[0];
    let reaction = &case.reactions[0];
    assert!(relative(reaction.force[2], weight) < 1e-8, "{reaction:?}");
    let sunk = case
        .solid_displacement
        .iter()
        .map(|u| -u[2])
        .fold(0.0, f64::max);
    assert!(relative(sunk, weight / 5.0) < 1e-3, "sinks {sunk}");
}
