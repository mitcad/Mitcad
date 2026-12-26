// SPDX-License-Identifier: MIT
//! Adaptive Clearing's Rest Machining on the mock
//! kernel: the 60 x 40 block with a 36 x 24 pocket (F3) and a slot 8 mm
//! wide out of its side (F4), an Adaptive Clearing with a 10 mm tool and
//! one after it with a 5 mm tool that clears only what was left. Off, it is
//! written and cuts as before; it follows the operations before it or a
//! chosen one, goes out of date with them, clears its whole area with a
//! note where none comes before it, says so where nothing is left, and
//! never comes down in a rapid into stock.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

/// The block 60 x 40 x 10 with a pocket 36 x 24 (F3) and a slot 25 x 8
/// (F4), a router with 10 mm (1) and 5 mm (2) flat end mills, one setup.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [5, 8], "width": 36, "height": 24},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [30, 16], "width": 25, "height": 8},
        ]),
    );
    let tool = |number: u32, diameter: f64| {
        json!({"number": number, "name": format!("{diameter} mm flat end mill"), "shape": {"kind": "flat"},
               "diameter": diameter, "flute_length": 20, "length": 40,
               "cutting": {"spindle_rpm": 18000, "feed": 1000, "plunge_feed": 250}})
    };
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "router",
            "machine": {
                "name": "Bench router",
                "controller": "grbl",
                "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                            "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000,
                "rapid_feed": 6000,
                "tool_changer": {"kind": "manual"}
            },
            "tools": {"tools": [tool(1, 10.0), tool(2, 5.0)]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    );
    doc
}

/// An Adaptive Clearing of the sketches' areas at 80 degrees, 4 mm deep.
fn adaptive(tool: u32, sketches: &[&str], rest: Option<Value>) -> Value {
    let inputs: Vec<Value> = sketches
        .iter()
        .map(|s| json!({"kind": "region", "sketch": s, "region": R}))
        .collect();
    let mut kind = json!({"type": "adaptive", "max_engagement": 80, "transition_type": "smooth"});
    if let Some(rest) = rest {
        kind["rest"] = rest;
    }
    json!({"kind": kind, "tool": tool, "inputs": inputs, "depths": {"bottom": -4, "step_down": 4}})
}

fn previous() -> Option<Value> {
    Some(json!({"kind": "previous_operations"}))
}

fn add(doc: &mut Document<MockKernel>, operation: Value) -> u64 {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    )["operation"]
        .as_u64()
        .unwrap()
}

fn edit(doc: &mut Document<MockKernel>, operation: u64, changes: Value) {
    command(
        doc,
        json!({"cmd": "cam_operation_edit", "operation": operation, "changes": changes}),
    );
}

fn generate(doc: &mut Document<MockKernel>) -> Vec<Value> {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}))["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .clone()
}

fn of(ops: &[Value], id: u64) -> &Value {
    ops.iter()
        .find(|o| o["id"].as_u64() == Some(id))
        .unwrap_or_else(|| panic!("operation {id} in {ops:?}"))
}

fn cut_length(ops: &[Value], id: u64) -> f64 {
    let op = of(ops, id);
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    op["cut_length"].as_f64().unwrap()
}

fn state(doc: &Document<MockKernel>, id: u64) -> String {
    let ops = query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"].clone();
    of(ops.as_array().unwrap(), id)["state"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The material gone after all operations; none of it in a rapid.
fn removed(doc: &Document<MockKernel>) -> f64 {
    let cut = query(doc, json!({"query": "cam_simulate", "setup": 1}));
    assert_eq!(cut["rapid_cuts"], json!([]), "{}", cut["rapid_cuts"]);
    query(
        doc,
        json!({"query": "cam_simulate", "setup": 1, "result": "remaining"}),
    )["removed"]
        .as_f64()
        .unwrap()
}

#[test]
fn a_smaller_tool_with_rest_machining_clears_only_what_was_left() {
    let mut doc = block();
    let first = add(&mut doc, adaptive(1, &["F3"], None));
    // The slot, which the 10 mm tool cannot enter, and the pocket again.
    let second = add(&mut doc, adaptive(2, &["F3", "F4"], None));
    let whole = cut_length(&generate(&mut doc), second);
    let all = removed(&doc);

    edit(
        &mut doc,
        second,
        json!({"kind": adaptive(2, &[], previous())["kind"]}),
    );
    let ops = generate(&mut doc);
    let rest = cut_length(&ops, second);
    assert!(rest > 5.0 && rest < 0.7 * whole, "{rest} of {whole}");
    // The same material is gone in the end.
    let now = removed(&doc);
    assert!((now - all).abs() < 0.01 * all, "{now} != {all}");

    // The same with the first operation chosen.
    edit(
        &mut doc,
        second,
        json!({"kind": adaptive(2, &[], Some(json!({"kind": "operation", "operation": first})))["kind"]}),
    );
    assert!((cut_length(&generate(&mut doc), second) - rest).abs() < 1e-6);

    // It goes out of date with what it follows, which cut less now: its
    // level was not reached, so the whole area again, down by its entry.
    edit(&mut doc, first, json!({"depths": {"bottom": -2}}));
    assert_eq!(state(&doc, second), "out_of_date");
    let more = cut_length(&generate(&mut doc), second);
    assert!(more > rest, "{more} after {rest}");
    let again = removed(&doc);
    assert!((again - all).abs() < 0.01 * all, "{again} != {all}");
}

#[test]
fn rest_machining_first_in_the_setup_clears_the_whole_area_and_says_so() {
    let mut doc = block();
    let plain = add(&mut doc, adaptive(2, &["F3"], None));
    let whole = cut_length(&generate(&mut doc), plain);
    edit(
        &mut doc,
        plain,
        json!({"kind": adaptive(2, &[], previous())["kind"]}),
    );
    let ops = generate(&mut doc);
    assert!((cut_length(&ops, plain) - whole).abs() < 1e-6);
    let notes = of(&ops, plain)["notes"].to_string();
    assert!(
        notes.contains("no operation comes before this one"),
        "{notes}"
    );
    // After itself nothing is left: no moves, said in words, no failure.
    let again = add(&mut doc, adaptive(2, &["F3"], previous()));
    let ops = generate(&mut doc);
    assert!(cut_length(&ops, again) < 1e-9);
    let notes = of(&ops, again)["notes"].to_string();
    assert!(notes.contains("left nothing here"), "{notes}");
}

#[test]
fn rest_machining_is_written_only_when_ticked_and_kept_through_a_save() {
    let mut doc = block();
    let first = add(&mut doc, adaptive(1, &["F3"], None));
    let source = json!({"kind": "operation", "operation": first});
    let second = add(&mut doc, adaptive(2, &["F3"], Some(source.clone())));
    generate(&mut doc);
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let ops = file["cam"]["setups"][0]["operations"].clone();
    assert!(
        of(ops.as_array().unwrap(), first)["kind"]
            .get("rest")
            .is_none()
    );
    assert_eq!(of(ops.as_array().unwrap(), second)["kind"]["rest"], source);
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);
    reopened.recompute();
    assert_eq!(state(&reopened, second), "up_to_date");
    // A bigger tool is Rest Machining's own source.
    let refused = doc
        .command(
            &json!({"cmd": "cam_operation_add", "setup": 1,
                    "operation": adaptive(2, &["F3"], Some(json!({"kind": "bigger_tool"})))})
            .to_string(),
        )
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("follows the previous operations or a chosen one"),
        "{refused}"
    );
    // The chosen operation deleted: asked for in words.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": first}),
    );
    let ops = generate(&mut doc);
    assert_eq!(of(&ops, second)["state"], json!("failed"));
    assert_eq!(
        of(&ops, second)["error"],
        json!("The operation the rest machining follows was deleted: choose another.")
    );
}

/// An area with no room for the helix asked for is left, with a note, and
/// the others of the operation are cleared; alone it is refused as before.
/// Without a Minimum Ramp Diameter a fifth of the tool's is taken.
#[test]
fn an_area_too_small_for_the_helix_is_left_with_a_note() {
    let mut doc = block();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [48, 30], "width": 5.2, "height": 5.2},
        ]),
    );
    let with = |sketches: &[&str], min: Option<&str>| {
        let mut op = adaptive(2, sketches, None);
        op["entry"] = json!({"kind": "helix", "angle": "3 deg", "diameter": "4 mm"});
        if let Some(min) = min {
            op["kind"]["min_ramp_diameter"] = json!(min);
        }
        op
    };
    let wide = add(&mut doc, with(&["F3"], Some("4 mm")));
    let both = add(&mut doc, with(&["F3", "F4"], Some("4 mm")));
    let small = add(&mut doc, with(&["F4"], Some("4 mm")));
    let hole = add(&mut doc, with(&["F5"], None));
    let ops = generate(&mut doc);
    let why = "The helix into this area cannot be made: the Minimum Ramp Diameter is 4 mm";
    let notes = of(&ops, both)["notes"].to_string();
    assert!(
        notes.contains(&format!("Left uncut: 1 area. {why}")),
        "{notes}"
    );
    assert!((cut_length(&ops, both) - cut_length(&ops, wide)).abs() < 1e-6);
    let notes = of(&ops, wide)["notes"].to_string();
    assert!(!notes.contains("Left uncut"), "{notes}");
    let failed = of(&ops, small);
    assert!(
        failed["state"] != json!("up_to_date") && failed.to_string().contains(why),
        "{failed}"
    );
    let failed = of(&ops, hole);
    assert!(
        failed["state"] != json!("up_to_date")
            && failed
                .to_string()
                .contains("cannot be made: the Minimum Ramp Diameter is 1 mm"),
        "{failed}"
    );
    // As the panel shows it: a fifth of the tool, no more than the helix.
    let least = |helix: &str, min: Option<&str>| {
        let mut op = with(&["F5"], min);
        op["entry"]["diameter"] = json!(helix);
        query(
            &doc,
            json!({"query": "cam_operation_auto", "setup": 1, "changes": op}),
        )["values"]["min_ramp_diameter"]
            .clone()
    };
    assert_eq!(
        least("4 mm", None),
        json!({"value": 1.0, "source": "tool", "of": "diameter", "share": 0.2})
    );
    assert_eq!(least("0.5 mm", None)["value"], json!(0.5));
    assert_eq!(least("4 mm", Some("2 mm"))["value"], json!(2.0));
}

/// Rest Machining after a patterned operation, itself outside the pattern:
/// what every copy cut is known, not the first's alone, and it goes out of
/// date with the pattern.
#[test]
fn rest_machining_after_a_pattern_knows_what_every_copy_cut() {
    let mut doc = block();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F5", "corner": [4, 8], "width": 20, "height": 24},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F6", "corner": [32, 8], "width": 20, "height": 24},
        ]),
    );
    let big = add(&mut doc, adaptive(1, &["F5"], None));
    let small = add(&mut doc, adaptive(2, &["F5", "F6"], previous()));
    let first_alone = cut_length(&generate(&mut doc), small);
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
            {"name": "Pockets", "operations": [big],
             "kind": {"type": "linear", "count": 2, "spacing": 28}}]}}),
    );
    assert_ne!(state(&doc, small), "up_to_date");
    let both = cut_length(&generate(&mut doc), small);
    assert!(both < 0.6 * first_alone, "{first_alone} -> {both}");
    assert_eq!(state(&doc, small), "up_to_date");
}
