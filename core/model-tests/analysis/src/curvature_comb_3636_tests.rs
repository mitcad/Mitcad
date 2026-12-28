// SPDX-License-Identifier: MIT
//! Curvature Comb of mitcad#3636 on the mock kernel: a 3D sketch's fitted
//! and control-point splines are combed, in their sketch's frame and where
//! an occurrence away from the origin places them; each comb's tightest bend
//! and the smallest radius of them all, neither changed by the density or
//! the scale; a radius limit marks the portions under it; the radius read at
//! a picked place; and the analysis kept in the document, saved and read
//! back, edited, shown one at a time, and saying when a curve it combs is
//! gone.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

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
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn xyz(value: &Value) -> [f64; 3] {
    std::array::from_fn(|i| value[i].as_f64().unwrap_or_else(|| panic!("{value}")))
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("{value} is not a number"))
}

fn made(result: &Value) -> String {
    result["made"][0].as_str().unwrap().to_owned()
}

/// A 3D sketch (F1) with a fitted spline and a control-point spline out of
/// any plane; their curve ids.
fn route(doc: &mut Document<MockKernel>, sketch: &str) -> (String, String) {
    let fitted = command(
        doc,
        json!({"cmd": "sketch3d.add_spline", "sketch": sketch,
               "points": [[0, 0, 0], [20, 10, 0], [40, 0, 10], [60, 10, 20]]}),
    );
    let control = command(
        doc,
        json!({"cmd": "sketch3d.add_spline", "sketch": sketch, "degree": 3,
               "points": [[0, 40, 0], [10, 50, 5], [20, 40, 15], [30, 50, 5]]}),
    );
    (made(&fitted), made(&control))
}

fn curve(sketch: &str, id: &str) -> Value {
    json!({"sketch": sketch, "curve": id})
}

#[test]
fn an_occurrence_away_from_the_origin_places_the_3d_sketch_s_combs() {
    let mut doc = Document::new(MockKernel::default());
    let offset = [100.0, -20.0, 35.0];
    doc.create_component(Some("Route"), Transform::translation(offset), true)
        .unwrap();
    let sketch = command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let uid = sketch["uid"].as_str().unwrap().to_owned();
    let (fitted, _) = route(&mut doc, &uid);
    let ask = |in_sketch: bool| {
        json!({"query": "curvature_comb", "items": [curve(&uid, &fitted)], "teeth": 12,
               "scale": 4, "in_sketch": in_sketch})
    };
    let placed = query(&doc, ask(false));
    let local = query(&doc, ask(true));
    let moved = |p: [f64; 3]| std::array::from_fn(|i| p[i] + offset[i]);
    let placed_teeth = placed["combs"][0]["teeth"].as_array().unwrap();
    let local_teeth = local["combs"][0]["teeth"].as_array().unwrap();
    for (p, l) in placed_teeth.iter().zip(local_teeth) {
        assert!(
            distance(xyz(&p["point"]), moved(xyz(&l["point"]))) < 1e-9,
            "{p} {l}"
        );
        assert!(distance(xyz(&p["tip"]), moved(xyz(&l["tip"]))) < 1e-9);
    }
    let tightest = &placed["combs"][0]["tightest"];
    let flat = &local["combs"][0]["tightest"];
    assert!(close(number(&tightest["radius"]), number(&flat["radius"])));
    assert!(distance(xyz(&tightest["point"]), moved(xyz(&flat["point"]))) < 1e-9);
    // The radius read where the view shows the curve: the click's point in
    // the component's coordinates.
    let at = xyz(&flat["point"]);
    let read = query(
        &doc,
        json!({"query": "curvature_comb", "items": [curve(&uid, &fitted)],
               "read": {"item": 0, "at": at}}),
    );
    let reading = &read["reading"];
    assert_eq!(reading["state"], json!("bent"), "{reading}");
    assert!(close(number(&reading["radius"]), number(&flat["radius"])));
    assert!(
        distance(xyz(&reading["point"]), moved(at)) < 1e-6,
        "{reading}"
    );
}

/// A 2D sketch (F1) on XY with a circle of radius 8 and an ellipse 12 × 6
/// (tightest radius b²/a = 3 at both ends of its major axis); their ids.
fn circle_and_ellipse() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let circle = command(
        &mut doc,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": [0, 0], "radius": 8}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [40, 0], "major": [52, 0],
               "minor_radius": 6}),
    );
    let s = query(&doc, json!({"query": "sketch", "uid": "F1"}));
    let ellipse = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["geometry"].get("major_radius").is_some())
        .and_then(|e| e["id"].as_str())
        .unwrap_or_else(|| panic!("no ellipse in {s}"))
        .to_owned();
    (doc, made(&circle), ellipse)
}

#[test]
fn the_smallest_radius_and_the_limit_do_not_follow_the_density_or_the_scale() {
    let (doc, circle, ellipse) = circle_and_ellipse();
    let items = json!([curve("F1", &circle), curve("F1", &ellipse)]);
    let ask = |teeth: usize, scale: f64| {
        query(
            &doc,
            json!({"query": "curvature_comb", "items": items, "teeth": teeth, "scale": scale,
                   "limit": 4}),
        )
    };
    let sparse = ask(3, 1.0);
    let dense = ask(900, 50.0);
    for k in 0..2 {
        assert_eq!(
            sparse["combs"][k]["tightest"], dense["combs"][k]["tightest"],
            "{k}"
        );
        assert_eq!(
            sparse["combs"][k]["under"], dense["combs"][k]["under"],
            "{k}"
        );
    }
    assert_eq!(sparse["smallest"], dense["smallest"]);
    assert!(
        close(number(&sparse["smallest"]["radius"]), 3.0),
        "{sparse}"
    );
    assert_eq!(sparse["smallest"]["combs"], json!([1]));
    // The circle's radius 8 is not under 4: nothing marked; the ellipse's
    // ends are, each a portion with refined ends (its seam splits one).
    assert_eq!(sparse["combs"][0]["under"], json!([]));
    let under = sparse["combs"][1]["under"].as_array().unwrap();
    assert!(!under.is_empty(), "{sparse}");
    // Equal to the circle's radius: not under it.
    let equal = query(
        &doc,
        json!({"query": "curvature_comb", "items": [curve("F1", &circle)], "limit": 8}),
    );
    assert_eq!(equal["combs"][0]["under"], json!([]));
    assert!(
        equal["combs"][0]["teeth"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t.get("under").is_none())
    );
    // A limit that is not a length is refused.
    let error = doc
        .query(&json!({"query": "curvature_comb", "items": items, "limit": 0}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("radius limit"), "{error}");
}

fn analyses(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "analyses"}))
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn curvature_combs_are_kept_saved_edited_and_say_when_a_curve_is_gone() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let (fitted, control) = route(&mut doc, "F1");
    let first = command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "curvature_comb",
               "curves": [curve("F1", &fitted)], "teeth": 30, "size": 2, "limit": 5}}),
    );
    assert_eq!(first["name"], json!("CurvatureComb1"), "{first}");
    let second = command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "curvature_comb",
               "curves": [curve("F1", &control)]}}),
    );
    assert_eq!(second["name"], json!("CurvatureComb2"));
    // One shown at a time, each with its own settings.
    let listed = analyses(&doc);
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0]["visible"], json!(false));
    assert_eq!(listed[1]["visible"], json!(true));
    assert_eq!(listed[0]["teeth"], json!(30));
    assert_eq!(listed[0]["limit"], json!(5.0));
    assert!(listed[1].get("teeth").is_none() && listed[1].get("limit").is_none());
    command(
        &mut doc,
        json!({"cmd": "set_analysis_visible", "name": "CurvatureComb1", "visible": true}),
    );
    let listed = analyses(&doc);
    assert_eq!(
        (&listed[0]["visible"], &listed[1]["visible"]),
        (&json!(true), &json!(false))
    );

    // Saved and read back as it was.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["analyses"][0],
        json!({"name": "CurvatureComb1", "type": "curvature_comb",
               "curves": [curve("F1", &fitted)], "teeth": 30, "size": 2.0, "limit": 5.0})
    );
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // Edited: its settings change, the other's stay.
    command(
        &mut doc,
        json!({"cmd": "edit_analysis", "name": "CurvatureComb2", "def": {"type": "curvature_comb",
               "curves": [curve("F1", &control), curve("F1", &fitted)], "teeth": 7}}),
    );
    let listed = analyses(&doc);
    assert_eq!(listed[1]["teeth"], json!(7));
    assert_eq!(listed[0]["teeth"], json!(30));

    // Bad settings are refused.
    for (def, word) in [
        (
            json!({"type": "curvature_comb", "curves": []}),
            "needs a sketch curve",
        ),
        (
            json!({"type": "curvature_comb", "curves": [curve("F1", &fitted)], "teeth": 1}),
            "density",
        ),
        (
            json!({"type": "curvature_comb", "curves": [curve("F1", &fitted)], "limit": -2}),
            "radius limit",
        ),
    ] {
        let error = refused(&mut doc, json!({"cmd": "add_analysis", "def": def}));
        assert!(error.contains(word), "{error}");
    }

    // The fitted spline removed: both analyses that comb it say so in
    // words; the one that kept only it too.
    command(
        &mut doc,
        json!({"cmd": "sketch3d.remove", "sketch": "F1", "items": [fitted]}),
    );
    let listed = analyses(&doc);
    for analysis in &listed {
        let error = analysis["error"].as_str().unwrap_or_default();
        assert!(
            error.contains("one of its curves is not in the design"),
            "{analysis}"
        );
    }
}
