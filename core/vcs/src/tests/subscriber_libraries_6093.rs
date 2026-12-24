// SPDX-License-Identifier: MIT
//! MitCad's libraries for Pro and Enterprise subscribers (mitcad#6093) on
//! this computer: the Part Library Licence known by the licence list, the
//! library check and the parts list; the access level a version was got
//! with, told by the library commands and the model's `installed_libraries`
//! and never in the way of using it; and what MCP says of a version that is
//! not here. No network, no git program.

use std::sync::Arc;

use serde_json::{Value, json};

use super::*;
use crate::library::manifest::{PART_LIBRARY_LICENSE, PART_LIBRARY_LICENSE_NAME};
use crate::library::{LibraryCache, LibraryResolver, api};
use mitcad_model_api::{DocumentApi, classes};

const URL: &str = "https://cloud.example.invalid/libraries/precision-pins";

fn command(cache: &LibraryCache, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, None, None).unwrap()).unwrap()
}

/// A block's design file.
fn block() -> String {
    let mut doc = Document::new(MockKernel::default());
    for command in [
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10,
               "height": 10}),
        json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
            "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    ] {
        doc.command(&command.to_string()).unwrap();
    }
    doc.to_json()
}

fn manifest(license: &str, component_license: Option<&str>) -> Value {
    let mut component = json!({"id": "dowel-pin", "path": "pins/dowel-pin.mitcad",
                               "name": "Dowel pin", "category": "pins"});
    if let Some(license) = component_license {
        component["license"] = json!(license);
    }
    json!({"format": "mitcad-library", "version": 1, "id": "precision-pins",
           "name": "Precision pins", "license": license, "authors": ["MitCad"],
           "categories": [{"id": "pins", "name": "Fasteners/Pins"}],
           "components": [component]})
}

/// Keeps version `version` of the library in `cache`, as a fetch does.
fn keep(cache: &LibraryCache, version: &str) -> String {
    let files = [
        (
            "mitcad-library.json".to_owned(),
            manifest(PART_LIBRARY_LICENSE, None)
                .to_string()
                .into_bytes(),
        ),
        ("LICENSE".to_owned(), b"See the licence's page.\n".to_vec()),
        ("pins/dowel-pin.mitcad".to_owned(), block().into_bytes()),
    ];
    cache
        .keep_snapshot(URL, version, 1_766_448_000, &files)
        .unwrap()
        .rev
}

#[test]
fn the_part_library_licence_is_known_but_offered_for_no_library() {
    assert_eq!(PART_LIBRARY_LICENSE, "LicenseRef-MitCad-Part-Library-1.0");
    let scratch = Scratch::new("part-library-licence");
    let cache = LibraryCache::new(scratch.join("cache"));
    let answer = command(&cache, json!({"cmd": "licenses"}));
    let licenses = answer["licenses"].as_array().unwrap();
    let (known, offered): (Vec<&Value>, Vec<&Value>) =
        licenses.iter().partition(|l| l["offered"] == false);
    assert_eq!(known.len(), 1, "{answer}");
    assert_eq!(known[0]["id"], PART_LIBRARY_LICENSE);
    assert_eq!(known[0]["name"], PART_LIBRARY_LICENSE_NAME);
    assert!(
        known[0]["note"]
            .as_str()
            .is_some_and(|n| n.contains("share the designs")),
        "{answer}"
    );
    assert!(
        offered
            .iter()
            .any(|l| l["id"] == "MIT" && l["name"] == "MIT")
    );

    // `library check`: no complaint about the licence itself, only where
    // the two kinds of library mix.
    let dir = scratch.join("precision-pins");
    fs::create_dir_all(dir.join("pins")).unwrap();
    fs::write(dir.join("pins/dowel-pin.mitcad"), block()).unwrap();
    fs::write(dir.join("LICENSE"), "See the licence's page.\n").unwrap();
    let warnings = |license: &str, component: Option<&str>| {
        fs::write(
            dir.join("mitcad-library.json"),
            manifest(license, component).to_string(),
        )
        .unwrap();
        let checked = command(&cache, json!({"cmd": "library_check", "dir": dir}));
        assert_eq!(checked["ok"], true, "{checked}");
        checked["warnings"].to_string()
    };
    assert!(!warnings(PART_LIBRARY_LICENSE, None).contains("license"));
    assert!(!warnings(PART_LIBRARY_LICENSE, Some("MIT")).contains("license"));
    assert!(
        warnings(PART_LIBRARY_LICENSE, Some("CC-BY-SA-4.0"))
            .contains("takes no component under the license CC-BY-SA-4.0")
    );
    assert!(
        warnings("MIT", Some(PART_LIBRARY_LICENSE))
            .contains("only a library under the MitCad Part Library Licence")
    );
}

#[test]
fn a_kept_version_tells_its_access_level_and_is_used_all_the_same() {
    let scratch = Scratch::new("subscriber-access");
    let cache = LibraryCache::new(scratch.join("cache"));
    let first = keep(&cache, "1.0.0");
    // Before a level is recorded: its licence says that it is a
    // subscriber's, not which.
    let shown = command(&cache, json!({"cmd": "library_show", "url": URL}));
    assert_eq!(shown["access"], Value::Null, "{shown}");
    cache.keep_access(URL, "1.0.0", "pro").unwrap();
    let second = keep(&cache, "1.1.0");
    cache.keep_access(URL, "1.1.0", "enterprise").unwrap();
    assert_ne!(first, second);
    // Each version its own level.
    for (rev, access) in [(&first, "pro"), (&second, "enterprise")] {
        let shown = command(
            &cache,
            json!({"cmd": "library_show", "url": URL, "rev": rev}),
        );
        assert_eq!(shown["access"], access, "{shown}");
    }
    let listed = command(&cache, json!({"cmd": "library_list"}));
    assert_eq!(listed["libraries"][0]["access"], "enterprise", "{listed}");
    let found = command(&cache, json!({"cmd": "library_search", "text": "dowel"}));
    assert_eq!(found["components"][0]["access"], "enterprise", "{found}");
    assert_eq!(
        found["components"][0]["license"], PART_LIBRARY_LICENSE,
        "{found}"
    );

    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(LibraryResolver::new(cache))));
    let query = |doc: &Document<MockKernel>, request: Value| -> Value {
        serde_json::from_str(&doc.query(&request.to_string()).unwrap()).unwrap()
    };
    let installed = query(&doc, json!({"query": "installed_libraries"}));
    assert_eq!(installed["libraries"][0]["access"], "enterprise");
    assert_eq!(installed["libraries"][0]["license"], PART_LIBRARY_LICENSE);
    // The one on this computer is inserted; the parts list names its
    // licence for people beside its id.
    let insert = |rev: &str| {
        json!({"cmd": "insert_component",
               "library": {"id": "precision-pins", "url": URL, "rev": rev,
                           "component": "dowel-pin"}})
    };
    doc.command(&insert("v1.0.0").to_string()).unwrap();
    let list = query(&doc, json!({"query": "parts_list"}));
    assert_eq!(list["rows"][0]["license"], PART_LIBRARY_LICENSE, "{list}");
    assert_eq!(list["rows"][0]["license_name"], PART_LIBRARY_LICENSE_NAME);

    // A version that is not here: MCP's refusal names the subscription; a
    // computer without the library knows it from the design's part.
    let resolver = doc.link_resolver();
    let missing = insert("v2.0.0");
    assert!(classes::uninstalled_library(resolver.as_deref(), &missing).is_some());
    assert_eq!(
        classes::subscription_needed(resolver.as_deref(), Some(&doc), &missing),
        Some("a MitCad Enterprise subscription")
    );
    let nowhere = LibraryResolver::new(LibraryCache::new(scratch.join("elsewhere")));
    assert_eq!(
        classes::subscription_needed(Some(&nowhere), Some(&doc), &missing),
        Some("a MitCad subscription")
    );
    let bare = Document::new(MockKernel::default());
    assert_eq!(
        classes::subscription_needed(Some(&nowhere), Some(&bare), &missing),
        None
    );
}
