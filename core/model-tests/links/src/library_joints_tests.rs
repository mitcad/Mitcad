// SPDX-License-Identifier: MIT
//! Joints inside a library design that survive the insert (mitcad#2911),
//! with the mock kernel and a library in memory: a box whose Lid turns on
//! its Base by a revolute joint limited to 0..90°, built by a script of
//! commands only (`create_component`, `ground_occurrence`, `add_joint`),
//! as a library's generator makes it. Linked, the part keeps its two
//! components and the joint, read only; its occurrence made Flexible
//! drives the hinge within its limits and refuses a value past them; a
//! new version or a design read again at its commit updates it in place,
//! the joint's uid and the occurrence's own value (within the new limits)
//! kept. As a copy, the design comes with its components and joint, which
//! drives as an assembled component's does. A library design with
//! components but no joint comes in flat, as before.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_6};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::features::FeatureDef;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::Motion;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, InsertOptions, LibraryChange, LibraryPart};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222";
const V3: &str = "3333333333333333333333333333333333333333";

/// The region of the mock kernel's rectangle sketched at the origin.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The Lid's point that shows its turn: 10 mm along its own x from the
/// hinge's axis.
const TIP: Vec3 = [10.0, 0.0, 0.0];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

/// A component with a 10 × 10 × 5 block, by commands: its sketch and
/// extrusion are `sketch` and the next uid.
fn part_steps(name: &str, z: f64, sketch: &str) -> Vec<Value> {
    vec![
        json!({"cmd": "create_component", "name": name, "transform": {"translation": [0, 0, z]}}),
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
               "width": 10, "height": 10}),
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
        json!({"cmd": "activate_component", "component": "C0"}),
    ]
}

/// The library's box, made by one script of commands as a generator
/// makes it: Base:1 at the origin, grounded, and Lid:1 at (0, 0, 10),
/// each with a block; the root's revolute joint Hinge turns the Lid about
/// z on the Base, from 0 to `max` degrees. Without `max`, no joint.
fn hinge_box(max: Option<f64>) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let mut steps = vec![json!({"comment": "A box whose lid turns on a hinge."})];
    steps.extend(part_steps("Base", 0.0, "F1"));
    steps.push(json!({"cmd": "ground_occurrence", "occurrence": "Base:1"}));
    steps.extend(part_steps("Lid", 10.0, "F3"));
    if let Some(max) = max {
        steps.push(
            json!({"cmd": "add_joint", "kind": "revolute", "name": "Hinge",
               "a": {"occurrence": "Lid:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 0, 10]}},
               "limits": {"rz": {"min": "0 deg", "max": format!("{max} deg")}}}),
        );
        steps.push(json!({"expect": {"query": {"query": "joints"},
               "result": {"joints": [{"name": "Hinge", "solved": true}]}}}));
    }
    run(&mut doc, json!({"cmd": "run_script", "steps": steps}));
    doc
}

/// The library in memory: the box at v1.0.0 (0..90°), at v1.1.0
/// (0..30°) and at a third commit without its joint.
struct Library {
    versions: Mutex<BTreeMap<String, String>>,
}

impl Library {
    fn new() -> Arc<Self> {
        let versions = BTreeMap::from([
            (V1.to_owned(), hinge_box(Some(90.0)).to_json()),
            (V2.to_owned(), hinge_box(Some(30.0)).to_json()),
            (V3.to_owned(), hinge_box(None).to_json()),
        ]);
        Arc::new(Self {
            versions: Mutex::new(versions),
        })
    }
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let (rev, label) = match request.rev.as_str() {
            "v1.0.0" | V1 => (V1, "v1.0.0"),
            "v1.1.0" | V2 => (V2, "v1.1.0"),
            _ => (V3, ""),
        };
        let text = self
            .versions
            .lock()
            .unwrap()
            .get(rev)
            .cloned()
            .ok_or_else(|| format!("version {rev} is not in the library's copy here"))?;
        Ok(LibrarySource {
            text,
            store: MemoryStore::new(),
            rev: rev.to_owned(),
            label: label.to_owned(),
            library: "test-hinges".to_owned(),
            url: "https://example.org/hinges.git".to_owned(),
            library_name: "Test hinges".to_owned(),
            component: request.component.clone(),
            authors: vec!["Hinge makers".to_owned()],
            path: "boxes/hinge-box.mitcad".to_owned(),
            name: "Hinge box".to_owned(),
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

fn part(rev: &str) -> LibraryPart {
    LibraryPart {
        library: "test-hinges".to_owned(),
        url: "https://example.org/hinges.git".to_owned(),
        rev: rev.to_owned(),
        component: "hinge-box".to_owned(),
        config: None,
        standard: String::new(),
        part: None,
    }
}

fn with_library(library: &Arc<Library>) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library.clone()));
    doc
}

/// The occurrence of `component` named `name` (`Lid:1`) placed in
/// `parent`.
fn child(doc: &Document<MockKernel>, parent: ComponentUid, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    a.children(parent)
        .find(|o| a.occurrence_name(o.uid) == name)
        .unwrap_or_else(|| panic!("no occurrence {name}"))
        .uid
}

/// The names of the occurrences placed in `parent`, sorted.
fn children(doc: &Document<MockKernel>, parent: ComponentUid) -> Vec<String> {
    let a = doc.assembly();
    let mut names: Vec<String> = a
        .children(parent)
        .map(|o| a.occurrence_name(o.uid))
        .collect();
    names.sort();
    names
}

/// The joints that are features of `component`.
fn joints_of(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<FeatureUid> {
    doc.features()
        .filter(|f| f.component == component && matches!(f.def, FeatureDef::Joint(_)))
        .map(|f| f.uid)
        .collect()
}

/// Where the Lid's tip is in the design, through `occurrence` (the
/// inserted part's).
fn tip(doc: &Document<MockKernel>, occurrence: OccurrenceUid, lid: OccurrenceUid) -> Vec3 {
    doc.path_transform(&[occurrence, lid]).apply_point(TIP)
}

/// The flexible occurrence's own value of the joint's rz.
fn own_rz(doc: &Document<MockKernel>, occurrence: OccurrenceUid, joint: FeatureUid) -> Option<f64> {
    let flex = doc
        .assembly()
        .occurrence(occurrence)
        .unwrap()
        .flexible
        .clone()?;
    flex.position.get(&joint)?.get(&Motion::Rz).copied()
}

#[test]
fn a_linked_library_box_keeps_its_hinge_and_drives_it_within_its_limits() {
    let library = Library::new();
    let mut doc = with_library(&library);
    let (linked, occurrence) = doc
        .insert_library_component(&part("v1.0.0"), &InsertOptions::default())
        .unwrap();
    assert_eq!(doc.assembly().name(linked), "Hinge box");
    assert_eq!(doc.undo_label(), Some("Insert Hinge box"));
    let reference = doc
        .assembly()
        .component(linked)
        .unwrap()
        .library
        .clone()
        .unwrap();
    assert_eq!(
        (reference.rev.as_str(), reference.label.as_str()),
        (V1, "v1.0.0")
    );

    // Its two components, placed in it as the design places them, each
    // with its own body, read only; the Base grounded.
    assert_eq!(children(&doc, linked), ["Base:1", "Lid:1"]);
    assert!(doc.component_bodies(linked).is_empty());
    let base = child(&doc, linked, "Base:1");
    let lid = child(&doc, linked, "Lid:1");
    let a = doc.assembly();
    assert!(a.occurrence(base).unwrap().grounded);
    let lid_component = a.occurrence(lid).unwrap().component;
    assert_eq!(a.linked_in(lid_component), Some(linked));
    assert_eq!(doc.component_bodies(lid_component).len(), 1);
    assert_near(
        tip(&doc, occurrence, lid),
        [10.0, 0.0, 10.0],
        "the Lid closed",
    );

    // The hinge, a joint of the linked component under the design's name,
    // with its limits, holding.
    let link = a.component(linked).unwrap().link.clone().unwrap();
    let tree = link.tree.expect("linked with its components");
    assert_eq!(tree.features.len(), 1, "{tree:?}");
    let hinge = tree.features[0].feature;
    assert_eq!(joints_of(&doc, linked), [hinge]);
    let entry = doc.feature(hinge).unwrap();
    assert_eq!(entry.name, "Hinge");
    let FeatureDef::Joint(def) = &entry.def else {
        panic!("a joint");
    };
    assert!(def.limits.contains_key(&Motion::Rz), "{def:?}");
    let joints = query(&doc, json!({"query": "joints"}));
    let listed = joints["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["uid"] == json!(hinge.to_string()))
        .cloned()
        .unwrap_or_else(|| panic!("{joints}"));
    assert_eq!(listed["solved"], true, "{listed}");

    // Read only: the library's design is not driven here, nor are its
    // parts moved.
    let refused = command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": hinge.to_string(), "values": {"rz": "45 deg"}}),
    )
    .unwrap_err();
    assert!(refused.contains("linked from"), "{refused}");
    let refused = command(
        &mut doc,
        json!({"cmd": "activate_component", "component": lid_component.to_string()}),
    )
    .unwrap_err();
    assert!(refused.contains("is part of Hinge box"), "{refused}");

    // Flexible: the hinge opens for this occurrence within its limits.
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": occurrence.to_string()}),
    );
    run(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": hinge.to_string(),
               "occurrence": occurrence.to_string(), "values": {"rz": "90 deg"}}),
    );
    assert_near(
        tip(&doc, occurrence, lid),
        [0.0, 10.0, 10.0],
        "the Lid open",
    );
    let own = own_rz(&doc, occurrence, hinge).unwrap();
    assert!((own - FRAC_PI_2).abs() < 1e-9, "{own}");
    // Past its limits: refused, the Lid where it was.
    let refused = command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": hinge.to_string(),
               "occurrence": occurrence.to_string(), "values": {"rz": "120 deg"}}),
    )
    .unwrap_err();
    assert!(
        refused.contains("the position of rz is outside its limits"),
        "{refused}"
    );
    let refused = command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": hinge.to_string(),
               "occurrence": occurrence.to_string(), "values": {"rz": "-10 deg"}}),
    )
    .unwrap_err();
    assert!(refused.contains("outside its limits"), "{refused}");
    assert_near(tip(&doc, occurrence, lid), [0.0, 10.0, 10.0], "still open");

    // Saved and opened again at the same commit: nothing to read again.
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.set_link_resolver(Some(library.clone()));
    let messages = reopened.update_links(None).unwrap();
    assert!(messages.is_empty(), "{messages:?}");
    assert_eq!(
        reopened.assembly().component(linked).unwrap().link,
        doc.assembly().component(linked).unwrap().link
    );
    reopened.recompute();
    assert_near(
        tip(&reopened, occurrence, lid),
        [0.0, 10.0, 10.0],
        "reopened",
    );

    // A new version narrows the hinge to 30°: updated in place, the same
    // joint and parts, the occurrence's own value within the new limits.
    let lines = doc
        .update_library_parts(&[LibraryChange {
            component: linked,
            rev: Some("v1.1.0".to_owned()),
            config: None,
        }])
        .unwrap();
    assert!(lines[0].contains("version v1.0.0"), "{lines:?}");
    let link = doc
        .assembly()
        .component(linked)
        .unwrap()
        .link
        .clone()
        .unwrap();
    assert_eq!(link.tree.unwrap().features[0].feature, hinge);
    assert_eq!(child(&doc, linked, "Lid:1"), lid);
    assert_eq!(
        doc.assembly()
            .component(linked)
            .unwrap()
            .library
            .as_ref()
            .unwrap()
            .rev,
        V2
    );
    let own = own_rz(&doc, occurrence, hinge).unwrap();
    assert!((own - FRAC_PI_6).abs() < 1e-9, "{own}");
    let half = 3.0_f64.sqrt() / 2.0;
    assert_near(
        tip(&doc, occurrence, lid),
        [10.0 * half, 5.0, 10.0],
        "the Lid at 30°",
    );
    doc.undo().unwrap();
    assert_near(tip(&doc, occurrence, lid), [0.0, 10.0, 10.0], "undone");
}

#[test]
fn a_linked_library_box_is_read_again_with_its_components_when_opened() {
    let library = Library::new();
    let mut doc = with_library(&library);
    let (linked, occurrence) = doc
        .insert_library_component(&part("v1.1.0"), &InsertOptions::default())
        .unwrap();
    let hinge = joints_of(&doc, linked)[0];
    let lid = child(&doc, linked, "Lid:1");
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": occurrence.to_string()}),
    );
    run(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": hinge.to_string(),
               "occurrence": occurrence.to_string(), "values": {"rz": "30 deg"}}),
    );
    let saved = doc.to_json();

    // The library's copy of that commit differs (its hinge opens to 90°
    // there): opened, the part is read again with its components, the
    // joint and the parts the same, the own value kept.
    let wider = library.versions.lock().unwrap()[V1].clone();
    library
        .versions
        .lock()
        .unwrap()
        .insert(V2.to_owned(), wider);
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.set_link_resolver(Some(library.clone()));
    let messages = reopened.update_links(None).unwrap();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].contains("Hinge box is updated from test-hinges v1.1.0"),
        "{messages:?}"
    );
    assert_eq!(joints_of(&reopened, linked), [hinge]);
    assert_eq!(child(&reopened, linked, "Lid:1"), lid);
    let own = own_rz(&reopened, occurrence, hinge).unwrap();
    assert!((own - FRAC_PI_6).abs() < 1e-9, "{own}");
    // Within the wider limits now.
    run(
        &mut reopened,
        json!({"cmd": "drive_joint", "joint": hinge.to_string(),
               "occurrence": occurrence.to_string(), "values": {"rz": "90 deg"}}),
    );
    assert_near(
        tip(&reopened, occurrence, lid),
        [0.0, 10.0, 10.0],
        "opened wide",
    );

    // Saved before the design's names were recorded (mitcad#7367), under a
    // name the design has left behind: the same version gives its own.
    let mut file: Value = serde_json::from_str(&reopened.to_json()).unwrap();
    let recorded = file.as_object_mut().unwrap().remove("linked_feature_names");
    assert!(recorded.is_some(), "no names were recorded");
    for feature in file["features"].as_array_mut().unwrap() {
        if feature["uid"] == json!(hinge) {
            feature["name"] = json!("Old hinge");
        }
    }
    let mut reopened = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    reopened.set_link_resolver(Some(library.clone()));
    let messages = reopened.update_links(None).unwrap();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert_eq!(reopened.feature(hinge).unwrap().name, "Hinge");
}

#[test]
fn a_copied_library_box_keeps_its_hinge_as_an_assembled_component_does() {
    let library = Library::new();
    let mut doc = with_library(&library);
    let options = InsertOptions {
        link: false,
        ..InsertOptions::default()
    };
    let (copy, occurrence) = doc
        .insert_library_component(&part("v1.0.0"), &options)
        .unwrap();
    assert!(doc.assembly().component(copy).unwrap().link.is_none());
    assert!(doc.assembly().component(copy).unwrap().library.is_some());
    assert_eq!(children(&doc, copy), ["Base:1", "Lid:1"]);
    let lid = child(&doc, copy, "Lid:1");
    let base = child(&doc, copy, "Base:1");
    assert!(doc.assembly().occurrence(base).unwrap().grounded);
    let joints = joints_of(&doc, copy);
    assert_eq!(joints.len(), 1, "{joints:?}");
    // A copy's features keep the design's names, as any copy's do
    // (copy.rs, mitcad#3831).
    let hinge = joints[0];
    assert_eq!(doc.feature(hinge).unwrap().name, "Hinge");
    assert_near(tip(&doc, occurrence, lid), [10.0, 0.0, 10.0], "closed");

    // Editable: driven as any joint, within its limits.
    run(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": hinge.to_string(), "values": {"rz": "90 deg"}}),
    );
    assert_near(tip(&doc, occurrence, lid), [0.0, 10.0, 10.0], "open");
    let refused = command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": hinge.to_string(), "values": {"rz": "120 deg"}}),
    )
    .unwrap_err();
    assert!(
        refused.contains("the position of rz is outside its limits"),
        "{refused}"
    );
    assert_near(tip(&doc, occurrence, lid), [0.0, 10.0, 10.0], "still open");
}

#[test]
fn a_library_design_with_components_but_no_joint_comes_in_flat() {
    let library = Library::new();
    let mut doc = with_library(&library);
    let (linked, _) = doc
        .insert_library_component(&part(V3), &InsertOptions::default())
        .unwrap();
    let link = doc
        .assembly()
        .component(linked)
        .unwrap()
        .link
        .clone()
        .unwrap();
    assert!(link.tree.is_none(), "{link:?}");
    assert_eq!(doc.assembly().children(linked).count(), 0);
    assert_eq!(doc.component_bodies(linked).len(), 2);
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}
