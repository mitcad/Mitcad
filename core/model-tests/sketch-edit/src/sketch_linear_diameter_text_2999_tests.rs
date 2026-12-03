// SPDX-License-Identifier: MIT
//! A linear diameter's placed value follows its span (mitcad#2999, GitHub
//! mitcad/Mitcad#1002): a driving Ø45 from a free vertical centre line to
//! a free circle's centre 22.5 mm from it, its value placed above the
//! circle between the arrows, which run from the centre to its mirror
//! image across the line. When a drag or Move/Copy's Translate moves that
//! span, also with the line and the circle moved by different offsets, the
//! value moves with it; when the span stays (the line slid along itself, a
//! blocked drag) the value stays.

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

fn find(s: &Value, list: &str, id: &str) -> Value {
    s[list]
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

fn at(s: &Value, point: &str) -> [f64; 2] {
    xy(&find(s, "entities", point)["at"])
}

fn text(s: &Value, dimension: &str) -> [f64; 2] {
    xy(&find(s, "dimensions", dimension)["text"])
}

fn measured(s: &Value, dimension: &str) -> f64 {
    find(s, "dimensions", dimension)["measured"]
        .as_f64()
        .unwrap()
}

fn assert_near(a: [f64; 2], b: [f64; 2], what: &str) {
    assert!(
        (a[0] - b[0]).abs() <= 1e-6 && (a[1] - b[1]).abs() <= 1e-6,
        "{what}: {a:?}, expected {b:?}"
    );
}

fn plus(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

fn minus(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn first_id(made: &Value, list: &str, prefix: char) -> String {
    made[list]
        .as_array()
        .unwrap_or_else(|| panic!("no {list} in {made}"))
        .iter()
        .filter_map(Value::as_str)
        .find(|id| id.starts_with(prefix))
        .unwrap_or_else(|| panic!("no {prefix} id in {made}"))
        .to_owned()
}

/// The ticket's case: the document, the centre line, its start and end,
/// the circle, its centre and the linear diameter.
struct Case {
    d: Document<MockKernel>,
    line: String,
    start: String,
    end: String,
    circle: String,
    centre: String,
    diameter: String,
}

/// The value's place before any move: above the circle, between the
/// arrows from (22.5, 30) to (-22.5, 30).
const TEXT: [f64; 2] = [0.0, 42.0];

fn centre_line_and_circle() -> Case {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let line = first_id(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [0, 60],
                   "centerline": true}),
        ),
        "entities",
        'c',
    );
    let made = command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
               "center": [22.5, 30], "radius": 10}),
    );
    let circle = made["made"][0].as_str().unwrap().to_owned();
    let s = sketch(&d);
    let centre = find(&s, "entities", &circle)["center"]
        .as_str()
        .unwrap()
        .to_owned();
    let l = find(&s, "entities", &line);
    let start = l["start"].as_str().unwrap().to_owned();
    let end = l["end"].as_str().unwrap().to_owned();
    let diameter = first_id(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1", "value": 45,
                   "dimension": {"type": "linear_diameter", "axis": line, "entity": centre},
                   "text": TEXT}),
        ),
        "dimensions",
        'k',
    );
    let s = sketch(&d);
    assert_near(at(&s, &centre), [22.5, 30.0], "the centre");
    assert_near(text(&s, &diameter), TEXT, "the value");
    assert!((measured(&s, &diameter) - 45.0).abs() <= 1e-6, "{s}");
    Case {
        d,
        line,
        start,
        end,
        circle,
        centre,
        diameter,
    }
}

/// The span's ends, as the view draws its arrows: the centre and its
/// mirror image across the centre line.
fn span(s: &Value, case: &Case) -> [[f64; 2]; 2] {
    let (a, b, p) = (at(s, &case.start), at(s, &case.end), at(s, &case.centre));
    let along = minus(b, a);
    let t = ((p[0] - a[0]) * along[0] + (p[1] - a[1]) * along[1])
        / (along[0] * along[0] + along[1] * along[1]);
    let foot = plus(a, [along[0] * t, along[1] * t]);
    [p, [2.0 * foot[0] - p[0], 2.0 * foot[1] - p[1]]]
}

/// Checks that the span moved by one offset from `before` and the value
/// with it, and that the diameter still drives 45 mm; the offset.
fn assert_value_follows_span(case: &Case, before: &Value) -> [f64; 2] {
    let s = sketch(&case.d);
    let [was_centre, was_mirror] = span(before, case);
    let [centre, mirror] = span(&s, case);
    let by = minus(centre, was_centre);
    assert_near(minus(mirror, was_mirror), by, "the span's far end");
    assert_near(
        text(&s, &case.diameter),
        plus(text(before, &case.diameter), by),
        "the value",
    );
    assert!((measured(&s, &case.diameter) - 45.0).abs() <= 1e-6, "{s}");
    by
}

#[test]
fn a_circle_dragged_along_its_centre_line_takes_the_value_along() {
    let mut case = centre_line_and_circle();
    let before = sketch(&case.d);
    command(
        &mut case.d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": case.centre, "to": [22.5, 45]}),
    );
    let s = sketch(&case.d);
    // The circle went, the line stayed: different offsets, one span.
    assert_near(at(&s, &case.centre), [22.5, 45.0], "the centre");
    assert_near(at(&s, &case.start), [0.0, 0.0], "the line's start");
    assert_near(at(&s, &case.end), [0.0, 60.0], "the line's end");
    assert_near(
        assert_value_follows_span(&case, &before),
        [0.0, 15.0],
        "the span",
    );
    assert_near(text(&s, &case.diameter), [0.0, 57.0], "the value");

    // One undo step takes geometry and value back, redo brings both.
    command(&mut case.d, json!({"cmd": "undo"}));
    let s = sketch(&case.d);
    assert_near(at(&s, &case.centre), [22.5, 30.0], "the centre after undo");
    assert_near(text(&s, &case.diameter), TEXT, "the value after undo");
    command(&mut case.d, json!({"cmd": "redo"}));
    let s = sketch(&case.d);
    assert_near(at(&s, &case.centre), [22.5, 45.0], "the centre after redo");
    assert_near(
        text(&s, &case.diameter),
        [0.0, 57.0],
        "the value after redo",
    );
}

#[test]
fn a_centre_line_pulled_aslant_takes_the_value_with_the_span() {
    let mut case = centre_line_and_circle();
    let before = sketch(&case.d);
    // Across its normal and along itself at once: the diameter pulls the
    // circle's centre across with it, as far as the line went.
    command(
        &mut case.d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": case.line, "by": [10, 5]}),
    );
    let s = sketch(&case.d);
    assert_near(at(&s, &case.start), [10.0, 5.0], "the line's start");
    assert_near(at(&s, &case.end), [10.0, 65.0], "the line's end");
    assert!((at(&s, &case.centre)[0] - 32.5).abs() <= 1e-6, "{s}");
    let by = assert_value_follows_span(&case, &before);
    assert!((by[0] - 10.0).abs() <= 1e-6, "the span moved by {by:?}");

    command(&mut case.d, json!({"cmd": "undo"}));
    let s = sketch(&case.d);
    assert_near(
        at(&s, &case.start),
        [0.0, 0.0],
        "the line's start after undo",
    );
    assert_near(at(&s, &case.centre), [22.5, 30.0], "the centre after undo");
    assert_near(text(&s, &case.diameter), TEXT, "the value after undo");
}

#[test]
fn a_centre_line_slid_along_itself_leaves_the_value_in_place() {
    let mut case = centre_line_and_circle();
    let before = sketch(&case.d);
    command(
        &mut case.d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": case.line, "by": [0, 15]}),
    );
    let s = sketch(&case.d);
    assert_near(at(&s, &case.start), [0.0, 15.0], "the line's start");
    assert_near(at(&s, &case.end), [0.0, 75.0], "the line's end");
    // The span stays put, and so does its value.
    assert_near(at(&s, &case.centre), [22.5, 30.0], "the centre");
    assert_near(
        assert_value_follows_span(&case, &before),
        [0.0, 0.0],
        "the span",
    );
    assert_near(text(&s, &case.diameter), TEXT, "the value");
}

#[test]
fn a_blocked_drag_leaves_the_value_in_place() {
    let mut case = centre_line_and_circle();
    command(
        &mut case.d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [case.line]}),
    );
    // Away from the fixed line: the diameter holds the centre where it is.
    let _ = case.d.command(
        &json!({"cmd": "sketch.drag", "sketch": "F1", "entity": case.centre, "to": [40, 30]})
            .to_string(),
    );
    let s = sketch(&case.d);
    assert_near(at(&s, &case.centre), [22.5, 30.0], "the centre");
    assert_near(at(&s, &case.start), [0.0, 0.0], "the line's start");
    assert_near(text(&s, &case.diameter), TEXT, "the value");
    assert!((measured(&s, &case.diameter) - 45.0).abs() <= 1e-6, "{s}");
}

#[test]
fn move_translate_of_the_circle_alone_takes_the_value_along() {
    // Move/Copy's Translate with Create Copy cleared, the circle only.
    let mut case = centre_line_and_circle();
    let before = sketch(&case.d);
    command(
        &mut case.d,
        json!({"cmd": "sketch.move", "sketch": "F1", "entities": [case.circle], "by": [0, 12]}),
    );
    let s = sketch(&case.d);
    assert_near(at(&s, &case.centre), [22.5, 42.0], "the centre");
    assert_near(at(&s, &case.start), [0.0, 0.0], "the line's start");
    assert_near(
        assert_value_follows_span(&case, &before),
        [0.0, 12.0],
        "the span",
    );
    assert_near(text(&s, &case.diameter), [0.0, 54.0], "the value");
}

#[test]
fn a_whole_selection_translation_still_carries_the_value() {
    let mut case = centre_line_and_circle();
    let before = sketch(&case.d);
    let by = [5.0, -7.0];
    command(
        &mut case.d,
        json!({"cmd": "sketch.move", "sketch": "F1", "entities": [case.line, case.circle],
               "by": by}),
    );
    let s = sketch(&case.d);
    for p in [&case.start, &case.end, &case.centre] {
        assert_near(at(&s, p), plus(at(&before, p), by), p);
    }
    assert_near(assert_value_follows_span(&case, &before), by, "the span");

    command(&mut case.d, json!({"cmd": "undo"}));
    let s = sketch(&case.d);
    for p in [&case.start, &case.end, &case.centre] {
        assert_near(at(&s, p), at(&before, p), p);
    }
    assert_near(text(&s, &case.diameter), TEXT, "the value after undo");
    command(&mut case.d, json!({"cmd": "redo"}));
    let s = sketch(&case.d);
    assert_near(at(&s, &case.centre), [27.5, 23.0], "the centre after redo");
    assert_near(
        text(&s, &case.diameter),
        plus(TEXT, by),
        "the value after redo",
    );
}
