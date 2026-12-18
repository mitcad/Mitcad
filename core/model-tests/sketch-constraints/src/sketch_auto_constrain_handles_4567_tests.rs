// SPDX-License-Identifier: MIT
//! Auto Constrain and Fit Point Spline tangent handles (mitcad#4567,
//! GitHub mitcad/Mitcad#1597) through `sketch.auto_constrain`: a spline
//! whose handles a relation names reaches zero degrees of freedom with
//! the handle length and angle it lacked, at the values they had; the
//! result's `added` and `dof` say so, the fit points stay, one undo takes
//! it all back, and a second run adds nothing. Relations only add none.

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

fn of_type<'a>(s: &'a Value, kind: &str) -> Vec<&'a Value> {
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["type"] == kind)
        .collect()
}

/// The measured value of the dimension of `kind` on `handle`.
fn measured(s: &Value, kind: &str, handle: &str) -> f64 {
    of_type(s, kind)
        .into_iter()
        .find(|d| d["handle"] == handle)
        .unwrap_or_else(|| panic!("no {kind} on {handle} in {s}"))["measured"]
        .as_f64()
        .unwrap()
}

/// Where point `id` is.
fn at(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))["at"]
        .clone()
}

const LEVEL: &str = "c5:p2:after";
const SIZED: &str = "c5:p3:after";

/// The isolated case, the fit points held: a spline through four fixed
/// points, one handle level (its length free) and another 6 mm long (its
/// angle free).
fn design() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
            "entities": [
                {"id": "p1", "type": "point", "at": [5, 5], "fixed": true},
                {"id": "p2", "type": "point", "at": [15, 15], "fixed": true},
                {"id": "p3", "type": "point", "at": [25, 5], "fixed": true},
                {"id": "p4", "type": "point", "at": [35, 15], "fixed": true},
                {"id": "c5", "type": "fitted_spline", "points": ["p1", "p2", "p3", "p4"]}]}}),
    );
    assert_eq!(sketch(&d)["dof"], 0, "fixed fit points hold the spline");
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "handle_horizontal", "handle": LEVEL}}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "handle_length", "handle": SIZED}, "value": 6}),
    );
    assert_eq!(sketch(&d)["dof"], 2, "a length and an angle free");
    d
}

#[test]
fn auto_constrain_adds_the_handle_length_and_angle_a_spline_lacks_in_one_undo_step() {
    let mut d = design();
    let before = sketch(&d);
    let result = command(
        &mut d,
        json!({"cmd": "sketch.auto_constrain", "sketch": "F1"}),
    );
    assert_eq!(result["dof"], 0, "{result}");
    // The level handle's length and the sized one's angle, and a length
    // and an angle for each end's tangent (mitcad#4728).
    assert_eq!(result["added"]["handle_length"], 3, "{result}");
    assert_eq!(result["added"]["handle_angle"], 3, "{result}");
    assert_eq!(
        result["summary"],
        "0 constraints, 6 dimensions; the sketch is fully constrained"
    );
    let after = sketch(&d);
    assert_eq!(after["dof"], 0);
    assert_eq!(after["redundant"], json!([]), "{}", after["redundant"]);
    assert_eq!(after["conflicts"], json!([]), "{}", after["conflicts"]);
    // The level handle got its length, the sized one its angle; the
    // sized length is as it was.
    assert!(measured(&after, "handle_length", LEVEL) > 0.0);
    let angle = measured(&after, "handle_angle", SIZED);
    assert!(angle > 0.0 && angle < std::f64::consts::PI, "{angle}");
    assert!((measured(&after, "handle_length", SIZED) - 6.0).abs() < 1e-9);
    for p in ["p1", "p2", "p3", "p4"] {
        assert_eq!(at(&after, p), at(&before, p), "{p}");
    }

    // One undo takes it all back, redo brings it again.
    command(&mut d, json!({"cmd": "undo"}));
    let undone = sketch(&d);
    assert_eq!(undone["dof"], 2, "{undone}");
    assert_eq!(of_type(&undone, "handle_length").len(), 1);
    assert!(of_type(&undone, "handle_angle").is_empty());
    command(&mut d, json!({"cmd": "redo"}));
    assert_eq!(sketch(&d)["dof"], 0);

    // A second run adds nothing.
    let again = command(
        &mut d,
        json!({"cmd": "sketch.auto_constrain", "sketch": "F1"}),
    );
    assert_eq!(again["dimensions"], json!([]), "{again}");
    assert_eq!(of_type(&sketch(&d), "handle_length").len(), 4);
    assert_eq!(of_type(&sketch(&d), "handle_angle").len(), 3);
}

#[test]
fn relations_only_add_no_handle_dimension() {
    let mut d = design();
    let result = command(
        &mut d,
        json!({"cmd": "sketch.auto_constrain", "sketch": "F1", "dimensions": false}),
    );
    assert_eq!(result["dimensions"], json!([]), "{result}");
    assert_eq!(result["dof"], 2, "{result}");
}
