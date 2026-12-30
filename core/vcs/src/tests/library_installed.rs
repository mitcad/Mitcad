// SPDX-License-Identifier: MIT
//! The libraries on this computer as the model's resolver lists them
//! (mitcad#2691, `LinkResolver::installed_libraries`): a fetched library
//! at its newest version with a configurable component (its options, rows,
//! default row and published parameters) and a plain one, answered by the
//! `installed_libraries` query, whose id, version and component insert the
//! configurable one with a boolean option written true. Nothing goes over
//! the network; the test is skipped without git.

use std::sync::Arc;

use serde_json::{Value, json};

use super::remote::{slashes, system_git};
use super::*;
use crate::library::{LibraryCache, LibraryResolver, api};
use mitcad_model::LinkResolver;
use mitcad_model_api::DocumentApi;

const SQUARE: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// A box `Width` wide, 60 mm deep and `Height` high; with `options`, the
/// options Width, Height and Lid (a boolean), the rows Small and Large
/// (Small the default) and Width published.
fn design(options: bool) -> String {
    let mut doc = Document::new(MockKernel::default());
    let mut commands = vec![
        json!({"cmd": "add_parameter", "name": "Width", "expression": "100 mm"}),
        json!({"cmd": "add_parameter", "name": "Height", "expression": "50 mm"}),
        json!({"cmd": "add_parameter", "name": "Lid", "expression": "1"}),
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": "Width", "height": 60}),
        json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": "F1", "region": SQUARE}],
            "extent": {"type": "distance", "distance": "Height"}, "operation": "new_body"}}),
    ];
    if options {
        commands.push(json!({"cmd": "set_configurations", "configurations": {
        "options": ["Width", "Height", "Lid"], "default": "Small",
        "rows": [
            {"name": "Small", "values": {"Width": "100 mm", "Height": "50 mm", "Lid": "1"}},
            {"name": "Large", "values": {"Width": "200 mm", "Height": "80 mm", "Lid": "0"}}
        ]}}));
        commands.push(json!({"cmd": "set_parameter", "name": "Width", "published": true}));
    }
    for command in commands {
        doc.command(&command.to_string())
            .unwrap_or_else(|e| panic!("{command}: {e}"));
    }
    doc.to_json()
}

fn query(doc: &Document<MockKernel>, request: Value) -> Value {
    serde_json::from_str(&doc.query(&request.to_string()).unwrap()).unwrap()
}

/// A library folder with a configurable cable box and a plain spacer,
/// recorded with git and tagged `v1.0.0`.
fn write_library(dir: &Path) {
    fs::create_dir_all(dir.join("boxes")).unwrap();
    let manifest = json!({"format": "mitcad-library", "version": 1, "id": "test-boxes",
    "name": "Test boxes", "license": "MIT",
    "categories": [{"id": "boxes", "name": "Storage/Boxes"}],
    "components": [
        {"id": "cable-box", "path": "boxes/cable-box.mitcad", "name": "Cable box",
         "category": "boxes"},
        {"id": "spacer", "path": "boxes/spacer.mitcad", "name": "Spacer",
         "category": "boxes"}
    ]});
    fs::write(dir.join("mitcad-library.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("LICENSE"), "MIT\n").unwrap();
    fs::write(dir.join("boxes/cable-box.mitcad"), design(true)).unwrap();
    fs::write(dir.join("boxes/spacer.mitcad"), design(false)).unwrap();
    git(dir, &["init", "-q"]).unwrap();
    git(dir, &["add", "-A"]).unwrap();
    git(dir, &["commit", "-q", "-m", "Boxes"]).unwrap();
    git(dir, &["tag", "v1.0.0"]).unwrap();
}

#[test]
fn the_installed_libraries_are_listed_with_their_components() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-installed");
    let cache = LibraryCache::new(scratch.join("cache"));
    let resolver = LibraryResolver::new(cache.clone());
    // None before one is fetched.
    assert_eq!(resolver.installed_libraries(), Ok(Vec::new()));
    let dir = scratch.join("boxes");
    write_library(&dir);
    let fetch = json!({"cmd": "library_fetch", "url": slashes(&dir)});
    let fetched = api::command(&fetch.to_string(), &cache, Some(&cli), None).unwrap();
    let fetched: Value = serde_json::from_str(&fetched).unwrap();
    assert_eq!(fetched["error"], Value::Null, "{fetched}");

    let installed = resolver.installed_libraries().unwrap();
    assert_eq!(installed.len(), 1, "{installed:?}");
    let library = &installed[0];
    assert_eq!(library.id, "test-boxes");
    assert_eq!(library.name, "Test boxes");
    assert_eq!(library.label, "v1.0.0");
    assert_eq!(library.rev.len(), 40);
    let names: Vec<&str> = library.components.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(names, ["cable-box", "spacer"]);
    let cable_box = &library.components[0];
    assert_eq!(cable_box.name, "Cable box");
    assert_eq!(cable_box.category, "boxes");
    assert_eq!(cable_box.options, ["Width", "Height", "Lid"]);
    assert_eq!(cable_box.rows, ["Small", "Large"]);
    assert_eq!(cable_box.default_row.as_deref(), Some("Small"));
    assert_eq!(cable_box.published, ["Width"]);
    let spacer = &library.components[1];
    assert!(spacer.options.is_empty() && spacer.rows.is_empty() && spacer.published.is_empty());

    // The model's query, and an insert of what it names.
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(resolver)));
    let answer = query(
        &doc,
        json!({"query": "installed_libraries", "detail": true}),
    );
    let listed = &answer["libraries"][0];
    assert_eq!(listed["id"], "test-boxes", "{answer}");
    assert_eq!(listed["components"][0]["configurable"], true, "{answer}");
    assert_eq!(listed["components"][1]["configurable"], false, "{answer}");
    assert_eq!(listed["components"][0]["rows"], json!(["Small", "Large"]));
    let insert = json!({"cmd": "insert_component",
                        "library": {"id": listed["id"], "rev": listed["rev"],
                                    "component": listed["components"][0]["id"]},
                        "parameters": {"Width": 150, "Lid": false}});
    let inserted: Value = serde_json::from_str(&doc.command(&insert.to_string()).unwrap()).unwrap();
    assert_eq!(inserted["refused"], Value::Null, "{inserted}");
    let component = inserted["component"].as_str().unwrap();
    let options = query(&doc, json!({"query": "configure", "component": component}));
    let lid = options["options"]
        .as_array()
        .unwrap()
        .iter()
        .find(|option| option["name"] == "Lid")
        .unwrap_or_else(|| panic!("{options}"));
    assert_eq!(lid["value"].as_f64(), Some(0.0), "{options}");
}
