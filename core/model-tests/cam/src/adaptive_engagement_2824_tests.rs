// SPDX-License-Identifier: MIT
//! Adaptive Clearing's maximum engagement and the stepover it has not
//! (mitcad#2824, GitHub mitcad/Mitcad#880) on the mock kernel: a 40 x 30
//! block 10 high (F2.b0) with a 30 x 20 pocket profile on a second sketch
//! (F3), a router with a 6 mm and a 2 mm flat end mill, one setup.
//!
//! - The kind's `max_engagement` goes to generation: left out it is the
//!   engine's 45 degrees (the toolpath of an explicit 45), 60 gives
//!   another toolpath; it is kept through an edit and a save and reopen.
//! - A value out of its range is refused in words.
//! - A stepover an older design saved with Adaptive Clearing or Rest
//!   Machining is kept and not used; a Pocket's still spaces its loops.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

const OUT_OF_RANGE: &str = "The maximum engagement must be more than 0 and less than 180 degrees.";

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

/// The block with its pocket profile, the router and a setup whose stock
/// is 1 mm above the block.
fn pocketed() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [5, 5], "width": 30, "height": 20},
            {"cmd": "cam_machine_put", "machine": {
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
                "tools": {"tools": [
                    {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 18, "length": 25,
                     "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
                    {"number": 2, "name": "2 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 2,
                     "flute_length": 6, "length": 12,
                     "cutting": {"spindle_rpm": 20000, "feed": 600, "plunge_feed": 150}}
                ]}
            }},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 1}}},
        ]),
    );
    doc
}

/// An operation on the pocket profile, 3 mm below the stock's top in one
/// level, with the fields given.
fn operation(name: &str, kind: Value, tool: u32, extra: Value) -> Value {
    let mut op = json!({"name": name, "kind": kind, "tool": tool,
                        "inputs": [{"kind": "region", "sketch": "F3", "region": R}],
                        "depths": {"bottom": -3, "step_down": 4}});
    if let (Some(op), Some(extra)) = (op.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            op.insert(key.clone(), value.clone());
        }
    }
    op
}

fn add(doc: &mut Document<MockKernel>, op: Value) -> u64 {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": op}),
    )["operation"]
        .as_u64()
        .unwrap()
}

fn operations(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .clone()
}

fn by_name(ops: &[Value], name: &str) -> Value {
    ops.iter()
        .find(|o| o["name"] == json!(name))
        .unwrap_or_else(|| panic!("no operation {name}"))
        .clone()
}

/// Each operation's state after Generate, every one up to date.
fn generate(doc: &mut Document<MockKernel>) {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    for op in generated["setups"][0]["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
}

/// The moves of the named operation's toolpath, computed now.
fn moves(doc: &Document<MockKernel>, name: &str) -> Value {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let op = by_name(paths["operations"].as_array().unwrap(), name);
    assert!(op.get("error").is_none(), "{op}");
    let moves = op["toolpath"]["moves"].clone();
    assert!(!moves.as_array().unwrap().is_empty(), "{name} cuts");
    moves
}

#[test]
fn adaptive_clearing_takes_its_maximum_engagement() {
    let mut doc = pocketed();
    let adaptive = |engagement: Option<Value>| match engagement {
        Some(v) => json!({"type": "adaptive", "max_engagement": v}),
        None => json!({"type": "adaptive"}),
    };
    let default = add(&mut doc, operation("Default", adaptive(None), 1, json!({})));
    add(
        &mut doc,
        operation("Forty-five", adaptive(Some(json!(45))), 1, json!({})),
    );
    add(
        &mut doc,
        operation("Sixty", adaptive(Some(json!("60 deg"))), 1, json!({})),
    );
    // Kept as given; none when left out.
    let ops = operations(&doc);
    assert_eq!(
        by_name(&ops, "Default")["kind"],
        json!({"type": "adaptive"})
    );
    assert_eq!(
        by_name(&ops, "Sixty")["kind"],
        json!({"type": "adaptive", "max_engagement": "60 deg"})
    );
    generate(&mut doc);
    // Left out: the engine's 45 degrees; 60 cuts deeper steps.
    assert_eq!(moves(&doc, "Default"), moves(&doc, "Forty-five"));
    assert_ne!(moves(&doc, "Default"), moves(&doc, "Sixty"));

    // Edited to 60: out of date, then the toolpath of 60.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": default,
               "changes": {"kind": adaptive(Some(json!(60)))}}),
    );
    let edited = by_name(&operations(&doc), "Default");
    assert_ne!(edited["state"], json!("up_to_date"), "{edited}");
    assert_eq!(edited["kind"]["max_engagement"], json!(60.0));
    generate(&mut doc);
    assert_eq!(moves(&doc, "Default"), moves(&doc, "Sixty"));

    // Saved and opened again: kept, up to date, and generated the same.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kinds: Vec<Value> = file["cam"]["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["kind"].clone())
        .collect();
    assert_eq!(
        kinds,
        vec![
            json!({"type": "adaptive", "max_engagement": 60.0}),
            json!({"type": "adaptive", "max_engagement": 45.0}),
            json!({"type": "adaptive", "max_engagement": "60 deg"}),
        ]
    );
    let before = moves(&doc, "Sixty");
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.to_json(), saved);
    for op in operations(&reopened) {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    assert_eq!(moves(&reopened, "Default"), before);
    assert_eq!(moves(&reopened, "Sixty"), before);
}

#[test]
fn a_maximum_engagement_out_of_its_range_is_refused() {
    let mut doc = pocketed();
    let id = add(
        &mut doc,
        operation("Adaptive", json!({"type": "adaptive"}), 1, json!({})),
    );
    let saved = doc.to_json();
    for engagement in [
        json!(0),
        json!(-10),
        json!(180),
        json!(270),
        json!("200 deg"),
    ] {
        let kind = json!({"type": "adaptive", "max_engagement": engagement});
        let message = refused(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1,
                   "operation": operation("Refused", kind.clone(), 1, json!({}))}),
        );
        assert_eq!(message, OUT_OF_RANGE, "{engagement}");
        let message = refused(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": {"kind": kind}}),
        );
        assert_eq!(message, OUT_OF_RANGE, "{engagement}");
    }
    // Nothing changed.
    assert_eq!(doc.to_json(), saved);
    // Just inside the range is taken.
    for engagement in [1, 179] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": id,
                   "changes": {"kind": {"type": "adaptive", "max_engagement": engagement}}}),
        );
    }
}

#[test]
fn a_saved_stepover_is_not_used_by_adaptive_clearing_or_rest_machining() {
    let mut doc = pocketed();
    let adaptive = json!({"type": "adaptive"});
    let rest = json!({"type": "rest", "from_tool": 1});
    // As the report has them: Adaptive Clearing with Stepover empty, 1 mm
    // and 8 mm; Rest Machining with it empty and 0.5 mm. Pockets with it
    // empty and 1 mm.
    add(
        &mut doc,
        operation("Pocket", json!({"type": "pocket"}), 1, json!({})),
    );
    add(
        &mut doc,
        operation(
            "Pocket 1 mm",
            json!({"type": "pocket"}),
            1,
            json!({"stepover": 1}),
        ),
    );
    add(
        &mut doc,
        operation("Adaptive", adaptive.clone(), 1, json!({})),
    );
    let one = add(
        &mut doc,
        operation("Adaptive 1 mm", adaptive.clone(), 1, json!({"stepover": 1})),
    );
    add(
        &mut doc,
        operation("Adaptive 8 mm", adaptive, 1, json!({"stepover": 8})),
    );
    add(&mut doc, operation("Rest", rest.clone(), 2, json!({})));
    add(
        &mut doc,
        operation("Rest 0.5 mm", rest, 2, json!({"stepover": 0.5})),
    );
    generate(&mut doc);
    let check = |doc: &Document<MockKernel>| {
        assert_eq!(moves(doc, "Adaptive 1 mm"), moves(doc, "Adaptive"));
        assert_eq!(moves(doc, "Adaptive 8 mm"), moves(doc, "Adaptive"));
        assert_eq!(moves(doc, "Rest 0.5 mm"), moves(doc, "Rest"));
        // A pocket's stepover spaces its offset loops.
        assert_ne!(moves(doc, "Pocket 1 mm"), moves(doc, "Pocket"));
    };
    check(&doc);

    // An older design with them opens up to date, keeps them and
    // generates the same.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let ops = file["cam"]["setups"][0]["operations"].as_array().unwrap();
    assert_eq!(by_name(ops, "Adaptive 8 mm")["stepover"], json!(8.0));
    assert_eq!(by_name(ops, "Rest 0.5 mm")["stepover"], json!(0.5));
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    for op in operations(&reopened) {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    check(&reopened);
    generate(&mut reopened);
    check(&reopened);

    // The panel's edit clears it (`stepover` null): the same toolpath.
    let before = moves(&reopened, "Adaptive 1 mm");
    command(
        &mut reopened,
        json!({"cmd": "cam_operation_edit", "operation": one, "changes": {"stepover": null}}),
    );
    assert!(
        by_name(&operations(&reopened), "Adaptive 1 mm")
            .get("stepover")
            .is_none()
    );
    generate(&mut reopened);
    assert_eq!(moves(&reopened, "Adaptive 1 mm"), before);
}
