// SPDX-License-Identifier: MIT
//! What is drawn in an open block after the newest curve or text of the
//! sketch from before the opening was deleted (mitcad#6922), through the
//! JSON api: it gets no number from before the opening, so Finish Block
//! takes it into the block and Cancel Block removes it.

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// The sketch F1, which must solve.
#[track_caller]
fn sketch(doc: &Document<MockKernel>) -> Value {
    assert_eq!(doc.status("F1".parse().unwrap()), Some(&FeatureStatus::Ok));
    query(doc, json!({"query": "sketch", "uid": "F1"}))
}

/// The ids of the points, curves and texts of `s`.
fn ids(s: &Value) -> Vec<String> {
    ["entities", "texts"]
        .iter()
        .filter_map(|list| s[*list].as_array())
        .flatten()
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect()
}

/// The number of an id (`c4`: 4).
fn number(id: &str) -> u64 {
    id[1..].parse().unwrap()
}

/// The highest number in use in `s`.
fn newest(s: &Value) -> u64 {
    ids(s).iter().map(|id| number(id)).max().unwrap()
}

/// The one block instance of `s`.
#[track_caller]
fn instance(s: &Value) -> &Value {
    let blocks = s["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 1, "{s}");
    &blocks[0]
}

/// The points and curves of the instance in `s`.
fn members(s: &Value) -> Vec<String> {
    instance(s)["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap().to_owned())
        .collect()
}

/// How many points and curves the block Rib has.
fn block_size(doc: &Document<MockKernel>) -> u64 {
    query(doc, json!({"query": "sketch_blocks"}))["blocks"][0]["entities"]
        .as_u64()
        .unwrap()
}

fn line(doc: &mut Document<MockKernel>, start: [f64; 2], end: [f64; 2]) -> String {
    command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
    )["made"][0]
        .as_str()
        .unwrap()
        .to_owned()
}

fn remove(doc: &mut Document<MockKernel>, item: &str) {
    command(
        doc,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [item]}),
    );
}

/// Sketch F1 with a line up from (0, -10) to (0, 10) made block Rib, and the
/// instance.
fn rib() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let upright = line(&mut doc, [0.0, -10.0], [0.0, 10.0]);
    let instance = command(
        &mut doc,
        json!({"cmd": "add_sketch_block", "sketch": "F1", "items": [upright], "name": "Rib"}),
    )["instance"]
        .clone();
    (doc, instance)
}

/// Opens the block in place and deletes `item`, the sketch's newest curve or
/// text; the number the opening started at.
#[track_caller]
fn open_and_remove_newest(doc: &mut Document<MockKernel>, instance_id: &Value, item: &str) -> u64 {
    command(
        doc,
        json!({"cmd": "edit_sketch_block", "block": "Rib", "sketch": "F1",
               "instance": instance_id}),
    );
    let opened = sketch(doc);
    let since = instance(&opened)["since"].as_u64().unwrap();
    assert_eq!(newest(&opened) + 1, since, "{opened}");
    remove(doc, item);
    // Only then are numbers from before the opening free.
    assert!(
        newest(&sketch(doc)) + 1 < since,
        "{item} was not the newest"
    );
    since
}

fn finish(doc: &mut Document<MockKernel>, cancel: bool) -> Value {
    command(doc, json!({"cmd": "finish_sketch_block", "cancel": cancel}));
    assert_eq!(
        query(doc, json!({"query": "sketch_blocks"}))["open"],
        Value::Null
    );
    sketch(doc)
}

#[test]
fn a_line_drawn_after_the_newest_one_was_deleted_is_the_blocks() {
    for cancel in [false, true] {
        let (mut doc, instance_id) = rib();
        let beside = line(&mut doc, [20.0, 0.0], [40.0, 0.0]);
        let size = block_size(&doc);
        let since = open_and_remove_newest(&mut doc, &instance_id, &beside);
        let before = ids(&sketch(&doc));

        let drawn = line(&mut doc, [5.0, -10.0], [5.0, 10.0]);
        let made: Vec<String> = ids(&sketch(&doc))
            .into_iter()
            .filter(|id| !before.contains(id))
            .collect();
        assert_eq!(made.len(), 3, "the line and its ends: {made:?}");
        assert!(made.contains(&drawn));
        assert!(
            made.iter().all(|id| number(id) >= since),
            "{made:?} are not all from {since} on"
        );

        let after = finish(&mut doc, cancel);
        let (there, held) = (ids(&after), members(&after));
        for id in &made {
            assert_eq!(there.contains(id), !cancel, "{id}, cancel {cancel}");
            assert_eq!(held.contains(id), !cancel, "{id}, cancel {cancel}");
        }
        assert_eq!(block_size(&doc), if cancel { size } else { size + 3 });
        assert!(!there.contains(&beside), "the deleted line is back");
    }
}

/// Texts share the numbers of the points and curves.
#[test]
fn a_text_made_after_the_newest_one_was_deleted_is_from_the_edit_of_the_block() {
    let (mut doc, instance_id) = rib();
    let text = |doc: &mut Document<MockKernel>, y: f64| -> String {
        command(
            doc,
            json!({"cmd": "sketch.add_text", "sketch": "F1", "text": "AB", "at": [0, y],
                   "height": 5}),
        );
        let s = sketch(doc);
        let texts = s["texts"].as_array().unwrap();
        assert_eq!(texts.len(), 1, "{s}");
        texts[0]["id"].as_str().unwrap().to_owned()
    };
    let older = text(&mut doc, 30.0);
    let since = open_and_remove_newest(&mut doc, &instance_id, &older);

    let made = text(&mut doc, 50.0);
    assert!(number(&made) >= since, "{made} is not from {since} on");
    // Finish Block knows it for one made in the block, which has no texts.
    let refused = doc
        .command(&json!({"cmd": "finish_sketch_block"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains("a text cannot go into a block"),
        "{refused}"
    );
}
