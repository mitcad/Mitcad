// SPDX-License-Identifier: MIT
//! Regions of 2D drafting (mitcad#5218) through the JSON commands:
//! `drafting_boundary` around a point in a frame with an island,
//! `drafting_region` of two circles, `drafting_region_boolean`'s
//! subtract, union and an empty intersection, each one undo step; the
//! command line's Region and Subtract; a region written to DXF as R2000
//! and as R2018 (its body in the data storage section, mitcad#5251,
//! mitcad#5369) and read back from both.

use std::f64::consts::PI;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::read_file;
use mitcad_model::drafting::entity::EntityKind;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn line_input(doc: &mut Document<MockKernel>, input: Value) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
    )
}

/// The model space's entities of a DXF type.
fn of_type(doc: &Document<MockKernel>, kind: &str) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == kind)
        .cloned()
        .collect()
}

fn handles(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h.as_str().unwrap().to_owned())
        .collect()
}

/// A drawing with a frame of four lines (0..100 by 0..60), a circle in it
/// and two circles apart.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "LINE", "start": [100, 0], "end": [100, 60]},
            {"type": "LINE", "start": [100, 60], "end": [0, 60]},
            {"type": "LINE", "start": [0, 60], "end": [0, 0]},
            {"type": "CIRCLE", "center": [50, 30], "radius": 10},
            {"type": "CIRCLE", "center": [300, 0], "radius": 20},
            {"type": "CIRCLE", "center": [300, 0], "radius": 5}
        ]}),
    );
    doc
}

#[test]
fn boundary_makes_regions_around_a_point_as_one_undo_step() {
    let mut doc = design();
    let before = undo_label(&doc);
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_boundary", "drawing": "D1", "points": [[10, 10]],
               "object_type": "region"}),
    );
    assert_eq!(handles(&made["handles"]).len(), 2, "{made}");
    assert_ne!(undo_label(&doc), before);
    assert_eq!(of_type(&doc, "REGION").len(), 2);
    // Polylines, the island left out.
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_boundary", "drawing": "D1", "points": [[10, 10]],
               "islands": false}),
    );
    assert_eq!(handles(&made["handles"]).len(), 1, "{made}");
    // A point outside every closed area: refused, said in words.
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_boundary", "drawing": "D1", "points": [[500, 500]]}),
    );
    assert!(why.contains("not inside an area"), "{why}");
}

#[test]
fn region_and_the_booleans_as_json() {
    let mut doc = design();
    let circles: Vec<String> = of_type(&doc, "CIRCLE")
        .iter()
        .filter(|c| c["center"][0].as_f64() == Some(300.0))
        .map(|c| c["handle"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(circles.len(), 2);
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_region", "drawing": "D1", "handles": circles}),
    );
    let regions = handles(&made["handles"]);
    assert_eq!(regions.len(), 2, "{made}");
    assert_eq!(made["not_closed"], 0);
    assert_eq!(handles(&made["erased"]).len(), 2);
    // Which region is the big one: the first made is the first circle's.
    let (big, small) = (regions[0].clone(), regions[1].clone());
    let empty = refused(
        &mut doc,
        json!({"cmd": "drafting_region_boolean", "drawing": "D1", "operation": "subtract",
               "handles": [small], "subtract": [big]}),
    );
    assert!(empty.contains("Nothing is left"), "{empty}");
    let before = undo_label(&doc);
    let result = command(
        &mut doc,
        json!({"cmd": "drafting_region_boolean", "drawing": "D1", "operation": "subtract",
               "handles": [big], "subtract": [small]}),
    );
    assert_ne!(undo_label(&doc), before);
    assert_eq!(result["handle"], json!(big));
    let area = result["area"].as_f64().unwrap();
    assert!((area - PI * (400.0 - 25.0)).abs() < 1e-6, "{result}");
    assert_eq!(of_type(&doc, "REGION").len(), 1);
    // A line is no region.
    let line = of_type(&doc, "LINE")[0]["handle"].clone();
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_region_boolean", "drawing": "D1", "operation": "union",
               "handles": [big, line]}),
    );
    assert!(why.contains("Only regions"), "{why}");
}

#[test]
fn region_and_subtract_on_the_command_line() {
    let mut doc = design();
    let circles: Vec<String> = of_type(&doc, "CIRCLE")
        .iter()
        .filter(|c| c["center"][0].as_f64() == Some(300.0))
        .map(|c| c["handle"].as_str().unwrap().to_owned())
        .collect();
    let r = line_input(&mut doc, json!({"input": "text", "text": "reg"}));
    assert_eq!(r["command"], "region", "{r}");
    let before = undo_label(&doc);
    line_input(&mut doc, json!({"input": "selection", "handles": circles}));
    assert_ne!(undo_label(&doc), before, "Region is one undo step");
    let regions: Vec<String> = of_type(&doc, "REGION")
        .iter()
        .map(|r| r["handle"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(regions.len(), 2);
    let r = line_input(&mut doc, json!({"input": "text", "text": "su"}));
    assert_eq!(r["command"], "subtract", "{r}");
    line_input(
        &mut doc,
        json!({"input": "selection", "handles": [regions[0]]}),
    );
    line_input(
        &mut doc,
        json!({"input": "selection", "handles": [regions[1]]}),
    );
    assert_eq!(of_type(&doc, "REGION").len(), 1);
}

#[test]
fn a_region_is_written_as_r2000_and_as_r2018_and_read_back() {
    let mut doc = design();
    let made = command(
        &mut doc,
        json!({"cmd": "drafting_boundary", "drawing": "D1", "points": [[10, 10]],
               "object_type": "region", "islands": false}),
    );
    assert_eq!(handles(&made["handles"]).len(), 1);
    let dir = unique_temp_dir("drafting-region-5218");
    let old = dir.join("r2000.dxf");
    let exported = command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1",
               "path": old.to_str().unwrap(), "version": "r2000"}),
    );
    assert_eq!(exported["version"], "AC1015", "{exported}");
    let back = read_file(&old).unwrap();
    assert!(back.defects.is_empty(), "{:?}", back.defects);
    let region = back
        .drafting
        .model
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Region(r) => Some(r.clone()),
            _ => None,
        })
        .expect("the region read back");
    assert!((region.area() - 6000.0).abs() < 1e-6);
    let new = dir.join("r2018.dxf");
    let exported = command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1",
               "path": new.to_str().unwrap(), "version": "r2018"}),
    );
    assert_eq!(exported["version"], "AC1032", "{exported}");
    // Written, not left out: no note on regions.
    let notes = exported["notes"].to_string();
    assert!(!notes.contains("region"), "{notes}");
    // Read back from the data storage section with its area.
    let back = read_file(&new).unwrap();
    assert!(back.defects.is_empty(), "{:?}", back.defects);
    assert!(back.unread_regions.is_empty());
    let region = back
        .drafting
        .model
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Region(r) => Some(r.clone()),
            _ => None,
        })
        .expect("the region read back from R2018");
    assert!((region.area() - 6000.0).abs() < 1e-6);
    assert!(!region.stored.is_empty(), "its body from the data storage");
    let text = std::fs::read_to_string(&new).unwrap();
    assert!(text.contains("\nACDSDATA\n"));
}
