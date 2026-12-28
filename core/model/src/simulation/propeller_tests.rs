// SPDX-License-Identifier: MIT
//! Propeller studies without a kernel (mitcad#6074): the file form, the
//! checks and the keys; a modelled propeller's triangles read, calculated
//! and kept in the results folder; its load on a strength study's bodies,
//! whose held end carries the thrust and the torque; and the document's
//! side with the mock kernel, whose bodies are no propeller.

use std::f64::consts::PI;

use mitcad_airfoil::Outline;
use mitcad_fea::Control as FeaControl;
use mitcad_propeller::Control;
use mitcad_tetmesh::Triangulation;
use mitcad_vec3 as v3;
use serde_json::json;

use super::blades::BladeSurface;
use super::cache::ResultsFolder;
use super::propeller::*;
use super::tests::{FACES, block, body_input, steel, study};
use super::*;
use crate::document::PreparedPropeller;
use crate::testing::{MockKernel, unique_temp_dir};
use crate::transform::Transform;
use crate::{Document, PreparedSimulation};

/// The propeller crate's own modelled propeller.
#[path = "../../../propeller/tests/propeller/support.rs"]
#[allow(dead_code)]
mod modelled;

pub(super) fn propeller_study() -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Propeller1", "kind": "propeller", "bodies": [{"body": "F3.b0"}],
        "propeller": {"rotation_speed": 6000}
    }))
    .unwrap()
}

/// A 254 mm propeller about the line x = 127, y = 10 along z.
fn surface() -> BladeSurface {
    let mesh = modelled::Modelled {
        blades: 2,
        radius: 127.0,
        hub: 14.0,
        bore: 4.0,
        chord: |r| 12.0 + 14.0 * (PI * (r / 127.0).min(1.0)).sin(),
        twist: |r| (150.0 / (2.0 * PI * r)).atan(),
        section: Outline::naca4(0.04, 0.4, 0.12),
        ahead: true,
        up: true,
    }
    .mesh()
    .moved(|p| [p[0] + 127.0, p[1] + 10.0, p[2] + 2.0]);
    let body = Triangulation {
        faces: vec![0; mesh.triangles.len()],
        points: mesh.points,
        triangles: mesh.triangles,
    };
    BladeSurface::of(&[body], &[])
}

pub(super) fn solved(values: &StudyPropeller) -> PropellerResults {
    let blades = read_study_blades(values, &surface(), &Control::none()).expect("blades");
    solve_propeller(values, "0a1b".to_owned(), &blades, &Control::none()).expect("solved")
}

#[test]
fn the_file_form_keeps_what_is_set() {
    let study = propeller_study();
    study.check().unwrap();
    assert_eq!(study.propeller.temperature, 15.0);
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(
        written["propeller"],
        json!({"rotation_speed": 6000.0, "flight_speed": 0.0, "height": 0.0, "temperature": 15.0})
    );
    assert_eq!(
        serde_json::from_value::<SimulationStudy>(written).unwrap(),
        study
    );
    // A study of another kind is written as before.
    let other = serde_json::to_value(super::tests::study()).unwrap();
    assert!(other.get("propeller").is_none());
}

#[test]
fn checks_refuse_in_words() {
    let refused = |values: serde_json::Value| {
        let mut study = propeller_study();
        study.propeller = serde_json::from_value(values).unwrap();
        study.check().unwrap_err()
    };
    assert_eq!(
        refused(json!({"rotation_speed": -1})),
        "Propeller1: the rotation speed must be from 0 to 200000 rpm"
    );
    assert_eq!(
        refused(json!({"flight_speed": 300})),
        "Propeller1: the flight speed must be from 0 to 240 m/s"
    );
    assert_eq!(
        refused(json!({"blade_start": 0})),
        "Propeller1: the blades must begin at a distance above 0"
    );
    assert!(refused(json!({"height": 30000})).contains("the height must be from -500 to 20000 m"));
    assert!(
        refused(json!({"axis": {"origin": [0, 0, 0], "direction": [0, 0, 0]}}))
            .contains("its axis needs")
    );
    let mut plain = study();
    plain.propeller.rotation_speed = 100.0;
    assert_eq!(
        plain.check().unwrap_err(),
        "Bracket: only a propeller study takes a propeller's operating point"
    );
}

#[test]
fn a_turning_bodys_loads_are_checked() {
    let refused = |load: serde_json::Value| {
        let mut study = study();
        study.loads[0] = serde_json::from_value(load).unwrap();
        study.check().unwrap_err()
    };
    let axis = json!({"origin": [0, 0, 0], "direction": [0, 0, 1]});
    assert_eq!(
        refused(
            json!({"name": "Tip", "type": "rotation", "axis": axis, "speed": 100,
                       "faces": ["F1:right"]})
        ),
        "Bracket: load Tip: rotation acts on every body and names no entity"
    );
    assert_eq!(
        refused(json!({"name": "Tip", "type": "propeller", "study": " "})),
        "Bracket: load Tip: it names no propeller study"
    );
    let mut study = study();
    study.loads[0] =
        serde_json::from_value(json!({"name": "Tip", "type": "propeller", "study": "P"})).unwrap();
    study.check().unwrap();
    assert!(study.loads_the_mass(), "gravity");
    study.loads.remove(1);
    assert!(!study.loads_the_mass());
    assert_eq!(study.propeller_studies().count(), 1);
    // Not worked out yet: nothing is solved without it.
    study.load_cases.clear();
    let error = problem::build_problem(&study, vec![body_input("Bracket", [40.0, 10.0, 10.0])])
        .unwrap_err();
    assert_eq!(error, "load Tip: P is not solved");
}

#[test]
fn the_keys_follow_what_changes_the_numbers() {
    let values = propeller_study().propeller;
    let still = Transform::IDENTITY;
    let mut moved = still;
    moved.translation[0] = 1.0;
    let key = |values: &StudyPropeller, body| propeller_key(values, &[body]);
    let first = key(&values, (7, still));
    assert_eq!(first, key(&values, (7, still)));
    assert_ne!(first, key(&values, (8, still)));
    assert_ne!(first, key(&values, (7, moved)));
    let mut faster = values.clone();
    faster.flight_speed = 10.0;
    assert_ne!(first, key(&faster, (7, still)));
    // The blades are read once for every operating point.
    let blades = |values: &StudyPropeller| blade_key(values, &[(7, still)]);
    assert_eq!(blades(&values), blades(&faster));
    faster.reverse = true;
    assert_ne!(blades(&values), blades(&faster));
    // A strength study's key follows its propeller studies'.
    assert_eq!(propeller_loads_key("base", &[]), "base");
    let with = propeller_loads_key("base", std::slice::from_ref(&first));
    assert_ne!(with, propeller_loads_key("base", &["other".to_owned()]));
}

/// A mesh body's axis found, its results balanced and kept in the folder
/// beside the other kinds'.
#[test]
fn a_propeller_is_read_calculated_and_kept() {
    let results = solved(&propeller_study().propeller);
    let shape = &results.shape;
    assert_eq!(shape.blades, 2);
    assert!((shape.radius - 127.0).abs() < 0.05, "{}", shape.radius);
    let off = v3::cross(
        v3::sub(shape.axis.origin, [127.0, 10.0, 0.0]),
        [0.0, 0.0, 1.0],
    );
    assert!(v3::norm(off) < 0.02, "{:?}", shape.axis);
    assert!(v3::dot(shape.thrust_direction, [0.0, 0.0, 1.0]) > 0.999_99);
    // Standing still it pulls and has no efficiency.
    let performance = &results.performance;
    assert!(performance.thrust > 0.0 && performance.power > 0.0);
    assert_eq!(performance.efficiency, None);
    assert!(results.sweep.end.is_some());
    // The strips add up to the thrust and the torque (N·mm).
    let strips = || results.loads.iter().flat_map(|blade| &blade.strips);
    let force = strips().fold([0.0; 3], |sum, s| v3::add(sum, s.force));
    let along = v3::dot(force, shape.thrust_direction);
    assert!((along / performance.thrust - 1.0).abs() < 1e-9, "{along}");
    // The rings by place: none in the hub, the last beyond the tip.
    assert!(results.ring_at([130.0, 10.0, 0.0]).is_none());
    let rings = &results.performance.rings;
    assert_eq!(results.ring_at([500.0, 10.0, 0.0]), rings.last());
    let folder = ResultsFolder::new(unique_temp_dir("propeller-cache"));
    assert_eq!(folder.read_light::<PropellerResults>("0a1b").unwrap(), None);
    let path = folder.write_light(&results).unwrap();
    assert!(path.ends_with("0a1b.propeller.json"));
    assert_eq!(
        folder.read_light::<PropellerResults>("0a1b").unwrap(),
        Some(results)
    );
    // Another key's file and a damaged one are refused.
    std::fs::copy(&path, folder.light_path::<PropellerResults>("ffff")).unwrap();
    assert!(folder.read_light::<PropellerResults>("ffff").is_err());
    std::fs::write(folder.light_path::<PropellerResults>("eeee"), "{").unwrap();
    let damaged = folder.read_light::<PropellerResults>("eeee").unwrap_err();
    assert!(damaged.to_string().contains("is damaged"), "{damaged}");
    // Not a results file.
    std::fs::write(folder.folder().join("notes.json"), "{}").unwrap();
    assert_eq!(folder.files().unwrap().len(), 3);
    assert_eq!(folder.clear().unwrap(), 3);
    assert_eq!(folder.size().unwrap(), 0);
}

#[test]
fn doubtful_numbers_are_told() {
    let mut results = solved(&propeller_study().propeller);
    let mut values = propeller_study().propeller;
    values.flight_speed = 1.2 * results.sweep.end.unwrap();
    results = solved(&values);
    assert!(results.performance.thrust < 0.0);
    assert!(
        results.warnings[0].starts_with("The propeller brakes"),
        "{:?}",
        results.warnings
    );
    values.flight_speed = 0.0;
    values.rotation_speed = 60_000.0;
    let blades = read_study_blades(&values, &surface(), &Control::none()).unwrap();
    let refused = solve_propeller(&values, String::new(), &blades, &Control::none()).unwrap_err();
    assert!(refused.contains("times the speed of sound"), "{refused}");
}

/// A bar in the propeller's place, held at one end and loaded with what
/// its blades carry: the held end takes the whole thrust and the torque.
#[test]
fn the_held_end_carries_the_thrust_and_the_torque() {
    let results = solved(&propeller_study().propeller);
    let performance = &results.performance;
    let (thrust, torque) = (performance.thrust, 1000.0 * performance.torque);
    let mut study = study();
    study.load_cases.clear();
    study.loads = vec![StudyLoad {
        name: "Air".to_owned(),
        at: Entities::default(),
        kind: LoadSpec::Propeller {
            study: "Propeller1".to_owned(),
            applied: Some(AppliedPropeller::of(&results, vec![0])),
        },
        frame: None,
        direction: None,
        axis_reference: None,
        area: None,
    }];
    let size = [254.0, 20.0, 4.0];
    let mut body = body_input("Bar", size);
    body.mesh.mesh = block(size, [40, 3, 1]);
    assert_eq!(body.mesh.faces.len(), FACES.len());
    let solved = solve_meshed(
        &study,
        "k".to_owned(),
        vec![body],
        String::new(),
        &FeaControl::none(),
    )
    .expect("solves");
    let reaction = &solved.solution.cases[0].reactions[0];
    let axis = results.shape.axis.origin;
    let moment = v3::sub(reaction.moment, v3::cross(axis, reaction.force));
    assert!(
        (reaction.force[2] + thrust).abs() < 1e-6 * thrust,
        "{:?} of {thrust}",
        reaction.force
    );
    // The air holds the blades back: the end turns the bar the way the
    // propeller turns.
    let turning = if results.shape.clockwise { 1.0 } else { -1.0 };
    assert!(
        (moment[2] - turning * torque).abs() < 1e-5 * torque,
        "{moment:?} of {torque}"
    );
}

/// Rotation in revolutions per minute: `½ ρ ω² A L²` on the held end of a
/// bar that turns about it.
#[test]
fn a_rotation_load_pulls_on_the_held_end() {
    let mut study = study();
    study.load_cases.clear();
    study.loads = vec![
        serde_json::from_value(json!({
            "name": "Spin", "type": "rotation", "speed": 3000,
            "axis": {"origin": [0, 5, 5], "direction": [0, 0, 1]}
        }))
        .unwrap(),
    ];
    let solved = solve_meshed(
        &study,
        "k".to_owned(),
        vec![body_input("Bracket", [40.0, 10.0, 10.0])],
        String::new(),
        &FeaControl::none(),
    )
    .expect("solves");
    let omega = 100.0 * PI;
    let expected = 0.5 * steel().density.unwrap() * omega * omega * 100.0 * 40.0 * 40.0;
    let force = solved.solution.cases[0].reactions[0].force;
    assert!((force[0] + expected).abs() < 1e-8 * expected, "{force:?}");
}

/// The document's side: a study named by its type, its problem, a body
/// that is no propeller refused in words, and a strength study that names
/// it.
#[test]
fn the_document_keeps_a_propeller_study() {
    let mut doc = Document::new(MockKernel::default());
    let block: crate::features::FeatureDef<crate::ValueInput> = serde_json::from_value(json!({
        "type": "box", "plane": {"type": "origin", "plane": "xy"},
        "corner": [0, 0], "length": 100, "width": 20, "height": 10, "operation": "new_body"
    }))
    .unwrap();
    doc.add_feature(&block, None).unwrap();
    let body = StudyBody {
        body: doc.bodies()[0].uid,
        occurrence: Default::default(),
    };
    let mut study = SimulationStudy::new("", vec![body.clone()]);
    study.kind = StudyKind::Propeller;
    let name = doc.add_simulation_study(study).unwrap();
    assert_eq!(name, "Propeller1");
    assert_eq!(
        doc.simulation_check(&name).unwrap(),
        ["the rotation speed is not set"]
    );
    // About a line far beside it the block is no propeller.
    let mut faster = doc.simulation_study(&name).unwrap().clone();
    faster.propeller.rotation_speed = 6000.0;
    faster.propeller.axis = Some(AxisSpec {
        origin: [0.0, 1000.0, 0.0],
        direction: [1.0, 0.0, 0.0],
    });
    doc.edit_simulation_study(&name, faster).unwrap();
    assert!(doc.simulation_check(&name).unwrap().is_empty());
    let why = doc.simulation_blade(&name).unwrap_err().to_string();
    assert!(why.contains("pick the axis"), "{why}");
    // The bodies are read in the job (mitcad#6426), refused as here.
    doc.kernel().mesh_tolerances.borrow_mut().clear();
    let prepare = || match doc.prepare_propeller_solve(&name, None) {
        Ok(PreparedPropeller::Job(job)) => job,
        _ => panic!("a job"),
    };
    assert_eq!(prepare().run().unwrap_err(), why);
    let job = prepare();
    assert!(doc.kernel().mesh_tolerances.borrow().is_empty());
    assert_eq!(job.progress(), None);
    job.cancel();
    assert_eq!(
        job.run().unwrap_err(),
        "Propeller1: the analysis was canceled"
    );
    assert!(doc.propeller_results(&name).is_none());
    // The finite element solve is not for it.
    assert!(matches!(
        doc.prepare_simulation_solve(&name, None),
        Err(e) if e.to_string().contains("without a mesh")
    ));

    // A strength study names it; one that is not there is refused.
    let mut strength = SimulationStudy::new("Hold", vec![body]);
    let air = |study: &str| StudyLoad {
        name: "Air".to_owned(),
        at: Entities::default(),
        kind: LoadSpec::Propeller {
            study: study.to_owned(),
            applied: None,
        },
        frame: None,
        direction: None,
        axis_reference: None,
        area: None,
    };
    strength.loads = vec![air("Propeller2")];
    let refused = doc.add_simulation_study(strength.clone()).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "Hold: load Air: there is no propeller study Propeller2"
    );
    strength.loads = vec![air("Propeller1")];
    doc.add_simulation_study(strength).unwrap();
    let key = doc.simulation_key("Hold").unwrap();
    // Under another name it is the same propeller, and so is the load
    // (mitcad#7419).
    let mut renamed = doc.simulation_study(&name).unwrap().clone();
    renamed.name = "Cruise".to_owned();
    doc.edit_simulation_study(&name, renamed).unwrap();
    let mut hold = doc.simulation_study("Hold").unwrap().clone();
    hold.loads = vec![air("Cruise")];
    doc.edit_simulation_study("Hold", hold).unwrap();
    assert_eq!(doc.simulation_key("Hold").unwrap(), key);
    doc.undo().unwrap();
    doc.undo().unwrap();
    let mut faster = doc.simulation_study(&name).unwrap().clone();
    faster.propeller.rotation_speed = 7000.0;
    doc.edit_simulation_study(&name, faster).unwrap();
    assert_ne!(doc.simulation_key("Hold").unwrap(), key);
    // Gone: the check says so.
    doc.delete_simulation_study(&name).unwrap();
    let problems = doc.simulation_check("Hold").unwrap();
    assert!(
        problems.contains(&"load Air: there is no propeller study Propeller1".to_owned()),
        "{problems:?}"
    );
    assert!(!matches!(
        doc.prepare_simulation_solve("Hold", None),
        Ok(PreparedSimulation::Job(_))
    ));
}

/// What the results promise holds for the measured propellers (Deters,
/// Ananda and Selig, AIAA 2014-2151): the largest deviations of a single
/// point in flight and of the standing values, thrust and power, by
/// `core/propeller/README.md`. 20 % held for their means only.
#[test]
fn the_accuracy_promised_is_the_measured_one() {
    let largest = [
        (29, 10),
        (3, 8),
        (33, 27),
        (22, 30),
        (4, 9),
        (8, 10),
        (3, 9),
        (23, 28),
        (33, 33),
        (27, 14),
        (25, 30),
        (21, 27),
    ];
    let promised = LIMITS[0];
    assert!(promised.contains("twelve measured model propellers"));
    assert_eq!(largest.len(), 12);
    let within = |most: i32| largest.iter().filter(|(t, p)| *t.max(p) <= most).count();
    assert!(within(20) < 6 && within(30) >= 10 && within(35) == 12);
    assert!(promised.contains("mostly within 30 %, at some points about 35 % off"));
    assert!(promised.contains("leave a margin when you choose a motor"));
}
