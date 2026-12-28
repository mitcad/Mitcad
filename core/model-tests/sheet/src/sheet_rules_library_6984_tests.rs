// SPDX-License-Identifier: MIT
//! Sheet rules kept in libraries (mitcad#6984, GitHub mitcad/Mitcad#1968)
//! through the JSON api, on the mock kernel: rules of a library picked for a
//! Face become the design's own copy with its origin and need the library
//! no more, a design's rules are saved for its project's other designs, an
//! edited library rule changes a design only on request, the built-in rules
//! are copied and never changed, and an export read back has every field.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::num;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Doc, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Values of rules, as a command gives them.
fn values(thickness: f64) -> Value {
    json!({"thickness": thickness, "bend_radius": 2.5,
           "allowance": {"type": "bend_table", "rows": [
               {"thickness": 1, "radius": 2.5, "angle_deg": 90, "value": 4.6},
               {"thickness": 2, "radius": 2.5, "angle_deg": 90, "value": 5.2}]},
           "reference_side": "back",
           "bend_relief": {"type": "round", "width": 1.25, "depth": 4},
           "corner_relief": {"type": "rectangular", "width": 1.75, "depth": 4.5},
           "process": "metal"})
}

/// Makes rules in This project of `project`; returns what was written.
fn make(doc: &mut Doc, project: &Path, name: &str, thickness: f64) -> Value {
    command(
        doc,
        json!({"cmd": "sheet_rules_library.new", "library": "project", "project": text(project),
               "rules": {"name": name, "category": "Brake",
                         "material": {"id": "steel", "name": "Steel"},
                         "rules": values(thickness)}}),
    )
}

/// A design with a 40 x 20 rectangle, and the command that makes a Face of
/// it with `rules`.
fn sketch(rules: Value) -> (Doc, Value) {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
        .unwrap()
        .region;
    let add = json!({"cmd": "add_feature", "def": {"type": "sheet_face", "rules": rules,
        "profiles": [{"sketch": sketch, "region": region}]}});
    (doc, add)
}

fn choice(place: &str, id: &Value, project: &Path) -> Value {
    json!({"library_rules": {"library": place, "id": id, "project": text(project)}})
}

/// A design with a Face (F3) whose rules (F2) are the library's `id`.
fn face_of(place: &str, id: &Value, project: &Path) -> Doc {
    let (mut doc, add) = sketch(choice(place, id, project));
    let added = command(&mut doc, add);
    assert_eq!(added["rules"], "F2", "{added}");
    doc
}

/// The values of the design's rules `uid` now.
fn values_now(doc: &Doc, uid: &str) -> Value {
    query(doc, json!({"query": "sheet_rules", "feature": uid}))["rules"].clone()
}

fn def(doc: &Doc, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))["def"].clone()
}

fn library(doc: &Doc, project: &Path) -> Value {
    query(
        doc,
        json!({"query": "sheet_rules_library", "project": text(project)}),
    )
}

/// The rules a place lists.
fn listed(doc: &Doc, project: &Path, place: &str) -> Vec<Value> {
    library(doc, project)["places"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["library"] == place)
        .unwrap()["rules"]
        .as_array()
        .unwrap()
        .clone()
}

/// The newer version offered for the design's rules at `index`.
fn offered(doc: &Doc, project: &Path, index: usize) -> Value {
    library(doc, project)["design"][index]
        .get("update")
        .cloned()
        .unwrap_or(Value::Null)
}

fn files(project: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> =
        std::fs::read_dir(project.join("print-library").join("sheet-rules"))
            .map(|entries| entries.map(|e| e.unwrap().path()).collect())
            .unwrap_or_default();
    files.sort();
    files
}

fn assert_values(got: &Value, wanted: &Value) {
    for field in ["thickness", "bend_radius"] {
        assert_eq!(got[field].as_f64(), wanted[field].as_f64(), "{field}");
    }
    for relief in ["bend_relief", "corner_relief"] {
        assert_eq!(got[relief]["type"], wanted[relief]["type"], "{relief}");
        for field in ["width", "depth"] {
            assert_eq!(
                got[relief][field].as_f64(),
                wanted[relief][field].as_f64(),
                "{relief}.{field}"
            );
        }
    }
    assert_eq!(got["reference_side"], wanted["reference_side"]);
    assert_eq!(got["process"], wanted["process"]);
    let (got, wanted) = (&got["allowance"], &wanted["allowance"]);
    assert_eq!(got["type"], wanted["type"]);
    let rows = |a: &Value| -> Vec<Vec<f64>> {
        a["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                ["thickness", "radius", "angle_deg", "value"]
                    .iter()
                    .map(|k| r[*k].as_f64().unwrap())
                    .collect()
            })
            .collect()
    };
    assert_eq!(rows(got), rows(wanted));
}

#[test]
fn a_face_takes_library_rules_and_needs_the_library_no_more() {
    let project = unique_temp_dir("sheet-rules-pick");
    let made = make(
        &mut Document::new(MockKernel::default()),
        &project,
        "Brake 1.5",
        1.5,
    );
    assert_eq!(made["version"], 1);
    let (mut doc, add) = sketch(choice("project", &made["id"], &project));
    // The preview takes them too, and adds nothing.
    let preview: Value = serde_json::from_str(&doc.preview(&add.to_string()).unwrap()).unwrap();
    assert_eq!(preview["status"], "ok", "{preview}");
    assert_eq!(doc.features().count(), 1);
    let steps = doc.undo_depth();
    command(&mut doc, add);
    assert_eq!(
        doc.undo_depth(),
        steps + 1,
        "the rules and the Face at once"
    );
    let names: Vec<String> = doc.features().map(|f| f.name.clone()).collect();
    assert_eq!(names, ["Sketch1", "Brake 1.5", "SheetFace1"]);
    assert_values(&values_now(&doc, "F2"), &values(1.5));
    let origin = def(&doc, "F2")["origin"].clone();
    assert_eq!(
        origin,
        json!({"library": "project", "id": made["id"], "name": "Brake 1.5", "version": 1})
    );

    // Another computer: the same file, no library.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    let elsewhere = unique_temp_dir("sheet-rules-elsewhere");
    assert_eq!(opened.status(FeatureUid(3)), Some(&FeatureStatus::Ok));
    assert_values(&values_now(&opened, "F2"), &values(1.5));
    let design = library(&opened, &elsewhere)["design"].clone();
    assert_eq!(design[0]["origin"], origin);
    assert!(design[0].get("update").is_none(), "{design}");

    doc.undo();
    assert_eq!(doc.features().count(), 1, "Undo takes both back");
}

#[test]
fn library_rules_that_are_gone_or_mixed_with_values_are_refused() {
    let project = unique_temp_dir("sheet-rules-gone");
    let (mut doc, mut add) = sketch(choice("project", &json!("nowhere"), &project));
    let error = refused(&mut doc, add.clone());
    assert!(error.contains("no longer has these sheet rules"), "{error}");
    add["def"]["rules"]["thickness"] = json!(3);
    let error = refused(&mut doc, add);
    assert!(error.contains("leave out `thickness`"), "{error}");
    assert_eq!(doc.features().count(), 1);
}

#[test]
fn a_designs_rules_saved_to_the_project_are_offered_in_its_other_designs() {
    let project = unique_temp_dir("sheet-rules-save");
    let mut rules = values(2.0);
    rules["thickness"] = json!("Sheet");
    let (mut doc, add) = sketch(rules);
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Sheet", "value": "1 mm + 1 mm"}),
    );
    command(&mut doc, add);
    let steps = doc.undo_depth();
    let saved = command(
        &mut doc,
        json!({"cmd": "sheet_rules_library.save", "feature": "F2", "library": "project",
               "project": text(&project), "rules": {"category": "Brake"}}),
    );
    assert_eq!(doc.undo_depth(), steps + 1);
    // The value the parameter had, not the parameter.
    let other = Document::new(MockKernel::default());
    let offered = listed(&other, &project, "project");
    assert_eq!(offered.len(), 1);
    assert_eq!(offered[0]["id"], saved["id"]);
    assert_eq!(offered[0]["category"], "Brake");
    assert_values(&offered[0]["rules"], &values(2.0));
    assert!(offered[0]["rules"].get("origin").is_none());
    let picked = face_of("project", &saved["id"], &project);
    assert_values(&values_now(&picked, "F2"), &values(2.0));
    // The design's own rules are the item's now, and still follow Sheet.
    assert_eq!(def(&doc, "F2")["origin"]["id"], saved["id"]);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Sheet", "expression": "1 mm"}),
    );
    assert_eq!(values_now(&doc, "F2")["thickness"], 1.0);
    doc.undo();
    // Undo takes back the file with the link.
    doc.undo();
    assert!(def(&doc, "F2").get("origin").is_none());
    assert!(files(&project).is_empty());
    doc.redo();
    assert_eq!(files(&project).len(), 1);
}

#[test]
fn an_edited_library_rule_changes_a_design_only_when_it_is_taken() {
    let project = unique_temp_dir("sheet-rules-update");
    let mut editor = Document::new(MockKernel::default());
    let made = make(&mut editor, &project, "Brake", 1.5);
    let mut doc = face_of("project", &made["id"], &project);
    let edit = |editor: &mut Doc, rules: Value| {
        command(
            editor,
            json!({"cmd": "sheet_rules_library.edit", "library": "project", "id": made["id"],
                   "project": text(&project), "rules": rules}),
        )
    };
    // A new name or category is no new version.
    let renamed = edit(
        &mut editor,
        json!({"name": "Big brake", "category": "Old", "material": null}),
    );
    assert_eq!(renamed["version"], 1);
    assert_eq!(offered(&doc, &project, 0), Value::Null);
    assert_eq!(
        listed(&doc, &project, "project")[0]["material"],
        Value::Null
    );

    assert_eq!(
        edit(&mut editor, json!({"rules": values(1.8)}))["version"],
        2
    );
    assert_values(&values_now(&doc, "F2"), &values(1.5));
    assert_eq!(offered(&doc, &project, 0)["version"], 2);
    // Keep This Design's Settings: that version is offered no more.
    let own = json!({"features": ["F2"], "project": text(&project)});
    let with = |cmd: &str| {
        let mut command = own.clone();
        command["cmd"] = json!(cmd);
        command
    };
    command(&mut doc, with("sheet_rules_library.keep"));
    assert_eq!(offered(&doc, &project, 0), Value::Null);
    assert_values(&values_now(&doc, "F2"), &values(1.5));
    let error = refused(&mut doc, with("sheet_rules_library.update"));
    assert!(error.contains("no newer version"), "{error}");

    // The next one is, and is taken as one undo step.
    edit(&mut editor, json!({"rules": values(2.0)}));
    assert_eq!(offered(&doc, &project, 0)["version"], 3);
    let steps = doc.undo_depth();
    command(&mut doc, with("sheet_rules_library.update"));
    assert_eq!(doc.undo_depth(), steps + 1);
    assert_values(&values_now(&doc, "F2"), &values(2.0));
    assert_eq!(doc.status(FeatureUid(3)), Some(&FeatureStatus::Ok));
    let origin = def(&doc, "F2")["origin"].clone();
    assert_eq!(origin["version"], 3);
    assert!(origin.get("declined").is_none(), "{origin}");
    assert_eq!(offered(&doc, &project, 0), Value::Null);
    doc.undo();
    assert_values(&values_now(&doc, "F2"), &values(1.5));

    // Detached rules keep their values and are never offered one.
    command(
        &mut doc,
        json!({"cmd": "sheet_rules_library.detach", "feature": "F2"}),
    );
    assert!(def(&doc, "F2").get("origin").is_none());
    assert_values(&values_now(&doc, "F2"), &values(1.5));
    assert_eq!(offered(&doc, &project, 0), Value::Null);
    let error = refused(
        &mut doc,
        json!({"cmd": "sheet_rules_library.detach", "feature": "F2"}),
    );
    assert!(error.contains("come from no library"), "{error}");
}

#[test]
fn a_change_of_a_value_detaches_the_designs_rules() {
    let project = unique_temp_dir("sheet-rules-change");
    let made = make(
        &mut Document::new(MockKernel::default()),
        &project,
        "Brake",
        2.0,
    );
    let mut doc = face_of("project", &made["id"], &project);
    let edit = |change: Value| {
        let mut def = values(2.0);
        def["type"] = json!("sheet_rules");
        for (key, value) in change.as_object().unwrap() {
            def[key] = value.clone();
        }
        json!({"cmd": "edit_feature", "uid": "F2", "def": def})
    };
    // The same thickness in centimetres is the same.
    command(&mut doc, edit(json!({"thickness": "0.2 cm"})));
    assert_eq!(def(&doc, "F2")["origin"]["id"], made["id"]);
    command(&mut doc, edit(json!({"bend_radius": 3})));
    assert!(def(&doc, "F2").get("origin").is_none());
    assert_eq!(values_now(&doc, "F2")["bend_radius"], 3.0);
    // The library's rules chosen for them again: linked again.
    let mut chosen = choice("project", &made["id"], &project);
    chosen["type"] = json!("sheet_rules");
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": chosen}),
    );
    assert_eq!(def(&doc, "F2")["origin"]["id"], made["id"]);
    assert!(def(&doc, "F2")["origin"].get("chosen").is_none());
    assert_values(&values_now(&doc, "F2"), &values(2.0));
}

#[test]
fn built_in_rules_are_copied_and_never_changed() {
    let project = unique_temp_dir("sheet-rules-built-in");
    let mut doc = Document::new(MockKernel::default());
    let built_in = listed(&doc, &project, "built_in");
    let steel = built_in
        .iter()
        .find(|r| r["name"] == "Steel 1 mm")
        .expect("Steel 1 mm is built in");
    assert_eq!(steel["read_only"], true);
    for (cmd, rules) in [
        ("edit", json!({"name": "Mine"})),
        ("delete", Value::Null),
        ("new", json!({"name": "Mine", "rules": values(1.0)})),
    ] {
        let mut change = json!({"cmd": format!("sheet_rules_library.{cmd}"),
                                "library": "built_in"});
        if cmd != "new" {
            change["id"] = steel["id"].clone();
        }
        if !rules.is_null() {
            change["rules"] = rules;
        }
        let error = refused(&mut doc, change);
        assert!(error.contains("built-in"), "{cmd}: {error}");
    }
    let copy = command(
        &mut doc,
        json!({"cmd": "sheet_rules_library.duplicate", "library": "built_in", "id": steel["id"],
               "to": "project", "project": text(&project)}),
    );
    assert_ne!(copy["id"], steel["id"]);
    command(
        &mut doc,
        json!({"cmd": "sheet_rules_library.edit", "library": "project", "id": copy["id"],
               "project": text(&project), "rules": {"rules": values(1.0)}}),
    );
    let mine = listed(&doc, &project, "project");
    assert_eq!(mine[0]["name"], "Steel 1 mm");
    assert_eq!(mine[0]["read_only"], false);
    assert_values(&mine[0]["rules"], &values(1.0));
    assert_eq!(listed(&doc, &project, "built_in"), built_in);
    // A second copy of the same place gets a number.
    let again = command(
        &mut doc,
        json!({"cmd": "sheet_rules_library.duplicate", "library": "project", "id": copy["id"],
               "project": text(&project)}),
    );
    assert_eq!(again["name"], "Steel 1 mm (2)");
    // A built-in rule is picked as any other.
    let picked = face_of("built_in", &steel["id"], &project);
    assert_eq!(values_now(&picked, "F2")["thickness"], 1.0);
}

#[test]
fn an_export_read_back_has_every_field() {
    let project = unique_temp_dir("sheet-rules-export");
    let mut doc = Document::new(MockKernel::default());
    make(&mut doc, &project, "Brake", 1.5);
    command(
        &mut doc,
        json!({"cmd": "sheet_rules_library.new", "library": "project", "project": text(&project),
               "rules": {"name": "Carton", "rules": {
                   "thickness": 3, "bend_radius": 0.5,
                   "allowance": {"type": "crease_table", "flute": "B", "rows": [
                       {"thickness": 3, "flute": "B", "direction": "along", "side": "inner",
                        "deduction": 2.5},
                       {"thickness": 3, "allowance": 5.5}]},
                   "reference_side": "front",
                   "bend_relief": {"type": "slit", "width": 0, "depth": 0},
                   "corner_relief": {"type": "round", "width": 1, "depth": 2},
                   "process": "board", "kerf": 0.3, "flute": "B"}}}),
    );
    let before = listed(&doc, &project, "project");
    let file = text(&project.join("rules.json"));
    let export = |ids: Value| {
        let mut export = json!({"cmd": "sheet_rules_library.export", "library": "project",
                                "project": text(&project), "path": file});
        if !ids.is_null() {
            export["ids"] = ids;
        }
        export
    };
    assert_eq!(
        command(&mut doc, export(json!([before[1]["id"]])))["count"],
        1
    );
    let steps = doc.undo_depth();
    assert_eq!(command(&mut doc, export(Value::Null))["count"], 2);
    assert_eq!(doc.undo_depth(), steps, "an export changes no design");

    let other = unique_temp_dir("sheet-rules-export-other");
    let import = |clashes: Option<&str>| {
        let mut import = json!({"cmd": "sheet_rules_library.import", "library": "project",
                                "project": text(&other), "path": file});
        if let Some(clashes) = clashes {
            import["clashes"] = json!(clashes);
        }
        import
    };
    command(&mut doc, import(None));
    let kept = ["id", "version", "name", "category", "material", "rules"];
    let after = listed(&doc, &other, "project");
    assert_eq!(after.len(), 2);
    for (before, after) in before.iter().zip(&after) {
        for field in kept {
            assert_eq!(before[field], after[field], "{field}");
        }
    }
    // Again: nothing to do. With one changed there, asked about once.
    let again = command(&mut doc, import(None));
    assert_eq!(again["matched"].as_array().map(Vec::len), Some(2));
    let brake = after.iter().find(|r| r["name"] == "Brake").unwrap();
    command(
        &mut doc,
        json!({"cmd": "sheet_rules_library.edit", "library": "project", "id": brake["id"],
               "stamp": brake["stamp"], "project": text(&other), "rules": {"rules": values(2.0)}}),
    );
    let plan = query(
        &doc,
        json!({"query": "sheet_rules_library_import", "library": "project",
               "project": text(&other), "path": file}),
    );
    assert_eq!(plan["clashes"], json!(["Brake"]));
    assert!(refused(&mut doc, import(None)).contains("Keep Existing"));
    command(&mut doc, import(Some("keep_both")));
    let names: Vec<Value> = listed(&doc, &other, "project")
        .iter()
        .map(|r| r["name"].clone())
        .collect();
    assert_eq!(names, ["Carton", "Brake", "Brake (2)"]);
}

#[test]
fn a_file_changed_since_it_was_shown_is_not_written_over() {
    let project = unique_temp_dir("sheet-rules-stamp");
    let mut doc = Document::new(MockKernel::default());
    let made = make(&mut doc, &project, "Brake", 1.5);
    let shown = listed(&doc, &project, "project")[0]["stamp"].clone();
    let file = files(&project).remove(0);
    let changed = std::fs::read_to_string(&file)
        .unwrap()
        .replace("Brake\"", "Press\"");
    std::fs::write(&file, &changed).unwrap();
    for cmd in ["edit", "delete"] {
        let mut change = json!({"cmd": format!("sheet_rules_library.{cmd}"), "library": "project",
                                "id": made["id"], "project": text(&project), "stamp": shown});
        if cmd == "edit" {
            change["rules"] = json!({"name": "Mine"});
        }
        let error = refused(&mut doc, change);
        assert!(error.contains("changed outside MitCad"), "{cmd}: {error}");
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), changed);
    // A file that cannot be read is named, and the others are listed.
    std::fs::write(file.with_file_name("broken.json"), "{").unwrap();
    let read = library(&doc, &project);
    assert_eq!(read["problems"].as_array().map(Vec::len), Some(1), "{read}");
    assert!(
        read["problems"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("broken.json")
    );
    assert_eq!(listed(&doc, &project, "project").len(), 1);
}

#[test]
fn the_rules_of_the_sheets_material_are_marked() {
    let project = unique_temp_dir("sheet-rules-material");
    let mut doc = Document::new(MockKernel::default());
    let marked = |doc: &Doc| -> Vec<String> {
        listed(doc, &project, "built_in")
            .iter()
            .filter(|r| r["for_material"] == true)
            .map(|r| r["category"].as_str().unwrap().to_owned())
            .collect()
    };
    // No material chosen: no rules are nearer than others.
    assert!(marked(&doc).is_empty());
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "aluminum"}),
    );
    assert_eq!(marked(&doc), ["Aluminum"; 4]);
    // Rules never set the material.
    let steel = json!("mitcad-steel-10");
    let doc = face_of("built_in", &steel, &project);
    assert_eq!(library(&doc, &project)["material"], Value::Null);
}

#[test]
fn a_standard_boxs_rules_stay_the_boxs() {
    let project = unique_temp_dir("sheet-rules-box");
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_standard_box", "style": "fefco_0421", "length": 300, "width": 200,
               "height": 100, "board": "c_flute", "radius": 0.5, "tabs": 2}),
    );
    assert_eq!(library(&doc, &project)["design"], json!([]));
    let error = refused(
        &mut doc,
        json!({"cmd": "sheet_rules_library.save", "feature": "F1", "library": "project",
               "project": text(&project)}),
    );
    assert!(error.contains("standard box"), "{error}");
    assert!(files(&project).is_empty());
}
