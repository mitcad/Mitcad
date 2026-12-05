// SPDX-License-Identifier: MIT
//! A body's or a sketch's row's Selectable (mitcad#3244, GitHub
//! mitcad/Mitcad#830): `set_selectable` keeps the bodies and sketches the
//! view does not pick as display state, each in one occurrence, one undo
//! step that changes no light bulb and no geometry; the design keeps them
//! when it is saved and opened; the sketch tools' body geometry
//! (`plane_geometry`) leaves such a body out in that occurrence only.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn document(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))
}

/// The `document` query's `display.unselectable`, as a set of entries.
fn unselectable(doc: &Document<MockKernel>) -> BTreeSet<String> {
    document(doc)["display"]
        .get("unselectable")
        .and_then(Value::as_array)
        .map(|items| items.iter().map(Value::to_string).collect())
        .unwrap_or_default()
}

fn entries(items: &[Value]) -> BTreeSet<String> {
    items.iter().map(Value::to_string).collect()
}

/// The bodies' own light bulbs and names: (uid, name, visible).
fn bodies(doc: &Document<MockKernel>) -> Vec<(String, String, bool)> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["uid"].as_str().unwrap().to_owned(),
                b["name"].as_str().unwrap_or_default().to_owned(),
                b.get("visible").and_then(Value::as_bool).unwrap_or(true),
            )
        })
        .collect()
}

/// The sketches' light bulbs: (uid, visible), in timeline order.
fn sketch_bulbs(doc: &Document<MockKernel>) -> Vec<(String, bool)> {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["type"] == "sketch")
        .map(|f| {
            (
                f["uid"].as_str().unwrap().to_owned(),
                f["visible"].as_bool().unwrap(),
            )
        })
        .collect()
}

fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    opened
}

/// Two boxes (F1.b0, F2.b0) and two sketches (F3, F4), all shown.
fn two_bodies_two_sketches() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for i in 0..2 {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
                   "corner": [i * 30, 0], "length": 20, "width": 20, "height": 10,
                   "operation": "new_body"}}),
        );
    }
    for i in 0..2 {
        command(&mut doc, json!({"cmd": "sketch.create"}));
        command(
            &mut doc,
            json!({"cmd": "sketch.add_rectangle", "sketch": format!("F{}", i + 3),
                   "corner": [i * 50, 40], "width": 40, "height": 20}),
        );
    }
    doc
}

#[test]
fn selectable_is_display_state_kept_with_undo_and_in_the_file() {
    let mut doc = two_bodies_two_sketches();
    let body_bulbs = bodies(&doc);
    let bulbs = sketch_bulbs(&doc);
    let name = body_bulbs[0].1.clone();
    assert!(unselectable(&doc).is_empty());
    assert_eq!(document(&doc)["display"].get("unselectable"), None);

    // One of the two bodies left out of the view's picks: one undo step,
    // no light bulb changes.
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "body": "F1.b0", "selectable": false}),
    );
    assert_eq!(
        document(&doc)["undo"],
        json!(format!("Make {name} Unselectable"))
    );
    assert_eq!(unselectable(&doc), entries(&[json!({"body": "F1.b0"})]));
    assert_eq!(bodies(&doc), body_bulbs, "no light bulb changes");
    let depth = document(&doc)["undo_depth"].clone();

    // Again: nothing changes, no undo step.
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "body": "F1.b0", "occurrence": "", "selectable": false}),
    );
    assert_eq!(document(&doc)["undo_depth"], depth);

    // One of the two sketches too.
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "sketch": "F3", "selectable": false}),
    );
    assert_eq!(document(&doc)["undo"], json!("Make Sketch1 Unselectable"));
    let both = entries(&[json!({"body": "F1.b0"}), json!({"sketch": "F3"})]);
    assert_eq!(unselectable(&doc), both);
    assert_eq!(sketch_bulbs(&doc), bulbs, "no light bulb changes");

    // Saved and opened: the same two, the light bulbs as they were.
    let opened = reopened(&doc);
    assert_eq!(unselectable(&opened), both);
    assert_eq!(bodies(&opened), body_bulbs);
    assert_eq!(sketch_bulbs(&opened), bulbs);

    // Selectable again: the body leaves the list.
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "body": "F1.b0", "selectable": true}),
    );
    assert_eq!(
        document(&doc)["undo"],
        json!(format!("Make {name} Selectable"))
    );
    assert_eq!(unselectable(&doc), entries(&[json!({"sketch": "F3"})]));

    // Undo and Redo take the steps back and again.
    doc.undo();
    assert_eq!(unselectable(&doc), both);
    doc.redo();
    assert_eq!(unselectable(&doc), entries(&[json!({"sketch": "F3"})]));
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "sketch": "F3", "selectable": true}),
    );
    assert!(unselectable(&doc).is_empty());
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(file.get("display"), None, "nothing left in the file");
}

#[test]
fn what_is_not_a_body_or_a_sketch_there_is_refused() {
    let mut doc = two_bodies_two_sketches();
    for wrong in [
        json!({"cmd": "set_selectable", "selectable": false}),
        json!({"cmd": "set_selectable", "body": "F1.b0", "sketch": "F3", "selectable": false}),
        json!({"cmd": "set_selectable", "body": "F9.b0", "selectable": false}),
        json!({"cmd": "set_selectable", "sketch": "F1", "selectable": false}),
        json!({"cmd": "set_selectable", "sketch": "F9", "selectable": false}),
        json!({"cmd": "set_selectable", "body": "F1.b0", "occurrence": "O7", "selectable": false}),
        json!({"cmd": "set_selectable", "body": "F1.b0", "occurrence": "Bolt", "selectable": false}),
    ] {
        let error = refused(&mut doc, wrong.clone());
        assert!(!error.is_empty(), "{wrong}");
    }
    assert!(unselectable(&doc).is_empty());
}

/// The bodies and occurrences an answer of `plane_geometry` lists items of.
fn seen(doc: &Document<MockKernel>, sketch: &str) -> BTreeSet<(String, String)> {
    query(
        doc,
        json!({"query": "plane_geometry", "sketch": sketch, "out_of_plane": true}),
    )
    .as_array()
    .unwrap()
    .iter()
    .map(|i| {
        (
            i["body"].as_str().unwrap().to_owned(),
            i.get("occurrence")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        )
    })
    .collect()
}

fn plane_geometry_key(doc: &Document<MockKernel>, sketch: &str) -> String {
    let answer = query(
        doc,
        json!({"query": "plane_geometry_key", "sketch": sketch}),
    );
    answer["key"]
        .as_str()
        .unwrap_or_else(|| panic!("{answer}"))
        .to_owned()
}

#[test]
fn one_occurrence_unselectable_leaves_the_other_one_selectable() {
    // A:1 (O1) with Body F2.b0 from Sketch F1, copied as A:2 100 mm along
    // X; a sketch in the root on XY sees the body at both occurrences.
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "create_component", "name": "A"}));
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 20, "height": 20}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "Root"}),
    );
    let copy = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "O1",
               "transform": [[1, 0, 0, 100], [0, 1, 0, 0], [0, 0, 1, 0]]}),
    );
    let other = copy["occurrence"].as_str().unwrap().to_owned();
    assert_ne!(other, "O1");
    let sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    // Every named edge of a body is this line on XY to the mock kernel.
    doc.kernel().curves.borrow_mut().push(Curve3::Line {
        start: [0.0, 0.0, 0.0],
        end: [10.0, 0.0, 0.0],
    });
    let both: BTreeSet<(String, String)> = [
        ("F2.b0".to_owned(), "O1".to_owned()),
        ("F2.b0".to_owned(), other.clone()),
    ]
    .into();
    assert_eq!(seen(&doc, &sketch), both);
    let key = plane_geometry_key(&doc, &sketch);

    // A:1's body unselectable: the sketch tools see it at A:2 only, and
    // the key changes.
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "body": "F2.b0", "occurrence": "O1", "selectable": false}),
    );
    assert_eq!(
        unselectable(&doc),
        entries(&[json!({"body": "F2.b0", "occurrence": "O1"})])
    );
    assert_eq!(
        seen(&doc, &sketch),
        BTreeSet::from([("F2.b0".to_owned(), other.clone())])
    );
    assert_ne!(plane_geometry_key(&doc, &sketch), key);

    // The sketch in A:2 too: A:1's stays selectable.
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "sketch": "F1", "occurrence": other, "selectable": false}),
    );
    assert_eq!(
        unselectable(&doc),
        entries(&[
            json!({"body": "F2.b0", "occurrence": "O1"}),
            json!({"sketch": "F1", "occurrence": other}),
        ])
    );

    // Selectable again: both seen, the key as before.
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "body": "F2.b0", "occurrence": "O1", "selectable": true}),
    );
    assert_eq!(seen(&doc, &sketch), both);
    assert_eq!(plane_geometry_key(&doc, &sketch), key);

    // A:2 deleted: its entry is no longer reported.
    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": other}),
    );
    assert!(unselectable(&doc).is_empty());
}
