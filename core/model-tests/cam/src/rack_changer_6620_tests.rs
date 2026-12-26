// SPDX-License-Identifier: MIT
//! A rack changer's own moves checked before Post Process and in Simulate
//! (mitcad#6620, docs/cam.md "Tool changers"): lines that pass through a
//! fixture hold the program with the change's words, at the start of the
//! operation the change is for; with the fixture moved away it is written;
//! a controller's changer posts as before and says nothing of it; what
//! cannot be checked (no place on the machine, a line the check does not
//! follow) is said and never counted as checked, and so are the changes
//! with a move from where the program does not say the spindle is, the
//! first one's always (mitcad#6865), and a T line among the changer's own
//! where the controller changes the tool on T alone (mitcad#6883). On the
//! mock kernel's box (40 x 30 x 10), as `post_gate_h8_tests.rs`.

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

/// Tool 1's slot and tool 3's at the back of the table; the spindle goes
/// to the rack with its gauge line at machine Z -5.
fn rack() -> Value {
    json!({"kind": "macro", "safe_z": -5,
           "slots": [{"tool": 1, "position": [320, 400, -120]},
                     {"tool": 3, "position": [420, 400, -120]}],
           "unload": ["G53 G0 Z{safe_z}", "G53 G0 X{x} Y{y}", "G53 G1 Z{z} F500",
                      "M64 P0", "G53 G0 Z{safe_z}"],
           "load": ["G53 G0 X{x} Y{y}", "G53 G1 Z{z} F500", "M65 P0", "G53 G0 Z{safe_z}"]})
}

fn machine(changer: Value) -> Value {
    json!({"cmd": "cam_machine_put", "machine": {
    "id": "mill",
    "machine": {"name": "Mill", "controller": "linuxcnc",
        "travel": {"min": [0, 0, -300], "max": [600, 450, 0]},
        "spindle": {"min_rpm": 100, "max_rpm": 10000, "spin_up_seconds": 2,
                    "nose_diameter": 60, "nose_length": 80},
        "max_feed": 6000, "rapid_feed": 6000,
        "tool_changer": changer},
    "tools": {"tools": [
        {"number": 1, "name": "10 mm end mill", "shape": {"kind": "flat"}, "diameter": 10,
         "flute_length": 25, "length": 40,
         "cutting": {"spindle_rpm": 8000, "feed": 1000, "plunge_feed": 300}},
        {"number": 3, "name": "6 mm end mill", "shape": {"kind": "flat"}, "diameter": 6,
         "flute_length": 15, "length": 30,
         "cutting": {"spindle_rpm": 9000, "feed": 800, "plunge_feed": 200}}
    ]}}})
}

/// A wall 240 x 20, 130 high, its near side at `y`.
fn wall(y: f64) -> Value {
    json!({"type": "box", "plane": "xy", "corner": [-100, y],
           "length": 240, "width": 20, "height": 130, "operation": "new_body"})
}

/// The part at (300, 200, -150) on the machine, faced to its top with T1
/// and again with T3; between it and the rack a fixture higher than the
/// tools go to the rack at.
fn part(changer: Value) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": wall(100.0)},
            machine(changer),
            {"cmd": "cam_setup_add", "setup": {"machine": "mill", "bodies": ["F1.b0"],
                "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 1}}},
            {"cmd": "cam_setup_edit", "setup": 1,
             "changes": {"fixtures": ["F2.b0"], "placement": [300, 200, -150]}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 1, "depths": {"bottom": -1}}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "facing"}, "tool": 3, "depths": {"bottom": -1}}},
        ]),
    );
    doc
}

fn post(doc: &Document<MockKernel>, asked: Value) -> Value {
    let mut whole = json!({"query": "cam_post", "setup": 1});
    for (key, value) in asked.as_object().unwrap() {
        whole[key] = value.clone();
    }
    query(doc, whole)
}

fn simulate(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_playback", "setup": 1}))
}

fn messages(problems: &Value) -> Vec<String> {
    problems
        .as_array()
        .unwrap_or_else(|| panic!("no problems: {problems}"))
        .iter()
        .map(|p| p["message"].as_str().unwrap().to_owned())
        .collect()
}

/// What is said of the first change, whose way to the rack starts before
/// the program gives X and Y.
const FIRST_WAY: &str = "Not all of the tool changer's moves before Facing 1 were checked: where \
                         the spindle is at the start of the program is not known.";

/// The contact of tool 1 on its way back to the rack.
fn contact(doc: &Document<MockKernel>) -> String {
    let fixtures = query(doc, json!({"query": "cam_fixtures", "setup": 1}));
    let name = fixtures["fixtures"][0]["name"].as_str().unwrap();
    format!("The tool change before Facing 2: the cutter runs into the fixture {name}.")
}

#[test]
fn a_rack_changer_through_a_fixture_holds_the_program_until_it_is_moved_away() {
    let mut doc = part(rack());
    let hit = contact(&doc);
    let posted = post(&doc, json!({"check": true}));
    assert_eq!(posted["blocked"], json!(true), "{posted}");
    assert!(posted.get("text").is_none(), "{posted}");
    assert_eq!(posted["spatial_checks_skipped"], json!(false), "{posted}");
    // Beside the contacts: the one change with a move not checked.
    assert_eq!(
        posted["tool_changes_not_checked"],
        json!(FIRST_WAY),
        "{posted}"
    );
    let checks = posted["checks"].as_array().unwrap();
    assert!(
        checks.iter().all(|c| c["kind"] == json!("tool_change")),
        "{posted}"
    );
    assert!(messages(&posted["checks"]).contains(&hit), "{posted}");

    // Simulate lists the same, at the start of the operation.
    let played = simulate(&doc);
    assert_eq!(played["problems"], posted["checks"]);
    assert_eq!(played["tool_changes_not_checked"], json!(FIRST_WAY));
    let second = &played["operations"][1];
    let found = checks.iter().find(|c| c["message"] == json!(hit)).unwrap();
    assert_eq!(found["operation"], second["id"]);
    assert_eq!(found["index"], second["first"]);
    assert_eq!(found["move"], json!(0));
    assert_eq!(found["change"], json!({"step": "unload", "line": 2}));

    // Posted in inches for another controller: that program's own lines.
    let other = post(
        &doc,
        json!({"check": true, "dialect": "grbl", "units": "inches"}),
    );
    assert_eq!(other["blocked"], json!(true), "{other}");
    assert_eq!(messages(&other["checks"]), messages(&posted["checks"]));

    // Written anyway: listed at the program's start.
    let anyway = post(&doc, json!({"write_anyway": true}));
    let text = anyway["text"].as_str().unwrap();
    assert!(text.contains("safety checks failed"), "{text}");
    assert!(
        text.contains("(- The tool change before Facing 2: "),
        "{text}"
    );

    // The fixture moved past the rack: written as without the check.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": wall(1000.0)}),
    );
    let clear = post(&doc, json!({"check": true}));
    assert!(clear.get("blocked").is_none(), "{clear}");
    assert!(clear.get("checks").is_none(), "{clear}");
    assert_eq!(clear["spatial_checks_skipped"], json!(false), "{clear}");
    assert_eq!(clear["text"], post(&doc, json!({}))["text"]);
    assert_eq!(simulate(&doc)["problems"], json!([]));
}

#[test]
fn a_controllers_changer_posts_and_simulates_as_before() {
    for kind in ["controller", "manual"] {
        let doc = part(json!({"kind": kind}));
        let plain = post(&doc, json!({}));
        let checked = post(&doc, json!({"check": true}));
        // The answer whole, its text too: nothing added, nothing held.
        assert_eq!(checked, plain, "{kind}");
        let played = simulate(&doc);
        assert_eq!(played["problems"], json!([]), "{kind}");
        for key in ["spatial_checks_skipped", "tool_changes_not_checked"] {
            assert!(checked.get(key).is_none(), "{kind}: {checked}");
            assert!(played.get(key).is_none(), "{kind}");
        }
    }
}

#[test]
fn without_a_place_on_the_machine_the_changers_moves_are_said_not_checked() {
    let mut doc = part(rack());
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"placement": null}}),
    );
    let why = json!(
        "The tool changer's moves were not checked: set the work zero's machine position in the \
         setup to check them."
    );
    let posted = post(&doc, json!({"check": true}));
    assert!(posted.get("blocked").is_none(), "{posted}");
    assert_eq!(posted["text"], post(&doc, json!({}))["text"]);
    let played = simulate(&doc);
    assert_eq!(played["problems"], json!([]));
    for answer in [&posted, &played] {
        assert_eq!(answer["spatial_checks_skipped"], json!(true));
        assert_eq!(answer["tool_changes_not_checked"], why);
    }
}

#[test]
fn a_changers_line_the_check_does_not_follow_is_said_and_holds_nothing() {
    let mut changer = rack();
    changer["load"][0] = json!("G53 G0 X#5221 Y{y}");
    let doc = part(changer);
    let posted = post(&doc, json!({"check": true}));
    assert!(posted.get("blocked").is_none(), "{posted}");
    assert_eq!(posted["spatial_checks_skipped"], json!(false), "{posted}");
    assert_eq!(
        posted["tool_changes_not_checked"],
        json!(
            "The tool changer's moves were not checked: A line uses parameters or expressions, \
             which the reader does not follow."
        )
    );
    assert_eq!(
        simulate(&doc)["tool_changes_not_checked"],
        posted["tool_changes_not_checked"]
    );
}

#[test]
fn a_change_from_where_the_program_does_not_say_is_said_and_holds_nothing() {
    let mut doc = part(rack());
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": wall(1000.0)}),
    );
    // Only the first change starts from an unknown position: the second is
    // checked whole, and not named.
    let posted = post(&doc, json!({"check": true}));
    let played = simulate(&doc);
    assert!(posted.get("blocked").is_none(), "{posted}");
    assert_eq!(posted["text"], post(&doc, json!({}))["text"]);
    assert_eq!(played["problems"], json!([]));
    for answer in [&posted, &played] {
        assert_eq!(answer["spatial_checks_skipped"], json!(false));
        assert_eq!(answer["tool_changes_not_checked"], json!(FIRST_WAY));
    }

    // Manual G-code between the two: the second one's way too, on a line
    // of its own, as its reason is another.
    let first = simulate(&doc)["operations"][0]["id"].clone();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"manual_code": [
            {"name": "Clamp change", "after": first, "text": "M0 (move the clamp)"}
        ]}}),
    );
    let both = format!(
        "{FIRST_WAY}\nNot all of the tool changer's moves before Facing 2 were checked: where \
         the spindle is after manual G-code is not known."
    );
    let posted = post(&doc, json!({"check": true}));
    let played = simulate(&doc);
    assert!(posted.get("blocked").is_none(), "{posted}");
    assert_eq!(posted["text"], post(&doc, json!({}))["text"]);
    assert_eq!(played["problems"], json!([]));
    for answer in [&posted, &played] {
        assert_eq!(answer["spatial_checks_skipped"], json!(false));
        assert_eq!(answer["tool_changes_not_checked"], json!(both));
    }
}

/// What is said of changes with a T line of the changer's own, on a
/// controller that changes the tool on it.
const TOOL_WORD: &str = "Not all of the tool changer's moves before Facing 1, Facing 2 were \
                         checked: where the spindle goes in a home move, a probing move, a tool \
                         change command or a subprogram is not known.";

#[test]
fn a_t_line_of_the_changers_is_said_not_checked_where_t_alone_changes_the_tool() {
    // The rack's load lines with `line` in them, on this controller, the
    // fixture out of the way.
    let with = |controller: &str, line: &str| {
        let mut changer = rack();
        changer["load"][2] = json!(line);
        let mut doc = part(changer.clone());
        let mut mill = machine(changer);
        mill["machine"]["machine"]["controller"] = json!(controller);
        command(&mut doc, mill);
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": "F2", "def": wall(1000.0)}),
        );
        doc
    };
    let said = |doc: &Document<MockKernel>, line: &str, wanted: &str| {
        let posted = post(doc, json!({"check": true}));
        let played = simulate(doc);
        // Written, and as without the check.
        assert!(posted.get("blocked").is_none(), "{posted}");
        assert_eq!(posted["text"], post(doc, json!({}))["text"]);
        let text = posted["text"].as_str().unwrap();
        assert!(text.contains(&format!("\n{line}\n")), "{text}");
        assert_eq!(played["problems"], json!([]));
        for answer in [&posted, &played] {
            assert_eq!(answer["spatial_checks_skipped"], json!(false));
            assert_eq!(answer["tool_changes_not_checked"], json!(wanted));
        }
    };
    let both = format!("{FIRST_WAY}\n{TOOL_WORD}");
    let mut doc = with("reprapfirmware", "T{tool}");
    said(&doc, "T3", &both);
    // No macro runs with P0, and LinuxCNC only gets the tool ready.
    said(&with("reprapfirmware", "T{tool} P0"), "T3 P0", FIRST_WAY);
    said(&with("linuxcnc", "T{tool}"), "T3", FIRST_WAY);

    // A post of the user's own, copied from the controller's: the same.
    let copy = query(
        &doc,
        json!({"query": "cam_my_post_template", "dialect": "reprapfirmware", "name": "Shop"}),
    );
    let put = command(
        &mut doc,
        json!({"cmd": "cam_my_post_put", "id": copy["id"], "post": copy["post"]}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1,
               "changes": {"dialect": put["controller"]}}),
    );
    said(&doc, "T3", &both);
}
