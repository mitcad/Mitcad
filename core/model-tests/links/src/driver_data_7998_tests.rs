// SPDX-License-Identifier: MIT
//! Loudspeaker drivers' data of components (mitcad#7998), with the mock
//! kernel: the commands, each one step and refused in words; what this
//! version does not know kept; the data of a driver linked, copied and
//! pasted; and the faces of its cone, kept in its own axes.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::driver_data::DriverKind;
use mitcad_model::exchange::MeshTolerance;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::StudyBody;
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};

use super::purchased_inserted_tests::insert;
use super::purchased_items_tests::{command, query};

type Doc = Document<MockKernel>;

pub(super) fn run(doc: &mut Doc, step: Value) -> Value {
    command(doc, step.clone()).unwrap_or_else(|e| panic!("{step}: {e}"))
}

pub(super) fn refused(doc: &mut Doc, step: Value) -> String {
    let before = doc.to_json();
    let error = command(doc, step.clone()).expect_err(&step.to_string());
    assert_eq!(doc.to_json(), before, "{step} changed the design");
    error
}

fn driver(doc: &Doc, component: &str) -> Value {
    query(doc, json!({"query": "driver_data", "component": component}))
}

/// A woofer as a data sheet gives it, with a key and a value this version
/// does not know.
pub(super) fn block() -> Value {
    json!({
        "kind": "driver",
        "values": {"re": 5.6, "fs": 45, "qms": 4, "qes": 0.42, "vas": 14, "sd": 133,
                   "semi_inductance": 0.7},
        "source": "a data sheet",
        "coils": {"count": 2},
    })
}

/// A box 100 × 100 × 20 mm that is a driver, its cone the upper face.
pub(super) fn woofer() -> Doc {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 100, "width": 100, "height": 20, "operation": "new_body"}}),
    );
    run(&mut doc, json!({"cmd": "set_driver_data", "data": block()}));
    doc
}

/// The value a component gives for `key`.
fn given(entry: &Value, key: &str) -> Option<f64> {
    entry["given"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["key"] == key)
        .map(|v| v["value"].as_f64().unwrap())
}

#[test]
fn each_command_is_one_step_and_refused_in_words() {
    let mut doc = woofer();
    let set = doc.to_json();
    // One value changed and one taken out: the others stay.
    let entry = run(
        &mut doc,
        json!({"cmd": "edit_driver_data",
               "changes": {"values": {"fs": 48, "qes": null, "bl": 6.2}, "source": null}}),
    );
    assert_eq!(given(&entry, "fs"), Some(48.0));
    assert_eq!(given(&entry, "qes"), None);
    assert_eq!(given(&entry, "bl"), Some(6.2));
    assert_eq!(given(&entry, "vas"), Some(14.0));
    assert_eq!(entry["written"].get("source"), None);
    doc.undo().unwrap();
    assert_eq!(doc.to_json(), set);

    for (values, words) in [
        (json!({"re": 0}), "greater than zero"),
        (json!({"sd": -3}), "greater than zero"),
        (json!({"vas": "14 l"}), "must be a number"),
        (json!({"sensitivity": 900}), "at most 200 dB"),
    ] {
        let error = refused(
            &mut doc,
            json!({"cmd": "edit_driver_data", "changes": {"values": values}}),
        );
        assert!(error.contains(words), "{error}");
    }
    // A passive radiator has no motor.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_driver_data", "changes": {"kind": "passive_radiator"}}),
    );
    assert!(error.contains("a passive radiator has no"), "{error}");
    // A measured curve whose frequencies go back.
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_driver_data", "changes": {"response": {
            "points": [[100, 85, 0], [90, 86, 0]]}}}),
    );
    assert!(error.contains("grow from each point"), "{error}");

    run(&mut doc, json!({"cmd": "remove_driver_data"}));
    assert_eq!(doc.driver_components(), []);
    let error = refused(&mut doc, json!({"cmd": "remove_driver_data"}));
    assert!(error.contains("has no driver data"), "{error}");
}

#[test]
fn a_file_keeps_what_this_version_does_not_know() {
    let mut doc = woofer();
    let entry = driver(&doc, "C0");
    assert_eq!(entry["written"], block());
    assert_eq!(entry["unknown"], json!(["coils", "semi_inductance"]));
    assert_eq!(entry["problem"], Value::Null);

    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(file["loudspeakers"]["version"], 1);
    // A newer version's file, read and saved unchanged; a block of a
    // component that is gone is told.
    file["loudspeakers"]["version"] = json!(2);
    file["loudspeakers"]["horns"] = json!([{"id": "a"}]);
    let written = file["loudspeakers"].clone();
    let again = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    let saved: Value = serde_json::from_str(&again.to_json()).unwrap();
    assert_eq!(saved["loudspeakers"], written);
    file["loudspeakers"]["components"]["C9"] = json!({});
    let again = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    assert!(
        again
            .load_warnings()
            .iter()
            .any(|w| w.contains("driver data of components that are not in the design")),
        "{:?}",
        again.load_warnings()
    );

    // Without the key the file is that of a design without driver data: an
    // older version reads all the rest as before.
    let mut older = serde_json::from_str::<Value>(&doc.to_json()).unwrap();
    older.as_object_mut().unwrap().remove("loudspeakers");
    run(&mut doc, json!({"cmd": "remove_driver_data"}));
    assert_eq!(
        older,
        serde_json::from_str::<Value>(&doc.to_json()).unwrap()
    );
}

#[test]
fn a_linked_and_a_copied_driver_keep_their_data() {
    let dir = unique_temp_dir("7998-driver");
    std::fs::write(dir.join("woofer.mitcad"), woofer().to_json()).unwrap();
    for (link, origin) in [(true, "design"), (false, "own")] {
        let mut doc = Document::new(MockKernel::default());
        let made = insert(&mut doc, &dir, "woofer.mitcad", "Woofer", link);
        let name = made.to_string();
        let entry = driver(&doc, &name);
        assert_eq!(entry["origin"], origin);
        assert_eq!(entry["written"], block());
        assert_eq!(
            query(&doc, json!({"query": "driver_data"}))["components"],
            json!([entry])
        );
        let change = json!({"cmd": "edit_driver_data", "component": name,
                            "changes": {"values": {"xmax": 6}}});
        if link {
            // The linked file's: they change only there.
            refused(&mut doc, change);
            // Saved and opened.
            let mut again = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
            again.recompute();
            assert_eq!(driver(&again, &name), entry);
        } else {
            assert_eq!(given(&run(&mut doc, change), "xmax"), Some(6.0));
            // Pasted as its own: with its own block.
            let occurrence = doc.assembly().occurrences_of(made).next().unwrap().uid;
            let pasted = run(
                &mut doc,
                json!({"cmd": "paste_new", "occurrence": occurrence}),
            );
            let copy = driver(&doc, pasted["component"].as_str().unwrap());
            assert_eq!(given(&copy, "xmax"), Some(6.0));
        }
    }
    remove_temp(&dir);
}

/// The order the bodies were picked in is nobody's: the panel's rows and the
/// first driver groups are in the order of the design's components.
#[test]
fn a_studys_drivers_are_in_the_designs_order() {
    let dir = unique_temp_dir("7998-order");
    std::fs::write(dir.join("woofer.mitcad"), woofer().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let made =
        ["Low", "Middle", "High"].map(|name| insert(&mut doc, &dir, "woofer.mitcad", name, false));
    let body = |component| doc.component_bodies(component)[0];
    let [low, middle, high] = made.map(body);
    run(
        &mut doc,
        json!({"cmd": "add_simulation_study", "kind": "loudspeaker", "name": "Study",
               "bodies": [high, low, middle]}),
    );
    let drivers = doc.loudspeaker_drivers("Study").unwrap();
    let order: Vec<_> = drivers.iter().map(|driver| driver.component).collect();
    assert_eq!(order, made);
    remove_temp(&dir);
}

#[test]
fn a_cone_picked_in_a_design_is_found_where_the_driver_is_placed() {
    let mut doc = woofer();
    let body = doc.bodies()[0].uid;
    let entry = run(
        &mut doc,
        json!({"cmd": "set_driver_cone", "faces": [{"body": body, "face": "F1:top"}]}),
    );
    let place = &entry["written"]["cone"][0];
    assert_eq!(place["normal"], json!([0.0, 0.0, 1.0]));
    assert_eq!(place["at"][2], 20.0);
    let error = refused(
        &mut doc,
        json!({"cmd": "set_driver_cone", "faces": [{"body": body, "face": "F9:end"}]}),
    );
    let shape = doc.body_shape(body).unwrap();
    let top = doc
        .kernel()
        .faces(shape)
        .unwrap()
        .iter()
        .position(|face| face.names.iter().any(|name| name == "F1:top"))
        .unwrap();
    let tolerance = MeshTolerance {
        deviation: 0.05,
        angle: 0.2,
        face_triangles: 0,
        max_edge: 0.0,
    };
    let mesh = doc.kernel().face_meshes(shape, &tolerance).unwrap();
    assert!(error.contains("a picked face of body"), "{error}");

    // Linked and moved: the same face of the placed driver.
    let dir = unique_temp_dir("7998-cone");
    std::fs::write(dir.join("woofer.mitcad"), doc.to_json()).unwrap();
    let mut holder = Document::new(MockKernel::default());
    holder.kernel().box_faces.set(true);
    let made = insert(&mut holder, &dir, "woofer.mitcad", "Woofer", true);
    let occurrence = holder.assembly().occurrences_of(made).next().unwrap().uid;
    run(
        &mut holder,
        json!({"cmd": "set_occurrence_transform", "occurrence": occurrence,
               "transform": [[0, 0, 1, 50], [0, 1, 0, 0], [-1, 0, 0, 7]]}),
    );
    let data = holder.driver_data_of(made).unwrap();
    let given = data.block.read().unwrap();
    assert_eq!(given.kind, DriverKind::Driver);
    let placed = holder.path_transform(&[occurrence]);
    let bodies: Vec<StudyBody> = holder
        .component_bodies(made)
        .into_iter()
        .map(|body| StudyBody {
            body,
            occurrence: mitcad_model::features::OccurrencePath(vec![occurrence]),
        })
        .collect();
    // The mock kernel knows no size of a body it reads from a file: the
    // linked body has the triangles it has in its own design.
    assert_eq!(bodies.len(), 1);
    let linked = holder.body_shape(bodies[0].body).unwrap().history.clone();
    holder
        .kernel()
        .shape_face_meshes
        .borrow_mut()
        .insert(linked, mesh);
    let (found, lost) = holder
        .driver_cone_faces(&bodies, &placed, &given.cone)
        .unwrap();
    assert_eq!((found, lost), (vec![(0, top as u32)], 0));
    remove_temp(&dir);
}
