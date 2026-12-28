// SPDX-License-Identifier: MIT
//! One component of a library asked for, and what was read of the designs
//! kept (mitcad#7269): `library_show` with `component` answers with that
//! component's entry as the whole library's answer has it and reads its
//! design alone, once in the process; the versions alone read none;
//! `library_configure`, `library_build_candidates`, the installed libraries
//! and the Build parts read no design a second time; an updated library
//! gives its new data at once; and the pictures of several tiles open the
//! repository once. Counted, never timed. Nothing goes over the network;
//! skipped without git.

use serde_json::{Value, json};

use super::library_index_6102::{case, design, library_command, pin, publish, rod};
use super::remote::{slashes, system_git};
use super::*;
use crate::library::kept_designs::KeptDesigns;
use crate::library::{LibraryCache, LibraryResolver, OPENED};
use mitcad_model::LinkResolver;

/// The plain blocks beside the components looked at: a library where
/// reading them all shows.
const BLOCKS: usize = 24;

/// The designs this test has read from repositories.
fn reads() -> usize {
    KeptDesigns::shared().reads()
}

/// A bracket sold in two sizes only, the length its open option.
fn bracket() -> String {
    design(&[
        json!({"cmd": "add_parameter", "name": "w", "expression": "20 mm"}),
        json!({"cmd": "add_parameter", "name": "L", "expression": "40 mm"}),
        json!({"cmd": "set_configurations", "configurations": {
        "options": ["w", "L"], "closed": true, "open": ["L"], "default": "20",
        "rows": [{"name": "20", "values": {"w": "20 mm"}},
                 {"name": "30", "values": {"w": "30 mm"}}]}}),
    ])
}

/// The library folder: a closed table, an open one with a form, a design of
/// several parts, a threaded rod cut to length, a Build part of two rows
/// and the blocks. `mark` is in the pin's part numbers.
fn write_library(dir: &Path, mark: &str) {
    fs::create_dir_all(dir.join("parts")).unwrap();
    let mut components = vec![
        json!({"id": "bracket", "path": "parts/bracket.mitcad", "name": "Bracket", "category": "parts"}),
        json!({"id": "pin", "path": "parts/pin.mitcad", "name": "Pin", "category": "parts",
               "designation": "Pin {d} x {L}", "preview": "parts/pin.png",
               "row_previews": {"M4x10": "parts/pin-10.png"}}),
        json!({"id": "case", "path": "parts/case.mitcad", "name": "Case", "category": "parts",
               "parts": [{"id": "shell", "name": "Shell", "bodies": ["Shell"]},
                         {"id": "lid", "name": "Lid", "bodies": ["Lid"], "mounts": ["foot"]}]}),
        json!({"id": "rod", "path": "parts/rod.mitcad", "name": "Rod", "category": "parts",
               "build": {"role": "linear",
                   "length": {"parameter": "L", "min": "20 mm", "max": "1980 mm"},
                   "frames": [{"name": "end_a", "kind": "end"}, {"name": "end_b", "kind": "end"}],
                   "linear": {"kind": "screw", "size": "Tr8x1.5", "lead": "1.5 mm", "pitch": "1.5 mm"}}}),
    ];
    let block = design(&[json!({"cmd": "add_parameter", "name": "a", "expression": "5 mm"})]);
    for n in 0..BLOCKS {
        let path = format!("parts/block-{n}.mitcad");
        fs::write(dir.join(&path), &block).unwrap();
        components.push(json!({"id": format!("block-{n}"), "path": path,
                               "name": format!("Block {n}"), "category": "parts"}));
    }
    let manifest = json!({"format": "mitcad-library", "version": 1, "id": "test-one",
    "name": "Test one", "license": "MIT", "authors": ["Mitcad developers"],
    "suppliers": [{"id": "acme", "name": "Acme"}],
    "categories": [{"id": "parts", "name": "Parts"}],
    "components": components});
    fs::write(dir.join("mitcad-library.json"), manifest.to_string()).unwrap();
    fs::write(dir.join("LICENSE"), "MIT\n").unwrap();
    fs::write(dir.join(".gitattributes"), "* -text\n").unwrap();
    fs::write(dir.join("parts/bracket.mitcad"), bracket()).unwrap();
    fs::write(dir.join("parts/pin.mitcad"), pin(mark)).unwrap();
    fs::write(dir.join("parts/case.mitcad"), case()).unwrap();
    fs::write(dir.join("parts/rod.mitcad"), rod()).unwrap();
    for (name, mark) in [("pin", "whole"), ("pin-10", "row")] {
        let mut png = b"\x89PNG\r\n\x1a\n ".to_vec();
        png.extend(mark.bytes());
        fs::write(dir.join(format!("parts/{name}.png")), png).unwrap();
    }
}

/// The components looked at one by one.
const LOOKED_AT: [&str; 5] = ["bracket", "pin", "case", "rod", "block-7"];

#[test]
fn one_component_is_answered_from_its_design_alone() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-show-one");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("parts");
    let url = slashes(&dir);
    let run = |command: Value| library_command(&cache, None, command);
    let show =
        |component: &str| run(json!({"cmd": "library_show", "url": url, "component": component}));
    write_library(&dir, "a");
    publish(&cache, &cli, &dir, "v1.0.0");

    // The versions alone, and an id the version does not have: no design.
    let before = reads();
    for none in ["", "gone"] {
        let shown = show(none);
        assert_eq!(shown["components"], json!([]), "{shown}");
        assert_eq!(shown["versions"].as_array().unwrap().len(), 1, "{shown}");
        assert_eq!(shown["manifest"]["name"], "Test one");
    }
    // A component as the search has it, for a tile: none either.
    let tile = run(
        json!({"cmd": "library_show", "url": url, "component": "pin",
               "read_designs": false}),
    );
    assert_eq!(tile["components"][0]["name"], "Pin", "{tile}");
    assert_eq!(tile["components"][0].get("configurations"), None);
    assert_eq!(reads() - before, 0);

    // One component: its design, and that once.
    let one: Vec<Value> = LOOKED_AT.iter().map(|id| show(id)).collect();
    assert_eq!(reads() - before, LOOKED_AT.len());
    for (id, first) in LOOKED_AT.iter().zip(&one) {
        assert_eq!(&show(id), first);
        // What the pickers ask of it next reads no design either.
        let configured = run(json!({"cmd": "library_configure", "url": url, "component": id}));
        assert_eq!(configured["component"], json!(id), "{configured}");
    }
    assert_eq!(reads() - before, LOOKED_AT.len());

    // The whole library: the others are read, and the entries and the rest
    // of the answer are the same.
    let whole = run(json!({"cmd": "library_show", "url": url}));
    assert_eq!(reads() - before, 4 + BLOCKS);
    let all = whole["components"].as_array().unwrap();
    assert_eq!(all.len(), 4 + BLOCKS);
    for (id, first) in LOOKED_AT.iter().zip(&one) {
        let entry = all.iter().find(|c| c["id"] == *id).unwrap();
        assert_eq!(first["components"], json!([entry]));
        let mut rest = first.clone();
        rest["components"] = whole["components"].clone();
        assert_eq!(rest, whole);
    }
    // The scenario has what the designs give.
    let entry = |n: usize| &one[n]["components"][0];
    assert_eq!(entry(0)["configurations"]["closed"], true);
    assert_eq!(entry(0)["configurations"]["open"], json!(["L"]));
    assert_eq!(
        entry(1)["configurations"]["rows"][1]["part_number"],
        "P-16-a"
    );
    assert_eq!(entry(1)["options"].as_array().unwrap().len(), 2);
    assert_eq!(entry(2)["parts"][1]["frames"], json!(["foot"]));
    assert_eq!(entry(3)["options"][0]["name"], "L");
    assert_eq!(entry(3)["modeled_threads"], false);
    assert_eq!(entry(4).get("configurations"), None);

    // The manifest without its list of the components.
    let head = run(
        json!({"cmd": "library_show", "url": url, "component": "pin",
                          "manifest_components": false}),
    );
    let mut manifest = whole["manifest"].clone();
    manifest.as_object_mut().unwrap().remove("components");
    assert_eq!(head["manifest"], manifest);
    assert_eq!(head["components"], one[1]["components"]);

    // With an index the answers are the same, and no design is read.
    let written = run(json!({"cmd": "library_index", "dir": dir}));
    assert_eq!(written["ok"], true, "{written}");
    publish(&cache, &cli, &dir, "v1.1.0");
    let before = reads();
    for (id, first) in LOOKED_AT.iter().zip(&one) {
        assert_eq!(show(id)["components"], first["components"], "{id}");
    }
    assert_eq!(reads() - before, 0);

    // The updated library: another commit, its new data at once, and only
    // the design changed after the index is read.
    fs::write(dir.join("parts/pin.mitcad"), pin("b")).unwrap();
    publish(&cache, &cli, &dir, "v1.2.0");
    let updated = show("pin");
    let rows = &updated["components"][0]["configurations"]["rows"];
    assert_eq!(rows[1]["part_number"], "P-16-b", "{updated}");
    assert_eq!(reads() - before, 1);
    // A design made with the version before still finds its own.
    let earlier = run(json!({"cmd": "library_show", "url": url, "rev": "v1.0.0",
                             "component": "pin"}));
    assert_eq!(earlier["components"], one[1]["components"]);
    assert_eq!(reads() - before, 1);
}

#[test]
fn the_pickers_lists_read_the_designs_once() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-show-lists");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("parts");
    write_library(&dir, "a");
    publish(&cache, &cli, &dir, "v1.0.0");
    let run = |command: Value| library_command(&cache, None, command);

    // Insert from Library's search: words need no design, and a part
    // number is looked for without one first.
    let before = reads();
    let words = run(json!({"cmd": "library_search", "text": "pin", "read_designs": false}));
    assert_eq!(words["components"][0]["id"], "pin", "{words}");
    let quick = json!({"cmd": "library_search", "part_number": "P-10-a", "read_designs": false});
    let unread = run(quick.clone());
    assert_eq!(unread["components"], json!([]), "{unread}");
    assert_eq!(unread["designs_unread"], true);
    assert_eq!(reads() - before, 0);

    // A Build command's picker, opened twice.
    let candidates = || run(json!({"cmd": "library_build_candidates", "role": "linear"}));
    let first = candidates();
    assert_eq!(first["components"][0]["id"], "rod", "{first}");
    assert_eq!(reads() - before, 1);
    assert_eq!(candidates(), first);
    let resolver = LibraryResolver::new(cache.clone());
    let build = resolver.build_parts("linear", None).unwrap();
    assert_eq!(build.len(), 1);
    assert_eq!(reads() - before, 1);

    // The installed libraries: the other designs, then none.
    let installed = resolver.installed_libraries().unwrap();
    assert_eq!(installed[0].components.len(), 4 + BLOCKS);
    assert_eq!(installed[0].components[1].published, ["L"]);
    assert_eq!(reads() - before, 4 + BLOCKS);
    assert_eq!(resolver.installed_libraries().unwrap(), installed);
    let by_number = run(json!({"cmd": "library_search", "part_number": "P-10-a"}));
    assert_eq!(by_number["components"][0]["id"], "pin", "{by_number}");
    assert_eq!(by_number.get("designs_unread"), None);
    // Every design is known now: the search without them finds it too.
    let known = run(quick);
    assert_eq!(known["components"], by_number["components"]);
    assert_eq!(known["designs_unread"], false);
    assert_eq!(reads() - before, 4 + BLOCKS);
}

#[test]
fn the_pictures_of_a_version_open_the_repository_once() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-show-pictures");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("parts");
    let url = slashes(&dir);
    write_library(&dir, "a");
    publish(&cache, &cli, &dir, "v1.0.0");
    let run = |command: Value| library_command(&cache, None, command);
    let alone = |component: &str, config: Option<&str>| {
        run(
            json!({"cmd": "library_preview", "url": url, "component": component,
                   "config": config}),
        )["png"]
            .clone()
    };
    let (whole, row) = (alone("pin", None), alone("pin", Some("M4x10")));
    assert!(whole.is_string() && row.is_string() && whole != row);

    let opened = OPENED.get();
    let read = run(json!({"cmd": "library_preview", "url": url, "pictures": [
        {"component": "pin"}, {"component": "pin", "config": "M4x10"},
        {"component": "pin", "config": "M4x16"}, {"component": "rod"}, {"component": "gone"}]}));
    assert_eq!(OPENED.get() - opened, 1);
    let pictures: Vec<Value> = read["pictures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["png"].clone())
        .collect();
    // A row without a picture of its own has the component's.
    assert_eq!(
        pictures,
        [whole.clone(), row, whole, Value::Null, Value::Null]
    );
    assert_eq!(read["pictures"][1]["config"], "M4x10");
}
