// SPDX-License-Identifier: MIT
//! Library designs of several parts (mitcad#2909): `library_add` writes a
//! component's `parts`, the block survives a round trip and a design
//! replaced, `library check` holds it against its rules and the design,
//! `library_show` lists it, and a fetched library's design of two parts is
//! inserted through the resolver as two components. The design is made
//! with the mock kernel; nothing goes over the network; the fetch is
//! skipped without git.

use std::sync::Arc;

use serde_json::{Value, json};

use super::remote::system_git;
use super::*;
use crate::library::manifest::Manifest;
use crate::library::{LibraryCache, LibraryResolver, api};
use crate::remote::GitCli;
use mitcad_model::{InsertOptions, LibraryPart};
use mitcad_model_api::DocumentApi;

fn library_command(cache: &LibraryCache, git: Option<&GitCli>, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, git, None).unwrap()).unwrap()
}

/// A case of two blocks, the bodies Shell (F2.b0, 20 mm) and Lid (F4.b0,
/// 5 mm), with the mount frame foot on a fixed plane.
fn case() -> String {
    let mut doc = Document::new(MockKernel::default());
    let mut run = |command: Value| -> Value {
        let answer = doc
            .command(&command.to_string())
            .unwrap_or_else(|e| panic!("{command}: {e}"));
        serde_json::from_str(&answer).unwrap()
    };
    for (sketch, depth) in [("F1", 20), ("F3", 5)] {
        run(json!({"cmd": "sketch.create"}));
        let added = run(json!({"cmd": "sketch.add_rectangle", "sketch": sketch,
                               "corner": [0, 0], "width": 40, "height": 30}));
        let region = added["region"].clone();
        run(json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": sketch, "region": region}],
            "extent": {"type": "distance", "distance": depth}, "operation": "new_body"}}));
    }
    let commands = [
        json!({"cmd": "rename_body", "uid": "F2.b0", "name": "Shell"}),
        json!({"cmd": "rename_body", "uid": "F4.b0", "name": "Lid"}),
        json!({"cmd": "add_feature", "def": {"type": "joint_origin",
               "geometry": {"origin": [20, 15, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
               "mount": {"name": "foot", "kind": "face"}}}),
    ];
    for command in commands {
        run(command);
    }
    doc.to_json()
}

fn parts() -> Value {
    json!([{"id": "shell", "name": "Shell", "bodies": ["Shell"]},
           {"id": "lid", "name": "Lid", "bodies": ["Lid"]}])
}

/// The library `test-cases` in `dir` with the case of two parts.
fn make_library(cache: &LibraryCache, dir: &Path) {
    let answer = library_command(
        cache,
        None,
        json!({"cmd": "library_init", "dir": dir, "id": "test-cases", "name": "Test cases",
               "license": "CC0-1.0", "authors": ["Case makers"]}),
    );
    assert_eq!(answer["id"], "test-cases", "{answer}");
    let added = library_command(
        cache,
        None,
        json!({"cmd": "library_add", "dir": dir, "text": case(), "id": "case",
               "name": "Carry case", "category": "cases", "parts": parts()}),
    );
    assert_eq!(added["errors"], json!([]), "{added}");
}

fn check(cache: &LibraryCache, dir: &Path) -> (Vec<String>, Vec<String>) {
    let answer = library_command(cache, None, json!({"cmd": "library_check", "dir": dir}));
    let list = |key: &str| -> Vec<String> {
        answer[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e.as_str().unwrap().to_owned())
            .collect()
    };
    (list("errors"), list("warnings"))
}

fn manifest_of(dir: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(dir.join("mitcad-library.json")).unwrap()).unwrap()
}

#[test]
fn parts_are_written_by_library_add_and_checked() {
    let scratch = Scratch::new("library-parts");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("cases");
    make_library(&cache, &dir);
    let manifest = manifest_of(&dir);
    assert_eq!(manifest["components"][0]["parts"], parts());
    let (errors, warnings) = check(&cache, &dir);
    assert_eq!(errors, Vec::<String>::new());
    assert!(
        !warnings
            .iter()
            .any(|w| w.contains("in no part") || w.contains("one part only")),
        "{warnings:?}"
    );
    // The block survives a round trip of the manifest.
    let read: Manifest = serde_json::from_value(manifest.clone()).unwrap();
    let again: Manifest = serde_json::from_str(&serde_json::to_string(&read).unwrap()).unwrap();
    assert_eq!(again, read);
    assert_eq!(read.component("case").unwrap().parts.len(), 2);
    // A new design without `parts` keeps them.
    let replaced = library_command(
        &cache,
        None,
        json!({"cmd": "library_add", "dir": dir, "text": case(), "id": "case",
               "name": "Carry case", "category": "cases"}),
    );
    assert_eq!(replaced["errors"], json!([]), "{replaced}");
    assert_eq!(manifest_of(&dir)["components"][0]["parts"], parts());

    // Broken blocks: each rule once.
    let mut broken = manifest.clone();
    broken["components"][0]["parts"] = json!([
        {"id": "shell", "name": "Shell", "bodies": ["Shell", "Lid"]},
        {"id": "lid", "name": "", "bodies": ["Lid", "Handle"], "mounts": ["hinge"]},
        {"id": "lid", "name": "Lid again", "bodies": []},
        {"id": "X", "name": "Bad", "bodies": ["Base"]}
    ]);
    fs::write(dir.join("mitcad-library.json"), broken.to_string()).unwrap();
    let (errors, _) = check(&cache, &dir);
    let has = |text: &str| errors.iter().any(|e| e.contains(text));
    for expected in [
        "case: the body Lid is in the parts shell and lid",
        "case: the part lid has no name",
        "case: the part lid is listed twice",
        "case: the part lid names no bodies",
        "case: parts[3]: X is no part id",
        "case: cases/case.mitcad: the part lid names the body Handle, which the design does not \
         name",
        "case: cases/case.mitcad: the part lid names the mount frame hinge, which the design does \
         not have",
    ] {
        assert!(has(expected), "{expected}\n{errors:#?}");
    }
    // A body of the design in no part is a warning.
    broken["components"][0]["parts"] = json!([
        {"id": "shell", "name": "Shell", "bodies": ["Shell"]},
        {"id": "base", "name": "Base", "bodies": ["Shell2"]}
    ]);
    fs::write(dir.join("mitcad-library.json"), broken.to_string()).unwrap();
    let (errors, warnings) = check(&cache, &dir);
    assert!(
        errors
            .iter()
            .any(|e| e.contains("the part base names the body Shell2")),
        "{errors:#?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("the body Lid is in no part")),
        "{warnings:#?}"
    );
    // library_add refuses parts it cannot read.
    let refused = api::command(
        &json!({"cmd": "library_add", "dir": dir, "text": case(), "id": "case2",
                "name": "Case 2", "category": "cases", "parts": [{"id": "lid"}]})
        .to_string(),
        &cache,
        None,
        None,
    )
    .unwrap_err()
    .to_string();
    assert!(refused.contains("the parts cannot be read"), "{refused}");
}

#[test]
fn a_fetched_design_of_two_parts_is_inserted_as_two_components() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-parts-fetch");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("cases");
    make_library(&cache, &dir);
    git(&dir, &["add", "-A"]).unwrap();
    git(&dir, &["commit", "-q", "-m", "Cases 1.0"]).unwrap();
    git(&dir, &["tag", "v1.0.0"]).unwrap();
    let url = super::remote::slashes(&dir);
    let fetched = library_command(
        &cache,
        Some(&cli),
        json!({"cmd": "library_fetch", "url": url}),
    );
    assert_eq!(fetched["error"], Value::Null, "{fetched}");
    let shown = library_command(
        &cache,
        None,
        json!({"cmd": "library_show", "id": "test-cases"}),
    );
    let case_shown = shown["components"][0].clone();
    // Each part with its own mount frames (mitcad#2947): the frame on a
    // fixed plane is the first part's.
    let mut with_frames = parts();
    with_frames[0]["frames"] = json!(["foot"]);
    with_frames[1]["frames"] = json!([]);
    assert_eq!(case_shown["parts"], with_frames, "{case_shown}");

    let resolver = Arc::new(LibraryResolver::new(cache.clone()));
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(resolver));
    let part = LibraryPart {
        library: "test-cases".to_owned(),
        url: shown["url"].as_str().unwrap().to_owned(),
        rev: "v1.0.0".to_owned(),
        component: "case".to_owned(),
        config: None,
        standard: String::new(),
        part: None,
    };
    let inserted = doc
        .insert_library(&part, &InsertOptions::default())
        .unwrap();
    assert_eq!(inserted.others.len(), 1);
    let names = [inserted.component, inserted.others[0].component]
        .map(|c| doc.assembly().name(c).to_owned());
    assert_eq!(names, ["Carry case Shell", "Carry case Lid"]);
    assert_eq!(doc.component_bodies(inserted.component).len(), 1);
    assert_eq!(doc.component_bodies(inserted.others[0].component).len(), 1);
    // The frame on a fixed plane goes with the first part.
    assert_eq!(inserted.frames.len(), 1);
    assert!(inserted.others[0].frames.is_empty());
}
