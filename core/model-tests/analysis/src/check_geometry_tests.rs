// SPDX-License-Identifier: MIT
//! Check Geometry's `check_geometry` query (mitcad#3113) with the mock
//! kernel: a surface patch with its opening, a surface body's expected
//! boundary named by its face as a place; a small geometry limit the mock
//! kernel answers with a small edge of no name, placed at a point; a gap
//! between two bodies; and a model job's Cancel (mitcad#7139). What the real
//! kernel finds is the geometry's test
//! (`geometry/tests/test_geometry_check.cpp`).

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Cancelled, Document, RecomputeMonitor};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query_error(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

/// A 40 x 30 rectangle on XY (F1) and, of it, either a 20 mm block or a
/// surface patch (F2.b0).
fn design(feature: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": feature},
        ]),
    );
    doc
}

fn block() -> Document<MockKernel> {
    design(
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
                  "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}),
    )
}

fn sheet() -> Document<MockKernel> {
    design(json!({"type": "patch", "profiles": [{"sketch": "F1", "region": R}]}))
}

#[test]
fn a_surface_body_has_its_opening() {
    let doc = sheet();
    let answer = query(
        &doc,
        json!({"query": "check_geometry", "bodies": [{"body": "F2.b0"}], "intersections": false}),
    );
    assert_eq!(answer["intersections"], false);
    assert_eq!(answer["bodies"][0]["kind"], "surface");
    assert_eq!(answer["bodies"][0]["counts"]["opening"], 1);
    assert_eq!(
        answer["counts"],
        json!({"invalid": 0, "opening": 1, "warning": 0})
    );
    let findings = answer["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1);
    let opening = &findings[0];
    assert_eq!(opening["kind"], "opening");
    assert_eq!(opening["severity"], "opening");
    assert_eq!(opening["body"], "F2.b0");
    assert_eq!(opening["closed"], true);
    assert_eq!(opening["value"], 140.0);
    assert!(opening.get("part").is_none());
    assert!(opening.get("largest").is_none());
    // Named as Patch names an opening, by the face along it; its place an
    // edge of that name, which the application takes for the opening's
    // free edges.
    assert_eq!(opening["faces"], json!([]));
    let face = opening["opening"]["faces"][0].as_str().unwrap().to_owned();
    assert!(face.starts_with("F2:patch"), "{face}");
    assert!(opening["opening"].get("index").is_none());
    let places = opening["places"].as_array().unwrap();
    assert_eq!(places.len(), 1);
    assert_eq!(places[0]["kind"], "edge");
    assert_eq!(places[0]["body"], "F2.b0");
    let name: Value = serde_json::from_str(places[0]["name"].as_str().unwrap()).unwrap();
    assert_eq!(name, json!({"faces": [face]}));
    assert_eq!(opening["min"], json!([0.0, 0.0, 0.0]));
    assert_eq!(opening["max"][0], 40.0);
    assert_eq!(opening["max"][1], 30.0);
}

#[test]
fn a_small_edge_of_no_name_is_placed_at_its_point() {
    let doc = block();
    let answer = query(
        &doc,
        json!({"query": "check_geometry", "bodies": ["F2.b0"], "gap": 0.5, "small": 2}),
    );
    assert_eq!(answer["gap"], 0.5);
    assert_eq!(answer["small"], 2.0);
    assert_eq!(
        answer["counts"],
        json!({"invalid": 0, "opening": 0, "warning": 1})
    );
    let small = &answer["findings"][0];
    assert_eq!(small["kind"], "small_edge");
    assert_eq!(small["severity"], "warning");
    assert_eq!(small["value"], 0.5);
    assert_eq!(small["unnamed"], 1);
    assert_eq!(small["edges"], json!([]));
    assert_eq!(small["at"], json!([0.0, 0.0, 0.0]));
    assert_eq!(
        small["places"],
        json!([{"kind": "point", "body": "F2.b0", "at": [0.0, 0.0, 0.0]}])
    );
    assert_eq!(answer["bodies"][0]["counts"]["small_edge"], 1);
    let specs = doc.kernel().specs.borrow();
    assert!(
        specs
            .iter()
            .any(|s| s == "check_geometry(gap 0.5, small 2, intersections true)"),
        "{specs:?}"
    );
}

/// Two surface patches side by side, 40 x 30 each: F2.b0 from x = 0 and
/// F4.b0 from x = `at` (mitcad#3307).
fn two_sheets(at: f64) -> Document<MockKernel> {
    let mut doc = sheet();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [at, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "patch", "profiles": [{"sketch": "F3", "region": R}]}},
        ]),
    );
    doc
}

#[test]
fn a_gap_between_two_selected_bodies_is_a_warning_on_both() {
    let doc = two_sheets(40.05);
    let answer = query(
        &doc,
        json!({"query": "check_geometry", "bodies": ["F2.b0", "F4.b0"]}),
    );
    assert_eq!(answer["gaps_between"], 1);
    assert_eq!(
        answer["counts"],
        json!({"invalid": 0, "opening": 2, "warning": 1})
    );
    let findings = answer["findings"].as_array().unwrap();
    let gaps: Vec<&Value> = findings.iter().filter(|f| f["kind"] == "gap").collect();
    assert_eq!(gaps.len(), 1, "{findings:?}");
    let gap = gaps[0];
    assert_eq!(gap["severity"], "warning");
    assert_eq!(gap["body"], "F2.b0");
    assert_eq!(gap["other"]["body"], "F4.b0");
    assert!(
        (gap["value"].as_f64().unwrap() - 0.05).abs() < 1e-9,
        "{gap}"
    );
    assert!(
        (gap["largest"].as_f64().unwrap() - 0.05).abs() < 1e-9,
        "{gap}"
    );
    assert_eq!(gap["from"], json!([40.0, 15.0, 0.0]));
    assert!(
        (gap["to"][0].as_f64().unwrap() - 40.05).abs() < 1e-9,
        "{gap}"
    );
    assert!(
        (gap["at"][0].as_f64().unwrap() - 40.025).abs() < 1e-9,
        "{gap}"
    );
    // Its places: the line between its points in the first body's
    // coordinates first, then each body's free edge by its opening.
    let places = gap["places"].as_array().unwrap();
    assert_eq!(places.len(), 3, "{places:?}");
    assert_eq!(places[0]["kind"], "segment");
    assert_eq!(places[0]["body"], "F2.b0");
    assert_eq!(places[0]["from"], json!([40.0, 15.0, 0.0]));
    for (place, body) in places[1..].iter().zip(["F2.b0", "F4.b0"]) {
        assert_eq!(place["kind"], "edge");
        assert_eq!(place["body"], body);
        let name: Value = serde_json::from_str(place["name"].as_str().unwrap()).unwrap();
        let face = name["opening"]["faces"][0].as_str().unwrap();
        assert!(face.starts_with(&body[..2]), "{name}");
    }
    let specs = doc.kernel().specs.borrow();
    assert!(
        specs.iter().any(|s| s == "check_gaps_between(gap 1)"),
        "{specs:?}"
    );
}

/// The kernel's calls of the check so far: the bodies checked, the gaps
/// between bodies measured, and the scopes a cancel reaches.
fn check_calls(doc: &Document<MockKernel>) -> [usize; 3] {
    ["check_geometry", "check_gaps_between", "interruptible"].map(|op| doc.kernel().count(op))
}

/// Runs `request` in a model job of its own whose Cancel comes when the
/// kernel's `during` starts (None: before the query). Checks that it answers
/// only that it was cancelled, and returns the kernel's calls it made.
fn cancelled_calls(
    doc: &mut Document<MockKernel>,
    request: &Value,
    during: Option<&'static str>,
) -> [usize; 3] {
    let monitor = Arc::new(RecomputeMonitor::new());
    doc.set_monitor(Some(Arc::clone(&monitor)));
    match during {
        Some(op) => *doc.kernel().cancel_on.borrow_mut() = Some((op, Arc::clone(&monitor))),
        None => monitor.cancel(),
    }
    let before = check_calls(doc);
    let error = query_error(doc, request.clone());
    let after = check_calls(doc);
    assert_eq!(error, Cancelled::MESSAGE, "cancelled during {during:?}");
    *doc.kernel().cancel_on.borrow_mut() = None;
    doc.set_monitor(None);
    std::array::from_fn(|i| after[i] - before[i])
}

#[test]
fn a_cancel_stops_the_check_where_it_is() {
    let request = json!({"query": "check_geometry", "bodies": ["F2.b0", "F4.b0"]});
    let mut doc = two_sheets(40.05);
    let complete = query(&doc, request.clone());
    // The kernel's own stop inside a step (it fails as cancelled), and a step
    // that finished although the cancel came while it ran: the same answer.
    for stops_inside in [true, false] {
        doc.kernel().stop_on_cancel.set(stops_inside);
        // Before the query: no kernel work.
        assert_eq!(cancelled_calls(&mut doc, &request, None), [0, 0, 0]);
        // During the first body: neither the second one nor the gaps.
        assert_eq!(
            cancelled_calls(&mut doc, &request, Some("check_geometry")),
            [1, 0, 1]
        );
        // During the gaps between the bodies.
        assert_eq!(
            cancelled_calls(&mut doc, &request, Some("check_gaps_between")),
            [2, 1, 3]
        );
    }
    // Another check runs to its end, in a job as without one: the gap
    // between the bodies is there.
    doc.set_monitor(Some(Arc::new(RecomputeMonitor::new())));
    assert_eq!(query(&doc, request.clone()), complete);
    assert_eq!(complete["gaps_between"], 1);
    let wider = query(
        &doc,
        json!({"query": "check_geometry", "bodies": ["F2.b0", "F4.b0"], "gap": 2}),
    );
    assert_eq!(wider["gap"], 2.0);
    assert_eq!(wider["findings"], complete["findings"]);
    doc.set_monitor(None);
    assert_eq!(query(&doc, request), complete);
}
