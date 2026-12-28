// SPDX-License-Identifier: MIT
//! Simulation studies without a kernel (mitcad#1335): the file form, the
//! checks, a study and plain-data meshes solved through `mitcad-fea`, the
//! results key and the results folder.

use serde_json::json;

use super::cache::{KeyBody, ResultsFolder, results_key};
use super::problem::{
    BodyInput, BodyMesh, SizedBy, build_problem, solve_error, solver_memory, solver_settings,
};
use super::*;
use mitcad_fea::mesh::{TET10_EDGES, TET10_FACES};
use mitcad_fea::{BoundaryFace, Control, FeaError, GpuFailure, Material, Mesh, Tet10};

/// The six faces of a block: their names in the order of the mesh's tags
/// (x = 0, x = max, y = 0, y = max, z = 0, z = max).
pub(super) const FACES: [&str; 6] = [
    "F1:left",
    "F1:right",
    "F1:front",
    "F1:back",
    "F1:bottom",
    "F1:top",
];

/// A straight-sided tet10 mesh of a box from the origin to `size`, `n`
/// cells (six tetrahedra each), its boundary triangles tagged by face.
pub(super) fn block(size: [f64; 3], n: [usize; 3]) -> Mesh {
    let count = [2 * n[0] + 1, 2 * n[1] + 1, 2 * n[2] + 1];
    let index = |p: [usize; 3]| p[0] + count[0] * (p[1] + count[1] * p[2]);
    let mut nodes = vec![[0.0; 3]; count[0] * count[1] * count[2]];
    for k in 0..count[2] {
        for j in 0..count[1] {
            for i in 0..count[0] {
                let p = [i, j, k];
                nodes[index(p)] = [0, 1, 2].map(|a| p[a] as f64 / (2 * n[a]) as f64 * size[a]);
            }
        }
    }
    let mut elements = Vec::new();
    let mut faces = Vec::new();
    for c in 0..n[2] {
        for b in 0..n[1] {
            for a in 0..n[0] {
                for order in [
                    [0, 1, 2],
                    [0, 2, 1],
                    [1, 0, 2],
                    [1, 2, 0],
                    [2, 0, 1],
                    [2, 1, 0],
                ] {
                    let mut corners = [[2 * a, 2 * b, 2 * c]; 4];
                    for step in 0..3 {
                        corners[step + 1] = corners[step];
                        corners[step + 1][order[step]] += 2;
                    }
                    let x = corners.map(|p| nodes[index(p)]);
                    let d = |i: usize| [0, 1, 2].map(|k| x[i][k] - x[0][k]);
                    let (u, v, w) = (d(1), d(2), d(3));
                    let volume = u[0] * (v[1] * w[2] - v[2] * w[1])
                        - u[1] * (v[0] * w[2] - v[2] * w[0])
                        + u[2] * (v[0] * w[1] - v[1] * w[0]);
                    if volume < 0.0 {
                        corners.swap(1, 2);
                    }
                    let mut element = [0; 10];
                    for (local, p) in corners.iter().enumerate() {
                        element[local] = index(*p);
                    }
                    for (edge, [p, q]) in TET10_EDGES.iter().enumerate() {
                        element[4 + edge] =
                            index([0, 1, 2].map(|k| (corners[*p][k] + corners[*q][k]) / 2));
                    }
                    let number = elements.len();
                    elements.push(Tet10 {
                        nodes: element,
                        body: 0,
                    });
                    for (local, face) in TET10_FACES.iter().enumerate() {
                        for axis in 0..3 {
                            for (side, value) in [(0, 0), (1, 2 * n[axis])] {
                                if face[..3]
                                    .iter()
                                    .all(|&corner| corners[corner][axis] == value)
                                {
                                    faces.push(BoundaryFace {
                                        element: number,
                                        local,
                                        face: (2 * axis + side) as u32,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Mesh {
        nodes,
        elements,
        faces,
        ..Mesh::default()
    }
}

pub(super) fn steel() -> Material {
    Material {
        name: "Steel".to_owned(),
        youngs_modulus: Some(210_000.0),
        poisson_ratio: Some(0.3),
        density: Some(7.85e-9),
        yield_strength: Some(250.0),
    }
}

pub(super) fn body_input(name: &str, size: [f64; 3]) -> BodyInput {
    BodyInput {
        name: name.to_owned(),
        material: steel(),
        mesh: BodyMesh {
            mesh: block(size, [2, 1, 1]),
            faces: FACES.iter().map(|f| f.parse().unwrap()).collect(),
            face_aliases: Vec::new(),
            edges: Vec::new(),
            vertices: Vec::new(),
        },
    }
}

/// A cantilever study in its file form.
fn study_json() -> serde_json::Value {
    json!({
        "name": "Bracket",
        "bodies": [{"body": "F1.b0"}],
        "supports": [{"name": "Wall", "faces": ["F1:left"], "type": "fixed"}],
        "loads": [
            {"name": "Tip", "faces": ["F1:right"], "type": "force", "force": [0.0, 0.0, -100.0]},
            {"name": "Weight", "type": "gravity"}
        ],
        "load_cases": [{"name": "Both", "loads": [["Tip", 1.0], ["Weight", 2.0]]}]
    })
}

pub(super) fn study() -> SimulationStudy {
    serde_json::from_value(study_json()).unwrap()
}

#[test]
fn the_file_form_reads_and_writes_back() {
    let study = study();
    assert_eq!(study.kind, StudyKind::Static);
    assert_eq!(study.contact_tolerance, DEFAULT_CONTACT_TOLERANCE);
    assert!(matches!(study.supports[0].kind, SupportSpec::Fixed));
    match &study.loads[1].kind {
        LoadSpec::Gravity { acceleration } => {
            assert_eq!(*acceleration, [0.0, 0.0, -STANDARD_GRAVITY])
        }
        other => panic!("{other:?}"),
    }
    study.check().unwrap();
    let written = serde_json::to_value(&study).unwrap();
    let mut expected = study_json();
    expected["kind"] = json!("static");
    expected["contact_tolerance"] = json!(DEFAULT_CONTACT_TOLERANCE);
    expected["loads"][1]["acceleration"] = json!([0.0, 0.0, -STANDARD_GRAVITY]);
    assert_eq!(written, expected);
    let again: SimulationStudy = serde_json::from_value(written).unwrap();
    assert_eq!(again, study);
    // A pin and a prescribed displacement in a coordinate system.
    let more: SimulationStudy = serde_json::from_value(json!({
        "name": "S", "bodies": [{"body": "F1.b0"}],
        "supports": [
            {"name": "Pin", "faces": ["F1:left"], "type": "pin",
             "axis": {"origin": [0, 0, 0], "direction": [0, 0, 1]}},
            {"name": "Push", "faces": ["F1:right"], "type": "displacement", "x": 0.1}
        ],
        "mesh": {"max_size": 2.5}, "solver": {"method": "iterative"}
    }))
    .unwrap();
    match &more.supports[0].kind {
        SupportSpec::Pin {
            radial,
            tangential,
            axial,
            ..
        } => assert!(*radial && *tangential && !*axial),
        other => panic!("{other:?}"),
    }
    assert_eq!(more.mesh.max_size, Some(2.5));
    assert_eq!(more.mesh.growth, 1.3);
    assert_eq!(more.solver.method, SolverMethod::Iterative);
    more.check().unwrap();
}

#[test]
fn checks_refuse_in_words() {
    let refused = |change: &dyn Fn(&mut SimulationStudy)| {
        let mut study = study();
        change(&mut study);
        study.check().unwrap_err()
    };
    assert_eq!(
        refused(&|s| s.bodies.clear()),
        "Bracket: the study needs a body"
    );
    assert_eq!(
        refused(&|s| s.supports.push(s.supports[0].clone())),
        "Bracket: support Wall is listed more than once"
    );
    assert_eq!(
        refused(&|s| s.supports[0].at.faces.clear()),
        "Bracket: support Wall names no face, edge or vertex"
    );
    assert_eq!(
        refused(&|s| s.load_cases[0].loads.push(("Wind".to_owned(), 1.0))),
        "Bracket: load case Both names no load Wind"
    );
    assert_eq!(
        refused(&|s| s.loads[1].at = s.loads[0].at.clone()),
        "Bracket: load Weight: gravity acts on every body and names no entity"
    );
    assert_eq!(
        refused(&|s| s.mesh.growth = 1.0),
        "Bracket: the mesh's growth rate must be above 1"
    );
    let left_handed = refused(&|s| {
        s.supports[0].kind = SupportSpec::Displacement {
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]],
            x: Some(0.0),
            y: None,
            z: None,
        }
    });
    assert!(left_handed.contains("right-handed"), "{left_handed}");
    let two = SimulationState {
        studies: vec![study(), study()],
    };
    assert_eq!(
        two.check().unwrap_err(),
        "simulation study Bracket is listed more than once"
    );
}

#[test]
fn a_study_on_meshes_is_solved_and_balanced() {
    let study = study();
    let size = [40.0, 10.0, 10.0];
    let results = solve_meshed(
        &study,
        "k".to_owned(),
        vec![body_input("Bracket", size)],
        String::new(),
        &Control::none(),
    )
    .expect("solves");
    assert_eq!(results.bodies, ["Bracket"]);
    let case = &results.solution.cases[0];
    assert_eq!(case.load_case, "Both");
    // The wall carries the tip load and twice the weight.
    let weight = 7.85e-9 * size[0] * size[1] * size[2] * STANDARD_GRAVITY;
    let force = case.reactions[0].force;
    assert!(force[0].abs() < 1e-8 && force[1].abs() < 1e-8, "{force:?}");
    assert!(
        (force[2] - (100.0 + 2.0 * weight)).abs() < 1e-8,
        "{force:?}"
    );
    // A face no body has is named.
    let mut lost = study.clone();
    lost.supports[0].at.faces = vec!["F9:top".parse().unwrap()];
    let error = build_problem(&lost, vec![body_input("Bracket", size)]).unwrap_err();
    assert_eq!(
        error,
        "support Wall: face F9:top is on none of the study's bodies"
    );
}

#[test]
fn two_bodies_keep_their_own_nodes() {
    let mut study = study();
    study.load_cases.clear();
    study.loads.truncate(1);
    let a = body_input("A", [20.0, 10.0, 10.0]);
    let mut b = body_input("B", [20.0, 10.0, 10.0]);
    for node in &mut b.mesh.mesh.nodes {
        node[1] += 30.0;
    }
    let problem = build_problem(&study, vec![a.clone(), b.clone()]).unwrap();
    assert_eq!(problem.mesh.nodes.len(), 2 * a.mesh.mesh.nodes.len());
    assert_eq!(problem.bodies.len(), 2);
    assert!(
        problem.mesh.elements[a.mesh.mesh.elements.len()..]
            .iter()
            .all(|e| e.body == 1)
    );
    // The faces of both bodies with one name are one tag: the wall holds
    // both, and the tip force is spread over both tips by area.
    let results = solve_meshed(
        &study,
        "k".to_owned(),
        vec![a, b],
        String::new(),
        &Control::none(),
    )
    .expect("solves");
    let case = &results.solution.cases[0];
    let force = case.reactions[0].force;
    assert!((force[2] - 100.0).abs() < 1e-8, "{force:?}");
    let first_half = &case.displacement[..problem.mesh.nodes.len() / 2];
    assert!(
        first_half.iter().any(|u| u[2] < 0.0),
        "the first body bends too"
    );
}

/// A solve gets half of the computer's free memory, not a fixed 1 GiB that
/// refused an ordinary lid's mesh on a computer with 38 GiB free.
#[test]
fn a_solve_may_use_half_of_the_free_memory() {
    const GIB: u64 = 1 << 30;
    assert_eq!(solver_memory(Some(38 * GIB)), 19 * GIB);
    // Little free: the solver's default, as before.
    assert_eq!(solver_memory(Some(GIB)), GIB);
    // A computer that does not say.
    assert_eq!(solver_memory(None), 4 * GIB);
    assert!(solver_settings(&study()).memory_limit >= GIB);
}

/// A solve refused as too large says which size to change (mitcad#6762):
/// the numbers are the reported nonlinear study's.
#[test]
fn a_too_large_error_names_the_size_to_change() {
    let refused = |sized_by| {
        let error = FeaError::TooLarge {
            dofs: 2_546_821,
            needed: 7261 << 20,
            limit: 4096 << 20,
        };
        solve_error(error, sized_by)
    };
    assert_eq!(
        refused(SizedBy::Elements),
        "the model is too large: 2546821 degrees of freedom need 7261 MiB, 4096 MiB allowed; a larger Element Size in Mesh Settings needs less"
    );
    // The optimisations solve on voxels of their own.
    let topology = refused(SizedBy::TopologyVoxels);
    assert!(
        topology.ends_with("allowed; a larger Voxel Size in Topology Settings needs less"),
        "{topology}"
    );
    let infill = refused(SizedBy::InfillVoxels);
    assert!(
        infill.ends_with("allowed; a larger Voxel Size in Optimize Infill needs less"),
        "{infill}"
    );
    // Neither the GPU nor the computer holds it (mitcad#7295).
    let neither = |sized_by| solve_error(FeaError::Gpu(GpuFailure::NeitherFits), sized_by);
    assert_eq!(
        neither(SizedBy::Elements),
        "the model fits neither in the GPU's memory nor in the computer's free memory; a larger Element Size in Mesh Settings needs less"
    );
    assert!(neither(SizedBy::TopologyVoxels).ends_with("in Topology Settings needs less"));
    assert!(neither(SizedBy::InfillVoxels).ends_with("in Optimize Infill needs less"));
    // Every other error is the solver's own.
    assert_eq!(
        solve_error(FeaError::Cancelled, SizedBy::Elements),
        FeaError::Cancelled.to_string()
    );
}

#[test]
fn the_key_follows_every_input() {
    let study = study();
    let body = |version: u128| KeyBody {
        body: "F1.b0".parse().unwrap(),
        version,
        material: steel(),
    };
    let key = results_key(&study, &[body(7)]);
    assert_eq!(key.len(), 32);
    assert_eq!(key, results_key(&study, &[body(7)]));
    assert_ne!(key, results_key(&study, &[body(8)]));
    let mut softer = body(7);
    softer.material.youngs_modulus = Some(70_000.0);
    assert_ne!(key, results_key(&study, &[softer]));
    let mut finer = study.clone();
    finer.mesh.max_size = Some(1.0);
    assert_ne!(key, results_key(&finer, &[body(7)]));
}

/// What is not solved leaves the key alone (mitcad#7419): the study's name,
/// contacts and bolts that are suppressed, how the others were found, and
/// the name of the study the temperatures come from, whose own key counts.
#[test]
fn the_key_leaves_out_what_is_not_solved() {
    fn changed(mut value: serde_json::Value, changes: serde_json::Value) -> serde_json::Value {
        for (field, change) in changes.as_object().expect("fields") {
            value[field] = change.clone();
        }
        value
    }
    let with = |changes: serde_json::Value| {
        let study: SimulationStudy =
            serde_json::from_value(changed(study_json(), changes)).expect("a study");
        results_key(&study, &[])
    };
    let contact = |more: serde_json::Value| {
        let contact = json!({"name": "Glue", "sides": [["F1:top"], ["F2:bottom"]]});
        with(json!({"contacts": [changed(contact, more)]}))
    };
    let bolt = |more: serde_json::Value| {
        let bolt = json!({"name": "Bolt1", "bolt": "body", "body": "F1.b0",
                          "preload": "force", "force": 1.0});
        with(json!({"bolts": [changed(bolt, more)]}))
    };
    let plain = with(json!({}));
    assert_eq!(with(json!({"name": "Arm"})), plain);
    assert_eq!(with(json!({"auto_contacts": false})), plain);

    let glued = contact(json!({}));
    assert_ne!(glued, plain);
    assert_eq!(contact(json!({"suppressed": true})), plain);
    // The friction of a type that has none.
    assert_eq!(contact(json!({"automatic": true, "friction": 0.2})), glued);
    let rubbing = |friction: f64| contact(json!({"type": "friction", "friction": friction}));
    assert_ne!(rubbing(0.2), rubbing(0.3));

    let bolted = bolt(json!({}));
    assert_ne!(bolted, plain);
    assert_eq!(bolt(json!({"suppressed": true})), plain);
    assert_eq!(bolt(json!({"automatic": true})), bolted);

    let heated = with(json!({"temperatures": {"study": "Heat"}}));
    assert_eq!(with(json!({"temperatures": {"study": "Oven"}})), heated);
    assert_ne!(with(json!({"temperatures": {"uniform": 120.0}})), heated);
}

/// The code the results come from is part of the key: the build script's
/// fingerprint of the mesher's and the solver's sources is there, so a
/// cache folder's results of an earlier mesher are out of date.
#[test]
fn the_key_has_the_fingerprint_of_the_mesher_and_the_solver() {
    let source = super::cache::SOURCE;
    assert_eq!(source.len(), 16, "{source}");
    assert!(source.bytes().all(|b| b.is_ascii_hexdigit()), "{source}");
    let mut fingerprint = crate::fingerprint::Fingerprint::new("simulation study");
    fingerprint.u64(u64::from(mitcad_fea::store::VERSION));
    let definition = serde_json::to_string(&study().solved_part()).unwrap();
    fingerprint.str(&definition);
    fingerprint.u64(0);
    let without = format!("{:032x}", fingerprint.finish());
    assert_ne!(results_key(&study(), &[]), without);
}

#[test]
fn the_results_folder_keeps_files_by_key() {
    let folder = ResultsFolder::new(crate::testing::unique_temp_dir("simulation-cache"));
    assert_eq!(folder.read("missing").unwrap(), None);
    assert_eq!(folder.size().unwrap(), 0);
    let results = solve_meshed(
        &study(),
        "0123abcd".to_owned(),
        vec![body_input("Bracket", [40.0, 10.0, 10.0])],
        String::new(),
        &Control::none(),
    )
    .unwrap();
    let path = folder.write(&results).unwrap();
    assert_eq!(path, folder.path("0123abcd"));
    assert_eq!(folder.read("0123abcd").unwrap(), Some(results));
    assert!(folder.size().unwrap() > 0);
    // A file under another key's name is refused, not taken.
    std::fs::copy(&path, folder.path("ffff")).unwrap();
    assert!(folder.read("ffff").is_err());
    std::fs::write(folder.path("eeee"), b"not results").unwrap();
    assert!(
        folder
            .read("eeee")
            .unwrap_err()
            .to_string()
            .contains("damaged")
    );
    assert_eq!(folder.clear().unwrap(), 3);
    assert_eq!(folder.size().unwrap(), 0);
}

/// Results are written in blocks (mitcad#6426): stopped before any of them,
/// or before the file takes its place, the write leaves no part of itself
/// and the earlier results of the key as they were.
#[test]
fn a_stopped_write_keeps_the_earlier_results() {
    use mitcad_fea::store::BLOCK;
    use std::cell::Cell;
    let folder = ResultsFolder::new(crate::testing::unique_temp_dir("simulation-stopped"));
    let results = solve_meshed(
        &study(),
        "0123abcd".to_owned(),
        vec![body_input("Bracket", [40.0, 10.0, 10.0])],
        String::new(),
        &Control::none(),
    )
    .unwrap();
    folder.write(&results).unwrap();
    let mut larger = results.clone();
    larger.mesh.nodes.resize(2 * BLOCK / 24, [0.0; 3]);
    let mut stops = 0;
    loop {
        let looks = Cell::new(0);
        let stop = || {
            looks.set(looks.get() + 1);
            looks.get() > stops
        };
        if folder.write_until(&larger, &stop).unwrap().is_some() {
            break;
        }
        assert_eq!(folder.read("0123abcd").unwrap().as_ref(), Some(&results));
        assert_eq!(std::fs::read_dir(folder.folder()).unwrap().count(), 1);
        stops += 1;
    }
    // Its blocks, of which the last is a part, and the file's place.
    assert_eq!(stops, 4);
}

/// A cancel that comes once a study is solved, before its results are kept,
/// leaves the study its earlier ones (mitcad#6426).
#[test]
fn a_cancel_before_the_results_are_kept_leaves_the_earlier_ones() {
    use crate::testing::MockKernel;
    use std::sync::atomic::{AtomicBool, Ordering};
    let mut doc = crate::Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_face_outlines.set(true);
    let block: crate::features::FeatureDef<crate::ValueInput> = serde_json::from_value(json!({
        "type": "box", "plane": {"type": "origin", "plane": "xy"},
        "corner": [0, 0], "length": 10, "width": 10, "height": 10, "operation": "new_body"
    }))
    .unwrap();
    doc.add_feature(&block, None).unwrap();
    let study: SimulationStudy = serde_json::from_value(json!({
        "name": "Static1", "bodies": [{"body": doc.bodies()[0].uid}],
        "supports": [{"name": "Floor", "faces": ["F1:bottom"], "type": "fixed"}],
        "loads": [{"name": "Push", "faces": ["F1:top"], "type": "force", "force": [0, 0, -100]}],
        "mesh": {"max_size": 5}
    }))
    .unwrap();
    doc.add_simulation_study(study).unwrap();
    let folder = ResultsFolder::new(crate::testing::unique_temp_dir("simulation-late-cancel"));
    let first = doc
        .solve_simulation_study("Static1", Some(&folder), &Control::none())
        .expect("solved");

    let mut finer = doc.simulation_study("Static1").unwrap().clone();
    finer.mesh.max_size = Some(4.0);
    doc.edit_simulation_study("Static1", finer).unwrap();
    let cancel = AtomicBool::new(false);
    let at_the_end = |stage: mitcad_fea::Stage, fraction: f64| {
        if stage == mitcad_fea::Stage::Recovery && fraction >= 1.0 {
            cancel.store(true, Ordering::Relaxed);
        }
    };
    let control = Control::none()
        .with_cancel(&cancel)
        .with_progress(&at_the_end);
    let said = doc
        .solve_simulation_study("Static1", Some(&folder), &control)
        .expect_err("cancelled")
        .to_string();
    assert!(
        said.ends_with("Static1: the analysis was canceled"),
        "{said}"
    );
    assert!(cancel.load(Ordering::Relaxed), "it was solved");
    let kept = doc.simulation_results("Static1").expect("the earlier ones");
    assert_eq!(kept.key, first.results.key);
    let files = folder.files().unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(Some(&files[0].0), first.file.as_ref());
    assert_eq!(std::fs::read_dir(folder.folder()).unwrap().count(), 1);
}

#[test]
fn a_solve_job_reports_progress_cancels_and_keeps_its_results() {
    use crate::document::{SimulationResults, SimulationSolveJob};
    use std::sync::Arc;
    let results = Arc::new(SimulationResults::default());
    let folder = ResultsFolder::new(crate::testing::unique_temp_dir("simulation-job"));
    let bracket = study();
    let id = bracket.identity.id();
    let job = SimulationSolveJob::new(
        bracket,
        "a1b2".to_owned(),
        vec![body_input("Bracket", [40.0, 10.0, 10.0])],
        Some(folder.clone()),
        Arc::clone(&results),
    );
    assert_eq!(job.study(), "Bracket");
    assert_eq!(job.progress(), (None, 0.0));
    let report = job.run().expect("solves");
    assert!(!report.from_cache);
    assert_eq!(report.file, Some(folder.path("a1b2")));
    assert_eq!(job.progress(), (Some(mitcad_fea::Stage::Recovery), 1.0));
    // Kept in the session and in the folder under its key.
    assert_eq!(
        results.get(id).map(|r| r.key.clone()),
        Some("a1b2".to_owned())
    );
    assert!(folder.read("a1b2").unwrap().is_some());
    // Once only.
    assert_eq!(
        job.run().unwrap_err(),
        "Bracket: this solve has run already"
    );
    // Cancelled before it starts: it stops with the solver's words and
    // keeps nothing.
    let other = Arc::new(SimulationResults::default());
    let bracket = study();
    let id = bracket.identity.id();
    let cancelled = SimulationSolveJob::new(
        bracket,
        "c3".to_owned(),
        vec![body_input("Bracket", [40.0, 10.0, 10.0])],
        None,
        Arc::clone(&other),
    );
    cancelled.cancel();
    assert_eq!(
        cancelled.run().unwrap_err(),
        "Bracket: the analysis was canceled"
    );
    assert!(other.get(id).is_none());
}

/// A box's body for the mesher as the kernel would give it: two triangles
/// a side, its faces in [`FACES`]' order (x = 0, x = max, y = 0, y = max,
/// z = 0, z = max) on their planes, its twelve edges named by their faces.
pub(super) fn box_analysis(size: [f64; 3], max_size: f64) -> mesher::AnalysisBody {
    let [l, w, h] = size;
    let corner = |i: usize| {
        [
            if i & 1 == 1 { l } else { 0.0 },
            if i & 2 == 2 { w } else { 0.0 },
            if i & 4 == 4 { h } else { 0.0 },
        ]
    };
    let quads: [[u32; 4]; 6] = [
        [0, 4, 6, 2],
        [1, 3, 7, 5],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 2, 3, 1],
        [4, 5, 7, 6],
    ];
    let normals = [
        [-1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, -1.0],
        [0.0, 0.0, 1.0],
    ];
    let mut triangulation = mitcad_tetmesh::Triangulation {
        points: (0..8).map(corner).collect(),
        ..Default::default()
    };
    for (face, q) in quads.iter().enumerate() {
        triangulation.triangles.push([q[0], q[1], q[2]]);
        triangulation.triangles.push([q[0], q[2], q[3]]);
        triangulation.faces.extend([face as u32; 2]);
    }
    let surfaces = (0..6)
        .map(|face| mitcad_tetmesh::FaceSurface::Plane {
            point: corner(quads[face][0] as usize),
            normal: normals[face],
        })
        .collect();
    let names: Vec<crate::topo::FaceName> = FACES.iter().map(|f| f.parse().unwrap()).collect();
    let mut edges = Vec::new();
    for a in 0..6 {
        for b in a + 1..6 {
            if a / 2 != b / 2 {
                edges.push((
                    crate::topo::EdgeName::new(names[a].clone(), names[b].clone()),
                    None,
                ));
            }
        }
    }
    mesher::AnalysisBody {
        surface: mitcad_tetmesh::SurfaceMesh {
            triangulation,
            surfaces,
            reference: None,
            volume: Some(l * w * h),
        },
        faces: names.into_iter().map(|n| vec![n]).collect(),
        edges,
        sizes: mitcad_tetmesh::MeshSizes {
            max_size: Some(max_size),
            ..Default::default()
        },
    }
}

/// The mesher's mesh of a box, named: its six faces, twelve edges and
/// eight vertices by the names the study's supports and loads use.
#[test]
fn a_meshed_box_names_its_faces_edges_and_vertices() {
    let body = box_analysis([40.0, 10.0, 10.0], 5.0);
    let (mesh, info) =
        mesher::mesh_analysis_body(&body, &mitcad_tetmesh::MeshControl::new()).expect("meshes");
    mesh.mesh.validate(1).expect("a valid mesh");
    let faces: Vec<String> = mesh.faces.iter().map(ToString::to_string).collect();
    assert_eq!(faces, FACES);
    assert_eq!(mesh.edges.len(), 12);
    assert!(mesh.edges.contains(&crate::topo::EdgeName::new(
        "F1:left".parse().unwrap(),
        "F1:bottom".parse().unwrap()
    )));
    assert_eq!(mesh.vertices.len(), 8);
    assert!(
        mesh.vertices
            .iter()
            .any(|v| v.to_string() == "V{F1:bottom|F1:front|F1:left}"),
        "{:?}",
        mesh.vertices
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    );
    // Every edge segment and vertex node tagged, on the box's edges.
    assert!(mesh.mesh.edges.len() >= 12 * 2);
    assert_eq!(mesh.mesh.vertices.len(), 8);
    assert!(info.volume_difference().unwrap().abs() < 1e-9);
    assert!(info.missing_faces.is_empty());
}

/// A solve job meshes its bodies first (the stage `Mesh`), then solves:
/// the cantilever's wall carries the tip load and twice the weight, and
/// the results keep the mesh's checks.
#[test]
fn a_solve_job_meshes_its_bodies_then_solves() {
    use crate::document::{JobBody, SimulationResults, SimulationSolveJob};
    use std::sync::Arc;
    let size = [40.0, 10.0, 10.0];
    let job = SimulationSolveJob::with_bodies(
        study(),
        "m1".to_owned(),
        vec![JobBody::ToMesh {
            name: "Bracket".to_owned(),
            material: steel(),
            body: Box::new(box_analysis(size, 5.0)),
            kept: None,
        }],
        None,
        Arc::new(SimulationResults::default()),
    );
    let report = job.run().expect("meshes and solves");
    let results = &report.results;
    let case = &results.solution.cases[0];
    let weight = 7.85e-9 * size[0] * size[1] * size[2] * STANDARD_GRAVITY;
    let force = case.reactions[0].force;
    assert!(
        (force[2] - (100.0 + 2.0 * weight)).abs() < 1e-6,
        "{force:?}"
    );
    let info: serde_json::Value = serde_json::from_str(&results.mesh_info).expect("JSON");
    assert_eq!(info["bodies"][0]["body"], "Bracket");
    assert_eq!(
        info["bodies"][0]["elements"].as_u64(),
        Some(results.mesh.elements.len() as u64)
    );
    assert!(
        info["bodies"][0]["quality"]["min_dihedral"]
            .as_f64()
            .unwrap()
            > 0.0
    );
    // The body's meshing time, in seconds (mitcad#5178).
    let seconds = info["bodies"][0]["seconds"].as_f64().expect("a time");
    assert!((0.0..600.0).contains(&seconds), "{seconds}");
}

/// A body that cannot be meshed is named with the reason; the others are
/// meshed all the same.
#[test]
fn a_body_that_cannot_be_meshed_is_refused_in_words() {
    use crate::document::{JobBody, SimulationResults, SimulationSolveJob};
    use std::sync::Arc;
    let mut open = box_analysis([40.0, 10.0, 10.0], 5.0);
    open.surface.triangulation.triangles.pop();
    open.surface.triangulation.faces.pop();
    let job = SimulationSolveJob::with_bodies(
        study(),
        "m2".to_owned(),
        vec![
            JobBody::ToMesh {
                name: "Bracket".to_owned(),
                material: steel(),
                body: Box::new(open),
                kept: None,
            },
            JobBody::Refused {
                name: "Lid".to_owned(),
                why: "it is empty".to_owned(),
            },
        ],
        None,
        Arc::new(SimulationResults::default()),
    );
    assert_eq!(
        job.run().unwrap_err(),
        "Bracket: body Bracket cannot be meshed: its surface cannot be meshed: it is not \
         closed: 3 edges of its surface have a triangle on one side only; body Lid cannot be \
         meshed: it is empty"
    );
    assert_eq!(job.progress(), (Some(mitcad_fea::Stage::Mesh), 1.0));
}

#[test]
fn the_key_follows_where_the_bodies_are_placed() {
    // mitcad#3883: bodies where their components' own coordinates put them
    // keep the key as it was; a moved occurrence changes it, each place
    // its own.
    use super::cache::placements_key;
    use crate::transform::Transform;
    let base = results_key(
        &study(),
        &[KeyBody {
            body: "F1.b0".parse().unwrap(),
            version: 7,
            material: steel(),
        }],
    );
    let identity = Transform::IDENTITY;
    assert_eq!(placements_key(&base, &[]), base);
    assert_eq!(placements_key(&base, &[identity, identity]), base);
    let moved = Transform::translation([100.0, 0.0, 20.0]);
    let key = placements_key(&base, &[identity, moved]);
    assert_eq!(key.len(), 32);
    assert_ne!(key, base);
    assert_eq!(key, placements_key(&base, &[identity, moved]));
    assert_ne!(key, placements_key(&base, &[moved, identity]));
    let further = Transform::translation([100.0, 0.0, 21.0]);
    assert_ne!(key, placements_key(&base, &[identity, further]));
}

/// Probes only read the results (mitcad#3881): the key without them is the
/// key of the same study without probes; their names and points are
/// checked; a study without probes writes none.
#[test]
fn probes_leave_the_key_alone_and_are_checked() {
    let study = study();
    let body = KeyBody {
        body: "F1.b0".parse().unwrap(),
        version: 7,
        material: steel(),
    };
    let key = results_key(&study, std::slice::from_ref(&body));
    let mut probed = study.clone();
    probed.probes.push(StudyProbe {
        name: "P1".to_owned(),
        at: [50.0, 5.0, 5.0],
    });
    assert_eq!(key, results_key(&probed, std::slice::from_ref(&body)));
    assert!(probed.check().is_ok());
    assert!(
        serde_json::to_value(&study)
            .unwrap()
            .get("probes")
            .is_none()
    );
    let written = serde_json::to_value(&probed).unwrap();
    assert_eq!(
        written["probes"],
        json!([{"name": "P1", "at": [50.0, 5.0, 5.0]}])
    );
    let mut twice = probed.clone();
    twice.probes.push(StudyProbe {
        name: "P1".to_owned(),
        at: [0.0; 3],
    });
    assert!(twice.check().unwrap_err().contains("listed more than once"));
    let mut nowhere = study.clone();
    nowhere.probes.push(StudyProbe {
        name: "P2".to_owned(),
        at: [f64::NAN, 0.0, 0.0],
    });
    assert!(nowhere.check().unwrap_err().contains("no finite point"));
}

/// A local size on a whole body is the body's element size in place of the
/// study's, finer or coarser (mitcad#3881); the smallest of several on one
/// body wins, the local sizes on faces stay, other bodies keep the study's.
#[test]
fn a_whole_body_size_is_its_element_size() {
    let mut study = study();
    study.mesh.max_size = Some(5.0);
    study.mesh.min_size = Some(2.0);
    study.mesh.local = vec![
        serde_json::from_value(json!({"bodies": ["F1.b0"], "size": 1.5})).unwrap(),
        serde_json::from_value(json!({"faces": ["F1:top"], "size": 0.5})).unwrap(),
        serde_json::from_value(json!({"bodies": ["F1.b0", "F2.b0"], "size": 8.0})).unwrap(),
    ];
    assert!(study.check().is_ok());
    let first = study.mesh_for_body("F1.b0".parse().unwrap());
    assert_eq!(first.max_size, Some(1.5));
    assert_eq!(first.min_size, Some(1.5));
    assert_eq!(first.local.len(), 1);
    assert!(first.local[0].bodies.is_empty());
    assert_eq!(first.local[0].size, 0.5);
    let second = study.mesh_for_body("F2.b0".parse().unwrap());
    assert_eq!(second.max_size, Some(8.0));
    assert_eq!(second.min_size, Some(2.0));
    let other = study.mesh_for_body("F3.b0".parse().unwrap());
    assert_eq!(other.max_size, Some(5.0));
    // The file form keeps the bodies.
    let written = serde_json::to_value(&study.mesh).unwrap();
    assert_eq!(
        written["local"][0],
        json!({"bodies": ["F1.b0"], "size": 1.5})
    );
    // A local size needs a place.
    study
        .mesh
        .local
        .push(serde_json::from_value(json!({"size": 1.0})).unwrap());
    assert!(study.check().is_err());
}
