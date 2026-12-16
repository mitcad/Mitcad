// SPDX-License-Identifier: MIT
//! A part cut to length whose design has no length option (mitcad#4462):
//! a library version written before its parts cut to length had their
//! length as an option (the parts library before 2.12.0) stores a rod's
//! design with its length L and no configuration table, its manifest's
//! `build.length` declaring the length. `library_show` and
//! `library_configure`, what Insert from Library asks, offer the length
//! all the same, within the manifest's shortest and longest, and name the
//! part by it; a design with the option and a part not cut to length read
//! as before. Nothing goes over the network; skipped without git.

use serde_json::{Value, json};

use super::remote::{slashes, system_git};
use super::*;
use crate::library::{LibraryCache, api};
use crate::remote::GitCli;

fn library_command(cache: &LibraryCache, git: Option<&GitCli>, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, git, None).unwrap()).unwrap()
}

fn design(commands: &[Value]) -> String {
    let mut doc = Document::new(MockKernel::default());
    for command in commands {
        doc.command(&command.to_string())
            .unwrap_or_else(|e| panic!("{command}: {e}"));
    }
    doc.to_json()
}

/// A threaded rod of 1980 mm: its diameter D and length L, and with
/// `option` the length an option with its stock length a row.
fn rod(option: bool) -> String {
    let mut commands = vec![
        json!({"cmd": "add_parameter", "name": "D", "expression": "8 mm"}),
        json!({"cmd": "add_parameter", "name": "L", "expression": "1980 mm"}),
    ];
    if option {
        commands.push(json!({"cmd": "set_configurations", "configurations": {
            "options": ["L"], "default": "1980 mm",
            "rows": [{"name": "1980 mm", "values": {"L": "1980 mm"}}]}}));
    }
    design(&commands)
}

fn rod_entry(id: &str) -> Value {
    json!({"id": id, "path": format!("linear/{id}.mitcad"),
           "name": "Trapezoidal threaded spindle TR8x1.5 right-hand", "category": "linear",
           "designation": "Spindle TR8x1.5 L={L}",
           "build": {"role": "linear",
               "length": {"parameter": "L", "min": "20 mm", "max": "1980 mm", "stock": ["1980 mm"]},
               "frames": [{"name": "end_a", "kind": "end"}, {"name": "end_b", "kind": "end"}],
               "linear": {"kind": "screw", "size": "Tr8x1.5", "lead": "1.5 mm", "pitch": "1.5 mm"}}})
}

/// A library of a rod without the option (`old-rod`), one with it
/// (`new-rod`) and a block not cut to length, recorded and tagged.
fn write_library(dir: &Path) {
    fs::create_dir_all(dir.join("linear")).unwrap();
    let manifest = json!({"format": "mitcad-library", "version": 1, "id": "test-rods",
    "name": "Test rods", "license": "MIT",
    "categories": [{"id": "linear", "name": "Motion/Linear"}],
    "components": [
        rod_entry("old-rod"),
        rod_entry("new-rod"),
        {"id": "block", "path": "linear/block.mitcad", "name": "Block", "category": "linear"}
    ]});
    fs::write(dir.join("mitcad-library.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("LICENSE"), "MIT\n").unwrap();
    fs::write(dir.join("linear/old-rod.mitcad"), rod(false)).unwrap();
    fs::write(dir.join("linear/new-rod.mitcad"), rod(true)).unwrap();
    let block = design(&[json!({"cmd": "add_parameter", "name": "L", "expression": "40 mm"})]);
    fs::write(dir.join("linear/block.mitcad"), block).unwrap();
    git(dir, &["init", "-q"]).unwrap();
    git(dir, &["add", "-A"]).unwrap();
    git(dir, &["commit", "-q", "-m", "Rods"]).unwrap();
    git(dir, &["tag", "v1.0.0"]).unwrap();
}

#[test]
fn a_rod_without_a_length_option_offers_its_length() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("cut-length-4462");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("rods");
    write_library(&dir);
    let url = slashes(&dir);
    let fetched = library_command(
        &cache,
        Some(&cli),
        json!({"cmd": "library_fetch", "url": url}),
    );
    assert_eq!(fetched["error"], Value::Null, "{fetched}");

    // library_show: the old rod's table has its length an option (an open
    // table without rows), with the manifest's limits.
    let shown = library_command(&cache, None, json!({"cmd": "library_show", "url": url}));
    let component = |id: &str| {
        shown["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap_or_else(|| panic!("{id} in {shown}"))
            .clone()
    };
    let old = component("old-rod");
    assert_eq!(old["configurations"]["options"], json!(["L"]), "{old}");
    assert_eq!(old["configurations"]["closed"], json!(false), "{old}");
    assert_eq!(old["configurations"]["rows"], json!([]), "{old}");
    assert_eq!(old["options"][0]["name"], "L", "{old}");
    assert_eq!(old["options"][0]["domain"]["kind"], "range", "{old}");
    assert_eq!(old["options"][0]["domain"]["min"], json!(20.0), "{old}");
    assert_eq!(old["options"][0]["domain"]["max"], json!(1980.0), "{old}");
    // The rod with the option reads as before: its own table and row.
    let new = component("new-rod");
    assert_eq!(new["configurations"]["options"], json!(["L"]), "{new}");
    assert_eq!(new["configurations"]["default"], "1980 mm", "{new}");
    assert_eq!(new["configurations"]["rows"].as_array().unwrap().len(), 1);
    // A part not cut to length gets no options.
    let block = component("block");
    assert_eq!(block["configurations"], Value::Null, "{block}");

    // library_configure: the length tried, the part named by it.
    let configure = |id: &str, values: Value| {
        library_command(
            &cache,
            None,
            json!({"cmd": "library_configure", "url": url, "component": id, "values": values}),
        )
    };
    let at = configure("old-rod", json!({"L": "360 mm"}));
    assert_eq!(at["error"], Value::Null, "{at}");
    assert_eq!(at["options"][0]["name"], "L", "{at}");
    assert_eq!(at["options"][0]["value"], json!(360.0), "{at}");
    assert_eq!(at["designation"], "Spindle TR8x1.5 L=360", "{at}");
    assert_eq!(at["refused"], Value::Null, "{at}");
    // The start values (none tried): its design's length.
    let start = configure("old-rod", json!({}));
    assert_eq!(start["options"][0]["value"], json!(1980.0), "{start}");
    assert_eq!(start["designation"], "Spindle TR8x1.5 L=1980", "{start}");
    // The rod with the option: as before.
    let new_at = configure("new-rod", json!({"L": "360 mm"}));
    assert_eq!(new_at["designation"], "Spindle TR8x1.5 L=360", "{new_at}");
    let block_at = configure("block", json!({}));
    assert_eq!(block_at["options"], json!([]), "{block_at}");
}
