// SPDX-License-Identifier: MIT
//! Create Block while another block is open in place (mitcad#6928), through
//! the JSON api: an instance made of the sketch's curves beside the open
//! block stays the sketch's, whole, when the open block is finished or
//! cancelled; one made of curves drawn in the block is the block's.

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

/// The names of the blocks that `s` has instances of.
fn instances(s: &Value) -> Vec<&str> {
    s["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["name"].as_str().unwrap())
        .collect()
}

/// The one instance of block `name` in `s`.
#[track_caller]
fn instance<'a>(s: &'a Value, name: &str) -> &'a Value {
    let all = s["blocks"].as_array().unwrap();
    let mut of_block = all.iter().filter(|b| b["name"] == name);
    let found = of_block
        .next()
        .unwrap_or_else(|| panic!("no instance of {name} in {s}"));
    assert!(of_block.next().is_none(), "two instances of {name}");
    found
}

/// The points and curves of the instance of block `name` in `s`, with its
/// base point, direction line and tip.
#[track_caller]
fn held(s: &Value, name: &str) -> Vec<String> {
    sorted(&instance(s, name)["entities"])
}

/// How many points and curves block `name` has, and instances of others.
fn block_size(doc: &Document<MockKernel>, name: &str) -> (usize, usize) {
    let block = doc
        .sketch_blocks()
        .iter()
        .find(|b| b.name == name)
        .unwrap_or_else(|| panic!("no block {name}"));
    (block.content.entities.len(), block.instances.len())
}

fn line(doc: &mut Document<MockKernel>, start: Value, end: Value) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
    )["made"][0]
        .clone()
}

/// A design with the block Rib, a line up from (0, -10) to (0, 10), and its
/// instance; beside it the upright `post` at x = 12 and the level `beam`
/// from its upper end to (30, 8).
struct Case {
    doc: Document<MockKernel>,
    rib: Value,
    post: Value,
    beam: Value,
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
        let corner = entity(&sketch(&doc), &post)["end"].clone();
        let beam = line(&mut doc, corner, json!([30, 8]));
        Self {
            doc,
            rib,
            post,
            beam,
        }
    }

    /// Edit Block of Rib in place; the sketch then.
    fn open(&mut self) -> Value {
        command(
            &mut self.doc,
            json!({"cmd": "edit_sketch_block", "block": "Rib", "sketch": "F1",
                   "instance": self.rib}),
        );
        sketch(&self.doc)
    }

    /// Create Block Frame of `items`, its base point at (12, -8); the
    /// sketch then.
    fn create(&mut self, items: &[&Value]) -> Value {
        command(
            &mut self.doc,
            json!({"cmd": "add_sketch_block", "sketch": "F1", "items": items,
                   "name": "Frame", "base": [12, -8]}),
        );
        sketch(&self.doc)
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
}

/// The base point, the direction line and its tip of the instance of Frame.
fn frame_helpers(s: &Value) -> Vec<String> {
    let frame = instance(s, "Frame");
    let tip = entity(s, &frame["direction"])["end"].clone();
    sorted(&json!([frame["base"], frame["direction"], tip]))
}

#[test]
fn a_block_made_of_older_lines_beside_the_open_block_stays_the_sketchs() {
    for cancel in [false, true] {
        let mut case = Case::new();
        let size = block_size(&case.doc, "Rib");
        let before = case.open();
        let (post, beam) = (case.post.clone(), case.beam.clone());
        let made = case.create(&[&post, &beam]);
        let helpers = frame_helpers(&made);
        assert_eq!(new_ids(&before, &made), helpers);
        assert_eq!(sorted(&instance(&made, "Rib")["beside"]), helpers);
        let whole = held(&made, "Frame");
        assert_eq!(whole.len(), 8, "two lines, three points and the helpers");

        let after = case.close(cancel);
        assert_eq!(ids(&after), ids(&made), "cancel {cancel}");
        assert_eq!(instances(&after).len(), 2, "cancel {cancel}");
        assert_eq!(held(&after, "Frame"), whole, "cancel {cancel}");
        assert_eq!(frame_helpers(&after), helpers, "cancel {cancel}");
        let in_rib = held(&after, "Rib");
        assert!(whole.iter().all(|id| !in_rib.contains(id)));
        assert_eq!(block_size(&case.doc, "Rib"), size, "cancel {cancel}");
        assert_eq!(block_size(&case.doc, "Frame"), (5, 0), "cancel {cancel}");
    }
}

/// The new end of a line trimmed meanwhile is as new as what is drawn in the
/// block: it stays in the instance too.
#[test]
fn a_block_made_of_a_line_trimmed_beside_the_open_block_stays_the_sketchs() {
    for cancel in [false, true] {
        let mut case = Case::new();
        let across = line(&mut case.doc, json!([-20, 0]), json!([20, 0]));
        let size = block_size(&case.doc, "Rib");
        case.open();
        command(
            &mut case.doc,
            json!({"cmd": "sketch.trim", "sketch": "F1", "curve": across, "at": [16, 0]}),
        );
        let made = case.create(&[&across]);
        let whole = held(&made, "Frame");
        assert_eq!(whole.len(), 6, "a line, its ends and the helpers");

        let after = case.close(cancel);
        assert_eq!(ids(&after), ids(&made), "cancel {cancel}");
        assert_eq!(held(&after, "Frame"), whole, "cancel {cancel}");
        assert_eq!(block_size(&case.doc, "Rib"), size, "cancel {cancel}");
    }
}

/// A line drawn in the block that is made a block with one of the sketch's
/// is the sketch's then: the instance is whole.
#[test]
fn a_block_made_of_a_drawn_line_with_an_older_one_stays_the_sketchs() {
    for cancel in [false, true] {
        let mut case = Case::new();
        let size = block_size(&case.doc, "Rib");
        let before = case.open();
        let drawn = line(&mut case.doc, json!([5, -4]), json!([7, 6]));
        let post = case.post.clone();
        let made = case.create(&[&post, &drawn]);
        assert_eq!(
            sorted(&instance(&made, "Rib")["beside"]),
            new_ids(&before, &made)
        );
        let whole = held(&made, "Frame");

        let after = case.close(cancel);
        assert_eq!(ids(&after), ids(&made), "cancel {cancel}");
        assert_eq!(held(&after, "Frame"), whole, "cancel {cancel}");
        assert_eq!(block_size(&case.doc, "Rib"), size, "cancel {cancel}");
    }
}

#[test]
fn a_block_made_of_a_line_drawn_in_the_open_block_is_that_blocks() {
    for cancel in [false, true] {
        let mut case = Case::new();
        let (size, _) = block_size(&case.doc, "Rib");
        let before = case.open();
        let drawn = line(&mut case.doc, json!([5, -4]), json!([7, 6]));
        let made = case.create(&[&drawn]);
        assert_eq!(instance(&made, "Rib")["beside"], json!([]));

        let after = case.close(cancel);
        assert_eq!(instances(&after), ["Rib"], "cancel {cancel}");
        if cancel {
            assert_eq!(ids(&after), ids(&before));
            assert_eq!(block_size(&case.doc, "Rib"), (size, 0));
        } else {
            assert_eq!(ids(&after), ids(&made));
            // The line with its ends, and the instance's three helpers.
            assert_eq!(block_size(&case.doc, "Rib"), (size + 6, 1));
        }
    }
}

/// A line drawn in the block from a point of the sketch's instance: the
/// block gets a point of its own there, held to the instance's.
#[test]
fn a_line_drawn_in_the_block_from_the_sketchs_instance_leaves_it_whole() {
    for (from_base, cancel) in [(false, false), (true, false), (true, true)] {
        let case_name = format!("from its base point {from_base}, cancel {cancel}");
        let mut case = Case::new();
        let (size, _) = block_size(&case.doc, "Rib");
        case.open();
        let (post, beam) = (case.post.clone(), case.beam.clone());
        let made = case.create(&[&post, &beam]);
        let whole = held(&made, "Frame");
        let point = if from_base {
            instance(&made, "Frame")["base"].clone()
        } else {
            entity(&made, &beam)["end"].clone()
        };
        let drawn = line(&mut case.doc, point.clone(), json!([50, 25]));
        assert_eq!(
            sorted(&instance(&sketch(&case.doc), "Rib")["beside"]),
            frame_helpers(&made),
            "{case_name}"
        );

        let after = case.close(cancel);
        assert_eq!(held(&after, "Frame"), whole, "{case_name}");
        if cancel {
            assert_eq!(ids(&after), ids(&made));
            assert_eq!(block_size(&case.doc, "Rib"), (size, 0));
            continue;
        }
        assert_eq!(block_size(&case.doc, "Rib"), (size + 3, 0), "{case_name}");
        let in_rib = held(&after, "Rib");
        assert!(in_rib.contains(&drawn.as_str().unwrap().to_owned()));
        assert!(whole.iter().all(|id| !in_rib.contains(id)), "{case_name}");
        let start = entity(&after, &drawn)["start"].clone();
        assert_ne!(start, point, "{case_name}");
        assert!(in_rib.contains(&start.as_str().unwrap().to_owned()));
        assert!(near(position(&after, &start), position(&after, &point)));

        // They stay together when the sketch's instance is moved.
        command(
            &mut case.doc,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entities": whole, "by": [7, 3]}),
        );
        let moved = sketch(&case.doc);
        assert!(!near(position(&moved, &point), position(&after, &point)));
        assert!(
            near(position(&moved, &start), position(&moved, &point)),
            "{case_name}"
        );
    }
}
