// SPDX-License-Identifier: MIT
//! Edit Study's command takes a body off a study with the body's own
//! settings (mitcad#7014): the study material, the mesh size, the plastic
//! body of a nonlinear study and the law of a drop study; the heat and the
//! emissivity of a cooling study (mitcad#7706).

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

/// A block, Base, with a second one on it, Lid.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (z, name) in [(0, "Base"), (10, "Lid")] {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box",
                "plane": {"origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                "corner": [0, 0], "length": 10, "width": 10, "height": 10,
                "operation": "new_body"}}),
        );
        let uid = if name == "Base" { "F1.b0" } else { "F2.b0" };
        command(
            &mut doc,
            json!({"cmd": "rename_body", "uid": uid, "name": name}),
        );
    }
    doc
}

/// A study of both blocks with `parts`, which are settings of the Lid.
fn study(kind: &str, parts: Value) -> Document<MockKernel> {
    let mut doc = design();
    let mut add = json!({"cmd": "add_simulation_study", "name": "S", "kind": kind,
        "bodies": ["F1.b0", "F2.b0"], "auto_contacts": false});
    for (part, value) in parts.as_object().unwrap() {
        add[part] = value.clone();
    }
    command(&mut doc, add);
    doc
}

fn kept(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "simulation_studies"}))[0].clone()
}

/// Takes the Lid off as Edit Study does: the query tells what goes, OK does
/// it, one Undo brings the Lid and its setting back.
fn lid_off(kind: &str, parts: Value, setting: &str, at: &str) {
    let mut doc = study(kind, parts);
    let before = kept(&doc);
    let list = |study: &Value| study.pointer(at).cloned().unwrap_or(json!([]));
    assert_eq!(list(&before).as_array().unwrap().len(), 1, "{before}");
    let rows = json!([{"body": "F2.b0", "body_name": "Lid", "setting": setting}]);
    let asked = query(
        &doc,
        json!({"query": "simulation_bodies_off", "study": "S", "bodies": ["F1.b0"]}),
    );
    assert_eq!(asked, json!({"settings": rows}));
    assert_eq!(kept(&doc), before, "asking changes nothing");
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "S", "new_name": "S",
            "bodies": ["F1.b0"]}),
    );
    assert_eq!(edited["name"], json!("S"));
    assert_eq!(edited["settings_off"], rows);
    let after = kept(&doc);
    assert_eq!(after["bodies"], json!([{"body": "F1.b0"}]));
    assert_eq!(list(&after), json!([]), "{after}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(kept(&doc), before);
}

#[test]
fn each_setting_goes_with_its_body() {
    let parts = json!({"materials": [{"body": "F2.b0", "material": "aluminum"}]});
    lid_off("static", parts, "material", "/materials");
    let parts = json!({"mesh": {"local": [{"bodies": ["F2.b0"], "size": 2}]}});
    lid_off("static", parts, "mesh_size", "/mesh/local");
    let parts = json!({"nonlinear": {"plastic": [{"body": "F2.b0", "tangent_modulus": 100}]}});
    lid_off("nonlinear", parts, "plastic", "/nonlinear/plastic");
    let parts = json!({"drop": {"height": 1000, "bodies": [{"body": "F2.b0", "elastic": true}]}});
    lid_off("drop", parts, "drop_law", "/drop/bodies");
}

/// A heated Lid with an emissivity of its own goes off a cooling study with
/// both (mitcad#7706); a command that gives the cooling itself has it as given.
#[test]
fn a_heated_body_goes_off_a_cooling_study() {
    let base = json!({"body": "F1.b0", "power": 2.0});
    let cooling = json!({"ambient": 30,
        "heat": [base, {"body": "F2.b0", "power": 5}],
        "emissivities": [{"body": "F2.b0", "emissivity": 0.5}]});
    let mut doc = study("cooling", json!({"cooling": cooling}));
    let before = kept(&doc);
    let rows = json!([
        {"body": "F2.b0", "body_name": "Lid", "setting": "heat"},
        {"body": "F2.b0", "body_name": "Lid", "setting": "emissivity"}
    ]);
    let asked = query(
        &doc,
        json!({"query": "simulation_bodies_off", "study": "S", "bodies": ["F1.b0"]}),
    );
    assert_eq!(asked, json!({"settings": rows}));
    let edit = json!({"cmd": "edit_simulation_study", "name": "S", "bodies": ["F1.b0"]});
    let edited = command(&mut doc, edit.clone());
    assert_eq!(edited["settings_off"], rows);
    let after = kept(&doc);
    assert_eq!(after["bodies"], json!([{"body": "F1.b0"}]));
    assert_eq!(after["cooling"]["heat"], json!([base]));
    assert!(after["cooling"].get("emissivities").is_none(), "{after}");
    assert_eq!(after["cooling"]["ambient"], json!(30.0));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(kept(&doc), before);

    let mut own = edit;
    own["cooling"] = json!({"heat": [{"body": "F1.b0", "power": 3}]});
    let edited = command(&mut doc, own);
    assert!(edited.get("settings_off").is_none(), "{edited}");
    let heat = json!([{"body": "F1.b0", "power": 3.0}]);
    assert_eq!(kept(&doc)["cooling"]["heat"], heat);
}
