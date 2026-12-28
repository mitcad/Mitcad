// SPDX-License-Identifier: MIT
//! Manufacturing Check (mitcad#7292) on the mock kernel, whose boxes are
//! meshed as such: which components are checked and by which method, the
//! limits with where each comes from, what a plate of 2 mm has against a
//! limit and against none, a component that did not change answered again
//! without work, the job's Cancel, and the check kept in the document. What
//! real shapes give is `cli.manufacturing_check_*`'s.

use std::sync::Arc;

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, RecomputeMonitor};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

type Doc = Document<MockKernel>;

const SET: &str = "Bill of Materials";

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Doc, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query_error(doc: &Doc, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn check(doc: &Doc) -> Value {
    query(doc, json!({"query": "manufacturing_check"}))
}

fn listed(doc: &Doc) -> Value {
    query(doc, json!({"query": "manufacturing_check", "check": false}))
}

/// A component of an answer by its name.
fn of<'a>(answer: &'a Value, name: &str) -> &'a Value {
    answer["components"]
        .as_array()
        .unwrap_or_else(|| panic!("no components: {answer}"))
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("no {name}: {answer}"))
}

fn limit<'a>(component: &'a Value, key: &str) -> &'a Value {
    component["limits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["key"] == key)
        .unwrap_or_else(|| panic!("no {key}: {component}"))
}

fn kinds(component: &Value) -> Vec<&str> {
    component["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["kind"].as_str().unwrap())
        .collect()
}

/// A component with a plate of 40 x 30 mm, as thick as given (mm or a
/// parameter's name), and its body.
fn plate(doc: &mut Doc, name: &str, thickness: Value) -> (String, String) {
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
    let made = command(doc, json!({"cmd": "create_component", "name": name}));
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 40, "width": 30, "height": thickness, "operation": "new_body"}}),
    );
    let body = format!("{}.b0", added["uid"].as_str().unwrap());
    (made["component"].as_str().unwrap().to_owned(), body)
}

fn method(doc: &mut Doc, component: &str, method: &str) {
    command(
        doc,
        json!({"cmd": "set_property", "owner": component, "set": SET,
               "key": "Manufacturing Method", "value": method}),
    );
}

/// Four plates of 2 mm: milled (`wall` thick), molded, turned, and one of no
/// method.
struct Design {
    doc: Doc,
    milled: (String, String),
    molded: (String, String),
    turned: (String, String),
    bare: (String, String),
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "wall", "value": "2 mm"}),
    );
    let bare = plate(&mut doc, "Bare", json!(2));
    let turned = plate(&mut doc, "Turned", json!(2));
    let milled = plate(&mut doc, "Milled", json!("wall"));
    let molded = plate(&mut doc, "Molded", json!(2));
    method(&mut doc, &turned.0, "Turning");
    method(&mut doc, &milled.0, "Milling");
    method(&mut doc, &molded.0, "Injection Molding");
    Design {
        doc,
        milled,
        molded,
        turned,
        bare,
    }
}

#[test]
fn each_component_is_checked_by_its_method() {
    let Design { doc, molded, .. } = design();
    let answer = check(&doc);
    assert_eq!(answer["left_out"], json!([]));
    assert_eq!(answer["components"].as_array().unwrap().len(), 4);
    // Those with findings first.
    assert_eq!(answer["components"][0]["name"], "Molded");
    let bare = of(&answer, "Bare");
    assert_eq!(bare["status"], "choose_method");
    assert_eq!(bare["method"], Value::Null);
    assert_eq!(bare["method_from"], "none");
    let turned = of(&answer, "Turned");
    assert_eq!(turned["status"], "not_checked");
    assert_eq!(turned["method"], "Turning");
    assert_eq!(turned["method_from"], "chosen");

    // A plain plate is milled in two setups; that is no problem.
    let milled = of(&answer, "Milled");
    assert_eq!(milled["status"], "no_problems", "{milled}");
    assert_eq!(kinds(milled), ["setups"]);
    let setups = &milled["findings"][0];
    assert_eq!(setups["level"], "info");
    assert_eq!(setups["measured"], 2.0);
    assert_eq!(limit(milled, "setups")["value"], 3.0);
    assert_eq!(limit(milled, "setups")["source"], "default");

    // Its sides stand along the pull, one of the axes: too little draft.
    let found = of(&answer, "Molded");
    assert_eq!(found["status"], "findings");
    assert_eq!(kinds(found), ["low_draft"; 4], "{found}");
    assert_eq!(
        (&found["problems"], &found["warnings"]),
        (&json!(0), &json!(4))
    );
    assert_eq!(found["pull"]["from"], "automatic");
    assert_eq!(found["pull"]["direction"], json!([0.0, 0.0, 1.0]));
    assert!(
        found["notes"][0]
            .as_str()
            .unwrap()
            .contains("fewest undercuts"),
        "{found}"
    );
    let side = &found["findings"][0];
    assert_eq!(side["measure"], "angle");
    assert!(side["measured"].as_f64().unwrap().abs() < 0.1);
    assert_eq!(side["needed"], 1.0);
    assert_eq!(
        side["message"],
        "A face has a draft of 0°; this mold needs 1°."
    );
    assert_eq!(side["places"][0]["kind"], "face");
    assert_eq!(side["places"][0]["body"], molded.1.as_str());
    assert!(side["min"].is_array() && side["max"].is_array());
    assert_eq!(
        (&answer["problems"], &answer["warnings"]),
        (&json!(0), &json!(4))
    );
}

#[test]
fn bodies_method_and_limits_of_the_question_leave_the_design_as_it_is() {
    let Design {
        mut doc,
        milled,
        bare,
        ..
    } = design();
    let before = doc.to_json();
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    // One body, as if it were milled, with a wall of its own.
    let answer = query(
        &doc,
        json!({"query": "manufacturing_check", "bodies": [bare.1], "method": "Milling",
               "limits": {"milled_wall": 3, "setups": 1}}),
    );
    assert_eq!(answer["components"].as_array().unwrap().len(), 1);
    let found = of(&answer, "Bare");
    assert_eq!(found["method"], "Milling");
    assert_eq!(found["method_from"], "query");
    let mut kinds = kinds(found);
    kinds.sort_unstable();
    assert_eq!(kinds, ["setups", "thin_wall"], "{found}");
    let wall = limit(found, "milled_wall");
    assert_eq!(
        (&wall["value"], &wall["source"]),
        (&json!(3.0), &json!("given"))
    );
    // What it goes back to without the user's.
    assert_eq!(wall["default_source"], "default");
    assert!(wall["default"].as_f64().unwrap() < 2.0);
    let thin = found["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["kind"] == "thin_wall")
        .unwrap();
    assert!(
        (thin["measured"].as_f64().unwrap() - 2.0).abs() < 0.01,
        "{thin}"
    );
    assert_eq!(thin["needed"], 3.0);
    assert_eq!(
        thin["message"],
        "A wall is 2\u{a0}mm thick; under 3\u{a0}mm it bends away from the tool."
    );
    assert_eq!(doc.to_json(), before);
    assert_eq!(query(&doc, json!({"query": "document"}))["undo"], undo);

    for (asked, why) in [
        (json!({"method": "Magic"}), "Sheet Metal"),
        (json!({"limits": {"magic": 1}}), "there is no such limit"),
        (json!({"limits": {"setups": 0}}), "whole number"),
        (json!({"limits": {"milled_wall": -1}}), "more than 0"),
        (json!({"bodies": [milled.1, milled.1]}), "more than once"),
        (json!({"magic": 1}), "magic"),
    ] {
        let mut question = asked.clone();
        question["query"] = json!("manufacturing_check");
        let error = query_error(&doc, question);
        assert!(error.contains(why), "{asked}: {error}");
    }
    // A purchased component is left out, and said to be.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": bare.0, "set": SET,
               "key": "BOM Structure", "value": "Purchased"}),
    );
    let answer = check(&doc);
    assert_eq!(
        answer["left_out"],
        json!([{"component": bare.0, "name": "Bare", "why": "purchased"}])
    );
    assert_eq!(answer["components"].as_array().unwrap().len(), 3);
}

#[test]
fn a_component_placed_many_times_is_checked_once_and_a_hidden_body_is_not() {
    let Design {
        mut doc, turned, ..
    } = design();
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "Milled:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_visible", "uid": turned.1, "visible": false}),
    );
    let answer = listed(&doc);
    let names: Vec<&str> = answer["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Bare", "Milled", "Molded"], "{answer}");
    // Picked, it is checked though it is hidden.
    let picked = query(
        &doc,
        json!({"query": "manufacturing_check", "bodies": [turned.1], "check": false}),
    );
    assert_eq!(of(&picked, "Turned")["status"], "not_checked");
}

#[test]
fn the_limits_say_where_they_come_from() {
    let Design {
        mut doc, molded, ..
    } = design();
    let answer = listed(&doc);
    // Listed only: nothing is worked out.
    assert_eq!(of(&answer, "Molded")["status"], "waiting");
    assert_eq!(of(&answer, "Molded")["findings"], json!([]));
    let draft = limit(of(&answer, "Molded"), "smallest_draft").clone();
    assert_eq!(
        (&draft["value"], &draft["source"]),
        (&json!(1.0), &json!("default"))
    );
    assert_eq!(draft["label"], "Smallest Draft");
    assert_eq!(draft["unit"], "angle");

    // The component's own Plastic Rule.
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": molded.0}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "plastic_rule", "rule_name": "ABS",
               "thickness": 1.5, "min_thickness": 1.2}}),
    );
    let answer = listed(&doc);
    let molded_now = of(&answer, "Molded");
    let wall = limit(molded_now, "smallest_wall");
    assert_eq!(wall["source"], "plastic_rule");
    assert_eq!(wall["from"], "ABS");
    assert!((wall["value"].as_f64().unwrap() - 1.2).abs() < 1e-9);
    assert_eq!(limit(molded_now, "sink_ratio")["source"], "default");

    // The nozzle of the body's printer, and what follows it.
    let printed = |doc: &Doc| {
        query(
            doc,
            json!({"query": "manufacturing_check", "bodies": [molded.1],
                   "method": "3D Printing", "check": false}),
        )
    };
    let answer = printed(&doc);
    let nozzle = limit(of(&answer, "Molded"), "nozzle").clone();
    assert_eq!(
        (&nozzle["value"], &nozzle["source"]),
        (&json!(0.4), &json!("default"))
    );
    command(
        &mut doc,
        json!({"cmd": "create_print_profile", "kind": "printer", "id": "bench", "name": "Bench",
               "values": {"nozzle_diameter": 0.6}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": molded.0, "set": "Print Printer",
               "key": "profile", "value": "bench"}),
    );
    let answer = printed(&doc);
    let nozzle = limit(of(&answer, "Molded"), "nozzle");
    assert_eq!(
        (&nozzle["value"], &nozzle["source"]),
        (&json!(0.6), &json!("printer"))
    );
    assert_eq!(nozzle["from"], "Bench");
    let wall = limit(of(&answer, "Molded"), "printed_wall");
    assert_eq!(wall["source"], "nozzle");
    assert!((wall["value"].as_f64().unwrap() - 1.2).abs() < 1e-9);
}

#[test]
fn a_component_that_did_not_change_is_not_worked_out_again() {
    let Design {
        mut doc, turned, ..
    } = design();
    let first = check(&doc);
    for name in ["Milled", "Molded"] {
        assert_eq!(of(&first, name)["unchanged"], false, "{name}");
    }
    let again = check(&doc);
    for name in ["Milled", "Molded"] {
        assert_eq!(of(&again, name)["unchanged"], true, "{name}");
        assert_eq!(of(&again, name)["findings"], of(&first, name)["findings"]);
    }
    // Listed only, it is told too.
    let known = listed(&doc);
    assert_eq!(of(&known, "Molded")["status"], "findings");
    assert_eq!(
        of(&known, "Molded")["findings"],
        of(&first, "Molded")["findings"]
    );
    // An edit of one of them: that one alone.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "wall", "value": 0.5}),
    );
    let known = listed(&doc);
    assert_eq!(of(&known, "Milled")["status"], "waiting");
    assert_eq!(of(&known, "Molded")["status"], "findings");
    let edited = check(&doc);
    assert_eq!(of(&edited, "Molded")["unchanged"], true);
    let milled = of(&edited, "Milled");
    assert_eq!(milled["unchanged"], false);
    assert!(kinds(milled).contains(&"thin_wall"), "{milled}");
    // Another component's method changes nothing of the others.
    method(&mut doc, &turned.0, "Milling");
    let changed = check(&doc);
    assert_eq!(of(&changed, "Milled")["unchanged"], true);
    assert_eq!(of(&changed, "Turned")["unchanged"], false);
    // The edit taken back: what was found then is still known.
    doc.undo();
    doc.undo();
    assert_eq!(of(&check(&doc), "Milled")["unchanged"], true);
}

#[test]
fn a_cancelled_job_ends_the_check() {
    let Design { mut doc, .. } = design();
    let monitor = Arc::new(RecomputeMonitor::new());
    doc.set_monitor(Some(Arc::clone(&monitor)));
    monitor.cancel();
    let error = query_error(&doc, json!({"query": "manufacturing_check"}));
    assert!(error.to_lowercase().contains("cancel"), "{error}");
    // Nothing half done is kept.
    doc.set_monitor(None);
    let answer = check(&doc);
    assert_eq!(of(&answer, "Molded")["unchanged"], false);
    assert_eq!(kinds(of(&answer, "Molded")), ["low_draft"; 4]);
}

/// The kernel's triangulation goes on until the job's cancel stops it inside:
/// the check then ends as cancelled, and keeps nothing.
#[test]
fn a_cancel_stops_the_kernel_inside_its_operation() {
    let Design { mut doc, .. } = design();
    let monitor = Arc::new(RecomputeMonitor::new());
    doc.set_monitor(Some(Arc::clone(&monitor)));
    doc.kernel().meshes_wait_for_cancel.set(true);
    let error = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            monitor.cancel();
        });
        query_error(&doc, json!({"query": "manufacturing_check"}))
    });
    assert!(error.to_lowercase().contains("cancel"), "{error}");

    doc.kernel().meshes_wait_for_cancel.set(false);
    doc.set_monitor(None);
    let answer = check(&doc);
    assert_eq!(of(&answer, "Milled")["unchanged"], false);
    assert_eq!(of(&answer, "Molded")["unchanged"], false);
    assert_eq!(kinds(of(&answer, "Molded")), ["low_draft"; 4]);
}

#[test]
fn a_kept_check_has_its_bodies_and_limits_and_shows_the_design_as_it_is() {
    let Design {
        mut doc, milled, ..
    } = design();
    let def = json!({"type": "manufacturing", "bodies": [milled.1],
                     "limits": {"milled_wall": 1}});
    let added = command(&mut doc, json!({"cmd": "add_analysis", "def": def}));
    assert_eq!(added["name"], "Manufacturing1");
    let kept = query(&doc, json!({"query": "analyses"}))[0].clone();
    assert_eq!(kept["type"], "manufacturing");
    assert_eq!(kept["bodies"], json!([milled.1]));
    assert_eq!(kept["limits"], json!({"milled_wall": 1.0}));
    assert_eq!(kept["visible"], false);
    let run = |doc: &Doc| {
        query(
            doc,
            json!({"query": "manufacturing_check", "name": "Manufacturing1"}),
        )
    };
    let before = run(&doc);
    assert_eq!(before["components"].as_array().unwrap().len(), 1);
    assert_eq!(of(&before, "Milled")["status"], "no_problems", "{before}");
    assert_eq!(
        limit(of(&before, "Milled"), "milled_wall")["source"],
        "given"
    );
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "wall", "value": 0.9}),
    );
    assert!(kinds(of(&run(&doc), "Milled")).contains(&"thin_wall"));

    // Never shown, edited, saved and read back.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_analysis_visible", "name": "Manufacturing1", "visible": true}),
    );
    assert!(error.contains("not shown in the view"), "{error}");
    command(
        &mut doc,
        json!({"cmd": "edit_analysis", "name": "Manufacturing1",
               "def": {"type": "manufacturing", "bodies": [milled.1], "limits": {"milled_wall": 0.5}}}),
    );
    assert_eq!(of(&run(&doc), "Milled")["status"], "no_problems");
    let mut read = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    read.recompute();
    assert_eq!(
        query(&read, json!({"query": "analyses"})),
        query(&doc, json!({"query": "analyses"}))
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "manufacturing", "limits": {"magic": 1}}}),
    );
    assert!(error.contains("there is no such limit"), "{error}");
    let error = query_error(
        &doc,
        json!({"query": "manufacturing_check", "name": "Manufacturing1", "limits": {"setups": 2}}),
    );
    assert!(error.contains("not both"), "{error}");

    // Its body gone: said in words, without the body's id.
    let feature = milled.1.trim_end_matches(".b0");
    command(&mut doc, json!({"cmd": "delete_feature", "uid": feature}));
    let gone = query(&doc, json!({"query": "analyses"}))[0].clone();
    let error = gone["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("one of its bodies is not in the design"),
        "{gone}"
    );
    assert!(!error.contains(feature), "{error}");
}
