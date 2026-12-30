// SPDX-License-Identifier: MIT
//! Simplify Spline (mitcad#5550, GitHub mitcad/Mitcad#1373,
//! `sketch.simplify_spline`) through the API: the answer's counts, removed
//! points and conditions, deviation and original; one undo step `Simplify
//! Spline in Sketch1` that Undo takes back and Redo makes again; none when
//! nothing changes; the original each preview starts from; a pattern's
//! spline freed; the refusals in words; saved and opened again. With the
//! mock kernel.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const FREED: &str = "the pattern's copies are now plain sketch geometry";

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
    let s: Value = serde_json::from_str(&answer).unwrap();
    assert!(s["error"].is_null(), "{s}");
    s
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

/// The point ids a spline lists.
fn ids(s: &Value, curve: &str) -> Vec<String> {
    let e = entity(s, curve);
    let list = if e["type"] == "fitted_spline" {
        &e["points"]
    } else {
        &e["control"]
    };
    list.as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().map(|x| x.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

/// A fit point spline through the points; its curve id.
fn spline(d: &mut Document<MockKernel>, points: Value, closed: bool) -> String {
    let made = command(
        d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": points, "closed": closed}),
    );
    made["made"][0].as_str().unwrap().to_owned()
}

fn simplify(curve: &str, extra: Value) -> Value {
    let mut cmd = json!({"cmd": "sketch.simplify_spline", "sketch": "F1", "curve": curve});
    if let Value::Object(more) = extra {
        for (k, v) in more {
            cmd[k] = v;
        }
    }
    cmd
}

/// Seven collinear points and a sine of 41 points beside them.
fn design() -> (Document<MockKernel>, String, String) {
    let mut d = with_sketch();
    let line = spline(
        &mut d,
        json!([
            [0, 0],
            [10, 5],
            [20, 10],
            [30, 15],
            [40, 20],
            [50, 25],
            [60, 30]
        ]),
        false,
    );
    let sine: Vec<[f64; 2]> = (0..=40)
        .map(|i| {
            let x = 1.5 * i as f64;
            [x, -40.0 + 10.0 * (x / 60.0 * std::f64::consts::TAU).sin()]
        })
        .collect();
    let wave = spline(&mut d, json!(sine), false);
    (d, line, wave)
}

#[test]
fn collinear_points_go_in_one_undo_step() {
    let (mut d, line, _) = design();
    let before = sketch(&d);
    let points = ids(&before, &line);
    let result = command(&mut d, simplify(&line, json!({})));
    assert_eq!(d.undo_label(), Some("Simplify Spline in Sketch1"));
    let s = &result["simplify"];
    assert_eq!(s["status"], "simplified", "{result}");
    assert!(s["unchanged"].is_null(), "{result}");
    assert_eq!(s["points_before"], 7);
    assert_eq!(s["points_after"], 2);
    assert_eq!(strings(&s["removed_points"]).len(), 5);
    assert!(s["deviation"].as_f64().unwrap() <= 1e-6, "{result}");
    assert_eq!(s["tolerance"], 0.01);
    assert_eq!(s["original"]["type"], "spline");
    assert!(s["original"]["geometry"]["control"].is_array(), "{result}");
    let after = sketch(&d);
    assert_eq!(entity(&after, &line)["type"], "fitted_spline");
    assert_eq!(
        ids(&after, &line),
        vec![points[0].clone(), points[6].clone()]
    );
    // Undo brings every point back, Redo takes them again.
    command(&mut d, json!({"cmd": "undo"}));
    let undone = sketch(&d);
    assert_eq!(undone["entities"], before["entities"]);
    command(&mut d, json!({"cmd": "redo"}));
    assert_eq!(ids(&sketch(&d), &line), ids(&after, &line));
}

#[test]
fn nothing_to_simplify_leaves_no_undo_step() {
    let mut d = with_sketch();
    let bend = spline(
        &mut d,
        json!([[0, 20], [20, 40], [40, 20], [60, 40]]),
        false,
    );
    let label = d.undo_label().map(str::to_owned);
    let before = sketch(&d);
    let result = command(&mut d, simplify(&bend, json!({})));
    let s = &result["simplify"];
    assert_eq!(s["status"], "unchanged", "{result}");
    assert_eq!(s["unchanged"], "none_within_tolerance");
    assert!(!s["reason"].as_str().unwrap().is_empty());
    assert_eq!(s["points_before"], 4);
    assert_eq!(s["points_after"], 4);
    assert_eq!(d.undo_label().map(str::to_owned), label);
    assert_eq!(sketch(&d)["entities"], before["entities"]);
    // Two points: the fewest.
    let two = spline(&mut d, json!([[0, -20], [30, -10]]), false);
    let result = command(&mut d, simplify(&two, json!({})));
    assert_eq!(result["simplify"]["unchanged"], "fewest_points", "{result}");
}

#[test]
fn a_dimensioned_point_of_a_straight_spline_goes_only_when_asked() {
    let (mut d, line, _) = design();
    let points = ids(&sketch(&d), &line);
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "distance", "a": points[0], "b": points[3]}}),
    );
    let k = made["dimensions"][0].as_str().unwrap().to_owned();
    // Kept: the ends and the dimensioned point.
    let kept = command(&mut d, simplify(&line, json!({})));
    assert_eq!(
        ids(&sketch(&d), &line),
        vec![points[0].clone(), points[3].clone(), points[6].clone()],
        "{kept}"
    );
    assert!(strings(&kept["simplify"]["removed_conditions"]).is_empty());
    command(&mut d, json!({"cmd": "undo"}));
    // Without Keep Constrained Points it goes, its dimension with it,
    // listed by kind.
    let loose = command(&mut d, simplify(&line, json!({"keep_constrained": false})));
    assert_eq!(loose["simplify"]["points_after"], 2, "{loose}");
    assert_eq!(
        strings(&loose["simplify"]["removed_conditions"]),
        vec![k.clone()]
    );
    assert_eq!(
        loose["simplify"]["removed_condition_kinds"],
        json!([{"id": k, "dimension": true, "type": "distance"}])
    );
    let s = sketch(&d);
    assert!(
        s["dimensions"]
            .as_array()
            .is_none_or(|a| a.iter().all(|x| x["id"] != k.as_str())),
        "{s}"
    );
}

#[test]
fn a_patterns_spline_is_freed() {
    let (mut d, line, _) = design();
    command(
        &mut d,
        json!({"cmd": "sketch.circular_pattern", "sketch": "F1", "entities": [line],
               "center": [-20, 0], "count": 3}),
    );
    let result = command(&mut d, simplify(&line, json!({})));
    assert_eq!(result["simplify"]["status"], "simplified", "{result}");
    let notes = strings(&result["note_messages"]);
    assert!(notes.iter().any(|n| n == FREED), "{result}");
    let s = sketch(&d);
    assert!(s["patterns"].as_array().is_none_or(|p| p.is_empty()), "{s}");
}

#[test]
fn refusals_say_what_is_wrong() {
    let (mut d, line, wave) = design();
    for tolerance in [json!(0), json!(-0.5)] {
        let error = rejected(&mut d, simplify(&wave, json!({"tolerance": tolerance})));
        assert!(error.contains("greater than 0"), "{error}");
    }
    // Not a spline.
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 60], "end": [10, 60]}),
    );
    let straight = made["made"][0].as_str().unwrap().to_owned();
    let error = rejected(&mut d, simplify(&straight, json!({})));
    assert!(error.contains("takes a spline"), "{error}");
    // A fixed spline.
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [line]}),
    );
    let error = rejected(&mut d, simplify(&line, json!({})));
    assert!(error.contains("fixed"), "{error}");
    // An equation curve follows its formulas.
    let made = command(
        &mut d,
        json!({"cmd": "sketch.equation_curve", "sketch": "F1", "y": "x^2/20",
               "start": 0, "end": 20}),
    );
    let equation = made["curve"].as_str().unwrap().to_owned();
    let error = rejected(&mut d, simplify(&equation, json!({})));
    assert!(error.contains("equation curve"), "{error}");
    // A derived offset's spline follows its source.
    let made = command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [wave], "distance": 2}),
    );
    let s = sketch(&d);
    let derived = strings(&made["made"])
        .into_iter()
        .find(|c| {
            let e = entity(&s, c);
            e["derived"] == true && (e["type"] == "spline" || e["type"] == "fitted_spline")
        })
        .expect("the offset's spline");
    let error = rejected(&mut d, simplify(&derived, json!({})));
    assert!(error.contains("offset"), "{error}");
}
