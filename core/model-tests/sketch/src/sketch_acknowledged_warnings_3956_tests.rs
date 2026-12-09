// SPDX-License-Identifier: MIT
//! A sketch's warnings acknowledged while it is edited (mitcad#3956,
//! GitHub mitcad/Mitcad#1358): the `sketch` query tells which of its
//! `warnings` are the feature's own (`feature_warnings`, from the first)
//! and whether they are acknowledged (`warnings_acknowledged`), the same
//! state the `timeline` query gives; `acknowledge_warnings` with the
//! sketch's uid acknowledges them together, the query's own warnings (the
//! solve's redundant constraints) stay as they are, a changed warning
//! shows again, and a sketch that fails has nothing to acknowledge.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn doc() -> Document<MockKernel> {
    Document::new(MockKernel::default())
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "sketch", "uid": uid}))
}

fn item(doc: &Document<MockKernel>, uid: &str) -> Value {
    let timeline = query(doc, json!({"query": "timeline"}));
    timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid)
        .cloned()
        .unwrap_or_else(|| panic!("no {uid} in the timeline: {timeline}"))
}

fn depth(doc: &Document<MockKernel>) -> u64 {
    query(doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap()
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|a| {
            a.iter()
                .map(|v| v.as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// A sketch (F1) with two warnings of its own, a line distance between
/// lines that are not parallel and a line that a coincidence collapsed,
/// and a warning of the query's own: a Parallel between two horizontal
/// lines follows from the others.
fn warned() -> Document<MockKernel> {
    let mut d = doc();
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0.0, 0.0], "fixed": true, "reference": true},
            {"id": "p2", "type": "point", "at": [100.0, 0.0], "fixed": true, "reference": true},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2", "fixed": true,
             "reference": true},
            {"id": "p4", "type": "point", "at": [0.0, 10.0]},
            {"id": "p5", "type": "point", "at": [100.0, 20.0]},
            {"id": "c6", "type": "line", "start": "p4", "end": "p5"},
            {"id": "p7", "type": "point", "at": [0.0, -30.0]},
            {"id": "p8", "type": "point", "at": [30.0, -30.0]},
            {"id": "c9", "type": "line", "start": "p7", "end": "p8"},
            {"id": "p10", "type": "point", "at": [0.0, -40.0]},
            {"id": "p11", "type": "point", "at": [30.0, -40.0]},
            {"id": "c12", "type": "line", "start": "p10", "end": "p11"},
            {"id": "p13", "type": "point", "at": [50.0, 50.0]},
            {"id": "p14", "type": "point", "at": [60.0, 50.0]},
            {"id": "c15", "type": "line", "start": "p13", "end": "p14"}],
            "constraints": [
                {"id": "k16", "type": "horizontal", "line": "c9"},
                {"id": "k17", "type": "horizontal", "line": "c12"},
                {"id": "k18", "type": "parallel", "a": "c9", "b": "c12"}],
            "dimensions": [{"id": "k19", "type": "line_distance", "a": "c3", "b": "c6",
                            "value": "10 mm"}]}}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "coincident", "point": "p13", "entity": "p14"}}),
    );
    d
}

#[test]
fn a_sketchs_own_warnings_are_acknowledged_together_and_the_querys_stay() {
    let mut d = warned();
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    let warnings = strings(&s["warning_messages"]);
    // The feature's two warnings first, as the timeline has them, then the
    // redundant Parallel, which is the query's own.
    assert_eq!(s["feature_warnings"], 2, "{s}");
    assert_eq!(warnings.len(), 3, "{s}");
    assert!(warnings[0].contains("collapsed"), "{s}");
    assert!(warnings[1].contains("not parallel"), "{s}");
    assert!(warnings[2].starts_with("Redundant"), "{s}");
    assert_eq!(s["warnings_acknowledged"], false, "{s}");
    assert_eq!(item(&d, "F1")["status"], "warning");
    assert!(item(&d, "F1").get("acknowledged").is_none());

    // Acknowledged by the sketch's uid: one undo step, the same state in
    // the sketch query and the timeline; the warnings themselves stay.
    let before = depth(&d);
    command(
        &mut d,
        json!({"cmd": "acknowledge_warnings", "uids": ["F1"], "acknowledged": true}),
    );
    assert_eq!(depth(&d), before + 1);
    // (The query's answer kept from before is not given again: the
    // acknowledgement is part of what it is made from.)
    let s = sketch(&d, "F1");
    assert_eq!(s["warnings_acknowledged"], true, "{s}");
    assert_eq!(s["feature_warnings"], 2, "{s}");
    assert_eq!(strings(&s["warning_messages"]), warnings, "{s}");
    assert_eq!(item(&d, "F1")["acknowledged"], true);
    assert_eq!(item(&d, "F1")["status"], "warning");

    // Saved and opened again: still acknowledged.
    let mut opened = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(sketch(&opened, "F1")["warnings_acknowledged"], true);

    // Undo and Redo.
    command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(sketch(&d, "F1")["warnings_acknowledged"], false);
    command(&mut d, json!({"cmd": "redo"}));
    assert_eq!(sketch(&d, "F1")["warnings_acknowledged"], true);

    // Shown again.
    command(
        &mut d,
        json!({"cmd": "acknowledge_warnings", "uids": ["F1"], "acknowledged": false}),
    );
    let s = sketch(&d, "F1");
    assert_eq!(s["warnings_acknowledged"], false, "{s}");
    assert!(item(&d, "F1").get("acknowledged").is_none());
}

#[test]
fn a_changed_sketch_warning_shows_again() {
    let mut d = warned();
    command(
        &mut d,
        json!({"cmd": "acknowledge_warnings", "uids": ["F1"], "acknowledged": true}),
    );
    assert_eq!(sketch(&d, "F1")["warnings_acknowledged"], true);
    // A sketch edit that leaves the lines parallel: one warning of its own
    // left, another text, so no longer acknowledged.
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "parallel", "a": "c3", "b": "c6"}}),
    );
    let s = sketch(&d, "F1");
    assert!(s["error"].is_null(), "{s}");
    assert_eq!(s["feature_warnings"], 1, "{s}");
    assert_eq!(s["warnings_acknowledged"], false, "{s}");
    assert!(item(&d, "F1").get("acknowledged").is_none());
    assert_eq!(item(&d, "F1")["status"], "warning");
}

#[test]
fn a_sketch_with_only_the_querys_warnings_has_none_to_acknowledge() {
    let mut d = doc();
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0.0, -30.0]},
            {"id": "p2", "type": "point", "at": [30.0, -30.0]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
            {"id": "p4", "type": "point", "at": [0.0, -40.0]},
            {"id": "p5", "type": "point", "at": [30.0, -40.0]},
            {"id": "c6", "type": "line", "start": "p4", "end": "p5"}],
            "constraints": [
                {"id": "k7", "type": "horizontal", "line": "c3"},
                {"id": "k8", "type": "horizontal", "line": "c6"},
                {"id": "k9", "type": "parallel", "a": "c3", "b": "c6"}]}}),
    );
    let s = sketch(&d, "F1");
    assert_eq!(s["feature_warnings"], 0, "{s}");
    assert_eq!(strings(&s["warning_messages"]).len(), 1, "{s}");
    assert_eq!(s["warnings_acknowledged"], false, "{s}");
    let before = depth(&d);
    let error = refused(
        &mut d,
        json!({"cmd": "acknowledge_warnings", "uids": ["F1"], "acknowledged": true}),
    );
    assert!(error.contains("no warning to acknowledge"), "{error}");
    assert_eq!(depth(&d), before);
}

#[test]
fn a_sketch_that_fails_has_nothing_to_acknowledge() {
    let mut d = doc();
    // Both lines fixed 10 apart, the dimension asks for 20.
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0.0, 0.0], "fixed": true, "reference": true},
            {"id": "p2", "type": "point", "at": [100.0, 0.0], "fixed": true, "reference": true},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2", "fixed": true,
             "reference": true},
            {"id": "p4", "type": "point", "at": [0.0, 10.0], "fixed": true},
            {"id": "p5", "type": "point", "at": [100.0, 10.0], "fixed": true},
            {"id": "c6", "type": "line", "start": "p4", "end": "p5", "fixed": true}],
            "dimensions": [{"id": "k7", "type": "line_distance", "a": "c3", "b": "c6",
                            "value": "20 mm"}]}}),
    );
    assert_eq!(item(&d, "F1")["status"], "error");
    let s = sketch(&d, "F1");
    assert_eq!(s["feature_warnings"], 0, "{s}");
    assert_eq!(s["warnings_acknowledged"], false, "{s}");
    let error = refused(
        &mut d,
        json!({"cmd": "acknowledge_warnings", "uids": ["F1"], "acknowledged": true}),
    );
    assert!(error.contains("cannot be acknowledged"), "{error}");
}
