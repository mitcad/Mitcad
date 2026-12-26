// SPDX-License-Identifier: MIT
//! Mixed models: a cantilever half solid and half beam, coupled at the
//! solid's end face; a solid bar's twist against the beam model of the
//! same member (the section solver's torsion constant); a shell strip
//! carrying a beam through a coupling of its edge. Each against beam
//! theory, the error falling with the mesh.

use mitcad_fea::{
    BodySetup, Control, Coupling, CouplingTarget, Selection, ShellBody, ShellElement,
    SolverSettings, StructuralLoad, StructuralProblem, StructuralSupport, Support, SupportKind,
    solve_structure,
};

use crate::common::{
    E, NU, add_member, fixed, material, node_at, rectangle, relative, shear_modulus, solve, steel,
};
use crate::support::block;

fn wall() -> StructuralSupport {
    StructuralSupport::Solid(Support {
        name: "Wall".to_owned(),
        selection: Selection::faces(&[0]),
        kind: SupportKind::Fixed,
    })
}

/// A 10 × 10 bar from x = 0 to 100 (its middle line at y = z = 5): solid
/// up to x = 50 (`n` cells along it), a beam beyond, coupled to the
/// solid's end face by a distributing coupling; a force of 100 N down at
/// the tip.
fn half_and_half(n: [usize; 3]) -> f64 {
    half_and_half_joint(n, true).0
}

/// [`half_and_half`]'s tip deflection, and the joint's deflection and
/// rotation (down, and about Y); the coupling distributing or rigid.
fn half_and_half_joint(n: [usize; 3], distributing: bool) -> (f64, f64, f64) {
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        mesh: block([50.0, 10.0, 10.0], n),
        bodies: vec![BodySetup {
            name: "Root".to_owned(),
            material: 0,
        }],
        sections: vec![rectangle(10.0, 10.0)],
        ..StructuralProblem::default()
    };
    let joint = node_at(&mut problem, [50.0, 5.0, 5.0]);
    let nodes = add_member(
        &mut problem,
        "Arm",
        joint,
        [100.0, 5.0, 5.0],
        5,
        0,
        [0.0, 1.0, 0.0],
    );
    let tip = *nodes.last().expect("a tip");
    problem.couplings = vec![Coupling {
        name: "Joint".to_owned(),
        node: joint,
        target: CouplingTarget::SolidFaces(vec![1]),
        distributing,
    }];
    problem.supports = vec![wall()];
    problem.loads = vec![StructuralLoad::Nodes {
        name: "Tip".to_owned(),
        nodes: vec![tip],
        force: [0.0, 0.0, -100.0],
        moment: [0.0; 3],
    }];
    let solution = solve(&problem);
    let case = &solution.cases[0];
    // The wall carries the load.
    assert!(relative(case.reactions[0].force[2], 100.0) < 1e-8);
    (
        -case.nodes[tip][2],
        -case.nodes[joint][2],
        case.nodes[joint][4],
    )
}

/// The half-solid, half-beam cantilever deflects as the whole beam would
/// (Timoshenko: F L³ / 3 E I + F L / κ G A), within 1 % on the finest
/// mesh, closer than on a coarse one, when the beam's end is spread over
/// the solid's face (a distributing coupling). The tip follows from the
/// joint's deflection and rotation exactly as beam theory carries them
/// along the beam. A rigid coupling holds the solid's end face flat (no
/// warping, no contraction across it), so the same model is stiffer.
#[test]
fn beam_coupled_to_solid() {
    let (force, length, side): (f64, f64, f64) = (100.0, 100.0, 10.0);
    let inertia = side.powi(4) / 12.0;
    let kappa = 10.0 * (1.0 + NU) / (12.0 + 11.0 * NU);
    let expected = force * length.powi(3) / (3.0 * E * inertia)
        + force * length / (kappa * shear_modulus(NU) * side * side);
    let coarse = relative(half_and_half([3, 1, 1]), expected);
    let (tip, joint, turn) = half_and_half_joint([15, 3, 3], true);
    // The beam from the joint to the tip (b = 50), exact.
    let b = length / 2.0;
    let shear_area = rectangle(10.0, 10.0).shear_areas[1];
    let carried = joint
        + turn * b
        + force * b.powi(3) / (3.0 * E * inertia)
        + force * b / (shear_modulus(NU) * shear_area);
    assert!(
        relative(tip, carried) < 1e-6,
        "tip {tip}, the joint's motion carried along the beam {carried}"
    );
    let (rigid, _, _) = half_and_half_joint([15, 3, 3], false);
    assert!(rigid < tip, "rigid {rigid}, distributing {tip}");
    let fine = relative(tip, expected);
    // Beam theory at the joint (a = 50 of L = 100): w = F a² (3L − a) / 6EI
    // + F a / κGA, θ = F a (2L − a) / 2EI.
    let a = length / 2.0;
    let joint_expected = force * a * a * (3.0 * length - a) / (6.0 * E * inertia)
        + force * a / (kappa * shear_modulus(NU) * side * side);
    let turn_expected = force * a * (2.0 * length - a) / (2.0 * E * inertia);
    assert!(
        fine < 0.01,
        "error {fine}: tip {tip} against {expected}; joint {joint} against {joint_expected}, turned {turn} against {turn_expected}; coarse error {coarse}"
    );
    assert!(fine < coarse, "errors {coarse} (coarse), {fine} (fine)");
}

/// The twist of a 20 × 10 solid bar between x = 50 and x = 150 under a
/// torque at its end: the solid's, `n` cells, and the beam model's from
/// the section solver's torsion constant.
fn solid_twist(n: [usize; 3], torque: f64) -> f64 {
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        mesh: block([200.0, 20.0, 10.0], n),
        bodies: vec![BodySetup {
            name: "Bar".to_owned(),
            material: 0,
        }],
        ..StructuralProblem::default()
    };
    let end = node_at(&mut problem, [200.0, 10.0, 5.0]);
    problem.couplings = vec![Coupling {
        name: "End".to_owned(),
        node: end,
        target: CouplingTarget::SolidFaces(vec![1]),
        distributing: false,
    }];
    problem.supports = vec![wall()];
    problem.loads = vec![StructuralLoad::Nodes {
        name: "Torque".to_owned(),
        nodes: vec![end],
        force: [0.0; 3],
        moment: [torque, 0.0, 0.0],
    }];
    let solution = solve(&problem);
    let case = &solution.cases[0];
    // The least-squares rotation about the bar's axis of a cross-section's
    // nodes.
    let rotation = |x: f64| {
        let (mut num, mut den) = (0.0, 0.0);
        for (p, u) in problem.mesh.nodes.iter().zip(&case.solid_displacement) {
            if (p[0] - x).abs() < 1e-9 {
                let (ry, rz) = (p[1] - 10.0, p[2] - 5.0);
                num += ry * u[2] - rz * u[1];
                den += ry * ry + rz * rz;
            }
        }
        num / den
    };
    rotation(150.0) - rotation(50.0)
}

/// The solid bar twists as its beam model (T L / G J, J from the section
/// solver) within 1 %, closer on the finer mesh.
#[test]
fn solid_bar_twists_as_its_beam() {
    let torque = 10_000.0;
    // The beam model of the same member.
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        sections: vec![rectangle(20.0, 10.0)],
        ..StructuralProblem::default()
    };
    let start = node_at(&mut problem, [0.0, 10.0, 5.0]);
    let nodes = add_member(
        &mut problem,
        "Bar",
        start,
        [200.0, 10.0, 5.0],
        4,
        0,
        [0.0, 1.0, 0.0],
    );
    problem.supports = vec![fixed("Wall", vec![start])];
    problem.loads = vec![StructuralLoad::Nodes {
        name: "Torque".to_owned(),
        nodes: vec![nodes[4]],
        force: [0.0; 3],
        moment: [torque, 0.0, 0.0],
    }];
    let beam = solve(&problem);
    let beam_twist = beam.cases[0].nodes[nodes[3]][3] - beam.cases[0].nodes[nodes[1]][3];
    let j = problem.sections[0].torsion_constant;
    assert!(relative(beam_twist, torque * 100.0 / (shear_modulus(NU) * j)) < 1e-9);
    let coarse = relative(solid_twist([20, 4, 2], torque), beam_twist);
    let fine = relative(solid_twist([40, 10, 5], torque), beam_twist);
    assert!(fine < 0.01, "error {fine}");
    assert!(fine < coarse, "errors {coarse} (coarse), {fine} (fine)");
}

/// A 50 × 10 shell strip (thickness 1, clamped at x = 0, `n` elements
/// along it, two across) carrying a beam of the strip's section from
/// x = 50 to 100 through a coupling of its free edge; Poisson's ratio 0,
/// so the strip bends as a beam.
fn strip_and_beam(n: usize) -> f64 {
    let mut problem = StructuralProblem {
        materials: vec![material(0.0)],
        shell_bodies: vec![ShellBody {
            name: "Strip".to_owned(),
            material: 0,
            thickness: 1.0,
        }],
        sections: vec![rectangle(10.0, 1.0)],
        ..StructuralProblem::default()
    };
    for j in 0..=2 {
        for i in 0..=n {
            problem
                .nodes
                .push([50.0 * i as f64 / n as f64, 5.0 * j as f64, 0.0]);
        }
    }
    let index = |i: usize, j: usize| i + (n + 1) * j;
    for j in 0..2 {
        for i in 0..n {
            problem.shells.push(ShellElement {
                nodes: [
                    index(i, j),
                    index(i + 1, j),
                    index(i + 1, j + 1),
                    index(i, j + 1),
                ],
                body: 0,
            });
        }
    }
    let clamped: Vec<usize> = (0..=2).map(|j| index(0, j)).collect();
    let edge: Vec<usize> = (0..=2).map(|j| index(n, j)).collect();
    problem.nodes.push([50.0, 5.0, 0.0]);
    let joint = problem.nodes.len() - 1;
    let nodes = add_member(
        &mut problem,
        "Arm",
        joint,
        [100.0, 5.0, 0.0],
        4,
        0,
        [0.0, 1.0, 0.0],
    );
    let tip = *nodes.last().expect("a tip");
    problem.couplings = vec![Coupling {
        name: "Edge".to_owned(),
        node: joint,
        target: CouplingTarget::Nodes(edge),
        distributing: false,
    }];
    problem.supports = vec![fixed("Clamp", clamped)];
    problem.loads = vec![StructuralLoad::Nodes {
        name: "Tip".to_owned(),
        nodes: vec![tip],
        force: [0.0, 0.0, -1.0],
        moment: [0.0; 3],
    }];
    let solution =
        solve_structure(&problem, &SolverSettings::default(), &Control::none()).expect("solves");
    -solution.cases[0].nodes[tip][2]
}

/// The strip and the beam deflect as one cantilever (bending and shear
/// with Reissner's 5/6), within 1 % on 20 elements along the strip.
#[test]
fn shell_carries_beam() {
    let (length, width, t): (f64, f64, f64) = (100.0, 10.0, 1.0);
    let inertia = width * t.powi(3) / 12.0;
    let expected = length.powi(3) / (3.0 * E * inertia)
        + length / (5.0 / 6.0 * shear_modulus(0.0) * width * t);
    let coarse = relative(strip_and_beam(2), expected);
    let fine = relative(strip_and_beam(20), expected);
    assert!(fine < 0.01, "error {fine}");
    assert!(fine < coarse, "errors {coarse} (coarse), {fine} (fine)");
}

/// A coupling of nodes a support holds is refused in words.
#[test]
fn coupling_of_held_nodes_refused() {
    let mut problem = StructuralProblem {
        materials: vec![steel()],
        mesh: block([50.0, 10.0, 10.0], [2, 1, 1]),
        bodies: vec![BodySetup {
            name: "Root".to_owned(),
            material: 0,
        }],
        ..StructuralProblem::default()
    };
    let joint = node_at(&mut problem, [0.0, 5.0, 5.0]);
    problem.couplings = vec![Coupling {
        name: "Joint".to_owned(),
        node: joint,
        target: CouplingTarget::SolidFaces(vec![0]),
        distributing: false,
    }];
    problem.supports = vec![wall()];
    let error = solve_structure(&problem, &SolverSettings::default(), &Control::none())
        .expect_err("held nodes");
    assert_eq!(
        error.to_string(),
        "coupling Joint ties nodes a support holds: support the reference node instead"
    );
}

/// The results file keeps the beams' and shells' section (version 6) as it
/// was written.
#[test]
fn results_file_keeps_beams_and_shells() {
    use mitcad_fea::store::{StoredResults, decode, encode};
    use mitcad_fea::{
        BeamForces, BeamStress, DisplayCase, MemberResults, MemberStation, Mesh, Method,
        ShellResults, ShellSummary, StaticResult, StaticSolution, StructuralResults, SymTensor,
    };
    let station = MemberStation {
        at: 250.0,
        forces: BeamForces {
            axial: 1.0,
            shear: [2.0, 3.0],
            torsion: 4.0,
            bending: [5.0, 6.0],
        },
        stress: BeamStress {
            normal_max: 7.0,
            normal_min: -8.0,
            shear: 9.0,
            equivalent: 10.0,
        },
        displacement: [0.1, 0.2, 0.3, 0.4, 0.5, 0.6],
    };
    let results = StoredResults {
        key: "frame".to_owned(),
        mesh: Mesh::default(),
        bodies: Vec::new(),
        mesh_info: String::new(),
        solution: StaticSolution {
            cases: vec![StaticResult {
                load_case: "Wind".to_owned(),
                displacement: Vec::new(),
                strain: Vec::new(),
                stress: Vec::new(),
                reactions: Vec::new(),
                iterations: 0,
                applied: mitcad_fea::Applied::default(),
            }],
            method: Method::Direct,
            dofs: 42,
            memory: 0,
            device: "CPU".to_owned(),
        },
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: Some(StructuralResults {
            members: vec![MemberResults {
                name: "Beam".to_owned(),
                length: 500.0,
                cases: vec![vec![station, station]],
                // Version 8 (mitcad#4809): its line, axes and body points.
                start: [0.0, 0.0, 0.0],
                end: [500.0, 0.0, 0.0],
                axes: [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                surface: [0, 3],
            }],
            shells: vec![ShellResults {
                name: "Plate".to_owned(),
                thickness: 2.0,
                cases: vec![ShellSummary {
                    max_von_mises: [11.0, 12.0],
                    max_displacement: 0.7,
                }],
            }],
            points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            triangles: vec![[0, 1, 2]],
            cases: vec![DisplayCase {
                displacement: vec![[0.0, 0.0, -0.1]; 3],
                stress: vec![SymTensor([1.0, 2.0, 3.0, 4.0, 5.0, 6.0]); 3],
            }],
        }),
        // Topology optimisation (mitcad#3281).
        topology: None,
        printed: None,
        vibration: None,
        impact: None,
    };
    let read = decode(&encode(&results)).expect("reads back");
    assert_eq!(read, results);
    // The member's diagram of its bending moment about axis 2 (mitcad#4809):
    // drawn along axis 1, its largest value 10 mm off the line; the field
    // has the member's body and the band, valued as the stations.
    let structural = read.structural.as_ref().expect("beams");
    let quantity = mitcad_fea::MemberQuantity::named("bending_moment_2").expect("a quantity");
    assert_eq!(quantity.unit(), "N·mm");
    let (field, diagrams) = structural.member_field(0, quantity, Some(10.0));
    assert_eq!(diagrams.len(), 1);
    assert_eq!(diagrams[0].values, vec![6.0, 6.0]);
    assert_eq!(diagrams[0].base[0], [250.0, 0.0, 0.0]);
    let top = diagrams[0].outline[0];
    assert!(
        (top[0] - 250.0).abs() < 1e-9 && (top[1] - 10.0).abs() < 1e-9 && top[2].abs() < 1e-9,
        "{top:?}"
    );
    assert_eq!(field.triangles.len(), 3);
    assert_eq!((field.min, field.max), (6.0, 6.0));
    assert!(mitcad_fea::MemberQuantity::named("shear").is_none());
}
