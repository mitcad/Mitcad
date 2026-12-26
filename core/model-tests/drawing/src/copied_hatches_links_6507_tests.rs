// SPDX-License-Identifier: MIT
//! The drawing of a copied component has its hatch choices and its links
//! between views on the copy (mitcad#6507), with the mock kernel: a
//! component with a drawing of the block placed in it, one hatch choice
//! for the block's body, one for its occurrence, and a linked leader to an
//! edge of it. Copied by Paste New and by Make Unique, the copy's drawing
//! names the copy's block, and the original's drawing is as it was.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The vertical edge at the block's front left corner.
fn corner_edge(block: FeatureUid) -> String {
    format!("E{{{block}:side0|{block}:side3}}")
}

/// A component's block: its occurrence there and its feature.
fn block_of(doc: &Doc, component: ComponentUid) -> (OccurrenceUid, FeatureUid) {
    let placed = &doc.assembly().occurrences;
    let inside = placed.iter().find(|o| o.parent == component).unwrap();
    let feature = doc
        .features()
        .find(|f| f.component == inside.component)
        .unwrap();
    (inside.uid, feature.uid)
}

/// The first sheet of a component's only drawing as the design keeps it,
/// and the drawing's id.
fn sheet_of(doc: &Doc, component: ComponentUid) -> (Value, Value) {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let drawings = file["drawings"].as_array().unwrap();
    let mut own = drawings
        .iter()
        .filter(|d| d["component"] == json!(component));
    let drawing = own.next().unwrap_or_else(|| panic!("no drawing: {file}"));
    assert!(own.next().is_none(), "one drawing each");
    (drawing["sheets"][0].clone(), drawing["uid"].clone())
}

/// Asserts that a component's drawing has its hatch choices and its leader
/// on the component's own block; where the leader's ends are on the sheet.
#[track_caller]
fn check_drawing(doc: &Doc, component: ComponentUid) -> Value {
    let (at, block) = block_of(doc, component);
    let body = format!("{block}.b0");
    let (sheet, drawing) = sheet_of(doc, component);
    let hatches = &sheet["hatches"];
    assert_eq!(hatches.as_array().map(Vec::len), Some(2), "{hatches}");
    assert_eq!(hatches[0]["body"], json!(body), "{hatches}");
    assert_eq!(hatches[0]["occurrence"], json!(at), "{hatches}");
    assert_eq!(hatches[0]["spacing"], json!(4.0), "{hatches}");
    assert_eq!(hatches[1].get("body"), None, "{hatches}");
    assert_eq!(hatches[1]["occurrence"], json!(at), "{hatches}");
    assert_eq!(hatches[1]["sectioned"], json!(false), "{hatches}");

    let listed = query(
        doc,
        json!({"query": "drawing_links", "drawing": drawing, "sheet": 0}),
    );
    let links = listed["links"].as_array().unwrap();
    assert_eq!(links.len(), 1, "{listed}");
    let kept = sheet["links"].to_string();
    for name in [
        format!("\"{body}\""),
        format!("\"{at}\""),
        corner_edge(block),
    ] {
        assert!(kept.contains(&name), "{name} in {kept}");
    }
    let ends = links[0]["ends"].clone();
    assert!(ends[0].is_array() && ends[1].is_array(), "{listed}");
    ends
}

/// The Unit, a component with the Block placed in it and a drawing of its
/// own; the Unit's component and occurrence.
fn unit() -> (Doc, ComponentUid, OccurrenceUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().lists_geometry.set(true);
    let (unit, placed) = doc
        .create_component(Some("Unit"), Transform::IDENTITY, true)
        .unwrap();
    doc.create_component(
        Some("Block"),
        Transform::translation([10.0, 0.0, 0.0]),
        true,
    )
    .unwrap();
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
            "length": 40, "width": 30, "height": 20, "operation": "new_body"}}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (at, block) = block_of(&doc, unit);
    let body = format!("{block}.b0");
    run(
        &mut doc,
        json!({"cmd": "add_drawing", "component": unit.to_string(), "size": "A3"}),
    );
    let (_, drawing) = sheet_of(&doc, unit);
    run(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": drawing, "type": "base",
               "direction": "front", "at": [100, 120], "scale": "1:1"}),
    );
    run(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": drawing, "view": 1, "body": body,
               "occurrence": at, "spacing": 4}),
    );
    run(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": drawing, "view": 1, "occurrence": at,
               "sectioned": false}),
    );
    run(
        &mut doc,
        json!({"cmd": "add_drawing_link", "drawing": drawing, "sheet": 0, "type": "leader",
               "first": {"view": 1, "pick": {"body": body, "occurrence": at,
                                             "edge": corner_edge(block)}},
               "second": {"at": [200, 200]}, "text": "Grain up"}),
    );
    (doc, unit, placed)
}

#[test]
fn a_pasted_component_s_drawing_has_its_hatches_and_links_on_the_copy() {
    let (mut doc, unit, placed) = unit();
    let ends = check_drawing(&doc, unit);
    let (was, _) = sheet_of(&doc, unit);
    let (copy, _) = doc.paste_new(placed, None).unwrap();
    assert_ne!(block_of(&doc, copy), block_of(&doc, unit));
    assert_eq!(check_drawing(&doc, copy), ends);
    assert_eq!(sheet_of(&doc, unit).0, was, "the original's sheet");
}

#[test]
fn a_unique_component_s_drawing_has_its_hatches_and_links_on_the_copy() {
    let (mut doc, unit, placed) = unit();
    let aside = Transform::translation([500.0, 0.0, 0.0]);
    doc.copy_occurrence(placed, Some(aside)).unwrap();
    let ends = check_drawing(&doc, unit);
    let (was, _) = sheet_of(&doc, unit);
    let (copy, _) = doc.make_unique(placed).unwrap();
    assert_ne!(block_of(&doc, copy), block_of(&doc, unit));
    assert_eq!(check_drawing(&doc, copy), ends);
    assert_eq!(sheet_of(&doc, unit).0, was, "the original's sheet");
}
