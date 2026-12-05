// SPDX-License-Identifier: MIT
//! A component row's Selectable (mitcad#3292, GitHub mitcad/Mitcad#1059)
//! with the mock kernel: `set_selectable` of a whole occurrence (neither a
//! body nor a sketch) leaves everything it places out of the view's picks,
//! the occurrences inside it too, in that occurrence alone; one undo step,
//! kept in the design file; an entry inside it cannot bring a nested part
//! back while the occurrence is out. The sketch tools' body geometry
//! (`plane_geometry`) shows which placements are left out.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const SQUARE: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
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

/// The bodies and occurrence paths an answer of `plane_geometry` lists
/// items of: what the sketch tools may pick.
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

/// A sketch and a 10 mm extrusion of its 20 mm square in the active
/// component.
fn block(doc: &mut Document<MockKernel>) {
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
               "width": 20, "height": 20}),
    );
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": SQUARE}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
}

#[test]
fn an_occurrence_leaves_its_contents_out_and_its_sibling_in() {
    // Outer:1 (O1) with Body F2.b0, and inside it Inner:1 (O2) with Body
    // F4.b0; Outer copied as Outer:2 100 mm along X, Inner placed in it
    // too. A sketch in the root sees the four placed bodies.
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Outer"}),
    );
    block(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Inner"}),
    );
    block(&mut doc);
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
    let all = seen(&doc, &sketch);
    let pair = |body: &str, path: &str| (body.to_owned(), path.to_owned());
    let in_other: BTreeSet<(String, String)> =
        [pair("F2.b0", &other), pair("F4.b0", &format!("{other}/O2"))].into();
    let in_first: BTreeSet<(String, String)> = [pair("F2.b0", "O1"), pair("F4.b0", "O1/O2")].into();
    assert_eq!(
        all,
        in_first.union(&in_other).cloned().collect::<BTreeSet<_>>(),
        "every placement seen at first"
    );
    assert!(unselectable(&doc).is_empty());

    // Outer:1 alone: its body and Inner's in it are left out, Outer:2's
    // stay; one undo step named after the occurrence.
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "occurrence": "O1", "selectable": false}),
    );
    assert_eq!(document(&doc)["undo"], json!("Make Outer:1 Unselectable"));
    assert_eq!(unselectable(&doc), entries(&[json!({"occurrence": "O1"})]));
    assert_eq!(seen(&doc, &sketch), in_other);
    let depth = document(&doc)["undo_depth"].clone();
    // Again: nothing changes, no undo step.
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "occurrence": "O1", "selectable": false}),
    );
    assert_eq!(document(&doc)["undo_depth"], depth);

    // Saved and opened: the same entry, the same placements left out.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(
        unselectable(&opened),
        entries(&[json!({"occurrence": "O1"})])
    );

    // Inner inside Outer:1 turned off and on again: still out while its
    // parent occurrence is.
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "occurrence": "O1/O2", "selectable": false}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "occurrence": "O1/O2", "selectable": true}),
    );
    assert_eq!(seen(&doc, &sketch), in_other);

    // Inner out inside Outer:1, Outer:1 selectable again: Outer:1's own
    // body is seen again, its Inner still out; Outer:2 as it was.
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "occurrence": "O1/O2", "selectable": false}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "occurrence": "O1", "selectable": true}),
    );
    assert_eq!(document(&doc)["undo"], json!("Make Outer:1 Selectable"));
    let mut expected = in_other.clone();
    expected.insert(pair("F2.b0", "O1"));
    assert_eq!(seen(&doc, &sketch), expected);

    // Undo puts Outer:1 out again.
    doc.undo();
    assert_eq!(seen(&doc, &sketch), in_other);
    doc.redo();
    command(
        &mut doc,
        json!({"cmd": "set_selectable", "occurrence": "O1/O2", "selectable": true}),
    );
    assert_eq!(seen(&doc, &sketch), all);
    assert!(unselectable(&doc).is_empty());
}

#[test]
fn an_occurrence_that_is_not_there_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Outer"}),
    );
    block(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "Root"}),
    );
    for wrong in [
        json!({"cmd": "set_selectable", "occurrence": "O7", "selectable": false}),
        json!({"cmd": "set_selectable", "occurrence": "O1/O9", "selectable": false}),
        json!({"cmd": "set_selectable", "occurrence": "", "selectable": false}),
    ] {
        assert!(doc.command(&wrong.to_string()).is_err(), "{wrong}");
    }
    assert!(unselectable(&doc).is_empty());
}
