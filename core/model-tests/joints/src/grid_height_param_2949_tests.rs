// SPDX-License-Identifier: MIT
//! A grid mount frame's free height as a value of the design's parameters
//! (mitcad#2949, after mitcad#2912 and mitcad#2691), with the mock kernel:
//! a case whose grid's `height` is `Units * 7 mm` refuses a bin taller
//! than that and takes it once `Units` grows; a height that comes to 0
//! fails the frame in words.
//!
//! The mock's blocks are boxes from their sketch's corner: a bin 42 x 42 x
//! 63 with its foot in the middle of its bottom reaches 63 mm above it.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let text = query.to_string();
    match doc.query(&text) {
        Ok(answer) => serde_json::from_str(&answer).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(e) => e.to_string(),
    }
}

/// A number of an answer, near `expected`.
fn assert_mm(value: &Value, expected: f64) {
    let got = value
        .as_f64()
        .unwrap_or_else(|| panic!("{value} is no number, {expected} mm expected"));
    assert!((got - expected).abs() < 1e-6, "{got} != {expected}");
}

/// A box `size` from `corner` in the active component.
fn block_at(doc: &mut Document<MockKernel>, corner: [f64; 2], size: [f64; 3]) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, corner, &num(size[0]), &num(size[1]))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], size[2], "new_body", &[]), None)
        .unwrap();
}

/// A joint origin on a fixed plane with a mount; its uid.
fn frame(doc: &mut Document<MockKernel>, origin: Vec3, normal: Vec3, mount: Value) -> Value {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": origin, "normal": normal, "x_axis": [1, 0, 0]},
            "mount": mount}}),
    )["uid"]
        .clone()
}

/// A component `name` placed in the root at `at`: a plate 126 x 84 x 5
/// with a 3 x 2 grid of 42 mm on its top, the grid's own mount fields
/// added from `extra`; the root active again. The grid's uid.
fn grid_component(doc: &mut Document<MockKernel>, name: &str, at: Vec3, extra: Value) -> Value {
    doc.create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    block_at(doc, [0.0, 0.0], [126.0, 84.0, 5.0]);
    let mut grid = json!({"name": "grid", "kind": "grid", "pitch": [42, 42], "cells": [3, 2]});
    if let (Value::Object(grid), Value::Object(extra)) = (&mut grid, extra) {
        grid.extend(extra);
    }
    let uid = frame(doc, [0.0, 0.0, 5.0], [0.0, 0.0, 1.0], grid);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    uid
}

/// A 1 x 1 bin `height` tall, its foot in the middle of its bottom.
fn bin(height: f64) -> String {
    let mut doc = Document::new(MockKernel::default());
    block_at(&mut doc, [0.0, 0.0], [42.0, 42.0, height]);
    frame(
        &mut doc,
        [21.0, 21.0, 0.0],
        [0.0, 0.0, -1.0],
        json!({"name": "foot", "kind": "foot", "footprint": [1, 1], "pitch": [42, 42]}),
    );
    doc.to_json()
}

/// The library in memory: a design and a name per component.
struct Parts {
    designs: BTreeMap<String, (String, String)>,
}

impl LinkResolver for Parts {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let (name, text) = self
            .designs
            .get(&request.component)
            .cloned()
            .ok_or_else(|| format!("the library has no {}", request.component))?;
        Ok(LibrarySource {
            text,
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-grid-height-param".to_owned(),
            url: "https://example.org/grid-height-param.git".to_owned(),
            library_name: "Test grid height parameter".to_owned(),
            component: request.component.clone(),
            authors: vec!["Mount makers".to_owned()],
            path: format!("parts/{}.mitcad", request.component),
            name,
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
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

/// Bins 21 and 63 mm tall.
fn library() -> Arc<Parts> {
    let mut designs = BTreeMap::new();
    designs.insert("bin3".to_owned(), ("Bin 1x1x3".to_owned(), bin(21.0)));
    designs.insert("bin9".to_owned(), ("Bin 1x1x9".to_owned(), bin(63.0)));
    Arc::new(Parts { designs })
}

fn library_part(component: &str) -> Value {
    json!({"id": "test-grid-height-param", "url": "https://example.org/grid-height-param.git",
           "rev": V1, "component": component})
}

fn on(occurrence: &str, grid: &Value, point: Value) -> Value {
    json!({"occurrence": occurrence, "geometry": grid, "point": point})
}

/// The `mount_frames` entry of `occurrence`'s grid.
fn listed_grid(doc: &Document<MockKernel>, occurrence: &str) -> Value {
    let listed = query(
        doc,
        json!({"query": "mount_frames", "occurrence": occurrence}),
    );
    listed["frames"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "grid")
        .cloned()
        .unwrap_or_else(|| panic!("no grid in {listed}"))
}

fn set(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "expression": expression}),
    );
}

#[test]
fn a_grids_free_height_follows_its_parameter() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library()));
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Units", "expression": "6", "unit": ""}),
    );
    let grid = grid_component(
        &mut doc,
        "Case",
        [0.0; 3],
        json!({"height": "Units * 7 mm"}),
    );
    assert_mm(&listed_grid(&doc, "Case:1")["height"], 42.0);

    // 63 mm do not fit under 6 units of 7 mm; the document is as it was.
    let before = doc.to_json();
    let error = refused(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("bin9"),
               "mount": {"at": on("Case:1", &grid, json!([21, 21, 5]))}}),
    );
    assert!(
        error.contains("Bin 1x1x9 is 63 mm tall; Case:1's grid has room for 42 mm"),
        "{error}"
    );
    assert_eq!(doc.to_json(), before);

    // Ten units: the frame and the placement take the new height.
    set(&mut doc, "Units", "10");
    assert_mm(&listed_grid(&doc, "Case:1")["height"], 70.0);
    let tall = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("bin9"),
               "mount": {"at": on("Case:1", &grid, json!([21, 21, 5]))}}),
    );
    assert_eq!(tall["mount"]["grid"]["cell"], json!([0, 0]));
    assert_mm(&tall["mount"]["grid"]["height"], 70.0);
    assert_mm(&tall["mount"]["grid"]["part_height"], 63.0);

    // Four units: the placed bin stays; the preview of another refuses it
    // with the new height, and a short bin still fits.
    set(&mut doc, "Units", "4");
    assert_mm(&listed_grid(&doc, "Case:1")["height"], 28.0);
    let preview = query(
        &doc,
        json!({"query": "mount_preview", "library": library_part("bin9"),
               "mount": {"at": on("Case:1", &grid, json!([63, 21, 5]))}}),
    );
    let problem = preview["problems"][0].as_str().unwrap_or_default();
    assert!(
        problem.contains("Bin 1x1x9 is 63 mm tall; Case:1's grid has room for 28 mm"),
        "{preview}"
    );
    let short = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library_part("bin3"),
               "mount": {"at": on("Case:1", &grid, json!([63, 21, 5]))}}),
    );
    assert_mm(&short["mount"]["grid"]["height"], 28.0);
    assert_mm(&short["mount"]["grid"]["part_height"], 21.0);

    // A height that comes to 0 fails the frame in words; the grid is not
    // listed until it is a length again.
    set(&mut doc, "Units", "0");
    let uid: FeatureUid = grid.as_str().unwrap().parse().unwrap();
    let error = doc
        .status(uid)
        .and_then(|s| s.error())
        .unwrap_or_default()
        .to_owned();
    assert!(
        error.contains("mount: the height is a length above 0"),
        "{error}"
    );
    set(&mut doc, "Units", "6");
    assert!(doc.status(uid).unwrap().is_ok());
    assert_mm(&listed_grid(&doc, "Case:1")["height"], 42.0);
}
