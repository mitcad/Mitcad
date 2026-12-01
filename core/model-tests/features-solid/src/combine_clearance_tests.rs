// SPDX-License-Identifier: MIT
//! A Combine cut's clearance (mitcad#2928, GitHub mitcad/Mitcad#761) with
//! the mock kernel: grown copies of the tools cut (`grow(<tool>,<mm>)` in
//! the cut's history), each tool and each occurrence where it was picked,
//! the tools themselves unchanged; the clearance edited, recomputed, saved
//! and opened again; no clearance, a zero one, joins, intersections and
//! definitions without it as before; refusals in words, the model kept.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::SketchPlane;
use mitcad_model::features::combine::{CLEARANCE_CUT_ONLY, CLEARANCE_NEGATIVE};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::{allow_attachments, def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn cube(corner: [f64; 2], size: f64) -> Value {
    json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
           "length": size, "width": size, "height": size, "operation": "new_body"})
}

/// A document with a body of each cube (`F1.b0`, `F2.b0`, … in order).
fn cubes(cubes: &[([f64; 2], f64)]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (corner, size) in cubes {
        doc.add_feature(&def(cube(*corner, *size)), None).unwrap();
    }
    doc
}

fn cut(tools: &[&str], clearance: Option<Value>) -> Value {
    let mut value = json!({"type": "combine", "target": "F1.b0", "tools": tools,
                           "operation": "cut", "keep_tools": true});
    if let Some(clearance) = clearance {
        value["clearance"] = clearance;
    }
    value
}

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    let reply = command(doc, json!({"cmd": "add_feature", "def": value}));
    reply["uid"].as_str().expect("uid").parse().unwrap()
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    doc.command(&json!({"cmd": "add_feature", "def": value}).to_string())
        .unwrap_err()
        .to_string()
}

fn history(doc: &Document<MockKernel>, body: &str) -> String {
    doc.body_shape(body.parse().unwrap())
        .unwrap()
        .history
        .clone()
}

fn grown(doc: &Document<MockKernel>) -> usize {
    doc.kernel().count("offset_solid")
}

fn saved_combine(doc: &Document<MockKernel>) -> Value {
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "combine")
        .cloned()
        .unwrap()
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid).cloned().expect("recomputed") {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[test]
fn a_cut_with_a_clearance_cuts_with_a_grown_copy_and_keeps_the_tool() {
    let mut doc = cubes(&[([0.0, 0.0], 10.0), ([8.0, 0.0], 4.0)]);
    let tool = history(&doc, "F2.b0");
    let uid = add(&mut doc, cut(&["F2.b0"], Some(json!(0.15))));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    // The target cut by the tool grown 0.15 mm on every side.
    let cavity = history(&doc, "F1.b0");
    assert!(cavity.starts_with("cut("), "{cavity}");
    assert!(cavity.contains(&format!("grow({tool},0.15)")), "{cavity}");
    assert_eq!(grown(&doc), 1);
    // Keep Tools keeps the tool as it was, not grown.
    assert_eq!(history(&doc, "F2.b0"), tool);

    // An edited clearance recomputes.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid.to_string(),
               "def": cut(&["F2.b0"], Some(json!(0.3)))}),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let edited = history(&doc, "F1.b0");
    assert!(edited.contains(&format!("grow({tool},0.3)")), "{edited}");
    assert!(!edited.contains(",0.15)"), "{edited}");
    assert_eq!(history(&doc, "F2.b0"), tool);

    // Saved and opened again: the clearance is in the file and the cut the
    // same after a recompute.
    assert!(
        saved_combine(&doc).get("clearance").is_some(),
        "{}",
        saved_combine(&doc)
    );
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    assert_eq!(history(&opened, "F1.b0"), edited);
    assert_eq!(history(&opened, "F2.b0"), tool);

    // Keep Tools off: the tool is removed, the cut still grown.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid.to_string(),
               "def": {"type": "combine", "target": "F1.b0", "tools": ["F2.b0"],
                       "operation": "cut", "clearance": 0.3}}),
    );
    assert!(history(&doc, "F1.b0").contains(&format!("grow({tool},0.3)")));
    assert!(doc.body_shape("F2.b0".parse().unwrap()).is_none());
}

#[test]
fn several_tools_are_each_grown_where_they_are() {
    let mut doc = cubes(&[([0.0, 0.0], 20.0), ([2.0, 2.0], 4.0), ([12.0, 12.0], 4.0)]);
    let first = history(&doc, "F2.b0");
    let second = history(&doc, "F3.b0");
    add(&mut doc, cut(&["F2.b0", "F3.b0"], Some(json!(0.15))));
    let cavity = history(&doc, "F1.b0");
    assert!(cavity.contains(&format!("grow({first},0.15)")), "{cavity}");
    assert!(cavity.contains(&format!("grow({second},0.15)")), "{cavity}");
    assert_eq!(grown(&doc), 2);
    assert_eq!(history(&doc, "F2.b0"), first);
    assert_eq!(history(&doc, "F3.b0"), second);
}

/// A block (a sketch's rectangle extruded 5 mm): its body.
fn block(doc: &mut Document<MockKernel>) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

#[test]
fn a_tool_in_two_occurrences_is_grown_in_each_where_it_was_picked() {
    // Root with A:1 (O1) at (100, 0, 10) holding the tool, B:1 (O2) at
    // (0, 50, -3) holding the target, and A:2 at (120, 0, 10).
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("A"), Transform::translation([100.0, 0.0, 10.0]), true)
        .unwrap();
    let tool = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("B"), Transform::translation([0.0, 50.0, -3.0]), true)
        .unwrap();
    allow_attachments(&mut doc);
    let target = block(&mut doc);
    let second = doc
        .add_occurrence(
            ComponentUid(1),
            ComponentUid::ROOT,
            Transform::translation([120.0, 0.0, 10.0]),
        )
        .unwrap();
    let tools = json!([{"body": tool, "occurrence": "O1"},
                       {"body": tool, "occurrence": second.to_string()}]);
    let uid = add(
        &mut doc,
        json!({"type": "combine", "target": target, "tools": tools, "operation": "cut",
               "keep_tools": true, "clearance": 0.15}),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    // Each copy moved into B's coordinates first, then grown: A:1's by
    // (100, -50, 13), A:2's by (120, -50, 13).
    let cavity = doc.body_shape(target).unwrap().history.clone();
    assert!(cavity.contains(",100,-50,13),0.15)"), "{cavity}");
    assert!(cavity.contains(",120,-50,13),0.15)"), "{cavity}");
    assert_eq!(grown(&doc), 2);
    // The tool stays in A.
    assert_eq!(doc.body_component(tool), Some(ComponentUid(1)));
}

#[test]
fn no_clearance_a_zero_one_and_other_operations_keep_their_results() {
    // A cut without a clearance, as before: no grown copy, nothing saved.
    let mut plain = cubes(&[([0.0, 0.0], 10.0), ([8.0, 0.0], 4.0)]);
    add(&mut plain, cut(&["F2.b0"], None));
    let before = history(&plain, "F1.b0");
    assert!(!before.contains("grow("), "{before}");
    assert!(saved_combine(&plain).get("clearance").is_none());
    // A definition of an earlier version loads and recomputes as it was.
    let saved = plain.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    assert_eq!(history(&opened, "F1.b0"), before);

    // A zero clearance cuts with the tool as it is.
    let mut zero = cubes(&[([0.0, 0.0], 10.0), ([8.0, 0.0], 4.0)]);
    add(&mut zero, cut(&["F2.b0"], Some(json!(0))));
    assert_eq!(history(&zero, "F1.b0"), before);
    assert_eq!(grown(&zero), 0);

    // Join and Intersect take no clearance, and are as before without one.
    for operation in ["join", "intersect"] {
        let mut doc = cubes(&[([0.0, 0.0], 10.0), ([8.0, 0.0], 4.0)]);
        let e = refused(
            &mut doc,
            json!({"type": "combine", "target": "F1.b0", "tools": ["F2.b0"],
                   "operation": operation, "clearance": 0.15}),
        );
        assert!(e.contains(CLEARANCE_CUT_ONLY), "{e}");
        add(
            &mut doc,
            json!({"type": "combine", "target": "F1.b0", "tools": ["F2.b0"],
                   "operation": operation}),
        );
        assert_eq!(grown(&doc), 0);
    }
}

#[test]
fn a_clearance_that_cannot_be_used_fails_in_words_and_keeps_the_model() {
    let mut doc = cubes(&[([0.0, 0.0], 10.0), ([8.0, 0.0], 4.0)]);
    let target = history(&doc, "F1.b0");
    let tool = history(&doc, "F2.b0");

    // A negative clearance is refused.
    let e = refused(&mut doc, cut(&["F2.b0"], Some(json!(-0.1))));
    assert!(e.contains(CLEARANCE_NEGATIVE), "{e}");

    // The kernel cannot grow the tool: the combine fails saying so, the
    // target and the tool as they were (the tool consumed by nothing).
    doc.kernel().fail_text.borrow_mut().insert(
        "offset_solid",
        "the offset faces do not close up".to_owned(),
    );
    let uid = add(
        &mut doc,
        json!({"type": "combine", "target": "F1.b0", "tools": ["F2.b0"],
               "operation": "cut", "clearance": 0.15}),
    );
    let message = error(&doc, uid);
    assert!(
        message.contains(
            "a tool body cannot be grown by the clearance: the offset faces do not close up"
        ),
        "{message}"
    );
    assert_eq!(history(&doc, "F1.b0"), target);
    assert_eq!(history(&doc, "F2.b0"), tool);
}
