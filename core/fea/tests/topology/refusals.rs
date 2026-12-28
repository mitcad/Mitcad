// SPDX-License-Identifier: MIT
//! What a topology optimisation refuses, in words, and its results in the
//! results file (version 9).

use mitcad_fea::store::{StoredResults, decode, encode};
use mitcad_fea::topology::lightest::{Buckling, Found, Lightest, LightestEnd, Round, Wanted};
use mitcad_fea::topology::{Verification, optimise, voxel_model};
use mitcad_fea::{
    BodySetup, Contact, ContactKind, Control, FeaError, Load, LoadKind, Method, StaticSolution,
    SupportKind, TopologySettings, TopologyStatus, UpdateMethod,
};

use crate::common::{EDGE_Z_RIGHT_BOTTOM, GLOBAL, box_problem, edge_force, on_faces};

fn cantilever() -> mitcad_fea::StaticProblem {
    let mut problem = box_problem([12.0, 4.0, 2.0], [6, 2, 1]);
    problem.supports = vec![on_faces("Wall", &[0], SupportKind::Fixed)];
    problem.loads = vec![edge_force("Load", &[EDGE_Z_RIGHT_BOTTOM], [0.0, -1.0, 0.0])];
    problem
}

fn settings() -> TopologySettings {
    TopologySettings {
        volume_fraction: 0.4,
        voxel_size: Some(1.0),
        max_iterations: 3,
        ..TopologySettings::default()
    }
}

fn refusal(problem: &mitcad_fea::StaticProblem, settings: &TopologySettings) -> String {
    optimise(problem, settings, &[], &Control::none(), None)
        .expect_err("refused")
        .to_string()
}

#[test]
fn gravity_and_moving_supports_are_refused() {
    let mut problem = cantilever();
    problem.loads.push(Load {
        name: "Weight".to_string(),
        kind: LoadKind::Gravity {
            acceleration: [0.0, -9806.65, 0.0],
        },
    });
    assert!(refusal(&problem, &settings()).contains("gravity is not taken"));
    // The same for a body that turns (mitcad#6074).
    let mut problem = cantilever();
    problem.loads.push(Load {
        name: "Spin".to_string(),
        kind: LoadKind::Rotation {
            axis: mitcad_fea::Axis {
                origin: [0.0; 3],
                direction: [0.0, 0.0, 1.0],
            },
            speed: 100.0,
        },
    });
    assert!(refusal(&problem, &settings()).contains("rotation and loads along blades"));
    let mut problem = cantilever();
    problem.supports = vec![on_faces(
        "Pushed",
        &[0],
        SupportKind::Displacement {
            axes: GLOBAL,
            values: [Some(0.1), Some(0.0), Some(0.0)],
        },
    )];
    assert!(refusal(&problem, &settings()).contains("its displacements must be 0"));
}

/// The cantilever and a box of its size `gap` above it, held by a wall of
/// its own, of the material `material`.
fn two_boxes(gap: f64, material: usize) -> mitcad_fea::StaticProblem {
    let mut problem = cantilever();
    let other = crate::support::block([12.0, 4.0, 2.0], [6, 2, 1]);
    let offset = problem.mesh.nodes.len();
    let elements = problem.mesh.elements.len();
    problem
        .mesh
        .nodes
        .extend(other.nodes.iter().map(|p| [p[0], p[1], p[2] + 2.0 + gap]));
    problem
        .mesh
        .elements
        .extend(other.elements.iter().map(|e| mitcad_fea::Tet10 {
            nodes: e.nodes.map(|n| n + offset),
            body: 1,
        }));
    problem
        .mesh
        .faces
        .extend(other.faces.iter().map(|f| mitcad_fea::BoundaryFace {
            element: f.element + elements,
            local: f.local,
            face: f.face + 100,
        }));
    problem.bodies.push(BodySetup {
        name: "Other".to_string(),
        material,
    });
    problem
        .supports
        .push(on_faces("Wall 2", &[100], SupportKind::Fixed));
    problem
}

/// Two plates 0.2 mm apart, each held by its own wall, in voxels of 0.7 mm
/// (six across both and the gap: no voxel's middle lies in it): as one
/// piece they would bend (4.2 / 2)³, some nine times, less than the loaded
/// one alone. Refused, as the same plates touching without a bonded
/// contact; with a gap of a voxel, or a bonded contact, they are not.
#[test]
fn bodies_that_only_the_voxels_join_are_refused() {
    let fine = TopologySettings {
        voxel_size: Some(0.7),
        ..settings()
    };
    let refused = |problem: &mitcad_fea::StaticProblem| {
        voxel_model(problem, &fine, &[])
            .err()
            .map(|e| e.to_string())
    };
    let why = refused(&two_boxes(0.2, 0)).expect("refused");
    assert!(
        why.starts_with("Space and Other have no bonded contact, but voxels of 0.7 mm would"),
        "{why}"
    );
    assert!(refused(&two_boxes(0.0, 0)).is_some());
    assert_eq!(refused(&two_boxes(0.75, 0)), None);
    let mut bonded = two_boxes(0.2, 0);
    bonded.contacts = vec![Contact {
        name: "Glued".to_string(),
        kind: ContactKind::Bonded,
        sides: [vec![5], vec![104]],
        tolerance: 0.3,
        conductance: None,
    }];
    assert_eq!(refused(&bonded), None);
}

#[test]
fn a_topology_result_is_kept_in_the_results_file() {
    let mut result =
        optimise(&cantilever(), &settings(), &[], &Control::none(), None).expect("optimises");
    assert_eq!(result.status, TopologyStatus::IterationLimit);
    assert_eq!(result.history.len(), 3);
    result.verification = Some(Verification {
        compliance: Ok(41.5),
        voxel_compliance: 40.0,
        volume: 33.0,
    });
    assert!((result.verification.as_ref().unwrap().difference().unwrap() - 0.0375).abs() < 1e-12);
    let mut stored = StoredResults {
        key: "topology".to_string(),
        mesh: cantilever().mesh,
        bodies: vec!["Space".to_string()],
        mesh_info: String::new(),
        solution: StaticSolution {
            cases: Vec::new(),
            method: Method::Iterative,
            dofs: 0,
            memory: 0,
            // The solving device round trips (mitcad#3882), and the GPU
            // that was too small (mitcad#7295).
            device: "CPU".to_owned(),
            gpu_full: Some("Some GPU (Vulkan)".to_owned()),
        },
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: None,
        topology: Some(result.clone()),
        printed: None,
        vibration: None,
        impact: None,
    };
    assert_eq!(decode(&encode(&stored)).expect("reads"), stored);
    // A shape that could not be analysed keeps why.
    result.verification = Some(Verification {
        compliance: Err("the shape cannot be meshed".to_string()),
        voxel_compliance: 40.0,
        volume: 0.0,
    });
    stored.topology = Some(result.clone());
    let bytes = encode(&stored);
    assert_eq!(decode(&bytes).expect("reads"), stored);
    // A stress-limited optimisation keeps its method, its limit and each
    // iteration's largest stress (mitcad#4810).
    let mut limited = result;
    limited.update = UpdateMethod::Mma;
    limited.stress_limit = Some(12.5);
    limited.history[1].stress = 11.75;
    let mut kept = stored.clone();
    kept.topology = Some(limited);
    assert_eq!(decode(&encode(&kept)).expect("reads"), kept);
    // The search for the lightest shape (mitcad#6645): its rounds, one of
    // them without a body, and the load cases' buckling.
    let mut searched = kept.clone();
    if let Some(topology) = searched.topology.as_mut() {
        let round = |found| Round {
            iterations: 7,
            settled: false,
            share: 0.25,
            found,
        };
        topology.lightest = Some(Lightest {
            wanted: Wanted {
                safety_factor: 2.0,
                max_displacement: Some(0.5),
            },
            rounds: vec![
                round(Err("the shape is empty".to_string())),
                round(Ok(Found {
                    amount: 24.0,
                    factor: 2.05,
                    layer_factor: None,
                    kept_factor: Some(1.5),
                    displacement: 0.4,
                })),
            ],
            chosen: Some(1),
            end: LightestEnd::Found,
            buckling: vec![
                Buckling {
                    load_case: "Push".to_string(),
                    multiplier: Some(1.25),
                    place: Some([1.0, 2.0, 3.0]),
                    why: None,
                },
                Buckling {
                    load_case: "Pull".to_string(),
                    multiplier: None,
                    place: None,
                    why: Some("stopped before it was worked out".to_string()),
                },
            ],
        });
    }
    assert_eq!(decode(&encode(&searched)).expect("reads"), searched);
    // Cut short, it is refused in words.
    match decode(&bytes[..bytes.len() - 5]) {
        Err(FeaError::Damaged(_)) => {}
        other => panic!("read a cut file: {other:?}"),
    }
}
