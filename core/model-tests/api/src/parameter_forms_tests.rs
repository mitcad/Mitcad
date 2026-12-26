// SPDX-License-Identifier: MIT
//! Typed and published parameters and the design's form (mitcad#2691,
//! `docs/parameter-forms.md`) through the api, on a synthetic configurable
//! shelf bracket: Width an integer option, Finish a choice of texts, Holes
//! a boolean, Wall a driven default, the sections Size and Size/Holes (shown
//! while Holes). Types derived, set and refused; published by a parameter
//! and by its group, `favorite` as its other name and in an older file;
//! the form properties of parameters and groups with renames, deletes and
//! undo; formulas, overrides and resets, also in the cascade; the `form`
//! query; `configure` with published parameters; the design file and a
//! script round trip; on a drawer front, a closed table's row chosen by
//! its options (`rows_by_options`) and an open table's rows as presets; the
//! design's own form with values tried (mitcad#6708).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::test_support::block;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::script_export::{export_script, script_text};
use mitcad_model_api::{DocumentApi, ScriptApi};

fn doc() -> Document<MockKernel> {
    Document::new(MockKernel::default())
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(error) => error.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A parameter's entry of the `parameters` query.
fn parameter(doc: &Document<MockKernel>, name: &str) -> Value {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no parameter {name}"))
        .clone()
}

/// A group's entry of the `parameter_groups` query.
fn group(doc: &Document<MockKernel>, path: &str) -> Value {
    query(doc, json!({"query": "parameter_groups"}))["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["path"] == path)
        .unwrap_or_else(|| panic!("no group {path}"))
        .clone()
}

fn form(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "form"}))
}

/// The names of a list of form fields.
fn names(fields: &Value) -> Vec<String> {
    fields
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap().to_owned())
        .collect()
}

/// A field of the form by its name, in any section.
fn field(form: &Value, name: &str) -> Value {
    fn find(fields: &Value, sections: &Value, name: &str) -> Option<Value> {
        if let Some(found) = fields.as_array()?.iter().find(|f| f["name"] == name) {
            return Some(found.clone());
        }
        sections
            .as_array()?
            .iter()
            .find_map(|s| find(&s["fields"], &s["sections"], name))
    }
    find(&form["fields"], &form["sections"], name).unwrap_or_else(|| panic!("no field {name}"))
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// The bracket's parameters and groups, without configurations.
fn bracket_parameters() -> Document<MockKernel> {
    let mut doc = doc();
    for step in [
        json!({"cmd": "add_parameter", "name": "Width", "expression": "3", "unit": "",
               "type": "integer", "min": 1, "max": 8, "group": "Size",
               "label": "Width (modules)"}),
        json!({"cmd": "add_parameter", "name": "Height", "expression": "80 mm", "group": "Size"}),
        json!({"cmd": "add_parameter", "name": "Wall", "unit": "mm", "group": "Size",
               "formula": "if(Height > 60 mm; 4 mm; 3 mm)"}),
        json!({"cmd": "add_parameter", "name": "Holes", "expression": "1", "unit": "",
               "type": "boolean", "group": "Size"}),
        json!({"cmd": "add_parameter", "name": "Hole_size", "expression": "5 mm",
               "group": "Size/Holes"}),
        json!({"cmd": "add_parameter", "name": "Hole_count", "expression": "2", "unit": "",
               "type": "integer", "min": 1, "max": 4, "group": "Size/Holes",
               "visible_when": "Holes"}),
        json!({"cmd": "add_parameter", "name": "Finish", "expression": "'flat'",
               "values": ["'flat'", "'ribbed'"], "published": true,
               "value_labels": {"'flat'": "Flat face", "'ribbed'": "Ribbed face"},
               "value_pictures": {"'ribbed'": "ribbed.png"}}),
        json!({"cmd": "add_parameter", "name": "Half", "expression": "Width / 2", "unit": ""}),
        json!({"cmd": "set_parameter_group_properties", "group": "Size", "published": true,
               "label": "Overall size", "help": "The bracket's outer size"}),
        json!({"cmd": "set_parameter_group_properties", "group": "Size/Holes",
               "label": "Mounting holes", "collapsed": true, "visible_when": "Holes"}),
    ] {
        command(&mut doc, step);
    }
    doc
}

/// The bracket with its configurations: Width and Finish are options, a
/// wide bracket is ribbed, and the row Standard.
fn bracket() -> Document<MockKernel> {
    let mut doc = bracket_parameters();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Width", "Finish"],
            "rows": [{"name": "Standard", "values": {"Width": "3", "Finish": "'flat'"}}],
            "rules": [{"name": "Wide is ribbed", "when": "Width > 5",
                       "then": [{"option": "Finish", "values": ["'ribbed'"]}]}]}}),
    );
    doc
}

#[test]
fn types_are_derived_set_and_refused_with_the_reason() {
    let mut doc = bracket();
    // Set explicitly, and derived.
    let width = parameter(&doc, "Width");
    assert_eq!(width["type"], "integer");
    assert_eq!(width["type_set"], "integer");
    assert_eq!(parameter(&doc, "Finish")["type"], "choice");
    assert!(parameter(&doc, "Finish").get("type_set").is_none());
    assert_eq!(parameter(&doc, "Height")["type"], "number");
    assert_eq!(parameter(&doc, "Holes")["type"], "boolean");
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Label", "expression": "'Shelf'"}),
    );
    assert_eq!(parameter(&doc, "Label")["type"], "text");
    // A unitless number whose step is 1 is an integer without a type set.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Shelves", "expression": "2", "unit": "",
               "step": 1}),
    );
    assert_eq!(parameter(&doc, "Shelves")["type"], "integer");
    assert!(parameter(&doc, "Shelves").get("type_set").is_none());
    // An integer's implicit step of 1: a value that is not whole snaps.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Width", "expression": "4.4"}),
    );
    let width = parameter(&doc, "Width");
    assert_eq!(width["value"], json!(4.0));
    assert_eq!(width["limited"], "step");
    // A boolean takes true and false, written 1 and 0.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Holes", "value": false}),
    );
    assert_eq!(parameter(&doc, "Holes")["expression"], "0");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Holes", "value": true}),
    );
    assert_eq!(parameter(&doc, "Holes")["expression"], "1");
    // A boolean's implicit values: 0.7 is 1.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Holes", "expression": "0.7"}),
    );
    assert_eq!(parameter(&doc, "Holes")["value"], json!(1.0));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Holes", "expression": "1"}),
    );
    // Types that do not fit, in words.
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "type": "boolean"}),
    );
    assert!(e.contains("Height is in mm: a boolean has no unit"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Finish", "type": "integer"}),
    );
    assert!(
        e.contains("Finish is a text: an integer is a number"),
        "{e}"
    );
    let e = refused(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Mode", "expression": "'a'", "type": "choice"}),
    );
    assert!(
        e.contains("Mode has no allowed values: a choice needs values"),
        "{e}"
    );
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "type": "decimal"}),
    );
    assert!(e.contains("\"type\" is number, integer, boolean"), "{e}");
    assert!(
        query(&doc, json!({"query": "parameters"}))
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["name"] != "Mode")
    );
    // null: the derived type again.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Holes", "type": null}),
    );
    let holes = parameter(&doc, "Holes");
    assert_eq!(holes["type"], "number");
    assert!(holes.get("type_set").is_none());
    assert_eq!(undo_label(&doc), "Change Limits of Holes");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(parameter(&doc, "Holes")["type_set"], "boolean");
}

#[test]
fn published_follows_the_group_and_favorite_is_its_other_name() {
    let mut doc = bracket();
    // Size is published: its parameters and its subgroup's.
    for name in ["Width", "Wall", "Hole_size", "Finish"] {
        let p = parameter(&doc, name);
        assert_eq!(p["published"], true, "{name}");
        assert_eq!(p["favorite"], true, "{name}");
    }
    assert_eq!(parameter(&doc, "Finish")["published_own"], true);
    assert!(parameter(&doc, "Width").get("published_own").is_none());
    // A helper of no group is not.
    assert_eq!(parameter(&doc, "Half")["published"], false);
    // A parameter's own flag goes first.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "published": false}),
    );
    assert_eq!(undo_label(&doc), "Unpublish Height");
    assert_eq!(parameter(&doc, "Height")["published"], false);
    assert_eq!(parameter(&doc, "Height")["published_own"], false);
    // null follows the group again.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "published": null}),
    );
    assert_eq!(parameter(&doc, "Height")["published"], true);
    // The subgroup's own flag goes before its parent's.
    command(
        &mut doc,
        json!({"cmd": "set_parameter_group_properties", "group": "Size/Holes",
               "published": false}),
    );
    assert_eq!(parameter(&doc, "Hole_size")["published"], false);
    assert_eq!(parameter(&doc, "Width")["published"], true);
    // favorite is published.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Half", "favorite": true}),
    );
    assert_eq!(undo_label(&doc), "Publish Half");
    assert_eq!(parameter(&doc, "Half")["published"], true);
    assert!(doc.is_favorite_parameter("Half"));
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Half", "favorite": true, "published": false}),
    );
    assert!(e.contains("another name of \"published\""), "{e}");
    // Nothing changed is no undo step.
    let depth = query(&doc, json!({"query": "document"}))["undo_depth"].clone();
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Half", "published": true}),
    );
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo_depth"],
        depth
    );
}

#[test]
fn only_user_parameters_are_published() {
    let mut b = block();
    let e = refused(
        &mut b.doc,
        json!({"cmd": "set_parameter", "name": "d1", "published": true}),
    );
    assert!(e.contains("only user parameters are published"), "{e}");
    let e = refused(
        &mut b.doc,
        json!({"cmd": "set_parameter", "name": "d1", "favorite": true}),
    );
    assert!(e.contains("only user parameters are published"), "{e}");
    let e = refused(
        &mut b.doc,
        json!({"cmd": "set_parameter", "name": "d1", "label": "Length"}),
    );
    assert!(e.contains("only user parameters are on the form"), "{e}");
    // A dimension starred in an older file keeps its star, off the form.
    let mut file: Value = serde_json::from_str(&b.doc.to_json()).unwrap();
    assert_eq!(file["parameters"][0]["name"], "d1");
    file["parameters"][0]["favorite"] = json!(true);
    let mut opened = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    assert_eq!(parameter(&opened, "d1")["favorite"], true);
    assert_eq!(form(&opened)["fields"], json!([]));
    // It may be unpublished.
    command(
        &mut opened,
        json!({"cmd": "set_parameter", "name": "d1", "favorite": false}),
    );
    assert_eq!(parameter(&opened, "d1")["favorite"], false);
}

#[test]
fn an_older_files_favorite_opens_published() {
    let mut doc = doc();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Width", "expression": "40 mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "20 mm"}),
    );
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["parameters"][0]["favorite"] = json!(true);
    let opened = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    let width = parameter(&opened, "Width");
    assert_eq!(width["favorite"], true);
    assert_eq!(width["published"], true);
    assert_eq!(width["published_own"], true);
    assert_eq!(parameter(&opened, "Depth")["published"], false);
    assert_eq!(names(&form(&opened)["fields"]), ["Width"]);
    // Written with published from then on.
    let saved: Value = serde_json::from_str(&opened.to_json()).unwrap();
    assert_eq!(saved["parameters"][0]["published"], true);
    assert!(saved["parameters"][0].get("favorite").is_none());
    assert!(saved["parameters"][1].get("published").is_none());
}

#[test]
fn form_properties_are_set_answered_and_undone() {
    let mut doc = bracket();
    let width = parameter(&doc, "Width");
    assert_eq!(width["label"], "Width (modules)");
    // add_parameter with its form properties is one undo step.
    assert_eq!(
        parameter(&doc, "Finish")["value_labels"],
        json!({"'flat'": "Flat face", "'ribbed'": "Ribbed face"})
    );
    assert_eq!(
        parameter(&doc, "Finish")["value_pictures"],
        json!({"'ribbed'": "ribbed.png"})
    );
    assert_eq!(parameter(&doc, "Hole_count")["visible_when"], "Holes");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "help": "Outside, with the walls",
               "widget": "slider", "min": "40 mm", "max": "200 mm"}),
    );
    let height = parameter(&doc, "Height");
    assert_eq!(height["help"], "Outside, with the walls");
    assert_eq!(height["widget"], "slider");
    assert_eq!(height["limits"]["max"], "200 mm");
    // Every part of the command is one undo step, named as its first.
    assert_eq!(undo_label(&doc), "Change Limits of Height");
    command(&mut doc, json!({"cmd": "undo"}));
    let height = parameter(&doc, "Height");
    assert!(height.get("help").is_none(), "{height}");
    assert!(height.get("widget").is_none(), "{height}");
    assert!(height.get("limits").is_none(), "{height}");
    // Only form properties: their own step, nothing recomputed.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "help": "Outside"}),
    );
    assert_eq!(undo_label(&doc), "Edit Form of Height");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "help": null}),
    );
    assert!(parameter(&doc, "Height").get("help").is_none());
    // Refused: a widget that does not fit, a condition that gives a text.
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Width", "widget": "checkbox"}),
    );
    assert!(
        e.contains("Width: a check box is for a boolean, and this is an integer"),
        "{e}"
    );
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "widget": "slider"}),
    );
    assert!(e.contains("a slider needs a minimum and a maximum"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Hole_size", "visible_when": "Finish"}),
    );
    assert!(e.contains("gives a text"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Hole_size", "visible_when": "Nothing > 1"}),
    );
    assert!(e.contains("the condition of Hole_size"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "widget": "combo"}),
    );
    assert!(e.contains("\"widget\" is field, slider"), "{e}");
    // A refused form property adds nothing.
    let depth = query(&doc, json!({"query": "document"}))["undo_depth"].clone();
    let e = refused(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Gap", "expression": "1 mm",
               "widget": "checkbox"}),
    );
    assert!(e.contains("a check box is for a boolean"), "{e}");
    assert!(
        query(&doc, json!({"query": "parameters"}))
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["name"] != "Gap")
    );
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo_depth"],
        depth
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Gap", "expression": "1 mm",
               "label": "Clearance", "published": true}),
    );
    assert_eq!(undo_label(&doc), "Add Parameter Gap");
    assert_eq!(parameter(&doc, "Gap")["label"], "Clearance");
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(
        query(&doc, json!({"query": "parameters"}))
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["name"] != "Gap")
    );
}

#[test]
fn renames_rewrite_conditions_and_formulas_and_what_they_use_stays() {
    let mut doc = bracket();
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "Holes", "new_name": "Has_holes"}),
    );
    assert_eq!(parameter(&doc, "Hole_count")["visible_when"], "Has_holes");
    assert_eq!(group(&doc, "Size/Holes")["visible_when"], "Has_holes");
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "Height", "new_name": "Outer_height"}),
    );
    let wall = parameter(&doc, "Wall");
    assert_eq!(wall["formula"], "if(Outer_height > 60 mm; 4 mm; 3 mm)");
    assert_eq!(wall["expression"], wall["formula"]);
    assert_eq!(wall["overridden"], false);
    // What a condition uses cannot be deleted, and says so.
    let used_by = parameter(&doc, "Has_holes")["used_by"].clone();
    assert_eq!(
        used_by,
        json!([
            "the condition of the field Hole_count",
            "the condition of the section Size/Holes"
        ])
    );
    let e = refused(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "Has_holes"}),
    );
    assert!(e.contains("the condition of the field Hole_count"), "{e}");
    // A formula's parameter is used by the formula too.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wall", "expression": "3 mm"}),
    );
    let e = refused(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "Outer_height"}),
    );
    assert!(e.contains("the formula of Wall"), "{e}");
    // A parameter's own condition does not keep it.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Extra", "expression": "1", "unit": "",
               "visible_when": "Extra > 0"}),
    );
    command(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "Extra"}),
    );
}

#[test]
fn a_driven_default_is_overridden_and_reset() {
    let mut doc = bracket();
    let wall = parameter(&doc, "Wall");
    assert_eq!(wall["formula"], "if(Height > 60 mm; 4 mm; 3 mm)");
    assert_eq!(wall["expression"], wall["formula"]);
    assert_eq!(wall["overridden"], false);
    assert_eq!(wall["value"], json!(4.0));
    // By formula it follows.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "value": "50 mm"}),
    );
    assert_eq!(parameter(&doc, "Wall")["value"], json!(3.0));
    // Another expression overrides it; the formula stays.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wall", "value": "5 mm"}),
    );
    let wall = parameter(&doc, "Wall");
    assert_eq!(wall["overridden"], true);
    assert_eq!(wall["formula"], "if(Height > 60 mm; 4 mm; 3 mm)");
    let field = field(&form(&doc), "Wall");
    assert_eq!(field["overridden"], true);
    assert_eq!(field["driven"], false);
    // reset puts the formula back.
    let answer = command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wall", "reset": true}),
    );
    assert_eq!(answer["changed"], json!(["Wall"]));
    assert_eq!(undo_label(&doc), "Reset Wall to its Formula");
    let wall = parameter(&doc, "Wall");
    assert_eq!(wall["overridden"], false);
    assert_eq!(wall["value"], json!(3.0));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(parameter(&doc, "Wall")["value"], json!(5.0));
    // configure with null resets too.
    command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Wall": null}}),
    );
    assert_eq!(parameter(&doc, "Wall")["overridden"], false);
    assert_eq!(undo_label(&doc), "Configure Wall by formula");
    // A formula with an expression keeps the expression.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wall", "formula": "Height / 20",
               "expression": "6 mm"}),
    );
    let wall = parameter(&doc, "Wall");
    assert_eq!(wall["expression"], "6 mm");
    assert_eq!(wall["formula"], "Height / 20");
    assert_eq!(wall["overridden"], true);
    // Alone it is the expression too.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wall", "formula": "Height / 10"}),
    );
    let wall = parameter(&doc, "Wall");
    assert_eq!(wall["expression"], "Height / 10");
    assert_eq!(wall["overridden"], false);
    assert_eq!(wall["value"], json!(5.0));
    // Refused: a formula of itself, a reset without a formula.
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wall", "formula": "Wall + 1 mm"}),
    );
    assert!(e.contains("the formula of Wall uses Wall itself"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "reset": true}),
    );
    assert!(e.contains("Height has no formula to go back to"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "configure", "values": {"Height": null}}),
    );
    assert!(e.contains("Height has no formula to go back to"), "{e}");
    // A formula removed: the expression stays.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Wall", "formula": null}),
    );
    let wall = parameter(&doc, "Wall");
    assert!(wall.get("formula").is_none());
    assert_eq!(wall["expression"], "Height / 10");
}

#[test]
fn the_cascade_moves_an_overridden_option_but_not_one_by_formula() {
    let mut doc = doc();
    for step in [
        json!({"cmd": "add_parameter", "name": "Finish", "expression": "'flat'",
               "values": ["'flat'", "'ribbed'"]}),
        json!({"cmd": "add_parameter", "name": "Depth", "unit": "mm",
               "values": ["100 mm", "150 mm", "200 mm"],
               "formula": "if(Finish = 'ribbed'; 200 mm; 100 mm)"}),
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Finish", "Depth"],
            "rules": [{"name": "Ribbed is deep", "when": "Finish = 'ribbed'",
                       "then": [{"option": "Depth", "min": "150 mm"}]}]}}),
    ] {
        command(&mut doc, step);
    }
    // By formula: driven, never moved.
    let answer = command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Finish": "ribbed"}}),
    );
    assert_eq!(answer["moves"], json!([]));
    assert_eq!(parameter(&doc, "Depth")["value"], json!(200.0));
    command(&mut doc, json!({"cmd": "undo"}));
    // Overridden: a chosen constant the cascade moves.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Depth", "expression": "100 mm"}),
    );
    assert_eq!(parameter(&doc, "Depth")["overridden"], true);
    let answer = command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Finish": "ribbed"}}),
    );
    assert_eq!(answer["moves"][0]["option"], "Depth");
    assert_eq!(answer["moves"][0]["to"], "150 mm");
    // Back to its formula with configure's null.
    command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Depth": null}}),
    );
    let depth = parameter(&doc, "Depth");
    assert_eq!(depth["overridden"], false);
    assert_eq!(depth["value"], json!(200.0));
}

#[test]
fn group_properties_are_kept_renamed_and_dropped() {
    let mut doc = bracket();
    let size = group(&doc, "Size");
    assert_eq!(size["label"], "Overall size");
    assert_eq!(size["help"], "The bracket's outer size");
    assert_eq!(size["published"], true);
    assert_eq!(size["collapsed"], false);
    assert_eq!(size["order"], json!([]));
    let holes = group(&doc, "Size/Holes");
    assert_eq!(holes["collapsed"], true);
    assert_eq!(holes["visible_when"], "Holes");
    assert_eq!(holes["published"], Value::Null);
    // One undo step that recomputes nothing; the same again is none.
    let answer = command(
        &mut doc,
        json!({"cmd": "set_parameter_group_properties", "group": "Size", "icon": "ruler",
               "order": ["Wall", "Width"]}),
    );
    assert_eq!(answer["group"], "Size");
    assert_eq!(undo_label(&doc), "Edit Parameter Group Size");
    let size = group(&doc, "Size");
    assert_eq!(size["icon"], "ruler");
    assert_eq!(size["order"], json!(["Wall", "Width"]));
    let depth = query(&doc, json!({"query": "document"}))["undo_depth"].clone();
    command(
        &mut doc,
        json!({"cmd": "set_parameter_group_properties", "group": "Size", "icon": "ruler"}),
    );
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo_depth"],
        depth
    );
    // Refused: a group that does not exist, an order of another group's.
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter_group_properties", "group": "Legs", "label": "Legs"}),
    );
    assert!(e.contains("there is no parameter group Legs"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter_group_properties", "group": "Size",
               "order": ["Hole_size"]}),
    );
    assert!(
        e.contains("Hole_size is not in the parameter group Size"),
        "{e}"
    );
    let e = refused(
        &mut doc,
        json!({"cmd": "set_parameter_group_properties", "group": "Size",
               "visible_when": "Finish"}),
    );
    assert!(e.contains("the condition of the section Size"), "{e}");
    // null clears one.
    command(
        &mut doc,
        json!({"cmd": "set_parameter_group_properties", "group": "Size", "icon": null}),
    );
    assert_eq!(group(&doc, "Size")["icon"], "");
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(group(&doc, "Size")["icon"], "");
    assert_eq!(group(&doc, "Size")["order"], json!([]));
    // A renamed group keeps them; a deleted one drops them, its subgroup
    // keeps its own.
    command(
        &mut doc,
        json!({"cmd": "rename_parameter_group", "group": "Size", "new_group": "Body"}),
    );
    assert_eq!(group(&doc, "Body")["label"], "Overall size");
    assert_eq!(group(&doc, "Body/Holes")["visible_when"], "Holes");
    command(
        &mut doc,
        json!({"cmd": "delete_parameter_group", "group": "Body"}),
    );
    assert_eq!(group(&doc, "Holes")["label"], "Mounting holes");
    assert_eq!(parameter(&doc, "Width")["published"], false);
}

#[test]
fn groups_and_parameters_take_a_form_order() {
    let mut doc = bracket();
    command(
        &mut doc,
        json!({"cmd": "add_parameter_group", "group": "Extras"}),
    );
    let paths = |doc: &Document<MockKernel>| -> Vec<String> {
        query(doc, json!({"query": "parameter_groups"}))["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["path"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(paths(&doc), ["Size", "Size/Holes", "Extras"]);
    let answer = command(
        &mut doc,
        json!({"cmd": "order_parameter_group", "group": "", "subgroups": ["Extras"],
               "parameters": ["Half", "Finish"]}),
    );
    assert_eq!(answer["group"], "");
    assert_eq!(undo_label(&doc), "Order User Parameters");
    assert_eq!(paths(&doc), ["Extras", "Size", "Size/Holes"]);
    assert_eq!(
        query(&doc, json!({"query": "parameter_groups"}))["order"],
        json!(["Half", "Finish"])
    );
    command(
        &mut doc,
        json!({"cmd": "order_parameter_group", "group": "Size",
               "parameters": ["Holes", "Wall"]}),
    );
    assert_eq!(undo_label(&doc), "Order Parameter Group Size");
    let form = form(&doc);
    assert_eq!(
        names(&form["sections"][0]["fields"]),
        ["Holes", "Wall", "Width", "Height"]
    );
    // The same order again is no step; a stranger is refused.
    let depth = query(&doc, json!({"query": "document"}))["undo_depth"].clone();
    command(
        &mut doc,
        json!({"cmd": "order_parameter_group", "group": "Size",
               "parameters": ["Holes", "Wall"]}),
    );
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo_depth"],
        depth
    );
    let e = refused(
        &mut doc,
        json!({"cmd": "order_parameter_group", "group": "Size", "subgroups": ["Legs"]}),
    );
    assert!(
        e.contains("the parameter group Size has no subgroup Legs"),
        "{e}"
    );
    let e = refused(
        &mut doc,
        json!({"cmd": "order_parameter_group", "group": "", "parameters": ["Width"]}),
    );
    assert!(
        e.contains("Width is not a user parameter of no group"),
        "{e}"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(paths(&doc), ["Size", "Size/Holes", "Extras"]);
}

#[test]
fn the_form_query_gives_sections_fields_and_what_they_allow() {
    let mut doc = bracket();
    let form = form(&doc);
    // The published parameters of no group, then the sections.
    assert_eq!(names(&form["fields"]), ["Finish"]);
    let size = &form["sections"][0];
    assert_eq!(size["group"], "Size");
    assert_eq!(size["label"], "Overall size");
    assert_eq!(size["help"], "The bracket's outer size");
    assert_eq!(size["visible"], true);
    assert_eq!(names(&size["fields"]), ["Width", "Height", "Wall", "Holes"]);
    let holes = &size["sections"][0];
    assert_eq!(holes["group"], "Size/Holes");
    assert_eq!(holes["label"], "Mounting holes");
    assert_eq!(holes["collapsed"], true);
    assert_eq!(holes["visible"], true);
    assert_eq!(names(&holes["fields"]), ["Hole_size", "Hole_count"]);
    assert_eq!(form["sections"].as_array().unwrap().len(), 1);
    // A field as the form panel reads it.
    assert_eq!(
        size["fields"][0],
        json!({"name": "Width", "label": "Width (modules)", "help": "", "type": "integer",
               "unit": "", "widget": "field", "expression": "3", "value": 3.0, "text": "3",
               "formula": null, "overridden": false, "driven": false, "option": true,
               "per_occurrence": false,
               "allowed": {"min": 1.0, "max": 8.0, "step": 1.0,
                           "min_text": "1", "max_text": "8", "step_text": "1",
                           "min_number": 1.0, "max_number": 8.0, "step_number": 1.0},
               "restricted_by": [], "visible": true, "warnings": []})
    );
    // A choice with its labels and pictures, a boolean, a driven default.
    let finish = &form["fields"][0];
    assert_eq!(finish["type"], "choice");
    assert_eq!(finish["widget"], "dropdown");
    assert_eq!(finish["option"], true);
    let allowed = finish["allowed"].as_array().unwrap();
    assert_eq!(allowed.len(), 2);
    assert_eq!(allowed[0]["value"], "flat");
    assert_eq!(allowed[0]["label"], "Flat face");
    assert_eq!(allowed[0]["picture"], "");
    assert_eq!(allowed[1]["label"], "Ribbed face");
    assert_eq!(allowed[1]["picture"], "ribbed.png");
    let holes_field = field(&form, "Holes");
    assert_eq!(holes_field["type"], "boolean");
    assert_eq!(holes_field["widget"], "checkbox");
    assert_eq!(holes_field["value"], json!(1.0));
    let wall = field(&form, "Wall");
    assert_eq!(wall["formula"], "if(Height > 60 mm; 4 mm; 3 mm)");
    assert_eq!(wall["driven"], false);
    assert_eq!(wall["text"], "4 mm");
    assert_eq!(
        field(&form, "Height")["allowed"],
        json!({"min": null, "max": null, "step": null,
               "min_text": null, "max_text": null, "step_text": null,
               "min_number": null, "max_number": null, "step_number": null})
    );
    assert_eq!(
        form["rows"],
        json!([{"name": "Standard", "designation": null}])
    );
    assert_eq!(form["row"], "Standard");
    assert_eq!(form["problems"], json!([]));
    // A formula that is not its default is driven: read-only.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Half", "published": true}),
    );
    let half = field(&form_of(&doc), "Half");
    assert_eq!(half["driven"], true);
    assert_eq!(names(&form_of(&doc)["fields"]), ["Finish", "Half"]);

    // A hidden section is listed, hidden with its fields.
    command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Holes": false}}),
    );
    assert_eq!(undo_label(&doc), "Configure Holes = 0");
    let form = form_of(&doc);
    let holes = &form["sections"][0]["sections"][0];
    assert_eq!(holes["visible"], false);
    assert_eq!(holes["fields"][1]["visible"], false);
    assert_eq!(field(&form, "Width")["visible"], true);
    command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Holes": true}}),
    );

    // The rules narrow an option; no row matches.
    let answer = command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Width": 6}}),
    );
    assert_eq!(answer["moves"][0]["option"], "Finish");
    let form = form_of(&doc);
    let finish = &form["fields"][0];
    assert_eq!(finish["value"], "ribbed");
    assert_eq!(finish["restricted_by"], json!(["Wide is ribbed"]));
    assert_eq!(finish["allowed"].as_array().unwrap().len(), 1);
    assert_eq!(form["row"], Value::Null);

    // A widget that stops fitting shows as the default, with a problem.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Width", "widget": "slider"}),
    );
    assert_eq!(field(&form_of(&doc), "Width")["widget"], "slider");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Width", "max": null}),
    );
    let form = form_of(&doc);
    assert_eq!(field(&form, "Width")["widget"], "field");
    assert_eq!(
        form["problems"],
        json!(["Width: a slider needs a minimum and a maximum; it shows as a field"])
    );
    // A section without a published parameter is not listed.
    command(
        &mut doc,
        json!({"cmd": "set_parameter_group_properties", "group": "Size",
               "published": false}),
    );
    assert_eq!(form_of(&doc)["sections"], json!([]));
}

fn form_of(doc: &Document<MockKernel>) -> Value {
    form(doc)
}

#[test]
fn configure_takes_published_parameters_in_one_step() {
    let mut doc = bracket();
    let depth = query(&doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap();
    let answer = command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Height": "100 mm", "Holes": false,
               "Finish": "ribbed"}}),
    );
    assert_eq!(answer["refused"], Value::Null);
    assert_eq!(
        undo_label(&doc),
        "Configure Finish = ribbed, Height = 100 mm, Holes = 0"
    );
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo_depth"],
        json!(depth + 1)
    );
    assert_eq!(parameter(&doc, "Height")["value"], json!(100.0));
    assert_eq!(parameter(&doc, "Holes")["value"], json!(0.0));
    // The query tries them too.
    let report = query(
        &doc,
        json!({"query": "configure", "values": {"Height": "120 mm"}}),
    );
    assert_eq!(report["refused"], Value::Null);
    // A parameter that is neither an option nor published is refused.
    let e = refused(&mut doc, json!({"cmd": "configure", "values": {"Half": 2}}));
    assert!(
        e.contains("Half is not an option of the configurations nor a published parameter"),
        "{e}"
    );
}

#[test]
fn the_design_file_keeps_types_published_and_form_properties() {
    let mut doc = bracket();
    command(
        &mut doc,
        json!({"cmd": "order_parameter_group", "group": "Size",
               "parameters": ["Wall", "Width"]}),
    );
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let parameters = file["parameters"].as_array().unwrap();
    let in_file = |name: &str| {
        parameters
            .iter()
            .find(|p| p["name"] == name)
            .unwrap()
            .clone()
    };
    // The type only when set, published only when its own flag is.
    assert_eq!(in_file("Width")["type"], "integer");
    assert!(in_file("Height").get("type").is_none());
    assert!(in_file("Width").get("published").is_none());
    assert_eq!(in_file("Finish")["published"], true);
    assert_eq!(in_file("Width")["label"], "Width (modules)");
    assert_eq!(in_file("Hole_count")["visible_when"], "Holes");
    assert_eq!(in_file("Wall")["formula"], "if(Height > 60 mm; 4 mm; 3 mm)");
    assert_eq!(
        in_file("Finish")["value_pictures"],
        json!({"'ribbed'": "ribbed.png"})
    );
    let groups = &file["parameter_group_properties"];
    assert_eq!(
        groups["Size"],
        json!({"label": "Overall size", "help": "The bracket's outer size",
               "published": true, "order": ["Wall", "Width"]})
    );
    assert_eq!(
        groups["Size/Holes"],
        json!({"label": "Mounting holes", "collapsed": true, "visible_when": "Holes"})
    );
    // Read back: the same parameters, groups and form.
    let opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    for what in ["parameters", "parameter_groups", "form"] {
        assert_eq!(
            query(&opened, json!({"query": what})),
            query(&doc, json!({"query": what})),
            "{what}"
        );
    }
    // A design without any of it writes none of it.
    let mut plain = self::doc();
    command(
        &mut plain,
        json!({"cmd": "add_parameter", "name": "Width", "expression": "40 mm",
               "group": "Size"}),
    );
    let text = plain.to_json();
    assert!(!text.contains("parameter_group_properties"), "{text}");
    assert!(!text.contains("published"), "{text}");
    // A widget the program does not know is refused.
    let mut file = file.clone();
    file["parameters"][0]["widget"] = json!("knob");
    let error = Document::from_json(&file.to_string(), MockKernel::default())
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("no widget knob"), "{error}");
}

#[test]
fn a_script_makes_the_form_again() {
    let doc = bracket_parameters();
    let exported = export_script(&doc, None).unwrap();
    let mut replay = self::doc();
    replay
        .run_script(&script_text(&exported.script))
        .unwrap_or_else(|e| panic!("{e}\n{}", script_text(&exported.script)));
    for what in ["parameters", "parameter_groups", "form"] {
        assert_eq!(
            query(&replay, json!({"query": what})),
            query(&doc, json!({"query": what})),
            "{what}"
        );
    }
}

/// A drawer front with one option, Length, its rows with a designation;
/// closed (Only these rows), the rows also set a parameter column, Depth.
fn drawer_front(closed: bool) -> Document<MockKernel> {
    let mut doc = doc();
    let values = |length: &str, depth: &str| {
        if closed {
            json!({"Length": length, "Depth": depth})
        } else {
            json!({"Length": length})
        }
    };
    for step in [
        json!({"cmd": "add_parameter", "name": "Length", "expression": "300 mm",
               "published": true}),
        json!({"cmd": "add_parameter", "name": "Depth", "expression": "12 mm"}),
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Length"], "closed": closed,
            "parameters": if closed { json!(["Depth"]) } else { json!([]) },
            "rows": [
                {"name": "300 mm", "values": values("300 mm", "12 mm"),
                 "designation": "Drawer front 300 mm"},
                {"name": "400 mm", "values": values("400 mm", "14 mm")}]}}),
    ] {
        command(&mut doc, step);
    }
    doc
}

#[test]
fn the_options_choose_a_closed_tables_row() {
    // Only these rows (mitcad#2691, owner 29 November 2026): choosing the
    // options chooses the row, which the form and the Configuration bar
    // show instead of a chooser of their own.
    let mut doc = drawer_front(true);
    let form = form(&doc);
    assert_eq!(form["closed"], true, "{form}");
    assert_eq!(form["rows_by_options"], true, "{form}");
    assert_eq!(form["row"], "300 mm");
    assert_eq!(form["rows"][0]["designation"], "Drawer front 300 mm");
    assert_eq!(
        query(&doc, json!({"query": "configure"}))["rows_by_options"],
        true
    );
    command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Length": "400 mm"}}),
    );
    let form = self::form(&doc);
    assert_eq!(form["row"], "400 mm");
    assert_eq!(form["rows"][1]["designation"], Value::Null);
    assert_eq!(parameter(&doc, "Depth")["value"], json!(14.0));
    // Two rows of one combination cannot be: Only these rows refuses
    // them, so the options always tell its rows apart.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Length"], "closed": true, "parameters": ["Depth"],
            "rows": [
                {"name": "Thin", "values": {"Length": "400 mm", "Depth": "12 mm"}},
                {"name": "Thick", "values": {"Length": "400 mm", "Depth": "14 mm"}}]}}),
    );
    assert!(error.contains("another row has the same Length"), "{error}");
    assert_eq!(self::form(&doc)["rows_by_options"], true);
}

#[test]
fn an_open_tables_rows_are_presets() {
    let doc = drawer_front(false);
    let form = form(&doc);
    assert_eq!(form["closed"], false, "{form}");
    assert_eq!(form["rows_by_options"], false, "{form}");
    assert_eq!(
        query(&doc, json!({"query": "configure"}))["rows_by_options"],
        false
    );
}

/// The `form` query of the design's own with `values` tried.
fn tried(doc: &Document<MockKernel>, values: Value) -> Value {
    query(doc, json!({"query": "form", "values": values}))
}

/// The design as it is: its parameters, its form and its undo steps.
fn design_as_it_is(doc: &Document<MockKernel>) -> Value {
    let document = query(doc, json!({"query": "document"}));
    json!([
        query(doc, json!({"query": "parameters"})),
        form(doc),
        document["undo_depth"],
        document["modified"],
    ])
}

#[test]
fn the_designs_own_form_tries_values_and_changes_nothing() {
    // mitcad#6708: the Form tab's edits held before they are applied.
    let mut doc = bracket();
    let before = design_as_it_is(&doc);
    let plain = form(&doc);
    assert!(plain.get("moves").is_none(), "{plain}");
    assert!(plain.get("refused").is_none(), "{plain}");
    // The conditions follow the values: without holes, no hole fields.
    assert_eq!(field(&plain, "Hole_size")["visible"], true);
    let holes_off = tried(&doc, json!({"Holes": false}));
    assert_eq!(field(&holes_off, "Holes")["expression"], "0");
    assert_eq!(field(&holes_off, "Hole_size")["visible"], false);
    assert_eq!(holes_off["moves"], json!([]));
    assert_eq!(holes_off["refused"], Value::Null);
    // So does a driven default.
    assert_eq!(field(&plain, "Wall")["text"], "4 mm");
    let low = tried(&doc, json!({"Height": "50 mm"}));
    assert_eq!(field(&low, "Height")["text"], "50 mm");
    assert_eq!(field(&low, "Wall")["text"], "3 mm");
    // The cascade's moves, the allowed values and the row.
    assert_eq!(plain["row"], "Standard");
    let wide = tried(&doc, json!({"Width": 6}));
    assert_eq!(field(&wide, "Width")["value"], json!(6.0));
    assert_eq!(field(&wide, "Finish")["value"], "ribbed");
    assert_eq!(
        field(&wide, "Finish")["allowed"].as_array().unwrap().len(),
        1
    );
    assert_eq!(wide["moves"][0]["option"], "Finish", "{wide}");
    assert_eq!(wide["moves"][0]["to"], "ribbed");
    assert_eq!(wide["row"], Value::Null);
    // None of it is the design's.
    assert_eq!(design_as_it_is(&doc), before);
    // configure with the same values gives the form that was tried.
    let answer = command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Width": 6, "Height": "50 mm", "Holes": false}}),
    );
    assert_eq!(answer["refused"], Value::Null);
    let applied = form(&doc);
    command(&mut doc, json!({"cmd": "undo"}));
    let all = tried(&doc, json!({"Width": 6, "Height": "50 mm", "Holes": false}));
    for key in ["fields", "sections", "row", "problems", "warnings"] {
        assert_eq!(all[key], applied[key], "{key}");
    }
    assert_eq!(all["moves"], answer["moves"]);
    assert_eq!(design_as_it_is(&doc)[1], before[1]);
}

#[test]
fn a_formula_back_is_tried_with_null() {
    let mut doc = bracket();
    command(
        &mut doc,
        json!({"cmd": "configure", "values": {"Wall": "5 mm"}}),
    );
    let before = design_as_it_is(&doc);
    assert_eq!(field(&form(&doc), "Wall")["overridden"], true);
    let reset = tried(&doc, json!({"Wall": null}));
    assert_eq!(field(&reset, "Wall")["overridden"], false);
    assert_eq!(field(&reset, "Wall")["text"], "4 mm");
    // The formula follows the other values tried with it.
    let reset = tried(&doc, json!({"Wall": null, "Height": "50 mm"}));
    assert_eq!(field(&reset, "Wall")["text"], "3 mm");
    assert_eq!(design_as_it_is(&doc), before);
}

#[test]
fn values_a_rule_refuses_are_shown_with_the_refusal() {
    let mut doc = bracket();
    let before = design_as_it_is(&doc);
    // Both given: the rule may move neither.
    let values = json!({"Width": 6, "Finish": "flat"});
    let form = tried(&doc, values.clone());
    assert_eq!(form["refused"]["rule"], "Wide is ribbed", "{form}");
    assert_eq!(form["moves"], json!([]));
    assert_eq!(field(&form, "Width")["value"], json!(6.0));
    assert_eq!(field(&form, "Finish")["value"], "flat");
    // Told once: not among the form's problems too.
    assert!(
        !form["problems"]
            .as_array()
            .unwrap()
            .contains(&form["refused"]["text"]),
        "{form}"
    );
    // The command refuses them the same way.
    let answer = command(&mut doc, json!({"cmd": "configure", "values": values}));
    assert_eq!(answer["refused"], form["refused"]);
    assert_eq!(design_as_it_is(&doc), before);
}

#[test]
fn a_closed_tables_row_is_tried_with_its_options() {
    let doc = drawer_front(true);
    let form = tried(&doc, json!({"Length": "400 mm"}));
    assert_eq!(form["row"], "400 mm", "{form}");
    assert_eq!(form["refused"], Value::Null);
    assert_eq!(parameter(&doc, "Length")["value"], json!(300.0));
}

#[test]
fn what_the_form_cannot_try_is_refused_in_words() {
    let doc = bracket();
    let refused = |q: Value| doc.query(&q.to_string()).unwrap_err().to_string();
    let e = refused(json!({"query": "form", "values": {"Half": 2}}));
    assert!(
        e.contains("Half is not an option of the configurations nor a published parameter"),
        "{e}"
    );
    let e = refused(json!({"query": "form", "values": {"Height": "Width * 1 mm"}}));
    assert!(e.contains("is not a constant"), "{e}");
    let e = refused(json!({"query": "form", "values": {"Height": null}}));
    assert!(e.contains("Height has no formula to go back to"), "{e}");
    let e = refused(json!({"query": "form", "parameters": {"Height": "50 mm"}}));
    assert!(e.contains("the design's own form takes values"), "{e}");
    let e = refused(json!({"query": "form", "component": "C0", "values": {"Height": "50 mm"}}));
    assert!(
        e.contains("an inserted component's are tried with parameters"),
        "{e}"
    );
}
