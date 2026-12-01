// SPDX-License-Identifier: MIT
//! Tangent handles of planar fit point splines (mitcad#2627), with the
//! mock kernel: a tangent set as a point is placed (`sketch.spline`'s
//! `tangents`), handles at an end and at a middle point dragged after
//! (`sketch.set_spline_tangent`), each drag one undo step, the shape kept
//! through saving and opening, click-only and closed splines as before,
//! and an existing tangent constraint still holding its end.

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

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "sketch", "uid": "F1"}).to_string())
        .unwrap();
    serde_json::from_str(&answer).unwrap()
}

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone()
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-6
}

/// The handles of a spline in the sketch query.
fn handles(s: &Value, curve: &str) -> Vec<Value> {
    entity(s, curve)["handles"]
        .as_array()
        .unwrap_or_else(|| panic!("no handles of {curve}"))
        .clone()
}

/// Whether a fit point of the spline is still at `p` (its handles are at
/// its fit points; that the curve passes through them the sketch crate's
/// tests check).
fn fit_point_at(s: &Value, curve: &str, p: [f64; 2]) -> bool {
    handles(s, curve).iter().any(|h| close(xy(&h["at"]), p))
}

const FIT: [[f64; 2]; 4] = [[0.0, 0.0], [10.0, 10.0], [20.0, 0.0], [30.0, 10.0]];

#[test]
fn a_tangent_set_while_placing_a_point_shapes_the_spline() {
    let mut d = with_sketch();
    // As Fit Point Spline sends it: the second point was dragged.
    let made = command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": FIT,
               "tangents": [null, [1.0, 0.0], null, null]}),
    );
    let c = made["made"][0].as_str().unwrap().to_owned();
    let s = sketch(&d);
    let e = entity(&s, &c);
    let points = e["points"].as_array().unwrap().clone();
    assert_eq!(e["tangents"][0]["point"], points[1], "{e}");
    let h = handles(&s, &c);
    assert_eq!(h.len(), 4);
    assert!(close(xy(&h[1]["tangent"]), [1.0, 0.0]), "{}", h[1]);
    assert_eq!(h[1]["own"], true);
    assert_eq!(h[0]["own"], false);
    for p in FIT {
        assert!(fit_point_at(&s, &c, p), "{p:?}: {s}");
    }
    // A spline by control points takes no tangents.
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": FIT, "degree": 3,
               "tangents": [null, [1.0, 0.0], null, null]}),
    );
    assert!(error.contains("fit points"), "{error}");
    // One tangent or none per point.
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": FIT,
               "tangents": [[1.0, 0.0]]}),
    );
    assert!(error.contains("per fit point"), "{error}");
}

#[test]
fn click_only_and_closed_splines_are_as_before() {
    let mut d = with_sketch();
    let open = command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": FIT}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let closed = command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1",
               "points": [[0, 30], [20, 30], [20, 45], [0, 45]], "closed": true}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let s = sketch(&d);
    for c in [&open, &closed] {
        let e = entity(&s, c);
        assert!(e.get("tangents").is_none(), "{e}");
        assert!(handles(&s, c).iter().all(|h| h["own"] == false));
    }
    // The natural ends of the open one: its knots once each.
    let knots = entity(&s, &open)["geometry"]["knots"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(knots, 4 + 2 + 4, "{s}");
    assert_eq!(entity(&s, &closed)["closed"], true);
}

#[test]
fn handles_dragged_at_an_end_and_a_middle_point_are_one_undo_step_each_and_saved() {
    let mut d = with_sketch();
    let c = command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": FIT}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let before = sketch(&d);
    let points: Vec<String> = entity(&before, &c)["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect();
    // A drag of the middle point's handle, as the application does it:
    // one command per step, merged into one undo step at the release.
    let depth = d.undo_depth();
    for to in [[12.0, 12.0], [13.0, 13.5], [14.0, 14.0]] {
        command(
            &mut d,
            json!({"cmd": "sketch.set_spline_tangent", "sketch": "F1", "curve": c,
                   "point": points[1], "side": "after", "to": to}),
        );
    }
    command(
        &mut d,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Drag in Sketch1"}),
    );
    assert_eq!(d.undo_depth(), depth + 1);
    // The end's handle.
    command(
        &mut d,
        json!({"cmd": "sketch.set_spline_tangent", "sketch": "F1", "curve": c,
               "point": points[3], "side": "before", "to": [30.0, 6.0]}),
    );
    let s = sketch(&d);
    let h = handles(&s, &c);
    assert!(close(xy(&h[1]["after"]), [14.0, 14.0]), "{}", h[1]);
    assert!(close(xy(&h[3]["before"]), [30.0, 6.0]), "{}", h[3]);
    for (h, p) in h.iter().zip(FIT) {
        assert!(close(xy(&h["at"]), p), "the fit point moved: {h}");
    }
    // Saved and opened: the same shape.
    let json = d.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), json, "saving again gives the same file");
    loaded.recompute();
    let reopened = sketch(&loaded);
    assert_eq!(
        entity(&reopened, &c)["geometry"],
        entity(&s, &c)["geometry"],
        "{reopened}"
    );
    // Each drag undoes in one step.
    command(&mut d, json!({"cmd": "undo"}));
    command(&mut d, json!({"cmd": "undo"}));
    let undone = sketch(&d);
    assert!(entity(&undone, &c).get("tangents").is_none(), "{undone}");
    assert_eq!(
        entity(&undone, &c)["geometry"],
        entity(&before, &c)["geometry"]
    );
    // Automatic again.
    command(&mut d, json!({"cmd": "redo"}));
    command(
        &mut d,
        json!({"cmd": "sketch.set_spline_tangent", "sketch": "F1", "curve": c,
               "point": points[1], "automatic": true}),
    );
    let e = entity(&sketch(&d), &c);
    assert!(e.get("tangents").is_none(), "{e}");
}

#[test]
fn refusals_say_what_is_wrong() {
    let mut d = with_sketch();
    let c = command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": FIT}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let line = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 20], "end": [10, 20]}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let s = sketch(&d);
    let first = entity(&s, &c)["points"][0].as_str().unwrap().to_owned();
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.set_spline_tangent", "sketch": "F1", "curve": line,
               "point": first, "tangent": [1, 0]}),
    );
    assert!(error.contains("fit points"), "{error}");
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.set_spline_tangent", "sketch": "F1", "curve": c,
               "point": first, "side": "before", "to": [-2, 0]}),
    );
    assert!(error.contains("start"), "{error}");
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.set_spline_tangent", "sketch": "F1", "curve": c,
               "point": first}),
    );
    assert!(error.contains("automatic"), "{error}");
}

#[test]
fn a_tangent_constraint_keeps_holding_its_end() {
    let mut d = with_sketch();
    let line = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-10, 0], "end": [0, 0]}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned();
    let s = sketch(&d);
    let joint = entity(&s, &line)["end"].as_str().unwrap().to_owned();
    let c = command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": [joint, [10, 5], [20, 0]]}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "horizontal", "line": line}}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "tangent", "a": line, "b": c}}),
    );
    let h = handles(&sketch(&d), &c);
    assert_eq!(h[0]["drag"], "length", "{}", h[0]);
    command(
        &mut d,
        json!({"cmd": "sketch.set_spline_tangent", "sketch": "F1", "curve": c,
               "point": joint, "side": "after", "to": [4, 3]}),
    );
    let s = sketch(&d);
    let h = handles(&s, &c);
    // Still along the horizontal line; the drag set the length only.
    let t = xy(&h[0]["tangent"]);
    assert!(t[1].abs() <= 1e-6 && t[0] > 0.0, "{}", h[0]);
    assert_eq!(h[0]["own"], true);
}
