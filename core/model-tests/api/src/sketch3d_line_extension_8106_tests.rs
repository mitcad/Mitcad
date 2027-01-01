// SPDX-License-Identifier: MIT
//! A 3D sketch's Line that runs on past the two points it is drawn through
//! (`sketch3d.add_line`'s `start_extension` and `end_extension`,
//! mitcad#8106), through the JSON api with the mock kernel: one line, the
//! points on it with their sources, the extensions editable down to zero,
//! and refused values leaving the sketch as it was.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Doc, uid: &str) -> Value {
    let query = json!({"query": "sketch3d", "uid": uid});
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// Where the point `id` of `sketch` is.
fn at(sketch: &Value, id: &Value) -> [f64; 3] {
    let points = sketch["points"].as_array().unwrap();
    let point = points.iter().find(|p| p["id"] == *id).unwrap();
    [0, 1, 2].map(|k| point["at"][k].as_f64().unwrap())
}

/// The ends of the only line of the sketch.
fn ends(sketch: &Value) -> [[f64; 3]; 2] {
    let curves = sketch["curves"].as_array().unwrap();
    assert_eq!(curves.len(), 1, "{sketch}");
    assert_eq!(curves[0]["type"], "line");
    ["start", "end"].map(|end| at(sketch, &curves[0][end]))
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= TOL)
}

/// Two points of F1 50 mm apart at different heights, `(0, 0, 10)` and
/// `(30, 0, 50)`, and the empty 3D sketch F2.
fn two_points() -> Doc {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    for place in [[0, 0, 10], [30, 0, 50]] {
        command(
            &mut doc,
            json!({"cmd": "sketch3d.add_point", "sketch": "F1", "at": place}),
        );
    }
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    doc
}

/// Along the line from the first of the two points to the second.
fn along(by: f64) -> [f64; 3] {
    [0.6 * by, 0.0, 10.0 + 0.8 * by]
}

#[test]
fn a_line_runs_on_past_both_points_and_follows_them() {
    let mut doc = two_points();
    let source = |p: &str| json!({"sketch": "F1", "point": p});
    let made = command(
        &mut doc,
        json!({"cmd": "sketch3d.add_line", "sketch": "F2",
               "start": [0, 0, 10], "end": [30, 0, 50],
               "start_source": source("p1"), "end_source": source("p2"),
               "start_extension": "3 mm", "end_extension": "7 mm"}),
    );
    let check = |doc: &Doc, start: f64, end: f64| {
        let s = sketch(doc, "F2");
        let [a, b] = ends(&s);
        assert!(near(a, along(start)) && near(b, along(end)), "{a:?} {b:?}");
        assert!(near(at(&s, &made["through"][0]), along(0.0)), "{s}");
        assert!(near(at(&s, &made["through"][1]), along(50.0)), "{s}");
        assert_eq!(s["status"]["fully_constrained"], true, "{s}");
        assert_eq!(s["status"]["redundant"], json!([]), "{s}");
    };
    check(&doc, -3.0, 57.0);
    let [first, last] = [0, 1].map(|k| made["dimensions"][k].clone());

    // Changed, to zero and back; one undo step each.
    let set = |doc: &mut Doc, dimension: &Value, value: Value| {
        doc.command(
            &json!({"cmd": "sketch3d.set_dimension", "sketch": "F2",
                    "dimension": dimension, "value": value})
            .to_string(),
        )
    };
    set(&mut doc, &last, json!(0)).unwrap();
    check(&doc, -3.0, 50.0);
    set(&mut doc, &last, json!(12)).unwrap();
    check(&doc, -3.0, 62.0);
    let before = doc.to_json();
    let error = set(&mut doc, &first, json!(-1)).unwrap_err().to_string();
    assert!(error.contains("negative"), "{error}");
    assert_eq!(doc.to_json(), before);

    // Saved and read again, undone and redone.
    let mut back = Document::from_json(&before, MockKernel::default()).unwrap();
    back.recompute();
    check(&back, -3.0, 62.0);
    doc.undo();
    check(&doc, -3.0, 50.0);
    doc.redo();
    check(&doc, -3.0, 62.0);

    // The first point's source moves: the line goes through both still.
    command(
        &mut doc,
        json!({"cmd": "sketch3d.drag", "sketch": "F1", "points": [{"point": "p1", "to": [30, 0, 10]}]}),
    );
    let [a, b] = ends(&sketch(&doc, "F2"));
    assert!(
        near(a, [30.0, 0.0, 7.0]) && near(b, [30.0, 0.0, 62.0]),
        "{a:?} {b:?}"
    );
}

#[test]
fn one_end_a_reversed_order_an_axis_and_refusals() {
    let mut doc = two_points();
    let line = |start: Value, end: Value, more: Value| {
        let mut c = json!({"cmd": "sketch3d.add_line", "sketch": "F2", "start": start, "end": end});
        for (key, value) in more.as_object().unwrap() {
            c[key] = value.clone();
        }
        c
    };
    // Refused, and nothing changes: a negative value, two points at one
    // place, a length with no axis to measure it along.
    let before = doc.to_json();
    for (end, more, words) in [
        ([0, 0, 50], json!({"start_extension": -2}), "negative"),
        ([0, 0, 10], json!({"end_extension": 5}), "no length"),
        (
            [0, 0, 50],
            json!({"end_extension": 5, "length": 40}),
            "needs the axis",
        ),
    ] {
        let c = line(json!([0, 0, 10]), json!(end), more);
        let error = doc.command(&c.to_string()).unwrap_err().to_string();
        assert!(error.contains(words), "{error}");
        assert_eq!(doc.to_json(), before);
    }

    // (start, end, options, the line's ends)
    let up = |z: f64| [0.0, 0.0, z];
    for (start, end, more, wanted) in [
        // The second point first: each extension stays with its own end.
        (
            [0, 0, 60],
            [0, 0, 10],
            json!({"start_extension": 3, "end_extension": 7}),
            [up(63.0), up(3.0)],
        ),
        // One end; the other is the point itself.
        (
            [0, 0, 10],
            [0, 0, 60],
            json!({"start_extension": 0, "end_extension": 7}),
            [up(10.0), up(67.0)],
        ),
        // A typed length along an axis is between the points.
        (
            [0, 0, 60],
            [0, 0, 10],
            json!({"axis": "z", "sense": "negative", "length": 40, "end_extension": 7}),
            [up(60.0), up(13.0)],
        ),
        // None: an ordinary line.
        (
            [0, 0, 10],
            [0, 0, 60],
            json!({"start_extension": 0, "end_extension": 0}),
            [up(10.0), up(60.0)],
        ),
    ] {
        let extended = more["end_extension"] != 0;
        let made = command(&mut doc, line(json!(start), json!(end), more));
        assert_eq!(made.get("through").is_some(), extended, "{made}");
        let [a, b] = ends(&sketch(&doc, "F2"));
        assert!(near(a, wanted[0]) && near(b, wanted[1]), "{a:?} {b:?}");
        doc.undo();
    }
}
