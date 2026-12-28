// SPDX-License-Identifier: MIT
//! CAM templates (idea C1): operations, or a whole setup, saved in the
//! user's library and put into another job. On the plate of
//! `holes_h1a_tests` (two Ø5 through holes, a Ø6 under a counterbore, a
//! Ø8 blind hole), with the router's 6 mm end mill (1) and 5 mm drill (2).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::cam::library::set_user_cam_library;
use mitcad_model::testing::{MockKernel, unique_temp_dir};

use super::super::refused;
use super::{command, plate_with, query, router};

const SMALL_A: &str = "F2:side0";

fn open_plate() -> Document<MockKernel> {
    let doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    doc
}

/// Facing (no picks), a drilling of every Ø5 hole by Same Diameter and a
/// drilling of a picked point (a hand pick).
fn job() -> Document<MockKernel> {
    let mut doc = open_plate();
    for operation in [
        json!({"name": "Face top", "kind": {"type": "facing"}, "tool": 1}),
        json!({"name": "Ø5 holes", "kind": {"type": "drill", "holes": {"mode": "same_diameter"}},
               "tool": 2, "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": SMALL_A}}],
               "depths": {"bottom": -11}}),
        json!({"name": "Dowel", "kind": {"type": "drill"}, "tool": 2,
               "inputs": [{"kind": "point", "at": {"point": [20, 20, 10]}}],
               "depths": {"bottom": -4}}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    doc
}

fn ops(doc: &Document<MockKernel>, setup: u32) -> Vec<Value> {
    query(doc, json!({"query": "cam_operations", "setup": setup}))["operations"]
        .as_array()
        .unwrap()
        .clone()
}

fn names(doc: &Document<MockKernel>, setup: u32) -> Vec<String> {
    ops(doc, setup)
        .iter()
        .map(|o| o["name"].as_str().unwrap().to_owned())
        .collect()
}

/// A plate with the router and a setup, but another stick-out on the end
/// mill and no drill.
fn other_machine_plate() -> Document<MockKernel> {
    let mut doc = open_plate();
    let mut machine = router();
    machine["tools"]["tools"] = json!([
        {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
         "flute_length": 18, "length": 20,
         "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
        {"number": 2, "name": "10 mm flat", "shape": {"kind": "flat"}, "diameter": 10,
         "flute_length": 22, "length": 30}
    ]);
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": machine}),
    );
    doc
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    crate::USER_LIBRARY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

#[test]
fn operations_save_as_a_template_and_go_into_another_job() {
    let _library = lock();
    let user = unique_temp_dir("cam-templates");
    set_user_cam_library(Some(user.clone()));
    let doc = job();
    let ids: Vec<Value> = ops(&doc, 1).iter().map(|o| o["id"].clone()).collect();

    // Saved: a file of its own, the design unchanged, nothing of the part
    // in it.
    let (before, depth) = (doc.to_json(), doc.undo_depth());
    let mut doc = doc;
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": " Plate holes ", "description": "Face, drill",
               "operations": ids}),
    );
    assert_eq!((doc.to_json(), doc.undo_depth()), (before, depth));
    assert_eq!(saved["name"], json!("Plate holes"), "{saved}");
    assert_eq!(saved["kind"], json!("operations"));
    assert_eq!(saved["version"], json!(1));
    assert_eq!(saved["needs_picks"], json!(["Dowel"]));
    let id = saved["id"].as_str().unwrap().to_owned();
    assert!(id.starts_with("m-"), "{id}");
    let file = user.join(format!("cam/templates/{id}.json"));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("F1.b0") && !text.contains(SMALL_A), "{text}");
    assert!(!text.contains("generated"), "{text}");
    let kept: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(kept["format"], json!("mitcad-cam-template"));
    assert_eq!(
        kept["operations"][1]["seeds"][0]["diameter"],
        json!(5.0),
        "{text}"
    );
    assert_eq!(kept["tools"].as_array().unwrap().len(), 2);

    // Listed, with its operations.
    let list = query(&doc, json!({"query": "cam_templates", "template": id}));
    assert_eq!(list["templates"][0]["name"], json!("Plate holes"));
    let picks: Vec<&Value> = list["template"]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| &o["picks"])
        .collect();
    assert_eq!(
        picks,
        [&json!("none"), &json!("holes"), &json!("needs_picks")]
    );

    // The same name again is refused; a replace of an old version too.
    let why = refused(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "plate HOLES", "operations": [ids[0]]}),
    );
    assert!(why.contains("replace it"), "{why}");
    let why = refused(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "Plate holes", "operations": [ids[0]],
               "replace": id, "version": 5}),
    );
    assert!(why.contains("changed elsewhere"), "{why}");
    let replaced = command(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "Plate holes", "operations": ids,
               "replace": id, "version": 1}),
    );
    assert_eq!(replaced["version"], json!(2));

    // Into another job with the same machine: the same tools, no question;
    // the Ø5 holes found again, the hand pick left to the user.
    let mut other = open_plate();
    let plan = query(
        &other,
        json!({"query": "cam_template_plan", "template": id, "setup": 1}),
    );
    assert_eq!(plan["tools"][0]["same"], json!(1), "{plan}");
    assert_eq!(plan["tools"][1]["same"], json!(2), "{plan}");
    assert_eq!(plan["operations"][1]["holes_found"], json!(1), "{plan}");
    let depth = other.undo_depth();
    let inserted = command(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": id, "setup": 1}),
    );
    assert_eq!(other.undo_depth(), depth + 1);
    assert_eq!(inserted["needs_picks"], json!(["Dowel"]), "{inserted}");
    assert_eq!(inserted["tools_added"], json!([]));
    assert_eq!(names(&other, 1), ["Face top", "Ø5 holes", "Dowel"]);
    let drilled = query(
        &other,
        json!({"query": "cam_holes", "setup": 1, "operation": inserted["operations"][1]}),
    )["drilled"]
        .clone();
    assert_eq!(drilled, json!({"picked": [1], "added": [2]}));
    assert!(
        ops(&other, 1)[2].get("inputs").is_none(),
        "{:?}",
        ops(&other, 1)[2]
    );

    // Again, after the first operation: in their order there, with free
    // names.
    let first = inserted["operations"][0].clone();
    command(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": id, "setup": 1, "index": 1}),
    );
    assert_eq!(
        names(&other, 1)[..4],
        ["Face top", "Face top (2)", "Ø5 holes (2)", "Dowel (2)"]
    );
    assert_eq!(ops(&other, 1)[0]["id"], first);

    // One undo step each.
    command(&mut other, json!({"cmd": "undo"}));
    command(&mut other, json!({"cmd": "undo"}));
    assert!(ops(&other, 1).is_empty());

    // Deleted.
    command(
        &mut other,
        json!({"cmd": "cam_template_delete", "template": id}),
    );
    assert!(!file.exists());
    set_user_cam_library(None);
}

#[test]
fn a_tool_the_machine_has_not_got_is_asked_for() {
    let _library = lock();
    let user = unique_temp_dir("cam-templates-tools");
    set_user_cam_library(Some(user.clone()));
    let mut doc = job();
    let ids: Vec<Value> = ops(&doc, 1).iter().map(|o| o["id"].clone()).collect();
    let id = command(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "Plate", "operations": ids}),
    )["id"]
        .clone();

    let mut other = other_machine_plate();
    // The end mill sticks out 20 here, 25 in the template: not the same
    // tool. The drill is not there at all.
    let plan = query(
        &other,
        json!({"query": "cam_template_plan", "template": id, "setup": 1}),
    );
    let mill = &plan["tools"][0];
    assert!(mill.get("same").is_none(), "{plan}");
    assert_eq!(mill["closest"][0]["number"], json!(1), "{plan}");
    // In words the application shows in the design's unit (mitcad#6648).
    let words = mill["closest"][0]["words"].as_str().unwrap();
    assert!(
        words.starts_with("T1 Ø") && words.contains(" mm flutes, 20 mm out"),
        "{words}"
    );
    let warnings = mill["closest"][0]["warnings"].to_string();
    assert!(warnings.contains("sticks out 20 mm"), "{warnings}");
    assert_eq!(mill["make_number"], json!(3), "{plan}");
    assert_eq!(plan["tools"][1]["make_number"], json!(4), "{plan}");

    // Never by itself: refused until asked.
    let why = refused(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": id, "setup": 1}),
    );
    assert!(
        why.contains("make it, use one of the machine's tools"),
        "{why}"
    );

    // The end mill: use T1; the drill: made as it is, as T4, as the plan
    // said (2 is taken, 3 was the end mill's had it been made).
    let inserted = command(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": id, "setup": 1,
               "tools": [{"tool": 1, "choice": {"use": 1}}, {"tool": 2, "choice": "make"}]}),
    );
    assert_eq!(inserted["tools_added"], json!([4]), "{inserted}");
    let tools: Vec<Value> = ops(&other, 1).iter().map(|o| o["tool"].clone()).collect();
    assert_eq!(tools, [json!(1), json!(4), json!(4)]);
    let machines = query(&other, json!({"query": "cam_machines"}));
    let made = machines["machines"][0]["tools"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["number"] == json!(4))
        .unwrap()
        .clone();
    assert_eq!(made["diameter"], json!(5.0));
    assert_eq!(made["length"], json!(25.0));

    // Again: the drill made is the same tool now, never added twice; the
    // drillings left out on request.
    let again = command(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": id, "setup": 1,
               "tools": [{"tool": 1, "choice": "leave"}]}),
    );
    assert_eq!(again["tools_added"], json!([]), "{again}");
    assert_eq!(again["left_out"], json!(["Face top"]));
    assert_eq!(names(&other, 1).len(), 5);
    set_user_cam_library(None);
}

#[test]
fn a_whole_setup_makes_a_new_setup_with_its_machine() {
    let _library = lock();
    let user = unique_temp_dir("cam-templates-setup");
    set_user_cam_library(Some(user.clone()));
    let mut doc = job();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1,
               "changes": {"name": "Op 1 plate", "safe_height": 25, "clamp_height": 30}}),
    );
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "Plate setup", "setup": 1}),
    );
    assert_eq!(saved["kind"], json!("setup"), "{saved}");
    let id = saved["id"].clone();

    // A design without the machine: it comes along with its tools.
    let mut other = open_plate();
    command(&mut other, json!({"cmd": "cam_setup_delete", "setup": 1}));
    command(
        &mut other,
        json!({"cmd": "cam_machine_delete", "machine": "router"}),
    );
    let why = refused(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": id, "setup": 1}),
    );
    assert!(
        why.contains("makes a new setup") || why.contains("setup"),
        "{why}"
    );
    let inserted = command(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": id}),
    );
    assert_eq!(inserted["machine_added"], json!(true), "{inserted}");
    let setup = inserted["setup"].as_u64().unwrap() as u32;
    let setups = query(&other, json!({"query": "cam_setups"}))["setups"].clone();
    let made = setups
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == json!(setup))
        .unwrap()
        .clone();
    assert_eq!(made["name"], json!("Op 1 plate"));
    assert_eq!(made["machine"], json!("router"));
    assert_eq!(made["clamp_height"], json!(30.0));
    assert_eq!(names(&other, setup), ["Face top", "Ø5 holes", "Dowel"]);
    set_user_cam_library(None);
}

/// A setup's template names nothing of its design: a picked axis its
/// pattern goes round is kept in numbers (mitcad#7227).
#[test]
fn a_setup_s_template_keeps_a_picked_axis_in_numbers() {
    let _library = lock();
    let user = unique_temp_dir("cam-templates-pattern");
    set_user_cam_library(Some(user.clone()));
    let mut doc = job();
    let face = ops(&doc, 1)[0]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
            {"name": "Ring", "operations": [face], "kind":
                {"type": "circular", "axis": {"at": {"point": [150, 20, 0]}}, "count": 3}}]}}),
    );
    let row = |doc: &Document<MockKernel>, setup: &Value| {
        query(doc, json!({"query": "cam_setups"}))["setups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == *setup)
            .unwrap()["patterns"][0]
            .clone()
    };
    let center = row(&doc, &json!(1))["center"].clone();
    assert!(center.is_array(), "{}", row(&doc, &json!(1)));
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "Ring", "setup": 1}),
    );
    assert_eq!(saved["patterns_left_out"], json!([]), "{saved}");
    let inserted = command(
        &mut doc,
        json!({"cmd": "cam_template_insert", "template": saved["id"]}),
    );
    let kept = row(&doc, &inserted["setup"]);
    assert_eq!(kept["kind"]["axis"], center, "{kept}");
    assert_eq!(kept["kind"]["count"], json!(3));
    set_user_cam_library(None);
}

/// Into the job it came from: the operations and the setup take the next
/// free names, as Duplicate gives them.
#[test]
fn inserted_into_its_own_job_it_takes_free_names() {
    let _library = lock();
    let user = unique_temp_dir("cam-templates-names");
    set_user_cam_library(Some(user.clone()));
    let mut doc = job();
    let face = ops(&doc, 1)[0]["id"].clone();
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "Face", "operations": [face]}),
    );
    let setup = command(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "Whole", "setup": 1}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_template_insert", "template": saved["id"], "setup": 1}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_template_insert", "template": saved["id"], "setup": 1}),
    );
    assert_eq!(
        names(&doc, 1),
        [
            "Face top",
            "Ø5 holes",
            "Dowel",
            "Face top (2)",
            "Face top (3)"
        ]
    );
    let inserted = command(
        &mut doc,
        json!({"cmd": "cam_template_insert", "template": setup["id"]}),
    );
    let setups = query(&doc, json!({"query": "cam_setups"}))["setups"].clone();
    let made = setups
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == inserted["setup"])
        .unwrap()
        .clone();
    assert_eq!(made["name"], json!("Setup 2"), "{setups}");
    let new = inserted["setup"].as_u64().unwrap() as u32;
    assert_eq!(names(&doc, new)[0], "Face top (4)");
}

/// A Rest operation's larger tool comes along, and takes the number its
/// tool is given in the job: made, or one of the machine's used.
#[test]
fn a_rest_operations_larger_tool_follows_its_new_number() {
    let _library = lock();
    let user = unique_temp_dir("cam-templates-rest");
    set_user_cam_library(Some(user.clone()));
    let mut doc = open_plate();
    let mut machine = router();
    machine["tools"]["tools"].as_array_mut().unwrap().push(
        json!({"number": 3, "name": "3 mm flat end mill", "shape": {"kind": "flat"},
                     "diameter": 3, "flute_length": 10, "length": 25,
                     "cutting": {"spindle_rpm": 20000, "feed": 600, "plunge_feed": 200}}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": machine}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation":
               {"name": "Corners", "kind": {"type": "rest", "from_tool": 1}, "tool": 3}}),
    );
    let rest = added["operation"].clone();
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "Corners", "operations": [rest]}),
    );
    let id = saved["id"].clone();
    let file: Value = serde_json::from_str(
        &std::fs::read_to_string(user.join(format!("cam/templates/{}.json", id.as_str().unwrap())))
            .unwrap(),
    )
    .unwrap();
    let mut kept: Vec<u64> = file["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["number"].as_u64().unwrap())
        .collect();
    kept.sort_unstable();
    assert_eq!(kept, [1, 3], "the larger tool is kept too: {file}");

    // Another machine: its T1 sticks out another length, it has no 3 mm.
    // Both made: the larger as T4 (1 and 2 are taken, 3 is the small
    // one's), and the Rest names it.
    let insert = |answers: Value| {
        let mut other = other_machine_plate();
        let inserted = command(
            &mut other,
            json!({"cmd": "cam_template_insert", "template": id, "setup": 1, "tools": answers}),
        );
        let op = ops(&other, 1)
            .into_iter()
            .find(|o| o["id"] == inserted["operations"][0])
            .unwrap();
        (
            op["tool"].clone(),
            op["kind"]["from_tool"].clone(),
            inserted,
        )
    };
    let (tool, from, inserted) = insert(json!([
        {"tool": 1, "choice": "make"}, {"tool": 3, "choice": "make"}
    ]));
    assert_eq!((tool, from), (json!(3), json!(4)), "{inserted}");
    assert_eq!(inserted["tools_added"], json!([3, 4]), "{inserted}");
    // The machine's 10 mm used as the larger tool: the Rest names T2.
    let (tool, from, _) = insert(json!([
        {"tool": 1, "choice": {"use": 2}}, {"tool": 3, "choice": "make"}
    ]));
    assert_eq!((tool, from), (json!(3), json!(2)));
    // The larger tool left out: the Rest goes too (from no tool it would
    // rest after the setup's operations, another cut); alone in the
    // template, nothing is left to insert.
    let mut other = other_machine_plate();
    let why = refused(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": id, "setup": 1,
               "tools": [{"tool": 1, "choice": "leave"}, {"tool": 3, "choice": "make"}]}),
    );
    assert!(why.contains("left out"), "{why}");
    // With a facing on the larger tool's machine: the facing goes in, the
    // Rest and the 3 mm made only for it do not.
    let mut doc = doc;
    let facing = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation":
               {"name": "Face", "kind": {"type": "facing"}, "tool": 2}}),
    )["operation"]
        .clone();
    let both = command(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "Face and corners",
               "operations": [facing, rest]}),
    )["id"]
        .clone();
    let mut other = other_machine_plate();
    let inserted = command(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": both, "setup": 1,
               "tools": [{"tool": 1, "choice": "leave"}, {"tool": 2, "choice": {"use": 2}},
                         {"tool": 3, "choice": "make"}]}),
    );
    assert_eq!(inserted["left_out"], json!(["Corners"]), "{inserted}");
    assert_eq!(inserted["tools_added"], json!([]), "{inserted}");
    let machines = query(&other, json!({"query": "cam_machines"}));
    let numbers: Vec<&Value> = machines["machines"][0]["tools"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["number"])
        .collect();
    assert_eq!(numbers, [&json!(1), &json!(2)], "{machines}");
}

/// An Adaptive Clearing's Rest Machining after a chosen operation follows
/// that operation's copy, and is chosen again where the template has not got
/// it; picked predrill positions stay in the job they were picked in.
#[test]
fn an_adaptive_rest_follows_the_copy_of_its_operation() {
    let _library = lock();
    let user = unique_temp_dir("cam-templates-adaptive-rest");
    set_user_cam_library(Some(user.clone()));
    let mut doc = open_plate();
    let mut add = |operation: Value| {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        )["operation"]
            .clone()
    };
    let rough = add(
        json!({"name": "Rough", "kind": {"type": "adaptive"}, "tool": 1,
                           "inputs": [{"kind": "stock"}], "depths": {"bottom": -2}}),
    );
    let rest = add(
        json!({"name": "Left", "tool": 1, "inputs": [{"kind": "stock"}],
                          "kind": {"type": "adaptive",
                                   "rest": {"kind": "operation", "operation": rough}},
                          "depths": {"bottom": -4},
                          "predrill_positions": [{"kind": "point", "at": {"point": [20, 20, 10]}}]}),
    );
    let mut insert = |operations: Value, name: &str| {
        let saved = command(
            &mut doc,
            json!({"cmd": "cam_template_save", "name": name, "operations": operations}),
        );
        let inserted = command(
            &mut doc,
            json!({"cmd": "cam_template_insert", "template": saved["id"], "setup": 1}),
        );
        let made = ops(&doc, 1).last().unwrap().clone();
        (inserted, made)
    };
    let (inserted, made) = insert(json!([rough, rest]), "Both");
    let copy = &inserted["operations"][0];
    assert_ne!(*copy, rough, "{inserted}");
    assert_eq!(made["id"], inserted["operations"][1], "{made}");
    assert_eq!(made["kind"]["rest"]["operation"], *copy, "{made}");
    assert!(made.get("predrill_positions").is_none(), "{made}");
    assert_eq!(inserted["needs_picks"], json!([made["name"]]), "{inserted}");

    let (inserted, made) = insert(json!([rest]), "Alone");
    assert_eq!(made["kind"]["rest"]["kind"], json!("operation"), "{made}");
    assert!(made["kind"]["rest"]["operation"].is_null(), "{made}");
    assert_eq!(inserted["needs_picks"], json!([made["name"]]), "{inserted}");
}

/// What a setup's template brings in as G-code typed by somebody is in the
/// plan shown before the insert: its manual blocks, the tool change lines
/// of a machine that comes along, and a tapping's Already Drilled.
#[test]
fn the_plan_names_the_g_code_a_setup_s_template_brings() {
    let _library = lock();
    let user = unique_temp_dir("cam-templates-code");
    set_user_cam_library(Some(user));
    let mut doc = open_plate();
    let mut machine = router();
    machine["machine"]["controller"] = json!("linuxcnc");
    machine["machine"]["spindle"]["min_rpm"] = json!(100);
    machine["machine"]["tool_changer"] = json!({"kind": "macro", "safe_z": -5,
        "slots": [{"tool": 1, "position": [10, 20, -60]}],
        "unload": ["G53 G0 Z{safe_z}", "M64 P0"], "load": ["M65 P0"]});
    machine["tools"]["tools"]
        .as_array_mut()
        .unwrap()
        .push(json!(
        {"number": 3, "shape": {"kind": "tap", "pitch": 1}, "diameter": 6,
         "flute_length": 15, "length": 30,
         "cutting": {"spindle_rpm": 300, "feed": 300, "plunge_feed": 300}}));
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": machine}),
    );
    let mut ids = Vec::new();
    for operation in [
        json!({"name": "Face top", "kind": {"type": "facing"}, "tool": 1}),
        json!({"name": "Threads", "kind": {"type": "drill", "already_drilled": true}, "tool": 3,
               "inputs": [{"kind": "point", "at": {"point": [20, 20, 10]}}],
               "depths": {"bottom": -4}}),
    ] {
        let added = command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
        ids.push(added["operation"].clone());
    }
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"manual_code": [
            {"name": "Air on", "text": "M8\n"},
            {"name": "Chips", "after": ids[0], "text": "G4 P2\nM9"}]}}),
    );
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "With code", "setup": 1}),
    );
    let ask = json!({"query": "cam_template_plan", "template": saved["id"]});
    // Into its own job: the machine is there, with its own lines.
    let plan = query(&doc, ask.clone());
    let manual = json!([
        {"name": "Air on", "after": null, "lines": ["M8"]},
        {"name": "Chips", "after": "Face top", "lines": ["G4 P2", "M9"]}]);
    assert_eq!(plan["manual_code"], manual, "{plan}");
    assert!(plan["tool_change"].is_null(), "{plan}");
    assert!(
        plan["operations"][0].get("already_drilled").is_none(),
        "{plan}"
    );
    assert_eq!(
        plan["operations"][1]["already_drilled"],
        json!(true),
        "{plan}"
    );
    // Into a design without the machine: it comes along with its lines.
    let plan = query(&Document::new(MockKernel::default()), ask);
    assert_eq!(plan["machine_added"], json!(true), "{plan}");
    assert_eq!(plan["manual_code"], manual, "{plan}");
    assert_eq!(
        plan["tool_change"],
        json!({"unload": ["G53 G0 Z{safe_z}", "M64 P0"], "load": ["M65 P0"]}),
        "{plan}"
    );
    set_user_cam_library(None);
}

/// A V-Carve Clearance clears for the V-Carve put in with it, which comes
/// after it, whatever numbers the job's operations have; put in alone, its
/// V-Carve is chosen again (mitcad#6618).
#[test]
fn a_v_carve_clearance_clears_for_the_v_carve_put_in_with_it() {
    let _library = lock();
    let user = unique_temp_dir("cam-templates-v-carve");
    set_user_cam_library(Some(user.clone()));
    let engraving = || {
        let mut doc = open_plate();
        let mut machine = router();
        machine["tools"]["tools"].as_array_mut().unwrap().push(
            json!({"number": 3, "name": "90 degree engraver", "diameter": 6,
                   "shape": {"kind": "engraver", "angle": 90, "tip_diameter": 0},
                   "flute_length": 6, "length": 25,
                   "cutting": {"spindle_rpm": 18000, "feed": 800, "plunge_feed": 200}}),
        );
        command(
            &mut doc,
            json!({"cmd": "cam_machine_put", "machine": machine}),
        );
        doc
    };
    let add = |doc: &mut Document<MockKernel>, index: usize, operation: Value| {
        command(
            doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "index": index, "operation": operation}),
        )["operation"]
            .clone()
    };
    let mut doc = engraving();
    let carve = add(
        &mut doc,
        0,
        json!({"name": "Carve", "kind": {"type": "v_carve", "flat_depth": 1}, "tool": 3}),
    );
    let clear = add(
        &mut doc,
        0,
        json!({"name": "Clear", "tool": 1, "kind": {"type": "v_carve_clearance", "v_carve": carve}}),
    );
    let mut save = |name: &str, operations: Value| {
        command(
            &mut doc,
            json!({"cmd": "cam_template_save", "name": name, "operations": operations}),
        )["id"]
            .clone()
    };
    let both = save("Both", json!([clear, carve]));
    let alone = save("Alone", json!([clear]));

    // A job whose operation has the number the V-Carve had.
    let mut other = engraving();
    let facing = add(
        &mut other,
        0,
        json!({"kind": {"type": "facing"}, "tool": 1}),
    );
    assert_eq!(facing, carve);
    let inserted = command(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": both, "setup": 1}),
    );
    assert_eq!(inserted["needs_picks"], json!([]), "{inserted}");
    let made = ops(&other, 1);
    assert_eq!(names(&other, 1)[1..], ["Clear", "Carve"]);
    assert_ne!(made[2]["id"], carve);
    assert_eq!(made[1]["kind"]["v_carve"], made[2]["id"], "{made:?}");

    let inserted = command(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": alone, "setup": 1}),
    );
    assert_eq!(inserted["needs_picks"], json!(["Clear (2)"]), "{inserted}");
    assert!(ops(&other, 1)[3]["kind"]["v_carve"].is_null());
    set_user_cam_library(None);
}
