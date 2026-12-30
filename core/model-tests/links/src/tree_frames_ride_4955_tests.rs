// SPDX-License-Identifier: MIT
//! A linked design's mount frames on its own parts, and motion-study keys
//! of a flexible occurrence's joints (mitcad#4955), with the mock kernel
//! and a library in memory. The design is a cylinder-like mechanism built
//! by a script of commands as a library's generator makes it: a grounded
//! Barrel and a Rod that slides out along z on it by the slider Stroke,
//! from 0 to the option Stroke, at rest at 0; the Rod has the mount frame
//! `rod` at its end, the root the frame `front`.
//!
//! - Inserted linked with options, the `rod` frame's joint origin is in
//!   the component made for the Rod (the insert's frame on the path
//!   through it), the `front` frame's in the linked component. A part
//!   joined to the `rod` frame follows the rod when the slider is driven
//!   in the flexible occurrence, within the options' limit; other options
//!   keep the frame (its uid, its component) and move the limit; saved
//!   and opened, it is so still.
//! - Several frames on the parts keep the order the design has them in
//!   (mitcad#7928): Mount Component takes the first face.
//! - A motion study keys the slider for the flexible occurrence: played,
//!   it moves the rod (and the part on it) for that occurrence alone, held
//!   at the limit; the `study_values` query lists the key's values; the
//!   occurrence made rigid refuses such a key, and a key of the linked
//!   joint itself cannot be played (the design is read only).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::Motion;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, InsertOptions, LibraryPart};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

/// The region of the mock kernel's rectangle sketched at the origin.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The `rod` frame's origin in the Rod's coordinates, and in the design's
/// with the rod in (the Rod placed 10 mm up).
const ROD_END: Vec3 = [5.0, 5.0, 5.0];
const ROD_END_IN: Vec3 = [5.0, 5.0, 15.0];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

/// A component with a 10 × 10 × 5 block placed `z` up, by commands, left
/// active: its sketch is `sketch`, its extrusion the next uid.
fn block_steps(name: &str, z: f64, sketch: &str) -> Vec<Value> {
    vec![
        json!({"cmd": "create_component", "name": name, "transform": {"translation": [0, 0, z]}}),
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
               "width": 10, "height": 10}),
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    ]
}

/// The library's cylinder, made by one script of commands: the option
/// Stroke (100 mm in the design), Barrel:1 at the origin, grounded, and
/// Rod:1 10 mm up with its frame `rod` (F5) at its end; the root's frame
/// `front` (F6) and its slider Stroke (along z, the Rod on the Barrel,
/// from 0 to Stroke, at rest at 0).
fn cylinder() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let mut steps = vec![
        json!({"comment": "A rod that slides out of its barrel as far as the option Stroke."}),
        json!({"cmd": "add_parameter", "name": "Stroke", "expression": "100 mm"}),
    ];
    steps.extend(block_steps("Barrel", 0.0, "F1"));
    steps.push(json!({"cmd": "activate_component", "component": "C0"}));
    steps.push(json!({"cmd": "ground_occurrence", "occurrence": "Barrel:1"}));
    steps.extend(block_steps("Rod", 10.0, "F3"));
    steps.push(
        json!({"cmd": "add_feature", "name": "Rod end", "def": {"type": "joint_origin",
           "geometry": {"origin": ROD_END, "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
           "mount": {"name": "rod", "kind": "shaft", "joint": "rigid"}}}),
    );
    steps.push(json!({"cmd": "activate_component", "component": "C0"}));
    steps.push(
        json!({"cmd": "add_feature", "name": "Front", "def": {"type": "joint_origin",
           "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
           "mount": {"name": "front", "kind": "face"}}}),
    );
    steps.push(
        json!({"cmd": "add_joint", "kind": "slider", "name": "Stroke",
           "a": {"occurrence": "Rod:1", "geometry": {"point": [0, 0, 0]}},
           "b": {"occurrence": "Barrel:1", "geometry": {"point": [0, 0, 10]}},
           "limits": {"tz": {"min": 0, "max": "Stroke", "rest": 0}}}),
    );
    steps.push(json!({"expect": {"query": {"query": "joints"},
           "result": {"joints": [{"name": "Stroke", "solved": true}]}}}));
    run(&mut doc, json!({"cmd": "run_script", "steps": steps}));
    doc
}

/// The library in memory: the cylinder at v1.0.0 as `test-cylinder`.
struct Library {
    text: String,
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-cylinders".to_owned(),
            url: "https://example.org/cylinders.git".to_owned(),
            library_name: "Test cylinders".to_owned(),
            component: request.component.clone(),
            authors: vec!["Cylinder makers".to_owned()],
            path: "cylinders/test-cylinder.mitcad".to_owned(),
            name: "Test cylinder".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: BTreeMap::new(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn part() -> LibraryPart {
    LibraryPart {
        library: "test-cylinders".to_owned(),
        url: "https://example.org/cylinders.git".to_owned(),
        rev: "v1.0.0".to_owned(),
        component: "test-cylinder".to_owned(),
        config: None,
        standard: String::new(),
        part: None,
    }
}

fn with_stroke(stroke: &str) -> InsertOptions {
    InsertOptions {
        parameters: Some(BTreeMap::from([(
            "Stroke".to_owned(),
            ValueInput::Name(stroke.to_owned()),
        )])),
        ..InsertOptions::default()
    }
}

/// A design with the library and a cylinder inserted with `stroke`,
/// grounded and flexible, and a Clevis joined rigidly by its origin to
/// the cylinder's `rod` frame.
struct Rig {
    doc: Document<MockKernel>,
    library: Arc<Library>,
    linked: ComponentUid,
    cylinder: OccurrenceUid,
    rod: OccurrenceUid,
    clevis: OccurrenceUid,
    slider: FeatureUid,
    rod_frame: FeatureUid,
}

/// The occurrence named `name` (`Rod:1`) placed in `parent`.
fn child(doc: &Document<MockKernel>, parent: ComponentUid, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    a.children(parent)
        .find(|o| a.occurrence_name(o.uid) == name)
        .unwrap_or_else(|| panic!("no occurrence {name}"))
        .uid
}

/// The joint origin of the mount frame `name` and the component it is in.
fn frame_of(doc: &Document<MockKernel>, name: &str) -> (FeatureUid, ComponentUid) {
    doc.features()
        .find(|f| match &f.def {
            FeatureDef::JointOrigin(def) => def.mount.as_ref().is_some_and(|m| m.name == name),
            _ => false,
        })
        .map(|f| (f.uid, f.component))
        .unwrap_or_else(|| panic!("no frame {name}"))
}

fn rig(stroke: &str) -> Rig {
    let library = Arc::new(Library {
        text: cylinder().to_json(),
    });
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library.clone()));
    let (linked, cylinder) = doc
        .insert_library_component(&part(), &with_stroke(stroke))
        .unwrap();
    let rod = child(&doc, linked, "Rod:1");
    let slider = doc
        .features()
        .find(|f| f.component == linked && matches!(f.def, FeatureDef::Joint(_)))
        .map(|f| f.uid)
        .expect("the slider came along");
    let (rod_frame, _) = frame_of(&doc, "rod");
    run(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": cylinder.to_string()}),
    );
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": cylinder.to_string()}),
    );
    // The Clevis: a component of its own, away from the rod at first.
    run(
        &mut doc,
        json!({"cmd": "create_component", "name": "Clevis",
               "transform": {"translation": [0, 0, 50]}}),
    );
    run(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let clevis = child(&doc, ComponentUid::ROOT, "Clevis:1");
    run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid", "name": "On the rod", "flip": true,
               "a": {"occurrence": clevis.to_string(), "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": format!("{cylinder}/{rod}"), "geometry": rod_frame.to_string()}}),
    );
    Rig {
        doc,
        library,
        linked,
        cylinder,
        rod,
        clevis,
        slider,
        rod_frame,
    }
}

impl Rig {
    /// Where the Clevis's origin is in the design.
    fn clevis_at(&self) -> Vec3 {
        self.doc
            .path_transform(&[self.clevis])
            .apply_point([0.0, 0.0, 0.0])
    }

    /// Where the rod's end is in the design, through the flexible
    /// occurrence.
    fn rod_end(&self) -> Vec3 {
        self.doc
            .path_transform(&[self.cylinder, self.rod])
            .apply_point(ROD_END)
    }

    fn drive(&mut self, tz: f64) -> Result<Value, String> {
        command(
            &mut self.doc,
            json!({"cmd": "drive_joint", "joint": self.slider.to_string(),
                   "occurrence": self.cylinder.to_string(), "values": {"tz": tz}}),
        )
    }

    /// The flexible occurrence's own value of the slider.
    fn own_tz(&self) -> Option<f64> {
        let flex = self
            .doc
            .assembly()
            .occurrence(self.cylinder)
            .unwrap()
            .flexible
            .clone()?;
        flex.position.get(&self.slider)?.get(&Motion::Tz).copied()
    }
}

#[test]
fn a_linked_designs_part_frame_rides_on_its_part() {
    let mut rig = rig("50 mm");
    let rod_component = rig.doc.assembly().occurrence(rig.rod).unwrap().component;
    let (rod_frame, in_component) = frame_of(&rig.doc, "rod");
    assert_eq!(rod_frame, rig.rod_frame);
    assert_eq!(
        in_component, rod_component,
        "the rod's frame rides on the rod"
    );
    let (_, front_in) = frame_of(&rig.doc, "front");
    assert_eq!(
        front_in, rig.linked,
        "the root's frame stays the link's own"
    );
    assert_near(rig.rod_end(), ROD_END_IN, "the rod in");
    assert_near(rig.clevis_at(), ROD_END_IN, "the clevis on the rod's end");

    // Driven in the flexible occurrence: the rod and the clevis on it move
    // out together, as far as the options' Stroke and no further.
    rig.drive(30.0).unwrap();
    assert_near(rig.rod_end(), [5.0, 5.0, 45.0], "the rod out 30 mm");
    assert_near(
        rig.clevis_at(),
        [5.0, 5.0, 45.0],
        "the clevis follows the rod",
    );
    let refused = rig.drive(60.0).unwrap_err();
    assert!(refused.contains("outside its limits"), "{refused}");
    rig.drive(50.0).unwrap();
    assert_near(
        rig.clevis_at(),
        [5.0, 5.0, 65.0],
        "the clevis at the full stroke",
    );

    // Other options: the frame stays the same joint origin on the rod,
    // the limit moves.
    run(
        &mut rig.doc,
        json!({"cmd": "set_component_parameters", "component": rig.linked.to_string(),
               "parameters": {"Stroke": "80 mm"}}),
    );
    let (again, in_component) = frame_of(&rig.doc, "rod");
    assert_eq!(again, rig.rod_frame);
    assert_eq!(
        in_component,
        rig.doc.assembly().occurrence(rig.rod).unwrap().component
    );
    rig.drive(70.0).unwrap();
    assert_near(
        rig.clevis_at(),
        [5.0, 5.0, 85.0],
        "the clevis with the longer stroke",
    );

    // Saved and opened: the same.
    let saved = rig.doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.set_link_resolver(Some(rig.library.clone()));
    let messages = reopened.update_links(None).unwrap();
    assert!(messages.is_empty(), "{messages:?}");
    // Its joints solved as opened (nothing to update recomputes nothing).
    reopened.recompute();
    let (kept, kept_in) = frame_of(&reopened, "rod");
    assert_eq!(kept, rig.rod_frame);
    assert_eq!(kept_in, in_component);
    assert_near(
        reopened
            .path_transform(&[rig.clevis])
            .apply_point([0.0, 0.0, 0.0]),
        [5.0, 5.0, 85.0],
        "the clevis after opening",
    );
}

#[test]
fn the_parts_frames_keep_their_order_in_the_design() {
    let mut source = cylinder();
    for (component, name) in [
        ("Rod", "rod_side"),
        ("Barrel", "foot"),
        ("Barrel", "foot_side"),
    ] {
        run(
            &mut source,
            json!({"cmd": "add_feature", "component": component, "def": {"type": "joint_origin",
                   "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
                   "mount": {"name": name, "kind": "face"}}}),
        );
    }
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library {
        text: source.to_json(),
    })));
    let (_, placed) = doc
        .insert_library_component(&part(), &with_stroke("50 mm"))
        .unwrap();
    let listed = query(
        &doc,
        json!({"query": "mount_frames", "occurrence": placed.to_string()}),
    );
    let names: Vec<&str> = listed["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    // The linked component's own frame stands before those on its parts.
    assert_eq!(names, ["front", "rod", "rod_side", "foot", "foot_side"]);
    // The parts' frames come after what was made for the tree.
    let position = |uid: FeatureUid| doc.features().position(|f| f.uid == uid).unwrap();
    let slider = doc
        .features()
        .position(|f| matches!(f.def, FeatureDef::Joint(_)))
        .unwrap();
    assert!(position(frame_of(&doc, "rod").0) > slider);
}

#[test]
fn a_motion_study_keys_a_flexible_occurrences_joint() {
    let mut rig = rig("50 mm");
    let cylinder = rig.cylinder.to_string();
    let slider = rig.slider.to_string();
    run(
        &mut rig.doc,
        json!({"cmd": "add_motion_study", "name": "Out", "steps": 10, "keys": [
            {"joint": slider, "occurrence": cylinder, "motion": "tz", "points": [[0, 0], [10, 40]]}]}),
    );
    let studies = query(&rig.doc, json!({"query": "motion_studies"}));
    assert_eq!(
        studies[0]["keys"][0]["occurrence"],
        json!(cylinder),
        "{studies}"
    );
    let values = query(
        &rig.doc,
        json!({"query": "study_values", "study": "Out", "step": 5}),
    );
    let at = values["flexible"][&cylinder][&slider]["tz"]
        .as_f64()
        .unwrap();
    assert!((at - 20.0).abs() < 1e-9, "{values}");

    // Played: the rod and the clevis move for this occurrence alone.
    let played = run(
        &mut rig.doc,
        json!({"cmd": "play_study", "study": "Out", "step": 10}),
    );
    assert_eq!(rig.doc.undo_label(), Some("Play Out"));
    let tz = played["flexible"][&cylinder][&slider]["tz"]
        .as_f64()
        .unwrap();
    assert!((tz - 40.0).abs() < 1e-9, "{played}");
    assert!((rig.own_tz().unwrap() - 40.0).abs() < 1e-9);
    assert_near(rig.clevis_at(), [5.0, 5.0, 55.0], "the clevis played out");
    rig.doc.undo().unwrap();
    assert_near(rig.clevis_at(), ROD_END_IN, "undone");

    // Keyed past the limit: held at the options' Stroke.
    run(
        &mut rig.doc,
        json!({"cmd": "set_study_key", "study": "Out", "joint": slider, "occurrence": cylinder,
               "motion": "tz", "step": 10, "value": 90}),
    );
    run(
        &mut rig.doc,
        json!({"cmd": "play_study", "study": "Out", "step": 10}),
    );
    assert!((rig.own_tz().unwrap() - 50.0).abs() < 1e-9);
    assert_near(rig.clevis_at(), [5.0, 5.0, 65.0], "held at the stroke");

    // A key of the linked joint itself cannot be played: the design it
    // belongs to is read only.
    run(
        &mut rig.doc,
        json!({"cmd": "add_motion_study", "name": "Own", "keys": [
            {"joint": slider, "motion": "tz", "points": [[0, 0], [10, 20]]}]}),
    );
    let refused = command(
        &mut rig.doc,
        json!({"cmd": "play_study", "study": "Own", "step": 10}),
    )
    .unwrap_err();
    assert!(refused.contains("linked from"), "{refused}");

    // Made rigid, the occurrence takes no key of its own.
    run(
        &mut rig.doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": cylinder, "flexible": false}),
    );
    let refused = command(
        &mut rig.doc,
        json!({"cmd": "add_motion_study", "name": "Rigid", "keys": [
            {"joint": slider, "occurrence": cylinder, "motion": "tz", "points": [[0, 0]]}]}),
    )
    .unwrap_err();
    assert!(refused.contains("is not flexible"), "{refused}");
}
