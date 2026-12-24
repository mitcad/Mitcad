// SPDX-License-Identifier: MIT
//! Topology studies without a kernel (mitcad#3281): the file form of their
//! settings, the checks in words, a cantilever of a plain-data mesh
//! optimised and its shape checked by a static analysis, a stop that keeps
//! the design analysed last, the solve job's progress, and the results key
//! following the obstacles.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::json;

use super::tests::body_input;
use super::topology::{
    AxisName, DirectionName, DirectionSpec, TopologyInputs, one_density, solve_topology,
    topology_key,
};
use super::*;
use mitcad_fea::Control;
use mitcad_tetmesh::MeshControl;

/// A cantilever 24 × 8 × 4 mm held at its left face, loaded down at its
/// right face, keeping 40 % of its volume, in its file form.
fn study_json() -> serde_json::Value {
    json!({
        "name": "Arm",
        "kind": "topology",
        "bodies": [{"body": "F1.b0"}],
        "supports": [{"name": "Wall", "faces": ["F1:left"], "type": "fixed"}],
        "loads": [{"name": "Tip", "faces": ["F1:right"], "type": "force", "force": [0.0, -100.0, 0.0]}],
        "topology": {
            "volume_fraction": 0.4,
            "voxel_size": 1.0,
            "symmetry": [{"axis": "z", "at": 2.0}],
            "milling": "-y",
            "overhang": {"build": "z", "angle": 50.0},
            "max_iterations": 150
        }
    })
}

fn study() -> SimulationStudy {
    serde_json::from_value(study_json()).unwrap()
}

#[test]
fn the_file_form_reads_and_writes_back() {
    let study = study();
    assert_eq!(study.kind, StudyKind::Topology);
    let topology = &study.topology;
    assert_eq!(topology.volume_fraction, 0.4);
    assert_eq!(topology.symmetry[0].axis, AxisName::Z);
    assert_eq!(
        topology.milling,
        Some(DirectionSpec::Named(DirectionName::MinusY))
    );
    assert_eq!(topology.overhang.unwrap().angle, 50.0);
    assert_eq!(topology.threshold, topology::DEFAULT_THRESHOLD);
    assert!(topology.verify);
    study.check().unwrap();
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(written["topology"], study_json()["topology"]);
    let again: SimulationStudy = serde_json::from_value(written).unwrap();
    assert_eq!(again, study);
    // The defaults are left out.
    let plain = SimulationStudy::new("Plain", study.bodies.clone());
    assert!(
        serde_json::to_value(&plain)
            .unwrap()
            .get("topology")
            .is_none()
    );
    // An unknown direction is refused.
    let mut wrong = study_json();
    wrong["topology"]["milling"] = json!("up");
    assert!(serde_json::from_value::<SimulationStudy>(wrong).is_err());
}

#[test]
fn checks_refuse_in_words() {
    let refused = |change: &dyn Fn(&mut SimulationStudy)| {
        let mut study = study();
        change(&mut study);
        study.check().unwrap_err()
    };
    assert_eq!(
        refused(&|s| s.topology.volume_fraction = 1.0),
        "Arm: the volume fraction must be between 0 and 1"
    );
    assert_eq!(
        refused(&|s| s.topology.symmetry.push(s.topology.symmetry[0])),
        "Arm: two symmetry planes across the same axis"
    );
    assert_eq!(
        refused(&|s| s.topology.overhang.as_mut().unwrap().angle = 90.0),
        "Arm: the overhang angle must be between 0° and 90°"
    );
    assert_eq!(
        refused(&|s| s.topology.threshold = 0.0),
        "Arm: the shape's threshold must be between 0 and 1"
    );
    let placed = |uid: &str| StudyBody {
        body: uid.parse().unwrap(),
        occurrence: Default::default(),
    };
    assert_eq!(
        refused(&|s| s.topology.obstacles = vec![placed("F1.b0")]),
        "Arm: obstacle F1.b0 is one of the study's bodies: keep it out of the study"
    );
    assert_eq!(
        refused(&|s| s.topology.keep_bodies = vec![placed("F2.b0")]),
        "Arm: kept body F2.b0 is not one of the study's bodies"
    );
    // Directions (mitcad#4810).
    assert_eq!(
        refused(&|s| s.topology.milling = Some(DirectionSpec::Vector([0.0; 3]))),
        "Arm: the milling direction must not be zero"
    );
    assert_eq!(
        refused(&|s| {
            s.topology.milling = None;
            s.topology.two_sided_milling = true;
        }),
        "Arm: two-sided milling needs a milling direction"
    );
    // What keeps it from being solved.
    let mut weighed = study();
    weighed.loads.push(StudyLoad {
        name: "Weight".to_owned(),
        at: Entities::default(),
        kind: LoadSpec::Gravity {
            acceleration: [0.0, 0.0, -STANDARD_GRAVITY],
        },
        frame: None,
        direction: None,
        axis_reference: None,
        area: None,
    });
    weighed.supports.clear();
    assert_eq!(
        topology::problems(&weighed),
        vec![
            "the study has no supports".to_owned(),
            "load Weight: a topology study takes no gravity, as its weight changes with its shape"
                .to_owned(),
        ]
    );
    assert!(topology::problems(&study()).is_empty());
}

/// The cantilever without its manufacturing constraints.
fn plain_cantilever() -> SimulationStudy {
    let mut study = study();
    study.topology.milling = None;
    study.topology.overhang = None;
    study.topology.symmetry.clear();
    study
}

#[test]
fn a_cantilever_is_optimised_and_its_shape_checked() {
    // Voxels of 0.5 mm: members several voxels thick, as the check needs.
    // A 16 mm arm: the check's tet10 mesh of the 24 mm one's shape needs
    // just over the solver's default 1 GiB (364 359 unknowns, 1051 MiB).
    const ARM: [f64; 3] = [16.0, 8.0, 4.0];
    let mut study = plain_cantilever();
    study.topology.voxel_size = Some(0.5);
    let live = std::sync::Mutex::new(None);
    let results = solve_topology(
        &study,
        "key".to_owned(),
        vec![body_input("Arm", ARM)],
        String::new(),
        &TopologyInputs::default(),
        &Control::none(),
        &MeshControl::new(),
        &live,
    )
    .expect("optimises");
    let topology = results.topology.as_ref().expect("the topology section");
    assert_ne!(topology.status, mitcad_fea::TopologyStatus::Stopped);
    assert!((topology.volume_fraction() - 0.4).abs() < 0.005);
    // The live design saw every iteration.
    let seen = live.lock().unwrap().clone().expect("a live design");
    assert_eq!(seen.history.len(), topology.history.len());
    // The shape analysed again as a body, on its own mesh.
    let check = topology.verification.as_ref().expect("a check");
    let compliance = check.compliance.clone().expect("the shape solves");
    assert!(compliance > 0.0);
    let box_volume = ARM[0] * ARM[1] * ARM[2];
    assert!(check.volume > 0.3 * box_volume && check.volume < 0.55 * box_volume);
    // The body is compared with the same design cut at the threshold on
    // its voxels, not with the grey design, which still carries load in
    // its grey voxels.
    let threshold = study.topology.threshold;
    let grey = topology
        .density
        .iter()
        .filter(|d| **d > 0.1 && **d < 0.9)
        .count();
    let above = topology.density.iter().filter(|d| **d > threshold).count();
    let on_path = topology
        .load_path(threshold)
        .iter()
        .filter(|d| **d > threshold)
        .count();
    eprintln!(
        "topology check: {:?} after {} iterations, penalty {}; grey design {:.6e}, cut design on voxels {:.6e}, body {compliance:.6e}; {} voxels, {grey} grey (0.1–0.9), {above} above the threshold, {on_path} of them on the load path; volume fraction {:.4}",
        topology.status,
        topology.history.len(),
        topology.penalty,
        topology.compliance(),
        check.voxel_compliance,
        topology.density.len(),
        topology.volume_fraction()
    );
    // The cut design parts from the grey one only in its grey voxels, and
    // either way: those above the threshold become solid (stiffer), those
    // below it void (softer); which wins depends on the design (the 16 mm
    // arm's cut design came out stiffer than its grey one). On a design
    // that ends almost black and white the two lie close together.
    let relative = check.voxel_compliance / topology.compliance() - 1.0;
    assert!(
        relative.abs() < 0.15,
        "cut design on voxels {:e}, grey design {:e} ({relative:+.4})",
        check.voxel_compliance,
        topology.compliance()
    );
    let difference = check.difference().unwrap();
    eprintln!(
        "topology check: {:?} after {} iterations; grey design {:.6e}, cut design on voxels {:.6e}, body {compliance:.6e}, difference {difference:.4}, body volume {:.2} mm³, {} elements",
        topology.status,
        topology.history.len(),
        topology.compliance(),
        check.voxel_compliance,
        check.volume,
        results.mesh.elements.len()
    );
    // Where the body parts from the cut design: the voxels inside the
    // body solved as the cut design is.
    let model = mitcad_fea::topology::voxel_model(
        &problem::static_problem(
            &study,
            problem::join_bodies(vec![body_input("Arm", ARM)]).unwrap(),
        )
        .unwrap(),
        &mitcad_fea::TopologySettings {
            volume_fraction: 0.4,
            voxel_size: Some(0.5),
            ..mitcad_fea::TopologySettings::default()
        },
        &[],
    )
    .expect("the voxel model");
    assert_eq!(model.plan.grid, topology.grid);
    let shape = topology::shape_of(topology, study.topology.threshold, study.topology.smoothing);
    let triangles: Vec<[[f64; 3]; 3]> = shape
        .triangles
        .iter()
        .map(|t| t.map(|i| shape.points[i as usize]))
        .collect();
    let inside = mitcad_fea::topology::grid::inside(&topology.grid, &triangles);
    let cut: Vec<bool> = topology
        .load_path(study.topology.threshold)
        .iter()
        .map(|d| *d > study.topology.threshold)
        .collect();
    let body_voxels: Vec<f64> = inside.iter().map(|i| f64::from(u8::from(*i))).collect();
    let body_on_voxels = mitcad_fea::topology::compliance_of(
        &model,
        &body_voxels,
        mitcad_fea::TopologySettings::default().solver_tolerance,
        &Control::none(),
    )
    .expect("the body's voxels solve");
    eprintln!(
        "topology check: {} voxels cut, {} inside the body, {} of them not cut, {} cut outside it; the body's voxels {body_on_voxels:.6e}",
        cut.iter().filter(|c| **c).count(),
        inside.iter().filter(|i| **i).count(),
        inside.iter().zip(&cut).filter(|(i, c)| **i && !**c).count(),
        inside.iter().zip(&cut).filter(|(i, c)| !**i && **c).count(),
    );
    // The voxels against the smoothed body's tet10 elements.
    assert!(difference.abs() < 0.3, "difference {difference}");
    assert_eq!(results.solution.cases.len(), 1);
    assert!(!results.mesh.elements.is_empty());
    assert_eq!(results.bodies, vec!["Arm shape".to_owned()]);
    // Without the check, the results are the optimisation's only.
    let mut unchecked = study.clone();
    unchecked.topology.verify = false;
    unchecked.topology.max_iterations = Some(5);
    let results = solve_topology(
        &unchecked,
        "key".to_owned(),
        vec![body_input("Arm", ARM)],
        String::new(),
        &TopologyInputs::default(),
        &Control::none(),
        &MeshControl::new(),
        &std::sync::Mutex::new(None),
    )
    .expect("optimises");
    assert!(results.solution.cases.is_empty());
    assert!(results.topology.as_ref().unwrap().verification.is_none());
}

/// The problem of a study of one block, and its check with every voxel of
/// 1 mm full: the block with its edges rounded by the smoothing.
/// `change` may alter the problem first.
fn checked_block(
    study: &SimulationStudy,
    size: [usize; 3],
    change: &dyn Fn(&mut mitcad_fea::StaticProblem),
) -> (mitcad_fea::StaticProblem, topology::Checked) {
    use mitcad_fea::topology::{Role, VoxelGrid};
    let mut body = body_input("Block", size.map(|n| n as f64));
    body.mesh.mesh = super::tests::block(size.map(|n| n as f64), size);
    let mut problem =
        problem::static_problem(study, problem::join_bodies(vec![body]).unwrap()).unwrap();
    change(&mut problem);
    let count = size.iter().product::<usize>();
    let full = mitcad_fea::TopologyResult {
        grid: VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells: size,
        },
        roles: vec![Role::Design; count],
        density: vec![1.0; count],
        history: Vec::new(),
        status: mitcad_fea::TopologyStatus::Converged,
        update: mitcad_fea::UpdateMethod::OptimalityCriteria,
        penalty: 3.0,
        design_volume: count as f64,
        target: 1.0,
        verification: None,
        anchors: (0..count as u32).collect(),
        stress_limit: None,
    };
    let shape = topology::shape_of(&full, 0.5, topology::DEFAULT_SMOOTHING);
    let checked = topology::verify(
        &problem,
        &shape,
        &full,
        &problem::solver_settings(study),
        &Control::none(),
        &MeshControl::new(),
    )
    .expect("the block is checked");
    (problem, checked)
}

/// A support's reaction in the check's first load case.
fn reaction(checked: &topology::Checked, support: &str) -> [f64; 3] {
    checked.solution.cases[0]
        .reactions
        .iter()
        .find(|r| r.support == support)
        .expect("the support")
        .force
}

/// Half a beam: a symmetry plane holds only across itself (`u · n = 0`
/// with its one normal), so none of a load beside it passes into it and
/// the far end carries all of it. Held along the normals of the shape's
/// rounded rim it carried up to all of the load.
#[test]
fn a_symmetry_plane_of_the_checked_shape_carries_no_load_along_itself() {
    let mut json = study_json();
    json["supports"] = json!([
        {"name": "Plane", "faces": ["F1:left"], "type": "frictionless"},
        {"name": "Far", "faces": ["F1:right"], "type": "displacement", "y": 0.0, "z": 0.0}
    ]);
    json["loads"] = json!([
        {"name": "Down", "faces": ["F1:back"], "type": "force", "force": [0.0, -100.0, 0.0]}
    ]);
    let study: SimulationStudy = serde_json::from_value(json).unwrap();
    let (_, checked) = checked_block(&study, [24, 8, 4], &|_| {});
    let plane = reaction(&checked, "Plane");
    assert!(plane[1].abs() < 1e-6 && plane[2].abs() < 1e-6, "{plane:?}");
    let far = reaction(&checked, "Far");
    assert!((far[1] - 100.0).abs() < 1e-3, "{far:?}");
}

/// A pressure is its size times the area, whatever the smoothing makes of
/// the face: 2 MPa on an end of 8 × 4 mm is 64 N, which the wall holds. The
/// rounded rim took a tenth and more of it away.
#[test]
fn a_pressure_on_a_whole_face_keeps_its_force_on_the_checked_shape() {
    let mut json = study_json();
    json["loads"] =
        json!([{"name": "Push", "faces": ["F1:right"], "type": "pressure", "pressure": 2.0}]);
    let study: SimulationStudy = serde_json::from_value(json).unwrap();
    let (_, checked) = checked_block(&study, [24, 8, 4], &|_| {});
    let wall = reaction(&checked, "Wall");
    assert!((wall[0] - 64.0).abs() < 1e-3, "{wall:?}");
}

/// A pad of 8 × 8 mm in a face of 24 × 16 mm: the shape's facets over it
/// take its load, about 64 mm², not those within a voxel and a half round it
/// as well, `s² + 6 s + 2.25 π` = 119 mm² for `s` = 8 voxels; and its
/// pressure is 2 MPa · 64 mm² = 128 N.
#[test]
fn a_pad_takes_its_own_facets_of_the_checked_shape() {
    use mitcad_fea::LoadKind;
    let mut json = study_json();
    json["supports"] = json!([{"name": "Wall", "faces": ["F1:bottom"], "type": "fixed"}]);
    json["loads"] =
        json!([{"name": "Push", "faces": ["F1:top"], "type": "pressure", "pressure": 2.0}]);
    let study: SimulationStudy = serde_json::from_value(json).unwrap();
    let tag_of = |problem: &mitcad_fea::StaticProblem| match &problem.loads[0].kind {
        LoadKind::Pressure { faces, .. } => faces[0],
        other => panic!("{other:?}"),
    };
    // The top face round the pad is a face of its own, without a load.
    let (problem, checked) = checked_block(&study, [24, 16, 4], &|problem| {
        let pad = tag_of(problem);
        let mesh = &mut problem.mesh;
        for index in 0..mesh.faces.len() {
            let nodes = mesh.face_nodes(&mesh.faces[index]);
            let centre =
                |axis: usize| nodes[..3].iter().map(|&n| mesh.nodes[n][axis]).sum::<f64>() / 3.0;
            let over = (8.0..16.0).contains(&centre(0)) && (4.0..12.0).contains(&centre(1));
            if mesh.faces[index].face == pad && !over {
                mesh.faces[index].face = 1000;
            }
        }
    });
    let pad = tag_of(&problem);
    let area: f64 = checked
        .mesh
        .faces_tagged(&[pad])
        .map(|face| {
            let nodes = checked.mesh.face_nodes(face);
            let [a, b, c] = [nodes[0], nodes[1], nodes[2]].map(|n| checked.mesh.nodes[n]);
            let cross = mitcad_vec3::cross(mitcad_vec3::sub(b, a), mitcad_vec3::sub(c, a));
            0.5 * mitcad_vec3::norm(cross)
        })
        .sum();
    assert!((area / 64.0 - 1.0).abs() < 0.2, "{area} mm²");
    let wall = reaction(&checked, "Wall");
    assert!((wall[2] - 128.0).abs() < 1e-3, "{wall:?}");
}

#[test]
fn a_stop_keeps_the_design_analysed_last() {
    let study = plain_cantilever();
    let flag = AtomicBool::new(false);
    let stop = |stage: mitcad_fea::Stage, fraction: f64| {
        if stage == mitcad_fea::Stage::Optimise && fraction >= 2.0 / 150.0 - 1e-12 {
            flag.store(true, Ordering::Relaxed);
        }
    };
    let control = Control::none().with_cancel(&flag).with_progress(&stop);
    let results = solve_topology(
        &study,
        "key".to_owned(),
        vec![body_input("Arm", [24.0, 8.0, 4.0])],
        String::new(),
        &TopologyInputs::default(),
        &control,
        &MeshControl::new(),
        &std::sync::Mutex::new(None),
    )
    .expect("keeps the design");
    let topology = results.topology.as_ref().unwrap();
    assert_eq!(topology.status, mitcad_fea::TopologyStatus::Stopped);
    assert_eq!(topology.history.len(), 2);
    assert!(crate::document::topology_stopped(&results));
}

#[test]
fn the_solve_job_shows_the_design_as_it_goes() {
    use crate::document::{SimulationResults, SimulationSolveJob};
    let mut study = plain_cantilever();
    study.topology.max_iterations = Some(6);
    study.topology.verify = false;
    let results = Arc::new(SimulationResults::default());
    let job = SimulationSolveJob::new(
        study,
        "t1".to_owned(),
        vec![body_input("Arm", [24.0, 8.0, 4.0])],
        None,
        Arc::clone(&results),
    )
    .with_topology(Some(TopologyInputs::default()));
    assert!(job.topology_live().is_none());
    let report = job.run().expect("optimises");
    let live = job.topology_live().expect("the design so far");
    assert_eq!(live.history.len(), 6);
    assert_eq!(live.density.len(), live.grid.cell_count());
    assert_eq!(
        report.results.topology.as_ref().unwrap().status,
        mitcad_fea::TopologyStatus::IterationLimit
    );
    assert_eq!(job.progress().0, Some(mitcad_fea::Stage::Optimise));
}

#[test]
fn a_target_mass_needs_one_density() {
    // Two aluminiums of one stiffness, 2.81 and
    // 2.70 g/cm³: the mass of what is kept depends on where it is kept.
    let of = |name: &str, density: Option<f64>| mitcad_fea::Material {
        name: name.to_owned(),
        density,
        ..Default::default()
    };
    let hard = of("Hard", Some(2.81e-9));
    let soft = of("Soft", Some(2.70e-9));
    assert_eq!(one_density([&soft, &soft].into_iter()), Ok(2.70e-9));
    assert_eq!(
        one_density([&hard, &soft].into_iter()).unwrap_err(),
        "a target mass needs bodies of one density; Hard and Soft differ: give the volume to keep instead"
    );
    assert_eq!(
        one_density([&soft, &of("Unknown", None)].into_iter()).unwrap_err(),
        "a target mass needs the material's density"
    );
}

#[test]
fn the_key_follows_the_obstacles() {
    use crate::transform::Transform;
    let body: crate::ids::BodyUid = "F9.b0".parse().unwrap();
    let base = "0123";
    let here = Transform::IDENTITY;
    assert_eq!(topology_key(base, &[]), base);
    assert_ne!(
        topology_key(base, &[(body, 1, here)]),
        topology_key(base, &[(body, 2, here)])
    );
    // An obstacle's occurrence moved (mitcad#4810).
    let moved = Transform {
        translation: [5.0, 0.0, 0.0],
        ..Transform::IDENTITY
    };
    assert_ne!(
        topology_key(base, &[(body, 1, here)]),
        topology_key(base, &[(body, 1, moved)])
    );
}

#[test]
fn oblique_directions_and_placed_bodies_read_and_write_back() {
    // Mitcad#4810: a direction as a vector, milling from both sides, an
    // obstacle and a kept body in a placement.
    let mut json = study_json();
    json["topology"]["milling"] = json!([0.0, 1.0, -1.0]);
    json["topology"]["two_sided_milling"] = json!(true);
    json["topology"]["extrusion"] = json!([1.0, 0.0, 1.0]);
    json["topology"]["overhang"] = json!({"build": [0.0, 0.5, 1.0], "angle": 40.0});
    json["topology"]["obstacles"] = json!(["F9.b0", {"body": "F8.b0", "occurrence": "O1/O4"}]);
    json["topology"]["keep_bodies"] = json!([{"body": "F1.b0", "occurrence": "O2"}]);
    let study: SimulationStudy = serde_json::from_value(json.clone()).unwrap();
    let topology = &study.topology;
    assert_eq!(
        topology.milling,
        Some(DirectionSpec::Vector([0.0, 1.0, -1.0]))
    );
    assert!(topology.two_sided_milling);
    assert_eq!(topology.obstacles.len(), 2);
    assert!(topology.obstacles[0].occurrence.is_empty());
    assert_eq!(topology.obstacles[1].occurrence.to_string(), "O1/O4");
    assert_eq!(topology.keep_bodies[0].occurrence.to_string(), "O2");
    study.check().unwrap();
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(written["topology"], json["topology"]);
    // The solver's directions are unit vectors.
    let milling = topology.milling.unwrap().solver().unwrap().vector();
    let s = std::f64::consts::FRAC_1_SQRT_2;
    assert!((milling[1] - s).abs() < 1e-12 && (milling[2] + s).abs() < 1e-12);
    assert_eq!(
        DirectionSpec::Named(DirectionName::MinusZ).solver(),
        Some(mitcad_fea::Direction::axis(2, false))
    );
    // A kept body with a path keeps only the study body in that placement;
    // without one, every placement.
    let mut twice = study.clone();
    twice.bodies = vec![
        StudyBody {
            body: "F1.b0".parse().unwrap(),
            occurrence: serde_json::from_value(json!("O2")).unwrap(),
        },
        StudyBody {
            body: "F1.b0".parse().unwrap(),
            occurrence: serde_json::from_value(json!("O3")).unwrap(),
        },
    ];
    let path = |b: &StudyBody| b.occurrence.0.clone();
    assert_eq!(twice.topology.kept_indices(&twice, &path), vec![0]);
    twice.topology.keep_bodies[0].occurrence = Default::default();
    assert_eq!(twice.topology.kept_indices(&twice, &path), vec![0, 1]);
}

#[test]
fn a_minimum_safety_factor_constrains_the_optimisation() {
    // Steel's yield strength of 250 MPa over a safety factor of 2: the
    // design voxels are held under 125 MPa by the method of moving
    // asymptotes (mitcad#4810).
    let mut study = plain_cantilever();
    study.topology.min_safety_factor = Some(2.0);
    study.topology.max_iterations = Some(12);
    study.topology.verify = false;
    let results = solve_topology(
        &study,
        "key".to_owned(),
        vec![body_input("Arm", [24.0, 8.0, 4.0])],
        String::new(),
        &TopologyInputs::default(),
        &Control::none(),
        &MeshControl::new(),
        &std::sync::Mutex::new(None),
    )
    .expect("optimises");
    let topology = results.topology.as_ref().unwrap();
    assert_eq!(topology.update, mitcad_fea::UpdateMethod::Mma);
    assert_eq!(topology.stress_limit, Some(125.0));
    assert_eq!(topology.history.len(), 12);
    assert!(topology.history.iter().all(|step| step.stress > 0.0));
    // The even start (40 % everywhere, its stiffness weakened by the
    // penalty) is stressed several times over the limit: the constraint
    // drives the stress down, adding material where the limit needs it,
    // so the volume may rise over its target (both constraints are
    // relaxed by the method's elastic variables) and is not asserted.
    let first = topology.history[0].stress;
    let last = topology.history.last().unwrap().stress;
    assert!(first > 125.0, "the start is over the limit: {first}");
    assert!(last < first, "the stress falls: {first} -> {last}");
    assert!(topology.volume_fraction() > 0.0 && topology.volume_fraction() < 1.0);
}

/// A target mass is the mass of what is kept, on voxels that do not divide
/// the block as well: 20 × 10 × 5 mm on 2 mm voxels is 20 × 10 × 6 there, a
/// fifth more than the block, which the share was taken of.
#[test]
fn a_target_mass_is_met_on_voxels_thicker_than_the_block() {
    let mut study = plain_cantilever();
    study.topology.voxel_size = Some(2.0);
    study.topology.mass = Some(0.0045);
    study.topology.verify = false;
    study.topology.max_iterations = Some(10);
    let results = solve_topology(
        &study,
        "key".to_owned(),
        vec![body_input("Arm", [20.0, 10.0, 5.0])],
        String::new(),
        &TopologyInputs::default(),
        &Control::none(),
        &MeshControl::new(),
        &std::sync::Mutex::new(None),
    )
    .expect("optimises");
    let topology = results.topology.as_ref().expect("the topology section");
    // Steel, 7.85e-6 kg/mm³.
    let mass = 7.85e-6 * topology.volume_fraction() * topology.design_volume;
    assert!((mass / 0.0045 - 1.0).abs() < 0.02, "{mass} kg");
    let info: serde_json::Value = serde_json::from_str(&results.mesh_info).unwrap();
    let volume = |key: &str| info["design_space"][key].as_f64().unwrap();
    assert!((volume("volume") - 1000.0).abs() < 1e-6);
    assert!((volume("voxel_volume") - 1200.0).abs() < 1e-6);
}
