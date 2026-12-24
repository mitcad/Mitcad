// SPDX-License-Identifier: MIT
//! Library designs of several parts (mitcad#2909) with the mock kernel and
//! a library in memory: a synthetic case of two bodies, Shell (as deep as
//! the option Depth) and Lid (5 mm), whose manifest names the parts shell
//! and lid. Inserted, it makes a component of each part with its own
//! mount frames (one on a fixed plane goes with the first part, one on the
//! lid's face and one the lid names are the lid's); an option changed on
//! one part reaches both; the parts list has a row of each; one part alone
//! is inserted on request; the record survives a save. A 3MF file has an
//! object of each part, and a Paste New copy of a part joins no options
//! group (mitcad#2947).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::library::{DesignPart, LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

const V1: &str = "2909290929092909290929092909290929092909";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

/// A 40 x 30 mm block from the origin, `depth` deep (a parameter's name or
/// a number of mm), named `name`; its body.
fn block(doc: &mut Document<MockKernel>, depth: &str, name: &str) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Number(40.0),
            &ValueInput::Number(30.0),
        )
        .unwrap()
        .region;
    let added = doc
        .add_feature(
            &def(
                json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                        "extent": {"type": "distance", "distance": depth},
                        "operation": "new_body"}),
            ),
            None,
        )
        .unwrap();
    let body = BodyUid::new(added.uid, 0);
    command(
        doc,
        json!({"cmd": "rename_body", "uid": body, "name": name}),
    )
    .unwrap();
    body
}

/// The case: the option Depth (30 mm, an open table with the row
/// Standard), the bodies Shell and Lid, and three mount frames: foot on a
/// fixed plane, hinge on the lid's end face, handle on a fixed plane.
fn case() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "30 mm"}),
    )
    .unwrap();
    block(&mut doc, "Depth", "Shell");
    let lid = block(&mut doc, "5 mm", "Lid");
    let end = doc
        .body_shape(lid)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == "end")
        .unwrap()
        .to_string();
    for (geometry, name) in [
        (
            json!({"origin": [20, 15, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]}),
            "foot",
        ),
        (json!({"body": lid, "face": end}), "hinge"),
        (
            json!({"origin": [0, 15, 5], "normal": [-1, 0, 0], "x_axis": [0, 1, 0]}),
            "handle",
        ),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "joint_origin", "geometry": geometry,
                   "mount": {"name": name, "kind": "face"}}}),
        )
        .unwrap();
    }
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Depth"], "default": "Standard",
            "rows": [{"name": "Standard", "values": {"Depth": "30 mm"}}]}}),
    )
    .unwrap();
    doc
}

/// The library in memory: the case at one version, its parts shell and
/// lid (the lid names the frame handle as its own).
struct Library {
    text: String,
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        if request.rev != V1 && request.rev != "v1.0.0" {
            return Err(format!("version {} is not here", request.rev));
        }
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-cases".to_owned(),
            url: "https://example.org/cases.git".to_owned(),
            library_name: "Test cases".to_owned(),
            component: request.component.clone(),
            authors: vec!["Case makers".to_owned()],
            path: "cases/case.mitcad".to_owned(),
            name: "Carry case".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "{name}".to_owned(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: vec![
                DesignPart {
                    id: "shell".to_owned(),
                    name: "Shell".to_owned(),
                    bodies: vec!["Shell".to_owned()],
                    mounts: Vec::new(),
                },
                DesignPart {
                    id: "lid".to_owned(),
                    name: "Lid".to_owned(),
                    bodies: vec!["Lid".to_owned()],
                    mounts: vec!["handle".to_owned()],
                },
            ],
        })
    }
}

fn designer() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library {
        text: case().to_json(),
    })));
    doc
}

fn library(part: Option<&str>) -> Value {
    let mut value = json!({"id": "test-cases", "url": "https://example.org/cases.git",
                           "rev": "v1.0.0", "component": "case"});
    if let Some(part) = part {
        value["part"] = json!(part);
    }
    value
}

fn uid(answer: &Value) -> ComponentUid {
    answer["component"].as_str().unwrap().parse().unwrap()
}

/// The names of the mount frames an insert's answer gives.
fn frames(answer: &Value) -> Vec<String> {
    answer["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap().to_owned())
        .collect()
}

/// The depth (along z) of a component's one body.
fn depth(doc: &Document<MockKernel>, component: ComponentUid) -> f64 {
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let shape = doc.body_shape(bodies[0]).unwrap();
    if let Some(bounds) = shape.bounds {
        return bounds.max[2] - bounds.min[2];
    }
    let at = shape.history.find("prism(").unwrap();
    let range = &shape.history[at..];
    let range = &range[range.find(':').unwrap() + 1..range.find(')').unwrap()];
    let (start, end) = range.split_once("..").unwrap();
    end.parse::<f64>().unwrap() - start.parse::<f64>().unwrap()
}

#[test]
fn a_design_of_two_parts_is_inserted_as_two_components_with_their_own_frames() {
    let mut doc = designer();
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library(None)}),
    )
    .unwrap();
    // The first part, and the other inserted with it.
    assert_eq!(answer["part"], "shell", "{answer}");
    assert_eq!(answer["name"], "Carry case Shell", "{answer}");
    let together = answer["together"].as_array().unwrap();
    assert_eq!(together.len(), 1, "{answer}");
    let lid_answer = &together[0];
    assert_eq!(lid_answer["part"], "lid");
    assert_eq!(lid_answer["name"], "Carry case Lid");
    let (shell, lid) = (uid(&answer), uid(lid_answer));
    assert_ne!(shell, lid);
    // Each its own component with its own body: the shell 30 mm deep (the
    // option), the lid 5 mm.
    assert!((depth(&doc, shell) - 30.0).abs() < 1e-6);
    assert!((depth(&doc, lid) - 5.0).abs() < 1e-6);
    // Each part's frames: the frame on a fixed plane goes with the first
    // part; the one on the lid's face and the one the lid names are the
    // lid's.
    assert_eq!(frames(&answer), ["foot"]);
    let mut lid_frames = frames(lid_answer);
    lid_frames.sort();
    assert_eq!(lid_frames, ["handle", "hinge"]);
    // Both linked with options, made from the one source the design keeps,
    // each recording its part and the insert it came with.
    let (a, b) = (
        doc.component_options(shell).unwrap(),
        doc.component_options(lid).unwrap(),
    );
    assert_eq!(a.source, b.source);
    let record = |c: ComponentUid| {
        doc.assembly()
            .component(c)
            .unwrap()
            .library
            .clone()
            .unwrap()
    };
    let (shell_record, lid_record) = (record(shell), record(lid));
    assert_eq!(shell_record.part.as_ref().unwrap().id, "shell");
    assert_eq!(lid_record.part.as_ref().unwrap().id, "lid");
    assert!(shell_record.inserted_with(&lid_record));
    assert_eq!(shell_record.designation, "Carry case Shell");
    assert_eq!(lid_record.designation, "Carry case Lid");

    // The parts list: a row of each part.
    let rows = query(&doc, json!({"query": "parts_list"}))["rows"].clone();
    let listed: BTreeMap<String, u64> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["designation"].as_str().unwrap().to_owned(),
                r["quantity"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(listed.get("Carry case Shell"), Some(&1), "{rows}");
    assert_eq!(listed.get("Carry case Lid"), Some(&1), "{rows}");

    // Saved and opened again, the parts keep their record.
    let reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let again = reopened
        .assembly()
        .component(lid)
        .unwrap()
        .library
        .clone()
        .unwrap();
    assert_eq!(again.part, lid_record.part);
}

#[test]
fn an_option_changed_on_one_part_reaches_every_part_inserted_with_it() {
    let mut doc = designer();
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library(None)}),
    )
    .unwrap();
    let (shell, lid) = (uid(&answer), uid(&answer["together"][0]));
    // A second case, inserted apart: it keeps its own options.
    let other = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library(None)}),
    )
    .unwrap();
    let other_shell = uid(&other);
    // Edit Options on the lid: the shell, made from the same design, follows.
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": lid,
               "parameters": {"Depth": "45 mm"}}),
    )
    .unwrap();
    assert!((depth(&doc, shell) - 45.0).abs() < 1e-6);
    assert!((depth(&doc, lid) - 5.0).abs() < 1e-6);
    for part in [shell, lid] {
        let options = doc.component_options(part).unwrap();
        assert_eq!(options.parameters["Depth"], "45 mm", "{part}");
    }
    assert!((depth(&doc, other_shell) - 30.0).abs() < 1e-6);
    assert!(
        !doc.component_options(other_shell)
            .unwrap()
            .parameters
            .contains_key("Depth")
    );
    // One undo step takes it back on both.
    doc.undo().unwrap();
    assert!((depth(&doc, shell) - 30.0).abs() < 1e-6);
    assert!(
        !doc.component_options(lid)
            .unwrap()
            .parameters
            .contains_key("Depth")
    );
}

#[test]
fn one_part_alone_is_inserted_when_asked_for() {
    let mut doc = designer();
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library(Some("lid"))}),
    )
    .unwrap();
    assert_eq!(answer["part"], "lid", "{answer}");
    assert_eq!(answer["name"], "Carry case Lid");
    assert!(answer.get("together").is_none(), "{answer}");
    let mut names = frames(&answer);
    names.sort();
    assert_eq!(names, ["handle", "hinge"]);
    assert!((depth(&doc, uid(&answer)) - 5.0).abs() < 1e-6);
    let rows = query(&doc, json!({"query": "parts_list"}))["rows"].clone();
    assert_eq!(rows.as_array().unwrap().len(), 1, "{rows}");

    // A part the design does not have, and a part of a copy, are refused.
    let refused = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library(Some("handle"))}),
    )
    .unwrap_err();
    assert!(
        refused.contains("has no part handle (its parts: shell, lid)"),
        "{refused}"
    );
    let refused = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library(Some("lid")), "link": false}),
    )
    .unwrap_err();
    assert!(
        refused.contains("a copy takes the whole design"),
        "{refused}"
    );
}

#[test]
fn a_two_part_insert_exports_to_3mf_as_two_objects() {
    let mut doc = designer();
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library(None)}),
    )
    .unwrap();
    let occurrences = [
        answer["occurrence"].clone(),
        answer["together"][0]["occurrence"].clone(),
    ];
    let dir = mitcad_model::testing::unique_temp_dir("design-parts-3mf");
    // The whole design: a mesh object of each part's body.
    let path = dir.join("case.3mf").to_str().unwrap().to_owned();
    let result = command(&mut doc, json!({"cmd": "export", "path": path})).unwrap();
    assert_eq!(result["bodies"].as_array().unwrap().len(), 2, "{result}");
    let model = mitcad_3mf::read(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(model.parts.len(), 2, "{result}");
    // The kit on the print bed, each part's occurrence sent whole (as 3D
    // Print sends components): an object of each, named after its part.
    let kit = dir.join("kit.3mf").to_str().unwrap().to_owned();
    let result = command(
        &mut doc,
        json!({"cmd": "export", "path": kit, "on_bed": true, "whole": occurrences}),
    )
    .unwrap();
    let model = mitcad_3mf::read(&std::fs::read(&kit).unwrap()).unwrap();
    let mut names: Vec<&str> = model.objects.iter().map(|o| o.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        ["Carry case Lid:1", "Carry case Shell:1"],
        "{result}"
    );
    for object in &model.objects {
        assert_eq!(object.components.len(), 1, "{object:?}");
    }
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_paste_new_copy_of_a_part_is_in_no_options_group() {
    let mut doc = designer();
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library(None)}),
    )
    .unwrap();
    let (shell, lid) = (uid(&answer), uid(&answer["together"][0]));
    // Paste New of the shell's occurrence: a linked component is copied as
    // its bodies, without the library record that groups the parts.
    let pasted = command(
        &mut doc,
        json!({"cmd": "paste_new", "occurrence": answer["occurrence"]}),
    )
    .unwrap();
    let copy = uid(&pasted);
    assert!(copy != shell && copy != lid, "{pasted}");
    assert!(
        doc.assembly().component(copy).unwrap().library.is_none(),
        "{pasted}"
    );
    assert!(doc.component_options(copy).is_none());
    let listed = query(&doc, json!({"query": "library_parts"}))["parts"].clone();
    assert!(
        !listed
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["component"] == json!(copy)),
        "{listed}"
    );
    let bodies = doc.component_bodies(copy);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let before = doc.body_shape(bodies[0]).unwrap().history.clone();
    // Edit Options on the lid reaches the shell inserted with it, not the
    // copy.
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": lid,
               "parameters": {"Depth": "45 mm"}}),
    )
    .unwrap();
    assert!((depth(&doc, shell) - 45.0).abs() < 1e-6);
    assert_eq!(doc.body_shape(bodies[0]).unwrap().history, before);
    // The copy has no options of its own to edit, so none to share.
    let refused = command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": copy,
               "parameters": {"Depth": "60 mm"}}),
    )
    .unwrap_err();
    assert!(refused.contains("has no options"), "{refused}");
    assert!((depth(&doc, shell) - 45.0).abs() < 1e-6);
}

/// A design of two parts inserted into an empty design with `ground_first`
/// (mitcad#5831): the first part's occurrence is grounded as the base, the
/// part inserted with it stays free, in the insert's one undo step.
#[test]
fn only_the_first_part_of_a_design_of_two_parts_is_grounded_as_the_base() {
    let mut doc = designer();
    let depth = doc.undo_depth();
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library(None), "ground_first": true}),
    )
    .unwrap();
    let occurrence = |answer: &Value| -> mitcad_model::ids::OccurrenceUid {
        answer["occurrence"].as_str().unwrap().parse().unwrap()
    };
    let shell = occurrence(&answer);
    let lid = occurrence(&answer["together"][0]);
    assert_eq!(
        answer["grounded"]["occurrence"], answer["occurrence"],
        "{answer}"
    );
    assert!(doc.assembly().occurrence(shell).unwrap().grounded);
    assert!(!doc.assembly().occurrence(lid).unwrap().grounded);
    assert_eq!(doc.undo_depth(), depth + 1);
    // Inserted again: nothing grounded.
    let again = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library(None), "ground_first": true}),
    )
    .unwrap();
    assert!(again.get("grounded").is_none(), "{again}");
    assert!(
        !doc.assembly()
            .occurrence(occurrence(&again))
            .unwrap()
            .grounded
    );
    // Undo takes the first insert's parts and grounding back together.
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(doc.undo_depth(), depth);
    assert!(doc.assembly().occurrence(shell).is_none());
    assert!(doc.assembly().occurrence(lid).is_none());
}
