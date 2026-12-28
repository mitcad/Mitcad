// SPDX-License-Identifier: MIT
//! A dynamic block reference's values of 2D drafting (mitcad#5191)
//! through the JSON commands, on the synthetic door of
//! `tools/ui-scripts/drafting-dynamic-door.dxf` (its graph holds every
//! parameter and action kind MitCad decodes; its reference has the handle
//! 28): `drafting_dynamic_blocks` gives the parameters and the reference's
//! values, `drafting_set_dynamic_value` sets one as one undo step and a
//! visibility state set afterwards keeps it, the command line's Dynamic
//! Value sets one and its Visibility State keeps it, a value the parameter
//! does not take is refused in words, and the drawing written as DXF reads
//! back with its values.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The door's file.
fn door_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tools/ui-scripts/drafting-dynamic-door.dxf")
}

/// A design with the door's file read as the drawing D1.
fn door() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": door_file().to_str().unwrap(),
               "name": "Door"}),
    );
    doc
}

/// The reference's values in a drawing, by parameter name.
/// The drawing is its id (`D1`) as the API gives it.
fn values(doc: &Document<MockKernel>, drawing: impl Into<Value>) -> serde_json::Map<String, Value> {
    let r = query(
        doc,
        json!({"query": "drafting_dynamic_blocks", "drawing": drawing.into(),
               "references": ["28"]}),
    );
    r["references"][0]["values"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"))
        .iter()
        .map(|v| {
            (
                v["parameter"].as_str().unwrap().to_owned(),
                v["value"].clone(),
            )
        })
        .collect()
}

fn set(doc: &mut Document<MockKernel>, parameter: &str, value: Value) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_set_dynamic_value", "drawing": "D1", "reference": "28",
               "parameter": parameter, "value": value}),
    )
}

fn line_input(doc: &mut Document<MockKernel>, input: Value) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
    )
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    line_input(doc, json!({"input": "text", "text": text}))
}

#[test]
fn the_door_s_parameters_and_its_reference_s_values_are_listed() {
    let doc = door();
    let r = query(
        &doc,
        json!({"query": "drafting_dynamic_blocks", "drawing": "D1", "references": ["28"]}),
    );
    let block = &r["blocks"][0];
    let kinds: Vec<&str> = block["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "linear",
            "flip",
            "base_point",
            "visibility",
            "xy",
            "alignment",
            "lookup",
            "horizontal_constraint",
            "vertical_constraint"
        ],
        "{r}"
    );
    let width = &block["parameters"][0];
    assert_eq!(width["label"], "Door Size");
    assert_eq!(width["values"]["list"], json!([24.0, 28.0, 32.0, 36.0]));
    let types: Vec<&str> = block["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["stretch", "move", "flip", "scale", "lookup"], "{r}");
    let values = values(&doc, "D1");
    assert_eq!(values["Width"], json!(30.0));
    assert_eq!(values["Hinge"], "Left");
    assert_eq!(values["Visibility State"], "Open");
    assert_eq!(values["Size"], json!([30.0, 5.0]));
    assert_eq!(values["Sizes"], "Unlisted");
}

#[test]
fn a_value_is_set_as_one_step_and_a_visibility_state_keeps_it() {
    let mut doc = door();
    let r = set(&mut doc, "Door Size", json!(36));
    assert_eq!(r["parameter"], "Width", "{r}");
    assert_eq!(r["value"], json!(36.0));
    assert_eq!(r["record"], false);
    assert_eq!(r["reset"], false);
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert_eq!(undo, "Set Width to 36");
    let values_now = values(&doc, "D1");
    assert_eq!(values_now["Width"], json!(36.0));
    assert_eq!(values_now["Sizes"], "Wide");

    // A visibility state keeps the stretch, and a flip keeps both.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_set_visibility_state", "drawing": "D1", "reference": "28",
               "state": "closed"}),
    );
    assert_eq!(r["reset"], false, "{r}");
    set(&mut doc, "hinge", json!("Right"));
    let values_now = values(&doc, "D1");
    assert_eq!(values_now["Width"], json!(36.0));
    assert_eq!(values_now["Visibility State"], "Closed");
    assert_eq!(values_now["Hinge"], "Right");

    // Undone one step at a time.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(values(&doc, "D1")["Hinge"], "Left");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(values(&doc, "D1")["Visibility State"], "Open");
    assert_eq!(values(&doc, "D1")["Width"], json!(36.0));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(values(&doc, "D1")["Width"], json!(30.0));
}

#[test]
fn a_lookup_row_and_an_xy_value_are_set() {
    let mut doc = door();
    let r = set(&mut doc, "Door Sizes", json!("narrow"));
    assert_eq!(r["value"], "Narrow", "{r}");
    set(&mut doc, "Size", json!([36, 6]));
    let values_now = values(&doc, "D1");
    assert_eq!(values_now["Width"], json!(24.0));
    assert_eq!(values_now["Sizes"], "Narrow");
    assert_eq!(values_now["Size"], json!([36.0, 6.0]));
}

#[test]
fn a_value_the_parameter_does_not_take_is_refused_in_words() {
    let mut doc = door();
    let cases = [
        (
            "Door Size",
            json!(25),
            "is not one of those “Door Size” takes",
        ),
        ("W", json!(20), "constraints drive “W”"),
        ("Depth", json!(20), "has no parameter “Depth”"),
        ("Hinge", json!("Up"), "has no state “Up”"),
        ("Size", json!(30), "horizontal and a vertical distance"),
    ];
    for (parameter, value, why) in cases {
        let error = refused(
            &mut doc,
            json!({"cmd": "drafting_set_dynamic_value", "drawing": "D1", "reference": "28",
                   "parameter": parameter, "value": value}),
        );
        assert!(error.contains(why), "{parameter}: {error}");
    }
    assert_eq!(values(&doc, "D1")["Width"], json!(30.0));
}

#[test]
fn the_command_line_sets_a_value_and_a_visibility_state_that_keeps_it() {
    let mut doc = door();
    let r = typed(&mut doc, "dynamic_value");
    assert_eq!(
        r["prompt"]["prompt"], "Select a dynamic block reference",
        "{r}"
    );
    let r = line_input(&mut doc, json!({"input": "point", "at": [110.0, 102.0]}));
    assert_eq!(r["prompt"]["prompt"], "Parameter", "{r}");
    let r = typed(&mut doc, "door size");
    assert_eq!(r["prompt"]["prompt"], "Door Size", "{r}");
    let r = typed(&mut doc, "32");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(values(&doc, "D1")["Width"], json!(32.0));
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert_eq!(undo, "Dynamic Value in the model space of Door");

    // Visibility State typed on it: shown closed, the width kept.
    let r = typed(&mut doc, "visibility_state");
    assert_eq!(
        r["prompt"]["prompt"], "Select a dynamic block reference",
        "{r}"
    );
    let r = line_input(&mut doc, json!({"input": "point", "at": [110.0, 102.0]}));
    assert_eq!(r["prompt"]["prompt"], "Visibility state", "{r}");
    let r = typed(&mut doc, "closed");
    assert_eq!(r["ended"], "finished", "{r}");
    let values_now = values(&doc, "D1");
    assert_eq!(values_now["Visibility State"], "Closed");
    assert_eq!(values_now["Width"], json!(32.0));
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert_eq!(undo, "Visibility State in the model space of Door");
}

#[test]
fn a_changed_reference_is_written_as_dxf_and_read_back_with_its_values() {
    let dir = unique_temp_dir("drafting-dynamic-5191");
    let path = dir.join("door.dxf");
    let mut doc = door();
    set(&mut doc, "Door Size", json!(36));
    set(&mut doc, "Hinge", json!("Right"));
    set(&mut doc, "Size", json!([36, 6]));
    command(
        &mut doc,
        json!({"cmd": "drafting_set_visibility_state", "drawing": "D1", "reference": "28",
               "state": "Closed"}),
    );
    let before = values(&doc, "D1");
    for version in ["r2010", "r2018"] {
        command(
            &mut doc,
            json!({"cmd": "drafting_export_dxf", "drawing": "D1",
                   "path": path.to_str().unwrap(), "version": version}),
        );
        let r = command(
            &mut doc,
            json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(),
                   "name": format!("Again {version}")}),
        );
        assert_eq!(values(&doc, r["drawing"].clone()), before, "{version}: {r}");
    }
}

/// The changes of mitcad#5205 alone: the door's reference with a
/// distance set, with a flip set, and stretched with a visibility state
/// set.
const CHANGES: [(&str, &str); 3] = [
    (
        "distance",
        "the door's dynamic block reference with its distance (Door Size) set to 36",
    ),
    (
        "flip",
        "the door's dynamic block reference with its flip (Hinge) set to Right",
    ),
    (
        "visibility",
        "the door's dynamic block reference stretched (Door Size 36), its visibility state \
         set to Closed",
    ),
];

/// Makes one of the changes on the door's reference.
fn change(doc: &mut Document<MockKernel>, which: &str) {
    match which {
        "distance" => {
            set(doc, "Door Size", json!(36));
        }
        "flip" => {
            set(doc, "Hinge", json!("Right"));
        }
        _ => {
            set(doc, "Door Size", json!(36));
            command(
                doc,
                json!({"cmd": "drafting_set_visibility_state", "drawing": "D1",
                       "reference": "28", "state": "Closed"}),
            );
        }
    }
}

/// Each change alone written as DXF in R2010 and R2018 reads back with
/// its values (mitcad#5205). With `MITCAD_DXF_PROBE_DIR` set, the six
/// files are kept under `5191/` (`<change>-<version>.dxf`), with
/// `5191/manifest.tsv` naming each, its version and what it holds, for a
/// strict reader's probe (`probe-dxf.ps1`, mitcad#5193).
#[test]
fn each_change_written_as_dxf_reads_back_and_is_kept_for_a_strict_reader() {
    let probe = std::env::var_os("MITCAD_DXF_PROBE_DIR").map(|p| PathBuf::from(p).join("5191"));
    let dir = match &probe {
        Some(probe) => {
            std::fs::create_dir_all(probe).unwrap();
            probe.clone()
        }
        None => unique_temp_dir("drafting-dynamic-5205"),
    };
    let mut manifest = String::from("file\tversion\tholds\n");
    for (which, holds) in CHANGES {
        let mut doc = door();
        change(&mut doc, which);
        let before = values(&doc, "D1");
        for version in ["r2010", "r2018"] {
            let file = format!("{which}-{version}.dxf");
            let path = dir.join(&file);
            command(
                &mut doc,
                json!({"cmd": "drafting_export_dxf", "drawing": "D1",
                       "path": path.to_str().unwrap(), "version": version}),
            );
            let r = command(
                &mut doc,
                json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(),
                       "name": format!("Again {which} {version}")}),
            );
            assert_eq!(
                values(&doc, r["drawing"].clone()),
                before,
                "{which} {version}: {r}"
            );
            manifest.push_str(&format!("{file}\t{version}\t{holds}\n"));
        }
    }
    if let Some(probe) = probe {
        std::fs::write(probe.join("manifest.tsv"), manifest).unwrap();
    }
}
