// SPDX-License-Identifier: MIT
//! Finish Block, Cancel Block and what a record of the sketch computes
//! (mitcad#6919), through the JSON api: no pattern or offset is left on
//! geometry that went into the block, whose instance can be moved; an offset
//! whose source uses a point outside the block keeps its distance in it
//! (mitcad#7073); an older one beside the block goes on; the arc of a fillet
//! and the line of a chamfer between two lines beside the block stay the
//! sketch's.

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use mitcad_model_commands::prelude::*;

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

/// A circle about `center`, 10 across, free to move (the centre of
/// `sketch.add_circle` is a fixed point, which would hold its instance).
fn circle(doc: &mut Document<MockKernel>, center: [f64; 2]) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": center,
               "radius": 5}),
    )["made"][0]
        .clone()
}

/// The lengths that dimensions of the block Rib hold.
fn block_lengths(doc: &Document<MockKernel>) -> Vec<f64> {
    doc.sketch_blocks()[0]
        .content
        .dimensions
        .iter()
        .filter(|d| d.kind.type_name() == "length")
        .map(|d| d.value.as_ref().unwrap().value)
        .collect()
}

/// `curve` offset by 3: the offset's id.
fn offset(doc: &mut Document<MockKernel>, curve: &Value) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [curve], "distance": 3}),
    )["constraints"][0]
        .clone()
}

/// Every point of `s` that is not the instance's, and where it is.
fn other_points(s: &Value) -> Vec<(String, [f64; 2])> {
    let own = sorted(&instance(s)["entities"]);
    ids(s)
        .into_iter()
        .filter(|id| id.starts_with('p') && !own.contains(id))
        .map(|id| {
            let at = position(s, &json!(id));
            (id, at)
        })
        .collect()
}

/// A design with the block Rib, a line up from (0, -10) to (0, 10), and its
/// instance; beside it the upright `post` at x = 12.
struct Case {
    doc: Document<MockKernel>,
    rib: Value,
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
        let post = line(&mut doc, json!([12, -8]), json!([12, 8]));
        Self { doc, rib, post }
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
        sketch(&self.doc)
    }

    /// The instance dragged by (7, 3) goes there whole, and nothing else of
    /// the sketch moves.
    #[track_caller]
    fn the_instance_moves_alone(&mut self) {
        let before = sketch(&self.doc);
        command(
            &mut self.doc,
            json!({"cmd": "sketch.drag", "sketch": "F1",
                   "entities": instance(&before)["entities"], "by": [7, 3]}),
        );
        let after = sketch(&self.doc);
        for ((id, was), (_, now)) in instance_points(&before).iter().zip(instance_points(&after)) {
            assert!(
                near([was[0] + 7.0, was[1] + 3.0], now),
                "{id} went from {was:?} to {now:?}"
            );
        }
        for ((id, was), (_, now)) in other_points(&before).iter().zip(other_points(&after)) {
            assert!(near(*was, now), "{id} went from {was:?} to {now:?}");
        }
    }
}

#[test]
fn finish_block_leaves_no_pattern_of_a_curve_drawn_in_the_block() {
    let mut case = Case::new();
    let size = block_size(&case.doc);
    let named = parameters(&case.doc);
    case.open();
    let drawn = line(&mut case.doc, json!([5, -5]), json!([5, 5]));
    pattern(&mut case.doc, &drawn, [0.0, 1.0], 3, 20.0);
    let open = sketch(&case.doc);
    assert_eq!(open["patterns"].as_array().unwrap().len(), 1);

    let after = case.close(false);
    assert_eq!(after["patterns"], json!([]));
    assert_eq!(ids(&after), ids(&open));
    assert_eq!(
        block_size(&case.doc),
        size + 9,
        "the line and its two copies"
    );
    assert_eq!(parameters(&case.doc), named, "its spacings go with it");
    case.the_instance_moves_alone();
}

#[test]
fn finish_block_leaves_no_pattern_that_copied_a_curve_beside_the_block_into_it() {
    let mut case = Case::new();
    let size = block_size(&case.doc);
    case.open();
    pattern(&mut case.doc, &case.post, [1.0, 0.0], 3, 10.0);
    let open = sketch(&case.doc);

    let after = case.close(false);
    assert_eq!(after["patterns"], json!([]));
    assert_eq!(ids(&after), ids(&open));
    assert_eq!(block_size(&case.doc), size + 6, "two copies of the post");
    assert!(!sorted(&instance(&after)["entities"]).contains(&case.post.as_str().unwrap().into()));
    // The copies go with the instance, and the post stays.
    case.the_instance_moves_alone();
    let moved = sketch(&case.doc);
    runs(&moved, &case.post, [12.0, -8.0], [12.0, 8.0]);
}

/// A line drawn in the block from the end of an older pattern's new copy
/// takes that end into the block: the pattern leaves out that copy, whose
/// line stays the sketch's, and goes on with the other.
#[test]
fn an_older_pattern_leaves_out_the_copy_that_shares_a_point_with_the_block() {
    let mut case = Case::new();
    let older = pattern(&mut case.doc, &case.post, [1.0, 0.0], 2, 20.0);
    let size = block_size(&case.doc);
    case.open();
    let before = sketch(&case.doc);
    command(
        &mut case.doc,
        json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": older, "count": [3, 1]}),
    );
    let more = sketch(&case.doc);
    let copy = new_ids(&before, &more)
        .into_iter()
        .find(|id| id.starts_with('c'))
        .map(Value::String)
        .unwrap();
    let end = entity(&more, &copy)["end"].clone();
    line(&mut case.doc, end.clone(), json!([60, 30]));

    let after = case.close(false);
    assert_eq!(block_size(&case.doc), size + 3);
    let record = &after["patterns"][0];
    assert_eq!(record["id"], older);
    assert_eq!(record["skipped"], json!([[2, 0]]));
    assert_eq!(record["copies"].as_array().unwrap().len(), 1);
    let in_block = sorted(&instance(&after)["entities"]);
    assert!(in_block.contains(&end.as_str().unwrap().into()));
    assert!(!in_block.contains(&copy.as_str().unwrap().into()));
    runs(&after, &copy, [52.0, -8.0], [52.0, 8.0]);
}

/// A pattern older than the opening that is freed meanwhile leaves the
/// copies it got since then to the sketch.
#[test]
fn the_copies_of_an_older_pattern_freed_beside_the_block_stay_in_the_sketch() {
    for cancel in [true, false] {
        let mut case = Case::new();
        let older = pattern(&mut case.doc, &case.post, [1.0, 0.0], 2, 20.0);
        let size = block_size(&case.doc);
        case.open();
        command(
            &mut case.doc,
            json!({"cmd": "sketch.edit_pattern", "sketch": "F1", "pattern": older,
                   "count": [3, 1]}),
        );
        command(
            &mut case.doc,
            json!({"cmd": "sketch.remove", "sketch": "F1", "items": [older]}),
        );
        let freed = sketch(&case.doc);
        assert_eq!(freed["patterns"], json!([]));

        let after = case.close(cancel);
        assert_eq!(ids(&after), ids(&freed), "cancel {cancel}");
        assert_eq!(block_size(&case.doc), size);
    }
}

#[test]
fn finish_block_leaves_no_offset_of_a_curve_beside_the_block() {
    // The offset of a line, and of a circle, which gets a centre of its own.
    for round in [false, true] {
        let mut case = Case::new();
        let source = if round {
            circle(&mut case.doc, [60.0, 0.0])
        } else {
            case.post.clone()
        };
        let size = block_size(&case.doc);
        case.open();
        offset(&mut case.doc, &source);
        assert_eq!(
            sketch(&case.doc)["offsets"].as_array().unwrap().len(),
            1,
            "round {round}"
        );

        let after = case.close(false);
        assert_eq!(after["offsets"], json!([]), "round {round}");
        let made = if round { 2 } else { 3 };
        assert_eq!(block_size(&case.doc), size + made, "round {round}");
        case.the_instance_moves_alone();
    }
}

/// An offset whose source is drawn in the block too keeps its distance
/// there, as a dimension of the block.
#[test]
fn an_offset_of_a_curve_drawn_in_the_block_keeps_its_distance_in_the_block() {
    let mut case = Case::new();
    case.open();
    let drawn = circle(&mut case.doc, [5.0, 30.0]);
    offset(&mut case.doc, &drawn);
    let open = sketch(&case.doc);

    let after = case.close(false);
    assert_eq!(after["offsets"], json!([]));
    assert_eq!(ids(&after), ids(&open));
    assert_eq!(block_lengths(&case.doc), [3.0]);
    case.the_instance_moves_alone();
}

/// So does one of a circle about the end of a line beside the block
/// (mitcad#7073): the block gets a centre of its own there, which the circle
/// and its offset share, and nothing is said of an offset untied.
#[test]
fn an_offset_of_a_circle_about_the_end_of_a_line_beside_the_block_keeps_its_distance() {
    let mut case = Case::new();
    let size = block_size(&case.doc);
    let end = entity(&sketch(&case.doc), &case.post)["end"].clone();
    case.open();
    let drawn = command(
        &mut case.doc,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": end,
               "radius": 5}),
    )["made"][0]
        .clone();
    assert_eq!(entity(&sketch(&case.doc), &drawn)["center"], end);
    offset(&mut case.doc, &drawn);
    let open = sketch(&case.doc);
    let outer = open["offsets"][0]["results"][0].clone();
    assert_eq!(entity(&open, &outer)["center"], end);

    let finished = command(&mut case.doc, json!({"cmd": "finish_sketch_block"}));
    assert!(
        !finished.to_string().contains("no longer linked"),
        "{finished}"
    );
    let after = sketch(&case.doc);
    assert_eq!(after["offsets"], json!([]));
    assert_eq!(after["dimensions"], json!([]));
    assert_eq!(block_lengths(&case.doc), [3.0]);
    // Two circles about one centre, the helper line and its two ends.
    assert_eq!(block_size(&case.doc), size + 6);
    let own = entity(&after, &drawn)["center"].clone();
    assert_ne!(own, end);
    assert_eq!(entity(&after, &outer)["center"], own);
    let in_block = sorted(&instance(&after)["entities"]);
    for id in [&drawn, &outer, &own] {
        assert!(in_block.contains(&id.as_str().unwrap().into()), "{id}");
    }
    assert!(near(position(&after, &own), [12.0, 8.0]));
    runs(&after, &case.post, [12.0, -8.0], [12.0, 8.0]);
}

/// An offset older than the opening is made again with a new helper line
/// when it goes to the other side: that line is the sketch's.
#[test]
fn an_older_offset_flipped_beside_the_block_goes_on() {
    for cancel in [true, false] {
        let mut case = Case::new();
        let source = circle(&mut case.doc, [60.0, 0.0]);
        let older = offset(&mut case.doc, &source);
        let size = block_size(&case.doc);
        case.open();
        let before = sketch(&case.doc);
        command(
            &mut case.doc,
            json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": older, "flip": true}),
        );
        let changed = sketch(&case.doc);
        let made = new_ids(&before, &changed);
        assert!(!made.is_empty(), "the helper line is made again");
        assert_eq!(sorted(&instance(&changed)["beside"]), made);

        let after = case.close(cancel);
        assert_eq!(ids(&after), ids(&changed), "cancel {cancel}");
        assert_eq!(after["offsets"], changed["offsets"]);
        assert_eq!(block_size(&case.doc), size);
    }
}

/// Two lines beside the block, that end at one point or stop short of the
/// corner, get a fillet's arc or a chamfer's line while it is open.
#[test]
fn a_fillet_or_chamfer_of_two_lines_beside_the_block_stays_in_the_sketch() {
    let commands = [
        json!({"cmd": "sketch.fillet", "sketch": "F1", "radius": 3}),
        json!({"cmd": "sketch.chamfer", "sketch": "F1", "distance": 3}),
    ];
    for (command_index, corner) in commands.iter().enumerate() {
        for (shared, cancel) in [(true, true), (true, false), (false, true), (false, false)] {
            let what = format!("command {command_index}, shared {shared}, cancel {cancel}");
            let mut case = Case::new();
            let level = if shared {
                line(&mut case.doc, json!([30, 0]), json!([50, 0]))
            } else {
                line(&mut case.doc, json!([30, 0]), json!([48, 0]))
            };
            let from = if shared {
                entity(&sketch(&case.doc), &level)["end"].clone()
            } else {
                json!([50, 2])
            };
            let upright = line(&mut case.doc, from, json!([50, 20]));
            let size = block_size(&case.doc);
            case.open();
            let before = sketch(&case.doc);
            let mut corner = corner.clone();
            corner["a"] = level.clone();
            corner["b"] = upright.clone();
            command(&mut case.doc, corner);
            let cornered = sketch(&case.doc);
            let made = new_ids(&before, &cornered);
            assert_eq!(
                made.iter().filter(|id| id.starts_with('c')).count(),
                1,
                "{what}: {made:?}"
            );
            assert_eq!(sorted(&instance(&cornered)["beside"]), made, "{what}");

            let after = case.close(cancel);
            assert_eq!(ids(&after), ids(&cornered), "{what}");
            assert_eq!(block_size(&case.doc), size, "{what}");
            let in_block = sorted(&instance(&after)["entities"]);
            assert!(made.iter().all(|id| !in_block.contains(id)), "{what}");
            runs(&after, &level, [30.0, 0.0], [47.0, 0.0]);
            runs(&after, &upright, [50.0, 3.0], [50.0, 20.0]);
            // Its dimensions hold it still.
            assert_eq!(
                after["dimensions"].as_array().unwrap().len(),
                cornered["dimensions"].as_array().unwrap().len(),
                "{what}"
            );
            if !cancel {
                case.the_instance_moves_alone();
            }
        }
    }
}
