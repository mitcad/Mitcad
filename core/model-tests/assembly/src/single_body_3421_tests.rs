// SPDX-License-Identifier: MIT
//! Save as Single Body (mitcad#3421) with the mock kernel: an assembly
//! with a nested subassembly that holds its own block and one component
//! placed twice apart from it, posed by a motion study whose step was
//! kept (`play_study`), saved from the root and from the subassembly's
//! occurrence. The file opens as a design whose root holds one base
//! feature with one body made of every visible solid as placed (a hidden
//! component left out), in the chosen occurrence's coordinates; it inserts
//! into another design as one occurrence with one body, which a drawing's
//! base and section views draw; moving the source later leaves the file as
//! it was; a design that shows no solid writes nothing.
//!
//! The mock's blocks are 10 x 10 x 5 at their component's origin; a moved
//! shape's history ends with its translation (`moved(…,x,y,z)`), which the
//! saved data keeps.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, InsertOptions};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A 10 x 10 x 5 block in the active component.
fn block_in(doc: &mut Document<MockKernel>) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

fn face(doc: &Document<MockKernel>, body: BodyUid, role: &str) -> String {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == role)
        .unwrap()
        .to_string()
}

/// Plate:1 grounded at the origin; Sub:1 sliding along x on the plate's
/// top (Joint1), holding a block of its own and Pin placed twice, at x 20
/// and 40 in Sub, apart from Sub's block and from each other; Spare:1
/// hidden. The design is named Machine.
struct Rig {
    doc: Document<MockKernel>,
    sub: OccurrenceUid,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    doc.rename_component(ComponentUid::ROOT, "Machine").unwrap();
    let (_, plate_occurrence) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let plate_body = block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (sub_component, sub) = doc
        .create_component(Some("Sub"), Transform::translation([100.0, 0.0, 0.0]), true)
        .unwrap();
    let sub_body = block_in(&mut doc);
    let (pin, _) = doc
        .create_component(Some("Pin"), Transform::translation([20.0, 0.0, 0.0]), true)
        .unwrap();
    block_in(&mut doc);
    doc.activate_component(sub_component).unwrap();
    doc.add_occurrence(pin, sub_component, Transform::translation([40.0, 0.0, 0.0]))
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, spare) = doc
        .create_component(
            Some("Spare"),
            Transform::translation([0.0, 300.0, 0.0]),
            true,
        )
        .unwrap();
    block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_visible(spare, false).unwrap();
    doc.set_occurrence_grounded(plate_occurrence, true).unwrap();
    let top = json!({"occurrence": "Plate:1",
                     "geometry": {"body": plate_body, "face": face(&doc, plate_body, "end")}});
    let bottom = json!({"occurrence": "Sub:1",
                        "geometry": {"body": sub_body, "face": face(&doc, sub_body, "start")}});
    command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x", "flip": true,
               "a": bottom, "b": top, "position": {"tx": 0}}),
    );
    Rig { doc, sub }
}

/// `,x,y,z)` as the mock's moved history ends with a translation.
fn moved_to(t: &Transform) -> String {
    let n = |v: f64| {
        let r = (v * 1e9).round() / 1e9;
        if r == 0.0 { 0.0 } else { r }
    };
    let [x, y, z] = t.translation;
    format!(",{},{},{})", n(x), n(y), n(z))
}

/// The opened design's one body's shape history, after checking that the
/// root holds only one base feature with one body and no components.
fn single_body(text: &str) -> (Document<MockKernel>, String) {
    let mut opened = Document::from_json(text, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.assembly().occurrences.len(), 0);
    let features: Vec<_> = opened.features().collect();
    assert_eq!(
        features.len(),
        1,
        "{:?}",
        features.iter().map(|f| &f.name).collect::<Vec<_>>()
    );
    assert!(features[0].component.is_root());
    assert_eq!(features[0].def.type_name(), "base");
    let bodies = opened.component_bodies(ComponentUid::ROOT);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let history = opened.body_shape(bodies[0]).unwrap().history.clone();
    (opened, history)
}

#[test]
fn the_root_is_saved_as_one_body_of_its_visible_solids_in_the_kept_pose() {
    let dir = mitcad_model::testing::unique_temp_dir("3421-root");
    let Rig { mut doc, sub } = rig();
    // A study's step kept: Sub slides 30 along the plate.
    command(
        &mut doc,
        json!({"cmd": "add_motion_study", "steps": 10, "keys": [
            {"joint": "Joint1", "motion": "tx", "points": [[0, 0], [10, 30]]}]}),
    );
    let before_play = doc.path_transform(&[sub]).translation;
    command(
        &mut doc,
        json!({"cmd": "play_study", "study": "Study1", "step": 10}),
    );
    let posed = doc.path_transform(&[sub]).translation;
    assert!((posed[0] - before_play[0] - 30.0).abs() < 1e-9, "{posed:?}");

    let plan = query(&doc, json!({"query": "save_as_single_body"}));
    assert_eq!(plan["blocked"], Value::Null, "{plan}");
    assert_eq!(plan["name"], "Machine");
    // The plate, Sub's block and the two pins; the hidden spare not.
    assert_eq!(plan["solids"], 4, "{plan}");
    assert_eq!(plan["left_out"], Value::Null);

    let before = doc.to_json();
    let path = dir.join("Machine body.mitcad");
    let saved = command(
        &mut doc,
        json!({"cmd": "save_as_single_body", "path": path}),
    );
    assert_eq!(saved["solids"], 4, "{saved}");
    assert_eq!(saved["name"], "Machine");
    // The design does not change.
    assert_eq!(doc.to_json(), before);

    let text = std::fs::read_to_string(&path).unwrap();
    let (opened, history) = single_body(&text);
    assert!(history.contains("compound("), "{history}");
    // Every visible solid where it is placed now, a solid of its own (the
    // repeated pin twice), the plate at the origin unmoved.
    let placed: Vec<_> = doc.instances().into_iter().filter(|i| i.visible).collect();
    assert_eq!(placed.len(), 4);
    for instance in &placed {
        if instance.transform.is_identity() {
            continue;
        }
        let wanted = moved_to(&instance.transform);
        assert!(
            history.contains(&wanted),
            "{} {wanted}: {history}",
            instance.path_name
        );
    }
    assert_eq!(history.matches("moved(").count(), 3, "{history}");
    let body = opened.component_bodies(ComponentUid::ROOT)[0];
    assert_eq!(
        opened
            .bodies()
            .into_iter()
            .find(|b| b.uid == body)
            .unwrap()
            .name,
        "Machine"
    );

    // Moving the source later leaves the saved file as it was.
    command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "values": {"tx": 5}}),
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_occurrence_is_saved_in_its_own_coordinates_and_inserts_as_one_body() {
    let dir = mitcad_model::testing::unique_temp_dir("3421-occurrence");
    let Rig { mut doc, .. } = rig();
    command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "values": {"tx": 12}}),
    );
    let plan = query(
        &doc,
        json!({"query": "save_as_single_body", "occurrence": "Sub:1"}),
    );
    assert_eq!(plan["name"], "Sub", "{plan}");
    assert_eq!(plan["solids"], 3, "{plan}");
    let path = dir.join("Sub.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_as_single_body", "occurrence": "Sub:1", "path": path}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let (_, history) = single_body(&text);
    // Sub's own block at its origin, the pins where Sub places them, apart.
    assert_eq!(history.matches("moved(").count(), 2, "{history}");
    assert!(history.contains(",20,0,0)"), "{history}");
    assert!(history.contains(",40,0,0)"), "{history}");

    // Inserted into another design: one occurrence with one body.
    let mut parent = Document::new(MockKernel::default());
    let options = InsertOptions {
        base: Some(dir.clone()),
        transform: Transform::translation([0.0, 0.0, 50.0]),
        ..InsertOptions::default()
    };
    let (component, occurrence) = parent.insert_component("Sub.mitcad", &options).unwrap();
    assert_eq!(parent.assembly().occurrences_of(component).count(), 1);
    let shown: Vec<_> = parent
        .instances()
        .into_iter()
        .filter(|i| i.path == [occurrence])
        .collect();
    assert_eq!(shown.len(), 1);
    assert_eq!(parent.component_bodies(component).len(), 1);

    // A drawing of it: a base view and a section through it.
    parent.kernel().cuts_sections.set(true);
    command(&mut parent, json!({"cmd": "add_drawing", "size": "A3"}));
    let base = command(
        &mut parent,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    assert_eq!(base["view"], 1, "{base}");
    let section = command(
        &mut parent,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[100, 100], [100, 140]], "at": [250, 120]}),
    );
    assert_eq!(section["view"], 2, "{section}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nothing_is_written_when_no_solid_is_shown() {
    let dir = mitcad_model::testing::unique_temp_dir("3421-empty");
    let Rig { mut doc, sub } = rig();
    doc.set_occurrence_visible(sub, false).unwrap();
    let plan = query(
        &doc,
        json!({"query": "save_as_single_body", "occurrence": "Sub:1"}),
    );
    let blocked = plan["blocked"].as_str().unwrap();
    assert!(
        blocked.contains("the chosen occurrence shows no solid body to save as a single body"),
        "{blocked}"
    );
    let path = dir.join("Nothing.mitcad");
    let error = doc
        .command(
            &json!({"cmd": "save_as_single_body", "occurrence": "Sub:1", "path": path}).to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("no solid body"), "{error}");
    assert!(!path.exists());
    let error = doc
        .command(
            &json!({"cmd": "save_as_single_body", "occurrence": "Nope:1", "path": path})
                .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("no occurrence path"), "{error}");
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}
