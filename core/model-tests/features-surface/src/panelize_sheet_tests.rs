// SPDX-License-Identifier: MIT
//! Panelize's Sheet Parts (mitcad#3337) with the mock kernel: the cabinet
//! of `panelize_tests.rs` (a 600 x 400 x 300 box, 18 mm panels in three
//! steps) with each panel a sheet part. Its sheet rules (one before each
//! step, thickness the Panelize's parameter, the process left to the
//! material), the sheet list's rows (thickness, flat size along the
//! panel's own edges, area, no bends), Result Components, cut sheets with
//! nesting, a thickness change, the option turned off and on by edits, a
//! Panelize without it as saved designs have it, a panel that is no plate
//! (a plain body with a warning in words) and a later feature that takes a
//! panel out of the sheet list (a warning in words). Deleting a Panelize
//! takes its rules with it unless another feature uses them, in one undo
//! step; OK on its unchanged rules keeps the material's process; rules
//! that fail or are suppressed fail the Panelize in words, the rules' id
//! only in the detail (mitcad#3471). The OCCT geometry and
//! the Bill of Materials window run in the UI test
//! (`tools/ui-scripts/panelize.mitcad-ui`).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::notice::FeatureError;
use mitcad_model::sheet::process::SheetProcess;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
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

/// A box F1 of 600 x 400 x 300 from the origin (body F1.b0) whose sides
/// are planes with their outlines on the bounds, and the parameter `t`
/// (18 mm).
fn cabinet_box() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_booleans.set(true);
    kernel.box_face_outlines.set(true);
    kernel.measures.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 600, "width": 400, "height": 300, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "t", "expression": "18 mm", "unit": "mm"}),
    );
    doc
}

fn face(role: &str) -> String {
    format!("F1:{role}")
}

/// Adds a Panelize step; its uid.
fn panelize(doc: &mut Document<MockKernel>, faces: &[&str], extra: &Value) -> FeatureUid {
    let mut def = json!({"type": "panelize", "body": "F1.b0",
                         "faces": faces.iter().map(|f| face(f)).collect::<Vec<_>>(),
                         "thickness": "t"});
    for (key, value) in extra.as_object().into_iter().flatten() {
        def[key] = value.clone();
    }
    let reply = command(doc, json!({"cmd": "add_feature", "def": def}));
    assert!(reply.get("failed_features").is_none(), "{reply}");
    reply["uid"].as_str().unwrap().parse().unwrap()
}

/// The cabinet's three steps (the sides, the back, the top and bottom
/// with Remove Remainder), each with `extra`.
fn cabinet(doc: &mut Document<MockKernel>, extra: &Value) -> [FeatureUid; 3] {
    let sides = panelize(doc, &["side3", "side1"], extra);
    let back = panelize(doc, &["side2"], extra);
    let mut last = extra.clone();
    last["remove_remainder"] = json!(true);
    let ends = panelize(doc, &["top", "bottom"], &last);
    [sides, back, ends]
}

/// The sheet list's rows by body name.
fn sheet_rows(doc: &Document<MockKernel>) -> BTreeMap<String, Value> {
    query(doc, json!({"query": "sheet_metal_list"}))["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row["name"].as_str().unwrap().to_owned(), row.clone()))
        .collect()
}

fn near(value: &Value, expected: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|v| (v - expected).abs() <= 1e-6 * expected.abs().max(1.0))
}

/// Each named panel listed with thickness `t` and its flat width x height
/// (mm), the area of that, no bends and no problem.
fn expect_rows(doc: &Document<MockKernel>, t: f64, panels: &[(&str, f64, f64)]) {
    let rows = sheet_rows(doc);
    assert_eq!(rows.len(), panels.len(), "{rows:?}");
    for (name, width, height) in panels {
        let row = rows
            .get(*name)
            .unwrap_or_else(|| panic!("no row {name}: {rows:?}"));
        assert!(near(&row["thickness"], t), "{name}: {row}");
        assert!(
            near(&row["width"], *width) && near(&row["height"], *height),
            "{name}: {row}, expected {width} x {height}"
        );
        assert!(near(&row["area"], width * height), "{name}: {row}");
        assert_eq!(row["bends"], 0, "{name}: {row}");
        assert!(row.get("problem").is_none(), "{name}: {row}");
    }
}

fn whole_cabinet(t: f64) -> [(&'static str, f64, f64); 5] {
    let inner = 600.0 - 2.0 * t;
    [
        ("Left", 400.0, 300.0),
        ("Right", 400.0, 300.0),
        ("Back", inner, 300.0),
        ("Top", inner, 400.0 - t),
        ("Bottom", inner, 400.0 - t),
    ]
}

/// The sheet rules a Panelize names.
fn rules_of(doc: &Document<MockKernel>, panelize: FeatureUid) -> Option<FeatureUid> {
    match &doc.feature(panelize).unwrap().def {
        FeatureDef::Panelize(def) => def.rules,
        other => panic!("not a Panelize: {other:?}"),
    }
}

/// The uids of the design's sheet rules, in timeline order.
fn all_rules(doc: &Document<MockKernel>) -> Vec<FeatureUid> {
    doc.features()
        .filter(|f| matches!(f.def, FeatureDef::SheetRules(_)))
        .map(|f| f.uid)
        .collect()
}

#[test]
fn a_cabinet_of_sheet_parts_lists_every_panel() {
    let mut doc = cabinet_box();
    let steps = cabinet(&mut doc, &json!({"sheet_parts": true}));
    expect_rows(&doc, 18.0, &whole_cabinet(18.0));
    // One rules feature right before each step, its thickness the
    // Panelize's parameter, the process left to the material.
    let order: Vec<FeatureUid> = doc.features().map(|f| f.uid).collect();
    for step in steps {
        let rules = rules_of(&doc, step).expect("rules");
        let at = order.iter().position(|f| *f == step).unwrap();
        assert_eq!(order[at - 1], rules, "{order:?}");
        let FeatureDef::SheetRules(def) = &doc.feature(rules).unwrap().def else {
            panic!("not sheet rules");
        };
        assert_eq!(doc.parameters().name(def.thickness), "t");
        assert_eq!(def.process, None);
    }
    assert_eq!(all_rules(&doc).len(), 3);
    // Every panel is a valid sheet of one panel, without bends, and the
    // Bill of Materials' Kind says so.
    for body in doc.bodies() {
        let state = query(
            &doc,
            json!({"query": "sheet_state", "body": body.uid.to_string()}),
        );
        assert_eq!(state["status"], "valid", "{}: {state}", body.name);
        assert_eq!(state["charts"].as_array().map(Vec::len), Some(1), "{state}");
        assert_eq!(state["bends"], json!([]), "{state}");
        assert_eq!(
            doc.body_kind(body.uid).as_str(),
            "Sheet part",
            "{}",
            body.name
        );
    }
    // The panels keep their volumes.
    for body in doc.bodies() {
        let volume = mitcad_model::kernel::Kernel::mass_properties(doc.kernel(), body.shape)
            .unwrap()
            .volume;
        let (_, width, height) = whole_cabinet(18.0)
            .into_iter()
            .find(|(name, ..)| *name == body.name)
            .unwrap();
        assert!(
            (volume - width * height * 18.0).abs() < 1e-6 * volume,
            "{}: {volume}",
            body.name
        );
    }
}

#[test]
fn the_rules_follow_the_panel_thickness() {
    let mut doc = cabinet_box();
    cabinet(&mut doc, &json!({"sheet_parts": true}));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "t", "expression": "19 mm"}),
    );
    expect_rows(&doc, 19.0, &whole_cabinet(19.0));
}

#[test]
fn the_process_is_left_to_the_material() {
    let mut doc = cabinet_box();
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "wood_oak"}),
    );
    cabinet(&mut doc, &json!({"sheet_parts": true}));
    let rows = sheet_rows(&doc);
    assert_eq!(rows.len(), 5, "{rows:?}");
    for (name, row) in &rows {
        assert_ne!(row["material"], "No material", "{name}: {row}");
        let body: BodyUid = row["body"].as_str().unwrap().parse().unwrap();
        assert_eq!(
            doc.sheet_process_of_body(body),
            SheetProcess::LaserSheet,
            "{name}"
        );
    }
}

#[test]
fn result_components_list_each_panel_with_its_component() {
    let mut doc = cabinet_box();
    cabinet(
        &mut doc,
        &json!({"sheet_parts": true, "result": "components"}),
    );
    expect_rows(&doc, 18.0, &whole_cabinet(18.0));
    for (name, row) in sheet_rows(&doc) {
        assert_eq!(row["component_name"], json!(name), "{row}");
        assert_eq!(row["quantity"], 1, "{row}");
    }
}

#[test]
fn the_sheet_parts_go_onto_a_cut_sheet_and_are_nested() {
    let mut doc = cabinet_box();
    cabinet(&mut doc, &json!({"sheet_parts": true}));
    let bodies: Vec<Value> = sheet_rows(&doc)
        .values()
        .map(|row| json!({"body": row["body"], "count": 1}))
        .collect();
    let added = command(
        &mut doc,
        json!({"cmd": "add_cut_sheet", "flat": true, "width": 2500, "height": 1250,
               "nest": true, "gap": 5, "bodies": bodies}),
    );
    assert_eq!(added["parts"], json!([1, 2, 3, 4, 5]), "{added}");
    assert_eq!(added["warnings"], json!([]), "{added}");
    let sheet = query(
        &doc,
        json!({"query": "cut_sheet", "drawing": added["drawing"]}),
    );
    let parts = sheet["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 5, "{sheet}");
    for part in parts {
        assert_eq!(part["flat"], true, "{part}");
        assert_eq!(part["bends"], 0, "{part}");
    }
}

#[test]
fn a_panelize_without_the_option_stays_as_saved_designs_have_it() {
    let mut doc = cabinet_box();
    let steps = cabinet(&mut doc, &json!({}));
    assert!(sheet_rows(&doc).is_empty());
    assert!(all_rules(&doc).is_empty());
    for step in steps {
        let feature = query(&doc, json!({"query": "feature", "uid": step.to_string()}));
        let def = &feature["def"];
        assert_eq!(def["type"], "panelize", "{feature}");
        assert!(
            def.get("sheet_parts").is_none() && def.get("rules").is_none(),
            "{feature}"
        );
    }
    for body in doc.bodies() {
        let state = query(
            &doc,
            json!({"query": "sheet_state", "body": body.uid.to_string()}),
        );
        assert_eq!(state["status"], "unavailable", "{state}");
    }
}

#[test]
fn edits_turn_the_option_off_and_on() {
    let mut doc = cabinet_box();
    let [sides, ..] = cabinet(&mut doc, &json!({"sheet_parts": true}));
    let first = rules_of(&doc, sides).unwrap();
    // The panel's def has no rules: an edit keeps them.
    let edit = |doc: &mut Document<MockKernel>, extra: Value| {
        let mut def = json!({"type": "panelize", "body": "F1.b0",
                             "faces": [face("side3"), face("side1")], "thickness": "t"});
        for (key, value) in extra.as_object().into_iter().flatten() {
            def[key] = value.clone();
        }
        let reply = command(
            doc,
            json!({"cmd": "edit_feature", "uid": sides.to_string(), "def": def}),
        );
        assert!(reply.get("failed_features").is_none(), "{reply}");
    };
    edit(&mut doc, json!({"sheet_parts": true}));
    assert_eq!(rules_of(&doc, sides), Some(first));
    assert_eq!(all_rules(&doc).len(), 3);
    expect_rows(&doc, 18.0, &whole_cabinet(18.0));
    // Off: its rules go and its panels leave the list.
    edit(&mut doc, json!({}));
    assert_eq!(rules_of(&doc, sides), None);
    assert!(doc.feature(first).is_none());
    assert_eq!(all_rules(&doc).len(), 2);
    let [_, _, back, top, bottom] = whole_cabinet(18.0);
    expect_rows(&doc, 18.0, &[back, top, bottom]);
    // On again: new rules before it.
    edit(&mut doc, json!({"sheet_parts": true}));
    assert!(rules_of(&doc, sides).is_some_and(|r| r != first));
    expect_rows(&doc, 18.0, &whole_cabinet(18.0));
    // The whole edit is one undo step.
    doc.undo();
    assert_eq!(rules_of(&doc, sides), None);
    expect_rows(&doc, 18.0, &[back, top, bottom]);
}

#[test]
fn a_panel_that_is_no_plate_stays_a_plain_body_saying_so() {
    let mut doc = cabinet_box();
    // The top face's outline wider than the panel behind it: the panel is
    // no plate of that face, as one with a slanted wall is not.
    let corner = |x: f64, y: f64| [x, y, 300.0];
    let corners = [
        corner(0.0, 0.0),
        corner(600.0, 0.0),
        corner(600.0, 400.0),
        corner(0.0, 400.0),
    ];
    doc.kernel().face_outlines.borrow_mut().insert(
        face("top"),
        (0..4)
            .map(|i| Curve3::Line {
                start: corners[i],
                end: corners[(i + 1) % 4],
            })
            .collect(),
    );
    let [_, _, ends] = cabinet(&mut doc, &json!({"sheet_parts": true}));
    let rows = sheet_rows(&doc);
    assert!(!rows.contains_key("Top"), "{rows:?}");
    assert_eq!(rows.len(), 4, "{rows:?}");
    // The Top is still there, a plain body.
    assert!(doc.bodies().iter().any(|b| b.name == "Top"));
    let warnings = doc.warnings(ends);
    let warning = warnings
        .iter()
        .find(|w| w.contains("stays a plain body"))
        .unwrap_or_else(|| panic!("no warning: {warnings:?}"));
    let said = mitcad_model::notice::user_message(warning);
    assert!(said.contains("not a sheet part"), "{said}");
    assert!(said.contains("not a flat plate"), "{said}");
    assert!(!said.contains("F1") && !said.contains("F6"), "{said}");
}

#[test]
fn a_later_feature_that_takes_a_panel_out_of_the_list_says_so() {
    let mut doc = cabinet_box();
    cabinet(&mut doc, &json!({"sheet_parts": true}));
    let left = sheet_rows(&doc)["Left"]["body"].clone();
    let reply = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "scale", "bodies": [left],
               "point": {"type": "origin"}, "scale": {"type": "uniform", "factor": 2}}}),
    );
    let scale: FeatureUid = reply["uid"].as_str().unwrap().parse().unwrap();
    let rows = sheet_rows(&doc);
    assert!(!rows.contains_key("Left"), "{rows:?}");
    assert_eq!(rows.len(), 4, "{rows:?}");
    let warnings = doc.warnings(scale);
    let warning = warnings
        .iter()
        .find(|w| w.contains("has left the sheet list"))
        .unwrap_or_else(|| panic!("no warning: {warnings:?}"));
    let said = mitcad_model::notice::user_message(warning);
    assert!(said.starts_with("a panel made as a sheet part"), "{said}");
    assert!(!said.contains("F2"), "{said}");
    // Other panels a later feature keeps sheet parts say nothing.
    let right = sheet_rows(&doc)["Right"]["body"].clone();
    let moved = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "move", "bodies": [right],
               "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 10}}}),
    );
    let moved: FeatureUid = moved["uid"].as_str().unwrap().parse().unwrap();
    assert!(doc.warnings(moved).is_empty(), "{:?}", doc.warnings(moved));
    assert_eq!(sheet_rows(&doc).len(), 4);
}

/// A feature's definition as the `feature` query gives it: what a panel
/// loads, and sends back with OK when nothing was changed.
fn def_of(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    query(doc, json!({"query": "feature", "uid": uid.to_string()}))["def"].clone()
}

fn delete(doc: &mut Document<MockKernel>, uid: FeatureUid) -> Vec<String> {
    let reply = command(
        doc,
        json!({"cmd": "delete_feature", "uid": uid.to_string()}),
    );
    reply["deleted"]
        .as_array()
        .unwrap_or_else(|| panic!("{reply}"))
        .iter()
        .map(|f| f.as_str().unwrap().to_owned())
        .collect()
}

fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureError {
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => error.clone(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[test]
fn deleting_a_panelize_takes_its_rules_with_it_in_one_undo_step() {
    let mut doc = cabinet_box();
    let [sides, back, ends] = cabinet(&mut doc, &json!({"sheet_parts": true}));
    let rules = rules_of(&doc, ends).unwrap();
    let others = vec![
        rules_of(&doc, sides).unwrap(),
        rules_of(&doc, back).unwrap(),
    ];
    let deleted = delete(&mut doc, ends);
    assert_eq!(deleted, vec![rules.to_string(), ends.to_string()]);
    assert!(doc.feature(ends).is_none() && doc.feature(rules).is_none());
    assert_eq!(all_rules(&doc), others);
    let [left, right, back_panel, ..] = whole_cabinet(18.0);
    expect_rows(&doc, 18.0, &[left, right, back_panel]);
    // One undo brings both back, the Panelize naming its rules again.
    doc.undo();
    assert_eq!(rules_of(&doc, ends), Some(rules));
    assert!(matches!(
        doc.feature(rules).map(|f| &f.def),
        Some(FeatureDef::SheetRules(_))
    ));
    assert_eq!(all_rules(&doc).len(), 3);
    expect_rows(&doc, 18.0, &whole_cabinet(18.0));
}

#[test]
fn rules_another_feature_uses_stay_when_a_panelize_is_deleted() {
    let mut doc = cabinet_box();
    let sides = panelize(&mut doc, &["side3", "side1"], &json!({"sheet_parts": true}));
    let rules = rules_of(&doc, sides).unwrap();
    // The back step names the same rules.
    let back = panelize(
        &mut doc,
        &["side2"],
        &json!({"sheet_parts": true, "rules": rules.to_string()}),
    );
    assert_eq!(rules_of(&doc, back), Some(rules));
    assert_eq!(all_rules(&doc), vec![rules]);
    assert_eq!(delete(&mut doc, sides), vec![sides.to_string()]);
    assert_eq!(all_rules(&doc), vec![rules]);
    let rows = sheet_rows(&doc);
    assert!(rows.contains_key("Back") && rows.len() == 1, "{rows:?}");
    // The last one that uses them takes them.
    assert_eq!(
        delete(&mut doc, back),
        vec![rules.to_string(), back.to_string()]
    );
    assert!(all_rules(&doc).is_empty());
    assert!(sheet_rows(&doc).is_empty());
}

#[test]
fn ok_on_the_unchanged_rules_keeps_the_materials_process() {
    let mut doc = cabinet_box();
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "wood_oak"}),
    );
    let [sides, ..] = cabinet(&mut doc, &json!({"sheet_parts": true}));
    let rules = rules_of(&doc, sides).unwrap();
    // The Sheet Rules panel sends the rules back without a process when
    // its Process is From Material (as loaded for rules without one).
    let def = def_of(&doc, rules);
    assert!(def.get("process").is_none(), "{def}");
    let reply = command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": rules.to_string(), "def": def}),
    );
    assert!(reply.get("failed_features").is_none(), "{reply}");
    let FeatureDef::SheetRules(after) = &doc.feature(rules).unwrap().def else {
        panic!("not sheet rules");
    };
    assert_eq!(after.process, None);
    assert_eq!(doc.parameters().name(after.thickness), "t");
    let rows = sheet_rows(&doc);
    assert_eq!(rows.len(), 5, "{rows:?}");
    for (name, row) in &rows {
        let body: BodyUid = row["body"].as_str().unwrap().parse().unwrap();
        assert_eq!(
            doc.sheet_process_of_body(body),
            SheetProcess::LaserSheet,
            "{name}"
        );
    }
}

#[test]
fn rules_that_fail_fail_the_panelize_in_words() {
    let mut doc = cabinet_box();
    let [sides, ..] = cabinet(&mut doc, &json!({"sheet_parts": true}));
    let rules = rules_of(&doc, sides).unwrap();
    let id = rules.to_string();
    // The rules' bend radius a parameter that becomes 0: the rules fail.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "r", "expression": "1 mm", "unit": "mm"}),
    );
    let mut def = def_of(&doc, rules);
    def["bend_radius"] = json!("r");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": id, "def": def}),
    );
    assert_eq!(doc.status(sides), Some(&FeatureStatus::Ok));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "r", "expression": "0 mm"}),
    );
    assert!(matches!(doc.status(rules), Some(FeatureStatus::Failed(_))));
    let error = failure(&doc, sides);
    assert!(
        error
            .message
            .starts_with("the sheet rules of its sheet parts failed: "),
        "{error:?}"
    );
    assert!(error.message.contains("invalid sheet rule"), "{error:?}");
    assert!(!error.message.contains(&id), "{error:?}");
    // The id is the agents'.
    assert!(error.agent_text().contains(&id), "{error:?}");
    // Suppressed rules say so.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "r", "expression": "1 mm"}),
    );
    assert_eq!(doc.status(sides), Some(&FeatureStatus::Ok));
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": id, "suppressed": true}),
    );
    let error = failure(&doc, sides);
    assert!(
        error
            .message
            .starts_with("the sheet rules of its sheet parts are suppressed"),
        "{error:?}"
    );
    assert!(!error.message.contains(&id), "{error:?}");
    assert!(error.agent_text().contains(&id), "{error:?}");
}
