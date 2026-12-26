// SPDX-License-Identifier: MIT
//! What a topology optimisation refuses, in words, and its results in the
//! results file (version 9).

use mitcad_fea::store::{StoredResults, decode, encode};
use mitcad_fea::topology::{Verification, optimise};
use mitcad_fea::{
    BodySetup, Control, FeaError, Load, LoadKind, Material, Method, StaticSolution, SupportKind,
    TopologySettings, TopologyStatus, UpdateMethod,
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

#[test]
fn preserved_regions_over_the_target_and_a_stray_plane_are_refused() {
    let problem = cantilever();
    let whole = TopologySettings {
        preserve_bodies: vec![0],
        ..settings()
    };
    assert!(refusal(&problem, &whole).contains("leave nothing of the design space"));
    let thick = TopologySettings {
        // Everything within 5 mm of the wall and the load is kept.
        preserve_offset: Some(5.0),
        volume_fraction: 0.2,
        ..settings()
    };
    assert!(refusal(&problem, &thick).contains("more than the target"));
    let stray = TopologySettings {
        symmetry: vec![(1, 40.0)],
        ..settings()
    };
    assert!(refusal(&problem, &stray).contains("does not cut the design space"));
}

#[test]
fn bodies_of_two_materials_are_refused() {
    let mut problem = cantilever();
    // A second box beside the first, of another material.
    let other = crate::support::block([12.0, 4.0, 2.0], [6, 2, 1]);
    let offset = problem.mesh.nodes.len();
    let elements = problem.mesh.elements.len();
    problem
        .mesh
        .nodes
        .extend(other.nodes.iter().map(|p| [p[0], p[1], p[2] + 3.0]));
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
        material: 1,
    });
    problem.materials.push(Material {
        name: "Stiffer".to_string(),
        youngs_modulus: Some(2.0),
        ..problem.materials[0].clone()
    });
    problem
        .supports
        .push(on_faces("Wall 2", &[100], SupportKind::Fixed));
    assert!(refusal(&problem, &settings()).contains("must share one material"));
}

#[test]
fn a_safety_factor_without_a_yield_strength_is_refused() {
    let settings = TopologySettings {
        min_safety_factor: Some(2.0),
        ..settings()
    };
    assert_eq!(
        refusal(&cantilever(), &settings),
        "a minimum safety factor needs the material's yield strength"
    );
    let mut problem = cantilever();
    problem.materials[0].yield_strength = Some(250.0);
    let result = optimise(&problem, &settings, &[], &Control::none(), None).expect("optimises");
    assert_eq!(result.update, UpdateMethod::Mma);
    assert_eq!(result.stress_limit, Some(125.0));
    assert!(result.history.iter().all(|step| step.stress > 0.0));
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
            // The solving device round trips (mitcad#3882).
            device: "Some GPU (Vulkan)".to_owned(),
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
    // Cut short, it is refused in words.
    match decode(&bytes[..bytes.len() - 5]) {
        Err(FeaError::Damaged(_)) => {}
        other => panic!("read a cut file: {other:?}"),
    }
}

/// An elastic support and a mass at a point (mitcad#6151) are refused, by
/// their names.
#[test]
fn elastic_supports_and_point_masses_are_refused() {
    let mut problem = cantilever();
    problem.supports.push(on_faces(
        "Rubber",
        &[4],
        SupportKind::Elastic {
            stiffness: 1.0,
            per_area: false,
            every_direction: false,
        },
    ));
    let text = refusal(&problem, &settings());
    assert!(
        text.contains("Rubber: an elastic support is not taken"),
        "{text}"
    );
    let mut problem = cantilever();
    problem.loads.push(Load {
        name: "Motor".to_string(),
        kind: LoadKind::PointMass {
            faces: vec![1],
            point: [12.0, 2.0, 1.0],
            mass: 1.0,
            inertia: [[0.0; 3]; 3],
        },
    });
    let text = refusal(&problem, &settings());
    assert!(text.contains("Motor: a point mass is not taken"), "{text}");
}
