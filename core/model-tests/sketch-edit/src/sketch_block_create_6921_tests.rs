// SPDX-License-Identifier: MIT
//! Create Block of curves that a pattern or an offset of the sketch made
//! (mitcad#6921), through the JSON api: no record is left that computes
//! geometry of the block, whose instance can be moved, and an offset that
//! goes in with its source keeps its distance there.

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use mitcad_model_commands::prelude::*;

type At = [f64; 2];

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

fn position(s: &Value, point: &Value) -> At {
    let at = &entity(s, point)["at"];
    [at[0].as_f64().unwrap(), at[1].as_f64().unwrap()]
}

fn near(a: At, b: At) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

/// The line `id` runs from `start` to `end`.
#[track_caller]
fn runs(s: &Value, id: &Value, start: At, end: At) {
    let line = entity(s, id);
    let ends = [position(s, &line["start"]), position(s, &line["end"])];
    assert!(
        near(ends[0], start) && near(ends[1], end),
        "{id}: {ends:?} is not {start:?} to {end:?}"
    );
}

/// The points and curves of the one block instance of `s`.
#[track_caller]
fn in_block(s: &Value) -> Vec<Value> {
    let blocks = s["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 1);
    blocks[0]["entities"].as_array().unwrap().clone()
}

/// The points of `s` that are, or are not, the instance's, and where.
fn points(s: &Value, of_instance: bool) -> Vec<(Value, At)> {
    let own = in_block(s);
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].clone())
        .filter(|id| id.as_str().unwrap().starts_with('p') && own.contains(id) == of_instance)
        .map(|id| {
            let at = position(s, &id);
            (id, at)
        })
        .collect()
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

fn new_design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    doc
}

fn line(doc: &mut Document<MockKernel>, start: Value, end: Value) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
    )["made"][0]
        .clone()
}

/// A circle about `center`, 10 across. Its centre is free, as in a circle
/// drawn in the application; `sketch.add_circle` makes a fixed one, which
/// would hold the instance where it is.
fn circle(doc: &mut Document<MockKernel>, center: At) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": center,
               "radius": 5}),
    )["made"][0]
        .clone()
}

/// The upright line at x = 12 with its copies at x = 22 and x = 32: the
/// line and the copies.
fn upright_with_copies(doc: &mut Document<MockKernel>) -> (Value, [Value; 2]) {
    let post = line(doc, json!([12, -8]), json!([12, 8]));
    command(
        doc,
        json!({"cmd": "sketch.rectangular_pattern", "sketch": "F1", "entities": [post],
               "direction": [1, 0], "count": [3, 1], "spacing": [10, 10]}),
    );
    let s = sketch(doc);
    let at = |x: f64| {
        s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| {
                e["id"].as_str().unwrap().starts_with('c')
                    && !e["start"].is_null()
                    && (position(&s, &e["start"])[0] - x).abs() < 1e-6
            })
            .unwrap_or_else(|| panic!("no copy at {x} in {s}"))["id"]
            .clone()
    };
    let copies = [at(22.0), at(32.0)];
    (post, copies)
}

/// `curve` offset by 3: its offset's curve.
fn offset(doc: &mut Document<MockKernel>, curve: &Value) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [curve], "distance": 3}),
    )["made"][0]
        .clone()
}

/// Create Block of `items`: the command's answer.
fn create(doc: &mut Document<MockKernel>, items: &[&Value]) -> Value {
    command(
        doc,
        json!({"cmd": "add_sketch_block", "sketch": "F1", "items": items, "name": "Rib",
               "base": [0, 0]}),
    )
}

/// Drags the instance by (7, 3), which must take all of it there; the
/// sketch after it.
#[track_caller]
fn move_instance(doc: &mut Document<MockKernel>) -> Value {
    let before = sketch(doc);
    command(
        doc,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entities": in_block(&before),
               "by": [7, 3]}),
    );
    let after = sketch(doc);
    for ((id, was), (_, now)) in points(&before, true).iter().zip(points(&after, true)) {
        assert!(
            near([was[0] + 7.0, was[1] + 3.0], now),
            "{id} went from {was:?} to {now:?}"
        );
    }
    after
}

/// [`move_instance`], and nothing else of the sketch moves.
#[track_caller]
fn the_instance_moves_alone(doc: &mut Document<MockKernel>) {
    let before = points(&sketch(doc), false);
    let after = points(&move_instance(doc), false);
    assert_eq!(before.len(), after.len());
    for ((id, was), (_, now)) in before.iter().zip(after) {
        assert!(near(*was, now), "{id} went from {was:?} to {now:?}");
    }
}

/// The dimensions of the block: their types and values.
fn block_dimensions(doc: &Document<MockKernel>) -> Vec<(String, f64)> {
    doc.sketch_blocks()[0]
        .content
        .dimensions
        .iter()
        .filter_map(|d| Some((d.kind.type_name().to_owned(), d.value.as_ref()?.value)))
        .collect()
}

#[test]
fn a_block_of_a_patterns_copies_without_the_original_takes_the_pattern() {
    let mut doc = new_design();
    let named = parameters(&doc);
    let (post, copies) = upright_with_copies(&mut doc);
    let made = create(&mut doc, &[&copies[0], &copies[1]]);
    assert_eq!(made["notes"].as_array().unwrap().len(), 1, "{made}");

    let after = sketch(&doc);
    assert_eq!(after["patterns"], json!([]));
    assert_eq!(parameters(&doc), named, "its spacings go with it");
    assert!(!in_block(&after).contains(&post));
    runs(&after, &copies[0], [22.0, -8.0], [22.0, 8.0]);
    runs(&after, &copies[1], [32.0, -8.0], [32.0, 8.0]);
    the_instance_moves_alone(&mut doc);
}

#[test]
fn a_block_of_one_copy_leaves_the_pattern_its_other_copy() {
    let mut doc = new_design();
    let (_, copies) = upright_with_copies(&mut doc);
    create(&mut doc, &[&copies[0]]);

    let after = sketch(&doc);
    let pattern = &after["patterns"][0];
    assert_eq!(pattern["skipped"], json!([[1, 0]]));
    assert_eq!(pattern["copies"].as_array().unwrap().len(), 1);
    the_instance_moves_alone(&mut doc);
    runs(&sketch(&doc), &copies[1], [32.0, -8.0], [32.0, 8.0]);
}

#[test]
fn a_block_of_the_original_keeps_the_pattern_whose_copies_follow_it() {
    let mut doc = new_design();
    let (post, copies) = upright_with_copies(&mut doc);
    create(&mut doc, &[&post]);
    let after = sketch(&doc);
    assert_eq!(
        after["patterns"][0]["copies"].as_array().unwrap().len(),
        2,
        "the copies are not the block's"
    );
    let moved = move_instance(&mut doc);
    runs(&moved, &post, [19.0, -5.0], [19.0, 11.0]);
    runs(&moved, &copies[0], [29.0, -5.0], [29.0, 11.0]);
    runs(&moved, &copies[1], [39.0, -5.0], [39.0, 11.0]);
}

/// Only the two curves are selected, as clicks select them: a circle's
/// offset brings the helper line that holds its distance.
#[test]
fn a_block_of_a_curve_with_its_offset_keeps_the_distance_in_the_block() {
    for round in [false, true] {
        let mut doc = new_design();
        let source = if round {
            circle(&mut doc, [60.0, 0.0])
        } else {
            line(&mut doc, json!([12, -8]), json!([12, 8]))
        };
        let outer = offset(&mut doc, &source);
        create(&mut doc, &[&source, &outer]);

        let after = sketch(&doc);
        assert_eq!(after["offsets"], json!([]), "round {round}");
        assert_eq!(after["dimensions"], json!([]), "round {round}");
        let kind = if round { "length" } else { "line_distance" };
        let distances: Vec<f64> = block_dimensions(&doc)
            .into_iter()
            .filter(|(k, _)| k == kind)
            .map(|(_, value)| value)
            .collect();
        assert_eq!(distances, [3.0], "round {round}");
        the_instance_moves_alone(&mut doc);
    }
}

/// The offset circle, selected with the centre it shares with its source:
/// the block gets a centre of its own, and the source stays where it is.
#[test]
fn a_block_of_an_offset_without_its_source_is_untied_from_it() {
    let mut doc = new_design();
    let source = circle(&mut doc, [60.0, 0.0]);
    let outer = offset(&mut doc, &source);
    let center = entity(&sketch(&doc), &source)["center"].clone();
    let made = create(&mut doc, &[&center, &outer]);
    assert_eq!(made["notes"].as_array().unwrap().len(), 1, "{made}");

    let after = sketch(&doc);
    assert_eq!(after["offsets"], json!([]));
    assert_eq!(entity(&after, &source)["center"], center);
    assert!(!in_block(&after).contains(&center));
    let own = entity(&after, &outer)["center"].clone();
    assert!(in_block(&after).contains(&own));
    assert!(near(position(&after, &own), [60.0, 0.0]));
    the_instance_moves_alone(&mut doc);
}

/// A line drawn from the end of an offset's line takes that end into the
/// block: the offset no longer computes it.
#[test]
fn a_block_of_a_line_from_an_offsets_end_frees_the_offset() {
    let mut doc = new_design();
    let source = line(&mut doc, json!([12, -8]), json!([12, 8]));
    let beside = offset(&mut doc, &source);
    let end = entity(&sketch(&doc), &beside)["end"].clone();
    let drawn = line(&mut doc, end.clone(), json!([40, 30]));
    create(&mut doc, &[&drawn]);

    let after = sketch(&doc);
    assert_eq!(after["offsets"], json!([]));
    assert!(in_block(&after).contains(&end));
    assert!(!in_block(&after).contains(&beside));
    let moved = move_instance(&mut doc);
    runs(&moved, &source, [12.0, -8.0], [12.0, 8.0]);
}
