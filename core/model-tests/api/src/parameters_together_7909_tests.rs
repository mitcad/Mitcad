// SPDX-License-Identifier: MIT
//! A command array's `set_parameter` entries with plain values set with one
//! rebuild (mitcad#7909), with the mock kernel, as both MCP servers run them
//! (`mitcad_mcp::parameter_run`, `set_parameters_together`): the design, the
//! entries' `changed` and the undo step are those of the entries one by one;
//! where the entries have to run one by one, nothing is set. The servers'
//! own runs are `tools/cli/mcp-fillet-foot-test.py` and
//! `tools/ui-mcp-live.py`.

use serde_json::{Value, json};

use mitcad_mcp::{parameter_run, parameter_run_results};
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
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A box L x W x H of its parameters, L at most 100 mm, and Half = L / 2.
fn driven_box() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    for parameter in [
        json!({"cmd": "add_parameter", "name": "L", "value": 50, "max": 100, "strict": true}),
        json!({"cmd": "add_parameter", "name": "W", "value": 50}),
        json!({"cmd": "add_parameter", "name": "H", "value": 20}),
        json!({"cmd": "add_parameter", "name": "Half", "expression": "L / 2"}),
    ] {
        command(&mut doc, parameter);
    }
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": "L", "width": "W", "height": "H", "operation": "new_body"}}),
    );
    doc
}

/// What the design is: its parameters, bodies and timeline.
fn design(doc: &Document<MockKernel>) -> Value {
    json!({
        "parameters": query(doc, json!({"query": "parameters"})),
        "bodies": query(doc, json!({"query": "bodies", "volumes": true, "bbox": true})),
        "timeline": query(doc, json!({"query": "timeline"})),
    })
}

fn undo_state(doc: &Document<MockKernel>) -> Value {
    let document = query(doc, json!({"query": "document"}));
    json!([document["undo_depth"], document["undo"]])
}

/// The entries' results with one rebuild; None where they run one by one.
fn together(doc: &mut Document<MockKernel>, entries: &[Value]) -> Option<Vec<Value>> {
    let entries: Vec<&Value> = entries.iter().collect();
    let (count, run) = parameter_run(&entries, 0).expect("a run");
    assert_eq!(count, entries.len());
    parameter_run_results(&command(doc, run))
}

#[test]
fn a_box_s_three_sizes_rebuild_it_once_and_give_what_one_by_one_gives() {
    let entries = [
        json!({"cmd": "set_parameter", "name": "L", "value": 60}),
        json!({"cmd": "set_parameter", "name": "W", "expression": "5.5 cm"}),
        json!({"cmd": "set_parameter", "name": "H", "value": 25}),
    ];
    let mut alone = driven_box();
    let own: Vec<Value> = entries
        .iter()
        .map(|entry| command(&mut alone, entry.clone())["changed"].clone())
        .collect();

    let mut doc = driven_box();
    let before = design(&doc);
    let rebuilds = doc.recompute_count();
    let results = together(&mut doc, &entries).expect("set together");
    assert_eq!(doc.recompute_count(), rebuilds + 1);
    let changed: Vec<Value> = results.iter().map(|r| r["changed"].clone()).collect();
    assert_eq!(changed, own);
    assert_eq!(changed[0], json!(["L", "Half"]));
    let recomputed: Vec<&Value> = results.iter().map(|r| &r["recomputed"]).collect();
    assert_eq!(recomputed, [&json!(0), &json!(0), &json!(1)]);

    let after = design(&doc);
    assert_eq!(after, design(&alone));
    assert_ne!(after, before);
    // One undo step, named as the array's last one is.
    assert_eq!(undo_state(&doc), json!([6, "Change H"]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(design(&doc), before);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(design(&doc), after);
    // The same values again change nothing.
    let results = together(&mut doc, &entries).expect("nothing to set");
    assert!(results.iter().all(|r| r["changed"] == json!([])));
    assert_eq!(undo_state(&doc), json!([6, "Change H"]));
}

#[test]
fn values_that_have_to_be_set_one_by_one_set_nothing() {
    let set =
        |name: &str, value: Value| json!({"cmd": "set_parameter", "name": name, "value": value});
    let refused = [
        // Over L's strict limit: its own command says so.
        [set("W", json!(60)), set("L", json!(200))],
        [set("W", json!(60)), set("Gone", json!(1))],
        // A formula, and a parameter that another of them changes.
        [set("W", json!("2 * H")), set("H", json!(25))],
        [set("L", json!(60)), set("Half", json!(40))],
    ];
    for entries in refused {
        let mut doc = driven_box();
        let before = (design(&doc), undo_state(&doc), doc.recompute_count());
        assert_eq!(together(&mut doc, &entries), None, "{entries:?}");
        let after = (design(&doc), undo_state(&doc), doc.recompute_count());
        assert_eq!(after, before, "{entries:?}");
    }
    // A design with configurations, whose rules may move other options.
    let mut doc = driven_box();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["L"], "default": "Short",
            "rows": [{"name": "Short", "values": {"L": "50 mm"}}]}}),
    );
    let before = design(&doc);
    let entries = [set("W", json!(60)), set("H", json!(25))];
    assert_eq!(together(&mut doc, &entries), None);
    assert_eq!(design(&doc), before);
}
