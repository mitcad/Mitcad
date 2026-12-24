// SPDX-License-Identifier: MIT
//! Bonded contacts (mitcad#1335 sections 7.4 and 16): the touching faces
//! found and nothing else, a bar of two bonded bodies equal to one body
//! (the verification case "bonded two-body bar equal to one body"), with
//! matching and non-matching meshes and both solvers, the reactions
//! balancing through a contact, a body held only through its contact, a
//! finer side covered in part, and the refusals in words.

use mitcad_fea::contacts::{detect, mesh_surfaces, tie_points};
use mitcad_fea::{
    BodySetup, Contact, ContactKind, Control, FeaError, Load, LoadKind, Material, Mesh, Selection,
    SolverChoice, SolverSettings, StaticProblem, Support, SupportKind, Target, ThermalStrain,
    precheck, solve_static, solve_static_with_temperature,
};

use crate::blocks::{block, join, nodes_at_x};

const E: f64 = 210_000.0;
const NU: f64 = 0.3;

fn steel() -> Material {
    Material {
        name: "Steel".to_string(),
        youngs_modulus: Some(E),
        poisson_ratio: Some(NU),
        density: None,
        yield_strength: None,
    }
}

fn problem(mesh: Mesh, names: &[&str]) -> StaticProblem {
    StaticProblem {
        mesh,
        bodies: names
            .iter()
            .map(|name| BodySetup {
                name: name.to_string(),
                material: 0,
            })
            .collect(),
        materials: vec![steel()],
        ..StaticProblem::default()
    }
}

fn support(name: &str, faces: &[u32], kind: SupportKind) -> Support {
    Support {
        name: name.to_string(),
        selection: Selection::faces(faces),
        kind,
    }
}

fn bonded(name: &str, a: &[u32], b: &[u32]) -> Contact {
    Contact {
        name: name.to_string(),
        kind: ContactKind::Bonded,
        sides: [a.to_vec(), b.to_vec()],
        tolerance: 0.1,
        conductance: None,
    }
}

fn settings(choice: SolverChoice) -> SolverSettings {
    SolverSettings {
        choice,
        tolerance: 1e-12,
        ..SolverSettings::default()
    }
}

/// The face tags of the detected pairs, each pair ascending.
fn detected_tags(mesh: &Mesh, tolerance: f64) -> Vec<[u32; 2]> {
    let surfaces = mesh_surfaces(mesh);
    let mut pairs: Vec<[u32; 2]> = detect(&surfaces, tolerance)
        .into_iter()
        .map(|found| {
            let [a, b] = found.surfaces.map(|s| surfaces[s].face);
            assert!(found.area > 0.0);
            [a.min(b), a.max(b)]
        })
        .collect();
    pairs.sort_unstable();
    pairs
}

#[test]
fn detection_finds_touching_faces_and_not_edges() {
    // A, B beside it along X, C on top of A: B and C meet along an edge
    // only (their faces x = 10 and z = 10 face each other but share no
    // area), which is no contact.
    let mesh = join(vec![
        block([0.0, 0.0, 0.0], [10.0, 10.0, 10.0], [2, 2, 2]),
        block([10.0, 0.0, 0.0], [10.0, 10.0, 10.0], [3, 2, 2]),
        block([0.0, 0.0, 10.0], [10.0, 10.0, 10.0], [2, 3, 2]),
    ]);
    // A's x = 10 (1) with B's x = 10 (6); A's z = 10 (5) with C's z = 10
    // (16).
    assert_eq!(detected_tags(&mesh, 0.1), vec![[1, 6], [5, 16]]);
    let surfaces = mesh_surfaces(&mesh);
    for found in detect(&surfaces, 0.1) {
        assert!(
            (found.area - 100.0).abs() < 1e-6,
            "a full 10 × 10 face touches: {}",
            found.area
        );
    }
}

#[test]
fn detection_keeps_to_the_tolerance() {
    let mesh = join(vec![
        block([0.0, 0.0, 0.0], [10.0, 10.0, 10.0], [2, 2, 2]),
        block([10.05, 2.0, 0.0], [10.0, 10.0, 10.0], [2, 2, 2]),
    ]);
    assert_eq!(detected_tags(&mesh, 0.1), vec![[1, 6]]);
    assert!(detected_tags(&mesh, 0.01).is_empty());
    let surfaces = mesh_surfaces(&mesh);
    let found = detect(&surfaces, 0.1);
    assert_eq!(found.len(), 1);
    // The faces overlap over 10 × 8.
    assert!(
        (found[0].area - 80.0).abs() < 10.0,
        "about the overlap: {}",
        found[0].area
    );
}

/// A bar of two bodies, 20 × 10 × 10, held by symmetry planes and pulled
/// at x = 20: the exact solution is linear. Where the meshes match, the tie
/// joins coincident nodes; where they do not, the mortar tie passes the
/// patch test (mitcad#3330): the solution is exact either way.
fn tension_bar(b_cells: [usize; 3]) -> StaticProblem {
    let mesh = join(vec![
        block([0.0, 0.0, 0.0], [10.0, 10.0, 10.0], [2, 2, 2]),
        block([10.0, 0.0, 0.0], [10.0, 10.0, 10.0], b_cells),
    ]);
    let mut setup = problem(mesh, &["Left", "Right"]);
    setup.supports = vec![
        support("X", &[0], SupportKind::Frictionless),
        support("Y", &[2, 8], SupportKind::Frictionless),
        support("Z", &[4, 10], SupportKind::Frictionless),
    ];
    setup.loads = vec![Load {
        name: "Pull".to_string(),
        kind: LoadKind::Pressure {
            faces: vec![7],
            pressure: -50.0,
        },
    }];
    setup.contacts = vec![bonded("Joint", &[1], &[6])];
    setup
}

#[test]
fn bonded_bar_in_tension_exact_on_matching_and_non_matching_meshes() {
    let sigma = 50.0;
    let elongation = sigma * 20.0 / E;
    // (the second body's cells, the solver, the allowed error at a node as
    // a share of the elongation: the solver's rounding, a little more where
    // the segments of non-matching faces are clipped; the stresses checked
    // too, the end's mean displacement where the meshes do not match)
    for (cells, choice, share) in [
        ([2, 2, 2], SolverChoice::Direct, None),
        ([2, 2, 2], SolverChoice::Iterative, None),
        ([3, 3, 3], SolverChoice::Direct, Some(1e-6)),
        ([3, 3, 3], SolverChoice::Iterative, Some(1e-5)),
        ([4, 3, 5], SolverChoice::Direct, Some(1e-6)),
    ] {
        let exact = if choice == SolverChoice::Direct {
            1e-8
        } else {
            1e-5
        };
        let allowed = share.unwrap_or(exact) * elongation;
        let setup = tension_bar(cells);
        let solution = solve_static(&setup, &settings(choice), &Control::none()).expect("solves");
        let result = &solution.cases[0];
        for (node, p) in setup.mesh.nodes.iter().enumerate() {
            let expected = [
                sigma * p[0] / E,
                -NU * sigma * p[1] / E,
                -NU * sigma * p[2] / E,
            ];
            for (k, (got, want)) in result.displacement[node].iter().zip(expected).enumerate() {
                assert!(
                    (got - want).abs() < allowed,
                    "{cells:?} {choice:?}: node {node} component {k}: {got} for {want}"
                );
            }
        }
        // A uniform stress in both bodies (the patch test).
        let stress_allowed = 1e3 * share.unwrap_or(exact).max(exact) * sigma;
        for stresses in &result.stress {
            for tensor in stresses {
                assert!(
                    (tensor.0[0] - sigma).abs() < stress_allowed,
                    "{cells:?} {choice:?}: σxx {}",
                    tensor.0[0]
                );
            }
        }
        if share.is_some() {
            // The bar's end moves as one body's would.
            let end = nodes_at_x(&setup.mesh, 20.0);
            let mean = end
                .iter()
                .map(|&node| result.displacement[node][0])
                .sum::<f64>()
                / end.len() as f64;
            assert!(
                ((mean - elongation) / elongation).abs() < 1e-4,
                "{cells:?} {choice:?}: the end moves {mean} for {elongation}"
            );
        }
        // The X plane carries the whole pull through the contact.
        let x = &result.reactions[0];
        assert!(
            (x.force[0] + sigma * 100.0).abs() < 1e-4 * sigma * 100.0,
            "reaction {:?}",
            x.force
        );
    }
}

/// A cantilever 40 × 10 × 10 fixed at x = 0 with a tip force, as one body
/// or as two bodies bonded at x = 20 (`b_cells` the second body's cells).
fn cantilever(two: Option<[usize; 3]>) -> StaticProblem {
    let force = Load {
        name: "Tip".to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![if two.is_some() { 7 } else { 1 }]),
            force: [0.0, 0.0, -1000.0],
        },
    };
    let mut setup = match two {
        None => problem(
            block([0.0, 0.0, 0.0], [40.0, 10.0, 10.0], [8, 2, 2]),
            &["Beam"],
        ),
        Some(cells) => {
            let mut setup = problem(
                join(vec![
                    block([0.0, 0.0, 0.0], [20.0, 10.0, 10.0], [4, 2, 2]),
                    block([20.0, 0.0, 0.0], [20.0, 10.0, 10.0], cells),
                ]),
                &["Root", "Tip"],
            );
            setup.contacts = vec![bonded("Joint", &[1], &[6])];
            setup
        }
    };
    setup.supports = vec![support("Wall", &[0], SupportKind::Fixed)];
    setup.loads = vec![force];
    setup
}

/// The mean Z displacement of the nodes at x = 40.
fn tip_deflection(setup: &StaticProblem, choice: SolverChoice) -> f64 {
    let solution = solve_static(setup, &settings(choice), &Control::none()).expect("solves");
    let result = &solution.cases[0];
    let tip = nodes_at_x(&setup.mesh, 40.0);
    let mean = tip
        .iter()
        .map(|&node| result.displacement[node][2])
        .sum::<f64>()
        / tip.len() as f64;
    // The wall holds the whole tip force.
    let wall = &result.reactions[0];
    assert!(
        (wall.force[2] - 1000.0).abs() < 1e-4 * 1000.0,
        "wall reaction {:?}",
        wall.force
    );
    mean
}

#[test]
fn bonded_two_body_bar_equals_one_body() {
    let one = tip_deflection(&cantilever(None), SolverChoice::Direct);
    assert!(one < 0.0);
    // Matching meshes: the tie joins coincident nodes, the same as one
    // body.
    let matching = tip_deflection(&cantilever(Some([4, 2, 2])), SolverChoice::Direct);
    assert!(
        ((matching - one) / one).abs() < 1e-8,
        "matching meshes: {matching} for {one}"
    );
    // Non-matching meshes, both solvers: within 1 % of one body (mitcad#1335
    // criterion 1's displacement tolerance; the tip half's finer mesh is a
    // little more flexible, the mortar tie adds no error of its own).
    for choice in [SolverChoice::Direct, SolverChoice::Iterative] {
        let other = tip_deflection(&cantilever(Some([6, 3, 3])), choice);
        assert!(
            ((other - one) / one).abs() < 0.01,
            "{choice:?}, non-matching meshes: {other} for {one}"
        );
    }
}

#[test]
fn a_body_held_only_through_its_contact_passes_the_check() {
    // The tip body has no support of its own.
    precheck(&cantilever(Some([6, 3, 3]))).expect("held through the contact");
    // Without the contact it is free.
    let mut loose = cantilever(Some([6, 3, 3]));
    loose.contacts.clear();
    match precheck(&loose) {
        Err(FeaError::Unconstrained { body, motions }) => {
            assert_eq!(body, "Tip");
            assert_eq!(motions.len(), 6);
        }
        other => panic!("expected the tip body free, got {other:?}"),
    }
    // Bonded bodies free together are named together.
    let mut free = cantilever(Some([6, 3, 3]));
    free.supports = vec![support("Plane", &[0], SupportKind::Frictionless)];
    match precheck(&free) {
        Err(FeaError::Unconstrained { body, motions }) => {
            assert_eq!(body, "Root (bonded to Tip)");
            assert!(motions.contains(&"move along Y".to_string()), "{motions:?}");
        }
        other => panic!("expected the bonded pair free, got {other:?}"),
    }
}

#[test]
fn a_contact_whose_faces_do_not_touch_is_refused() {
    let mesh = join(vec![
        block([0.0, 0.0, 0.0], [10.0, 10.0, 10.0], [1, 1, 1]),
        block([11.0, 0.0, 0.0], [10.0, 10.0, 10.0], [1, 1, 1]),
    ]);
    let mut setup = problem(mesh, &["A", "B"]);
    setup.supports = vec![
        support("Wall", &[0], SupportKind::Fixed),
        support("Other", &[7], SupportKind::Fixed),
    ];
    setup.contacts = vec![bonded("Gap", &[1], &[6])];
    match precheck(&setup) {
        Err(FeaError::Setup(text)) => {
            assert_eq!(
                text,
                "the faces of contact Gap do not touch within its tolerance"
            );
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    setup.contacts = vec![bonded("Nothing", &[1], &[99])];
    match precheck(&setup) {
        Err(FeaError::Setup(text)) => {
            assert_eq!(text, "contact Nothing: a side selects nothing in the mesh");
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn tie_points_give_the_gap_and_the_masters_normal() {
    // B is finer, so it is the slave side; it stands 0.05 off A.
    let mesh = join(vec![
        block([0.0, 0.0, 0.0], [10.0, 10.0, 10.0], [2, 2, 2]),
        block([10.05, 0.0, 0.0], [10.0, 10.0, 10.0], [3, 3, 3]),
    ]);
    let (slave, points) = tie_points(&mesh, &bonded("Joint", &[1], &[6])).expect("pairs");
    assert_eq!(slave, 1);
    // Every node of B's face: 7 × 7.
    assert_eq!(points.len(), 49);
    for point in points {
        assert!((point.gap - 0.05).abs() < 1e-9, "gap {}", point.gap);
        assert!((point.normal[0] - 1.0).abs() < 1e-9);
        let sum: f64 = point.weights.iter().sum();
        assert!((sum - 1.0).abs() < 1e-12);
    }
}

/// A block bonded on a more finely meshed plate, its outline between the
/// plate's mesh lines: the finer side's triangles along it are covered in
/// part (mitcad#sim-mend-joints).
fn block_on_a_plate(length: f64, cells: usize, at: [f64; 2]) -> StaticProblem {
    let mesh = join(vec![
        block([0.0, 0.0, 0.0], [length, 20.0, 4.0], [cells, 8, 1]),
        block([at[0], at[1], 4.0], [10.0, 10.0, 6.0], [2, 2, 1]),
    ]);
    let mut setup = problem(mesh, &["Plate", "Block"]);
    setup.contacts = vec![bonded("Joint", &[5], &[10])];
    setup
}

/// Warmed evenly and free to grow, bonded bodies of one material keep
/// their shape: the displacement is `α ΔT x` everywhere, a linear field,
/// and nothing is stressed (a bar held at both ends would carry
/// `E α ΔT` = 151 MPa). A tie that keeps translations only stresses the
/// block's edge.
#[test]
fn a_bonded_pair_covered_in_part_grows_without_stress() {
    let mut setup = block_on_a_plate(20.0, 8, [4.2, 5.7]);
    setup.supports = vec![
        support("X", &[0], SupportKind::Frictionless),
        support("Y", &[2], SupportKind::Frictionless),
        support("Z", &[4], SupportKind::Frictionless),
    ];
    let (alpha, rise) = (12e-6, 60.0);
    let warm = ThermalStrain::uniform(&setup.mesh, 20.0 + rise, 20.0, vec![alpha; 2]);
    let solution = solve_static_with_temperature(
        &setup,
        &warm,
        &settings(SolverChoice::Direct),
        &Control::none(),
    )
    .expect("solves");
    let result = &solution.cases[0];
    for (p, u) in setup.mesh.nodes.iter().zip(&result.displacement) {
        for k in 0..3 {
            assert!((u[k] - alpha * rise * p[k]).abs() < 1e-7, "{u:?} at {p:?}");
        }
    }
    let largest = result
        .stress
        .iter()
        .flatten()
        .flat_map(|s| s.0)
        .fold(0.0, |m: f64, s| m.max(s.abs()));
    assert!(largest < 0.05, "{largest} MPa");
}

/// A strip held at one end with 100 N down at the other, 60 mm away, and an
/// unloaded block bonded on it: the support carries 6000 N mm by the
/// balance of moments, wherever the block's outline runs, and the end moves
/// as with the outline on the mesh lines, where every triangle is covered
/// whole or not at all.
#[test]
fn a_bonded_contacts_edge_across_the_mesh_keeps_the_moment() {
    let ends = [[40.0, 5.0], [40.8, 5.8]].map(|at| {
        let mut setup = block_on_a_plate(60.0, 24, at);
        setup.supports = vec![support("Wall", &[0], SupportKind::Fixed)];
        setup.loads = vec![Load {
            name: "Tip".to_string(),
            kind: LoadKind::Force {
                target: Target::Faces(vec![1]),
                force: [0.0, 0.0, -100.0],
            },
        }];
        let solution = solve_static(&setup, &settings(SolverChoice::Direct), &Control::none())
            .expect("solves");
        let result = &solution.cases[0];
        let moment = result.reactions[0].moment[1];
        assert!(
            (moment.abs() - 6000.0).abs() < 0.01,
            "block at {at:?}: the wall carries {moment} N mm"
        );
        let end = nodes_at_x(&setup.mesh, 60.0);
        end.iter()
            .map(|&node| result.displacement[node][2])
            .sum::<f64>()
            / end.len() as f64
    });
    assert!(
        ((ends[1] - ends[0]) / ends[0]).abs() < 0.02,
        "the end moves {ends:?} mm"
    );
}
