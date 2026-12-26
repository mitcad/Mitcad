// SPDX-License-Identifier: MIT
//! MitCad's libraries for Pro and Enterprise subscribers (mitcad#6093) on
//! this computer: the Part Library Licence known by the licence list, the
//! library check, and named by no parts list (mitcad#6936: such a part asks
//! nothing of the design it is in); the access level a version was got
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
    keep_with(cache, version, None)
}

/// [`keep`] with a licence of the component's own.
fn keep_with(cache: &LibraryCache, version: &str, component_license: Option<&str>) -> String {
    let files = [
        (
            "mitcad-library.json".to_owned(),
            manifest(PART_LIBRARY_LICENSE, component_license)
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
    assert_eq!(
        known[0]["note"],
        "Use the components in your designs with no conditions; do not pass on the library, or its \
         components on their own.",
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
    // The one on this computer is inserted.
    let insert = |rev: &str| {
        json!({"cmd": "insert_component",
               "library": {"id": "precision-pins", "url": URL, "rev": rev,
                           "component": "dowel-pin"}})
    };
    doc.command(&insert("v1.0.0").to_string()).unwrap();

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

/// mitcad#6936: a component of MitCad's own libraries asks nothing of the
/// design it is in, linked or copied, so the bill of materials names no
/// licence for it; its record keeps the licence. Another licence is named
/// as it is.
#[test]
fn the_bill_of_materials_names_no_licence_for_the_part_librarys_components() {
    let scratch = Scratch::new("subscriber-bom");
    let cache = LibraryCache::new(scratch.join("cache"));
    keep(&cache, "1.0.0");
    keep_with(&cache, "1.1.0", Some("CC-BY-4.0"));
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(LibraryResolver::new(cache))));
    // Each version linked and as a copy.
    for (rev, link) in [
        ("v1.0.0", true),
        ("v1.0.0", false),
        ("v1.1.0", true),
        ("v1.1.0", false),
    ] {
        let insert = json!({"cmd": "insert_component", "link": link,
                            "library": {"id": "precision-pins", "url": URL, "rev": rev,
                                        "component": "dowel-pin"}});
        doc.command(&insert.to_string()).unwrap();
    }
    let query = |request: Value| -> Value {
        serde_json::from_str(&doc.query(&request.to_string()).unwrap()).unwrap()
    };
    let parts = query(json!({"query": "library_parts"}))["parts"].clone();
    let record = |component: &Value| -> (Value, bool) {
        let part = parts
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["component"] == *component)
            .unwrap_or_else(|| panic!("no record of {component}: {parts}"));
        (part["library"]["license"].clone(), part["linked"] == true)
    };
    for request in [
        json!({"query": "parts_list"}),
        json!({"query": "parts_list", "view": "structured"}),
    ] {
        let list = query(request);
        let mut seen = Vec::new();
        for row in list["rows"].as_array().unwrap() {
            let (license, linked) = record(&row["component"]);
            if license == PART_LIBRARY_LICENSE {
                assert_eq!(row["license"], Value::Null, "{row}");
                assert_eq!(row["license_name"], Value::Null, "{row}");
            } else {
                assert_eq!(license, "CC-BY-4.0", "{row}");
                assert_eq!(row["license"], "CC-BY-4.0", "{row}");
                assert_eq!(row["license_name"], "CC-BY-4.0", "{row}");
            }
            seen.push((license == PART_LIBRARY_LICENSE, linked));
        }
        seen.sort_unstable();
        assert_eq!(
            seen,
            [(false, false), (false, true), (true, false), (true, true)],
            "{list}"
        );
    }
}
