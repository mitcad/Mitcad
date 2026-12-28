// SPDX-License-Identifier: MIT
//! Accepted overlaps (mitcad#7242) on the mock kernel
//! (`MockKernel::box_interferences`: the overlap of the bodies' boxes and
//! the distances from their sides): an overlap accepted, smaller, grown by
//! volume, by depth and by place with each limit's edge, gone and broken;
//! one placement and every placement, with one added later; a body renamed,
//! moved, split, transferred (also into a flexible occurrence), copied and
//! deleted; a linked design's own, wherever its bodies came in;
//! threads that differ; undo, saving and opening; the version comparison;
//! an overlap that cannot be computed; and a design that accepts none, which
//! is answered and written as before. The depth of a real press fit is
//! `cli.accepted_overlaps`.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::ids::BodyUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::{AnalysisApi, DocumentApi};
use mitcad_model_diff::diff_documents;

use crate::thread_joints_6575_tests::joint;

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

fn check(doc: &Document<MockKernel>, extra: Value) -> Value {
    let mut query = json!({"query": "interference"});
    for (key, value) in extra.as_object().unwrap() {
        query[key] = value.clone();
    }
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn whole(doc: &Document<MockKernel>) -> Value {
    check(doc, json!({}))
}

/// The mock with overlaps by boxes, which bodies read from their data (a
/// linked design's) keep.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_interferences.set(true);
    kernel.data_holds_bounds.set(true);
    kernel
}

fn block(at: [f64; 2], size: [f64; 3]) -> Value {
    json!({"type": "box", "plane": "xy", "corner": at, "length": size[0], "width": size[1],
           "height": size[2], "operation": "new_body"})
}

fn add(doc: &mut Document<MockKernel>, definition: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": definition}));
    format!("{}.b0", added["uid"].as_str().unwrap())
}

const PLATE: &str = "F1.b0";
const PIN: &str = "F2.b0";

/// The pin `deep` mm into the plate's side from x 40, `y` mm along it.
fn pin(deep: f64, y: f64) -> Value {
    block([40.0 - deep, y], [10.0, 20.0, 10.0])
}

/// A 40 x 40 x 10 mm plate (F1) and a pin of 10 x 20 x 10 mm (F2) that goes
/// 2 mm into its side: 400 mm³.
fn press_fit() -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    assert_eq!(add(&mut doc, block([0.0, 0.0], [40.0, 40.0, 10.0])), PLATE);
    assert_eq!(add(&mut doc, pin(2.0, 10.0)), PIN);
    doc
}

fn move_pin(doc: &mut Document<MockKernel>, deep: f64, y: f64) {
    command(
        doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": pin(deep, y)}),
    );
}

fn accept(doc: &mut Document<MockKernel>, extra: Value) -> Value {
    let mut accept = json!({"cmd": "accept_overlap", "note": "H7/p6 press fit",
                            "pairs": [{"a": PLATE, "b": PIN}]});
    for (key, value) in extra.as_object().unwrap() {
        accept[key] = value.clone();
    }
    command(doc, accept)
}

/// The states of the accepted ones of an answer, in its order.
fn states(answer: &Value) -> Vec<&str> {
    answer["accepted"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|row| row["state"].as_str().unwrap())
        .collect()
}

fn pairs(answer: &Value) -> &Vec<Value> {
    answer["pairs"].as_array().unwrap()
}

/// The one pair of the answer, grown in `what`.
fn assert_grown(answer: &Value, what: Value) {
    assert_eq!(pairs(answer).len(), 1, "{answer}");
    assert_eq!(answer["pairs"][0]["grown"]["in"], what, "{answer}");
    assert!(answer.get("accepted").is_none(), "{answer}");
}

fn assert_clean(answer: &Value) {
    assert_eq!(pairs(answer).len(), 0, "{answer}");
    assert_eq!(states(answer), ["accepted"], "{answer}");
}

fn near(value: &Value, wanted: f64) {
    let value = value
        .as_f64()
        .unwrap_or_else(|| panic!("no number: {value}"));
    assert!((value - wanted).abs() < 2e-3, "{value} instead of {wanted}");
}

#[test]
fn an_accepted_overlap_is_listed_apart_with_its_note_and_its_size() {
    let mut doc = press_fit();
    let before = whole(&doc);
    assert_eq!(pairs(&before).len(), 1);
    let made = accept(&mut doc, json!({}));
    assert_eq!(made["accepted"][0]["id"], 1);
    assert_eq!(doc.undo_label(), Some("Accept Overlap"));
    let answer = whole(&doc);
    assert_clean(&answer);
    assert_eq!(answer["bodies"], 2);
    let row = &answer["accepted"][0];
    assert_eq!(row["names"], before["pairs"][0]["names"]);
    assert_eq!(row["volume"], before["pairs"][0]["volume"]);
    near(&row["depth"], 2.0);
    let accepted = &row["accepted"];
    assert_eq!(accepted["note"], "H7/p6 press fit");
    near(&accepted["volume"], 400.0);
    near(&accepted["depth"], 2.0);
    assert_eq!(accepted["volume_limit"], 10.0);
    assert_eq!(accepted["depth_limit"], 0.01);
    assert_eq!(accepted["every"], false);
    // The two bodies chosen, either way round, and a body alone.
    assert_clean(&check(&doc, json!({"bodies": [PIN, PLATE]})));
    let alone = check(&doc, json!({"bodies": [PIN]}));
    assert!(alone.get("accepted").is_none(), "{alone}");
    // In the text, never only that there is none.
    let text = doc
        .analysis(&json!({"query": "interference"}).to_string(), false)
        .unwrap();
    assert!(text.contains("Interferences: 0"), "{text}");
    assert!(text.contains("Accepted overlaps: 1"), "{text}");
    assert!(text.contains("H7/p6 press fit"), "{text}");
}

#[test]
fn a_design_that_accepts_none_is_answered_and_written_as_before() {
    let mut doc = press_fit();
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "interference"}}),
    );
    let written = doc.to_json();
    let answer = check(&doc, json!({"name": "Interference1"}));
    assert_eq!(answer, whole(&doc));
    let keys: Vec<&String> = answer.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 2, "{answer}");
    let pair = answer["pairs"][0].as_object().unwrap();
    assert!(!pair.contains_key("grown") && !pair.contains_key("state"));
    assert!(!written.contains("accepted_overlaps") && !written.contains("\"overlaps\""));
    // Accepted, the kept check knows it; no more, all is as it was.
    accept(&mut doc, json!({}));
    assert_clean(&check(&doc, json!({"name": "Interference1"})));
    command(
        &mut doc,
        json!({"cmd": "remove_accepted_overlap", "ids": [1]}),
    );
    assert_eq!(doc.undo_label(), Some("Stop Accepting Overlap"));
    assert_eq!(whole(&doc), answer);
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert!(saved.get("accepted_overlaps").is_none());
}

#[test]
fn an_overlap_grows_by_volume_past_its_limit() {
    let mut doc = press_fit();
    accept(&mut doc, json!({"depth_limit": 5}));
    // Smaller, and at the limit of 10 %.
    for deep in [1.0, 2.19, 2.2] {
        move_pin(&mut doc, deep, 10.0);
        assert_clean(&whole(&doc));
    }
    move_pin(&mut doc, 2.21, 10.0);
    let answer = whole(&doc);
    assert_grown(&answer, json!(["volume"]));
    let grown = &answer["pairs"][0]["grown"];
    near(&grown["depth"], 2.21);
    near(&grown["accepted"]["volume"], 400.0);
    assert_eq!(grown["accepted"]["id"], 1);
    // A limit of its own; what was accepted stays as measured.
    command(
        &mut doc,
        json!({"cmd": "edit_accepted_overlap", "id": 1, "volume_limit": 11}),
    );
    assert_eq!(doc.undo_label(), Some("Edit Accepted Overlap"));
    let answer = whole(&doc);
    assert_clean(&answer);
    near(&answer["accepted"][0]["accepted"]["volume"], 400.0);
    assert_eq!(answer["accepted"][0]["accepted"]["note"], "H7/p6 press fit");
}

#[test]
fn an_overlap_grows_by_depth_past_its_limit() {
    let mut doc = press_fit();
    accept(&mut doc, json!({"volume_limit": 1000}));
    for deep in [0.5, 2.005, 2.01] {
        move_pin(&mut doc, deep, 10.0);
        assert_clean(&whole(&doc));
    }
    move_pin(&mut doc, 2.02, 10.0);
    assert_grown(&whole(&doc), json!(["depth"]));
    // Both at once, and accepted anew: the overlap of now, the same number.
    command(
        &mut doc,
        json!({"cmd": "edit_accepted_overlap", "id": 1, "volume_limit": 10}),
    );
    move_pin(&mut doc, 3.0, 10.0);
    assert_grown(&whole(&doc), json!(["volume", "depth"]));
    let made = accept(&mut doc, json!({"note": "Shrink fit"}));
    assert_eq!(made["accepted"].as_array().unwrap().len(), 1);
    assert_eq!(made["accepted"][0]["id"], 1);
    near(&made["accepted"][0]["volume"], 600.0);
    let answer = whole(&doc);
    assert_clean(&answer);
    assert_eq!(answer["accepted"][0]["accepted"]["note"], "Shrink fit");
}

#[test]
fn an_overlap_at_another_place_has_grown() {
    let mut doc = press_fit();
    accept(&mut doc, json!({}));
    // Along the plate's side: its middle still where the accepted one is.
    move_pin(&mut doc, 2.0, 15.0);
    assert_clean(&whole(&doc));
    // 15 mm of the pin beside the plate's end: less, but elsewhere.
    move_pin(&mut doc, 2.0, 25.0);
    assert_grown(&whole(&doc), json!(["place"]));
    // However wide its limits are.
    command(
        &mut doc,
        json!({"cmd": "edit_accepted_overlap", "id": 1, "volume_limit": 100_000,
               "depth_limit": 100}),
    );
    assert_grown(&whole(&doc), json!(["place"]));
    move_pin(&mut doc, 8.0, 10.0);
    assert_clean(&whole(&doc));
}

#[test]
fn an_accepted_pair_that_no_longer_overlaps_says_so() {
    let mut doc = press_fit();
    accept(&mut doc, json!({}));
    move_pin(&mut doc, -5.0, 10.0);
    let answer = whole(&doc);
    assert_eq!(pairs(&answer).len(), 0);
    assert_eq!(states(&answer), ["gone"]);
    assert_eq!(
        states(&check(&doc, json!({"bodies": [PLATE, PIN]}))),
        ["gone"]
    );
    assert!(answer.get("warning").is_none(), "{answer}");
    let refusal = refused(
        &mut doc,
        json!({"cmd": "accept_overlap", "note": "x", "pairs": [{"a": PLATE, "b": PIN}]}),
    );
    assert!(refusal.contains("do not overlap"), "{refusal}");
    move_pin(&mut doc, 2.0, 10.0);
    assert_clean(&whole(&doc));
}

#[test]
fn a_body_keeps_its_overlap_renamed_and_split_and_breaks_it_deleted() {
    let mut doc = press_fit();
    accept(&mut doc, json!({}));
    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": PIN, "name": "Dowel"}),
    );
    let answer = whole(&doc);
    assert_clean(&answer);
    assert_eq!(answer["accepted"][0]["names"][1], "Dowel");
    // Accepted by its first name; deleted it has the name of then.
    let pin_name = doc.accepted_overlaps()[0].names[1].clone();
    // A feature on the plate, which splits it: the overlap is still of it.
    add(
        &mut doc,
        json!({"type": "split_body", "bodies": [PLATE], "tool": "yz", "offset": 20}),
    );
    assert!(!states(&whole(&doc)).contains(&"broken"));
    assert_eq!(doc.accepted_overlaps()[0].bodies[0].body.to_string(), PLATE);
    doc.undo();
    assert_clean(&whole(&doc));

    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F2"}));
    let answer = whole(&doc);
    assert_eq!(states(&answer), ["broken"]);
    assert_eq!(answer["accepted"][0]["names"][1], pin_name.as_str());
    // It can still be removed; an undo of the deletion mends it.
    command(
        &mut doc,
        json!({"cmd": "remove_accepted_overlap", "ids": [1]}),
    );
    assert!(whole(&doc).get("accepted").is_none());
    doc.undo();
    doc.undo();
    assert_clean(&whole(&doc));
}

/// Two components: Plate, a 40 x 200 x 10 mm plate, and Pin, the pin at its
/// side from y 10 to 30. Their occurrences.
fn placed_fit() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(kernel());
    let mut component = |name: &str, definition: Value| {
        command(
            &mut doc,
            json!({"cmd": "activate_component", "component": "C0"}),
        );
        let made = command(&mut doc, json!({"cmd": "create_component", "name": name}));
        add(&mut doc, definition);
        made["occurrence"].as_str().unwrap().to_owned()
    };
    let plate = component("Plate", block([0.0, 0.0], [40.0, 200.0, 10.0]));
    let pin = component("Pin", pin(2.0, 10.0));
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    (doc, plate, pin)
}

/// The pair of the first pair of a check, as the commands take it.
fn first_pair(doc: &Document<MockKernel>) -> Value {
    let answer = whole(doc);
    let pair = &answer["pairs"][0];
    let side =
        |key: &str, i: usize| json!({"body": pair[key], "occurrence": pair["occurrences"][i]});
    json!({"a": side("a", 0), "b": side("b", 1)})
}

fn place(doc: &mut Document<MockKernel>, occurrence: &str, at: [f64; 3]) {
    command(
        doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": occurrence,
               "transform": {"translation": at}}),
    );
}

fn copy(doc: &mut Document<MockKernel>, occurrence: &str, at: [f64; 3]) -> String {
    let made = command(
        doc,
        json!({"cmd": "copy_occurrence", "occurrence": occurrence, "transform": {"translation": at}}),
    );
    made["occurrence"].as_str().unwrap().to_owned()
}

#[test]
fn this_placement_is_the_two_bodies_where_they_are_placed() {
    let (mut doc, plate, pin) = placed_fit();
    let pair = first_pair(&doc);
    command(
        &mut doc,
        json!({"cmd": "accept_overlap", "note": "Dowel", "pairs": [pair]}),
    );
    assert_clean(&whole(&doc));
    // Both components moved together.
    place(&mut doc, &plate, [100.0, 7.0, 3.0]);
    place(&mut doc, &pin, [100.0, 7.0, 3.0]);
    assert_clean(&whole(&doc));
    // Another pin is not accepted, and has grown over nothing.
    copy(&mut doc, &pin, [100.0, 57.0, 3.0]);
    let answer = whole(&doc);
    assert_eq!(states(&answer), ["accepted"]);
    assert_eq!(pairs(&answer).len(), 1);
    assert!(answer["pairs"][0].get("grown").is_none(), "{answer}");
    // The pin at another place of the plate: told, though it is the same
    // place of the pin.
    place(&mut doc, &pin, [100.0, 107.0, 3.0]);
    let answer = whole(&doc);
    assert_eq!(pairs(&answer).len(), 2);
    let grown = pairs(&answer)
        .iter()
        .find(|pair| pair.get("grown").is_some());
    assert_eq!(grown.unwrap()["grown"]["in"], json!(["place"]));
    // Two placements of the pin: the bodies alone do not say which.
    let uids = json!({"a": pair["a"]["body"], "b": pair["b"]["body"]});
    let refusal = refused(
        &mut doc,
        json!({"cmd": "accept_overlap", "note": "x", "pairs": [uids]}),
    );
    assert!(refusal.contains("placed more than once"), "{refusal}");
}

#[test]
fn every_placement_of_both_covers_one_added_later() {
    let (mut doc, _, pin) = placed_fit();
    let pair = first_pair(&doc);
    // Accepted for the one placement first: replaced, not beside it.
    command(
        &mut doc,
        json!({"cmd": "accept_overlap", "note": "Dowel", "pairs": [pair]}),
    );
    command(
        &mut doc,
        json!({"cmd": "accept_overlap", "note": "Dowels", "pairs": [pair], "every": true}),
    );
    assert_eq!(doc.accepted_overlaps().len(), 1);
    assert!(doc.accepted_overlaps()[0].every);
    let second = copy(&mut doc, &pin, [0.0, 50.0, 0.0]);
    let answer = whole(&doc);
    assert_eq!(pairs(&answer).len(), 0, "{answer}");
    assert_eq!(states(&answer), ["accepted", "accepted"]);
    // Each with the same limit: the second deeper has grown alone.
    place(&mut doc, &second, [-1.0, 50.0, 0.0]);
    let answer = whole(&doc);
    assert_eq!(states(&answer), ["accepted"]);
    assert_eq!(pairs(&answer).len(), 1);
    assert_eq!(
        answer["pairs"][0]["grown"]["in"],
        json!(["volume", "depth"])
    );
    // Beside the plate it overlaps no longer.
    place(&mut doc, &second, [20.0, 50.0, 0.0]);
    let answer = whole(&doc);
    assert_eq!(pairs(&answer).len(), 0);
    assert_eq!(states(&answer), ["accepted", "gone"]);
    assert_eq!(answer["accepted"][1]["occurrences"][1], second.as_str());
    // Accepted by the bodies alone, every overlap there is.
    place(&mut doc, &second, [-1.0, 50.0, 0.0]);
    let uids = json!({"a": pair["a"]["body"], "b": pair["b"]["body"]});
    let made = command(
        &mut doc,
        json!({"cmd": "accept_overlap", "note": "Dowels", "pairs": [uids], "every": true}),
    );
    near(&made["accepted"][0]["volume"], 600.0);
    assert_eq!(states(&whole(&doc)), ["accepted", "accepted"]);
}

#[test]
fn a_transferred_and_a_copied_body_take_their_overlap_along() {
    let (mut doc, _, pin) = placed_fit();
    place(&mut doc, &pin, [-1.0, 5.0, 0.0]);
    let pair = first_pair(&doc);
    command(
        &mut doc,
        json!({"cmd": "accept_overlap", "note": "Dowel", "pairs": [pair]}),
    );
    // Into a component placed elsewhere: the body stays where it is.
    let holder = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Holder", "transform": {"translation": [0, 300, 9]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!({"cmd": "transfer_bodies", "bodies": [pair["b"]["body"]],
               "destination": {"component": holder["component"], "occurrence": holder["occurrence"]}}),
    );
    let answer = whole(&doc);
    assert_clean(&answer);
    assert_eq!(
        answer["accepted"][0]["occurrences"][1],
        holder["occurrence"]
    );
    // The marker before the transfer, and after it again.
    let end = doc.features().count();
    for (marker, occurrence) in [(end - 1, json!(pin)), (end, holder["occurrence"].clone())] {
        command(&mut doc, json!({"cmd": "set_marker", "position": marker}));
        let answer = whole(&doc);
        assert_clean(&answer);
        assert_eq!(answer["accepted"][0]["occurrences"][1], occurrence);
    }

    // Both bodies in one component, which is pasted as a new one.
    let mut doc = Document::new(kernel());
    let unit = command(&mut doc, json!({"cmd": "create_component", "name": "Unit"}));
    add(&mut doc, block([0.0, 0.0], [40.0, 40.0, 10.0]));
    add(&mut doc, self::pin(2.0, 10.0));
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let pair = first_pair(&doc);
    command(
        &mut doc,
        json!({"cmd": "accept_overlap", "note": "Dowel", "pairs": [pair]}),
    );
    command(
        &mut doc,
        json!({"cmd": "paste_new", "occurrence": unit["occurrence"],
               "transform": {"translation": [500, 0, 0]}}),
    );
    let answer = whole(&doc);
    assert_eq!(pairs(&answer).len(), 0, "{answer}");
    assert_eq!(states(&answer), ["accepted", "accepted"]);
    assert_eq!(answer["accepted"][1]["accepted"]["id"], 2);
}

#[test]
fn accepting_is_undone_saved_and_opened_again_and_compared() {
    let mut doc = press_fit();
    let without = Document::from_json(&doc.to_json(), kernel()).unwrap();
    accept(&mut doc, json!({"volume_limit": 25}));
    let answer = whole(&doc);
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, kernel()).unwrap();
    opened.recompute();
    assert_eq!(opened.accepted_overlaps(), doc.accepted_overlaps());
    assert_eq!(whole(&opened), answer);
    assert_eq!(opened.to_json(), text);

    let diff = diff_documents(&without, &doc);
    assert!(!diff.identical);
    assert_eq!(diff.accepted_overlaps.len(), 1);
    assert!(diff.to_plain_text().contains("Accepted overlaps:"));
    assert!(
        diff.summary.contains("accepted overlap"),
        "{}",
        diff.summary
    );
    command(
        &mut doc,
        json!({"cmd": "edit_accepted_overlap", "id": 1, "note": "H7/r6 press fit"}),
    );
    let diff = diff_documents(&opened, &doc);
    assert_eq!(diff.accepted_overlaps[0].fields[0].field, "note");
    let same = diff_documents(&without, &press_fit());
    assert!(same.to_json().get("accepted_overlaps").is_none());

    doc.undo();
    doc.undo();
    assert!(whole(&doc).get("accepted").is_none());
    doc.redo();
    assert_eq!(whole(&doc), answer);

    // A damaged file says what is wrong.
    let mut file: Value = serde_json::from_str(&text).unwrap();
    file["accepted_overlaps"][0]["extent"]["volume"] = json!(-1);
    let error = Document::from_json(&file.to_string(), kernel())
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("accepted_overlaps[0]"), "{error}");
}

#[test]
fn threads_that_differ_are_accepted_whole() {
    // The rod's pitch is not the hole's: all of it is an interference. (What
    // mating threads share is left out first: `cli.accepted_overlaps`.)
    let mut doc = joint("M10x1");
    let before = whole(&doc);
    let pair = json!({"a": "F1.b0", "b": "F3.b0"});
    let made = command(
        &mut doc,
        json!({"cmd": "accept_overlap", "note": "Cuts its own thread", "pairs": [pair]}),
    );
    let answer = whole(&doc);
    assert_clean(&answer);
    let row = &answer["accepted"][0];
    assert_eq!(row["kind"], "thread_mismatch", "{row}");
    assert_eq!(row["threads"], before["pairs"][0]["threads"]);
    assert_eq!(made["accepted"][0]["volume"], row["remaining_volume"]);
    // As much without the threads known.
    assert_clean(&check(&doc, json!({"threads": false})));
}

fn save(doc: &Document<MockKernel>, path: &Path) {
    doc.save_file(path, FileFormat::Auto).unwrap();
}

#[test]
fn a_linked_design_s_own_accepted_overlaps_hold_where_it_is_linked() {
    let dir = mitcad_model::testing::unique_temp_dir("accepted-overlaps-linked");
    let mut source = press_fit();
    accept(&mut source, json!({}));
    save(&source, &dir.join("unit.mitcad"));

    let mut doc = Document::new(kernel());
    let base = dir.to_string_lossy().into_owned();
    let made = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "unit.mitcad", "base": base, "link": true,
               "name": "Unit"}),
    );
    let answer = whole(&doc);
    assert_clean(&answer);
    let accepted = &answer["accepted"][0]["accepted"];
    assert_eq!(accepted["from"], "Unit");
    assert!(accepted.get("id").is_none(), "{answer}");
    assert_eq!(accepted["note"], "H7/p6 press fit");
    // At every placement of it, moved and saved too.
    let occurrence = made["occurrence"].as_str().unwrap().to_owned();
    copy(&mut doc, &occurrence, [300.0, 40.0, 0.0]);
    assert_eq!(states(&whole(&doc)), ["accepted", "accepted"]);
    let mut opened = Document::from_json(&doc.to_json(), kernel()).unwrap();
    opened.recompute();
    assert_eq!(states(&whole(&opened)), ["accepted", "accepted"]);
    // Not this design's to change; it has none of its own.
    assert!(doc.accepted_overlaps().is_empty());
    refused(
        &mut doc,
        json!({"cmd": "remove_accepted_overlap", "ids": [1]}),
    );

    // Accepted no more in its own design: told here once it is read again.
    command(
        &mut source,
        json!({"cmd": "remove_accepted_overlap", "ids": [1]}),
    );
    save(&source, &dir.join("unit.mitcad"));
    command(
        &mut doc,
        json!({"cmd": "update_link", "component": made["component"], "base": base}),
    );
    let answer = whole(&doc);
    assert_eq!(pairs(&answer).len(), 2, "{answer}");
    assert!(answer.get("accepted").is_none());
    mitcad_model::testing::remove_temp(&dir);
}

/// `source` saved and inserted into an empty design as a link, with `extra`
/// in the command: that design, checked, and opened again likewise.
fn assert_holds_linked(name: &str, source: &Document<MockKernel>, extra: Value) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    save(source, &dir.join("unit.mitcad"));
    let mut doc = Document::new(kernel());
    let mut insert = json!({"cmd": "insert_component", "path": "unit.mitcad",
                            "base": dir.to_string_lossy(), "link": true, "name": "Unit"});
    for (key, value) in extra.as_object().unwrap() {
        insert[key] = value.clone();
    }
    command(&mut doc, insert);
    let answer = whole(&doc);
    assert_clean(&answer);
    assert_eq!(answer["accepted"][0]["accepted"]["from"], "Unit");
    let mut opened = Document::from_json(&doc.to_json(), kernel()).unwrap();
    opened.recompute();
    assert_eq!(whole(&opened), answer);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_linked_overlap_is_where_the_bodies_came_in() {
    // Two components placed away from the root, chosen as parts: their
    // bodies come in as the link's own, where the design places them.
    let (mut source, plate, pin) = placed_fit();
    place(&mut source, &plate, [100.0, 7.0, 3.0]);
    place(&mut source, &pin, [99.0, 60.0, 3.0]);
    let pair = first_pair(&source);
    command(
        &mut source,
        json!({"cmd": "accept_overlap", "note": "Dowel", "pairs": [pair]}),
    );
    assert_clean(&whole(&source));
    assert_holds_linked(
        "accepted-overlaps-parts",
        &source,
        json!({"parts": {"occurrences": [plate, pin]}}),
    );
    // And with its components.
    assert_holds_linked("accepted-overlaps-tree", &source, json!({}));

    // A part with a value of its own, of a design that gives its bodies no
    // material or look.
    let mut source = press_fit();
    command(
        &mut source,
        json!({"cmd": "add_parameter", "name": "Spare", "value": "5 mm"}),
    );
    accept(&mut source, json!({}));
    assert_holds_linked(
        "accepted-overlaps-options",
        &source,
        json!({"parameters": {"Spare": "6 mm"}}),
    );
}

/// A pin transferred into a free part of a flexible occurrence is converted
/// by where that occurrence keeps the part, not by where its component
/// places it.
#[test]
fn a_transfer_into_a_flexible_occurrence_takes_its_overlap_along() {
    let (mut doc, _, pin) = placed_fit();
    place(&mut doc, &pin, [-1.0, 5.0, 0.0]);
    let pair = first_pair(&doc);
    command(
        &mut doc,
        json!({"cmd": "accept_overlap", "note": "Dowel", "pairs": [pair]}),
    );
    let holder = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Holder", "transform": {"translation": [0, 300, 9]}}),
    );
    let socket = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Socket", "transform": {"translation": [0, 0, 40]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": "Holder:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drag_occurrence", "occurrence": "Holder:1/Socket:1",
               "point": [0, 0, 40], "target": [0, 0, 90]}),
    );
    let path = format!(
        "{}/{}",
        holder["occurrence"].as_str().unwrap(),
        socket["occurrence"].as_str().unwrap()
    );
    command(
        &mut doc,
        json!({"cmd": "transfer_bodies", "bodies": [pair["b"]["body"]],
               "destination": {"component": socket["component"], "occurrence": path}}),
    );
    // 9 up in the root and 90 in the holder, not the component's 40.
    let body: BodyUid = pair["b"]["body"].as_str().unwrap().parse().unwrap();
    let base = doc.overlap_base(body).apply_point([0.0; 3]);
    for (found, wanted) in base.into_iter().zip([-1.0, -295.0, -99.0]) {
        assert!((found - wanted).abs() < 1e-6, "{base:?}");
    }
    let answer = whole(&doc);
    assert_clean(&answer);
    assert_eq!(answer["accepted"][0]["occurrences"][1], json!(path));
    assert_holds_linked("accepted-overlaps-flexible", &doc, json!({}));
}

#[test]
fn an_overlap_that_cannot_be_computed_is_not_accepted() {
    let mut doc = press_fit();
    doc.kernel().uncomputed_overlaps.borrow_mut().insert((0, 1));
    let refusal = refused(
        &mut doc,
        json!({"cmd": "accept_overlap", "note": "x", "pairs": [{"a": PLATE, "b": PIN}]}),
    );
    assert!(refusal.contains("could not be computed"), "{refusal}");
    doc.kernel().uncomputed_overlaps.borrow_mut().clear();
    accept(&mut doc, json!({}));
    // Accepted before: it stays among those without an answer.
    doc.kernel().uncomputed_overlaps.borrow_mut().insert((0, 1));
    let answer = whole(&doc);
    assert_eq!(answer["uncomputed"].as_array().unwrap().len(), 1);
    assert_eq!(states(&answer), ["uncomputed"]);
}

#[test]
fn what_cannot_be_accepted_or_edited_is_refused_in_words() {
    let mut doc = press_fit();
    let accept = |extra: Value| {
        let mut accept = json!({"cmd": "accept_overlap", "note": "x",
                                "pairs": [{"a": PLATE, "b": PIN}]});
        for (key, value) in extra.as_object().unwrap() {
            accept[key] = value.clone();
        }
        accept
    };
    let error = refused(&mut doc, accept(json!({"volume_limit": -1})));
    assert!(error.contains("percent"), "{error}");
    let error = refused(&mut doc, accept(json!({"depth_limit": -0.1})));
    assert!(error.contains("zero or more mm"), "{error}");
    refused(&mut doc, accept(json!({"pairs": []})));
    refused(&mut doc, json!({"cmd": "accept_overlap", "pairs": []}));
    refused(
        &mut doc,
        json!({"cmd": "edit_accepted_overlap", "id": 4, "note": "x"}),
    );
    refused(
        &mut doc,
        json!({"cmd": "remove_accepted_overlap", "ids": []}),
    );
    assert!(doc.accepted_overlaps().is_empty());
}
