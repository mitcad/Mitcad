// SPDX-License-Identifier: MIT
//! Components not for print services (mitcad#2214): a manifest's
//! `non_printable` on the library (every component) and on a component
//! (over the library's, both ways), printable by default; a value that is
//! not true or false refuses the manifest with the reason; `library_show`
//! answers it per component and the resolver gives it to the model, which
//! records it on the part. Nothing goes over the network; the parts that
//! fetch are skipped without git.

use std::sync::Arc;

use serde_json::{Value, json};

use super::remote::{slashes, system_git};
use super::*;
use crate::library::{LibraryCache, LibraryResolver, api};
use mitcad_model::{InsertOptions, LibraryPart};

fn library_command(cache: &LibraryCache, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, None, None).unwrap()).unwrap()
}

/// A block 4 mm wide, `L` (10 mm) high, without a table.
fn block() -> String {
    let mut doc = Document::new(MockKernel::default());
    for command in [
        json!({"cmd": "add_parameter", "name": "L", "expression": "10 mm"}),
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": "4 mm", "height": "4 mm"}),
        json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
            "extent": {"type": "distance", "distance": "L"}, "operation": "new_body"}}),
    ] {
        doc.command(&command.to_string()).unwrap();
    }
    doc.to_json()
}

/// A supplier's library of three handles: the library not for print
/// services, `spacer` allowed by its own `false`, `knob` taking the
/// library's.
fn handles_manifest(library: Option<Value>) -> Value {
    let mut manifest = json!({"format": "mitcad-library", "version": 1, "id": "test-handles",
    "name": "Test handles", "license": "CC-BY-4.0", "authors": ["Handle makers"],
    "components": [
        {"id": "handle", "path": "handles/handle.mitcad", "name": "Handle", "non_printable": true},
        {"id": "spacer", "path": "handles/spacer.mitcad", "name": "Spacer", "non_printable": false},
        {"id": "knob", "path": "handles/knob.mitcad", "name": "Knob"}
    ]});
    if let Some(flag) = library {
        manifest["non_printable"] = flag;
    }
    manifest
}

/// A library folder with the three handles and `manifest`, recorded with
/// git and tagged `v1.0.0` when `record`.
fn write_library(dir: &Path, manifest: &Value, record: bool) {
    fs::create_dir_all(dir.join("handles")).unwrap();
    fs::write(dir.join("mitcad-library.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("LICENSE"), "CC-BY-4.0\n").unwrap();
    for name in ["handle", "spacer", "knob"] {
        fs::write(dir.join(format!("handles/{name}.mitcad")), block()).unwrap();
    }
    if record {
        git(dir, &["init", "-q"]).unwrap();
        git(dir, &["add", "-A"]).unwrap();
        git(dir, &["commit", "-q", "-m", "Handles"]).unwrap();
        git(dir, &["tag", "v1.0.0"]).unwrap();
    }
}

#[test]
fn library_show_and_the_resolver_give_the_flag() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-print-show");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("handles");
    write_library(&dir, &handles_manifest(Some(json!(true))), true);
    let url = slashes(&dir);
    let fetched: Value = serde_json::from_str(
        &api::command(
            &json!({"cmd": "library_fetch", "url": url}).to_string(),
            &cache,
            Some(&cli),
            None,
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(fetched["error"], Value::Null, "{fetched}");

    // library_show: the component's flag, else the library's.
    let shown = library_command(&cache, json!({"cmd": "library_show", "url": url}));
    let flag = |id: &str| {
        shown["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()["non_printable"]
            .clone()
    };
    assert_eq!(flag("handle"), true, "{shown}");
    assert_eq!(flag("spacer"), false, "{shown}");
    assert_eq!(flag("knob"), true, "{shown}");

    // Inserted through the resolver: the part's record keeps it; the
    // allowed one records none.
    let resolver = Arc::new(LibraryResolver::new(cache.clone()));
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(resolver));
    let mut insert = |component: &str| {
        let part = LibraryPart {
            library: "test-handles".to_owned(),
            url: url.clone(),
            rev: "v1.0.0".to_owned(),
            component: component.to_owned(),
            config: None,
            standard: String::new(),
            part: None,
        };
        let (uid, _) = doc
            .insert_library_component(&part, &InsertOptions::default())
            .unwrap();
        uid
    };
    let knob = insert("knob");
    let spacer = insert("spacer");
    let record = |uid| {
        doc.assembly()
            .component(uid)
            .unwrap()
            .library
            .clone()
            .unwrap()
    };
    assert!(record(knob).non_printable);
    assert!(!record(spacer).non_printable);
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let text = saved.to_string();
    assert_eq!(text.matches("\"non_printable\":true").count(), 1, "{text}");
}
