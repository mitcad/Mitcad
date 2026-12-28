// SPDX-License-Identifier: MIT
//! Copies of operations that follow each other (mitcad#6618), through the
//! JSON api on the mock kernel: a block with a roughing, a Rest Machining
//! that follows it, a V-Carve with its Clearance before it, a toolpath
//! pattern and manual G-code. `cam_setup_paste` copies the setup and
//! `cam_operations_paste` some of its operations, in the same design and
//! into another one whose operations have the same numbers: copies made
//! together name each other, a copy beside its original follows the same
//! operation, any other none, named in the answer; what was picked in
//! another design stays there.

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

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A router with a 6 mm flat end mill (1), a 90-degree engraver (2) and a
/// 2 mm flat end mill (3).
fn router() -> Value {
    let tool = |number: u32, name: &str, shape: Value, diameter: f64, flutes: f64| {
        json!({"number": number, "name": name, "shape": shape, "diameter": diameter,
               "flute_length": flutes, "length": 25,
               "cutting": {"spindle_rpm": 18000, "feed": 1000, "plunge_feed": 250}})
    };
    json!({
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
            tool(1, "6 mm flat end mill", json!({"kind": "flat"}), 6.0, 18.0),
            tool(2, "90 degree engraver",
                 json!({"kind": "engraver", "angle": 90, "tip_diameter": 0}), 6.0, 6.0),
            tool(3, "2 mm flat end mill", json!({"kind": "flat"}), 2.0, 6.0),
        ]}
    })
}

/// A 40 x 30 x 10 block (F2.b0) with a 12 x 10 area to pocket (F3) and one
/// to carve (F4).
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [5, 10], "width": 12, "height": 10},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [22, 10], "width": 12, "height": 10},
        ]),
    );
    doc
}

/// The block with the router and Setup 1 (id 1), the stock's top the
/// block's.
fn block_with_setup() -> Document<MockKernel> {
    let mut doc = block();
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}},
        ]),
    );
    doc
}

fn add(doc: &mut Document<MockKernel>, setup: u32, operation: Value) -> Value {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": setup, "operation": operation}),
    )["operation"]
        .clone()
}

fn area(sketch: &str) -> Value {
    json!([{"kind": "region", "sketch": sketch, "region": R}])
}

/// The job: Rough (2), Rest (3) after it, Clear (5) before Carve (4); Rough
/// and Rest in a pattern; manual G-code first and after Carve.
fn job() -> Document<MockKernel> {
    let mut doc = block_with_setup();
    let rough = add(
        &mut doc,
        1,
        json!({"name": "Rough", "kind": {"type": "pocket"}, "tool": 1, "inputs": area("F3"),
               "depths": {"bottom": -3, "step_down": 3}}),
    );
    let rest = add(
        &mut doc,
        1,
        json!({"name": "Rest", "tool": 3, "inputs": area("F3"),
               "kind": {"type": "rest", "source": {"kind": "operation", "operation": rough}},
               "depths": {"bottom": -3, "step_down": 3}}),
    );
    let carve = add(
        &mut doc,
        1,
        json!({"name": "Carve", "kind": {"type": "v_carve", "flat_depth": 1}, "tool": 2,
               "inputs": area("F4"), "depths": {"top": 0}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "index": 2, "operation":
               {"name": "Clear", "kind": {"type": "v_carve_clearance", "v_carve": carve}, "tool": 3}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
            "patterns": [{"name": "Two parts", "operations": [rough, rest],
                          "kind": {"type": "linear", "count": 2}}],
            "manual_code": [{"name": "Hold", "text": "M0"},
                            {"name": "Look", "after": carve, "text": "M0"}]}}),
    );
    doc
}

/// A setup as `cam_setups` gives it.
fn setup(doc: &Document<MockKernel>, id: &Value) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == *id)
        .unwrap_or_else(|| panic!("no setup {id}"))
        .clone()
}

fn ops(doc: &Document<MockKernel>, id: &Value) -> Vec<Value> {
    setup(doc, id)["operations"].as_array().unwrap().clone()
}

fn names(ops: &[Value]) -> Vec<&str> {
    ops.iter().map(|o| o["name"].as_str().unwrap()).collect()
}

fn named<'a>(ops: &'a [Value], name: &str) -> &'a Value {
    ops.iter()
        .find(|o| o["name"] == json!(name))
        .unwrap_or_else(|| panic!("no {name} in {:?}", names(ops)))
}

/// The id an operation follows; null when none.
fn follows(op: &Value) -> &Value {
    match op["kind"]["type"].as_str() {
        Some("v_carve_clearance") => &op["kind"]["v_carve"],
        Some("rest") => &op["kind"]["source"]["operation"],
        _ => &op["kind"]["rest"]["operation"],
    }
}

/// Generates a setup; the operations it could not compute, with why.
fn failures(doc: &mut Document<MockKernel>, setup: &Value) -> Vec<String> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": setup}));
    generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["state"] != json!("up_to_date"))
        .map(|o| format!("{}: {}", o["name"], o["error"]))
        .collect()
}

fn undo(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

#[test]
fn a_copied_setup_names_its_own_operations_and_generates() {
    let mut doc = job();
    let before = setup(&doc, &json!(1));
    let depth = doc.undo_depth();
    let pasted = command(&mut doc, json!({"cmd": "cam_setup_paste", "setup": 1}));
    assert_eq!(doc.undo_depth(), depth + 1, "one undo step");
    assert_eq!(undo(&doc), json!("Paste CAM Setup"));
    for nothing in [
        "follows_none",
        "needs_picks",
        "needs_tabs",
        "left_out",
        "patterns_left_out",
    ] {
        assert_eq!(pasted[nothing], json!([]), "{pasted}");
    }
    let copy = setup(&doc, &pasted["setup"]);
    assert_eq!(copy["name"], json!("Setup 2"));
    let made = ops(&doc, &pasted["setup"]);
    assert_eq!(
        names(&made),
        ["Rough (2)", "Rest (2)", "Clear (2)", "Carve (2)"]
    );
    let ids: Vec<Value> = made.iter().map(|o| o["id"].clone()).collect();
    assert_eq!(pasted["operations"], json!(ids));
    let own: Vec<Value> = ops(&doc, &json!(1))
        .iter()
        .map(|o| o["id"].clone())
        .collect();
    assert!(ids.iter().all(|id| !own.contains(id)), "{ids:?} {own:?}");
    // Each names the copies: the rest, the clearance, the pattern and the
    // manual G-code.
    assert_eq!(*follows(&made[1]), ids[0], "{}", made[1]);
    assert_eq!(*follows(&made[2]), ids[3], "{}", made[2]);
    assert_eq!(copy["patterns"].as_array().unwrap().len(), 1, "{copy}");
    assert_eq!(copy["patterns"][0]["operations"], json!([ids[0], ids[1]]));
    assert_eq!(copy["patterns"][0]["name"], json!("Two parts"));
    assert!(copy["manual_code"][0]["after"].is_null(), "{copy}");
    assert_eq!(copy["manual_code"][1]["after"], ids[3], "{copy}");
    // All of them compute, and the setup copied is as it was.
    assert_eq!(setup(&doc, &json!(1)), before);
    assert_eq!(failures(&mut doc, &pasted["setup"]), Vec::<String>::new());

    // A name of the user's; one undo takes the whole copy away.
    let again = command(
        &mut doc,
        json!({"cmd": "cam_setup_paste", "setup": "Setup 1", "name": " Setup 1 (copy) "}),
    );
    assert_eq!(
        setup(&doc, &again["setup"])["name"],
        json!("Setup 1 (copy)")
    );
    command(&mut doc, json!({"cmd": "undo"}));
    let setups = query(&doc, json!({"query": "cam_setups"}))["setups"].clone();
    assert_eq!(setups.as_array().unwrap().len(), 2);
}

#[test]
fn operations_pasted_in_their_setup_follow_the_copy_or_the_same_operation() {
    let mut doc = job();
    let own = ops(&doc, &json!(1));
    let (rough, rest) = (&own[0]["id"], &own[1]["id"]);
    let (clear, carve) = (&own[2]["id"], &own[3]["id"]);
    // Together, whichever was chosen first: the roughing before the rest.
    let pasted = command(
        &mut doc,
        json!({"cmd": "cam_operations_paste", "setup": 1, "operations": [rest, rough]}),
    );
    assert_eq!(undo(&doc), json!("Paste CAM Operations"));
    assert_eq!(pasted["follows_none"], json!([]), "{pasted}");
    let now = ops(&doc, &json!(1));
    assert_eq!(
        names(&now),
        ["Rough", "Rest", "Clear", "Carve", "Rough (2)", "Rest (2)"]
    );
    assert_eq!(follows(&now[5]), &now[4]["id"]);
    assert_eq!(follows(&now[1]), rough, "the original as it was");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(ops(&doc, &json!(1)), own, "one undo step");

    // Alone: the same operation as the original.
    let pasted = command(
        &mut doc,
        json!({"cmd": "cam_operations_paste", "setup": 1, "operations": [rest]}),
    );
    assert_eq!(pasted["follows_none"], json!([]), "{pasted}");
    let pasted = command(
        &mut doc,
        json!({"cmd": "cam_operations_paste", "setup": 1, "index": 2, "operations": [clear]}),
    );
    assert_eq!(pasted["follows_none"], json!([]), "{pasted}");
    // Duplicate too.
    command(
        &mut doc,
        json!({"cmd": "cam_operation_duplicate", "operation": clear}),
    );
    let now = ops(&doc, &json!(1));
    assert_eq!(
        names(&now),
        [
            "Rough",
            "Rest",
            "Clear (2)",
            "Clear",
            "Clear (3)",
            "Carve",
            "Rest (2)"
        ]
    );
    assert_eq!(follows(named(&now, "Rest (2)")), rough);
    assert_eq!(follows(named(&now, "Clear (2)")), carve);
    assert_eq!(follows(named(&now, "Clear (3)")), carve);
}

#[test]
fn an_operation_copied_into_another_setup_without_the_one_it_follows_follows_none() {
    let mut doc = job();
    let second = command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 0}}}),
    )["setup"]
        .clone();
    let own = ops(&doc, &json!(1));
    let (rest, clear, carve) = (&own[1]["id"], &own[2]["id"], &own[3]["id"]);
    // The clearance comes with its V-Carve, the rest without its roughing.
    let pasted = command(
        &mut doc,
        json!({"cmd": "cam_operations_paste", "setup": second, "operations": [rest, clear, carve]}),
    );
    assert_eq!(pasted["follows_none"], json!(["Rest (2)"]), "{pasted}");
    let there = ops(&doc, &second);
    assert!(follows(&there[0]).is_null(), "{}", there[0]);
    assert_eq!(there[0]["kind"]["source"]["kind"], json!("operation"));
    assert_eq!(follows(&there[1]), &there[2]["id"]);
    assert_eq!(
        failures(&mut doc, &second),
        ["\"Rest (2)\": \"Choose the operation the rest machining follows.\""]
    );
    // One copy by Duplicate: none either.
    for (operation, name) in [(rest, "Rest (3)"), (clear, "Clear (3)")] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_duplicate", "operation": operation, "setup": second}),
        );
        let there = ops(&doc, &second);
        assert!(follows(named(&there, name)).is_null(), "{there:?}");
    }
}

/// Into a design whose own operations have the numbers of those copied.
#[test]
fn an_operation_s_number_in_another_design_never_comes_along() {
    let from = job();
    let copied = ops(&from, &json!(1));
    let mut doc = block_with_setup();
    let facings: Vec<Value> = (0..4)
        .map(|_| add(&mut doc, 1, json!({"kind": {"type": "facing"}, "tool": 1})))
        .collect();
    assert_eq!(copied[0]["id"], facings[0], "the same number");

    // Alone: the facing of the roughing's number is not followed.
    let pasted = command(
        &mut doc,
        json!({"cmd": "cam_operations_paste", "setup": 1, "copied": [copied[1], copied[2]]}),
    );
    assert_eq!(pasted["follows_none"], json!(["Rest", "Clear"]), "{pasted}");
    assert_eq!(pasted["needs_picks"], json!(["Rest"]), "{pasted}");
    let now = ops(&doc, &json!(1));
    for name in ["Rest", "Clear"] {
        let op = named(&now, name);
        assert!(follows(op).is_null(), "{op}");
        assert!(op.get("inputs").is_none(), "{op}");
    }

    // Together, at a place: each follows the copy there, with free names.
    let pasted = command(
        &mut doc,
        json!({"cmd": "cam_operations_paste", "setup": 1, "index": 1, "copied": copied}),
    );
    assert_eq!(pasted["follows_none"], json!([]), "{pasted}");
    let now = ops(&doc, &json!(1));
    assert_eq!(
        names(&now)[1..5],
        ["Rough", "Rest (2)", "Clear (2)", "Carve"]
    );
    assert_eq!(follows(&now[2]), &now[1]["id"]);
    assert_eq!(follows(&now[3]), &now[4]["id"]);
    assert!(!facings.contains(&now[1]["id"]));
}

/// What a toolpath pattern picks (mitcad#7227) is kept by a copy of the
/// setup in its design; in another one it comes in the numbers it was, or,
/// not found, is told of.
#[test]
fn a_setup_s_patterns_bring_their_picks_as_numbers_into_another_design() {
    let mut from = job();
    let made = ops(&from, &json!(1));
    let id = |name: &str| named(&made, name)["id"].clone();
    let axis = json!({"at": {"point": [60.0, 15.0, 0.0]}});
    let slanted = json!({"at": {"sketch": "F5", "curve": "c3"}});
    command(
        &mut from,
        json!([
            {"cmd": "add_feature", "def":
                {"type": "sketch", "plane": "xy", "entities": [
                    {"id": "p1", "type": "point", "at": [0, 100]},
                    {"id": "p2", "type": "point", "at": [30, 140]},
                    {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}},
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
                {"name": "Row", "operations": [id("Rough"), id("Rest")],
                 "kind": {"type": "linear", "direction": slanted, "spacing": 50}},
                {"name": "Ring", "operations": [id("Clear"), id("Carve")],
                 "kind": {"type": "circular", "axis": axis, "count": 3}}]}},
        ]),
    );
    let here = command(&mut from, json!({"cmd": "cam_setup_paste", "setup": 1}));
    let copy = setup(&from, &here["setup"]);
    assert_eq!(copy["patterns"][0]["kind"]["direction"], slanted);
    assert_eq!(copy["patterns"][1]["kind"]["axis"], axis);

    let paste = |copied: &Value| {
        let mut doc = block();
        let pasted = command(
            &mut doc,
            json!({"cmd": "cam_setup_paste", "copied": copied, "machine": router()}),
        );
        let patterns = setup(&doc, &pasted["setup"])["patterns"].clone();
        (pasted, patterns)
    };
    let close = |found: &Value, expected: [f64; 2]| {
        let near = |k: usize| (found[k].as_f64().unwrap() - expected[k]).abs() < 1e-9;
        assert!(near(0) && near(1), "{found}, not {expected:?}");
    };
    let mut copied = setup(&from, &json!(1));
    let center: [f64; 2] = serde_json::from_value(copied["patterns"][1]["center"].clone()).unwrap();
    let (pasted, patterns) = paste(&copied);
    assert_eq!(pasted["patterns_left_out"], json!([]), "{pasted}");
    assert_eq!(pasted["needs_picks"], json!(["Rough", "Rest", "Carve"]));
    close(&patterns[0]["kind"]["direction"], [0.6, 0.8]);
    close(&patterns[1]["kind"]["axis"], center);

    // Neither was found in the other design.
    for pattern in copied["patterns"].as_array_mut().unwrap() {
        let row = pattern.as_object_mut().unwrap();
        for worked_out in ["directions", "center"] {
            row.remove(worked_out);
        }
        row.insert("error".to_owned(), json!("cannot be found"));
    }
    let (pasted, patterns) = paste(&copied);
    assert_eq!(pasted["patterns_left_out"], json!(["Ring"]), "{pasted}");
    assert_eq!(
        pasted["needs_picks"],
        json!(["Rough", "Rest", "Carve", "Row"])
    );
    assert_eq!(patterns.as_array().unwrap().len(), 1, "{patterns}");
    close(&patterns[0]["kind"]["direction"], [1.0, 0.0]);
}

#[test]
fn a_setup_of_another_design_brings_its_patterns_and_manual_code() {
    let mut from = job();
    command(
        &mut from,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
            "name": "Plate", "bodies": ["F2.b0"], "placement": [100, 50, -40], "notes": "Clamp low"}}),
    );
    let mut copied = setup(&from, &json!(1));
    // An operation on a Router Edge of that design, between the others, and
    // manual G-code after it.
    let edge = json!({"id": 9, "name": "Edge", "tool": 1,
                      "kind": {"type": "router_edge", "feature": "F9"}});
    copied["operations"]
        .as_array_mut()
        .unwrap()
        .insert(2, edge.clone());
    copied["manual_code"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "Turn", "after": 9, "text": "M0"}));

    // A design with no machine: it comes along, in the same undo step.
    let mut doc = block();
    let depth = doc.undo_depth();
    let pasted = command(
        &mut doc,
        json!({"cmd": "cam_setup_paste", "copied": copied, "machine": router()}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(pasted["left_out"], json!(["Edge"]), "{pasted}");
    assert_eq!(pasted["follows_none"], json!([]), "{pasted}");
    assert_eq!(pasted["needs_picks"], json!(["Rough", "Rest", "Carve"]));
    let copy = setup(&doc, &pasted["setup"]);
    assert_eq!(copy["name"], json!("Plate"));
    assert_eq!(copy["machine"], json!("router"));
    assert_eq!(copy["notes"], json!("Clamp low"));
    assert!(copy.get("bodies").is_none(), "{copy}");
    assert!(copy.get("placement").is_none(), "{copy}");
    let made = ops(&doc, &pasted["setup"]);
    assert_eq!(names(&made), ["Rough", "Rest", "Clear", "Carve"]);
    assert_eq!(follows(&made[1]), &made[0]["id"]);
    assert_eq!(follows(&made[2]), &made[3]["id"]);
    assert_eq!(
        copy["patterns"][0]["operations"],
        json!([made[0]["id"], made[1]["id"]])
    );
    // The code after the operation left out follows the one before it.
    let after: Vec<&Value> = copy["manual_code"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["after"])
        .collect();
    assert_eq!(after, [&Value::Null, &made[3]["id"], &made[1]["id"]]);
    // Its picks made again, it generates.
    for (op, sketch) in [(0, "F3"), (1, "F3"), (3, "F4")] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": made[op]["id"],
                   "changes": {"inputs": area(sketch)}}),
        );
    }
    assert_eq!(failures(&mut doc, &pasted["setup"]), Vec::<String>::new());

    // Nothing but operations on Router Edges: refused in words.
    let depth = doc.undo_depth();
    let why = refusal(
        &mut doc,
        json!({"cmd": "cam_operations_paste", "setup": pasted["setup"], "copied": [edge]}),
    );
    assert!(why.contains("there is nothing to paste here"), "{why}");
    let why = refusal(
        &mut doc,
        json!({"cmd": "cam_operations_paste", "setup": pasted["setup"]}),
    );
    assert!(why.contains("give operations of this design"), "{why}");
    let why = refusal(&mut doc, json!({"cmd": "cam_setup_paste"}));
    assert!(why.contains("give a setup of this design"), "{why}");
    assert_eq!(doc.undo_depth(), depth);
}

/// The points a Contour's tabs and entries were picked at are of its own
/// design.
#[test]
fn picked_tabs_and_entries_stay_in_their_design() {
    let mut from = block_with_setup();
    let point = |x: i32| json!({"kind": "point", "at": {"point": [x, 0, 10]}});
    add(
        &mut from,
        1,
        json!({"name": "Outside", "kind": {"type": "contour", "side": "outside"}, "tool": 1,
               "inputs": area("F1"), "depths": {"bottom": -10}, "stock_to_leave": 0.25,
               "tabs": {"positions": [point(10), point(30)], "width": 4, "height": 1},
               "entry_positions": [point(20)]}),
    );
    let mut doc = block_with_setup();
    let pasted = command(
        &mut doc,
        json!({"cmd": "cam_operations_paste", "setup": 1, "copied": ops(&from, &json!(1))}),
    );
    assert_eq!(pasted["needs_picks"], json!(["Outside"]), "{pasted}");
    assert_eq!(pasted["needs_tabs"], json!(["Outside"]), "{pasted}");
    let made = ops(&doc, &json!(1))[0].clone();
    for left in ["inputs", "tabs", "entry_positions"] {
        assert!(made.get(left).is_none(), "{left}: {made}");
    }
    assert_eq!(made["stock_to_leave"], json!(0.25), "{made}");
}
