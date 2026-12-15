// SPDX-License-Identifier: MIT
//! A sketch's stored spline whose inner knot repeats more often than its
//! degree (as Insert DXF made them before mitcad#4682), built directly,
//! not through Insert DXF (mitcad#4817), with the mock kernel, which
//! refuses such a spline as the OCCT kernel does:
//! - its recompute names it in the sketch's warnings, why in words, and
//!   the sketch's other curve stays;
//! - the design saved and opened again holds it in the form the kernel
//!   builds, the same curve with the sketch's own points: one spline where
//!   its pieces meet, two where they do not; the load's warnings say so,
//!   and the recompute warns no more.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "sketch", "uid": "F1"}).to_string())
        .unwrap();
    serde_json::from_str(&answer).unwrap()
}

fn entity(s: &Value, id: &str) -> Option<Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .cloned()
}

fn texts(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|a| {
            a.iter()
                .map(|v| v.as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

const UNBUILT: &str = "cannot be built by the geometry kernel";

/// A sketch (F1) with a line c3 and a cubic spline c4 of two Bézier
/// pieces written as one, each with end control points of its own (p11 to
/// p14 and p15 to p18, the knot 1 four times): the second piece starts at
/// `joint`.
fn with_spline(joint: [f64; 2]) -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    let at = [
        [0.0, 0.0],
        [10.0, 10.0],
        [20.0, 10.0],
        [30.0, 0.0],
        joint,
        [40.0, -10.0],
        [50.0, -10.0],
        [60.0, 0.0],
    ];
    let mut entities = vec![
        json!({"id": "p1", "type": "point", "at": [0.0, -20.0]}),
        json!({"id": "p2", "type": "point", "at": [50.0, -20.0]}),
        json!({"id": "c3", "type": "line", "start": "p1", "end": "p2"}),
    ];
    for (i, p) in at.iter().enumerate() {
        entities.push(json!({"id": format!("p{}", 11 + i), "type": "point", "at": p}));
    }
    entities.push(json!({"id": "c4", "type": "spline", "degree": 3,
        "control": (11..=18).map(|n| format!("p{n}")).collect::<Vec<_>>(),
        "knots": [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2]}));
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
                                             "entities": entities}}),
    );
    d
}

fn reopened(d: &Document<MockKernel>) -> Document<MockKernel> {
    let json = d.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    loaded.recompute();
    loaded
}

#[test]
fn a_spline_the_kernel_cannot_build_is_named_and_the_other_curves_stay() {
    let d = with_spline([30.0, 0.0]);
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    let warnings = texts(&s["warnings"]);
    let named: Vec<&String> = warnings.iter().filter(|w| w.contains(UNBUILT)).collect();
    assert_eq!(named.len(), 1, "{s}");
    assert!(
        named[0].contains("a knot inside it repeats more often than its degree"),
        "{s}"
    );
    // In plain words too, as the application shows it.
    assert!(
        texts(&s["warning_messages"])
            .iter()
            .any(|w| w.contains(UNBUILT)),
        "{s}"
    );
    // The line stays, with its geometry.
    let line = entity(&s, "c3").expect("the line");
    assert!(line["geometry"].is_object(), "{line}");
    assert!(entity(&s, "c4").is_some(), "{s}");
}

#[test]
fn a_saved_spline_whose_pieces_meet_opens_as_one_the_kernel_builds() {
    let d = reopened(&with_spline([30.0, 0.0]));
    let loaded = d.load_warnings();
    assert_eq!(loaded.len(), 1, "{loaded:?}");
    assert!(loaded[0].starts_with("sketch "), "{loaded:?}");
    assert!(
        loaded[0].contains("joined into one spline where their pieces meet: 1"),
        "{loaded:?}"
    );
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    assert!(
        !texts(&s["warnings"]).iter().any(|w| w.contains(UNBUILT)),
        "{s}"
    );
    // One control point at the joint, the sketch's own points; the second
    // piece's start point, which nothing else used, is gone.
    let spline = entity(&s, "c4").expect("the spline");
    assert_eq!(
        spline["control"],
        json!(["p11", "p12", "p13", "p14", "p16", "p17", "p18"]),
        "{spline}"
    );
    assert_eq!(
        spline["knots"],
        json!([0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0]),
        "{spline}"
    );
    assert!(entity(&s, "p15").is_none(), "{s}");
    assert!(entity(&s, "c3").is_some(), "{s}");
    // Saved again, it opens as it is, without a warning.
    let again = reopened(&d);
    assert!(
        again.load_warnings().is_empty(),
        "{:?}",
        again.load_warnings()
    );
}

#[test]
fn a_saved_spline_whose_pieces_do_not_meet_opens_as_two() {
    let d = reopened(&with_spline([35.0, 5.0]));
    let loaded = d.load_warnings();
    assert_eq!(loaded.len(), 1, "{loaded:?}");
    assert!(
        loaded[0].contains("split where their pieces do not meet: 1, now 2 splines"),
        "{loaded:?}"
    );
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    assert!(
        !texts(&s["warnings"]).iter().any(|w| w.contains(UNBUILT)),
        "{s}"
    );
    let splines: Vec<Value> = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "spline")
        .cloned()
        .collect();
    assert_eq!(splines.len(), 2, "{s}");
    assert_eq!(splines[0]["id"], "c4", "{s}");
    assert_eq!(
        splines[0]["control"],
        json!(["p11", "p12", "p13", "p14"]),
        "{s}"
    );
    assert_eq!(
        splines[1]["control"],
        json!(["p15", "p16", "p17", "p18"]),
        "{s}"
    );
    for spline in &splines {
        assert!(spline["geometry"].is_object(), "{spline}");
    }
}
