// SPDX-License-Identifier: MIT
//! A section's letters on its parent's cutting line (mitcad#3466, GitHub
//! #1169): each one dragged on its own, the other letter, the line and the
//! arrows staying; put back by Reset Label Position; kept from its own
//! arrow as the parent moves and the cut looks the other way; through
//! undo, saving and opening, and in the exported sheet. A half section is
//! the cut along the line from an outside edge to the middle; new
//! sections cut only along their line when the drawing's settings say so.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn near2(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// A block 40 x 30 x 20 from the origin and a drawing with its front view
/// at 1:1 at [100, 120] on an A3 sheet: the block's x 0..40 and z 0..20 on
/// the sheet's 80..120 and 110..130.
fn front_view() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    doc
}

/// A section A-A across the front view along an upright line; its id.
fn section(doc: &mut Document<MockKernel>) -> u64 {
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[95, 105], [95, 135]], "at": [250, 120]}),
    )["view"]
        .as_u64()
        .unwrap()
}

/// A view of the first sheet in the `drawing` query.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The section's mark on its parent: its letters' places (the line's
/// start's first) and everything else it draws.
fn mark(doc: &Document<MockKernel>) -> ([[f64; 2]; 2], Vec<Value>) {
    let groups =
        query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"].clone();
    let group = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == "section-line")
        .cloned()
        .unwrap_or_else(|| panic!("no section line: {groups}"));
    let items = group["items"].as_array().unwrap();
    let letters: Vec<[f64; 2]> = items
        .iter()
        .filter(|i| i.get("text").is_some())
        .map(|i| point(&i["at"]))
        .collect();
    assert_eq!(letters.len(), 2, "{group}");
    let rest = items
        .iter()
        .filter(|i| i.get("text").is_none())
        .cloned()
        .collect();
    ([letters[0], letters[1]], rest)
}

fn shifted(p: [f64; 2], by: [f64; 2]) -> [f64; 2] {
    [p[0] + by[0], p[1] + by[1]]
}

fn move_letter(doc: &mut Document<MockKernel>, id: u64, end: usize, by: [f64; 2]) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "letter_move": {"end": end, "by": by}}),
    );
}

#[test]
fn each_letter_moves_alone_and_goes_back() {
    let mut doc = front_view();
    let id = section(&mut doc);
    let ([first, second], lines) = mark(&doc);
    // Their boxes for a drag, about the letters.
    let boxes = view(&doc, id)["letter_boxes"].clone();
    assert_eq!(boxes.as_array().map(Vec::len), Some(2), "{boxes}");
    let lower = point(&boxes[0][0]);
    let upper = point(&boxes[0][1]);
    assert!(
        lower[0] < first[0] && first[0] < upper[0],
        "{boxes} {first:?}"
    );
    assert!(near(lower[1], first[1]), "{boxes} {first:?}");
    assert_eq!(
        view(&doc, id)["letter_offsets"],
        json!([[0.0, 0.0], [0.0, 0.0]])
    );

    // The first letter outside its arrow: the other, the line and the
    // arrows stay.
    move_letter(&mut doc, id, 0, [-6.0, 4.0]);
    assert_eq!(undo_label(&doc), "Move a letter of view 2 of Drawing1");
    let ([moved, still], same) = mark(&doc);
    assert!(near2(moved, shifted(first, [-6.0, 4.0])), "{moved:?}");
    assert!(near2(still, second), "{still:?}");
    assert_eq!(same, lines);
    assert_eq!(
        view(&doc, id)["letter_offsets"],
        json!([[-6.0, 4.0], [0.0, 0.0]])
    );
    // The second one on its own, twice: the drags add up.
    move_letter(&mut doc, id, 1, [3.0, 0.0]);
    move_letter(&mut doc, id, 1, [0.0, -2.0]);
    let ([a, b], _) = mark(&doc);
    assert!(near2(a, shifted(first, [-6.0, 4.0])));
    assert!(near2(b, shifted(second, [3.0, -2.0])), "{b:?}");

    // The parent moved: the letters go with their arrows.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "move": [10, 0]}),
    );
    let ([a, b], _) = mark(&doc);
    assert!(near2(a, shifted(first, [4.0, 4.0])), "{a:?}");
    assert!(near2(b, shifted(second, [13.0, -2.0])), "{b:?}");
    command(&mut doc, json!({"cmd": "undo"}));

    // Saved and opened again: drawn where they were.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["drawings"][0]["sheets"][0]["views"][1]["letter_offsets"],
        json!([[-6.0, 4.0], [3.0, -2.0]])
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    let ([a, b], _) = mark(&loaded);
    assert!(near2(a, shifted(first, [-6.0, 4.0])));
    assert!(near2(b, shifted(second, [3.0, -2.0])));

    // Reset Label Position: the first one behind its arrow again, the
    // second where it was dragged.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "letter_reset": 0}),
    );
    assert_eq!(undo_label(&doc), "Reset a letter of view 2 of Drawing1");
    let ([a, b], _) = mark(&doc);
    assert!(near2(a, first), "{a:?}");
    assert!(near2(b, shifted(second, [3.0, -2.0])));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(near2(mark(&doc).0[0], shifted(first, [-6.0, 4.0])));
}

#[test]
fn a_letter_keeps_its_offset_from_its_own_arrow_when_the_cut_looks_the_other_way() {
    let mut doc = front_view();
    let id = section(&mut doc);
    let ([first, _], _) = mark(&doc);
    move_letter(&mut doc, id, 0, [-6.0, 4.0]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "flip": true}),
    );
    // The line runs the other way: the dragged letter's arrow is now its
    // end's, and the letter is still 6 mm left of and 4 mm above where it
    // would stand behind that arrow.
    assert_eq!(
        view(&doc, id)["letter_offsets"],
        json!([[0.0, 0.0], [-6.0, 4.0]])
    );
    let ([_, dragged], _) = mark(&doc);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "letter_reset": 1}),
    );
    let ([_, behind], _) = mark(&doc);
    assert!(
        near2(dragged, shifted(behind, [-6.0, 4.0])),
        "{dragged:?} {behind:?}"
    );
    // Still at the same end of the line on the sheet (its lower end), only
    // on the other side of the line, as its arrow points the other way.
    assert!(near(behind[1], first[1]), "{behind:?} {first:?}");
}

#[test]
fn only_a_section_has_letters_to_move() {
    let mut doc = front_view();
    let id = section(&mut doc);
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "letter_move": {"end": 0, "by": [1, 1]}}),
    );
    assert!(
        why.contains("only a section, a detail or an auxiliary view"),
        "{why}"
    );
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
               "letter_move": {"end": 2, "by": [1, 1]}}),
    );
    assert!(why.contains("start's and end's"), "{why}");
    assert!(view(&doc, 1).get("letter_boxes").is_none());
}

#[test]
fn the_drawing_sets_the_letters_gap_behind_their_arrows() {
    let mut doc = front_view();
    section(&mut doc);
    let ([first, second], _) = mark(&doc);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "letter_gap": 4.0}),
    );
    // 2.5 mm further behind their arrows: along the direction of sight,
    // the same for both.
    let ([a, b], _) = mark(&doc);
    let d = [a[0] - first[0], a[1] - first[1]];
    assert!(near(d[0].hypot(d[1]), 2.5), "{d:?}");
    assert!(near2(b, shifted(second, d)), "{b:?}");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "letter_gap": null}),
    );
    assert!(near2(mark(&doc).0[0], first));
    let why = refused(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "letter_gap": -1}),
    );
    assert!(why.contains("gap"), "{why}");
}

#[test]
fn a_half_section_cuts_along_its_line_from_an_outside_edge_to_the_middle() {
    let mut doc = front_view();
    // What Half Section sends: the cut along its line, from left of the
    // block (sheet x 75) to its middle (x 100), at its mid height.
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[75, 120], [100, 120]], "at": [100, 40], "bounded": true}),
    )["view"]
        .as_u64()
        .unwrap();
    assert_eq!(view(&doc, id)["bounded"], true);
    // Its mark runs along the 25 mm it cuts, 6 mm beyond each end: the
    // other half of the block is not cut.
    let (_, items) = mark(&doc);
    let chain = items
        .iter()
        .find(|i| i["pen"] == "chain")
        .unwrap_or_else(|| panic!("{items:?}"));
    let (a, b) = (point(&chain["line"][0]), point(&chain["line"][1]));
    assert!(near((b[0] - a[0]).hypot(b[1] - a[1]), 37.0), "{a:?} {b:?}");
    // The kernel is given that half to cut: the strip from the line's start,
    // the model's x -5, to the block's middle, x 20.
    let planes = doc.kernel().projected_sections.borrow();
    let (plane, bound) = planes
        .iter()
        .flatten()
        .find_map(|plane| plane.bound.map(|bound| (plane, bound)))
        .expect("a limited section plane");
    let mut ends = [bound.from, bound.to].map(|t| plane.origin[0] + bound.along[0] * t);
    ends.sort_by(f64::total_cmp);
    assert!(near(ends[0], -5.0) && near(ends[1], 20.0), "{plane:?}");
}

#[test]
fn new_sections_cut_only_along_their_line_when_the_drawing_says_so() {
    let mut doc = front_view();
    let whole = section(&mut doc);
    assert_eq!(view(&doc, whole)["bounded"], false);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "sections_along_line": true}),
    );
    let drawing = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    assert_eq!(drawing["sections_along_line"], true);
    // The section made before stays as it was.
    assert_eq!(view(&doc, whole)["bounded"], false);
    let along = section(&mut doc);
    assert_eq!(view(&doc, along)["bounded"], true);
    // Asked for the whole plane: the whole plane.
    let asked = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[105, 105], [105, 135]], "at": [300, 120], "bounded": false}),
    )["view"]
        .as_u64()
        .unwrap();
    assert_eq!(view(&doc, asked)["bounded"], false);
    // Saved: the setting kept.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["drawings"][0]["defaults"]["sections_along_line"], true);
}
