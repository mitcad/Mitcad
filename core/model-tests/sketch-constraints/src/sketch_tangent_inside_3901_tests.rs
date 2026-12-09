// SPDX-License-Identifier: MIT
//! A tangent distance from a line that cuts the circle (mitcad#3901, a
//! reported case): a 3-Point Arc with both ends held on a fixed line,
//! symmetric about a fixed vertical centerline and 50 mm apart, takes its
//! radius from the depth the arc reaches across the line, `"side":
//! "inside"`: 10 mm gives 36.25 mm and leaves nothing free. Other depths
//! keep the span, the symmetry and the arc's side, through undo, redo, a
//! recompute and saving and opening again; mirrored too, and from a linked
//! projected edge. A driven near tangent distance across such a line still
//! measures the centre's distance minus the radius (stored sketches are
//! unchanged); made driving, or given a value, it becomes the depth.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn dimension<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn id(v: &Value) -> String {
    v.as_str()
        .unwrap_or_else(|| panic!("no id: {v}"))
        .to_owned()
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= 1e-6,
        "{what}: {actual} vs {expected}"
    );
}

/// The radius a depth `h` over a span of 50 makes.
fn radius_of(h: f64) -> f64 {
    (25.0 * 25.0 + h * h) / (2.0 * h)
}

/// The fixed lines, the arc and its ends of a sketch.
struct Chord {
    sketch: String,
    line: String,
    arc: String,
    start: String,
    end: String,
}

/// A line (`line`, already in `sketch`) and a fixed axis across it
/// through `middle`, and a 3-Point Arc from `a` through `through` to `b`
/// (a and b about on the line): its ends held on the line, symmetric about
/// the axis and 50 apart.
fn arc_on_chord(
    d: &mut Document<MockKernel>,
    sketch_uid: &str,
    line: &str,
    axis: ([f64; 2], [f64; 2]),
    [a, through, b]: [[f64; 2]; 3],
) -> Chord {
    let axis = command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": sketch_uid, "start": axis.0, "end": axis.1}),
    );
    command(
        d,
        json!({"cmd": "sketch.set_fixed", "sketch": sketch_uid, "entities": axis["entities"]}),
    );
    let axis = axis["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(id)
        .find(|e| e.starts_with('c'))
        .unwrap();
    let made = command(
        d,
        json!({"cmd": "sketch.arc", "sketch": sketch_uid, "mode": "three_point",
               "start": a, "through": through, "end": b}),
    );
    let arc = id(&made["made"][0]);
    let s = sketch(d, sketch_uid);
    let start = id(&entity(&s, &arc)["start"]);
    let end = id(&entity(&s, &arc)["end"]);
    for point in [&start, &end] {
        command(
            d,
            json!({"cmd": "sketch.add_constraint", "sketch": sketch_uid,
                   "constraint": {"type": "coincident", "point": point, "entity": line}}),
        );
    }
    command(
        d,
        json!({"cmd": "sketch.add_constraint", "sketch": sketch_uid,
               "constraint": {"type": "symmetric", "a": start, "b": end, "axis": axis}}),
    );
    command(
        d,
        json!({"cmd": "sketch.add_dimension", "sketch": sketch_uid,
               "dimension": {"type": "distance", "a": start, "b": end}, "value": 50}),
    );
    Chord {
        sketch: sketch_uid.to_owned(),
        line: line.to_owned(),
        arc,
        start,
        end,
    }
}

/// The reported layout: a fixed line along y = 0, a fixed centerline on
/// the y axis and the arc above the line (below it when `below`), drawn
/// about 12 deep.
fn reported(below: bool) -> (Document<MockKernel>, Chord) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let line = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-60, 0], "end": [60, 0]}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": line["entities"]}),
    );
    let line = line["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(id)
        .find(|e| e.starts_with('c'))
        .unwrap();
    let sign = if below { -1.0 } else { 1.0 };
    let chord = arc_on_chord(
        &mut d,
        "F1",
        &line,
        ([0.0, -80.0], [0.0, 80.0]),
        [[25.0, 0.0], [0.0, sign * 12.0], [-25.0, 0.0]],
    );
    assert_eq!(sketch(&d, "F1")["dof"], 1, "the radius is free");
    (d, chord)
}

fn add_depth(d: &mut Document<MockKernel>, k: &Chord, value: Value, driven: bool) -> String {
    let mut c = json!({"cmd": "sketch.add_dimension", "sketch": k.sketch,
                       "dimension": {"type": "tangent_distance", "circle": k.arc,
                                     "line": k.line, "side": "inside"}});
    if driven {
        c["driven"] = json!(true);
        c["dimension"].as_object_mut().unwrap().remove("side");
    } else {
        c["value"] = value;
    }
    let made = command(d, c);
    id(&made["dimensions"][0])
}

/// The arc `h` deep across the line along y = 0, on the side `sign`.
fn assert_depth(s: &Value, k: &Chord, depth: &str, sign: f64, h: f64) {
    let r = radius_of(h);
    let g = &entity(s, &k.arc)["geometry"];
    assert_close(g["radius"].as_f64().unwrap(), r, "the radius");
    let c = xy(&g["center"]);
    assert_close(c[0], 0.0, "the centre on the centerline");
    assert_close(c[1], sign * (h - r), "the centre");
    let a = xy(&entity(s, &k.start)["at"]);
    let b = xy(&entity(s, &k.end)["at"]);
    assert_close(a[1], 0.0, "the start on the line");
    assert_close(b[1], 0.0, "the end on the line");
    assert_close(a[0] + b[0], 0.0, "symmetric");
    assert_close((a[0] - b[0]).abs(), 50.0, "the span");
    // The arc's middle is on its side of the line, `h` from it.
    let middle = (g["start_angle"].as_f64().unwrap() + g["end_angle"].as_f64().unwrap()) / 2.0;
    assert_close(c[1] + r * middle.sin(), sign * h, "the arc's middle");
    let dim = dimension(s, depth);
    assert_close(dim["measured"].as_f64().unwrap(), h, "measured");
    assert_eq!(dim["side"], "inside", "{dim}");
    assert_eq!(s["dof"], 0, "nothing left free: {s}");
    assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
}

#[test]
fn a_depth_from_the_chord_drives_the_symmetric_arc() {
    for below in [false, true] {
        let sign = if below { -1.0 } else { 1.0 };
        let (mut d, k) = reported(below);
        let depth = add_depth(&mut d, &k, json!(10), false);
        let s = sketch(&d, "F1");
        assert_depth(&s, &k, &depth, sign, 10.0);
        assert_close(
            entity(&s, &k.arc)["geometry"]["radius"].as_f64().unwrap(),
            36.25,
            "the reported radius",
        );
        // Other depths, past the radius too (the centre then across the
        // line on the arc's side) and back.
        for h in [15.0, 30.0, 8.0] {
            command(
                &mut d,
                json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": depth,
                       "value": format!("{h} mm")}),
            );
            assert_depth(&sketch(&d, "F1"), &k, &depth, sign, h);
        }
        command(
            &mut d,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": depth,
                   "value": 30}),
        );
        // Undo, redo and a recompute keep it.
        command(&mut d, json!({"cmd": "undo"}));
        assert_depth(&sketch(&d, "F1"), &k, &depth, sign, 8.0);
        command(&mut d, json!({"cmd": "redo"}));
        assert_depth(&sketch(&d, "F1"), &k, &depth, sign, 30.0);
        command(&mut d, json!({"cmd": "recompute"}));
        assert_depth(&sketch(&d, "F1"), &k, &depth, sign, 30.0);
        // Saved and opened again: the side is written, and the arc stays
        // where it is with its centre across the line.
        let saved = d.to_json();
        let file: Value = serde_json::from_str(&saved).unwrap();
        let written = file["features"][0]["dimensions"].as_array().unwrap();
        assert!(
            written
                .iter()
                .any(|w| w["type"] == "tangent_distance" && w["side"] == "inside"),
            "written in {written:?}"
        );
        let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
        opened.recompute();
        assert_eq!(opened.to_json(), saved, "saving again");
        assert_depth(&sketch(&opened, "F1"), &k, &depth, sign, 30.0);
    }
}

#[test]
fn a_depth_from_a_linked_projected_edge_follows_the_edge() {
    // A 60 x 40 x 20 block (its width d1) and a sketch on its top face with
    // the side edge at x = 60 projected, linked; the arc's ends on it,
    // symmetric about a fixed line along y = 20, bulging to +x.
    const BLOCK: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
    let edge = |x: f64| {
        vec![Curve3::Line {
            start: [x, -20.0, 20.0],
            end: [x, 60.0, 20.0],
        }]
    };
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": BLOCK}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    let face = format!("F2:end({BLOCK})");
    command(
        &mut d,
        json!({"cmd": "sketch.create", "plane": {"face": face}}),
    );
    *d.kernel().curves.borrow_mut() = edge(60.0);
    let projected = command(
        &mut d,
        json!({"cmd": "sketch.project", "sketch": "F3", "source": face, "body": "F2.b0",
               "linked": true}),
    );
    let line = projected["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(id)
        .find(|e| e.starts_with('c'))
        .unwrap();
    let k = arc_on_chord(
        &mut d,
        "F3",
        &line,
        ([40.0, 20.0], [100.0, 20.0]),
        [[60.0, -5.0], [72.0, 20.0], [60.0, 45.0]],
    );
    let depth = add_depth(&mut d, &k, json!(10), false);
    let check = |d: &Document<MockKernel>, x: f64, h: f64| {
        let s = sketch(d, "F3");
        let r = radius_of(h);
        let g = &entity(&s, &k.arc)["geometry"];
        assert_close(g["radius"].as_f64().unwrap(), r, "the radius");
        let c = xy(&g["center"]);
        assert_close(c[0], x + h - r, "the centre");
        assert_close(c[1], 20.0, "the centre on the axis");
        for p in [&k.start, &k.end] {
            assert_close(xy(&entity(&s, p)["at"])[0], x, "an end on the edge");
        }
        let dim = dimension(&s, &depth);
        assert_close(dim["measured"].as_f64().unwrap(), h, "measured");
        assert_eq!(dim["side"], "inside", "{dim}");
        assert_eq!(s["dof"], 0, "nothing left free: {s}");
    };
    check(&d, 60.0, 10.0);
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F3", "dimension": depth, "value": 15}),
    );
    check(&d, 60.0, 15.0);
    // The block grows by 5: the edge and the arc with it.
    *d.kernel().curves.borrow_mut() = edge(65.0);
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "d1", "value": 65.0}),
    );
    check(&d, 65.0, 15.0);
}

#[test]
fn a_driven_near_distance_across_the_line_becomes_the_depth_when_driving() {
    let (mut d, k) = reported(false);
    // Driven and without a side, as stored sketches have it: the centre's
    // distance minus the radius, less than nothing, as before.
    let driven = add_depth(&mut d, &k, Value::Null, true);
    let s = sketch(&d, "F1");
    let dim = dimension(&s, &driven);
    assert!(dim.get("side").is_none(), "{dim}");
    let r = entity(&s, &k.arc)["geometry"]["radius"].as_f64().unwrap();
    let below = -xy(&entity(&s, &k.arc)["geometry"]["center"])[1];
    assert_close(dim["measured"].as_f64().unwrap(), below - r, "unchanged");
    // Make Driving: the depth the arc reaches across the line, as drawn.
    let made = command(
        &mut d,
        json!({"cmd": "sketch.set_driven", "sketch": "F1", "dimension": driven, "driven": false}),
    );
    assert!(made.get("notes").is_none(), "nothing used it: {made}");
    let s = sketch(&d, "F1");
    let dim = dimension(&s, &driven);
    assert_eq!(dim["side"], "inside", "{dim}");
    assert_close(dim["measured"].as_f64().unwrap(), r - below, "the depth");
    assert_eq!(s["dof"], 0, "{s}");
    // Its value then drives the arc.
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": driven, "value": 10}),
    );
    assert_depth(&sketch(&d, "F1"), &k, &driven, 1.0, 10.0);

    // Used by a parameter: the switch says that it reads the depth now.
    let (mut d, k) = reported(false);
    let driven = add_depth(&mut d, &k, Value::Null, true);
    let reference = id(&dimension(&sketch(&d, "F1"), &driven)["reference"]);
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "twice", "expression": format!("{reference} * 2")}),
    );
    let made = command(
        &mut d,
        json!({"cmd": "sketch.set_driven", "sketch": "F1", "dimension": driven, "driven": false}),
    );
    // The message in words, the detail naming the parameter that uses it.
    let said = |key: &str, text: &str| {
        made[key]
            .as_array()
            .unwrap_or_else(|| panic!("no {key}: {made}"))
            .iter()
            .any(|n| n.as_str().unwrap().contains(text))
    };
    assert!(
        said(
            "note_messages",
            "how far the circle reaches across the line"
        ),
        "{made}"
    );
    assert!(said("notes", "twice use it"), "{made}");

    // A value typed for the driven dimension makes it driving the same way.
    let (mut d, k) = reported(true);
    let driven = add_depth(&mut d, &k, Value::Null, true);
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": driven, "value": 10}),
    );
    assert_depth(&sketch(&d, "F1"), &k, &driven, -1.0, 10.0);
}

#[test]
fn a_near_distance_to_a_line_clear_of_the_circle_is_unchanged() {
    // A line that misses the circle keeps the gap, written without a side.
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let line = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-50, 0], "end": [50, 0]}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": line["entities"]}),
    );
    let line = line["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(id)
        .find(|e| e.starts_with('c'))
        .unwrap();
    let circle = command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
               "center": [0, 20], "radius": 10}),
    );
    let circle = id(&circle["made"][0]);
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "diameter", "curve": circle}, "value": 20}),
    );
    let gap = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "tangent_distance", "circle": circle, "line": line},
               "value": 4}),
    );
    let gap = id(&gap["dimensions"][0]);
    let s = sketch(&d, "F1");
    assert_close(
        xy(&entity(&s, &circle)["geometry"]["center"])[1],
        14.0,
        "4 + 10",
    );
    assert!(dimension(&s, &gap).get("side").is_none(), "{s}");
    // Made driven and driving again: the same gap, no side.
    for driven in [true, false] {
        command(
            &mut d,
            json!({"cmd": "sketch.set_driven", "sketch": "F1", "dimension": gap,
                   "driven": driven}),
        );
    }
    let s = sketch(&d, "F1");
    assert!(dimension(&s, &gap).get("side").is_none(), "{s}");
    assert_close(
        dimension(&s, &gap)["measured"].as_f64().unwrap(),
        4.0,
        "the gap",
    );
}
