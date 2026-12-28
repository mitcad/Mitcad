// SPDX-License-Identifier: MIT
//! What stands on a body a section leaves whole is drawn where the body is,
//! in front of the section's planes too, on a straight section, one limited
//! to its line, an offset and an angled one (mitcad#7008): a cosmetic weld
//! bead over its whole length, a weld symbol of the model's weld and a
//! dimension of the model. None of them is drawn of a body that lies wholly
//! on the side the section takes away; and such a body hides no bead, while
//! one drawn whole hides those behind it.
//!
//! A tee and a plate, seen from the front (x to the right, z up), cut by
//! sections up the front view that look along -x and keep what lies past
//! them. Their views show y to the right, from the plate's end at -60, and
//! z up.
//!
//! | body | x | y | z |
//! |---|---|---|---|
//! | F1.b0, the wall | 0 to 10 | -100 to 100 | 0 to 100 |
//! | F2.b0, the stem | -80 to 0 | -5 to 5 | 0 to 100 |
//! | F3.b0, the plate | -100 to -90 | -60 to 60 | 0 to 120 |
//! | F5.b0, the shield (one test) | 20 to 30 | -30 to -8 | 0 to 115 |
//!
//! Weld1 (F4) is a cosmetic fillet of the stem along its upright edge at the
//! wall (x 0, y -5); one toe of its bead runs up the wall's face at y -10.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const WALL: &str = "F1.b0";
const STEM: &str = "F2.b0";
const SHIELD: &str = "F5.b0";
const JOINT_EDGE: &str = "E{F2:side0|F2:side1}";

/// Where the views draw the toe, along their x.
const TOE: f64 = 50.0;

/// Across the stem, half way along it, and past its far end: the stem lies
/// wholly in front of the second.
const ACROSS: f64 = -50.0;
const PAST: f64 = -85.0;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn add_box(doc: &mut Document<MockKernel>, corner: [i32; 2], size: [i32; 3]) {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box",
               "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
               "length": size[0], "width": size[1], "height": size[2],
               "operation": "new_body"}}),
    );
}

/// The tee welded and the plate, the stem's height dimensioned in the model
/// between its bottom and its top (at its middle, x -40, in a plane the
/// sections look square at), the shield too when asked for; a drawing with
/// their front view at 1:1.
fn tee(shield: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    {
        let kernel = doc.kernel();
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        kernel.box_face_outlines.set(true);
        kernel.copies_by_bounds.set(true);
        kernel.lists_geometry.set(true);
        kernel.measures_selections.set(true);
        kernel.cuts_sections.set(true);
        kernel.cuts_along_legs.set(true);
    }
    add_box(&mut doc, [0, -100], [10, 200, 100]);
    add_box(&mut doc, [-80, -5], [80, 10, 100]);
    add_box(&mut doc, [-100, -60], [10, 120, 120]);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "weld", "kind": "fillet", "body": STEM,
               "other": WALL, "edges": [JOINT_EDGE], "size": 5, "bead": "cosmetic"}}),
    );
    if shield {
        add_box(&mut doc, [20, -30], [10, 22, 115]);
    }
    command(
        &mut doc,
        json!({"cmd": "add_annotation", "a": {"body": STEM, "face": "F2:bottom"},
               "b": {"body": STEM, "face": "F2:top"}, "plane": {"normal": [1, 0, 0]}}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [110, 120], "scale": "1:1"}),
    );
    doc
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

/// The kinds of section.
const KINDS: [&str; 4] = ["straight", "limited", "offset", "angled"];

/// A section of the front view up x `at` that keeps what lies left of it,
/// its line from below the bodies to z `top`; an offset one steps 3 to the
/// left at z 60, an angled one bends to the left there by 45 degrees. Its id.
fn section(doc: &mut Document<MockKernel>, kind: &str, at: f64, top: f64, bounded: bool) -> u64 {
    let place = point(&view(doc, 1)["place"]);
    let on_sheet = |corners: &[[f64; 2]]| -> Vec<[f64; 2]> {
        corners
            .iter()
            .map(|c| [place[0] + c[0], place[1] + c[1]])
            .collect()
    };
    let mut add = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section",
                         "parent": 1, "at": [300, 150], "flip": true, "bounded": bounded});
    match kind {
        "offset" => {
            let step = at - 3.0;
            add["path"] = json!(on_sheet(&[
                [at, -5.0],
                [at, 60.0],
                [step, 60.0],
                [step, top]
            ]));
            add["cut"] = json!("offset");
        }
        "angled" => {
            let end = at - (top - 60.0);
            add["path"] = json!(on_sheet(&[[at, -5.0], [at, 60.0], [end, top]]));
            add["cut"] = json!("angled");
        }
        _ => add["line"] = json!(on_sheet(&[[at, -5.0], [at, top]])),
    }
    command(doc, add)["view"].as_u64().unwrap()
}

/// A section of a kind across all the bodies' heights.
fn section_of(doc: &mut Document<MockKernel>, kind: &str, at: f64) -> u64 {
    section(doc, kind, at, 125.0, kind == "limited")
}

/// Sets whether the section cuts a body.
fn set_sectioned(doc: &mut Document<MockKernel>, id: u64, body: &str, sectioned: bool) {
    command(
        doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": id, "body": body,
               "sectioned": sectioned}),
    );
}

/// The upright lines a view draws at `x` along it, each from where to where
/// up it, both from the lower left corner of all its lines.
fn upright(doc: &Document<MockKernel>, id: u64, x: f64) -> Vec<[f64; 2]> {
    let name = view(doc, id)["group"].clone();
    let sheet = sheet(doc);
    let group = sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == "view" && g["id"] == name)
        .unwrap_or_else(|| panic!("no group {name} of view {id}"));
    let lines: Vec<[[f64; 2]; 2]> = group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item.get("line").is_some() && item["pen"] != "hatch")
        .map(|item| [point(&item["line"][0]), point(&item["line"][1])])
        .collect();
    let low = [0usize, 1].map(|k| {
        lines
            .iter()
            .flatten()
            .map(|p| p[k])
            .fold(f64::INFINITY, f64::min)
    });
    lines
        .iter()
        .filter(|line| line.iter().all(|p| near(p[0] - low[0], x)))
        .map(|[a, b]| [a[1].min(b[1]) - low[1], a[1].max(b[1]) - low[1]])
        .collect()
}

/// That the view draws the bead's toe as one line from `from` to `to`.
fn assert_toe(doc: &Document<MockKernel>, id: u64, [from, to]: [f64; 2], what: &str) {
    let drawn = upright(doc, id, TOE);
    let [[a, b]] = drawn.as_slice() else {
        panic!("{what}: one line of the toe: {drawn:?}");
    };
    assert!(near(*a, from) && near(*b, to), "{what}: {drawn:?}");
}

/// The answer of the model's weld symbols proposed on a view.
fn propose(doc: &mut Document<MockKernel>, id: u64) -> Value {
    command(
        doc,
        json!({"cmd": "propose_drawing_welds", "drawing": "D1", "view": id, "from_model": true}),
    )
}

/// That a view gets no symbol of the weld, and why.
fn assert_no_symbol(doc: &mut Document<MockKernel>, id: u64, what: &str) {
    let answer = propose(doc, id);
    assert_eq!(answer["annotations"], json!([]), "{what}: {answer}");
    let why = answer["skipped"][0]["why"].as_str().unwrap_or_default();
    assert!(
        why.starts_with("the view shows none of the joint edges"),
        "{what}: {answer}"
    );
}

/// The annotation of the drawing with this id.
fn annotation(doc: &Document<MockKernel>, id: &Value) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == *id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// The model's annotations the views bring in, with the view and the words
/// of each.
fn model_items(doc: &Document<MockKernel>) -> Vec<(u64, String)> {
    sheet(doc)["model_items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["view"].as_u64().unwrap(),
                e["label"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn bring_in_model_items(doc: &mut Document<MockKernel>, id: u64) {
    command(
        doc,
        json!({"cmd": "drawing_model_items", "drawing": "D1", "views": [id],
               "sketch_dimensions": false}),
    );
}

/// The ticket's case on a section across the stem: cut, the weld and the
/// dimension lie on the part taken away; left whole, all are drawn.
fn drawn_on_a_whole_body(kind: &str) {
    let mut doc = tee(false);
    let id = section_of(&mut doc, kind, ACROSS);
    bring_in_model_items(&mut doc, id);
    let toe = upright(&doc, id, TOE);
    assert!(toe.is_empty(), "{kind}: {toe:?}");
    assert_no_symbol(&mut doc, id, kind);
    assert!(model_items(&doc).is_empty(), "{kind}");

    // The wall stays cut: it lies wholly in front, and hides nothing.
    set_sectioned(&mut doc, id, STEM, false);
    assert_toe(&doc, id, [0.0, 100.0], kind);
    let answer = propose(&mut doc, id);
    assert_eq!(answer["skipped"], json!([]), "{kind}: {answer}");
    let symbol = annotation(&doc, &answer["annotations"][0]);
    assert_eq!(symbol["type"], "weld", "{kind}: {symbol}");
    assert_eq!(symbol["broken"], false, "{kind}: {symbol}");
    assert_eq!(symbol["picks"][0]["body"], STEM, "{kind}: {symbol}");
    assert_eq!(symbol["picks"][0]["edge"], JOINT_EDGE, "{kind}: {symbol}");
    assert_eq!(model_items(&doc), [(id, "100".to_owned())], "{kind}");

    // Left whole too, the wall is not drawn, and hides nothing still.
    set_sectioned(&mut doc, id, WALL, false);
    assert_toe(&doc, id, [0.0, 100.0], kind);

    // The dimension is kept as the drawing's own.
    let kept = command(
        &mut doc,
        json!({"cmd": "keep_drawing_model_items", "drawing": "D1", "view": id}),
    );
    let own = annotation(&doc, &kept["annotations"][0]);
    assert_eq!(own["broken"], false, "{kind}: {own}");
    assert!(near(own["value"].as_f64().unwrap(), 100.0), "{kind}: {own}");
}

#[test]
fn a_straight_section_draws_what_stands_on_a_whole_body() {
    drawn_on_a_whole_body("straight");
}

#[test]
fn a_limited_section_draws_what_stands_on_a_whole_body() {
    drawn_on_a_whole_body("limited");
}

#[test]
fn an_offset_section_draws_what_stands_on_a_whole_body() {
    drawn_on_a_whole_body("offset");
}

#[test]
fn an_angled_section_draws_what_stands_on_a_whole_body() {
    drawn_on_a_whole_body("angled");
}

#[test]
fn nothing_is_drawn_on_a_body_wholly_in_front() {
    for kind in KINDS {
        let mut doc = tee(false);
        let id = section_of(&mut doc, kind, PAST);
        bring_in_model_items(&mut doc, id);
        set_sectioned(&mut doc, id, STEM, false);
        let toe = upright(&doc, id, TOE);
        assert!(toe.is_empty(), "{kind}: {toe:?}");
        assert_no_symbol(&mut doc, id, kind);
        assert!(model_items(&doc).is_empty(), "{kind}");
    }
}

/// The shield stands in front of the planes, between the eye and the toe.
/// It reaches past the end at z 110 of a line the section is limited to, so
/// that left whole it is drawn whole there.
#[test]
fn a_whole_body_in_front_of_the_plane_hides_the_beads_behind_it() {
    for kind in ["limited", "offset"] {
        let mut doc = tee(true);
        let id = section(&mut doc, kind, ACROSS, 110.0, true);
        set_sectioned(&mut doc, id, STEM, false);
        // Cut, what of it stood before the toe is gone.
        assert_toe(&doc, id, [0.0, 100.0], kind);
        set_sectioned(&mut doc, id, SHIELD, false);
        let toe = upright(&doc, id, TOE);
        assert!(toe.is_empty(), "{kind}: {toe:?}");
    }
    // Past the plane of a section that is not limited nothing of it is
    // left: not drawn, it hides nothing.
    let mut doc = tee(true);
    let id = section_of(&mut doc, "straight", ACROSS);
    set_sectioned(&mut doc, id, STEM, false);
    set_sectioned(&mut doc, id, SHIELD, false);
    assert_toe(&doc, id, [0.0, 100.0], "straight");
}
