// SPDX-License-Identifier: MIT
//! Joints of library parts inserted with options, and between parts of
//! one library design (mitcad#2948), with the mock kernel and a library in
//! memory. The design is a box whose Lid turns on its Base by a revolute
//! joint Hinge from 0 to the option Open (90° in the design), built by a
//! script of commands as a library's generator makes it.
//!
//! - Inserted linked with options (`parameters`), the part keeps its two
//!   components and the hinge, read only, read in the options: its
//!   occurrence made Flexible drives the hinge within the limit the
//!   options give and refuses a value past it. Other options (Edit
//!   Options, a parameter of this design they are bound to) and another
//!   version read it again in place, the hinge's uid and the occurrence's
//!   own value kept; opened again, it is not read from the library.
//! - The same design with `parts` (a Base and a Lid part): inserted
//!   together, the two parts are joined by the hinge, a joint of the
//!   design they are inserted into on frames their derived parts give,
//!   which drives within its limits and follows their options; a part
//!   inserted alone has no hinge.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::features::{FeatureDef, GeomRef, ValueInput};
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::Motion;
use mitcad_model::library::{DesignPart, LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, InsertOptions, LibraryChange, LibraryPart};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222";

/// The region of the mock kernel's rectangle sketched at the origin.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The Lid's point that shows its turn: 10 mm along its own x from the
/// hinge's axis (in the Lid's coordinates; (10, 0, 10) in the design's).
const TIP: Vec3 = [10.0, 0.0, 0.0];
const TIP_IN_DESIGN: Vec3 = [10.0, 0.0, 10.0];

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

/// A component with a 10 × 10 × 5 block, by commands: its sketch is
/// `sketch`, its extrusion the next uid.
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

/// The library's box, made by one script of commands: the option Open
/// (`open` in the design), Base:1 at the origin, grounded, and Lid:1 at
/// (0, 0, 10), each with a block (the bodies named Base and Lid); the
/// root's revolute joint Hinge turns the Lid about z on the Base, from 0
/// to Open.
fn hinge_box(open: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let mut steps = vec![
        json!({"comment": "A box whose lid opens as far as the option Open."}),
        json!({"cmd": "add_parameter", "name": "Open", "expression": open}),
    ];
    steps.extend(part_steps("Base", 0.0, "F1"));
    steps.push(json!({"cmd": "ground_occurrence", "occurrence": "Base:1"}));
    steps.extend(part_steps("Lid", 10.0, "F3"));
    steps.push(
        json!({"cmd": "add_joint", "kind": "revolute", "name": "Hinge",
           "a": {"occurrence": "Lid:1", "geometry": {"point": [0, 0, 0]}},
           "b": {"occurrence": "Base:1", "geometry": {"point": [0, 0, 10]}},
           "limits": {"rz": {"min": "0 deg", "max": "Open"}}}),
    );
    steps.push(json!({"expect": {"query": {"query": "joints"},
           "result": {"joints": [{"name": "Hinge", "solved": true}]}}}));
    run(&mut doc, json!({"cmd": "run_script", "steps": steps}));
    // Its bodies named as the parts name them.
    for (name, uid) in [("Base", 2), ("Lid", 4)] {
        run(
            &mut doc,
            json!({"cmd": "rename_body", "uid": BodyUid::new(FeatureUid(uid), 0), "name": name}),
        );
    }
    doc
}

/// The library in memory: the box at v1.0.0 and at v1.1.0, as the
/// component `hinge-box` (one design) and `hinge-case` (the same design
/// with the parts Base and Lid).
struct Library {
    versions: Mutex<BTreeMap<String, String>>,
}

impl Library {
    fn new() -> Arc<Self> {
        let versions = BTreeMap::from([
            (V1.to_owned(), hinge_box("90 deg").to_json()),
            (V2.to_owned(), hinge_box("60 deg").to_json()),
        ]);
        Arc::new(Self {
            versions: Mutex::new(versions),
        })
    }
}

fn design_part(id: &str, name: &str) -> DesignPart {
    DesignPart {
        id: id.to_owned(),
        name: name.to_owned(),
        bodies: vec![name.to_owned()],
        mounts: Vec::new(),
    }
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let (rev, label) = match request.rev.as_str() {
            "v1.1.0" | V2 => (V2, "v1.1.0"),
            _ => (V1, "v1.0.0"),
        };
        let text = self
            .versions
            .lock()
            .unwrap()
            .get(rev)
            .cloned()
            .ok_or_else(|| format!("version {rev} is not in the library's copy here"))?;
        let parts = if request.component == "hinge-case" {
            vec![design_part("base", "Base"), design_part("lid", "Lid")]
        } else {
            Vec::new()
        };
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
            parts,
        })
    }
}

fn part(component: &str, rev: &str, one: Option<&str>) -> LibraryPart {
    LibraryPart {
        library: "test-hinges".to_owned(),
        url: "https://example.org/hinges.git".to_owned(),
        rev: rev.to_owned(),
        component: component.to_owned(),
        config: None,
        standard: String::new(),
        part: one.map(str::to_owned),
    }
}

/// An insert with the option Open given as `open` (a value or an
/// expression of this design's parameters).
fn with_open(open: &str) -> InsertOptions {
    InsertOptions {
        parameters: Some(BTreeMap::from([(
            "Open".to_owned(),
            ValueInput::Name(open.to_owned()),
        )])),
        ..InsertOptions::default()
    }
}

fn with_library(library: &Arc<Library>) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library.clone()));
    doc
}

/// The occurrence named `name` (`Lid:1`) placed in `parent`.
fn child(doc: &Document<MockKernel>, parent: ComponentUid, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    a.children(parent)
        .find(|o| a.occurrence_name(o.uid) == name)
        .unwrap_or_else(|| panic!("no occurrence {name}"))
        .uid
}

/// The joints that are features of `component`.
fn joints_of(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<FeatureUid> {
    doc.features()
        .filter(|f| f.component == component && matches!(f.def, FeatureDef::Joint(_)))
        .map(|f| f.uid)
        .collect()
}

/// Whether the `joints` query lists `joint` as solved.
fn solved(doc: &Document<MockKernel>, joint: FeatureUid) -> bool {
    let joints = query(doc, json!({"query": "joints"}));
    joints["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["uid"] == json!(joint.to_string()))
        .unwrap_or_else(|| panic!("{joints}"))["solved"]
        == true
}

/// A flexible occurrence's own value of the joint's rz.
fn own_rz(doc: &Document<MockKernel>, occurrence: OccurrenceUid, joint: FeatureUid) -> Option<f64> {
    let flex = doc
        .assembly()
        .occurrence(occurrence)
        .unwrap()
        .flexible
        .clone()?;
    flex.position.get(&joint)?.get(&Motion::Rz).copied()
}

/// Drives `joint` (in the flexible `occurrence` when given) to `deg`.
fn drive(
    doc: &mut Document<MockKernel>,
    joint: FeatureUid,
    occurrence: Option<OccurrenceUid>,
    deg: f64,
) -> Result<Value, String> {
    let mut cmd = json!({"cmd": "drive_joint", "joint": joint.to_string(),
                         "values": {"rz": format!("{deg} deg")}});
    if let Some(occurrence) = occurrence {
        cmd["occurrence"] = json!(occurrence.to_string());
    }
    command(doc, cmd)
}

/// Where the Lid's tip is in the design with the hinge at `deg`.
fn tip_at(deg: f64) -> Vec3 {
    let a = deg.to_radians();
    [10.0 * a.cos(), 10.0 * a.sin(), 10.0]
}

#[test]
fn a_library_box_inserted_with_options_keeps_its_hinge_within_the_options_limit() {
    let library = Library::new();
    let mut doc = with_library(&library);
    let (linked, occurrence) = doc
        .insert_library_component(&part("hinge-box", "v1.0.0", None), &with_open("60 deg"))
        .unwrap();
    assert_eq!(doc.assembly().name(linked), "Hinge box");
    assert_eq!(doc.undo_label(), Some("Insert Hinge box"));

    // Its components and hinge, read only, read in the options: no
    // derived part, its options those of the design it links.
    let a = doc.assembly();
    let c = a.component(linked).unwrap();
    let reference = c.library.clone().expect("a library part");
    assert_eq!(reference.rev, V1);
    let link = c.link.clone().unwrap();
    let tree = link.tree.clone().expect("linked with its components");
    let options = tree.options.clone().expect("with its options");
    assert_eq!(options.parameters["Open"], "60 deg");
    assert!(options.error.is_none(), "{options:?}");
    let base = child(&doc, linked, "Base:1");
    let lid = child(&doc, linked, "Lid:1");
    assert!(a.occurrence(base).unwrap().grounded);
    assert!(matches!(
        doc.feature(link.feature).unwrap().def,
        FeatureDef::Base(_)
    ));
    let shown = doc.component_options(linked).expect("its options");
    assert_eq!(shown.parameters["Open"], "60 deg");
    let hinge = tree.features[0].feature;
    assert_eq!(joints_of(&doc, linked), [hinge]);
    assert_eq!(doc.feature(hinge).unwrap().name, "Hinge");
    assert!(solved(&doc, hinge));
    let refused = drive(&mut doc, hinge, None, 30.0).unwrap_err();
    assert!(refused.contains("linked from"), "{refused}");
    let tip = |doc: &Document<MockKernel>| doc.path_transform(&[occurrence, lid]).apply_point(TIP);
    assert_near(tip(&doc), TIP_IN_DESIGN, "closed");

    // Flexible: it opens as far as the options let it, no further.
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": occurrence.to_string()}),
    );
    drive(&mut doc, hinge, Some(occurrence), 60.0).unwrap();
    assert_near(tip(&doc), tip_at(60.0), "open at the options' limit");
    let refused = drive(&mut doc, hinge, Some(occurrence), 80.0).unwrap_err();
    assert!(
        refused.contains("the position of rz is outside its limits"),
        "{refused}"
    );

    // Other options (Edit Options): read again in place, the same hinge
    // and parts, the own value kept, the wider limit taken.
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": linked.to_string(),
               "parameters": {"Open": "90 deg"}}),
    );
    assert_eq!(doc.undo_label(), Some("Change Options of Hinge box"));
    assert_eq!(joints_of(&doc, linked), [hinge]);
    assert_eq!(child(&doc, linked, "Lid:1"), lid);
    let own = own_rz(&doc, occurrence, hinge).unwrap();
    assert!((own - 60.0_f64.to_radians()).abs() < 1e-9, "{own}");
    drive(&mut doc, hinge, Some(occurrence), 80.0).unwrap();
    assert_near(tip(&doc), tip_at(80.0), "open wider");
    doc.undo().unwrap();
    doc.undo().unwrap();
    let refused = drive(&mut doc, hinge, Some(occurrence), 80.0).unwrap_err();
    assert!(refused.contains("outside its limits"), "{refused}");

    // Another version: its source is replaced, read in the same options.
    let lines = doc
        .update_library_parts(&[LibraryChange {
            component: linked,
            rev: Some("v1.1.0".to_owned()),
            config: None,
        }])
        .unwrap();
    // Each version with its commit (`v1.0.0 (1111111) -> v1.1.0 (2222222)`).
    assert!(
        lines[0].contains("version v1.0.0 (") && lines[0].contains("-> v1.1.0 ("),
        "{lines:?}"
    );
    let c = doc.assembly().component(linked).unwrap();
    assert_eq!(c.library.as_ref().unwrap().rev, V2);
    let tree = c.link.as_ref().unwrap().tree.clone().unwrap();
    assert_eq!(tree.features[0].feature, hinge);
    assert_eq!(tree.options.unwrap().parameters["Open"], "60 deg");
    assert_eq!(joints_of(&doc, linked), [hinge]);
    assert!(solved(&doc, hinge));

    // Saved and opened: its source is the one the design keeps, nothing
    // is read from the library.
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.set_link_resolver(Some(library.clone()));
    let messages = reopened.update_links(None).unwrap();
    assert!(messages.is_empty(), "{messages:?}");
    assert_eq!(
        reopened.assembly().component(linked).unwrap().link,
        doc.assembly().component(linked).unwrap().link
    );

    // Saved before the design's names were recorded (mitcad#7367), under a
    // name the design has left behind: the source it keeps gives its own.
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
fn a_library_box_bound_to_a_parameter_follows_it() {
    let library = Library::new();
    let mut doc = with_library(&library);
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Lid_open", "expression": "45 deg"}),
    );
    let (linked, occurrence) = doc
        .insert_library_component(&part("hinge-box", "v1.0.0", None), &with_open("Lid_open"))
        .unwrap();
    let hinge = joints_of(&doc, linked)[0];
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": occurrence.to_string()}),
    );
    drive(&mut doc, hinge, Some(occurrence), 40.0).unwrap();
    assert!(drive(&mut doc, hinge, Some(occurrence), 60.0).is_err());
    // The parameter wider: the hinge follows in the same undo step.
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Lid_open", "expression": "75 deg"}),
    );
    assert_eq!(joints_of(&doc, linked), [hinge]);
    let own = own_rz(&doc, occurrence, hinge).unwrap();
    assert!((own - 40.0_f64.to_radians()).abs() < 1e-9, "{own}");
    drive(&mut doc, hinge, Some(occurrence), 60.0).unwrap();
    assert!(drive(&mut doc, hinge, Some(occurrence), 80.0).is_err());
}

#[test]
fn two_parts_of_a_library_design_inserted_together_are_joined_by_its_hinge() {
    let library = Library::new();
    let mut doc = with_library(&library);
    let inserted = doc
        .insert_library(
            &part("hinge-case", "v1.0.0", None),
            &InsertOptions::default(),
        )
        .unwrap();
    assert_eq!(inserted.others.len(), 1);
    let parts = [&inserted, &inserted.others[0]];
    let named = |k: usize| {
        let c = doc.assembly().component(parts[k].component).unwrap();
        c.library
            .as_ref()
            .unwrap()
            .part
            .as_ref()
            .unwrap()
            .id
            .clone()
    };
    let (base, lid) = match (named(0).as_str(), named(1).as_str()) {
        ("base", "lid") => (parts[0], parts[1]),
        ("lid", "base") => (parts[1], parts[0]),
        other => panic!("{other:?}"),
    };

    // The hinge, a joint of this design between the two parts, on frames
    // of their derived parts, with its limits.
    let joints = joints_of(&doc, ComponentUid::ROOT);
    assert_eq!(joints.len(), 1, "{joints:?}");
    let hinge = joints[0];
    let entry = doc.feature(hinge).unwrap();
    assert_eq!(entry.name, "Hinge");
    let FeatureDef::Joint(def) = &entry.def else {
        panic!("a joint");
    };
    assert_eq!(def.a.occurrence.0, [lid.occurrence]);
    assert_eq!(def.b.occurrence.0, [base.occurrence]);
    let lid_part = doc
        .assembly()
        .component(lid.component)
        .unwrap()
        .link
        .as_ref()
        .unwrap()
        .feature;
    assert!(
        matches!(&def.a.geometry, GeomRef::Mount { feature, name }
            if *feature == lid_part && name.starts_with("joint.")),
        "{def:?}"
    );
    assert!(def.limits.contains_key(&Motion::Rz), "{def:?}");
    assert!(solved(&doc, hinge));
    let tip = |doc: &Document<MockKernel>| {
        doc.path_transform(&[lid.occurrence])
            .apply_point(TIP_IN_DESIGN)
    };
    assert_near(tip(&doc), TIP_IN_DESIGN, "closed");

    // It drives within its limits, the Lid turning on the Base.
    drive(&mut doc, hinge, None, 90.0).unwrap();
    assert_near(tip(&doc), tip_at(90.0), "open");
    assert_near(
        doc.path_transform(&[base.occurrence])
            .apply_point([0.0, 0.0, 0.0]),
        [0.0, 0.0, 0.0],
        "the Base where it was",
    );
    let refused = drive(&mut doc, hinge, None, 120.0).unwrap_err();
    assert!(
        refused.contains("the position of rz is outside its limits"),
        "{refused}"
    );
    assert_near(tip(&doc), tip_at(90.0), "still open");

    // One undo step takes the insert back, the hinge with it.
    doc.undo().unwrap();
    doc.undo().unwrap();
    assert!(joints_of(&doc, ComponentUid::ROOT).is_empty());
}

#[test]
fn parts_inserted_with_options_take_the_options_limit_and_a_part_alone_no_hinge() {
    let library = Library::new();
    let mut doc = with_library(&library);
    let inserted = doc
        .insert_library(&part("hinge-case", "v1.0.0", None), &with_open("45 deg"))
        .unwrap();
    assert_eq!(inserted.others.len(), 1);
    let hinge = joints_of(&doc, ComponentUid::ROOT)[0];
    assert!(solved(&doc, hinge));
    drive(&mut doc, hinge, None, 40.0).unwrap();
    let refused = drive(&mut doc, hinge, None, 60.0).unwrap_err();
    assert!(refused.contains("outside its limits"), "{refused}");

    // Other options on one part reach the other; the hinge still holds
    // on their frames.
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters",
               "component": inserted.component.to_string(),
               "parameters": {"Open": "30 deg"}}),
    );
    for part in [inserted.component, inserted.others[0].component] {
        let options = doc.component_options(part).unwrap();
        assert_eq!(options.parameters["Open"], "30 deg", "{part}");
    }
    assert!(solved(&doc, hinge));

    // A part inserted alone: nothing to join it to.
    let before = joints_of(&doc, ComponentUid::ROOT).len();
    let alone = doc
        .insert_library(
            &part("hinge-case", "v1.0.0", Some("lid")),
            &InsertOptions::default(),
        )
        .unwrap();
    assert!(alone.others.is_empty());
    assert_eq!(joints_of(&doc, ComponentUid::ROOT).len(), before);
}
