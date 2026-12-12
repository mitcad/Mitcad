// SPDX-License-Identifier: MIT
//! A drawing's View Label Height (mitcad#4360, GitHub #1465): every view's
//! label (`SECTION A-A`, `DETAIL B`) and the letters its section lines and
//! detail circles write are as high as the drawing sets, 5 mm when it sets
//! nothing; the label stays clear of its view at any height, a dragged
//! label keeps its offset, and a height out of range is refused in words.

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

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// A block 40 x 30 x 20 from the origin and a drawing with its front view
/// at 1:1 at [100, 120] on an A3 sheet, a section A-A across it along an
/// upright line and a detail of its corner; the section's and the
/// detail's ids.
fn drawing() -> (Document<MockKernel>, u64, u64) {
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
    doc.kernel().cuts_sections.set(true);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    let section = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[95, 105], [95, 135]], "at": [250, 120]}),
    )["view"]
        .as_u64()
        .unwrap();
    let detail = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "detail", "parent": 1,
               "center": [115, 125], "radius": 6, "at": [200, 60]}),
    )["view"]
        .as_u64()
        .unwrap();
    (doc, section, detail)
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

/// A view of the first sheet in the `drawing` query.
fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// The heights of the texts the sheet's groups of `class` write.
fn heights(doc: &Document<MockKernel>, class: &str) -> Vec<f64> {
    let groups = sheet(doc)["groups"].clone();
    let found: Vec<f64> = groups
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == class)
        .flat_map(|g| g["items"].as_array().cloned().unwrap_or_default())
        .filter(|i| i.get("text").is_some())
        .map(|i| i["height"].as_f64().unwrap())
        .collect();
    assert!(!found.is_empty(), "no texts of {class}: {groups}");
    found
}

/// Every label and every letter of a section line and a detail circle is
/// `height` high; each label's box too, its top 4 mm under its view's box
/// unless it was dragged; each section letter's box as high.
fn all_at(doc: &Document<MockKernel>, section: u64, detail: u64, height: f64) {
    for class in ["view-label", "section-line", "detail-circle"] {
        let found = heights(doc, class);
        assert!(
            found.iter().all(|h| near(*h, height)),
            "{class}: {found:?}, not {height}"
        );
    }
    for id in [section, detail] {
        let v = view(doc, id);
        let (lo, hi) = (point(&v["label_box"][0]), point(&v["label_box"][1]));
        assert!(near(hi[1] - lo[1], height), "{v}");
        if v["label_offset"].is_null() {
            let shown = point(&v["box"][0]);
            assert!(near(hi[1], shown[1] - 4.0), "{v}");
        }
    }
    let boxes = view(doc, section)["letter_boxes"].clone();
    for b in boxes.as_array().unwrap() {
        assert!(near(point(&b[1])[1] - point(&b[0])[1], height), "{boxes}");
    }
}

#[test]
fn labels_and_letters_are_5_mm_unless_the_drawing_sets_their_height() {
    let (mut doc, section, detail) = drawing();
    let d = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    assert!(d["label_height"].is_null(), "{d}");
    all_at(&doc, section, detail, 5.0);
    // The default's places as always: the label's baseline 9 mm under
    // its view.
    let v = view(&doc, section);
    assert!(
        near(point(&v["label_box"][0])[1], point(&v["box"][0])[1] - 9.0),
        "{v}"
    );
    let saved_before = doc.to_json();
    let file: Value = serde_json::from_str(&saved_before).unwrap();
    assert!(
        file["drawings"][0]
            .get("defaults")
            .and_then(|d| d.get("label_height"))
            .is_none(),
        "{file}"
    );

    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "label_height": 3.5}),
    );
    let d = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    assert_eq!(d["label_height"], 3.5, "{d}");
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        "Edit Drawing1"
    );
    all_at(&doc, section, detail, 3.5);

    // Saved and opened again: drawn as high.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["drawings"][0]["defaults"]["label_height"], 3.5);
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.kernel().cuts_sections.set(true);
    command(&mut loaded, json!({"cmd": "recompute"}));
    all_at(&loaded, section, detail, 3.5);

    // Undone: 5 mm again; `null` too.
    command(&mut doc, json!({"cmd": "undo"}));
    all_at(&doc, section, detail, 5.0);
    command(&mut doc, json!({"cmd": "redo"}));
    all_at(&doc, section, detail, 3.5);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "label_height": null}),
    );
    all_at(&doc, section, detail, 5.0);
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let before: Value = serde_json::from_str(&saved_before).unwrap();
    assert_eq!(
        file["drawings"][0]["defaults"],
        before["drawings"][0]["defaults"]
    );
}

#[test]
fn a_taller_label_stands_further_under_its_view() {
    let (mut doc, section, detail) = drawing();
    let letters = letters_of(&doc);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "label_height": 12}),
    );
    all_at(&doc, section, detail, 12.0);
    // Its baseline 16 mm under its view: its top 4 mm under it as always.
    let v = view(&doc, section);
    let shown = point(&v["box"][0]);
    assert!(near(point(&v["label_box"][0])[1], shown[1] - 16.0), "{v}");
    // The section's letters (on an upright line, their arrows across it)
    // half of what they grew further behind their arrows, their baselines
    // lower in proportion to their height.
    let taller = letters_of(&doc);
    for (was, now) in letters.iter().zip(&taller) {
        assert!(near((now[0] - was[0]).abs(), 3.5), "{letters:?} {taller:?}");
        assert!(
            near(now[1] - was[1], -(12.0 - 5.0) * 0.35),
            "{letters:?} {taller:?}"
        );
    }
}

/// The places (the middles of their baselines) of the section line's two
/// letters.
fn letters_of(doc: &Document<MockKernel>) -> Vec<[f64; 2]> {
    let groups = sheet(doc)["groups"].clone();
    let found: Vec<[f64; 2]> = groups
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "section-line")
        .flat_map(|g| g["items"].as_array().cloned().unwrap_or_default())
        .filter(|i| i.get("text").is_some())
        .map(|i| point(&i["at"]))
        .collect();
    assert_eq!(found.len(), 2, "{groups}");
    found
}

#[test]
fn a_dragged_label_keeps_its_offset_at_another_height() {
    let (mut doc, section, detail) = drawing();
    let mut before = Vec::new();
    for id in [section, detail] {
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
                   "label_move": [12, -4]}),
        );
        before.push(view(&doc, id));
    }
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "label_height": 3.5}),
    );
    all_at(&doc, section, detail, 3.5);
    for (id, was) in [section, detail].into_iter().zip(before) {
        let now = view(&doc, id);
        assert_eq!(now["label_offset"], json!([12.0, -4.0]), "{now}");
        // Its middle where it was across; its top 4 mm under the view's
        // box, moved by the offset.
        let (lo, hi) = (point(&now["label_box"][0]), point(&now["label_box"][1]));
        let (wlo, whi) = (point(&was["label_box"][0]), point(&was["label_box"][1]));
        assert!(
            near((lo[0] + hi[0]) / 2.0, (wlo[0] + whi[0]) / 2.0),
            "{now}"
        );
        assert!(near(hi[1], point(&now["box"][0])[1] - 4.0 - 4.0), "{now}");
        assert!(near(hi[1], whi[1]), "{now} {was}");
        // Put back under its view (Reset Label Position): its top 4 mm
        // under the view's box.
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": id,
                   "label_offset": [0, 0]}),
        );
        let reset = view(&doc, id);
        assert!(reset["label_offset"].is_null(), "{reset}");
        assert!(
            near(
                point(&reset["label_box"][1])[1],
                point(&reset["box"][0])[1] - 4.0
            ),
            "{reset}"
        );
    }
}

#[test]
fn a_label_height_out_of_range_is_refused_in_words() {
    let (mut doc, _, _) = drawing();
    for height in [json!(1.0), json!(25), json!(-3)] {
        let why = refused(
            &mut doc,
            json!({"cmd": "edit_drawing", "drawing": "D1", "label_height": height}),
        );
        assert!(
            why.contains("view label's letters are 1.8 to 20 mm high"),
            "{why}"
        );
    }
    let d = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    assert!(d["label_height"].is_null(), "{d}");
    // Its ends are taken.
    for height in [1.8, 20.0] {
        command(
            &mut doc,
            json!({"cmd": "edit_drawing", "drawing": "D1", "label_height": height}),
        );
    }
}
