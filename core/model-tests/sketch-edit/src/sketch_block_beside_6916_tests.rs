// SPDX-License-Identifier: MIT
//! Finish Block, Cancel Block and the edits of the sketch beside the open
//! block (mitcad#6916), through the JSON api: the new end and the pieces of
//! a line trimmed or broken beside the block stay the sketch's, and a
//! pattern made while the block was open goes when it is cancelled.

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

#[track_caller]
fn entity<'a>(s: &'a Value, id: &Value) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == *id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

/// A list of ids, in order.
fn sorted(ids: &Value) -> Vec<String> {
    let mut ids: Vec<String> = ids
        .as_array()
        .unwrap_or_else(|| panic!("no list of ids: {ids}"))
        .iter()
        .map(|id| id.as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

/// The ids of the points and curves of `s`, in order.
fn ids(s: &Value) -> Vec<String> {
    let all: Vec<Value> = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].clone())
        .collect();
    sorted(&json!(all))
}

/// The ids of `after` that `before` has not.
fn new_ids(before: &Value, after: &Value) -> Vec<String> {
    let old = ids(before);
    ids(after)
        .into_iter()
        .filter(|id| !old.contains(id))
        .collect()
}

fn position(s: &Value, point: &Value) -> [f64; 2] {
    let at = &entity(s, point)["at"];
    [at[0].as_f64().unwrap(), at[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

/// The line `id` runs from `start` to `end`.
#[track_caller]
fn runs(s: &Value, id: &Value, start: [f64; 2], end: [f64; 2]) {
    let line = entity(s, id);
    let ends = [position(s, &line["start"]), position(s, &line["end"])];
    assert!(
        near(ends[0], start) && near(ends[1], end),
        "{id}: {ends:?} is not {start:?} to {end:?}"
    );
}

/// The one block instance of `s`.
fn instance(s: &Value) -> &Value {
    let blocks = s["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 1);
    &blocks[0]
}

/// The instance's points and where they are.
fn instance_points(s: &Value) -> Vec<(String, [f64; 2])> {
    sorted(&instance(s)["entities"])
        .into_iter()
        .filter(|id| id.starts_with('p'))
        .map(|id| {
            let at = position(s, &json!(id));
            (id, at)
        })
        .collect()
}

/// How many points and curves the block Rib has.
fn block_size(doc: &Document<MockKernel>) -> u64 {
    query(doc, json!({"query": "sketch_blocks"}))["blocks"][0]["entities"]
        .as_u64()
        .unwrap()
}

/// The names of the design's parameters.
fn parameters(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

fn line(doc: &mut Document<MockKernel>, start: Value, end: Value) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
    )["made"][0]
        .clone()
}

/// `line` patterned `count` times, `spacing` apart, along `direction`.
fn pattern(
    doc: &mut Document<MockKernel>,
    line: &Value,
    direction: [f64; 2],
    count: u32,
    spacing: f64,
) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": [line],
               "direction": direction, "count": [count, 1], "spacing": [spacing, 10]}),
    )["constraints"][0]
        .clone()
}

/// A design with the block Rib, a line up from (0, -10) to (0, 10), and its
/// instance; beside it the level line `across` from (-20, 0) to (20, 0)
/// and the upright `post` at x = 12, which `across` crosses as it crosses
/// the instance.
struct Case {
    doc: Document<MockKernel>,
    rib: Value,
    across: Value,
    post: Value,
}

impl Case {
    fn new() -> Self {
        let mut doc = Document::new(MockKernel::default());
        command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
        let upright = line(&mut doc, json!([0, -10]), json!([0, 10]));
        let rib = command(
            &mut doc,
            json!({"cmd": "add_sketch_block", "sketch": "F1", "items": [upright],
                   "name": "Rib", "base": [0, -10]}),
        )["instance"]
            .clone();
        let across = line(&mut doc, json!([-20, 0]), json!([20, 0]));
        let post = line(&mut doc, json!([12, -8]), json!([12, 8]));
        Self {
            doc,
            rib,
            across,
            post,
        }
    }

    fn open(&mut self) {
        command(
            &mut self.doc,
            json!({"cmd": "edit_sketch_block", "block": "Rib", "sketch": "F1",
                   "instance": self.rib}),
        );
    }

    /// Finish Block, or Cancel Block; the sketch after it.
    #[track_caller]
    fn close(&mut self, cancel: bool) -> Value {
        command(
            &mut self.doc,
            json!({"cmd": "finish_sketch_block", "cancel": cancel}),
        );
        assert_eq!(
            query(&self.doc, json!({"query": "sketch_blocks"}))["open"],
            Value::Null
        );
        let after = sketch(&self.doc);
        assert_eq!(instance(&after)["beside"], Value::Null);
        after
    }

    fn trim_across(&mut self, x: f64) {
        command(
            &mut self.doc,
            json!({"cmd": "sketch.trim", "sketch": "F1", "curve": self.across, "at": [x, 0]}),
        );
    }
}

#[test]
fn finish_block_leaves_the_new_end_of_a_line_trimmed_beside_the_block() {
    let mut case = Case::new();
    let size = block_size(&case.doc);
    case.open();
    case.trim_across(16.0);
    let trimmed = sketch(&case.doc);
    let end = entity(&trimmed, &case.across)["end"].clone();
    assert_eq!(instance(&trimmed)["beside"], json!([end]));

    let after = case.close(false);
    assert_eq!(block_size(&case.doc), size, "the block has a point more");
    runs(&after, &case.across, [-20.0, 0.0], [12.0, 0.0]);
    assert_eq!(ids(&after), ids(&trimmed));
    let points = instance_points(&after);
    assert!(points.iter().all(|(id, _)| json!(id) != end));

    // The end moves along the post it was cut at, and the instance stays.
    command(
        &mut case.doc,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end, "to": [12, 5]}),
    );
    let moved = sketch(&case.doc);
    assert!(near(position(&moved, &end), [12.0, 5.0]), "{moved}");
    for ((id, was), (_, now)) in points.iter().zip(instance_points(&moved)) {
        assert!(near(*was, now), "{id} went from {was:?} to {now:?}");
    }
}

#[test]
fn both_pieces_of_a_line_trimmed_in_its_middle_beside_the_block_stay_in_the_sketch() {
    for cancel in [true, false] {
        let mut case = Case::new();
        let size = block_size(&case.doc);
        case.open();
        let before = sketch(&case.doc);
        // Between the block's own line and the post.
        case.trim_across(6.0);
        let trimmed = sketch(&case.doc);
        let made = new_ids(&before, &trimmed);
        assert_eq!(made.len(), 3, "a piece and two ends: {made:?}");
        assert_eq!(sorted(&instance(&trimmed)["beside"]), made);
        let second = json!(made.iter().find(|id| id.starts_with('c')).unwrap());
        // What is drawn in the block is the block's.
        let drawn = line(&mut case.doc, json!([30, 5]), json!([40, 5]));
        let drawn_too = sketch(&case.doc);
        assert_eq!(sorted(&instance(&drawn_too)["beside"]), made);

        let after = case.close(cancel);
        runs(&after, &case.across, [-20.0, 0.0], [0.0, 0.0]);
        runs(&after, &second, [12.0, 0.0], [20.0, 0.0]);
        let in_block = sorted(&instance(&after)["entities"]);
        assert!(
            made.iter().all(|id| !in_block.contains(id)),
            "cancel {cancel}: {made:?} in {in_block:?}"
        );
        if cancel {
            assert_eq!(ids(&after), ids(&trimmed), "only the line drawn goes");
            assert_eq!(block_size(&case.doc), size);
        } else {
            assert_eq!(ids(&after), ids(&drawn_too));
            assert_eq!(block_size(&case.doc), size + 3);
            assert!(in_block.contains(&drawn.as_str().unwrap().to_owned()));
        }
    }
}

#[test]
fn the_pieces_of_a_line_broken_beside_the_block_stay_in_the_sketch() {
    for cancel in [true, false] {
        let mut case = Case::new();
        let size = block_size(&case.doc);
        case.open();
        let before = sketch(&case.doc);
        command(
            &mut case.doc,
            json!({"cmd": "sketch.break", "sketch": "F1", "curve": case.across, "at": [6, 0]}),
        );
        let broken = sketch(&case.doc);
        let made = new_ids(&before, &broken);
        assert_eq!(made.len(), 4, "two pieces and two ends: {made:?}");

        let after = case.close(cancel);
        assert_eq!(ids(&after), ids(&broken), "cancel {cancel}");
        assert_eq!(block_size(&case.doc), size);
        runs(&after, &case.across, [-20.0, 0.0], [0.0, 0.0]);
        let in_block = sorted(&instance(&after)["entities"]);
        assert!(made.iter().all(|id| !in_block.contains(id)));
    }
}

/// A line drawn in the block from the trimmed line's new end needs that
/// point: it goes into the block, and the sketch's line ends on it.
#[test]
fn a_new_end_that_the_blocks_geometry_uses_goes_into_the_block() {
    let mut case = Case::new();
    let size = block_size(&case.doc);
    case.open();
    case.trim_across(16.0);
    let end = entity(&sketch(&case.doc), &case.across)["end"].clone();
    line(&mut case.doc, end.clone(), json!([30, 8]));
    assert_eq!(instance(&sketch(&case.doc))["beside"], json!([]));

    let after = case.close(false);
    assert_eq!(block_size(&case.doc), size + 3);
    assert_eq!(entity(&after, &case.across)["end"], end);
    assert!(sorted(&instance(&after)["entities"]).contains(&end.as_str().unwrap().to_owned()));
}

#[test]
fn cancel_block_removes_a_pattern_made_while_the_block_was_open() {
    let mut case = Case::new();
    // An older pattern stays.
    pattern(&mut case.doc, &case.across, [0.0, 1.0], 2, 20.0);
    let before = sketch(&case.doc);
    let named = parameters(&case.doc);
    assert_eq!(before["patterns"].as_array().unwrap().len(), 1);
    case.open();
    pattern(&mut case.doc, &case.post, [1.0, 0.0], 3, 10.0);
    let open = sketch(&case.doc);
    assert_eq!(open["patterns"].as_array().unwrap().len(), 2);
    assert_eq!(new_ids(&before, &open).len(), 6, "two copies of the post");

    let after = case.close(true);
    assert_eq!(after["patterns"], before["patterns"]);
    assert_eq!(ids(&after), ids(&before));
    assert_eq!(parameters(&case.doc), named, "its spacings go with it");
    runs(&after, &case.post, [12.0, -8.0], [12.0, 8.0]);
}

/// The number of a pattern deleted while the block is open is not given to
/// the next one, which would then pass for the older.
#[test]
fn a_pattern_made_in_the_place_of_a_deleted_one_goes_too() {
    let mut case = Case::new();
    let older = pattern(&mut case.doc, &case.across, [0.0, 1.0], 2, 20.0);
    case.open();
    command(
        &mut case.doc,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [older]}),
    );
    let freed = sketch(&case.doc);
    pattern(&mut case.doc, &case.post, [1.0, 0.0], 3, 10.0);

    let after = case.close(true);
    assert_eq!(after["patterns"], json!([]));
    assert_eq!(ids(&after), ids(&freed));
}

#[test]
fn an_older_pattern_given_more_copies_beside_the_block_keeps_them() {
    for cancel in [true, false] {
        let mut case = Case::new();
        let older = pattern(&mut case.doc, &case.across, [0.0, 1.0], 2, 20.0);
        let size = block_size(&case.doc);
        case.open();
        let before = sketch(&case.doc);
        command(
            &mut case.doc,
            json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": older,
                   "count": [3, 1]}),
        );
        let more = sketch(&case.doc);
        let made = new_ids(&before, &more);
        assert_eq!(made.len(), 3, "one more copy: {made:?}");
        assert_eq!(sorted(&instance(&more)["beside"]), made);

        let after = case.close(cancel);
        assert_eq!(ids(&after), ids(&more), "cancel {cancel}");
        assert_eq!(block_size(&case.doc), size);
        assert_eq!(after["patterns"], more["patterns"]);
    }
}

/// A line held by a symmetry leaves a construction line as it was when it
/// is trimmed: that one is the sketch's too.
#[test]
fn the_full_side_of_a_mirrored_line_trimmed_beside_the_block_stays_in_the_sketch() {
    for cancel in [true, false] {
        let mut case = Case::new();
        let axis = line(&mut case.doc, json!([-20, -15]), json!([20, -15]));
        command(
            &mut case.doc,
            json!({"cmd": "sketch.mirror", "sketch": "F1", "entities": [case.across],
                   "axis": axis}),
        );
        let size = block_size(&case.doc);
        case.open();
        let before = sketch(&case.doc);
        case.trim_across(16.0);
        let trimmed = sketch(&case.doc);
        let made = new_ids(&before, &trimmed);
        assert!(made.iter().any(|id| id.starts_with('c')), "{made:?}");
        assert_eq!(sorted(&instance(&trimmed)["beside"]), made);

        let after = case.close(cancel);
        assert_eq!(ids(&after), ids(&trimmed), "cancel {cancel}");
        assert_eq!(block_size(&case.doc), size);
    }
}
