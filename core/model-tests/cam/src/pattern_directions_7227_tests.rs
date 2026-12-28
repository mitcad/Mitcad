// SPDX-License-Identifier: MIT
//! Toolpath patterns that follow the model (mitcad#7227): a direction by a
//! sketch line, an edge or a plane, copies round an axis (a cylinder's, a
//! point), quantities by expressions. The block of `machined()` (stock 40 x
//! 30 with its corner at the work zero, Facing, Pocket, Contour, Drill at
//! (20, 15)) with Contour 1 and Drill 1 in a pattern.

use mitcad_model::cam::operations_computed_on_this_thread as computed;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};

use super::*;

/// The block with `kind` for the pattern of Contour 1 and Drill 1, on
/// LinuxCNC (`more`: the pattern's other fields).
fn patterned(kind: Value, more: Value) -> Document<MockKernel> {
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1,
               "changes": {"dialect": "linuxcnc", "bodies": ["F2.b0"]}}),
    );
    let make = set(&doc, kind, more);
    command(&mut doc, make);
    doc
}

/// The command that gives the setup the pattern.
fn set(doc: &Document<MockKernel>, kind: Value, more: Value) -> Value {
    let ids: Vec<Value> = operations(doc)[2..4]
        .iter()
        .map(|o| o["id"].clone())
        .collect();
    let mut pattern = json!({"name": "Plates", "operations": ids, "kind": kind});
    for (key, value) in more.as_object().into_iter().flatten() {
        pattern[key] = value.clone();
    }
    json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [pattern]}})
}

fn pattern(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["patterns"][0].clone()
}

/// Each copy's number, shift and turn.
fn copies(doc: &Document<MockKernel>) -> Vec<(u64, [f64; 2], f64)> {
    let pattern = pattern(doc);
    let list = pattern["copies"]
        .as_array()
        .unwrap_or_else(|| panic!("{pattern}"));
    list.iter()
        .map(|c| {
            (
                c["number"].as_u64().unwrap(),
                [0, 1].map(|k| c["shift"][k].as_f64().unwrap()),
                c["turn"].as_f64().unwrap_or(0.0),
            )
        })
        .collect()
}

fn assert_copies(doc: &Document<MockKernel>, expected: &[(u64, [f64; 2], f64)]) {
    let found = copies(doc);
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (a, b) in found.iter().zip(expected) {
        assert!(
            a.0 == b.0
                && (0..2).all(|k| (a.1[k] - b.1[k]).abs() < 1e-6)
                && (a.2 - b.2).abs() < 1e-9,
            "{found:?}, not {expected:?}"
        );
    }
}

fn post_text(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn generate(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}));
}

fn parameter(doc: &mut Document<MockKernel>, name: &str, expression: &str) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "expression": expression, "unit": ""}),
    );
}

/// A sketch beside the block with a line from (0, 100) to `end`.
fn line_to(end: [f64; 2]) -> Value {
    json!({"type": "sketch", "plane": "xy", "entities": [
        {"id": "p1", "type": "point", "at": [0, 100]},
        {"id": "p2", "type": "point", "at": end},
        {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]})
}

/// Copies round the point (60, 15) of the design, 40 mm from the middle of
/// the stock.
fn round(count: Value, more: Value) -> Value {
    let mut kind =
        json!({"type": "circular", "axis": {"at": {"point": [60, 15, 0]}}, "count": count});
    for (key, value) in more.as_object().into_iter().flatten() {
        kind[key] = value.clone();
    }
    kind
}

#[test]
fn a_direction_by_a_sketch_line_turns_with_it_and_leaves_the_toolpaths() {
    let mut doc = machined();
    command(
        &mut doc,
        json!([
            {"cmd": "cam_setup_edit", "setup": 1,
             "changes": {"dialect": "linuxcnc", "bodies": ["F2.b0"]}},
            {"cmd": "add_feature", "def": line_to([30.0, 140.0])},
        ]),
    );
    let line = json!({"at": {"sketch": "F4", "curve": "c3"}});
    let make = set(
        &doc,
        json!({"type": "linear", "direction": line, "count": 2, "spacing": 50}),
        json!({}),
    );
    command(&mut doc, make);
    assert_eq!(pattern(&doc)["kind"]["direction"], line);
    assert_copies(&doc, &[(1, [0.0, 0.0], 0.0), (2, [30.0, 40.0], 0.0)]);
    generate(&mut doc);
    // Drill 1's hole at (20, 15) in copy 2.
    assert!(post_text(&doc).contains("X50 Y55"), "{}", post_text(&doc));

    // The line turned: the copies turn with it, no toolpath is made again.
    let at = computed();
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F4", "def": line_to([40.0, 130.0])}),
    );
    assert_copies(&doc, &[(1, [0.0, 0.0], 0.0), (2, [40.0, 30.0], 0.0)]);
    assert_eq!(states(&doc), ["up_to_date"; 4]);
    assert!(post_text(&doc).contains("X60 Y45"), "{}", post_text(&doc));
    assert_eq!(computed() - at, 0, "the copies are the program's alone");

    // The other way, and the spacing left out: the stock along the line, 40
    // x 0.8 and 30 x 0.6, and 10 mm.
    let mut other = line;
    other["flip"] = json!(true);
    let make = set(
        &doc,
        json!({"type": "linear", "direction": other, "count": 2}),
        json!({}),
    );
    command(&mut doc, make);
    assert_copies(&doc, &[(1, [0.0, 0.0], 0.0), (2, [-48.0, -36.0], 0.0)]);
}

/// The block with a second one, F4, whose top's first edge runs from (0,
/// 100) to `end`, giving the pattern its direction.
fn along_an_edge(end: [f64; 3]) -> (Document<MockKernel>, String) {
    let mut doc = machined();
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    let edge: EdgeName = "E{F4:side0|F4:top}".parse().unwrap();
    let edge = edge.to_string();
    kernel.edge_curves.borrow_mut().insert(
        edge.clone(),
        CurveGeometry::Line {
            start: [0.0, 100.0, 5.0],
            end,
        },
    );
    command(
        &mut doc,
        json!([
            {"cmd": "cam_setup_edit", "setup": 1,
             "changes": {"dialect": "linuxcnc", "bodies": ["F2.b0"]}},
            {"cmd": "add_feature", "def": {
                "type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 100],
                "length": 20, "width": 10, "height": 5, "operation": "new_body"}},
        ]),
    );
    (doc, edge)
}

fn by_edge(edge: &str) -> Value {
    json!({"type": "linear", "count": 2, "spacing": 50,
           "direction": {"at": {"body": "F4.b0", "edge": edge}}})
}

#[test]
fn a_direction_whose_edge_is_gone_says_so_and_generate_waits() {
    let (mut doc, edge) = along_an_edge([30.0, 140.0, 5.0]);
    let make = set(&doc, by_edge(&edge), json!({}));
    command(&mut doc, make);
    assert_copies(&doc, &[(1, [0.0, 0.0], 0.0), (2, [30.0, 40.0], 0.0)]);
    generate(&mut doc);
    assert_eq!(states(&doc), ["up_to_date"; 4]);

    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F4"}));
    let gone = "Direction 1 cannot be found: pick a straight edge, a sketch line, an axis or a \
                flat face again.";
    let row = pattern(&doc);
    assert_eq!(row["error"], json!(gone), "{row}");
    assert_eq!(row["copies"], json!([]), "{row}");
    // The pattern's operations wait, the others do not.
    generate(&mut doc);
    assert_eq!(
        states(&doc),
        ["up_to_date", "up_to_date", "failed", "failed"]
    );
    assert_eq!(
        operations(&doc)[3]["error"],
        json!(format!("Plates: {gone}"))
    );
    let post = doc.query(&json!({"query": "cam_post", "setup": 1}).to_string());
    assert!(format!("{post:?}").contains("cannot be found"), "{post:?}");

    // Another direction: all of them again.
    let make = set(
        &doc,
        json!({"type": "linear", "count": 2, "spacing": 50}),
        json!({}),
    );
    command(&mut doc, make);
    generate(&mut doc);
    assert_eq!(states(&doc), ["up_to_date"; 4]);
}

#[test]
fn a_slanted_direction_and_a_slanted_axis_are_refused_in_words() {
    let (mut doc, edge) = along_an_edge([30.0, 140.0, 25.0]);
    let make = set(&doc, by_edge(&edge), json!({}));
    let why = refused(&mut doc, make);
    assert!(why.contains("Direction 1 is slanted"), "{why}");
    // A plane gives its normal: the ground's stands along the work Z.
    let make = set(
        &doc,
        json!({"type": "grid", "direction2": {"at": "xy"}}),
        json!({}),
    );
    let why = refused(&mut doc, make);
    assert!(why.contains("Direction 2 is slanted"), "{why}");
    let make = set(
        &doc,
        json!({"type": "circular", "axis": {"at": {"body": "F4.b0", "edge": edge}}}),
        json!({}),
    );
    let why = refused(&mut doc, make);
    assert!(why.contains("The axis is slanted"), "{why}");
    // One across lies in the work XY.
    let make = set(
        &doc,
        json!({"type": "linear", "direction": {"at": "xz"}, "count": 2, "spacing": 45}),
        json!({}),
    );
    command(&mut doc, make);
    let across = copies(&doc)[1].1;
    assert!(across[0].abs() < 1e-9 && (across[1].abs() - 45.0).abs() < 1e-9);
}

#[test]
fn copies_go_round_a_point_and_their_program_turns_with_them() {
    let doc = patterned(round(json!(4), json!({})), json!({}));
    assert_copies(
        &doc,
        &[
            (1, [0.0, 0.0], 0.0),
            (2, [75.0, -45.0], 90.0),
            (3, [120.0, 30.0], 180.0),
            (4, [45.0, 75.0], 270.0),
        ],
    );
    let row = pattern(&doc);
    assert_eq!(row["center"], json!([60.0, 15.0]), "{row}");
    assert_eq!(row["angle"], json!(360.0), "{row}");
    assert!(row.get("warning").is_none(), "{row}");
    // Drill 1's hole (20, 15) goes round the point.
    let text = post_text(&doc);
    let at = text.find("(Drill 1, copy 1 of 4)").unwrap();
    for (copy, x, y) in [(2, "X60", "Y-25"), (3, "X100", "Y15"), (4, "X60", "Y55")] {
        let from = text[at..].find(&format!("(Drill 1, copy {copy} of 4)"));
        let part = &text[at + from.unwrap()..];
        let line = part.lines().find(|l| l.contains(x)).unwrap_or_default();
        assert!(!line.is_empty() && part.contains(y), "copy {copy}: {text}");
    }
    // The stock goes round too: nothing cuts outside it at the rapid rate.
    let sim = query(
        &doc,
        json!({"query": "cam_simulate", "setup": 1, "result": "remaining", "alone": true}),
    );
    assert_eq!(sim["rapid_cuts"], json!([]), "{sim}");
    assert_eq!(sim["rapid_cuts_alone"], json!([]), "{sim}");
    let grid = &sim["grid"];
    let size =
        |k: usize, n: &str| grid["step"][k].as_f64().unwrap() * (grid[n].as_f64().unwrap() - 1.0);
    // From 0 to 120 along X; the upright copies from -45 to 75 along Y.
    assert!((size(0, "nx") - 120.0).abs() < 1e-6, "{grid}");
    assert!((size(1, "ny") - 120.0).abs() < 1e-6, "{grid}");
}

#[test]
fn copies_spread_over_a_part_of_the_circle_about_a_cylinder() {
    let mut doc = machined();
    let wall: FaceName = "F2:side(c1[c4,c2])".parse().unwrap();
    doc.kernel().surfaces.borrow_mut().insert(
        wall.to_string(),
        SurfaceGeometry::Cylinder {
            origin: [60.0, 15.0, 3.0],
            axis: [0.0, 0.0, 1.0],
            radius: 5.0,
        },
    );
    let make = set(
        &doc,
        json!({"type": "circular", "axis": {"at": {"body": "F2.b0", "face": wall.to_string()}},
               "count": 3, "angle": "90 deg"}),
        json!({}),
    );
    command(&mut doc, make);
    let turns: Vec<f64> = copies(&doc).iter().map(|c| c.2).collect();
    assert_eq!(turns, [0.0, 45.0, 90.0]);
    assert_eq!(pattern(&doc)["kind"]["angle"], json!("90 deg"));
    // The stock is 40 mm wide, 40 mm from the axis: a copy at 45 degrees
    // meets it.
    let warning = pattern(&doc)["warning"].clone();
    assert!(
        warning.as_str().unwrap_or("").contains("fewer copies"),
        "{warning}"
    );
    // The other way round, numbered the way it goes; copy 2 left out and a
    // number past the last one without effect.
    let make = set(
        &doc,
        json!({"type": "circular", "axis": [60, 15], "count": 3, "angle": -90}),
        json!({"skipped": [2, 7]}),
    );
    command(&mut doc, make);
    assert_copies(&doc, &[(1, [0.0, 0.0], 0.0), (3, [45.0, 75.0], -90.0)]);
    assert_eq!(pattern(&doc)["skipped"], json!([2, 7]));
    assert!(pattern(&doc).get("warning").is_none());
}

#[test]
fn copies_that_only_move_keep_their_way_and_take_work_offsets() {
    let mut doc = patterned(
        round(json!(4), json!({"rotate_copies": false})),
        json!({"work_offsets": true}),
    );
    // The stock's middle (20, 15) goes round.
    assert_copies(
        &doc,
        &[
            (1, [0.0, 0.0], 0.0),
            (2, [40.0, -40.0], 0.0),
            (3, [80.0, 0.0], 0.0),
            (4, [40.0, 40.0], 0.0),
        ],
    );
    assert!(post_text(&doc).contains("G57"));
    // Turned they cannot have one each.
    let make = set(
        &doc,
        round(json!(4), json!({})),
        json!({"work_offsets": true}),
    );
    let why = refused(&mut doc, make);
    assert!(why.contains("A work offset cannot turn a copy"), "{why}");
}

#[test]
fn a_quantity_follows_its_parameter_and_leaves_the_toolpaths() {
    let mut doc = machined();
    parameter(&mut doc, "parts", "3");
    let make = set(
        &doc,
        json!({"type": "linear", "count": "parts + 1"}),
        json!({}),
    );
    command(&mut doc, make);
    assert_eq!(pattern(&doc)["counts"], json!([4]));
    generate(&mut doc);
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let mut record = post["record"].clone();
    record["text"] = post["text"].clone();
    record["date"] = json!("2026-12-01");
    command(
        &mut doc,
        json!({"cmd": "cam_post_record", "setup": 1, "record": record}),
    );

    // Changed: more copies; the program is another, the toolpaths are not.
    let at = computed();
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "parts", "expression": "4"}),
    );
    assert_eq!(copies(&doc).len(), 5);
    assert_eq!(states(&doc), ["up_to_date"; 4]);
    let again = query(&doc, json!({"query": "cam_post", "setup": 1}));
    assert_eq!(again["compare"]["state"], json!("toolpaths_changed"));
    assert_eq!(computed() - at, 0, "no toolpath is made again");

    // Renamed: followed.
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "parts", "new_name": "plates"}),
    );
    assert_eq!(pattern(&doc)["kind"]["count"], json!("plates + 1"));
    assert_eq!(states(&doc), ["up_to_date"; 4]);
    // Where Used names the setup, and it is not deleted.
    let uses = query(&doc, json!({"query": "parameter_uses", "name": "plates"}));
    assert!(uses["uses"].to_string().contains("Setup 1"), "{uses}");
    let why = refused(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "plates"}),
    );
    assert!(
        why.ends_with("parameter plates is used by the CAM setup Setup 1"),
        "{why}"
    );
}

#[test]
fn a_quantity_that_is_not_whole_is_refused_and_one_that_becomes_so_is_said() {
    let mut doc = machined();
    parameter(&mut doc, "parts", "3");
    for kind in [
        json!({"type": "linear", "count": "parts / 2"}),
        json!({"type": "linear", "count": "parts - 3"}),
        round(json!("parts / 2"), json!({})),
    ] {
        let make = set(&doc, kind, json!({}));
        let why = refused(&mut doc, make);
        assert!(
            why.contains("The quantity must be a whole number of copies, 1 or more."),
            "{why}"
        );
    }
    let make = set(
        &doc,
        json!({"type": "grid", "count": 2, "count2": "parts / 2"}),
        json!({}),
    );
    let why = refused(&mut doc, make);
    assert!(why.contains("The second quantity must be"), "{why}");

    // Whole now, not after the parameter's change: the pattern says so.
    let make = set(
        &doc,
        json!({"type": "grid", "count": 2, "count2": "parts"}),
        json!({}),
    );
    command(&mut doc, make);
    assert_eq!(pattern(&doc)["counts"], json!([2, 3]));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "parts", "expression": "2.5"}),
    );
    let error = pattern(&doc)["error"].clone();
    assert_eq!(
        error,
        json!("The second quantity must be a whole number of copies, 1 or more.")
    );
}

#[test]
fn two_copies_of_a_circle_are_posted_where_they_are() {
    let doc = patterned(round(json!(4), json!({})), json!({}));
    let post = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "copies": [2, 3]}),
    );
    let text = post["text"].as_str().unwrap();
    assert!(text.contains("copies 2, 3 only"), "{text}");
    for (name, there) in [
        ("copy 1 of 4", false),
        ("copy 2 of 4", true),
        ("copy 4 of 4", false),
    ] {
        assert_eq!(text.contains(name), there, "{name}: {text}");
    }
    assert!(text.contains("Y-25") && !text.contains("Y55"), "{text}");
}

#[test]
fn a_rest_machining_follows_its_pocket_round_the_circle() {
    let mut doc = machined();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"dialect": "linuxcnc"}}),
    );
    let ids: Vec<Value> = operations(&doc).iter().map(|o| o["id"].clone()).collect();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Rest 1", "tool": 1,
            "kind": {"type": "rest", "source": {"kind": "operation", "operation": ids[1]}}}}),
    );
    let rest = operations(&doc)[4]["id"].clone();
    let kind = round(json!(4), json!({}));
    // The Rest Machining alone goes round: its copies would come down where
    // no pocket was cut.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
            {"name": "Plates", "operations": [rest], "kind": kind}]}}),
    );
    let post = doc.query(&json!({"query": "cam_post", "setup": 1}).to_string());
    assert!(
        format!("{post:?}").contains("which is not in the pattern Plates"),
        "{post:?}"
    );
    // With its pocket: each copy after its own pocket's.
    let members: Vec<Value> = ids[1..].iter().cloned().chain([rest]).collect();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
            {"name": "Plates", "operations": members, "kind": kind}]}}),
    );
    let text = post_text(&doc);
    let pocket = text.find("(Pocket 1, copy 4 of 4)").unwrap();
    let after = text.find("(Rest 1, copy 4 of 4)").unwrap();
    assert!(pocket < after, "{text}");
}

#[test]
fn the_panels_preview_has_the_pattern_worked_out_and_changes_nothing() {
    let doc = patterned(
        json!({"type": "linear", "count": 2, "spacing": 50}),
        json!({}),
    );
    let before = doc.to_json();
    let make = set(&doc, round(json!(4), json!({"angle": 180})), json!({}));
    let ask = |changes: &Value| {
        query(
            &doc,
            json!({"query": "cam_setup_work", "setup": 1, "changes": changes}),
        )
    };
    let shown = ask(&make["changes"]);
    let row = &shown["patterns"][0];
    assert_eq!(row["counts"], json!([4]), "{shown}");
    assert_eq!(row["copies"][3]["turn"], json!(180.0), "{shown}");
    assert!(shown["work"].get("error").is_none(), "{shown}");
    // Refused as the edit is.
    let bad = set(&doc, round(json!(0), json!({})), json!({}));
    let shown = ask(&bad["changes"]);
    assert_eq!(shown["work"]["refused"], json!(true), "{shown}");
    assert_eq!(doc.to_json(), before);
}

#[test]
fn a_pattern_in_numbers_is_written_as_before() {
    let kind = json!({"type": "grid", "direction": [1.0, 0.0], "count": 2, "spacing": 60.0,
                      "direction2": [0.0, 1.0], "count2": 3, "spacing2": "45 mm"});
    let mut doc = patterned(kind.clone(), json!({}));
    generate(&mut doc);
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let written = |value: &Value| -> Option<Value> {
        fn find(value: &Value) -> Option<Value> {
            match value {
                Value::Object(fields) => match fields.get("patterns") {
                    Some(list) if list[0]["name"] == json!("Plates") => Some(list[0].clone()),
                    _ => fields.values().find_map(find),
                },
                Value::Array(items) => items.iter().find_map(find),
                _ => None,
            }
        }
        find(value)
    };
    let pattern = written(&saved).unwrap();
    assert_eq!(pattern["kind"], kind);
    // Nothing new beside it.
    let keys: Vec<&String> = pattern.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 3, "{pattern}");
    // Read again: the same program, up to date.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(states(&opened), ["up_to_date"; 4]);
    assert_eq!(post_text(&opened), post_text(&doc));
    let saved: Value = serde_json::from_str(&opened.to_json()).unwrap();
    assert_eq!(written(&saved).unwrap(), pattern);
}
