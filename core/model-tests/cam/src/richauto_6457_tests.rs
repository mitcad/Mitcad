// SPDX-License-Identifier: MIT
//! RichAuto's DSP hand controllers as a milling post (mitcad#6457) on the
//! mock kernel: the controller is offered for mills and not for lathes, a
//! machine keeps it through a saved design, a setup chooses it over its
//! machine's, a setup and one of its operations are posted, inches and a
//! second tool by hand are refused, Save as My Post writes the same
//! program, and a program Simulate finds a problem in is held.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn post_refused(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn text(post: &Value) -> String {
    post["text"].as_str().unwrap().to_owned()
}

/// A router on `controller` with `changer` and two end mills.
fn router(controller: &str, changer: &str) -> Value {
    json!({"cmd": "cam_machine_put", "machine": {
        "id": "router",
        "machine": {"name": "Router", "controller": controller,
            "travel": {"min": [0, 0, -300], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 100, "max_rpm": 24000, "spin_up_seconds": 2,
                        "nose_diameter": 60, "nose_length": 80},
            "max_feed": 6000, "rapid_feed": 6000,
            "tool_changer": {"kind": changer}},
        "tools": {"tools": [
            {"number": 1, "name": "10 mm end mill", "shape": {"kind": "flat"}, "diameter": 10,
             "flute_length": 25, "length": 40,
             "cutting": {"spindle_rpm": 8000, "feed": 1000, "plunge_feed": 300}},
            {"number": 3, "name": "6 mm end mill", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 15, "length": 30,
             "cutting": {"spindle_rpm": 9000, "feed": 800, "plunge_feed": 200}}
        ]}
    }})
}

/// A 40 x 30 block 10 high under 1 mm of stock, a router on RichAuto DSP
/// whose tools are changed by hand, and a setup as New Setup makes it (G54,
/// a safe height of 15 mm, millimeters): Facing 1 to the block's top with
/// tool 1, Facing 2 to `bottom` with tool 3.
fn part(bottom: f64) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            router("richauto_dsp", "manual"),
            {"cmd": "cam_setup_add", "setup": {"machine": "router",
                "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 3, "depths": {"bottom": bottom}}},
        ]),
    );
    doc
}

fn operations(doc: &Document<MockKernel>) -> Vec<u64> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_u64().unwrap())
        .collect()
}

#[test]
fn the_controller_is_offered_for_mills_and_kept_with_the_design() {
    let mut doc = part(-1.0);
    let dialects = query(&doc, json!({"query": "cam_dialects"}));
    let listed = dialects["dialects"].as_array().unwrap();
    // Without `lathe`: a milling controller, listed once.
    assert!(
        listed.contains(&json!({"id": "richauto_dsp", "label": "RichAuto DSP",
                                "extension": "cnc"})),
        "{dialects}"
    );
    assert_eq!(
        listed
            .iter()
            .filter(|d| d["label"] == json!("RichAuto DSP"))
            .count(),
        1
    );
    let lathe = json!({"cmd": "cam_machine_put", "machine": {
        "id": "lathe",
        "machine": {"name": "Lathe", "controller": "richauto_dsp",
            "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
            "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
            "max_feed": 5000, "rapid_feed": 20000,
            "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}},
        "tools": {"tools": []}
    }});
    assert_eq!(
        refused(&mut doc, lathe),
        "The lathe Lathe needs a lathe controller; RichAuto DSP writes for milling machines."
    );
    // The machine and its program are the same in the design read again.
    let one = json!({"query": "cam_post", "setup": 1, "operations": [operations(&doc)[0]]});
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut reopened = Document::from_json(&doc.to_json(), kernel).unwrap();
    reopened.recompute();
    let machines = query(&reopened, json!({"query": "cam_machines"}));
    assert_eq!(
        machines["machines"][0]["machine"]["controller"],
        json!("richauto_dsp"),
        "{machines}"
    );
    assert_eq!(
        text(&query(&reopened, one.clone())),
        text(&query(&doc, one))
    );
}

#[test]
fn a_setup_and_one_of_its_operations_are_posted() {
    let mut doc = part(-1.0);
    let ids = operations(&doc);
    // Two tools changed by hand: each tool's operations on their own.
    let refusal = "RichAuto DSP cannot stop a program for a tool change by hand: post the \
                   operations of each tool as a program of their own.";
    assert_eq!(
        post_refused(&doc, json!({"query": "cam_post", "setup": 1})),
        refusal
    );
    for (id, tool, rpm) in [
        (ids[0], "1: 10 mm end mill", 8000),
        (ids[1], "3: 6 mm end mill", 9000),
    ] {
        let post = query(
            &doc,
            json!({"query": "cam_post", "setup": 1, "operations": [id]}),
        );
        assert_eq!(post["dialect"], json!("richauto_dsp"));
        assert_eq!(post["label"], json!("RichAuto DSP"));
        assert_eq!(post["extension"], json!("cnc"));
        let g = text(&post);
        assert!(
            g.starts_with("(WARNING: MitCad CAM is highly experimental.)\n"),
            "{g}"
        );
        assert!(g.contains("\nG90 G17\nG21\nG54\nG0 Z15\n"), "{g}");
        assert!(g.contains(&format!("\n(Tool {tool})\n")), "{g}");
        assert!(g.contains(&format!("\nM03 S{rpm}\nG04 P2000\n")), "{g}");
        assert!(g.ends_with("\nM30\n"), "{g}");
    }
    assert_eq!(
        post_refused(
            &doc,
            json!({"query": "cam_post", "setup": 1, "operations": [ids[0]], "units": "inches"})
        ),
        "RichAuto DSP takes programs in millimeters only: choose Millimeters as the program's \
         units."
    );
    // With a tool changer the setup is one program.
    command(&mut doc, router("richauto_dsp", "controller"));
    let g = text(&query(&doc, json!({"query": "cam_post", "setup": 1})));
    assert!(g.contains("\nT1\n") && g.contains("\nM05\nT3\n"), "{g}");
}

#[test]
fn a_setup_chooses_the_controller_over_its_machine_s() {
    let mut doc = part(-1.0);
    command(&mut doc, router("grblhal", "controller"));
    let machine = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(machine["dialect"], json!("grblhal"));
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"dialect": "richauto_dsp"}}),
    );
    let chosen = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(chosen["dialect"], json!("richauto_dsp"));
    assert!(text(&chosen).contains("\nM03 S8000\n"), "{chosen}");
    // Post Process's own choice, for this program alone.
    let other = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "dialect": "grblhal"}),
    );
    assert_eq!(text(&other), text(&machine));
}

#[test]
fn save_as_my_post_writes_the_same_program() {
    let mut doc = part(-1.0);
    command(&mut doc, router("richauto_dsp", "controller"));
    let builtin = text(&query(&doc, json!({"query": "cam_post", "setup": 1})));
    let template = query(
        &doc,
        json!({"query": "cam_my_post_template", "dialect": "richauto_dsp", "name": "Shop router"}),
    );
    assert_eq!(template["lathe"], json!(false), "{template}");
    let milling = &template["post"]["milling"];
    for key in ["millimeters_only", "no_manual_change", "flat_arcs"] {
        assert_eq!(milling[key], json!(true), "{key}: {template}");
    }
    let put = command(
        &mut doc,
        json!({"cmd": "cam_my_post_put", "id": template["id"], "post": template["post"]}),
    );
    let mine = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "dialect": put["controller"]}),
    );
    assert_eq!(text(&mine), builtin);
    assert_eq!(mine["extension"], json!("cnc"));
    assert_eq!(
        post_refused(
            &doc,
            json!({"query": "cam_post", "setup": 1, "dialect": put["controller"],
                   "units": "inches"})
        ),
        "This post takes programs in millimeters only: choose Millimeters as the program's units."
    );
}

#[test]
fn a_program_simulate_finds_a_problem_in_is_held() {
    // Facing 2 to -2.5 cuts 1.5 mm into the block's top.
    let mut doc = part(-2.5);
    command(&mut doc, router("richauto_dsp", "controller"));
    let held = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "check": true}),
    );
    assert_eq!(held["blocked"], json!(true), "{held}");
    assert!(held.get("text").is_none(), "{held}");
    assert_eq!(held["checks"][0]["kind"], json!("gouge"), "{held}");
    // Written anyway: the problem listed at its start.
    let anyway = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "check": true, "write_anyway": true}),
    );
    assert!(
        text(&anyway).contains("\n(WARNING: written although these safety checks failed.)\n"),
        "{anyway}"
    );
    // The facing that stops at the block's top is written.
    let clean = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "check": true,
               "operations": [operations(&doc)[0]]}),
    );
    assert!(clean.get("blocked").is_none(), "{clean}");
    assert!(text(&clean).ends_with("\nM30\n"), "{clean}");
}
