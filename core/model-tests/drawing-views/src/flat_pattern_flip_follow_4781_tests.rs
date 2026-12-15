// SPDX-License-Identifier: MIT
//! A Flat Pattern view turned to its other side carries its details along
//! (mitcad#4781) on the mock kernel: a 40 x 20 blank at the origin, its
//! view's origin at (150, 150) on the sheet at 1:1, a detail circle on it
//! at x 10 of the view; flipped, the blank lies at x -40..0 of the view and
//! the circle at x -10, on the same corner of the blank. Flip off brings it
//! back; undo and redo take the circle with the view; the body's Seen From
//! changed turns every view of it, flipped or not, and carries their
//! details in the same undo step. Annotations on the blank's edges, which
//! the mock kernel does not name, are the CLI script
//! `drawing_flat_pattern_flip_follow.json` (OCCT).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

/// The view of this id as the `drawing` query gives it.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// A detail view's circle centre on its parent, on the sheet.
fn circle(doc: &Document<MockKernel>, id: u64) -> [f64; 2] {
    let v = view(doc, id);
    let c = &v["circle"]["center"];
    [
        c[0].as_f64().unwrap_or_else(|| panic!("{v}")),
        c[1].as_f64().unwrap(),
    ]
}

fn assert_at(doc: &Document<MockKernel>, id: u64, at: [f64; 2], why: &str) {
    let c = circle(doc, id);
    assert!(
        (c[0] - at[0]).abs() < 1e-6 && (c[1] - at[1]).abs() < 1e-6,
        "{why}: the circle of view {id} at {c:?}, expected {at:?}"
    );
}

fn seen_from(doc: &Document<MockKernel>, id: u64) -> String {
    view(doc, id)["flat_pattern"]["seen_from"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// Sheet rules F1, Sketch F2 with a 40 x 20 rectangle at the origin, the
/// sheet Face F3 (F3.b0) on it seen from the front, an A3 drawing D1 with
/// a Flat Pattern view of it (`flipped` as given) whose origin lies at
/// `place`, and a detail of it whose circle is at `center` on the sheet.
/// The ids of the view and the detail.
fn plate(
    flipped: bool,
    place: [f64; 2],
    center: [f64; 2],
    doc: &mut Document<MockKernel>,
) -> (u64, u64) {
    let view = command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
               "subject": {"type": "flat_pattern", "body": "F3.b0", "flipped": flipped},
               "at": place, "scale": "1:1"}),
    )["view"]
        .as_u64()
        .unwrap();
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": view, "place": place}),
    );
    let detail = command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": view,
               "center": center, "radius": 5, "at": [place[0], place[1] - 90.0]}),
    )["view"]
        .as_u64()
        .unwrap();
    (view, detail)
}

fn document() -> Document<MockKernel> {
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
    doc
}

#[test]
fn a_detail_follows_its_flat_pattern_view_flipped_and_back_with_undo_and_redo() {
    let mut doc = document();
    let (id, detail) = plate(false, [150.0, 150.0], [160.0, 155.0], &mut doc);
    assert_eq!(seen_from(&doc, id), "front");
    assert_at(&doc, detail, [160.0, 155.0], "placed");
    let place = view(&doc, detail)["place"].clone();

    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "flipped": true}),
    );
    assert_eq!(seen_from(&doc, id), "back");
    assert_at(&doc, detail, [140.0, 155.0], "flipped");
    // The detail's own place on the sheet stays.
    assert_eq!(view(&doc, detail)["place"], place);

    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(seen_from(&doc, id), "front");
    assert_at(&doc, detail, [160.0, 155.0], "undone");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(seen_from(&doc, id), "back");
    assert_at(&doc, detail, [140.0, 155.0], "redone");

    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "flipped": false}),
    );
    assert_eq!(seen_from(&doc, id), "front");
    assert_at(&doc, detail, [160.0, 155.0], "flipped back");

    // Another edit of the view (its bend notes) leaves the circle.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id, "bend_notes": false}),
    );
    assert_at(&doc, detail, [160.0, 155.0], "bend notes off");
}

#[test]
fn the_bodys_seen_from_turns_every_view_of_it_with_its_details_in_one_step() {
    let mut doc = document();
    let (plain, plain_detail) = plate(false, [120.0, 200.0], [130.0, 205.0], &mut doc);
    let (flipped, flipped_detail) = plate(true, [300.0, 200.0], [290.0, 205.0], &mut doc);
    assert_eq!(seen_from(&doc, plain), "front");
    assert_eq!(seen_from(&doc, flipped), "back");

    command(
        &mut doc,
        json!({"cmd": "set_flat_pattern", "body": "F3.b0", "reference_side": "back"}),
    );
    assert_eq!(seen_from(&doc, plain), "back");
    assert_eq!(seen_from(&doc, flipped), "front");
    assert_at(
        &doc,
        plain_detail,
        [110.0, 205.0],
        "the plain view seen from the back",
    );
    assert_at(
        &doc,
        flipped_detail,
        [310.0, 205.0],
        "the flipped view seen from the front",
    );
    // The views keep their Flip.
    assert!(view(&doc, plain)["subject"].get("flipped").is_none());
    assert_eq!(view(&doc, flipped)["subject"]["flipped"], true);
    let settings = query(&doc, json!({"query": "flat_pattern", "body": "F3.b0"}));
    assert_eq!(settings["settings"]["reference_side"], "back", "{settings}");

    // One undo step takes the Seen From and the circles back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(seen_from(&doc, plain), "front");
    assert_eq!(seen_from(&doc, flipped), "back");
    assert_at(&doc, plain_detail, [130.0, 205.0], "undone");
    assert_at(&doc, flipped_detail, [290.0, 205.0], "undone");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_at(&doc, plain_detail, [110.0, 205.0], "redone");
    assert_at(&doc, flipped_detail, [310.0, 205.0], "redone");

    // A change that keeps the side (Show Flat Pattern) moves nothing.
    command(
        &mut doc,
        json!({"cmd": "set_flat_pattern", "body": "F3.b0", "reference_side": "back", "shown": true}),
    );
    assert_at(&doc, plain_detail, [110.0, 205.0], "the side kept");
}
