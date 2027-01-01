// SPDX-License-Identifier: MIT
//! Texture through the model (GitHub #2036), on the mock kernel: the whole
//! stock when nothing is picked, the same moves and program after saving
//! and reopening, another pattern for another Seed; what makes it out of
//! date; the walls beside it; the copies of a pattern; picked curves; and
//! what it refuses.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;

use crate::chamfer_2d_tests::gouging;
use crate::v_carve_5836_tests::{
    add, command, cuts, design, last_feature, last_toolpath, query, refusal,
};

/// A texture with the 6 mm 90-degree V-bit.
fn texture(kind: Value, more: Value) -> Value {
    let mut op = json!({"kind": {"type": "texture"}, "tool": 2});
    for (k, v) in kind.as_object().unwrap() {
        op["kind"][k] = v.clone();
    }
    for (k, v) in more.as_object().unwrap() {
        op[k] = v.clone();
    }
    op
}

fn edit(doc: &mut Document<MockKernel>, operation: u32, changes: Value) {
    command(
        doc,
        json!({"cmd": "cam_operation_edit", "operation": operation, "changes": changes}),
    );
}

fn set(doc: &mut Document<MockKernel>, changes: Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": changes}),
    );
}

fn generate(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}));
}

/// The state of the setup's last operation.
fn state(doc: &Document<MockKernel>) -> String {
    let all = query(doc, json!({"query": "cam_operations", "setup": 1}));
    let last = all["operations"].as_array().unwrap().last().unwrap();
    last["state"].as_str().unwrap().to_owned()
}

/// A block of the design; its body.
fn block(doc: &mut Document<MockKernel>, corner: [f64; 2], size: [f64; 3]) -> String {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": corner,
               "length": size[0], "width": size[1], "height": size[2], "operation": "new_body"}}),
    );
    format!("{}.b0", last_feature(doc))
}

fn program(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn a_seed_gives_the_same_program_again_and_another_seed_another() {
    let mut doc = design();
    // Nothing picked and nothing given: the stock, as in the reporter's example.
    let id = add(&mut doc, texture(json!({}), json!({})));
    generate(&mut doc);
    assert_eq!(state(&doc), "up_to_date");
    let made = cuts(&doc).unwrap();
    let low = made.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
    assert!((-1.5..-1.2).contains(&low), "{low}");
    let far = made.iter().map(|p| p[0]).fold(0.0, f64::max);
    assert!((90.0..=100.0).contains(&far), "{far}");
    let first = program(&doc);
    // What it cuts out of the part's top is meant.
    assert_eq!(gouging(&doc), Vec::<u64>::new());

    let saved = doc.to_json();
    let mut again = Document::from_json(&saved, MockKernel::default()).unwrap();
    again.recompute();
    assert_eq!(state(&again), "up_to_date");
    assert_eq!(program(&again), first);
    let all = query(&again, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(all["operations"][0]["kind"]["seed"], json!(1));
    assert_eq!(all["operations"][0]["name"], json!("Texture 1"));

    edit(
        &mut doc,
        id,
        json!({"kind": {"type": "texture", "seed": 2}}),
    );
    assert_eq!(state(&doc), "out_of_date");
    generate(&mut doc);
    assert_ne!(program(&doc), first);
    edit(
        &mut doc,
        id,
        json!({"kind": {"type": "texture", "seed": 1}}),
    );
    generate(&mut doc);
    assert_eq!(program(&doc), first);
}

/// A fixture beside the part, the holder over the tool and, with Skip
/// Strokes in Air, the operations before it: each makes it out of date and
/// changes what it cuts.
#[test]
fn what_stands_round_it_and_what_was_cut_before_it_count() {
    let mut doc = design();
    let jaw = block(&mut doc, [0.0, 60.0], [100.0, 20.0, 16.0]);
    set(&mut doc, json!({"bodies": ["F2.b0"]}));
    let id = add(&mut doc, texture(json!({}), json!({})));
    generate(&mut doc);
    let beside =
        |doc: &Document<MockKernel>| cuts(doc).unwrap().iter().map(|p| p[1]).fold(0.0, f64::max);
    assert!(beside(&doc) > 57.5, "{}", beside(&doc));
    // 6 mm higher than the part: the bit is 3 mm wide there on each side.
    set(&mut doc, json!({"fixtures": [jaw]}));
    assert_eq!(state(&doc), "out_of_date");
    generate(&mut doc);
    assert!(beside(&doc) <= 57.0 + 1e-6, "{}", beside(&doc));
    let ways = last_toolpath(&doc)["toolpath"]["moves"].clone();
    for m in ways.as_array().unwrap() {
        let (y, z) = (m["to"][1].as_f64().unwrap(), m["to"][2].as_f64().unwrap());
        assert!(z > 6.0 || y <= 57.0 + 1e-6, "{m}");
    }
    set(&mut doc, json!({"fixtures": []}));

    // A facing before it, deeper than any stroke.
    let mut machine = query(&doc, json!({"query": "cam_machines"}))["machines"][0].clone();
    machine["tools"]["tools"].as_array_mut().unwrap().insert(
        0,
        json!({"number": 1, "name": "10 mm end mill", "shape": {"kind": "flat"},
               "diameter": 10, "flute_length": 20, "length": 40,
               "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}}),
    );
    let mut put = serde_json::Map::new();
    for key in ["id", "machine", "tools"] {
        put.insert(key.to_owned(), machine[key].clone());
    }
    command(&mut doc, json!({"cmd": "cam_machine_put", "machine": put}));
    let first = json!({"cmd": "cam_operation_add", "setup": 1, "index": 0, "operation": {
        "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -2}}});
    let facing = command(&mut doc, first)["operation"].clone();
    generate(&mut doc);
    let whole = cuts(&doc).unwrap().len();
    edit(
        &mut doc,
        id,
        json!({"kind": {"type": "texture", "skip_air": true}}),
    );
    assert_eq!(state(&doc), "out_of_date");
    let why = cuts(&doc).unwrap_err();
    assert!(why.contains("already cleared"), "{why}");
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": facing, "changes": {"suppressed": true}}),
    );
    generate(&mut doc);
    assert_eq!(state(&doc), "up_to_date");
    assert_eq!(cuts(&doc).unwrap().len(), whole);
}

/// Every copy of a pattern cuts into the part on purpose, where it is.
#[test]
fn a_patterns_copies_are_meant_where_they_are() {
    let mut doc = design();
    let id = add(&mut doc, texture(json!({}), json!({"stepover": 6})));
    set(
        &mut doc,
        json!({"patterns": [{"name": "Plates", "operations": [id],
               "kind": {"type": "linear", "count": 2, "spacing": 110}}]}),
    );
    assert_eq!(gouging(&doc), Vec::<u64>::new());
}

/// A picked line is one stroke in and out along itself, from the top or, with
/// Follow Surface, from the part, which is as high here.
#[test]
fn a_picked_line_is_entered_and_left_along_itself() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 10}}}),
    );
    let plane = last_feature(&doc);
    command(&mut doc, json!({"cmd": "sketch.create", "plane": plane}));
    let sketch = last_feature(&doc);
    let line = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": [20, 30], "end": [80, 30]}),
    )["made"][0]
        .clone();
    let picks = json!({"inputs": [{"kind": "curves", "sketch": sketch, "curves": [line]}]});
    let mut kind = json!({"picked_curves": true, "min_depth": 1, "max_depth": 1,
                          "min_length": 20, "max_length": 20});
    for follow in [false, true] {
        kind["follow_surface"] = json!(follow);
        add(&mut doc, texture(kind.clone(), picks.clone()));
        let made = cuts(&doc).unwrap();
        for (x, z) in [(20.0, 0.0), (30.0, -1.0), (70.0, -1.0), (80.0, 0.0)] {
            let near =
                |p: &&[f64; 3]| (p[0] - x).abs() < 1e-6 && p[1] == 30.0 && (p[2] - z).abs() < 1e-6;
            assert!(made.iter().any(|p| near(&p)), "{follow} {x} {z}: {made:?}");
        }
        assert_eq!(gouging(&doc), Vec::<u64>::new(), "{follow}");
    }
    // Stock over the part: with Follow Surface the strokes go through it.
    let through = |doc: &mut Document<MockKernel>| {
        let made = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
        let last = made["setups"][0]["operations"].as_array().unwrap().last();
        last.unwrap()["notes"].to_string().contains("goes down to")
    };
    assert!(!through(&mut doc));
    set(
        &mut doc,
        json!({"stock": {"kind": "around_bodies", "top": 2}}),
    );
    assert!(through(&mut doc));
    set(
        &mut doc,
        json!({"stock": {"kind": "around_bodies", "top": 0}}),
    );
    // As rows the line bounds nothing.
    add(&mut doc, texture(json!({}), picks));
    let why = cuts(&doc).unwrap_err();
    assert!(why.contains("Picked Curves"), "{why}");
}

#[test]
fn what_a_texture_does_not_take_is_refused() {
    let mut doc = design();
    for (kind, more, said) in [
        (json!({"min_depth": 2}), json!({}), "Min Cut Depth"),
        (
            json!({"min_length": 2}),
            json!({}),
            "half the Min Cut Length",
        ),
        (json!({}), json!({"depths": {"bottom": -1}}), "no Bottom"),
        (
            json!({}),
            json!({"inputs": [{"kind": "point", "at": {"point": [10, 10, 10]}}]}),
            "a point is neither",
        ),
    ] {
        let why = refusal(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": texture(kind, more)}),
        );
        assert!(why.contains(said), "{why}");
    }
    // One pass no deeper than the Step Down.
    add(
        &mut doc,
        texture(json!({}), json!({"depths": {"step_down": 1}})),
    );
    let why = cuts(&doc).unwrap_err();
    assert!(why.contains("Step Down of 1 mm"), "{why}");
}
