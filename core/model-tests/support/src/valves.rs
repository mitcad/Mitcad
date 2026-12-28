// SPDX-License-Identifier: MIT
//! A library of one valve that keeps its components (mitcad#7319): a Base
//! and a Lid joined by the revolute joint Turn from 0 to 90 degrees, in the
//! sizes DN 20 and DN 25, which its designation names (`Valve 20`), and with
//! the dimension Handle, which it does not. A resolver in memory serves it
//! at any version, also with a component of two loose bodies more
//! ([`design_with_seals`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;

use crate::test_library::{V1, command};

const URL: &str = "https://example.org/test-valves.git";

/// The region of the mock kernel's rectangle sketched at the origin.
const REGION: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// Runs a command that must succeed; its answer.
#[track_caller]
pub fn run(doc: &mut Document<MockKernel>, step: Value) -> Value {
    let text = step.to_string();
    command(doc, step).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// A component with a block `height` high on a 10 mm square, sketched as
/// `sketch`.
fn part_steps(name: &str, z: f64, sketch: &str, height: &str) -> Vec<Value> {
    vec![
        json!({"cmd": "create_component", "name": name, "transform": {"translation": [0, 0, z]}}),
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
               "width": 10, "height": 10}),
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": REGION}],
               "extent": {"type": "distance", "distance": height}, "operation": "new_body"}}),
        json!({"cmd": "activate_component", "component": "C0"}),
    ]
}

/// The valve's file; with `seals` it holds a third component, of two bodies
/// that a bill of materials lists each on its own.
fn valve(seals: bool) -> String {
    let mut doc = Document::new(MockKernel::default());
    let mut steps = vec![
        json!({"cmd": "add_parameter", "name": "D", "expression": "20 mm"}),
        json!({"cmd": "add_parameter", "name": "Handle", "expression": "60 mm"}),
    ];
    steps.extend(part_steps("Base", 0.0, "F1", "D"));
    steps.push(json!({"cmd": "ground_occurrence", "occurrence": "Base:1"}));
    steps.extend(part_steps("Lid", 10.0, "F3", "Handle"));
    steps.push(
        json!({"cmd": "add_joint", "kind": "revolute", "name": "Turn",
               "a": {"occurrence": "Lid:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 0, 10]}},
               "limits": {"rz": {"min": "0 deg", "max": "90 deg"}}}),
    );
    if seals {
        steps.push(json!({"cmd": "create_component", "name": "Seals"}));
        for sketch in ["F6", "F8"] {
            steps.extend([
                json!({"cmd": "sketch.create"}),
                json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
                       "width": 10, "height": 10}),
                json!({"cmd": "add_feature", "def": {"type": "extrude",
                       "profiles": [{"sketch": sketch, "region": REGION}],
                       "extent": {"type": "distance", "distance": "2 mm"},
                       "operation": "new_body"}}),
            ]);
        }
        steps.push(json!({"cmd": "activate_component", "component": "C0"}));
    }
    steps.push(json!({"cmd": "set_configurations", "configurations": {
        "options": ["D"], "default": "DN 20",
        "rows": [{"name": "DN 20", "values": {"D": "20 mm"}},
                 {"name": "DN 25", "values": {"D": "25 mm"}}]}}));
    for step in steps {
        run(&mut doc, step);
    }
    doc.to_json()
}

struct Valves {
    text: String,
}

impl LinkResolver for Valves {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: request.rev.clone(),
            label: String::new(),
            library: "test-valves".to_owned(),
            url: URL.to_owned(),
            library_name: "Test valves".to_owned(),
            component: request.component.clone(),
            authors: Vec::new(),
            path: "valves/valve.mitcad".to_owned(),
            name: "Valve".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Valve {D}".to_owned(),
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

/// An empty design with the library of valves.
pub fn design() -> Document<MockKernel> {
    design_with(valve(false))
}

/// [`design`], each valve with a component Seals of two bodies.
pub fn design_with_seals() -> Document<MockKernel> {
    design_with(valve(true))
}

fn design_with(text: String) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Valves { text })));
    doc
}

/// Inserts the valve `x` mm along x, with the command's other fields; its
/// component and occurrence.
#[track_caller]
pub fn insert(
    doc: &mut Document<MockKernel>,
    x: f64,
    fields: Value,
) -> (ComponentUid, OccurrenceUid) {
    insert_version(doc, V1, x, fields)
}

/// [`insert`] of the library's version `rev`.
#[track_caller]
pub fn insert_version(
    doc: &mut Document<MockKernel>,
    rev: &str,
    x: f64,
    fields: Value,
) -> (ComponentUid, OccurrenceUid) {
    let mut step = json!({"cmd": "insert_component",
        "library": {"id": "test-valves", "url": URL, "rev": rev, "component": "valve"},
        "transform": {"translation": [x, 0, 0]}});
    for (key, value) in fields.as_object().unwrap() {
        step[key] = value.clone();
    }
    let answer = run(doc, step);
    (
        answer["component"].as_str().unwrap().parse().unwrap(),
        answer["occurrence"].as_str().unwrap().parse().unwrap(),
    )
}

/// The joint Turn of an inserted valve.
pub fn turn(doc: &Document<MockKernel>, valve: ComponentUid) -> FeatureUid {
    doc.features()
        .find(|f| f.component == valve && matches!(f.def, FeatureDef::Joint(_)))
        .expect("the valve's joint")
        .uid
}

/// Closes one placement of a valve: made Flexible, its joint driven to its
/// other limit.
#[track_caller]
pub fn close(doc: &mut Document<MockKernel>, valve: ComponentUid, occurrence: OccurrenceUid) {
    let joint = turn(doc, valve).to_string();
    run(
        doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": occurrence.to_string()}),
    );
    run(
        doc,
        json!({"cmd": "drive_joint", "joint": joint, "occurrence": occurrence.to_string(),
               "values": {"rz": "90 deg"}}),
    );
}

/// Gives a component a value of its own in its Identity set.
#[track_caller]
pub fn own(doc: &mut Document<MockKernel>, component: ComponentUid, key: &str, value: &str) {
    run(
        doc,
        json!({"cmd": "set_property", "owner": component.to_string(), "set": "Identity",
               "key": key, "value": value}),
    );
}
