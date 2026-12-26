// SPDX-License-Identifier: MIT
//! Edits that take a tangent handle of a Fit Point Spline away (mitcad#6586,
//! found with GitHub mitcad/Mitcad#1920), through the command interface:
//! Remove Point of an open spline's end drops the constraints and
//! dimensions on the handle the next fit point loses, and undo brings them
//! back; Join Open Ends on a spline whose two ends have tangents of their
//! own holds the ends together and keeps both tangents. With the mock
//! kernel.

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
    let s: Value = serde_json::from_str(&answer).unwrap();
    assert!(s["error"].is_null(), "{s}");
    s
}

/// A new document with Sketch1 (F1) and a spline: the document, the spline
/// and its fit points.
fn with_spline(points: Value, tangents: Value) -> (Document<MockKernel>, String, Vec<String>) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let mut cmd = json!({"cmd": "sketch.spline", "sketch": "F1", "points": points});
    if !tangents.is_null() {
        cmd["tangents"] = tangents;
    }
    let made = command(&mut d, cmd);
    let curve = made["made"][0].as_str().unwrap().to_owned();
    let points = strings(&entity(&sketch(&d), &curve)["points"]);
    (d, curve, points)
}

fn strings(list: &Value) -> Vec<String> {
    list.as_array()
        .map(|a| a.iter().map(|v| v.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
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

/// The ids of the sketch's constraints and dimensions, sorted.
fn relations(s: &Value) -> Vec<String> {
    let mut ids: Vec<String> = ["constraints", "dimensions"]
        .iter()
        .flat_map(|list| s[*list].as_array().unwrap())
        .map(|k| k["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

/// A fit point's own tangent.
fn own(s: &Value, curve: &str, point: &str) -> [f64; 2] {
    let e = entity(s, curve);
    let t = e["tangents"]
        .as_array()
        .and_then(|list| list.iter().find(|t| t["point"] == point))
        .unwrap_or_else(|| panic!("{point} has no tangent of its own: {e}"));
    [0, 1].map(|i| t["tangent"][i].as_f64().unwrap())
}

fn sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort();
    list
}

#[test]
fn remove_point_at_an_end_drops_what_names_the_handle_that_goes() {
    let (mut d, c, p) = with_spline(json!([[0, 0], [20, 10], [40, 0], [60, 10]]), Value::Null);
    let handle = |point: &str, side: &str| format!("{c}:{point}:{side}");
    let constrain = |d: &mut Document<MockKernel>, constraint: Value| {
        let made = command(
            d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": constraint}),
        );
        made["constraints"][0].as_str().unwrap().to_owned()
    };
    let measure = |d: &mut Document<MockKernel>, handle: String, how: (&str, Value)| {
        let mut cmd = json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                             "dimension": {"type": "handle_length", "handle": handle}});
        cmd[how.0] = how.1;
        command(d, cmd)["dimensions"][0]
            .as_str()
            .unwrap()
            .to_owned()
    };
    // The point before the end: a length on its outer handle, that handle
    // equal to the one before, and its inner handle level.
    let length = measure(&mut d, handle(&p[2], "after"), ("value", json!(8.0)));
    let equal = constrain(
        &mut d,
        json!({"type": "handle_equal", "a": handle(&p[1], "after"), "b": handle(&p[2], "after")}),
    );
    let level = constrain(
        &mut d,
        json!({"type": "handle_horizontal", "handle": handle(&p[2], "before")}),
    );
    // The point after the start: its outer handle measured only.
    let driven = measure(&mut d, handle(&p[1], "before"), ("driven", json!(true)));
    let before = sketch(&d);
    let all = sorted(vec![
        length.clone(),
        equal.clone(),
        level.clone(),
        driven.clone(),
    ]);
    assert_eq!(relations(&before), all);

    let remove = |d: &mut Document<MockKernel>, point: &str| {
        command(
            d,
            json!({"cmd": "sketch.remove_spline_point", "sketch": "F1", "curve": c, "point": point}),
        )
    };
    let undo = |d: &mut Document<MockKernel>| {
        command(d, json!({"cmd": "undo"}));
        let s = sketch(d);
        assert_eq!(relations(&s), all);
        assert_eq!(strings(&entity(&s, &c)["points"]), p);
        for point in &p[1..3] {
            let (was, now) = (own(&before, &c, point), own(&s, &c, point));
            assert!(
                (was[0] - now[0]).hypot(was[1] - now[1]) < 1e-9,
                "{point}: {was:?} {now:?}"
            );
        }
    };

    // The end: the length and the Equal go with the handle, named in the
    // answer; the level inner handle stays and holds.
    let result = remove(&mut d, &p[3]);
    assert_eq!(d.undo_label(), Some("Remove Spline Point in Sketch1"));
    assert_eq!(
        sorted(strings(&result["removed"])),
        sorted(vec![p[3].clone(), length.clone(), equal.clone()]),
        "{result}"
    );
    let s = sketch(&d);
    assert_eq!(strings(&entity(&s, &c)["points"]), p[..3]);
    assert_eq!(relations(&s), sorted(vec![level.clone(), driven.clone()]));
    let end = own(&s, &c, &p[2]);
    assert!(end[0] > 0.1 && end[1].abs() < 1e-6, "{end:?}");
    undo(&mut d);

    // The start: only the driven length names the handle before p2.
    let result = remove(&mut d, &p[0]);
    assert_eq!(
        sorted(strings(&result["removed"])),
        sorted(vec![p[0].clone(), driven]),
        "{result}"
    );
    assert_eq!(
        relations(&sketch(&d)),
        sorted(vec![length, equal, level.clone()])
    );
    undo(&mut d);
}

#[test]
fn join_open_ends_keeps_both_own_tangents_of_a_splines_ends() {
    let (mut d, c, p) = with_spline(
        json!([[0, 0], [12, 8], [24, 0], [12, -8], [0.04, 0]]),
        json!([[0.9, 0.5], null, null, null, [-1.1, 0.4]]),
    );
    let before = sketch(&d);
    let result = command(
        &mut d,
        json!({"cmd": "sketch.join_open_ends", "sketch": "F1"}),
    );
    assert_eq!(result["changed"], true, "{result}");
    let repair = &result["repair"];
    assert_eq!(
        repair["after"],
        json!({"open": 0, "closed": 1, "loose_ends": 0})
    );
    let pair = &repair["joined"][0];
    assert_eq!(pair["point"], p[0].as_str(), "{result}");
    assert_eq!(pair["gone"], Value::Null, "{result}");
    let held = pair["held"].as_str().unwrap();
    assert_eq!(strings(&result["constraints"]), [held], "{result}");

    let s = sketch(&d);
    assert_eq!(relations(&s), [held]);
    assert_eq!(s["constraints"][0]["type"], "coincident", "{s}");
    assert_eq!(strings(&entity(&s, &c)["points"]), p);
    for (point, tangent) in [(&p[0], [0.9, 0.5]), (&p[4], [-1.1, 0.4])] {
        let t = own(&s, &c, point);
        assert!(
            (t[0] - tangent[0]).hypot(t[1] - tangent[1]) < 1e-6,
            "{point}: {t:?}"
        );
    }
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert_eq!(s["entities"], before["entities"]);
    assert_eq!(s["constraints"], before["constraints"]);
}
