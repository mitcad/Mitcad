// SPDX-License-Identifier: MIT
//! Mirror, Rectangular Pattern and Circular Pattern of a 3D sketch through
//! the JSON api (mitcad#4707), with the mock kernel: copies of lines, arcs
//! and splines at different heights across the sketch's own planes and
//! about the design's axes on a tilted sketch frame; each a single undo
//! step; copies that follow a dragged original and a changed parameter,
//! and another sketch's point attached to a copy with them, also after the
//! design is saved and opened again; a pattern removed keeps its copies; a
//! sketch in its plane converts to 2D with its copies; refusals in words.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::Document;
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
fn points(sketch: &Value) -> BTreeMap<String, ([f64; 3], [f64; 3])> {
    sketch["points"]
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

/// The point copies of instance `index` of pattern `n`: original to copy.
fn copied_points(sketch: &Value, n: usize, index: [u32; 3]) -> Vec<(String, String)> {
    let copy = sketch["patterns"][n]["copies"]
        .as_array()
        .unwrap_or_else(|| panic!("{sketch}"))
        .iter()
        .find(|c| c["index"] == json!(index))
        .unwrap_or_else(|| panic!("no copy {index:?}: {sketch}"))
        .clone();
    copy["entities"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(from, _)| from.starts_with('p'))
        .map(|(from, to)| (from.clone(), to.as_str().unwrap().to_owned()))
        .collect()
}

/// Every point copy of instance `index` where `image` takes its
/// original's place (`design`: in the design, else local).
fn assert_images(
    sketch: &Value,
    n: usize,
    index: [u32; 3],
    design: bool,
    image: impl Fn([f64; 3]) -> [f64; 3],
) {
    let places = points(sketch);
    let pairs = copied_points(sketch, n, index);
    assert!(!pairs.is_empty());
    for (from, to) in pairs {
        let pick = |id: &str| {
            let (at, position) = places[id];
            if design { position } else { at }
        };
        let want = image(pick(&from));
        assert!(
            near(pick(&to), want),
            "{to} (copy of {from} in {index:?}) at {:?}, wanted {want:?}",
            pick(&to)
        );
    }
}

/// A line rising from the sketch plane, an arc joined to its end and a
/// spline through points at three heights from the arc's end, in 3D
/// sketch `uid`: their curve ids and the line's end.
fn shapes(doc: &mut Document<MockKernel>, uid: &str) -> (Vec<String>, String) {
    let line = command(
        doc,
        json!({"cmd": "sketch3d.add_line", "sketch": uid, "start": [10, 2, 0], "end": [20, 4, 6]}),
    );
    let line = made(&line);
    let s = sketch(doc, uid);
    let joint = s["curves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == json!(line))
        .unwrap()["end"]
        .as_str()
        .unwrap()
        .to_owned();
    let arc = command(
        doc,
        json!({"cmd": "sketch3d.add_arc", "sketch": uid, "mode": "center", "start": joint,
               "end": [26, 10, 9], "center": [26, 4, 6], "normal": [0.3, 0.5, 1.0]}),
    );
    let arc = made(&arc);
    let s = sketch(doc, uid);
    let arc_end = s["curves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == json!(arc))
        .unwrap()["end"]
        .as_str()
        .unwrap()
        .to_owned();
    let spline = command(
        doc,
        json!({"cmd": "sketch3d.add_spline", "sketch": uid,
               "points": [arc_end, [32, 14, 3], [38, 10, 15]]}),
    );
    (vec![line, arc, made(&spline)], joint)
}

fn mirror_x(p: [f64; 3]) -> [f64; 3] {
    [-p[0], p[1], p[2]]
}

/// A mirror across the sketch's own YZ plane: the copies of a line, an arc
/// and a spline at different heights; one undo step; a dragged original's
/// copies follow, also after the design is saved and opened again.
#[test]
fn a_mirror_copies_across_the_sketchs_plane_and_follows_its_originals() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let (curves, joint) = shapes(&mut doc, "F1");
    let before = sketch(&doc, "F1");
    let mirrored = command(
        &mut doc,
        json!({"cmd": "sketch3d.mirror", "sketch": "F1", "entities": curves,
               "plane": {"frame": "x"}}),
    );
    let k = mirrored["pattern"].as_str().unwrap().to_owned();
    assert_eq!(
        mirrored["curves"].as_array().unwrap().len(),
        3,
        "{mirrored}"
    );
    let s = sketch(&doc, "F1");
    assert_eq!(s["patterns"][0]["type"], "mirror", "{s}");
    assert_eq!(s["patterns"][0]["id"], json!(k));
    assert_images(&s, 0, [1, 0, 0], false, mirror_x);
    // The copies take no freedom of their own.
    assert_eq!(s["status"]["dof"], before["status"]["dof"], "{s}");
    // One undo step: undone, nothing of it is left; redone, it is back.
    command(&mut doc, json!({"cmd": "undo"}));
    let undone = sketch(&doc, "F1");
    assert!(undone["patterns"].is_null(), "{undone}");
    assert_eq!(undone["curves"], before["curves"]);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(sketch(&doc, "F1")["patterns"], s["patterns"]);
    // Saved and opened again: dragged, the copies follow.
    let mut doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(sketch(&doc, "F1")["patterns"], s["patterns"]);
    command(
        &mut doc,
        json!({"cmd": "sketch3d.drag", "sketch": "F1",
               "points": [{"point": joint, "to": [18, 1, 9]}]}),
    );
    let dragged = sketch(&doc, "F1");
    assert_images(&dragged, 0, [1, 0, 0], false, mirror_x);
    let copy = copied_points(&dragged, 0, [1, 0, 0])
        .into_iter()
        .find(|(from, _)| *from == joint)
        .unwrap()
        .1;
    assert!(
        !near(points(&dragged)[&copy].0, points(&s)[&copy].0),
        "the joint's copy moved"
    );
}

/// On a sketch whose frame is tilted against the design (on the XZ plane):
/// a rectangular pattern along the design's Z axis and the sketch's own X
/// axis, and a circular pattern about the design's Z axis; a changed
/// distance parameter and a new count move the copies, and another
/// sketch's point attached to a copy goes with it.
#[test]
fn patterns_on_a_tilted_frame_follow_their_values_with_what_uses_their_copies() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create", "support": "xz"}));
    let (curves, _) = shapes(&mut doc, "F1");
    let s = sketch(&doc, "F1");
    let x_axis = xyz(&s["frame"]["x_axis"]);
    let rows = command(
        &mut doc,
        json!({"cmd": "sketch3d.rectangular_pattern", "sketch": "F1",
               "entities": [curves[0], curves[1]],
               "directions": [
                   {"along": {"reference": "z"}, "count": 3, "distance": "10 mm"},
                   {"along": {"frame": "x"}, "count": 2, "distance": "15 mm"}]}),
    );
    let rows_k = rows["pattern"].as_str().unwrap().to_owned();
    let turned = command(
        &mut doc,
        json!({"cmd": "sketch3d.circular_pattern", "sketch": "F1",
               "entities": [curves[2]],
               "axes": [{"axis": {"reference": "z"}, "count": 4, "angle": "360 deg"}]}),
    );
    assert!(turned["pattern"].is_string(), "{turned}");
    let s = sketch(&doc, "F1");
    let along = |i: f64, j: f64, spacing: f64| {
        move |p: [f64; 3]| {
            [
                p[0] + j * 15.0 * x_axis[0],
                p[1] + j * 15.0 * x_axis[1],
                p[2] + i * spacing + j * 15.0 * x_axis[2],
            ]
        }
    };
    assert_images(&s, 0, [2, 1, 0], true, along(2.0, 1.0, 10.0));
    assert_images(&s, 1, [1, 0, 0], true, |p| [-p[1], p[0], p[2]]);
    // Another 3D sketch's point attached to a copy's point.
    let copy = copied_points(&s, 0, [2, 1, 0])[0].1.clone();
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let attached = command(
        &mut doc,
        json!({"cmd": "sketch3d.add_point", "sketch": "F2", "at": [0, 0, 0],
               "source": {"sketch": "F1", "point": copy}}),
    );
    let q = made(&attached);
    // The distance's parameter changed: the copies and the point follow.
    let param = s["patterns"][0]["directions"][0]["distance"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": param, "expression": "25 mm"}),
    );
    let s = sketch(&doc, "F1");
    assert_images(&s, 0, [2, 1, 0], true, along(2.0, 1.0, 25.0));
    let there = points(&s)[&copy].1;
    assert!(near(points(&sketch(&doc, "F2"))[&q].1, there));
    // A new count: the copy that stays keeps its id; Edit Pattern is one
    // undo step.
    command(
        &mut doc,
        json!({"cmd": "sketch3d.edit_pattern", "sketch": "F1", "pattern": rows_k,
               "directions": [
                   {"along": {"reference": "z"}, "count": 4},
                   {"along": {"frame": "x"}, "count": 2, "distance": "-5 mm"}]}),
    );
    let s = sketch(&doc, "F1");
    assert_eq!(
        s["patterns"][0]["copies"].as_array().unwrap().len(),
        7,
        "{s}"
    );
    assert_images(&s, 0, [3, 1, 0], true, |p| {
        [
            p[0] - 5.0 * x_axis[0],
            p[1] - 5.0 * x_axis[1],
            p[2] + 75.0 - 5.0 * x_axis[2],
        ]
    });
    assert!(near(points(&sketch(&doc, "F2"))[&q].1, points(&s)[&copy].1));
    command(&mut doc, json!({"cmd": "undo"}));
    let undone = sketch(&doc, "F1");
    assert_eq!(undone["patterns"][0]["copies"].as_array().unwrap().len(), 5);
}

/// A pattern removed keeps its copies as the sketch's geometry; a sketch
/// in its plane converts to 2D with its mirrored copies; refusals in
/// words.
#[test]
fn removed_and_converted_patterns_keep_their_copies_and_refusals_say_why() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch3d.create"}));
    let a = made(&command(
        &mut doc,
        json!({"cmd": "sketch3d.add_line", "sketch": "F1", "start": [5, 0, 0], "end": [20, 10, 0]}),
    ));
    let mirrored = command(
        &mut doc,
        json!({"cmd": "sketch3d.mirror", "sketch": "F1", "entities": [a],
               "plane": {"frame": "x"}}),
    );
    let copy = mirrored["curves"][0].as_str().unwrap().to_owned();
    // An own curve as the plane, an ellipse to copy: said in words.
    let own = rejected(
        &mut doc,
        json!({"cmd": "sketch3d.circular_pattern", "sketch": "F1", "entities": [a],
               "axes": [{"axis": {"reference": {"sketch": "F1", "curve": copy}}, "count": 3}]}),
    );
    assert!(own.contains("curve of the sketch itself"), "{own}");
    let ellipse = made(&command(
        &mut doc,
        json!({"cmd": "sketch3d.add_ellipse", "sketch": "F1", "center": [0, 40, 0],
               "major": [10, 40, 0], "minor_radius": 4, "plane": "xy"}),
    ));
    let refused = rejected(
        &mut doc,
        json!({"cmd": "sketch3d.mirror", "sketch": "F1", "entities": [ellipse]}),
    );
    assert!(
        refused.contains("lines, arcs, circles and splines"),
        "{refused}"
    );
    // What is copied, not the curve's kind as a value (mitcad#5051).
    assert!(
        refused.contains("is not a line, an arc, a circle or a spline"),
        "{refused}"
    );
    assert!(!refused.contains("ellipse"), "{refused}");
    // A mirror given directions: one whole message for a mirror, its kind
    // no value (mitcad#5051).
    let mirror = sketch(&doc, "F1")["patterns"][0]["id"].clone();
    let refused = rejected(
        &mut doc,
        json!({"cmd": "sketch3d.edit_pattern", "sketch": "F1", "pattern": mirror,
               "directions": [{"along": {"frame": "x"}, "count": 2, "distance": "5 mm"}]}),
    );
    assert!(refused.contains("a mirror takes a plane"), "{refused}");
    // The agents' detail, its quotes unescaped.
    let plain = refused.replace('\\', "");
    assert!(
        plain.contains(r#"is a mirror: a mirror takes "plane", not "directions" or "axes""#),
        "{refused}"
    );
    // In its plane, it converts to 2D: the copy stays, unbound.
    let converted = command(
        &mut doc,
        json!({"cmd": "sketch3d.convert_to_2d", "sketch": "F1"}),
    );
    let notes = converted["notes"].to_string();
    assert!(notes.contains("no longer bound"), "{converted}");
    command(&mut doc, json!({"cmd": "undo"}));
    // Removed, the pattern leaves its copy.
    let k = sketch(&doc, "F1")["patterns"][0]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "sketch3d.remove", "sketch": "F1", "items": [k]}),
    );
    let s = sketch(&doc, "F1");
    assert!(s["patterns"].is_null(), "{s}");
    assert!(
        s["curves"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == json!(copy)),
        "{s}"
    );
}
