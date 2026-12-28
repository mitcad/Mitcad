// SPDX-License-Identifier: MIT
//! The target Lightest in a study (mitcad#6645), without a kernel: its file
//! form and what it refuses, what a checked body's analysis is taken to have
//! found, a pressed column's buckling against Euler's and the warning of it,
//! and a small search as a study solves it. The searches against closed
//! solutions are `core/model-tests/lightest`.

use std::f64::consts::PI;
use std::sync::Mutex;

use serde_json::{Value, json};

use mitcad_fea::topology::voxel_model;
use mitcad_fea::{Control, TopologySettings};
use mitcad_tetmesh::MeshControl;

use super::lightest::{TargetName, buckling_of, found_of, largest, loaded_displacements};
use super::problem::{join_bodies, solver_settings, static_problem};
use super::tests::{block, body_input};
use super::topology::{Checked, LightestStep, TopologyInputs, solve_topology};
use super::*;

/// A block held at its left face with `force` on its right one.
fn study(topology: Value, force: [f64; 3]) -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Arm",
        "kind": "topology",
        "bodies": [{"body": "F1.b0"}],
        "supports": [{"name": "Wall", "faces": ["F1:left"], "type": "fixed"}],
        "loads": [{"name": "Tip", "faces": ["F1:right"], "type": "force", "force": force}],
        "topology": topology,
    }))
    .unwrap()
}

/// The study's block, `n` cells of steel, analysed as a checked shape is.
fn checked(study: &SimulationStudy, size: [f64; 3], n: [usize; 3]) -> Checked {
    let mut body = body_input("Arm", size);
    body.mesh.mesh = block(size, n);
    let problem = static_problem(study, join_bodies(vec![body]).unwrap()).unwrap();
    let solution =
        mitcad_fea::solve_static(&problem, &solver_settings(study), &Control::none()).unwrap();
    Checked {
        problem,
        solution,
        info: Default::default(),
        compliance: 0.0,
        displacement: 0.25,
        moved: vec![[0.0, -0.25, 0.0]],
    }
}

#[test]
fn the_file_form_reads_and_writes_back() {
    let force = [0.0, -100.0, 0.0];
    let settings = json!({"target": "lightest", "max_displacement": 0.5});
    let named = study(settings.clone(), force);
    named.check().unwrap();
    assert_eq!(named.topology.target, Some(TargetName::Lightest));
    let wanted = named.topology.wanted().expect("a target");
    // Two when none is given.
    assert_eq!(wanted.safety_factor, 2.0);
    assert_eq!(wanted.max_displacement, Some(0.5));
    assert_eq!(serde_json::to_value(&named).unwrap()["topology"], settings);
    // A study of before means what it meant: its volume or its mass, a
    // safety factor beside it or none.
    for old in [
        json!({"volume_fraction": 0.4}),
        json!({"mass": 0.2, "min_safety_factor": 3.0}),
    ] {
        let study = study(old.clone(), force);
        study.check().unwrap();
        assert_eq!(study.topology.wanted(), None);
        assert_eq!(serde_json::to_value(&study).unwrap()["topology"], old);
    }
}

#[test]
fn clashing_settings_are_refused_in_words() {
    let refused = |settings: Value| {
        study(settings, [0.0, -100.0, 0.0])
            .check()
            .expect_err("refused")
    };
    let leave_out = "Arm: the target Lightest finds the volume itself: leave out the volume and the mass to keep";
    assert_eq!(
        refused(json!({"target": "lightest", "volume_fraction": 0.4})),
        leave_out
    );
    assert_eq!(
        refused(json!({"target": "lightest", "mass": 0.2})),
        leave_out
    );
    assert!(
        refused(json!({"target": "lightest", "verify": false}))
            .starts_with("Arm: the target Lightest always checks the shape")
    );
    assert_eq!(
        refused(json!({"max_displacement": 0.5})),
        "Arm: a largest displacement belongs to the target Lightest"
    );
    assert_eq!(
        refused(json!({"target": "lightest", "max_displacement": 0.0})),
        "Arm: the largest displacement must be positive"
    );
    assert_eq!(
        refused(json!({"target": "lightest", "min_safety_factor": -1.0})),
        "Arm: the safety factor must be positive"
    );
    // A shape keeps no edges to be loaded on.
    let mut on_edge = study(json!({"target": "lightest"}), [0.0, -100.0, 0.0]);
    on_edge.loads[0].at.edges = vec!["E{F1:right|F1:top}".parse().unwrap()];
    let said = topology::problems(&on_edge);
    assert!(
        said.iter()
            .any(|p| p.starts_with("load Tip: the target Lightest checks the shape as a body")),
        "{said:?}"
    );
}

/// A cantilever's lowest factor is at its wall, which is kept: the factor
/// that decides is the one beside it, by beam theory `6 F (L − 2) / (b h²)`.
#[test]
fn the_factor_is_judged_outside_the_kept_regions() {
    let study = study(json!({"target": "lightest"}), [0.0, -100.0, 0.0]);
    let checked = checked(&study, [16.0, 4.0, 4.0], [16, 4, 4]);
    let settings = TopologySettings {
        voxel_size: Some(1.0),
        ..TopologySettings::default()
    };
    let model = voxel_model(&checked.problem, &settings, &[]).unwrap();
    let (found, factors) = found_of(&checked, &model, 256.0);
    assert_eq!((found.amount, found.displacement), (256.0, 0.25));
    assert_eq!(found.layer_factor, None);
    // The kept layer at the wall and one beside it: 2 mm.
    let by_beam = 250.0 / (6.0 * 100.0 * 14.0 / 64.0);
    assert!(
        (found.factor / by_beam - 1.0).abs() < 0.08,
        "{found:?}, {by_beam} by beam theory"
    );
    let kept = found.kept_factor.expect("kept regions");
    assert!(kept < found.factor, "{found:?}");
    // Every node's own, the lowest of all at the wall.
    assert_eq!(factors.len(), checked.problem.mesh.nodes.len());
    assert_eq!(factors.iter().copied().fold(f64::INFINITY, f64::min), kept);
}

/// Per load case the farthest of its loaded nodes, not of all nodes.
#[test]
fn each_load_cases_farthest_loaded_node_is_told() {
    let study = study(json!({"target": "lightest"}), [0.0, -100.0, 0.0]);
    let results = checked(&study, [16.0, 4.0, 4.0], [16, 4, 4]).solution.cases;
    let moved = &results[0].displacement;
    let size = |node: usize| moved[node].iter().map(|u| u * u).sum::<f64>().sqrt();
    let farthest = (0..moved.len())
        .max_by(|a, b| size(*a).total_cmp(&size(*b)))
        .unwrap();
    let other = (0..moved.len())
        .find(|node| size(*node) > 0.0 && size(*node) < 0.5 * size(farthest))
        .unwrap();
    let on = |nodes: &[usize]| {
        let mut forces = vec![[0.0; 3]; moved.len()];
        for node in nodes {
            forces[*node] = [0.0, -1.0, 0.0];
        }
        forces
    };
    let forces = [on(&[other]), on(&[other, farthest])];
    let results = [results[0].clone(), results[0].clone(), results[0].clone()];
    // The second load not in the first case, and in the last one by nothing.
    let cases = [
        vec![(0, 1.0)],
        vec![(0, 1.0), (1, 1.0)],
        vec![(0, 0.0), (1, 0.0)],
    ];
    let told = loaded_displacements(&forces, &cases, &results);
    assert_eq!(told, [moved[other], moved[farthest], [0.0; 3]]);
    assert!((largest(&told) - size(farthest)).abs() < 1e-12);
}

/// A column clamped at its foot buckles at Euler's `π² E I / (4 L²)`; the
/// warning is said below the wanted factor and not above it.
#[test]
fn a_pressed_columns_multiplier_is_eulers() {
    let (length, width, depth) = (120.0, 6.0, 4.0);
    let euler = PI * PI * 210_000.0 * width * f64::powi(depth, 3) / 12.0 / (4.0 * length * length);
    let of = |force: f64| {
        let study = study(json!({"target": "lightest"}), [force, 0.0, 0.0]);
        let checked = checked(&study, [length, width, depth], [30, 2, 2]);
        let mut cases = buckling_of(&checked, &solver_settings(&study), &Control::none());
        assert_eq!(cases.len(), 1);
        cases.remove(0)
    };
    let pressed = of(-0.5 * euler);
    let multiplier = pressed.multiplier.expect("a pressed mode");
    assert!(
        (multiplier / 2.0 - 1.0).abs() < 0.05,
        "{multiplier} of Euler's 2"
    );
    // Its free end moves the most.
    let place = pressed.place.expect("where");
    assert!((place[0] - length).abs() < 1e-6, "{place:?}");
    let said = pressed.message(1.1 * multiplier).expect("a warning");
    assert!(
        said.starts_with("a thin member can buckle in ") && said.contains("Smallest Member"),
        "{said}"
    );
    assert_eq!(pressed.message(0.9 * multiplier), None);
    // Pulled it does not buckle.
    let pulled = of(0.5 * euler);
    assert_eq!(pulled.multiplier, None);
    assert_eq!(pulled.message(100.0), None);
}

/// A search as a study solves it, short: what is stored is the body of the
/// round chosen, and the progress names the rounds.
#[test]
fn the_results_are_the_chosen_rounds_body() {
    let study = study(
        json!({"target": "lightest", "voxel_size": 2.0, "max_iterations": 2}),
        [0.0, -100.0, 0.0],
    );
    study.check().unwrap();
    let live = Mutex::new(None);
    let results = solve_topology(
        &study,
        "key".to_owned(),
        vec![body_input("Arm", [16.0, 8.0, 4.0])],
        String::new(),
        &TopologyInputs::default(),
        &Control::none(),
        &MeshControl::new(),
        &live,
    )
    .expect("searches");
    let topology = results.topology.as_ref().unwrap();
    let search = topology.lightest.as_ref().expect("a search");
    assert!((1..=5).contains(&search.rounds.len()), "{search:?}");
    let found = search.found().expect("a body");
    let check = topology.verification.as_ref().expect("a check");
    assert!((check.volume - found.amount).abs() < 1e-9 * found.amount);
    assert_eq!(results.solution.cases.len(), 1);
    assert_eq!(search.buckling.len(), 1);
    let live = live.lock().unwrap().clone().expect("a live design");
    let at = live.lightest.expect("the search's progress");
    assert_eq!(at.step, LightestStep::Buckling);
    assert_eq!(at.round, search.rounds.len());
    assert!(at.found.is_some());
    // Every body it analysed, the result's among them.
    assert!(live.bodies.len() >= search.rounds.len());
    assert!(live.bodies.iter().any(|body| body.found == Ok(*found)));
}

/// What the voxels change is told of the shape chosen as with the other
/// targets (mitcad#6634): a wall of 5 mm is 6 mm on voxels of 2 mm, and an
/// overhang of 36° is held at 45°.
#[test]
fn the_chosen_shapes_results_say_what_the_voxels_change() {
    let study = study(
        json!({
            "target": "lightest",
            "voxel_size": 2.0,
            "max_iterations": 2,
            "overhang": {"build": "z", "angle": 36.0},
        }),
        [0.0, -100.0, 0.0],
    );
    study.check().unwrap();
    let results = solve_topology(
        &study,
        "key".to_owned(),
        vec![body_input("Arm", [16.0, 8.0, 5.0])],
        String::new(),
        &TopologyInputs::default(),
        &Control::none(),
        &MeshControl::new(),
        &Mutex::new(None),
    )
    .expect("searches");
    // The body of the round chosen, not the design space.
    assert_eq!(results.bodies, ["Arm shape"]);
    let info: Value = serde_json::from_str(&results.mesh_info).unwrap();
    let space = &info["design_space"];
    assert!((space["volume"].as_f64().unwrap() - 640.0).abs() < 1e-6);
    assert!((space["voxel_volume"].as_f64().unwrap() - 768.0).abs() < 1e-6);
    assert!((space["wall"]["thickness"].as_f64().unwrap() - 5.0).abs() < 1e-9);
    assert_eq!(space["wall"]["on_voxels"], 6.0);
    assert_eq!(space["filled_faces"], 0);
    assert_eq!(info["overhang"]["asked"], 36.0);
    assert!((info["overhang"]["held"].as_f64().unwrap() - 45.0).abs() < 1e-3);
}
