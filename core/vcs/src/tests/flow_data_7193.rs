// SPDX-License-Identifier: MIT
//! The flow data of a library's designs (mitcad#7193): `library_check`
//! looks at them in every row and gives each path's drop, and the index
//! says which laws a component has and whether all its paths are known; an
//! index written before it kept them still answers.

use serde_json::{Value, json};

use super::library_index_6102::publish;
use super::remote::{slashes, system_git};
use super::*;
use crate::library::index::{LIBRARY_INDEX, LibraryIndex};
use crate::library::{LibraryCache, api};

fn library_command(cache: &LibraryCache, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, None, None).unwrap()).unwrap()
}

/// A valve with its bore and Kv in the rows DN20 and DN25, and the block
/// `data`; none for null.
fn valve(data: Value) -> String {
    let mut doc = Document::new(MockKernel::default());
    let mut steps = vec![
        json!({"cmd": "add_parameter", "name": "D", "expression": "20 mm"}),
        json!({"cmd": "add_parameter", "name": "K", "expression": "6.3", "unit": ""}),
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 40, "width": 30, "height": 30, "operation": "new_body"}}),
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["D", "K"], "default": "DN20",
            "rows": [{"name": "DN20", "values": {"D": "20 mm", "K": "6.3"}},
                     {"name": "DN25", "values": {"D": "25 mm", "K": "150"}}]}}),
    ];
    for (name, z) in [("end_a", 0), ("end_b", 40)] {
        steps.push(json!({"cmd": "add_feature", "def": {"type": "joint_origin",
            "geometry": {"origin": [0, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
            "mount": {"name": name, "kind": "face"}}}));
    }
    if !data.is_null() {
        steps.push(json!({"cmd": "set_flow_data", "data": data,
                          "sources": {"sheet": {"text": "A data sheet, edition 1"}}}));
    }
    for step in &steps {
        doc.command(&step.to_string())
            .unwrap_or_else(|e| panic!("{step}: {e}"));
    }
    doc.to_json()
}

fn block(laws: Value) -> Value {
    json!({"ends": {"end_a": {"bore": "D"}, "end_b": {"bore": "D"}},
           "paths": [{"id": "main", "from": "end_a", "to": "end_b", "laws": laws}]})
}

fn write_library(dir: &Path, designs: &[(&str, String)]) {
    fs::create_dir_all(dir.join("parts")).unwrap();
    let components: Vec<Value> = designs
        .iter()
        .map(|(id, _)| {
            json!({"id": id, "path": format!("parts/{id}.mitcad"), "name": id,
                   "category": "parts"})
        })
        .collect();
    let manifest = json!({"format": "mitcad-library", "version": 1, "id": "test-flow",
        "name": "Test flow", "license": "MIT",
        "categories": [{"id": "parts", "name": "Parts"}], "components": components});
    fs::write(dir.join("mitcad-library.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("LICENSE"), "MIT\n").unwrap();
    for (id, text) in designs {
        fs::write(dir.join(format!("parts/{id}.mitcad")), text).unwrap();
    }
}

fn texts(answer: &Value, key: &str) -> Vec<String> {
    let list = answer[key].as_array().unwrap();
    list.iter()
        .map(|t| t.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_library_check_looks_at_the_flow_data_of_every_row() {
    let scratch = Scratch::new("flow-check");
    let dir = scratch.join("library");
    let kv = json!([{"kind": "kv", "kv": "K", "source": "sheet"}]);
    write_library(
        &dir,
        &[
            ("valve", valve(block(kv))),
            ("bare", valve(block(json!([{"kind": "kv", "kv": "K"}])))),
            ("plain", valve(Value::Null)),
        ],
    );
    let cache = LibraryCache::new(scratch.join("cache"));
    let answer = library_command(&cache, json!({"cmd": "library_check", "dir": dir}));
    assert_eq!(answer["ok"], false, "{answer}");
    let errors = texts(&answer, "errors");
    assert_eq!(
        errors,
        ["bare: flow data: a law of the path main has no source"],
        "one text for both rows"
    );
    // A Kv of 150 in a bore of 25 mm, in that row only.
    let warnings = texts(&answer, "warnings");
    assert!(
        warnings.iter().any(|w| w.starts_with("valve: flow data:")
            && w.contains("a Kv of 150")
            && w.ends_with("(in DN25)")),
        "{warnings:?}"
    );
    // 1 m/s in 20 mm is 1.131 m³/h: (1.131 / 6.3)² bar.
    let drops = texts(&answer, "drops");
    assert_eq!(drops.len(), 4, "{drops:?}");
    assert!(
        drops[0].starts_with("valve DN20: main at 1 m/s (1.13 m³/h of water): 3.2"),
        "{drops:?}"
    );
}

#[test]
fn an_index_says_which_laws_a_component_has() {
    let scratch = Scratch::new("flow-index");
    let dir = scratch.join("library");
    let kv = json!([{"kind": "kv", "kv": "K", "source": "sheet"}]);
    write_library(
        &dir,
        &[
            ("valve", valve(block(kv))),
            ("unknown", valve(block(Value::Null))),
            ("plain", valve(Value::Null)),
        ],
    );
    let cache = LibraryCache::new(scratch.join("cache"));
    let written = library_command(&cache, json!({"cmd": "library_index", "dir": dir}));
    assert_eq!(written["ok"], true, "{written}");
    let path = dir.join(LIBRARY_INDEX);
    let index = LibraryIndex::parse(&fs::read(&path).unwrap()).unwrap();
    let of = |id: &str| {
        index.designs[&format!("parts/{id}.mitcad")]
            .flow
            .clone()
            .unwrap()
    };
    assert_eq!(of("valve").laws, ["kv"]);
    assert!(of("valve").any && of("valve").all_known);
    assert!(of("unknown").any && !of("unknown").all_known);
    assert!(!of("plain").any);
    let matches = |answer: Value| {
        !texts(&answer, "errors")
            .iter()
            .any(|e| e.contains("index does not match"))
    };
    assert!(matches(library_command(
        &cache,
        json!({"cmd": "library_check", "dir": dir})
    )));

    // An index written before it kept them is no error.
    let mut older: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for entry in older["designs"].as_object_mut().unwrap().values_mut() {
        entry.as_object_mut().unwrap().remove("flow").unwrap();
    }
    fs::write(&path, older.to_string()).unwrap();
    assert!(matches(library_command(
        &cache,
        json!({"cmd": "library_check", "dir": dir})
    )));
}

/// What `library_show` tells of a component's flow data, read from its
/// design and from the index: the same.
#[test]
fn the_lists_say_which_laws_a_component_has() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("flow-lists");
    let dir = scratch.join("library");
    let kv = json!([{"kind": "kv", "kv": "K", "source": "sheet"}]);
    write_library(
        &dir,
        &[
            ("valve", valve(block(kv))),
            ("unknown", valve(block(Value::Null))),
            ("plain", valve(Value::Null)),
        ],
    );
    let cache = LibraryCache::new(scratch.join("cache"));
    for (version, with_index) in [("v1.0.0", false), ("v1.1.0", true)] {
        if with_index {
            let written = library_command(&cache, json!({"cmd": "library_index", "dir": dir}));
            assert_eq!(written["ok"], true, "{written}");
        }
        publish(&cache, &cli, &dir, version);
        let shown = library_command(&cache, json!({"cmd": "library_show", "url": slashes(&dir)}));
        let flows: Vec<&Value> = shown["components"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| &c["flow"])
            .collect();
        assert_eq!(
            flows,
            [
                &json!({"laws": ["kv"], "all_known": true}),
                &json!({"laws": [], "all_known": false}),
                &Value::Null
            ],
            "{version}: {shown}"
        );
    }
}
