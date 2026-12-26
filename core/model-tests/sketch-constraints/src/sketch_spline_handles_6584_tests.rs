// SPDX-License-Identifier: MIT
//! An Equal and an angle between the tangent handles of both ends of a Fit
//! Point Spline (mitcad#6584, found with GitHub mitcad/Mitcad#1920) through
//! the command interface: a line's end made coincident with the spline's
//! end merges the two points, and the Equal and the angle stay and hold;
//! the same where the line's end is the point that stays, undone, redone,
//! saved and opened again.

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
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

/// The spline c5 through p1 (0, 0), p2, p3 and p4 (34, 6), all free, and
/// two lines: c8 from p6 (40, 12), free, and c11 from p9 (-3, -2), fixed.
/// The handles of the spline's ends are equal, 150 degrees apart and
/// measured.
fn design() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    let point = |id: &str, at: [f64; 2]| json!({"id": id, "type": "point", "at": at});
    let line = |id: &str, a: &str, b: &str| json!({"id": id, "type": "line", "start": a, "end": b});
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            point("p1", [0.0, 0.0]),
            point("p2", [10.0, 10.0]),
            point("p3", [20.0, 0.0]),
            point("p4", [34.0, 6.0]),
            {"id": "c5", "type": "fitted_spline", "points": ["p1", "p2", "p3", "p4"]},
            point("p6", [40.0, 12.0]),
            point("p7", [52.0, 12.0]),
            line("c8", "p6", "p7"),
            {"id": "p9", "type": "point", "at": [-3.0, -2.0], "fixed": true},
            point("p10", [-15.0, -2.0]),
            line("c11", "p9", "p10"),
        ]}}),
    );
    let (start, end) = ("c5:p1:after", "c5:p4:before");
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "handle_equal", "a": start, "b": end}}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "handle_angle", "handle": start, "to": end},
               "value": "150 deg"}),
    );
    for handle in [start, end] {
        command(
            &mut d,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                   "dimension": {"type": "handle_length", "handle": handle}, "driven": true}),
        );
    }
    d
}

/// The Equal and the angle are there between `start` and `end`, and hold.
fn assert_holds(d: &Document<MockKernel>, start: &str, end: &str) {
    let s = sketch(d);
    assert_eq!(s["conflicts"], json!([]), "{s}");
    let constraints = s["constraints"].as_array().unwrap();
    assert_eq!(constraints.len(), 1, "{s}");
    assert_eq!(constraints[0]["type"], "handle_equal", "{s}");
    assert_eq!(constraints[0]["a"], start, "{s}");
    assert_eq!(constraints[0]["b"], end, "{s}");
    let measured = |kind: &str, handle: &str| {
        s["dimensions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["type"] == kind && k["handle"] == handle)
            .unwrap_or_else(|| panic!("no {kind} on {handle} in {s}"))["measured"]
            .as_f64()
            .unwrap()
    };
    let (a, b) = (
        measured("handle_length", start),
        measured("handle_length", end),
    );
    assert!(a > 0.1 && (a - b).abs() <= 1e-6, "{a} vs {b}");
    let angle = measured("handle_angle", start);
    assert!((angle - 150f64.to_radians()).abs() <= 1e-6, "{angle}");
}

#[test]
fn equal_handles_of_a_splines_ends_stay_when_a_lines_end_joins_one() {
    let mut d = design();
    assert_holds(&d, "c5:p1:after", "c5:p4:before");
    let join = |d: &mut Document<MockKernel>, point: &str, entity: &str| {
        command(
            d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1",
                   "constraint": {"type": "coincident", "point": point, "entity": entity}}),
        )
    };
    // The line's free end goes into the spline's end, which the relations
    // name.
    let joined = join(&mut d, "p6", "p4");
    assert_eq!(joined["merged"]["kept"], "p4", "{joined}");
    assert_holds(&d, "c5:p1:after", "c5:p4:before");
    // The other line's end is fixed and stays: the spline starts at it, and
    // the handle is at that point now.
    let joined = join(&mut d, "p9", "p1");
    assert_eq!(joined["merged"]["kept"], "p9", "{joined}");
    assert_holds(&d, "c5:p9:after", "c5:p4:before");

    command(&mut d, json!({"cmd": "undo"}));
    assert_holds(&d, "c5:p1:after", "c5:p4:before");
    command(&mut d, json!({"cmd": "redo"}));
    assert_holds(&d, "c5:p9:after", "c5:p4:before");
    let mut opened = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_holds(&opened, "c5:p9:after", "c5:p4:before");
}
