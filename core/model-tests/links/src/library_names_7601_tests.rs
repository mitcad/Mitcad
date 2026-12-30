// SPDX-License-Identifier: MIT
//! A linked library part's name and record follow its size (mitcad#7601),
//! with the mock kernel and a library in memory: a screw in the rows of a
//! closed table (Size M5 to M10, Length 20 and 40 mm) with the mount frame
//! `head` at its end, and a washer to put on it.
//!
//! - Placed unchanged in its row or with options, and resized by
//!   `parameters` or by `config`: the component, its body, its record and
//!   the parts list have the new size after the first change and every
//!   later one, one undo step each, also once saved and opened again.
//! - Size bound to a parameter of the design: they follow the parameter.
//! - Several occurrences, a name another component has, a name the user
//!   typed, and a washer joined to the screw.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(reply) => serde_json::from_str(&reply).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A square bar `D` x `D`, `Length` long, with the given parameters.
fn bar(parameters: &[(&str, &str)]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in parameters {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let side = ValueInput::Name("D".into());
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &side, &side)
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                   "extent": {"type": "distance", "distance": "Length"},
                   "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    doc
}

/// The screw, only in the rows of its table (`M5x20` to `M10x40`).
fn screw() -> String {
    let mut doc = bar(&[("Size", "'M5'"), ("D", "5 mm"), ("Length", "20 mm")]);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
            "offset": "Length",
            "mount": {"name": "head", "kind": "face", "joint": "revolute"}}}),
    );
    let mut rows = Vec::new();
    for d in [5, 6, 8, 10] {
        for length in [20, 40] {
            rows.push(json!({"name": format!("M{d}x{length}"),
                "values": {"Size": format!("'M{d}'"), "D": format!("{d} mm"),
                           "Length": format!("{length} mm")}}));
        }
    }
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Size", "Length"], "closed": true, "parameters": ["D"],
            "default": "M5x20", "rows": rows}}),
    );
    doc.to_json()
}

/// The washer, its frame `under` on its lower face.
fn washer() -> String {
    let mut doc = bar(&[("D", "12 mm"), ("Length", "2 mm")]);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
            "mount": {"name": "under", "kind": "face", "joint": "revolute"}}}),
    );
    doc.to_json()
}

/// The library in memory: the screw, named by the pattern `ISO 4017
/// {config}`, and the washer.
struct Fasteners;

impl LinkResolver for Fasteners {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let (text, name, designation) = match request.component.as_str() {
            "screw" => (screw(), "Hex screw", "ISO 4017 {config}"),
            "washer" => (washer(), "Washer", ""),
            other => return Err(format!("the library has no {other}")),
        };
        Ok(LibrarySource {
            text,
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-fasteners".to_owned(),
            url: "https://example.org/fasteners.git".to_owned(),
            library_name: "Test fasteners".to_owned(),
            component: request.component.clone(),
            authors: vec!["Screw makers".to_owned()],
            path: format!("fasteners/{}.mitcad", request.component),
            name: name.to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: designation.to_owned(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn library(component: &str) -> Value {
    json!({"id": "test-fasteners", "url": "https://example.org/fasteners.git", "rev": V1,
           "component": component})
}

/// A design with the library, whose screws' sizes the mock measures.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    doc.set_link_resolver(Some(Arc::new(Fasteners)));
    doc
}

/// `doc` saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.kernel().measures.set(true);
    opened.set_link_resolver(Some(Arc::new(Fasteners)));
    opened.recompute();
    opened
}

/// Inserts the screw in the row `row` with the other fields of the command.
fn insert(doc: &mut Document<MockKernel>, row: &str, fields: Value) -> Value {
    let mut asked = fields;
    asked["cmd"] = json!("insert_component");
    asked["library"] = library("screw");
    asked["library"]["config"] = json!(row);
    command(doc, asked)
}

fn component(answer: &Value) -> ComponentUid {
    answer["component"].as_str().unwrap().parse().unwrap()
}

fn occurrence(answer: &Value) -> OccurrenceUid {
    answer["occurrence"].as_str().unwrap().parse().unwrap()
}

/// The component an occurrence places.
fn placed(doc: &Document<MockKernel>, occurrence: OccurrenceUid) -> ComponentUid {
    doc.assembly().occurrence(occurrence).unwrap().component
}

/// The component is named `name`, and its record, its body and the parts
/// list are those of the row `row`.
#[track_caller]
fn assert_named(doc: &Document<MockKernel>, component: ComponentUid, name: &str, row: &str) {
    let designation = format!("ISO 4017 {row}");
    let c = doc.assembly().component(component).unwrap();
    assert_eq!(c.name, name);
    let record = c.library.as_ref().unwrap();
    assert_eq!(record.designation, designation);
    assert_eq!(record.config.as_deref(), Some(row));
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    assert_eq!(doc.body_name(bodies[0]), designation);
    let list: Value = serde_json::from_str(
        &doc.query(&json!({"query": "parts_list"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert!(
        list["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["designation"] == json!(designation) && r["config"] == json!(row)),
        "{designation}: {list}"
    );
}

/// As [`assert_named`], and the body has the row's size (a part that has
/// options of its own: the mock keeps no size of one placed unchanged).
#[track_caller]
fn assert_sized(doc: &Document<MockKernel>, component: ComponentUid, name: &str, row: &str) {
    assert_named(doc, component, name, row);
    let (d, length) = row[1..].split_once('x').unwrap();
    let wanted: [f64; 3] = [d, d, length].map(|text| text.parse().unwrap());
    let bounds = doc
        .body_shape(doc.component_bodies(component)[0])
        .unwrap()
        .bounds
        .unwrap();
    for (i, size) in wanted.iter().enumerate() {
        let made = bounds.max[i] - bounds.min[i];
        assert!((made - size).abs() < 1e-6, "{row}: {made} along axis {i}");
    }
}

#[test]
fn a_screw_is_named_after_its_size_from_the_first_change_on() {
    // Placed unchanged in its row, with options left as they are, and with
    // its Size given.
    for given in [None, Some(json!({})), Some(json!({"Size": "'M6'"}))] {
        for by_row in [false, true] {
            let mut doc = design();
            let fields = given
                .as_ref()
                .map_or_else(|| json!({}), |values| json!({"parameters": values}));
            let mut at = component(&insert(&mut doc, "M6x20", fields));
            let mut row = "M6x20".to_owned();
            assert_named(&doc, at, "ISO 4017 M6x20", &row);
            for size in ["M8", "M10"] {
                // Addressed by the name it has now.
                let mut change = json!({"cmd": "set_component_parameters",
                                        "component": format!("ISO 4017 {row}")});
                let next = format!("{size}x20");
                if by_row {
                    change["config"] = json!(next);
                } else {
                    change["parameters"] = json!({"Size": format!("'{size}'")});
                }
                let depth = doc.undo_depth();
                let changed = component(&command(&mut doc, change));
                let name = format!("ISO 4017 {next}");
                assert_sized(&doc, changed, &name, &next);
                assert_eq!(doc.undo_depth(), depth + 1);
                doc.undo().unwrap();
                assert_named(&doc, at, &format!("ISO 4017 {row}"), &row);
                doc.redo().unwrap();
                assert_sized(&doc, changed, &name, &next);
                (at, row) = (changed, next);
            }
            let mut doc = reopened(&doc);
            assert_sized(&doc, at, "ISO 4017 M10x20", "M10x20");
            command(
                &mut doc,
                json!({"cmd": "set_component_parameters", "component": at,
                       "parameters": {"Size": "'M5'"}}),
            );
            assert_sized(&doc, at, "ISO 4017 M5x20", "M5x20");
        }
    }
}

#[test]
fn a_screw_bound_to_a_parameter_is_named_after_the_size_it_gives() {
    let mut doc = design();
    let pick = |doc: &mut Document<MockKernel>, size: &str| {
        command(
            doc,
            json!({"cmd": "set_parameter", "name": "Pick_Size",
                   "expression": format!("'{size}'")}),
        );
    };
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Pick_Size", "expression": "'M5'"}),
    );
    let bound = json!({"parameters": {"Size": "Pick_Size"}});
    let screw = component(&insert(&mut doc, "M5x40", bound.clone()));
    let mut named = bound;
    named["name"] = json!("My screw");
    let mine = component(&insert(&mut doc, "M5x40", named));
    assert_ne!(screw, mine);
    // One that no parameter sizes has the name M8 would give.
    let other = component(&insert(&mut doc, "M8x40", json!({"parameters": {}})));
    assert_sized(&doc, screw, "ISO 4017 M5x40", "M5x40");

    let depth = doc.undo_depth();
    pick(&mut doc, "M8");
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_sized(&doc, screw, "ISO 4017 M8x40 (1)", "M8x40");
    assert_sized(&doc, mine, "My screw", "M8x40");
    assert_sized(&doc, other, "ISO 4017 M8x40", "M8x40");
    doc.undo().unwrap();
    assert_sized(&doc, screw, "ISO 4017 M5x40", "M5x40");
    assert_sized(&doc, mine, "My screw", "M5x40");
    doc.redo().unwrap();
    assert_sized(&doc, screw, "ISO 4017 M8x40 (1)", "M8x40");

    let mut doc = reopened(&doc);
    pick(&mut doc, "M10");
    assert_sized(&doc, screw, "ISO 4017 M10x40", "M10x40");
    assert_sized(&doc, mine, "My screw", "M10x40");
    assert_sized(&doc, other, "ISO 4017 M8x40", "M8x40");
    for component in [screw, mine] {
        let options = doc.component_options(component).unwrap();
        assert_eq!(options.parameters["Size"], "Pick_Size");
        assert!(options.bound.contains("Size"));
    }

    // A size its table does not have: the part fails and keeps its name
    // and record, which the next size it has is compared with.
    pick(&mut doc, "M7");
    let c = doc.assembly().component(screw).unwrap();
    assert_eq!(c.name, "ISO 4017 M10x40");
    assert_eq!(c.library.as_ref().unwrap().designation, "ISO 4017 M10x40");
    pick(&mut doc, "M6");
    assert_sized(&doc, screw, "ISO 4017 M6x40", "M6x40");
}

#[test]
fn every_place_of_a_screw_follows_and_one_place_leaves_the_others() {
    let mut doc = design();
    let inserted = insert(&mut doc, "M6x20", json!({}));
    let screw = component(&inserted);
    let first = occurrence(&inserted);
    let second = occurrence(&command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first.to_string(),
               "transform": {"translation": [0.0, 50.0, 0.0]}}),
    ));
    let washer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library("washer"),
               "mount": {"frame": "under",
                         "at": {"occurrence": first.to_string(), "frame": "head"}}}),
    );
    let joint: FeatureUid = washer["joint"].as_str().unwrap().parse().unwrap();
    let washer = occurrence(&washer);
    // Another screw has the name the next size gives.
    let owner = component(&insert(&mut doc, "M10x20", json!({})));
    // The screws stay where they are, the washer on the first one's end.
    let stands = |doc: &Document<MockKernel>, length: f64| {
        let at = |o: OccurrenceUid| doc.placement(o).unwrap().apply_point([0.0; 3]);
        for (o, wanted) in [
            (first, [0.0; 3]),
            (second, [0.0, 50.0, 0.0]),
            (washer, [0.0, 0.0, length]),
        ] {
            let place = at(o);
            assert!(
                (0..3).all(|i| (place[i] - wanted[i]).abs() < 1e-6),
                "{o}: {place:?}, expected {wanted:?}"
            );
        }
        assert!(doc.status(joint).is_some_and(|s| s.is_ok()));
    };
    stands(&doc, 20.0);

    // The first change of the whole component, then a later one.
    let changed = component(&command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": screw,
               "parameters": {"Size": "'M10'"}}),
    ));
    assert_sized(&doc, changed, "ISO 4017 M10x20 (1)", "M10x20");
    assert_named(&doc, owner, "ISO 4017 M10x20", "M10x20");
    assert_eq!([first, second].map(|o| placed(&doc, o)), [changed; 2]);
    stands(&doc, 20.0);
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": changed, "config": "M8x40"}),
    );
    assert_sized(&doc, changed, "ISO 4017 M8x40", "M8x40");
    assert_eq!([first, second].map(|o| placed(&doc, o)), [changed; 2]);
    stands(&doc, 40.0);
    doc.undo().unwrap();
    doc.undo().unwrap();
    assert_named(&doc, screw, "ISO 4017 M6x20", "M6x20");
    stands(&doc, 20.0);

    // One place alone, for the first time and again.
    for (size, name) in [("M10", "ISO 4017 M10x20 (1)"), ("M8", "ISO 4017 M8x20")] {
        command(
            &mut doc,
            json!({"cmd": "set_component_parameters", "occurrence": second.to_string(),
                   "parameters": {"Size": format!("'{size}'")}}),
        );
        assert_sized(&doc, placed(&doc, second), name, &format!("{size}x20"));
        assert_eq!(placed(&doc, first), screw);
        assert_named(&doc, screw, "ISO 4017 M6x20", "M6x20");
        assert_named(&doc, owner, "ISO 4017 M10x20", "M10x20");
        stands(&doc, 20.0);
    }

    // A name the user typed stays, also when the one place it has is named.
    for by_place in [false, true] {
        let mine = insert(&mut doc, "M5x20", json!({"name": "My screw"}));
        let mut change = json!({"cmd": "set_component_parameters", "parameters": {"Size": "'M6'"}});
        if by_place {
            change["occurrence"] = json!(occurrence(&mine).to_string());
        } else {
            change["component"] = json!("My screw");
        }
        let changed = component(&command(&mut doc, change));
        assert_sized(&doc, changed, "My screw", "M6x20");
        assert_eq!(placed(&doc, occurrence(&mine)), changed);
        assert!(!doc.assembly().exists(component(&mine)));
        doc.undo().unwrap();
        doc.undo().unwrap();
    }
}
