// SPDX-License-Identifier: MIT
//! Drawing sketches on a model space view (mitcad#6831): the lines, arcs,
//! circles and polyline segments of the 2D drafting come into the sketch as
//! linked reference curves, as a design view's edges do.
//!
//! - Added with `project`, a sketch has all the view shows, a block
//!   reference's contents too, and no text, hatch or ellipse; the drafting
//!   stays as it was. More than 400 are not projected, with a warning.
//! - `project` picks one more by a click or by what the
//!   `drafting_viewport_curve` query names; one projected before is used
//!   again; what a view does not have is refused in words.
//! - The sketch's own lines are held to them (coincident, perpendicular,
//!   tangent) and dimensions read the drafted length, in inches at 1:10
//!   too.
//! - They follow a moved, turned and scaled block reference and the view's
//!   window, scale and turn, the sketch's own lines with the drafting; one
//!   deleted, on a layer the view freezes or outside its window stays where
//!   it was, with a warning.
//! - Their line type is the drafting's own; a hatch is closed by a
//!   projected block's sides; saved and opened they follow still; pasted
//!   into another drawing they are free of the first one's drafting.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// Where the view's middle lies on the sheet.
const PLACE: P2 = [200.0, 150.0];

type P2 = [f64; 2];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn point(value: &Value) -> P2 {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// Within 0.000001 mm.
fn at(p: P2, q: P2) -> bool {
    (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6
}

/// How the view puts the model space on the sheet: the middle of its window
/// and the paper millimetres to a unit.
#[derive(Clone, Copy)]
struct Look {
    middle: P2,
    scale: f64,
}

/// The window of [`plan`] at 1:2.
const PLAN: Look = Look {
    middle: [90.0, 50.0],
    scale: 0.5,
};

impl Look {
    fn sheet(self, p: P2) -> P2 {
        [
            PLACE[0] + self.scale * (p[0] - self.middle[0]),
            PLACE[1] + self.scale * (p[1] - self.middle[1]),
        ]
    }
}

/// The handles the tests change.
struct Drafted {
    /// The line from (0, 0) to (100, 0).
    line: String,
    block: String,
    reference: String,
}

fn text_of(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("{value}"))
        .to_owned()
}

/// A drawing whose model space holds a line, an arc, a circle, a polyline
/// of two sides, a block reference holding a line, a text, a hatch and an
/// ellipse, shown at 1:2 in view 1.
fn plan() -> (Document<MockKernel>, Drafted) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let styles = query(
        &doc,
        json!({"query": "drafting_text_styles", "drawing": "D1"}),
    );
    let style = styles["styles"][0]["handle"].clone();
    let own = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [20, 0]}
        ]}),
    );
    let defined = command(
        &mut doc,
        json!({"cmd": "drafting_define_block", "drawing": "D1", "name": "Valve",
               "base": [0, 0], "handles": own["handles"], "originals": "delete"}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "ARC", "center": [40, 60], "radius": 10,
             "start_angle": 0.0, "end_angle": std::f64::consts::PI},
            {"type": "CIRCLE", "center": [80, 60], "radius": 8},
            {"type": "LWPOLYLINE",
             "vertices": [{"at": [100, 20]}, {"at": [130, 20]}, {"at": [130, 50]}]},
            {"type": "TEXT", "at": [0, 95], "height": 5.0, "text": "Pump", "style": style},
            {"type": "HATCH", "pattern": "ANSI31", "pattern_type": 1, "scale": 1.0,
             "loops": [{"boundary": {"form": "polyline", "closed": true,
                 "vertices": [{"at": [10, 70]}, {"at": [20, 70]},
                              {"at": [20, 80]}, {"at": [10, 80]}]}}]},
            {"type": "ELLIPSE", "center": [150, 80], "major_axis": [10, 0], "ratio": 0.5}
        ]}),
    );
    let inserted = command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "Valve",
               "at": [150, 20]}),
    );
    let view = command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[-10, -10], [190, 110]], "scale": PLAN.scale, "place": PLACE}),
    );
    assert_eq!(view["view"], 1, "{view}");
    let drafted = Drafted {
        line: text_of(&added["handles"][0]),
        block: text_of(&defined["block"]),
        reference: text_of(&inserted["handle"]),
    };
    (doc, drafted)
}

fn add_sketch(doc: &mut Document<MockKernel>, project: bool) -> Value {
    command(
        doc,
        json!({"cmd": "add_drawing_sketch", "drawing": "D1", "view": 1, "project": project}),
    )
}

fn edits(edits: Value) -> Value {
    json!({"cmd": "edit_drawing_sketch", "drawing": "D1", "view": 1, "sketch": 1, "edits": edits})
}

fn edit(doc: &mut Document<MockKernel>, asked: Value) -> Value {
    command(doc, edits(asked))
}

fn edit_refused(doc: &mut Document<MockKernel>, asked: Value) -> String {
    refused(doc, edits(asked))
}

fn viewport(doc: &mut Document<MockKernel>, change: Value) {
    let mut asked = json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 1});
    for (key, value) in change.as_object().unwrap() {
        asked[key] = value.clone();
    }
    command(doc, asked);
}

fn sketch(doc: &Document<MockKernel>, number: u32) -> Value {
    query(
        doc,
        json!({"query": "drawing_sketch", "drawing": "D1", "view": 1, "sketch": number}),
    )
}

fn curves(answer: &Value) -> Vec<Value> {
    answer["curves"].as_array().unwrap().clone()
}

/// The id of the sketch's line between two sheet points, in either
/// direction; none where it has none.
fn line_between(answer: &Value, a: P2, b: P2) -> Option<String> {
    curves(answer)
        .iter()
        .find(|c| {
            c["line"].is_array() && {
                let (p, q) = (point(&c["line"][0]), point(&c["line"][1]));
                (at(p, a) && at(q, b)) || (at(p, b) && at(q, a))
            }
        })
        .map(|c| text_of(&c["id"]))
}

#[track_caller]
fn line_id(answer: &Value, a: P2, b: P2) -> String {
    line_between(answer, a, b).unwrap_or_else(|| panic!("no line {a:?} to {b:?}: {answer}"))
}

/// The two ends of the curve `id` on the sheet.
fn ends(answer: &Value, id: &str) -> (P2, P2) {
    curves(answer)
        .iter()
        .find(|c| c["id"] == id)
        .map(|c| (point(&c["line"][0]), point(&c["line"][1])))
        .unwrap_or_else(|| panic!("no curve {id}: {answer}"))
}

#[track_caller]
fn point_id(answer: &Value, p: P2) -> String {
    answer["points"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| at(point(&q["sheet"]), p))
        .map(|q| text_of(&q["id"]))
        .unwrap_or_else(|| panic!("no point at {p:?}: {answer}"))
}

/// The points and the curve an edit made, in that order.
fn made(answer: &Value) -> Vec<String> {
    answer["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(text_of)
        .collect()
}

/// What the design file keeps of drawing `k`.
fn kept(doc: &Document<MockKernel>, k: usize) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["drawings"][k].clone()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

#[track_caller]
fn no_warnings(answer: &Value) {
    assert_eq!(answer["warnings"], json!([]), "{answer}");
}

#[track_caller]
fn warns_lost(answer: &Value) {
    let warnings = answer["warnings"].as_array().unwrap();
    assert!(
        warnings.len() == 1
            && warnings[0]
                .as_str()
                .unwrap()
                .contains("no longer in the view"),
        "{answer}"
    );
}

#[test]
fn a_new_sketch_has_the_lines_arcs_and_circles_the_view_shows() {
    let (mut doc, _) = plan();
    let drafting = kept(&doc, 0)["drafting"].clone();
    no_warnings(&add_sketch(&mut doc, true));
    assert_eq!(
        undo_label(&doc),
        "Add Sketch1 to Model Space View 1 of Drawing1"
    );
    let answer = sketch(&doc, 1);
    no_warnings(&answer);
    assert_eq!(answer["model_space"], true, "{answer}");
    let found = curves(&answer);
    // The line, the arc, the circle, the polyline's two sides and the
    // block's line; the text, the hatch and the ellipse are not projected.
    assert_eq!(found.len(), 6, "{answer}");
    assert!(found.iter().all(|c| c["reference"] == true), "{answer}");
    for (a, b) in [
        ([0.0, 0.0], [100.0, 0.0]),
        ([100.0, 20.0], [130.0, 20.0]),
        ([130.0, 20.0], [130.0, 50.0]),
        ([150.0, 20.0], [170.0, 20.0]),
    ] {
        line_id(&answer, PLAN.sheet(a), PLAN.sheet(b));
    }
    for (center, radius) in [([40.0, 60.0], 5.0), ([80.0, 60.0], 4.0)] {
        assert!(
            found.iter().any(|c| {
                c["arc"].is_object()
                    && at(point(&c["arc"]["center"]), PLAN.sheet(center))
                    && (c["arc"]["radius"].as_f64().unwrap() - radius).abs() < 1e-6
            }),
            "no curve round {center:?}: {answer}"
        );
    }
    // The drafting itself is as it was, and one Undo takes the sketch back.
    assert_eq!(kept(&doc, 0)["drafting"], drafting);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        kept(&doc, 0)["sheets"][0]["views"][0]["sketches"],
        Value::Null
    );
}

#[test]
fn project_takes_the_drafted_line_a_click_picks() {
    let (mut doc, drafted) = plan();
    add_sketch(&mut doc, false);
    assert!(curves(&sketch(&doc, 1)).is_empty());
    // A little beside the block's line, which the click names by the
    // reference it is seen through.
    let click = [
        PLAN.sheet([160.0, 20.0])[0],
        PLAN.sheet([160.0, 20.0])[1] + 0.4,
    ];
    let picked = query(
        &doc,
        json!({"query": "drafting_viewport_curve", "drawing": "D1", "view": 1, "at": click}),
    );
    assert_eq!(picked["seen"], "line", "{picked}");
    assert_eq!(
        picked["drafted"]["references"],
        json!([{"reference": drafted.reference}]),
        "{picked}"
    );
    let mark = &picked["items"][0]["line"];
    assert!(at(point(&mark[0]), PLAN.sheet([150.0, 20.0])), "{picked}");
    assert!(at(point(&mark[1]), PLAN.sheet([170.0, 20.0])), "{picked}");
    let projected = edit(&mut doc, json!([{"op": "project", "at": click}]));
    let line = made(&projected);
    assert_eq!(line.len(), 3, "{projected}");
    assert_eq!(
        line_id(
            &sketch(&doc, 1),
            PLAN.sheet([150.0, 20.0]),
            PLAN.sheet([170.0, 20.0])
        ),
        line[2]
    );
    // Named by what the query answered: the same line, used again.
    let again = edit(
        &mut doc,
        json!([{"op": "project", "drafted": picked["drafted"]}]),
    );
    assert_eq!(again["entities"], json!([]), "{again}");
    assert_eq!(again["reused"], json!(line), "{again}");
    // A polyline's second side and the arc.
    edit(
        &mut doc,
        json!([{"op": "project", "at": PLAN.sheet([130.0, 40.0])},
               {"op": "project", "at": PLAN.sheet([40.0, 70.0])}]),
    );
    let answer = sketch(&doc, 1);
    assert_eq!(curves(&answer).len(), 3, "{answer}");
    line_id(
        &answer,
        PLAN.sheet([130.0, 20.0]),
        PLAN.sheet([130.0, 50.0]),
    );
}

#[test]
fn what_the_view_has_not_is_refused_in_words() {
    let (mut doc, drafted) = plan();
    add_sketch(&mut doc, false);
    let before = doc.to_json();
    let empty = PLAN.sheet([60.0, 30.0]);
    let nothing = query(
        &doc,
        json!({"query": "drafting_viewport_curve", "drawing": "D1", "view": 1, "at": empty}),
    );
    assert_eq!(nothing["drafted"], Value::Null, "{nothing}");
    for (asked, words) in [
        (json!({"op": "project", "at": empty}), "no drafted line"),
        (
            json!({"op": "project", "at": PLAN.sheet([160.0, 80.0])}),
            "an ellipse",
        ),
        (
            json!({"op": "project", "pick": {"body": "F2.b0"}}),
            "shows no edges of the model",
        ),
        (
            json!({"op": "project", "at": empty, "drafted": {"entity": drafted.line}}),
            "not both",
        ),
        (
            json!({"op": "project", "drafted": {"entity": "FFFFF"}}),
            "gone",
        ),
        (json!({"op": "project"}), "a click on it"),
    ] {
        let error = edit_refused(&mut doc, json!([asked]));
        assert!(error.contains(words), "{asked}: {error}");
    }
    assert_eq!(doc.to_json(), before);

    // A view of the model has no drafted lines.
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
             "at": [100, 120], "scale": "1:1"},
        ]),
    );
    add_sketch(&mut doc, false);
    assert_eq!(sketch(&doc, 1)["model_space"], false);
    let error = edit_refused(
        &mut doc,
        json!([{"op": "project", "drafted": {"entity": "2F"}}]),
    );
    assert!(error.contains("not the 2D drafting"), "{error}");
}

#[test]
fn lines_are_held_to_the_drafting_and_dimensions_read_its_length() {
    let (mut doc, _) = plan();
    add_sketch(&mut doc, true);
    let answer = sketch(&doc, 1);
    let (from, to) = (PLAN.sheet([0.0, 0.0]), PLAN.sheet([100.0, 0.0]));
    let edge = line_id(&answer, from, to);
    let corner = point_id(&answer, to);
    let circle = curves(&answer)
        .iter()
        .find(|c| c["arc"].is_object() && at(point(&c["arc"]["center"]), PLAN.sheet([80.0, 60.0])))
        .map(|c| text_of(&c["id"]))
        .unwrap();
    let own = made(&edit(
        &mut doc,
        json!([{"op": "line", "points": [PLAN.sheet([100.0, 5.0]), PLAN.sheet([104.0, 40.0])]}]),
    ));
    let held = edit(
        &mut doc,
        json!([
            {"op": "constraint", "constraint": {"type": "coincident", "point": own[0], "entity": corner}},
            {"op": "constraint", "constraint": {"type": "perpendicular", "a": own[2], "b": edge}},
            {"op": "dimension", "dimension": {"type": "length", "line": own[2]}, "value": "30 mm"},
            {"op": "dimension", "dimension": {"type": "length", "line": edge}, "driven": true},
        ]),
    );
    assert_eq!(held["dof"], 0, "{held}");
    let answer = sketch(&doc, 1);
    let (a, b) = ends(&answer, &own[2]);
    assert!(at(a, to), "{a:?}");
    assert!(at(b, PLAN.sheet([100.0, 30.0])), "{b:?}");
    // The drafted line is 100 mm, 50 mm on the sheet.
    let measured = answer["dimensions"][1]["measured"].as_f64().unwrap();
    assert!((measured - 100.0).abs() < 1e-6, "{measured}");
    // A line tangent to the drafted circle, 4 mm on the sheet from its
    // centre to its edge.
    let tangent = made(&edit(
        &mut doc,
        json!([{"op": "line", "points": [PLAN.sheet([65.0, 70.0]), PLAN.sheet([95.0, 71.0])]}]),
    ));
    edit(
        &mut doc,
        json!([{"op": "constraint",
                "constraint": {"type": "tangent", "a": tangent[2], "b": circle}}]),
    );
    let answer = sketch(&doc, 1);
    let (a, b) = ends(&answer, &tangent[2]);
    let c = PLAN.sheet([80.0, 60.0]);
    let d = [b[0] - a[0], b[1] - a[1]];
    let away = ((c[0] - a[0]) * d[1] - (c[1] - a[1]) * d[0]).abs() / d[0].hypot(d[1]);
    assert!((away - 4.0).abs() < 1e-6, "{away}");
    // The projected curves stay the drafting's.
    line_id(&answer, from, to);
    no_warnings(&answer);
}

#[test]
fn the_lines_follow_a_block_reference_and_the_window() {
    let (mut doc, drafted) = plan();
    add_sketch(&mut doc, true);
    let (from, to) = (PLAN.sheet([150.0, 20.0]), PLAN.sheet([170.0, 20.0]));
    let answer = sketch(&doc, 1);
    let line = line_id(&answer, from, to);
    let end = point_id(&answer, to);
    let own = made(&edit(
        &mut doc,
        json!([{"op": "line", "points": [PLAN.sheet([165.0, 30.0]), PLAN.sheet([180.0, 35.0])]}]),
    ));
    let free = made(&edit(
        &mut doc,
        json!([{"op": "line", "points": [PLAN.sheet([10.0, 85.0]), PLAN.sheet([30.0, 90.0])]}]),
    ));
    edit(
        &mut doc,
        json!([{"op": "constraint",
                "constraint": {"type": "coincident", "point": own[0], "entity": end}}]),
    );
    // The reference moved, turned a quarter and made twice as large.
    command(
        &mut doc,
        json!({"cmd": "drafting_modify", "drawing": "D1", "entities": [
            {"handle": drafted.reference, "type": "INSERT", "block": drafted.block,
             "at": [150, 30], "rotation": std::f64::consts::FRAC_PI_2, "scale": [2, 2]}
        ]}),
    );
    let follows = |doc: &Document<MockKernel>, look: Look| {
        let answer = sketch(doc, 1);
        no_warnings(&answer);
        let (a, b) = ends(&answer, &line);
        assert!(at(a, look.sheet([150.0, 30.0])), "{a:?}");
        assert!(at(b, look.sheet([150.0, 70.0])), "{b:?}");
        let (a, _) = ends(&answer, &own[2]);
        assert!(at(a, look.sheet([150.0, 70.0])), "the held line: {a:?}");
        // What is held to nothing stays beside the drafting too.
        let (a, b) = ends(&answer, &free[2]);
        assert!(at(a, look.sheet([10.0, 85.0])), "the free line: {a:?}");
        assert!(at(b, look.sheet([30.0, 90.0])), "the free line: {b:?}");
    };
    follows(&doc, PLAN);
    viewport(&mut doc, json!({"pan": [10, -5]}));
    let panned = Look {
        middle: [100.0, 45.0],
        ..PLAN
    };
    follows(&doc, panned);
    viewport(&mut doc, json!({"scale": 1.0}));
    follows(
        &doc,
        Look {
            scale: 1.0,
            ..panned
        },
    );
    // Undone, the window and the sketch go back together.
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    follows(&doc, PLAN);
    // The window given with the view's subject: the same.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "subject": {"type": "model_space", "scale": 0.5,
                           "window": {"min": [0, -15], "max": [200, 105]}}}),
    );
    follows(&doc, panned);
}

#[test]
fn a_turned_view_keeps_the_lines_on_its_drafting() {
    let (mut doc, _) = plan();
    add_sketch(&mut doc, true);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "rotation": 90}),
    );
    let answer = sketch(&doc, 1);
    no_warnings(&answer);
    // Where a click finds the drafted line, turned with the view
    // (mitcad#6837), the sketch has it.
    let place = point(
        &query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"][0]["place"],
    );
    let on = |p: P2| {
        [
            place[0] - PLAN.scale * (p[1] - PLAN.middle[1]),
            place[1] + PLAN.scale * (p[0] - PLAN.middle[0]),
        ]
    };
    let picked = query(
        &doc,
        json!({"query": "drafting_viewport_curve", "drawing": "D1", "view": 1,
               "at": on([50.0, 0.0])}),
    );
    let mark = &picked["items"][0]["line"];
    line_id(&answer, point(&mark[0]), point(&mark[1]));
}

#[test]
fn a_line_gone_frozen_or_outside_stays_with_a_warning() {
    let (mut doc, _) = plan();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    let wall = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "layer": "Walls", "start": [20, 30], "end": [60, 30]}
        ]}),
    )["handles"][0]
        .clone();
    add_sketch(&mut doc, false);
    let projected = edit(
        &mut doc,
        json!([{"op": "project", "at": PLAN.sheet([40.0, 30.0])}]),
    );
    let line = made(&projected)[2].clone();
    let stays = |doc: &Document<MockKernel>, look: Look, lost: bool| {
        let answer = sketch(doc, 1);
        let (a, b) = ends(&answer, &line);
        assert!(at(a, look.sheet([20.0, 30.0])), "{a:?}");
        assert!(at(b, look.sheet([60.0, 30.0])), "{b:?}");
        if lost {
            warns_lost(&answer);
        } else {
            no_warnings(&answer);
        }
    };
    stays(&doc, PLAN, false);
    // Its layer frozen in the view, then thawed; a sketch added meanwhile
    // does not have it.
    let layers = |key: &str| json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": 1, key: ["Walls"]});
    command(&mut doc, layers("freeze"));
    stays(&doc, PLAN, true);
    add_sketch(&mut doc, true);
    let second = sketch(&doc, 2);
    assert_eq!(curves(&second).len(), 6, "{second}");
    command(&mut doc, layers("thaw"));
    stays(&doc, PLAN, false);
    // The window moved off it.
    viewport(&mut doc, json!({"window": [[70, -10], [190, 110]]}));
    let beside = Look {
        middle: [130.0, 50.0],
        ..PLAN
    };
    stays(&doc, beside, true);
    command(&mut doc, json!({"cmd": "undo"}));
    stays(&doc, PLAN, false);
    // Deleted; an edit of the sketch says so too.
    command(
        &mut doc,
        json!({"cmd": "drafting_erase", "drawing": "D1", "handles": [wall]}),
    );
    stays(&doc, PLAN, true);
    warns_lost(&edit(
        &mut doc,
        json!([{"op": "line", "points": [PLAN.sheet([20.0, 40.0]), PLAN.sheet([60.0, 41.0])]}]),
    ));
    stays(&doc, PLAN, true);
}

#[test]
fn a_drafted_length_in_inches_is_true_size_at_1_to_10() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_units", "drawing": "D1", "unit": "inches"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [2, 0]}
        ]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[-10, -10], [30, 20]], "scale": 0.1, "place": PLACE}),
    );
    // A tenth of 25.4 mm to an inch.
    let look = Look {
        middle: [10.0, 5.0],
        scale: 2.54,
    };
    add_sketch(&mut doc, true);
    let line = line_id(
        &sketch(&doc, 1),
        look.sheet([0.0, 0.0]),
        look.sheet([2.0, 0.0]),
    );
    edit(
        &mut doc,
        json!([{"op": "dimension", "dimension": {"type": "length", "line": line}, "driven": true}]),
    );
    let measured = |doc: &Document<MockKernel>| {
        sketch(doc, 1)["dimensions"][0]["measured"]
            .as_f64()
            .unwrap()
    };
    assert!((measured(&doc) - 50.8).abs() < 1e-6, "{}", measured(&doc));
    viewport(&mut doc, json!({"scale": 0.05}));
    assert!((measured(&doc) - 50.8).abs() < 1e-6, "{}", measured(&doc));
}

#[test]
fn a_projected_line_is_drawn_as_the_drafting_draws_it() {
    let (mut doc, _) = plan();
    add_sketch(&mut doc, true);
    let (from, to) = (PLAN.sheet([0.0, 0.0]), PLAN.sheet([100.0, 0.0]));
    let edge = line_id(&sketch(&doc, 1), from, to);
    let before = doc.to_json();
    let error = edit_refused(
        &mut doc,
        json!([{"op": "pen", "curves": [edge], "width": "thin"}]),
    );
    assert!(error.contains("in the model space"), "{error}");
    assert_eq!(doc.to_json(), before);
    // The sketch's own line has its own.
    let own = made(&edit(
        &mut doc,
        json!([{"op": "line", "points": [PLAN.sheet([10.0, 10.0]), PLAN.sheet([40.0, 12.0])]}]),
    ));
    edit(
        &mut doc,
        json!([{"op": "pen", "curves": [own[2]], "width": "thick"}]),
    );
}

#[test]
fn more_lines_than_are_projected_at_once_are_named() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let lines: Vec<Value> = (0..401)
        .map(|k| {
            let y = 0.25 * f64::from(k);
            json!({"type": "LINE", "start": [0, y], "end": [50, y]})
        })
        .collect();
    let handles = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": lines}),
    )["handles"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[-10, -10], [190, 110]], "scale": 0.5, "place": PLACE}),
    );
    let added = add_sketch(&mut doc, true);
    let warning = added["warnings"][0].as_str().unwrap_or_default();
    assert!(warning.contains("more than 400 lines"), "{added}");
    assert!(curves(&sketch(&doc, 1)).is_empty());
    // One fewer: all of them.
    command(
        &mut doc,
        json!({"cmd": "drafting_erase", "drawing": "D1", "handles": [handles[0]]}),
    );
    no_warnings(&add_sketch(&mut doc, true));
    assert_eq!(curves(&sketch(&doc, 2)).len(), 400);
}

#[test]
fn a_projected_block_s_sides_close_a_hatch() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let square = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LWPOLYLINE", "closed": true,
             "vertices": [{"at": [0, 0]}, {"at": [40, 0]}, {"at": [40, 40]}, {"at": [0, 40]}]}
        ]}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_define_block", "drawing": "D1", "name": "Pad",
               "base": [0, 0], "handles": square["handles"], "originals": "convert"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0,
               "window": [[-10, -10], [190, 110]], "scale": 0.5, "place": PLACE}),
    );
    add_sketch(&mut doc, true);
    assert_eq!(curves(&sketch(&doc, 1)).len(), 4);
    edit(
        &mut doc,
        json!([{"op": "hatch", "at": PLAN.sheet([20.0, 20.0])}]),
    );
    let sheet = query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    let hatched = sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["id"] == "V1S1")
        .filter_map(|g| g["items"].as_array())
        .flatten()
        .filter(|item| item["pen"] == "hatch")
        .count();
    assert!(hatched > 3, "{hatched} hatch lines");
}

#[test]
fn saved_and_opened_the_lines_follow_still() {
    let (mut doc, drafted) = plan();
    add_sketch(&mut doc, true);
    let links = kept(&doc, 0)["sheets"][0]["views"][0]["sketches"][0]["links"].clone();
    assert_eq!(
        links[0]["drafted"],
        json!({"entity": drafted.line}),
        "{links}"
    );
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    let line = line_id(
        &sketch(&opened, 1),
        PLAN.sheet([0.0, 0.0]),
        PLAN.sheet([100.0, 0.0]),
    );
    command(
        &mut opened,
        json!({"cmd": "drafting_modify", "drawing": "D1", "entities": [
            {"handle": drafted.line, "type": "LINE", "start": [5, 5], "end": [90, 15]}
        ]}),
    );
    let answer = sketch(&opened, 1);
    no_warnings(&answer);
    let (a, b) = ends(&answer, &line);
    assert!(at(a, PLAN.sheet([5.0, 5.0])), "{a:?}");
    assert!(at(b, PLAN.sheet([90.0, 15.0])), "{b:?}");
}

#[test]
fn pasted_into_another_drawing_the_lines_leave_the_first_one_s_drafting() {
    let (mut doc, _) = plan();
    add_sketch(&mut doc, true);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let copied = query(
        &doc,
        json!({"query": "copy_drawing_items", "drawing": "D1", "sheet": 0, "views": [1]}),
    );
    command(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D2", "sheet": 0,
               "items": copied["items"], "from": copied["drawing"], "offset": [0, 0]}),
    );
    let pasted = kept(&doc, 1)["sheets"][0]["views"][0]["sketches"][0].clone();
    assert!(!pasted.is_null());
    assert_eq!(pasted["links"], Value::Null, "{pasted}");
    // The copy on the same drawing's sheet follows the drafting still.
    command(
        &mut doc,
        json!({"cmd": "paste_drawing_items", "drawing": "D1", "sheet": 0,
               "items": copied["items"], "from": copied["drawing"], "offset": [5, 5]}),
    );
    let same = kept(&doc, 0)["sheets"][0]["views"][1]["sketches"][0].clone();
    assert_eq!(same["links"].as_array().map(Vec::len), Some(6), "{same}");
}
