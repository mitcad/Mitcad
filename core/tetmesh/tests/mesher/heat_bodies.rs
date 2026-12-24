// SPDX-License-Identifier: MIT
//! Heat conduction on bodies the mesher meshes (mitcad#3332, mitcad#1335
//! section 16's phase 3 case): a solid cylinder generating heat, which the
//! structured meshes of the solver's own tests cannot make (their axis
//! would be a row of flat elements).

use crate::support;

use std::f64::consts::PI;

use mitcad_fea::{
    BodySetup, Control, Selection, ThermalCondition, ThermalKind, ThermalMaterial, ThermalProblem,
    solve_thermal,
};
use mitcad_tetmesh::{MeshControl, MeshSizes, mesh_body};
use support::{close, direct, solid_cylinder};

/// A solid cylinder, radius 10 mm and 20 mm long, generating 10 mW/mm³
/// (10 MW/m³) with a conductivity of 50 mW/(mm·K) (W/(m·K)), its side
/// held at 20 °C and its ends insulated: `T(r) = Ts + q (R² − r²) / 4k`,
/// 5 K above the side on the axis. On the mesher's meshes of three sizes
/// the largest error at the nodes, against that rise, falls as the mesh is
/// refined and is below 1 % on the finest; the heat made in the body
/// leaves through its side.
#[test]
fn a_solid_cylinder_generating_heat_on_generated_meshes() {
    let (radius, length, k, q, side) = (10.0, 20.0, 50.0, 10.0, 20.0);
    let rise = q * radius * radius / (4.0 * k);
    let surface = solid_cylinder(radius, length, 16, 4);
    let mut errors = Vec::new();
    for size in [5.0, 3.5, 2.5] {
        let sizes = MeshSizes {
            max_size: Some(size),
            ..MeshSizes::default()
        };
        let body = mesh_body(&surface, &sizes, &MeshControl::new()).expect("meshes");
        body.mesh.validate(1).expect("a valid mesh");
        let problem = ThermalProblem {
            mesh: body.mesh,
            bodies: vec![BodySetup {
                name: "Rod".to_owned(),
                material: 0,
            }],
            materials: vec![ThermalMaterial {
                name: "Steel".to_owned(),
                conductivity: Some(k),
            }],
            conditions: vec![
                ThermalCondition {
                    name: "Side".to_owned(),
                    kind: ThermalKind::Temperature {
                        selection: Selection::faces(&[0, 1]),
                        temperature: side,
                    },
                },
                ThermalCondition {
                    name: "Heat".to_owned(),
                    kind: ThermalKind::HeatGeneration {
                        bodies: vec![0],
                        power: q,
                    },
                },
            ],
            ..ThermalProblem::default()
        };
        let solution = solve_thermal(&problem, &direct(), &Control::none()).expect("solves");
        let error = problem
            .mesh
            .nodes
            .iter()
            .zip(&solution.temperature)
            .map(|(x, t)| {
                let r2 = x[0] * x[0] + x[1] * x[1];
                (t - (side + q * (radius * radius - r2) / (4.0 * k))).abs()
            })
            .fold(0.0, f64::max)
            / rise;
        // The heat made (the mesh's volume within its curved elements'
        // error of the cylinder's) leaves through the side.
        let made = solution.heat[1].heat;
        assert!(
            close(made, q * PI * radius * radius * length, 1e-3),
            "size {size}: made {made}"
        );
        assert!(
            (solution.heat[0].heat + made).abs() < 1e-8 * made,
            "size {size}: {:?}",
            solution.heat
        );
        errors.push((size, problem.mesh.elements.len(), error));
    }
    let (_, _, coarsest) = errors[0];
    let (_, _, finest) = errors[errors.len() - 1];
    assert!(
        finest < 0.01 && finest < coarsest,
        "the largest error against the rise, by size and elements: {errors:?}"
    );
}
