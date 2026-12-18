// SPDX-License-Identifier: MIT
//! The checks of a setup with a failed operation (mitcad#5405, GitHub
//! mitcad/Mitcad#1732) through the JSON api on the mock kernel: a facing
//! that runs into a fixture and turns the spindle faster than it can, and
//! after it an operation whose tool was taken out of the library. Generate
//! still reports the facing's fixture and machine findings and says
//! `checks_partial`; `cam_toolpaths` its machine findings (each copy's in
//! a pattern) with `checks_partial`; Post Process still refuses; once the
//! failed operation is deleted the answers are those of a setup whose
//! operations all compute; a setup's own failure stays its `error`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// What Generate says of a tool no longer in the library.
const NO_TOOL: &str = "The operation's tool is not in the machine's tool library.";

/// The machine check's words for a spindle speed it cannot turn.
const SPINDLE: &str = "Facing 1: the spindle speed is outside what the spindle can do.";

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

/// A 40 x 30 x 10 part (F1.b0) and beside it a jaw 40 x 20 x 12 high
/// (F2.b0), the setup's fixture; a facing whose passes run out over the
/// jaw at 30000 rpm (the spindle turns 12000 at most), then "Gone" on
/// tool 3, which is then taken out of the library. Returns the
/// operations' ids.
fn clamped() -> (Document<MockKernel>, u64, u64) {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 30],
             "length": 40, "width": 20, "height": 12, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {"id": "mill", "machine": {
                "name": "Mill", "controller": "linuxcnc",
                "travel": {"min": [-800, -500, -400], "max": [0, 0, 0]},
                "spindle": {"min_rpm": 100, "max_rpm": 12000, "nose_diameter": 60, "nose_length": 80},
                "max_feed": 5000, "rapid_feed": 10000},
                "tools": {"tools": [
                    {"number": 1, "shape": {"kind": "flat"}, "diameter": 6,
                     "flute_length": 18, "length": 60,
                     "cutting": {"spindle_rpm": 8000, "feed": 800, "plunge_feed": 200}},
                    {"number": 3, "shape": {"kind": "flat"}, "diameter": 3,
                     "flute_length": 9, "length": 40,
                     "cutting": {"spindle_rpm": 8000, "feed": 600, "plunge_feed": 150}}]}}},
            {"cmd": "cam_setup_add", "setup": {"bodies": ["F1.b0"], "fixtures": ["F2.b0"],
                "stock": {"kind": "around_bodies", "top": 1}}},
        ]),
    );
    let facing = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1},
            "cutting": {"spindle_rpm": 30000, "feed": 800}}}),
    )["operation"]
        .as_u64()
        .unwrap();
    let gone = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Gone", "kind": {"type": "facing"}, "tool": 3, "depths": {"bottom": -2}}}),
    )["operation"]
        .as_u64()
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "cam_tool_delete", "machine": "mill", "number": 3}),
    );
    (doc, facing, gone)
}

fn fixture_name(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "cam_fixtures", "setup": 1}))["fixtures"][0]["name"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The findings as (kind, message, operation).
fn told(findings: &Value) -> Vec<(String, String, Value)> {
    findings
        .as_array()
        .unwrap_or_else(|| panic!("{findings}"))
        .iter()
        .map(|f| {
            (
                f["kind"].as_str().unwrap_or("").to_owned(),
                f["message"].as_str().unwrap().to_owned(),
                f["operation"].clone(),
            )
        })
        .collect()
}

#[test]
fn a_failed_operation_leaves_the_other_operations_findings_and_says_the_checks_are_partial() {
    let (mut doc, facing, gone) = clamped();
    let hit = format!(
        "Facing 1: the cutter runs into the fixture {}.",
        fixture_name(&doc)
    );

    // Generate: the facing's fixture and machine findings, the failed
    // operation with its error, and the checks said to be partial.
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let setup = &generated["setups"][0];
    let ops = setup["operations"].as_array().unwrap();
    assert_eq!(ops[0]["state"], json!("up_to_date"), "{generated}");
    assert_eq!(ops[1]["state"], json!("failed"), "{generated}");
    assert_eq!(ops[1]["error"], json!(NO_TOOL), "{generated}");
    assert!(setup.get("error").is_none(), "{generated}");
    assert_eq!(setup["checks_partial"], json!(true), "{generated}");
    let found = told(&setup["findings"]);
    assert!(
        found
            .iter()
            .any(|(kind, message, op)| kind == "fixture" && *message == hit && *op == json!(0)),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|(_, message, op)| message == SPINDLE && *op == json!(0)),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .all(|(_, message, _)| !message.contains("Gone")),
        "{found:?}"
    );
    let skipped = setup["spatial_checks_skipped"].clone();

    // cam_toolpaths: its machine check's findings, partial too.
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    assert_eq!(paths["operations"][1]["error"], json!(NO_TOOL), "{paths}");
    assert_eq!(paths["checks_partial"], json!(true), "{paths}");
    assert_eq!(
        told(&paths["findings"])
            .iter()
            .map(|(_, message, op)| (message.clone(), op.clone()))
            .collect::<Vec<_>>(),
        [(SPINDLE.to_owned(), json!(0))],
        "{paths}"
    );
    assert_eq!(paths["spatial_checks_skipped"], skipped);

    // Post Process still refuses a program with a failed operation.
    assert!(
        doc.query(&json!({"query": "cam_post", "setup": 1}).to_string())
            .is_err()
    );

    // The failed operation deleted (an edit of an operation whose tool is
    // gone is refused): the same findings, no partial checks (as a setup
    // whose operations all compute).
    command(
        &mut doc,
        json!({"cmd": "cam_operation_delete", "operation": gone}),
    );
    let whole = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let whole_setup = &whole["setups"][0];
    assert!(whole_setup.get("checks_partial").is_none(), "{whole}");
    assert_eq!(whole_setup["findings"], setup["findings"], "{whole}");
    assert_eq!(whole_setup["spatial_checks_skipped"], skipped);
    let whole_paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    assert!(whole_paths.get("checks_partial").is_none(), "{whole_paths}");
    assert_eq!(whole_paths["findings"], paths["findings"]);

    // Generate on the facing alone keeps its partial checks.
    let some = command(
        &mut doc,
        json!({"cmd": "cam_generate", "setup": 1, "operations": [facing]}),
    );
    assert_eq!(some["setups"][0]["checks_partial"], json!(true), "{some}");
}

#[test]
fn the_failed_operation_comes_first_and_the_findings_count_the_operations_that_computed() {
    let (mut doc, _, gone) = clamped();
    // Gone before the facing: the facing is the first that computed.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_move", "operation": gone, "index": 0}),
    );
    let generated = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let setup = &generated["setups"][0];
    assert_eq!(
        setup["operations"][0]["state"],
        json!("failed"),
        "{generated}"
    );
    assert_eq!(setup["checks_partial"], json!(true), "{generated}");
    let found = told(&setup["findings"]);
    assert!(
        found
            .iter()
            .any(|(kind, _, op)| kind == "fixture" && *op == json!(0)),
        "{found:?}"
    );
}

#[test]
fn each_copy_of_a_pattern_is_checked_beside_a_failed_operation() {
    let (mut doc, facing, _) = clamped();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
            {"name": "Twice", "operations": [facing], "kind": {"type": "linear", "count": 2}}]}}),
    );
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    assert_eq!(paths["checks_partial"], json!(true), "{paths}");
    // Each copy's finding names the copy: "Facing 1, copy 1 of 2: …".
    let spindle: Vec<&Value> = paths["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| {
            f["message"]
                .as_str()
                .is_some_and(|m| m.contains("the spindle speed is outside"))
        })
        .collect();
    assert_eq!(spindle.len(), 2, "{paths}");
    for (k, finding) in spindle.iter().enumerate() {
        assert_eq!(
            finding["message"],
            json!(format!(
                "Facing 1, copy {} of 2: the spindle speed is outside what the spindle can do.",
                k + 1
            )),
            "{paths}"
        );
        assert_eq!(finding["operation"], json!(0), "{paths}");
        assert_eq!(finding["copy"], json!(k + 1), "{paths}");
    }
}

#[test]
fn a_setups_own_failure_stays_its_error_without_partial_checks() {
    let (mut doc, _, _) = clamped();
    // The fixture gone: the setup cannot be computed at all.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F2"}));
    let made = command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    let setup = &made["setups"][0];
    assert_eq!(
        setup["error"],
        json!("A fixture of the setup is not in the design at the timeline marker."),
        "{made}"
    );
    assert_eq!(setup["findings"], json!([]), "{made}");
    assert!(setup.get("checks_partial").is_none(), "{made}");
}
