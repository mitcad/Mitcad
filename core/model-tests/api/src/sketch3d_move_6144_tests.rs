// SPDX-License-Identifier: MIT
//! Move/Copy in a 3D sketch through the JSON api (`sketch3d.move`,
//! mitcad#6144), with the mock kernel: a line and an arc translated along
//! Z; three lines turned about another line of the sketch, about a body's
//! edge and about the design's axis on a tilted frame; Point to Point; a
//! copy with its relations; what holds a move said in words; each a single
//! undo step; refusals in words with nothing changed.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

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

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch3d", "uid": uid}).to_string())
            .unwrap_or_else(|e| panic!("{uid}: {e}")),
    )
    .unwrap()
}

fn made(result: &Value) -> String {
    result["made"][0].as_str().unwrap().to_owned()
}

fn xyz(value: &Value) -> [f64; 3] {
    let a = value
        .as_array()
        .unwrap_or_else(|| panic!("{value} is not a point"));
    [0, 1, 2].map(|k| a[k].as_f64().unwrap())
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= TOL)
}

/// Each point's local place (`at`) and place in the design (`position`).
fn points(doc: &Document<MockKernel>, uid: &str) -> BTreeMap<String, ([f64; 3], [f64; 3])> {
    sketch(doc, uid)["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["id"].as_str().unwrap().to_owned(),
                (xyz(&p["at"]), xyz(&p["position"])),
            )
        })
        .collect()
}

/// A line of sketch `uid`: its id and its ends' ids.
fn line(
    doc: &mut Document<MockKernel>,
    uid: &str,
    start: Value,
    end: Value,
) -> (String, [String; 2]) {
    let id = made(&command(
        doc,
        json!({"cmd": "sketch3d.add_line", "sketch": uid, "start": start, "end": end}),
    ));
    let curve = curve(doc, uid, &id);
    let ends = ["start", "end"].map(|end| curve[end].as_str().unwrap().to_owned());
    (id, ends)
}

fn curve(doc: &Document<MockKernel>, uid: &str, id: &str) -> Value {
    sketch(doc, uid)["curves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == json!(id))
        .unwrap_or_else(|| panic!("no {id}"))
        .clone()
}

/// The points `moved` where `image` takes them, every other one where it
/// was.
fn assert_moved(
    before: &BTreeMap<String, ([f64; 3], [f64; 3])>,
    after: &BTreeMap<String, ([f64; 3], [f64; 3])>,
    moved: &[&String],
    image: impl Fn([f64; 3]) -> [f64; 3],
) {
    for (id, (at, _)) in before {
        let want = if moved.contains(&id) { image(*at) } else { *at };
        assert!(
            near(after[id].0, want),
            "{id} at {:?}, wanted {want:?}",
            after[id].0
        );
    }
}

/// The reported case: several points and curves moved along Z, one undo
/// step that takes it back.
#[test]
fn a_line_and_an_arc_move_along_z_as_one_undo_step() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let (l, [a, b]) = line(&mut doc, "F1", json!([10, 2, 0]), json!([20, 4, 6]));
    let arc = made(&command(
        &mut doc,
        json!({"cmd": "sketch3d.add_arc", "sketch": "F1", "mode": "center", "start": b,
               "end": [26, 10, 9], "center": [26, 4, 6], "normal": [0.3, 0.5, 1.0]}),
    ));
    let (_, [c, d]) = line(&mut doc, "F1", json!([0, 50, 0]), json!([10, 50, 0]));
    let shape = curve(&doc, "F1", &arc);
    let [center, end] = ["center", "end"].map(|p| shape[p].as_str().unwrap().to_owned());
    let before = points(&doc, "F1");
    let moved = command(
        &mut doc,
        json!({"cmd": "sketch3d.move", "sketch": "F1", "entities": [l, arc, c],
               "by": [0, 0, 10]}),
    );
    assert!(moved["held"].is_null(), "{moved}");
    assert!(moved["made"].is_null(), "{moved}");
    assert_eq!(doc.undo_label(), Some("Move in 3DSketch1"));
    let after = points(&doc, "F1");
    assert_moved(&before, &after, &[&a, &b, &center, &end, &c], |p| {
        [p[0], p[1], p[2] + 10.0]
    });
    assert!(near(after[&d].0, [10.0, 50.0, 0.0]));
    let now = curve(&doc, "F1", &arc);
    assert!(
        near(
            xyz(&now["geometry"]["normal"]),
            xyz(&shape["geometry"]["normal"])
        ),
        "{now}"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(points(&doc, "F1"), before);
}

/// Three joined lines a quarter turn about another line of the sketch,
/// which stays; their relations turn with them.
#[test]
fn three_lines_turn_about_a_line_of_the_sketch() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let (axis, _) = line(&mut doc, "F1", json!([5, 5, 0]), json!([5, 5, 30]));
    let (l1, [p, q]) = line(&mut doc, "F1", json!([15, 5, 0]), json!([25, 5, 0]));
    let (l2, [_, r]) = line(&mut doc, "F1", json!(q), json!([25, 5, 8]));
    let (l3, [_, s]) = line(&mut doc, "F1", json!(r), json!([30, 12, 8]));
    command(
        &mut doc,
        json!({"cmd": "sketch3d.add_constraint", "sketch": "F1",
               "constraint": {"type": "align", "line": l1, "axis": "x"}}),
    );
    let before = points(&doc, "F1");
    let turn = |entities: Value, axis: &str| {
        json!({"cmd": "sketch3d.move", "sketch": "F1", "entities": entities,
               "rotate": {"axis": {"reference": {"sketch": "F1", "curve": axis}},
                          "angle": FRAC_PI_2}})
    };
    let moved = command(&mut doc, turn(json!([l1, l2, l3]), &axis));
    assert!(moved["held"].is_null(), "{moved}");
    assert_eq!(doc.undo_label(), Some("Move in 3DSketch1"));
    let after = points(&doc, "F1");
    assert_moved(&before, &after, &[&p, &q, &r, &s], |p| {
        [5.0 - (p[1] - 5.0), 5.0 + (p[0] - 5.0), p[2]]
    });
    let now = sketch(&doc, "F1");
    let align = now["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["type"] == "align")
        .unwrap_or_else(|| panic!("{now}"));
    assert_eq!(align["axis"], "y", "{align}");

    // The axis among what turns, a curve that is no line: said in words,
    // nothing changed.
    let refused = rejected(&mut doc, turn(json!([l1, axis]), &axis));
    assert!(refused.contains("one of the lines to turn"), "{refused}");
    let circle = made(&command(
        &mut doc,
        json!({"cmd": "sketch3d.add_circle", "sketch": "F1", "center": [0, 0, 0],
               "radius": 4, "normal": [0, 0, 1]}),
    ));
    let still = points(&doc, "F1");
    let refused = rejected(&mut doc, turn(json!([l1]), &circle));
    assert!(refused.contains("a straight line"), "{refused}");
    assert_eq!(points(&doc, "F1"), still);
}

/// About a body's edge, and on a sketch whose frame is tilted against the
/// design about the design's Z axis and the sketch's own.
#[test]
fn a_turn_takes_an_edge_and_the_designs_axes() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 40, "width": 30, "height": 20, "operation": "new_body"}}),
    );
    let edge = "E{F1:side0|F1:side1}"
        .parse::<mitcad_model::topo::TopoName>()
        .unwrap()
        .to_string();
    doc.kernel().edge_curves.borrow_mut().insert(
        edge.clone(),
        CurveGeometry::Line {
            start: [40.0, 0.0, 0.0],
            end: [40.0, 0.0, 20.0],
        },
    );
    command(&mut doc, json!({"cmd": "sketch3d.create", "support": "xz"}));
    let (l, [a, b]) = line(&mut doc, "F2", json!([50, 3, 2]), json!([60, 7, 9]));
    for (axis, x) in [
        (json!({"reference": {"body": "F1.b0", "edge": edge}}), 40.0),
        (json!({"reference": "z"}), 0.0),
    ] {
        let before = points(&doc, "F2");
        command(
            &mut doc,
            json!({"cmd": "sketch3d.move", "sketch": "F2", "entities": [l],
                   "rotate": {"axis": axis, "angle": FRAC_PI_2}}),
        );
        let after = points(&doc, "F2");
        for p in [&a, &b] {
            // Right-handed about the design's vertical through (x, 0).
            let from = before[p].1;
            let want = [x - from[1], from[0] - x, from[2]];
            assert!(near(after[p].1, want), "{p}: {:?} {want:?}", after[p].1);
        }
    }
    // The sketch's own Z axis where none is given.
    let before = points(&doc, "F2");
    command(
        &mut doc,
        json!({"cmd": "sketch3d.move", "sketch": "F2", "entities": [l],
               "rotate": {"angle": FRAC_PI_2}}),
    );
    assert_moved(&before, &points(&doc, "F2"), &[&a, &b], |p| {
        [-p[1], p[0], p[2]]
    });
}

/// From one point to another, and a copy with the relations among the
/// copied lines only; the originals stay.
#[test]
fn point_to_point_and_a_copy_with_its_relations() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let (l1, [a, b]) = line(&mut doc, "F1", json!([0, 0, 0]), json!([10, 0, 0]));
    let (l2, [_, c]) = line(&mut doc, "F1", json!(b), json!([10, 6, 3]));
    command(
        &mut doc,
        json!({"cmd": "sketch3d.add_constraint", "sketch": "F1",
               "constraint": {"type": "perpendicular", "a": l1, "b": l2}}),
    );
    let before = points(&doc, "F1");
    command(
        &mut doc,
        json!({"cmd": "sketch3d.move", "sketch": "F1", "entities": [l1, l2],
               "from": a, "to": [1, 2, 3]}),
    );
    let after = points(&doc, "F1");
    assert_moved(&before, &after, &[&a, &b, &c], |p| {
        [p[0] + 1.0, p[1] + 2.0, p[2] + 3.0]
    });

    let copy = command(
        &mut doc,
        json!({"cmd": "sketch3d.move", "sketch": "F1", "entities": [l1, l2],
               "by": [0, 0, 10], "copy": true}),
    );
    assert_eq!(doc.undo_label(), Some("Copy in 3DSketch1"));
    assert_eq!(copy["made"].as_array().unwrap().len(), 2, "{copy}");
    assert_eq!(copy["points"].as_array().unwrap().len(), 3, "{copy}");
    let both = points(&doc, "F1");
    assert_moved(&after, &both, &[], |p| p);
    for (from, to) in [(&l1, &copy["made"][0]), (&l2, &copy["made"][1])] {
        let (from, to) = (
            curve(&doc, "F1", from),
            curve(&doc, "F1", to.as_str().unwrap()),
        );
        for end in ["start", "end"] {
            let p = both[from[end].as_str().unwrap()].0;
            let q = both[to[end].as_str().unwrap()].0;
            assert!(near(q, [p[0], p[1], p[2] + 10.0]), "{end}: {p:?} {q:?}");
        }
    }
    let now = sketch(&doc, "F1");
    let square: Vec<&Value> = now["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["type"] == "perpendicular")
        .collect();
    assert_eq!(square.len(), 2, "{now}");
    assert_eq!(square[1]["a"], copy["made"][0]);
    assert_eq!(square[1]["b"], copy["made"][1]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(points(&doc, "F1"), after);
}

/// What holds a moved point is said in words, how far short with it, and
/// for agents by its id; the relation is kept.
#[test]
fn a_held_move_says_what_holds_it() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let (l, [a, b]) = line(&mut doc, "F1", json!([0, 0, 0]), json!([10, 0, 0]));
    command(
        &mut doc,
        json!({"cmd": "sketch3d.fix", "sketch": "F1", "points": [a]}),
    );
    let fix = sketch(&doc, "F1")["constraints"][0]["id"].clone();
    let moved = command(
        &mut doc,
        json!({"cmd": "sketch3d.move", "sketch": "F1", "entities": [l], "by": [0, 0, 2.5]}),
    );
    assert_eq!(moved["held"]["by"], "fixed", "{moved}");
    assert_eq!(moved["held"]["relations"], json!([fix]), "{moved}");
    assert_eq!(moved["held"]["points"], json!([a]), "{moved}");
    assert!((moved["held"]["short"].as_f64().unwrap() - 2.5).abs() <= TOL);
    let warning = moved["warnings"][0].as_str().unwrap();
    assert!(
        warning.starts_with("the move stops 2.50 mm short: a fixed point holds the geometry"),
        "{warning}"
    );
    let after = points(&doc, "F1");
    assert!(near(after[&a].0, [0.0; 3]));
    assert!(near(after[&b].0, [10.0, 0.0, 2.5]));
}

#[test]
fn refusals_are_in_words_and_change_nothing() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let (l, _) = line(&mut doc, "F1", json!([0, 0, 0]), json!([10, 0, 0]));
    let ellipse = made(&command(
        &mut doc,
        json!({"cmd": "sketch3d.add_ellipse", "sketch": "F1", "center": [0, 40, 0],
               "major": [10, 40, 0], "minor_radius": 4, "plane": "xy"}),
    ));
    let before = doc.to_json();
    let by = json!([0, 0, 1]);
    for (fields, words) in [
        (
            json!({"entities": [ellipse], "by": by}),
            "lines, arcs, circles and splines",
        ),
        (
            json!({"entities": ["t5"], "by": by}),
            "lines, arcs, circles and splines",
        ),
        (json!({"entities": [], "by": by}), "pick points or curves"),
        (
            json!({"entities": [l], "by": ["w", 0, 0]}),
            "read once, so it cannot follow parameters",
        ),
        (
            json!({"entities": [l], "from": [0, "h", 0], "to": [1, 0, 0]}),
            "read once, so it cannot follow parameters",
        ),
        (
            json!({"entities": [l], "by": [1, 2]}),
            "takes three coordinates",
        ),
        (json!({"entities": [l]}), "give one of them"),
        (
            json!({"entities": [l], "by": by, "rotate": {"angle": 1}}),
            "give one of them",
        ),
        (
            json!({"entities": [l], "from": [0, 0, 0]}),
            "give one of them",
        ),
    ] {
        let mut call = fields;
        call["cmd"] = json!("sketch3d.move");
        call["sketch"] = json!("F1");
        let refused = rejected(&mut doc, call.clone());
        assert!(refused.contains(words), "{call}: {refused}");
    }
    assert_eq!(doc.to_json(), before);
}
