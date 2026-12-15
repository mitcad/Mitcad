// SPDX-License-Identifier: MIT
//! A Flat Pattern view turned to its other side mirrors what is drawn in
//! it and its local sections with the view (mitcad#4827, follow-up of
//! mitcad#4781) on the mock kernel: a 40 x 20 blank at the origin, its
//! view's origin at (150, 150) on the sheet at 1:1, so that a view point
//! (x, y) lies at (150 + x, 150 + y) and, seen from the other side, at
//! (-x, y) of the view. Drawn on it: a line, a quarter arc, a text, a
//! hatch, a straight local section and one whose boundary runs along a
//! loop of lines and a half circle drawn in the view. Flipped, each is on
//! the same corner of the blank: the line's ends and the hatch's place
//! mirrored, the arc about the mirrored centre from where its end went to
//! where its start went, the text's box mirrored (its letters still reading
//! from left to right), the local sections' corners and sides mirrored and
//! joined. Undo, redo and Flip off take them along; the body's Seen From
//! changed does the same as one undo step.

use std::f64::consts::{FRAC_PI_2, PI};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// Within this, mm or radians.
const NEAR: f64 = 1e-6;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The drawn item `id` as the `drawing` query lists it.
fn item(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no item {id}"))
}

fn added(doc: &mut Document<MockKernel>, cmd: Value) -> u64 {
    let result = command(doc, cmd);
    result["annotation"]
        .as_u64()
        .unwrap_or_else(|| panic!("{result}"))
}

fn point(value: &Value) -> [f64; 2] {
    [
        value[0].as_f64().unwrap_or_else(|| panic!("{value}")),
        value[1].as_f64().unwrap(),
    ]
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or_else(|| panic!("{value}"))
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < NEAR && (a[1] - b[1]).abs() < NEAR
}

/// A view point seen from the other side of the blank.
fn other_side(p: [f64; 2]) -> [f64; 2] {
    [-p[0], p[1]]
}

fn seen_from(doc: &Document<MockKernel>, id: u64) -> String {
    view(doc, id)["flat_pattern"]["seen_from"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// Sheet rules F1, Sketch F2 with a 40 x 20 rectangle at the origin, the
/// sheet Face F3 (F3.b0) on it seen from the front, an A3 drawing D1 with
/// a Flat Pattern view of it whose origin lies at (150, 150) at 1:1.
fn document() -> (Document<MockKernel>, u64) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1, "bend_radius": 2,
              "allowance": {"type": "k_factor", "k": 0.4}, "reference_side": "front",
              "bend_relief": {"type": "round", "width": 1, "depth": 3},
              "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F2", "corner": [0, 0], "width": 40, "height": 20},
            {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F1",
              "profiles": [{"sketch": "F2", "region": R}]}},
            {"cmd": "set_flat_pattern", "body": "F3.b0", "reference_side": "front"},
            {"cmd": "add_drawing", "size": "A3"},
        ]),
    );
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "flat_pattern", "body": "F3.b0"},
               "at": [150, 150], "scale": "1:1"}),
    )["view"]
        .as_u64()
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "place": [150, 150]}),
    );
    (doc, id)
}

/// The ids of what is drawn on the view.
struct Drawn {
    line: u64,
    arc: u64,
    text: u64,
    hatch: u64,
}

/// A line from the blank's corner (0, 0) to (10, 5), a quarter arc about
/// (20, 10) of radius 5 from angle 0 to 90 degrees, the text HOLE at
/// (30, 15), a hatch at (5, 15); a straight local section over x 2..12,
/// y 2..8 and a loop of three lines and a half circle over x 30..36,
/// y 2..6 (its arc about (33, 6)) a local section runs along.
fn draw(doc: &mut Document<MockKernel>, id: u64) -> Drawn {
    let annotation = |kind: &str, fields: Value| {
        let mut cmd = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": id,
                             "type": kind});
        for (k, v) in fields.as_object().unwrap() {
            cmd[k] = v.clone();
        }
        cmd
    };
    let line = added(
        doc,
        annotation("line", json!({"points": [[150, 150], [160, 155]]})),
    );
    let arc = added(
        doc,
        annotation(
            "arc",
            json!({"points": [[170, 160], [175, 160], [170, 165]]}),
        ),
    );
    let text = added(
        doc,
        annotation("text", json!({"text": "HOLE", "at": [180, 165]})),
    );
    let hatch = added(doc, annotation("hatch", json!({"at": [155, 165]})));
    for points in [
        json!([[180, 152], [186, 152]]),
        json!([[186, 152], [186, 156]]),
        json!([[180, 156], [180, 152]]),
    ] {
        added(doc, annotation("line", json!({"points": points})));
    }
    added(
        doc,
        annotation(
            "arc",
            json!({"points": [[183, 156], [186, 156], [180, 156]]}),
        ),
    );
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "add_local_section": {"boundary": [[152, 152], [162, 152], [162, 158], [152, 158]],
                                     "depth": 0.5}}),
    );
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "add_local_section": {"sketch_at": [183, 152.2], "depth": 0.5}}),
    );
    Drawn {
        line,
        arc,
        text,
        hatch,
    }
}

/// The straight local section's corners and the sketched one's sides,
/// view coordinates.
fn locals(doc: &Document<MockKernel>, id: u64) -> (Vec<[f64; 2]>, Vec<Value>) {
    let v = view(doc, id);
    let all = v["local_sections"]
        .as_array()
        .unwrap_or_else(|| panic!("{v}"));
    assert_eq!(all.len(), 2, "{v}");
    let corners = all[0]["boundary"]
        .as_array()
        .unwrap_or_else(|| panic!("{v}"))
        .iter()
        .map(point)
        .collect();
    let sides = all[1]["sides"]
        .as_array()
        .unwrap_or_else(|| panic!("{v}"))
        .clone();
    (corners, sides)
}

/// A side's start and end, view coordinates.
fn ends(side: &Value) -> ([f64; 2], [f64; 2]) {
    if let Some(line) = side.get("line") {
        return (point(&line["from"]), point(&line["to"]));
    }
    let arc = &side["arc"];
    let (c, r) = (point(&arc["center"]), number(&arc["radius"]));
    let (a, s) = (number(&arc["start"]), number(&arc["sweep"]));
    let at = |t: f64| [c[0] + r * t.cos(), c[1] + r * t.sin()];
    (at(a), at(a + s))
}

/// A side's start and end.
type Segment = [[f64; 2]; 2];
/// An arc's centre and radius.
type Round = ([f64; 2], f64);

/// The ends of the sides as they are drawn, each side's two in either
/// order, and the arcs' centres and radii.
fn outline(sides: &[Value]) -> (Vec<Segment>, Vec<Round>) {
    let segments = sides
        .iter()
        .map(|s| {
            let (a, b) = ends(s);
            [a, b]
        })
        .collect();
    let arcs = sides
        .iter()
        .filter_map(|s| s.get("arc"))
        .map(|a| (point(&a["center"]), number(&a["radius"])))
        .collect();
    (segments, arcs)
}

/// What is drawn on the view, as the `drawing` query gives it.
#[derive(Debug)]
struct Seen {
    line: ([f64; 2], [f64; 2]),
    arc: ([f64; 2], f64, f64, f64),
    text_at: [f64; 2],
    text_box: [[f64; 2]; 2],
    hatch: [f64; 2],
    corners: Vec<[f64; 2]>,
    sides: Vec<Value>,
}

fn seen(doc: &Document<MockKernel>, id: u64, drawn: &Drawn) -> Seen {
    let line = item(doc, drawn.line);
    let arc = item(doc, drawn.arc);
    let text = item(doc, drawn.text);
    let hatch = item(doc, drawn.hatch);
    let (corners, sides) = locals(doc, id);
    Seen {
        line: (point(&line["from"]), point(&line["to"])),
        arc: (
            point(&arc["center"]),
            number(&arc["radius"]),
            number(&arc["start"]),
            number(&arc["end"]),
        ),
        text_at: point(&text["at"]),
        text_box: [point(&text["box"][0]), point(&text["box"][1])],
        hatch: point(&hatch["at"]),
        corners,
        sides,
    }
}

/// Everything as it was drawn, seen from the front.
fn assert_front(s: &Seen, placed: &Seen, why: &str) {
    assert!(
        near(s.line.0, [0.0, 0.0]) && near(s.line.1, [10.0, 5.0]),
        "{why}: {s:?}"
    );
    let (c, r, a, b) = s.arc;
    assert!(
        near(c, [20.0, 10.0]) && (r - 5.0).abs() < NEAR,
        "{why}: {s:?}"
    );
    assert!(
        a.abs() < NEAR && (b - FRAC_PI_2).abs() < NEAR,
        "{why}: {s:?}"
    );
    assert!(near(s.text_at, [30.0, 15.0]), "{why}: {s:?}");
    assert!(
        near(s.text_box[0], placed.text_box[0]) && near(s.text_box[1], placed.text_box[1]),
        "{why}: {s:?}"
    );
    assert!(near(s.hatch, [5.0, 15.0]), "{why}: {s:?}");
    assert_eq!(s.corners.len(), placed.corners.len(), "{why}: {s:?}");
    assert!(
        s.corners
            .iter()
            .zip(&placed.corners)
            .all(|(a, b)| near(*a, *b)),
        "{why}: {s:?}"
    );
    assert_same_outline(&s.sides, &placed.sides, &|p| p, why);
}

/// Everything on the same features of the blank seen from the other side.
fn assert_other_side(s: &Seen, placed: &Seen, why: &str) {
    assert!(
        near(s.line.0, [0.0, 0.0]) && near(s.line.1, [-10.0, 5.0]),
        "{why}: {s:?}"
    );
    // About (-20, 10): from 90 degrees (where (20, 15), its end, went) to
    // 180 (where (25, 10), its start, went), counter-clockwise.
    let (c, r, a, b) = s.arc;
    assert!(
        near(c, [-20.0, 10.0]) && (r - 5.0).abs() < NEAR,
        "{why}: {s:?}"
    );
    assert!(
        (a - FRAC_PI_2).abs() < NEAR && (b - PI).abs() < NEAR,
        "{why}: {s:?}"
    );
    // The text's box mirrored about the view's origin (x 150 on the
    // sheet), its line where it was.
    let [low, high] = placed.text_box;
    assert!(
        near(s.text_box[0], [300.0 - high[0], low[1]])
            && near(s.text_box[1], [300.0 - low[0], high[1]]),
        "{why}: {s:?} from {placed:?}"
    );
    assert!((s.text_at[1] - 15.0).abs() < NEAR, "{why}: {s:?}");
    assert!(near(s.hatch, [-5.0, 15.0]), "{why}: {s:?}");
    assert_eq!(s.corners.len(), placed.corners.len(), "{why}: {s:?}");
    assert!(
        s.corners
            .iter()
            .zip(&placed.corners)
            .all(|(a, b)| near(*a, other_side(*b))),
        "{why}: {s:?}"
    );
    assert_same_outline(&s.sides, &placed.sides, &other_side, why);
}

/// The sketched local section's sides `now` are `placed`'s carried by
/// `f`: the same segments and arcs, joined end to end.
fn assert_same_outline(
    now: &[Value],
    placed: &[Value],
    f: &dyn Fn([f64; 2]) -> [f64; 2],
    why: &str,
) {
    let (segments, arcs) = outline(now);
    let (want_segments, want_arcs) = outline(placed);
    assert_eq!(segments.len(), 4, "{why}: {now:?}");
    assert_eq!(segments.len(), want_segments.len(), "{why}: {now:?}");
    for [a, b] in &want_segments {
        let (a, b) = (f(*a), f(*b));
        assert!(
            segments
                .iter()
                .any(|[p, q]| (near(*p, a) && near(*q, b)) || (near(*p, b) && near(*q, a))),
            "{why}: no side from {a:?} to {b:?} in {now:?}"
        );
    }
    assert_eq!(arcs.len(), 1, "{why}: {now:?}");
    assert!(
        near(arcs[0].0, f(want_arcs[0].0)) && (arcs[0].1 - want_arcs[0].1).abs() < NEAR,
        "{why}: {now:?}"
    );
    let n = segments.len();
    assert!(
        (0..n).all(|i| near(segments[i][1], segments[(i + 1) % n][0])),
        "{why}: not joined end to end: {now:?}"
    );
}

#[test]
fn what_is_drawn_and_the_local_sections_follow_a_flip_and_back_with_undo_and_redo() {
    let (mut doc, id) = document();
    let drawn = draw(&mut doc, id);
    let placed = seen(&doc, id, &drawn);
    assert_front(&placed, &placed, "placed");
    // The sketched local section runs along the loop's four lines and arc.
    assert_eq!(placed.sides.len(), 4, "{placed:?}");

    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "flipped": true}),
    );
    assert_eq!(seen_from(&doc, id), "back");
    assert_other_side(&seen(&doc, id, &drawn), &placed, "flipped");
    // Still linked to the lines and the arc it runs along.
    assert_eq!(
        view(&doc, id)["local_sections"][1]["sketch"]
            .as_array()
            .map(Vec::len),
        Some(4)
    );

    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(seen_from(&doc, id), "front");
    assert_front(&seen(&doc, id, &drawn), &placed, "undone");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(seen_from(&doc, id), "back");
    assert_other_side(&seen(&doc, id, &drawn), &placed, "redone");

    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "flipped": false}),
    );
    assert_eq!(seen_from(&doc, id), "front");
    assert_front(&seen(&doc, id, &drawn), &placed, "flipped back");
}

#[test]
fn the_bodys_seen_from_mirrors_what_is_drawn_in_one_undo_step() {
    let (mut doc, id) = document();
    let drawn = draw(&mut doc, id);
    let placed = seen(&doc, id, &drawn);

    command(
        &mut doc,
        json!({"cmd": "set_flat_pattern", "body": "F3.b0", "reference_side": "back"}),
    );
    assert_eq!(seen_from(&doc, id), "back");
    assert_other_side(&seen(&doc, id, &drawn), &placed, "seen from the back");

    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(seen_from(&doc, id), "front");
    assert_front(&seen(&doc, id, &drawn), &placed, "undone");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_other_side(&seen(&doc, id, &drawn), &placed, "redone");
}
