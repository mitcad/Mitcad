// SPDX-License-Identifier: MIT
//! Tolerance stacks kept in the document (mitcad#7237) on the mock kernel
//! (`MockKernel::measures_selections`): rows that follow a parameter, its
//! rename, an annotation and its rename; a picked dimension or annotation
//! that is deleted, never taken for a later one and back with an undo; a
//! chain that does not add up to the measured gap; a slanted row; a
//! component moved; the design's options; a stack without a general
//! tolerance; a copy; saved and read back; never shown.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query_error(doc: &Document<MockKernel>, query: Value) -> String {
    match doc.query(&query.to_string()) {
        Ok(answer) => panic!("{query} was answered: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn run(doc: &Document<MockKernel>, name: &str) -> Value {
    query(doc, json!({"query": "tolerance_stack", "name": name}))
}

fn of(doc: &Document<MockKernel>, def: Value) -> Value {
    query(doc, json!({"query": "tolerance_stack", "def": def}))
}

fn analyses(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "analyses"}))
        .as_array()
        .unwrap()
        .clone()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn near(actual: &Value, expected: f64) {
    let value = actual
        .as_f64()
        .unwrap_or_else(|| panic!("{actual} is no number"));
    assert!(
        (value - expected).abs() < 1e-6,
        "{value} instead of {expected}"
    );
}

/// A 20 mm square on `sketch`, extruded from `start` by `distance` (mm or
/// a parameter's name) into a new body of the active component.
fn block(sketch: &str, start: Value, distance: Value) -> Value {
    json!([
        {"cmd": "sketch.create"},
        {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 20, "height": 20},
        {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
            "start": {"type": "offset", "offset": start},
            "extent": {"type": "distance", "distance": distance}, "operation": "new_body"}},
    ])
}

fn new_design() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    doc
}

/// The parts, F2.b0, as high as `parts` (52 mm), and over them the
/// housing's lid, F4.b0, at `depth` (52.3 mm): a gap of 0.3 mm.
fn design() -> Document<MockKernel> {
    let mut doc = new_design();
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "parts", "value": "52 mm"},
            {"cmd": "add_parameter", "name": "depth", "value": "52.3 mm"},
        ]),
    );
    command(&mut doc, block("F1", json!(0), json!("parts")));
    command(&mut doc, block("F3", json!("depth"), json!(10)));
    doc
}

/// The same bodies with numbers in place of the parameters: each feature
/// has dimensions of its own (a parameter's bare name is used as it is).
fn design_of_numbers() -> Document<MockKernel> {
    let mut doc = new_design();
    command(&mut doc, block("F1", json!(0), json!(52)));
    command(&mut doc, block("F3", json!(52.3), json!(10)));
    doc
}

fn top_of_parts() -> Value {
    json!({"body": "F2.b0", "face": format!("F2:end({R})")})
}

fn lid() -> Value {
    json!({"body": "F4.b0", "face": format!("F4:start({R})")})
}

fn gap() -> Value {
    json!({"a": top_of_parts(), "b": lid()})
}

fn picked(sign: &str, parameter: &str, tolerance: Value) -> Value {
    json!({"sign": sign, "from": {"type": "dimension", "parameter": parameter},
           "tolerance": {"type": "symmetric", "value": tolerance}})
}

fn typed(sign: &str, value: &str, tolerance: &str) -> Value {
    json!({"sign": sign, "from": {"type": "value", "value": value},
           "tolerance": {"type": "symmetric", "value": tolerance}})
}

/// The depth less the parts, 0.05 to 0.6 mm allowed.
fn end_play() -> Value {
    json!({"type": "tolerance_stack", "gap": gap(), "least": "0.05", "largest": "0.6",
           "rows": [picked("opens", "depth", json!("0.15")), picked("closes", "parts", json!("0.1"))]})
}

fn parameters(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .clone()
}

/// The name of the dimension of `feature` that is `value` mm.
fn own_parameter(doc: &Document<MockKernel>, feature: &str, value: f64) -> String {
    let all = parameters(doc);
    all.iter()
        .find(|p| {
            p["owner"] == feature
                && p["value"]
                    .as_f64()
                    .is_some_and(|found| (found - value).abs() < 1e-9)
        })
        .unwrap_or_else(|| panic!("{feature} has no dimension of {value} mm: {all:?}"))["name"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn rows_follow_their_parameter_and_its_rename() {
    let mut doc = design();
    let added = command(&mut doc, json!({"cmd": "add_analysis", "def": end_play()}));
    assert_eq!(added["name"], "ToleranceStack1");
    assert_eq!(undo_label(&doc), "Add ToleranceStack1");
    let first = run(&doc, "ToleranceStack1");
    assert_eq!(first["calculated"], true, "{first}");
    near(&first["nominal"], 0.3);
    near(&first["gap"]["measured"], 0.3);
    assert_eq!(first["gap"]["adds_up"], true);
    assert_eq!(first["direction_from"], "picks");
    near(&first["direction"][2], 1.0);
    near(&first["worst_case"]["minimum"], 0.05);
    near(&first["worst_case"]["maximum"], 0.55);
    for method in ["worst_case", "statistical", "simulated"] {
        assert_eq!(first[method]["passed"], true, "{method}: {first}");
    }
    assert_eq!(first["rows"][0]["name"], "depth");
    assert_eq!(first["rows"][0]["tolerance_from"], "row");
    // The depth's share is the larger, and first.
    assert_eq!(first["matters_most"][0]["row"], 0);
    near(&first["matters_most"][0]["worst_case"], 0.6);
    // A design without options says nothing of them.
    assert!(first.get("shown_for").is_none());

    // Both the row and the measured gap follow the parameter.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "depth", "value": "52.5 mm"}),
    );
    let deeper = run(&doc, "ToleranceStack1");
    near(&deeper["nominal"], 0.5);
    near(&deeper["gap"]["measured"], 0.5);
    assert_eq!(deeper["gap"]["adds_up"], true);
    // -0.05 more than allowed, said with how much.
    assert_eq!(deeper["worst_case"]["passed"], false);
    near(&deeper["worst_case"]["over"], 0.15);

    // Renamed: the row and typed expressions take the new name.
    let mut def = end_play();
    def["rows"][1] = typed("closes", "parts", "parts / 520");
    command(
        &mut doc,
        json!({"cmd": "edit_analysis", "name": "ToleranceStack1", "def": def}),
    );
    for (name, new_name) in [("depth", "housing"), ("parts", "stack")] {
        command(
            &mut doc,
            json!({"cmd": "rename_parameter", "name": name, "new_name": new_name}),
        );
    }
    let listed = &analyses(&doc)[0];
    assert_eq!(listed["rows"][0]["from"]["parameter"], "housing");
    assert_eq!(listed["rows"][1]["from"]["value"], "stack");
    assert_eq!(listed["rows"][1]["tolerance"]["value"], "stack / 520");
    let renamed = run(&doc, "ToleranceStack1");
    near(&renamed["nominal"], 0.5);
    near(&renamed["rows"][1]["upper"], 0.1);
}

#[test]
fn a_deleted_dimension_breaks_its_row_and_an_undo_mends_it() {
    let mut doc = design_of_numbers();
    let own = own_parameter(&doc, "F4", 52.3);
    let named = |doc: &Document<MockKernel>| parameters(doc).iter().any(|p| p["name"] == own);
    let def = json!({"type": "tolerance_stack", "rows": [
        {"sign": "opens", "from": {"type": "dimension", "parameter": own},
         "tolerance": {"type": "symmetric", "value": "0.1"}},
        typed("closes", "52", "0.1")]});
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "name": "Play", "def": def}),
    );
    assert_eq!(run(&doc, "Play")["calculated"], true);

    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F4"}));
    assert!(!named(&doc), "{own} is there without its feature");
    let broken = |doc: &Document<MockKernel>| {
        let answer = run(doc, "Play");
        assert_eq!(answer["calculated"], false, "{answer}");
        assert_eq!(answer["rows"][0]["broken"], true, "{answer}");
        let why = answer["rows"][0]["error"].as_str().unwrap();
        assert!(why.contains("is gone: pick it again"), "{why}");
        assert!(answer.get("worst_case").is_none());
        assert_eq!(answer["error"], "a row cannot be calculated");
        assert!(answer["rows"][1].get("error").is_none());
    };
    broken(&doc);
    let error = analyses(&doc)[0]["error"].as_str().unwrap().to_owned();
    assert!(error.contains("is gone"), "{error}");
    // Another feature's dimension gets the name: the row does not take it.
    command(&mut doc, block("F5", json!(52.3), json!(10)));
    assert!(named(&doc), "no new dimension is called {own}");
    broken(&doc);
    assert_eq!(analyses(&doc)[0]["rows"][0]["from"]["gone"], true);
    // A stack with a row that is gone is not kept anew.
    let again = analyses(&doc)[0].clone();
    let error = refused(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "tolerance_stack", "rows": again["rows"]}}),
    );
    assert!(error.contains("pick it again"), "{error}");

    let mut undone = 0;
    while analyses(&doc)[0]["rows"][0]["from"]["gone"] == json!(true) {
        command(&mut doc, json!({"cmd": "undo"}));
        undone += 1;
        assert!(undone < 10, "no undo brought it back");
    }
    assert_eq!(run(&doc, "Play")["calculated"], true);
}

#[test]
fn an_annotation_gives_its_tolerance_and_follows_its_rename() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "add_annotation", "a": {"datum": "xy"}, "b": lid(), "kind": "offset",
               "name": "Depth", "tolerance": {"type": "deviations", "upper": 0.2, "lower": -0.05}}),
    );
    let def = json!({"type": "tolerance_stack", "gap": gap(), "rows": [
        {"sign": "opens", "from": {"type": "annotation", "annotation": "Depth"}},
        typed("closes", "52", "0.1")]});
    command(&mut doc, json!({"cmd": "add_analysis", "def": def}));
    let first = run(&doc, "ToleranceStack1");
    assert_eq!(first["rows"][0]["tolerance_from"], "annotation", "{first}");
    near(&first["rows"][0]["nominal"], 52.3);
    // The unequal deviations stay as they are.
    near(&first["worst_case"]["minimum"], 0.15);
    near(&first["worst_case"]["maximum"], 0.6);
    // Without a target no method says passed or not.
    assert_eq!(first["worst_case"]["passed"], Value::Null);

    command(
        &mut doc,
        json!({"cmd": "edit_annotation", "name": "Depth", "new_name": "Housing depth"}),
    );
    let renamed = run(&doc, "ToleranceStack1");
    assert_eq!(renamed["rows"][0]["name"], "Housing depth");
    near(&renamed["nominal"], 0.3);

    // Deleted: broken; another of its name is not taken for it.
    command(
        &mut doc,
        json!({"cmd": "delete_annotation", "name": "Housing depth"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_annotation", "a": {"datum": "xy"}, "b": lid(), "kind": "offset",
               "name": "Housing depth"}),
    );
    let gone = run(&doc, "ToleranceStack1");
    assert_eq!(gone["rows"][0]["broken"], true, "{gone}");
    assert_eq!(gone["calculated"], false);
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(run(&doc, "ToleranceStack1")["calculated"], true);
}

#[test]
fn a_pick_that_goes_leaves_the_stack_uncalculated() {
    let mut doc = design();
    let def = json!({"type": "tolerance_stack", "rows": [
        {"name": "Depth", "sign": "opens", "from": {"type": "measured", "a": {"datum": "xy"}, "b": lid()},
         "tolerance": {"type": "symmetric", "value": "0.15"}},
        typed("closes", "52", "0.1")]});
    command(&mut doc, json!({"cmd": "add_analysis", "def": def}));
    let first = run(&doc, "ToleranceStack1");
    assert_eq!(first["direction_from"], "picks");
    near(&first["rows"][0]["nominal"], 52.3);
    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F4"}));
    let gone = run(&doc, "ToleranceStack1");
    assert_eq!(gone["calculated"], false, "{gone}");
    assert_eq!(gone["rows"][0]["broken"], true);
    let error = analyses(&doc)[0]["error"].as_str().unwrap().to_owned();
    assert!(error.contains("row Depth"), "{error}");
    // In words: no id.
    assert!(!error.contains("F4"), "{error}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(run(&doc, "ToleranceStack1"), first);
}

#[test]
fn a_chain_that_does_not_add_up_passes_by_no_method() {
    let mut doc = design();
    let mut def = end_play();
    // A part left out of the chain: 0.8 instead of 0.3.
    def["rows"][1] = typed("closes", "51.5", "0.1");
    def["largest"] = json!("2");
    let answer = of(&doc, def.clone());
    assert_eq!(answer["calculated"], true, "{answer}");
    assert_eq!(answer["gap"]["adds_up"], false);
    near(&answer["gap"]["difference"], 0.5);
    for method in ["worst_case", "statistical", "simulated"] {
        // Within the target all the same.
        near(&answer[method]["under"], 0.0);
        near(&answer[method]["over"], 0.0);
        assert_eq!(answer[method]["passed"], false, "{method}");
    }
    // Without a gap picked there is nothing to compare with.
    def.as_object_mut().unwrap().remove("gap");
    assert_eq!(of(&doc, def)["worst_case"]["passed"], true);
    // The parts longer than the housing is deep: the measured gap is less
    // than nothing, and the chain adds up to it.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "parts", "value": "52.4 mm"}),
    );
    let tight = of(&doc, end_play());
    near(&tight["gap"]["measured"], -0.1);
    assert_eq!(tight["gap"]["adds_up"], true);
    near(&tight["nominal"], -0.1);
}

#[test]
fn a_slanted_row_is_refused_in_words() {
    let mut doc = design_of_numbers();
    let said = |answer: &Value| {
        assert_eq!(answer["calculated"], false, "{answer}");
        let why = answer["rows"][0]["error"].as_str().unwrap().to_owned();
        assert!(why.contains("does not run along"), "{why}");
        assert!(answer["rows"][0].get("broken").is_none());
    };
    // Picks: a plane square to X in a stack along Z.
    said(&of(
        &doc,
        json!({"type": "tolerance_stack", "direction": "z", "rows": [
            {"sign": "opens", "from": {"type": "measured", "a": {"datum": "yz"}, "b": lid()},
             "tolerance": {"type": "symmetric", "value": "0.1"}}]}),
    ));
    // The extrusion's distance runs along Z: not in a stack along X.
    let own = own_parameter(&doc, "F2", 52.0);
    let row = picked("opens", &own, json!("0.1"));
    said(&of(
        &doc,
        json!({"type": "tolerance_stack", "direction": "x", "rows": [row.clone()]}),
    ));
    let along = of(
        &doc,
        json!({"type": "tolerance_stack", "direction": "z", "rows": [row]}),
    );
    assert_eq!(along["calculated"], true, "{along}");
    assert_eq!(along["direction_from"], "picked");
    // An annotation along Z.
    command(
        &mut doc,
        json!({"cmd": "add_annotation", "a": {"datum": "xy"}, "b": lid(), "kind": "offset",
               "name": "Depth", "tolerance": {"type": "symmetric", "value": 0.1}}),
    );
    said(&of(
        &doc,
        json!({"type": "tolerance_stack", "direction": "x", "rows": [
            {"sign": "opens", "from": {"type": "annotation", "annotation": "Depth"}}]}),
    ));
}

#[test]
fn a_moved_component_changes_what_is_measured() {
    let mut doc = new_design();
    command(&mut doc, block("F1", json!(0), json!(52)));
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Lid", "transform": {"translation": [0, 0, 52.3]}}),
    );
    let occurrence = made["occurrence"].as_str().unwrap().to_owned();
    command(&mut doc, block("F3", json!(0), json!(10)));
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let mut placed = lid();
    placed["occurrence"] = json!(occurrence);
    let def = json!({"type": "tolerance_stack", "gap": {"a": top_of_parts(), "b": placed}, "rows": [
        {"sign": "opens", "from": {"type": "measured", "a": {"datum": "xy"}, "b": placed},
         "tolerance": {"type": "symmetric", "value": "0.15"}},
        typed("closes", "52", "0.1")]});
    command(&mut doc, json!({"cmd": "add_analysis", "def": def}));
    let first = run(&doc, "ToleranceStack1");
    near(&first["nominal"], 0.3);
    assert_eq!(first["gap"]["adds_up"], true, "{first}");
    command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": occurrence,
               "transform": {"translation": [5, 0, 52.7]}}),
    );
    let moved = run(&doc, "ToleranceStack1");
    near(&moved["rows"][0]["nominal"], 52.7);
    near(&moved["nominal"], 0.7);
    near(&moved["gap"]["measured"], 0.7);
    // Its arrow ends where the part is now.
    near(&moved["rows"][0]["arrow"][1][2], 52.7);
}

#[test]
fn in_a_design_with_options_the_answer_says_for_which() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["depth", "parts"], "default": "Short", "rows": [
                {"name": "Short", "values": {"depth": "52.3 mm", "parts": "52 mm"}},
                {"name": "Long", "values": {"depth": "82.6 mm", "parts": "82 mm"}}]}}),
    );
    command(&mut doc, json!({"cmd": "add_analysis", "def": end_play()}));
    let short = run(&doc, "ToleranceStack1");
    assert_eq!(short["shown_for"]["configuration"], "Short", "{short}");
    near(&short["nominal"], 0.3);
    command(
        &mut doc,
        json!({"cmd": "apply_configuration", "name": "Long"}),
    );
    let long = run(&doc, "ToleranceStack1");
    assert_eq!(long["shown_for"]["configuration"], "Long");
    assert_eq!(
        long["shown_for"]["options"],
        json!([{"name": "depth", "value": "82.6 mm"}, {"name": "parts", "value": "82 mm"}])
    );
    near(&long["nominal"], 0.6);
    // Between the rows: the options alone.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "depth", "value": "60 mm"}),
    );
    let between = run(&doc, "ToleranceStack1");
    assert_eq!(between["shown_for"]["configuration"], Value::Null);
}

#[test]
fn a_row_without_a_tolerance_needs_a_general_one() {
    let doc = design();
    let mut def = json!({"type": "tolerance_stack", "rows": [
        {"sign": "opens", "from": {"type": "dimension", "parameter": "depth"}},
        typed("closes", "52", "0.1")]});
    let lacking = of(&doc, def.clone());
    assert_eq!(lacking["calculated"], false);
    assert_eq!(lacking["without_tolerance"], json!([0]));
    assert_eq!(lacking["rows"][0]["tolerance_from"], Value::Null);
    assert!(
        lacking["error"]
            .as_str()
            .unwrap()
            .contains("a row has no tolerance")
    );
    // ISO 2768-1 m, over 30 up to 120: 0.3.
    def["general"] = json!({"type": "iso2768", "class": "m"});
    let general = of(&doc, def.clone());
    assert_eq!(general["calculated"], true, "{general}");
    assert_eq!(general["rows"][0]["tolerance_from"], "general");
    near(&general["rows"][0]["upper"], 0.3);
    near(&general["worst_case"]["minimum"], -0.1);
    def["general"] = json!({"type": "value", "value": "0.05"});
    near(&of(&doc, def)["rows"][0]["lower"], -0.05);
}

#[test]
fn a_stack_is_copied_saved_and_read_back_and_never_shown() {
    let mut doc = design();
    let bodies = query(&doc, json!({"query": "bodies"}));
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "section", "plane": "xz"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "name": "End play", "def": end_play()}),
    );
    let copy = command(
        &mut doc,
        json!({"cmd": "duplicate_analysis", "name": "End play"}),
    );
    assert_eq!(copy["name"], "End play (2)");
    assert_eq!(undo_label(&doc), "Duplicate End play");
    let named = command(
        &mut doc,
        json!({"cmd": "duplicate_analysis", "name": "End play", "new_name": "Coarse"}),
    );
    assert_eq!(named["name"], "Coarse");
    let taken = refused(
        &mut doc,
        json!({"cmd": "duplicate_analysis", "name": "End play", "new_name": "Coarse"}),
    );
    assert!(taken.contains("an analysis Coarse exists"), "{taken}");
    let names: Vec<Value> = analyses(&doc).iter().map(|a| a["name"].clone()).collect();
    assert_eq!(names, ["Section1", "End play", "Coarse", "End play (2)"]);
    // The section stays the shown one; a stack is not shown.
    assert_eq!(analyses(&doc)[0]["visible"], true);
    let error = refused(
        &mut doc,
        json!({"cmd": "set_analysis_visible", "name": "End play", "visible": true}),
    );
    assert!(error.contains("open it to calculate it"), "{error}");

    // The same numbers after saving and reading, and from a copy.
    let answer = run(&doc, "End play");
    assert_eq!(run(&doc, "Coarse"), answer);
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.kernel().measures_selections.set(true);
    assert_eq!(loaded.to_json(), saved);
    // Reading builds no body yet.
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(run(&loaded, "End play"), answer);
    // Calculating changed nothing, and no body was changed.
    assert_eq!(doc.to_json(), saved);
    assert_eq!(query(&doc, json!({"query": "bodies"})), bodies);

    command(
        &mut doc,
        json!({"cmd": "rename_analysis", "name": "Coarse", "new_name": "Coarse play"}),
    );
    command(
        &mut doc,
        json!({"cmd": "delete_analysis", "name": "Coarse play"}),
    );
    assert_eq!(analyses(&doc).len(), 3);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(analyses(&doc)[2]["name"], "Coarse play");
}

#[test]
fn what_is_no_stack_is_refused_with_the_reason() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "def": {"type": "section", "plane": "xz"}}),
    );
    for (asked, why) in [
        (
            json!({"query": "tolerance_stack", "name": "Section1"}),
            "is not a tolerance stack",
        ),
        (
            json!({"query": "tolerance_stack", "name": "Play"}),
            "there is no analysis Play",
        ),
        (json!({"query": "tolerance_stack"}), "one of them"),
    ] {
        let error = query_error(&doc, asked);
        assert!(error.contains(why), "{error}");
    }
    let mut upside_down = end_play();
    upside_down["least"] = json!("1");
    for (def, why) in [
        (
            json!({"type": "tolerance_stack", "rows": []}),
            "needs a row",
        ),
        (upside_down, "least gap"),
        (
            json!({"type": "tolerance_stack", "rows": [typed("opens", "90 deg", "0.1")]}),
            "not a length",
        ),
    ] {
        let error = refused(&mut doc, json!({"cmd": "add_analysis", "def": def}));
        assert!(error.contains(why), "{error}");
    }
    // A parameter a typed value uses is not deleted.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "ring", "value": "2 mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_analysis", "name": "Play",
               "def": {"type": "tolerance_stack", "rows": [typed("opens", "ring", "0.1")]}}),
    );
    let error = refused(&mut doc, json!({"cmd": "delete_parameter", "name": "ring"}));
    assert!(error.contains("the tolerance stack Play"), "{error}");
}

#[test]
fn the_arrows_lie_where_the_parts_do_whichever_row_is_first() {
    let doc = design();
    let of_rows = |rows: Value| {
        of(
            &doc,
            json!({"type": "tolerance_stack", "gap": gap(), "rows": rows}),
        )
    };
    let along = |answer: &Value, row: usize, end: usize| {
        answer["rows"][row]["arrow"][end][2]
            .as_f64()
            .unwrap_or(f64::NAN)
    };
    // Rows that are typed have no place of their own. From the housing down
    // its depth and up through the parts, or down the parts and up again.
    let housing = typed("opens", "52.3", "0.15");
    let lower = typed("closes", "30", "0.1");
    let upper = typed("closes", "22", "0.1");
    for (rows, places) in [
        (
            json!([housing, lower, upper]),
            [[0.0, 52.3], [30.0, 0.0], [52.0, 30.0]],
        ),
        (
            json!([upper, lower, housing]),
            [[52.0, 30.0], [30.0, 0.0], [0.0, 52.3]],
        ),
    ] {
        let answer = of_rows(rows);
        for (row, ends) in places.iter().enumerate() {
            for (end, at) in ends.iter().enumerate() {
                let found = along(&answer, row, end);
                assert!(
                    (found - at).abs() < 1e-6,
                    "row {row} end {end}: {found} instead of {at}"
                );
            }
        }
    }
}
