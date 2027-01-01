// SPDX-License-Identifier: MIT
//! Libraries and versions for a newer MitCad (mitcad#7272): the newest
//! version that this MitCad can use is the one listed, inserted and updated
//! to, for a library of MitCad Cloud's cache and for one of a folder; with
//! none, the library is listed with what it needs and nothing is inserted;
//! a version whose manifest this MitCad cannot read is no obstacle to the
//! older ones; a field that is no version stops nothing and is told. Nothing
//! goes over the network; the folder's part is skipped without git.

use std::sync::Arc;

use mitcad_model::print_library::BASE_LIBRARY;
use mitcad_model::{InsertOptions, LibraryChange, LibraryPart, LibraryRequest, LinkResolver};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

use super::remote::{slashes, system_git, tip};
use super::*;
use crate::library::needs::{NeedsMitcad, is_mitcad_version};
use crate::library::{LibraryCache, LibraryResolver, api};

const FAR: &str = "999.0.0";
const URL: &str = "https://cloud.example.invalid/libraries/example-bolts";
const NEEDS: &str = "Example bolts needs MitCad 999.0.0 or newer.";
const NEWER: &str = "A newer version of Example bolts needs MitCad 999.0.0 or newer.";

fn command(cache: &LibraryCache, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, None, None).unwrap()).unwrap()
}

/// A design with one parameter, `length`, and a block.
fn design(length: &str) -> String {
    let mut doc = Document::new(MockKernel::default());
    for command in [
        json!({"cmd": "add_parameter", "name": "Length", "expression": length}),
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10,
               "height": 10}),
        json!({"cmd": "add_feature", "def": {"type": "extrude",
            "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
            "extent": {"type": "distance", "distance": "Length"}, "operation": "new_body"}}),
    ] {
        doc.command(&command.to_string()).unwrap();
    }
    doc.to_json()
}

/// The library's manifest; `oldest` its `min_mitcad`, null left out.
fn manifest(oldest: &Value) -> Value {
    let mut manifest = json!({"format": "mitcad-library", "version": 1, "id": "example-bolts",
        "name": "Example bolts", "license": "MIT",
        "components": [{"id": "hex-bolt", "path": "hex-bolt.mitcad", "name": "Hex bolt",
                        "build": {"role": "fastener"}}]});
    if !oldest.is_null() {
        manifest["min_mitcad"] = oldest.clone();
    }
    manifest
}

/// Keeps version `version` in `cache` as a download from MitCad Cloud does;
/// its commit.
fn keep(cache: &LibraryCache, version: &str, manifest: &Value) -> String {
    let length = format!("{} mm", 10 + version.len());
    let files = [
        (
            "mitcad-library.json".to_owned(),
            manifest.to_string().into_bytes(),
        ),
        ("hex-bolt.mitcad".to_owned(), design(&length).into_bytes()),
    ];
    cache
        .keep_snapshot(URL, version, 1_766_448_000, &files)
        .unwrap()
        .rev
}

fn part(rev: &str) -> LibraryPart {
    LibraryPart {
        library: "example-bolts".to_owned(),
        url: URL.to_owned(),
        rev: rev.to_owned(),
        component: "hex-bolt".to_owned(),
        config: None,
        standard: String::new(),
        part: None,
    }
}

fn document(cache: &LibraryCache) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(LibraryResolver::new(cache.clone()))));
    doc
}

#[test]
fn versions_are_compared_by_their_numbers() {
    let needs = |oldest: &str, running: &str| {
        NeedsMitcad::against("Bolts", oldest, running).map(|needs| needs.mitcad)
    };
    assert_eq!(needs("0.97.0", "0.96.3"), Some("0.97.0".to_owned()));
    assert_eq!(needs("v0.100", "0.99.9"), Some("0.100".to_owned()));
    for (oldest, running) in [
        ("0.97.0", "0.97.0"),
        ("0.97", "0.97.0"),
        ("0.9.0", "0.10.0"),
        // A trial version of a release is that release's, as for tutorials.
        ("0.97.0", "0.97.0-simulation.20261221.1"),
        ("", "0.96.0"),
        ("  ", "0.96.0"),
        ("soon", "0.96.0"),
        ("1.", "0.96.0"),
        ("1.2.3.4.5", "0.96.0"),
    ] {
        assert_eq!(needs(oldest, running), None, "{oldest} {running}");
    }
    assert!(is_mitcad_version("0.97.0") && !is_mitcad_version("next"));
}

#[test]
fn the_older_version_that_works_is_listed_and_inserted() {
    let scratch = Scratch::new("library-needs-older");
    let cache = LibraryCache::new(scratch.join("cache"));
    let works = keep(&cache, "1.0.0", &manifest(&json!("0.1.0")));
    let mut doc = document(&cache);
    let (inserted, _) = doc
        .insert_library_component(&part(""), &InsertOptions::default())
        .unwrap();
    let rev_of = |doc: &Document<MockKernel>| {
        let component = doc.assembly().component(inserted).unwrap();
        component.library.as_ref().unwrap().rev.clone()
    };
    assert_eq!(rev_of(&doc), works);

    // A newer version for a newer MitCad comes: the older one stays in use.
    let waits = keep(&cache, "1.10.0", &manifest(&json!(FAR)));
    let listed = command(&cache, json!({"cmd": "library_list"}));
    let library = &listed["libraries"][0];
    assert_eq!(library["needs_mitcad"], Value::Null, "{listed}");
    assert_eq!(
        library["newer_needs_mitcad"],
        json!({"library": "Example bolts", "mitcad": FAR, "text": NEWER})
    );
    let versions = library["versions"].as_array().unwrap();
    assert_eq!(versions[0]["label"], "v1.10.0");
    assert_eq!(
        versions[0]["needs_mitcad"],
        json!({"library": "Example bolts", "mitcad": FAR, "text": NEEDS})
    );
    assert_eq!(versions[1]["needs_mitcad"], Value::Null);

    let found = command(&cache, json!({"cmd": "library_search"}));
    let component = &found["components"][0];
    assert_eq!(component["rev"], works, "{found}");
    assert_eq!(component["needs_mitcad"], Value::Null, "{found}");
    assert_eq!(component["newer_needs_mitcad"]["text"], NEWER, "{found}");
    let shown = command(&cache, json!({"cmd": "library_show", "url": URL}));
    assert_eq!(shown["rev"], works, "{shown}");
    assert_eq!(shown["newer_needs_mitcad"]["text"], NEWER);
    let asked = command(
        &cache,
        json!({"cmd": "library_show", "url": URL, "rev": waits}),
    );
    assert_eq!(asked["needs_mitcad"]["text"], NEEDS, "{asked}");
    assert_eq!(asked["components"][0]["id"], "hex-bolt", "{asked}");
    let build = command(
        &cache,
        json!({"cmd": "library_build_candidates", "role": "fastener"}),
    );
    assert_eq!(build["components"][0]["rev"], works, "{build}");
    assert_eq!(build["refused"], json!([]), "{build}");

    // The model: without a version the one that works, the newer one refused,
    // an update to it not made.
    let listed: Value =
        serde_json::from_str(&doc.query(r#"{"query": "installed_libraries"}"#).unwrap()).unwrap();
    assert_eq!(listed["libraries"][0]["rev"], works, "{listed}");
    assert_eq!(listed["libraries"][0]["newer_needs_mitcad"]["text"], NEWER);
    for rev in ["", "HEAD"] {
        let (uid, _) = doc
            .insert_library_component(&part(rev), &InsertOptions::default())
            .unwrap();
        let component = doc.assembly().component(uid).unwrap();
        assert_eq!(component.library.as_ref().unwrap().rev, works, "{rev}");
    }
    let refused = doc
        .insert_library_component(&part(&waits), &InsertOptions::default())
        .unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("Example bolts needs MitCad 999.0.0 or newer"),
        "{refused}"
    );
    let update = doc.update_library_parts(&[LibraryChange {
        component: inserted,
        rev: Some(waits),
        config: None,
    }]);
    assert!(
        update
            .unwrap_err()
            .to_string()
            .contains("needs MitCad 999.0.0 or newer")
    );
    assert_eq!(rev_of(&doc), works, "the working version stays");
}

#[test]
fn a_library_with_only_newer_versions_is_listed_and_not_inserted() {
    let scratch = Scratch::new("library-needs-all");
    let cache = LibraryCache::new(scratch.join("cache"));
    let first = keep(&cache, "1.0.0", &manifest(&json!("998.0.0")));
    let mut joining = manifest(&json!(FAR));
    joining["connections"] = json!([{"id": "direct", "name": "Direct",
        "systems": [{"type": "I", "slot": 5, "grid": 20}], "junctions": ["L", "T"]}]);
    let newest = keep(&cache, "1.10.0", &joining);

    let found = command(&cache, json!({"cmd": "library_search"}));
    let component = &found["components"][0];
    assert_eq!(component["id"], "hex-bolt", "{found}");
    assert_eq!(component["rev"], newest, "{found}");
    assert_eq!(
        component["needs_mitcad"],
        json!({"library": "Example bolts", "mitcad": FAR, "text": NEEDS})
    );
    assert_eq!(component["newer_needs_mitcad"], Value::Null, "{found}");
    // A Build picker's greyed row with the reason; the automatic choices
    // take nothing of it.
    let build = command(
        &cache,
        json!({"cmd": "library_build_candidates", "role": "fastener"}),
    );
    assert_eq!(build["components"], json!([]), "{build}");
    assert_eq!(build["refused"][0]["id"], "hex-bolt", "{build}");
    assert_eq!(build["refused"][0]["needs_mitcad"]["text"], NEEDS);
    // A connection that fits says the same; one that does not, only why.
    for (kind, needs) in [("T", json!(NEEDS)), ("cross", Value::Null)] {
        let i5 = json!({"type": "I", "slot": 5, "grid": 20});
        let answer = command(
            &cache,
            json!({"cmd": "library_build_candidates",
                   "junction": {"kind": kind, "systems": [i5, i5]}}),
        );
        let refused = &answer["refused_connections"][0];
        assert_eq!(refused["id"], "direct", "{answer}");
        assert_eq!(refused["needs_mitcad"]["text"], needs, "{answer}");
    }
    let resolver = LibraryResolver::new(cache.clone());
    assert_eq!(resolver.build_parts("fastener", None), Ok(Vec::new()));

    let mut doc = document(&cache);
    for rev in ["", first.as_str(), newest.as_str()] {
        let refused = doc
            .insert_library_component(&part(rev), &InsertOptions::default())
            .unwrap_err()
            .to_string();
        assert!(
            refused.contains("Example bolts needs MitCad 99"),
            "{refused}"
        );
    }
    assert!(
        doc.assembly()
            .components
            .iter()
            .all(|c| c.library.is_none())
    );
    // For people, as mitcad-cli prints it.
    let list = json!({"cmd": "library_list"});
    let text = api::describe(
        &list.to_string(),
        &command(&cache, list.clone()).to_string(),
    );
    assert!(text.unwrap().contains(NEEDS));
}

#[test]
fn a_design_made_with_a_newer_mitcad_keeps_its_bodies() {
    let scratch = Scratch::new("library-needs-design");
    let cache = LibraryCache::new(scratch.join("cache"));
    let rev = keep(&cache, "1.0.0", &manifest(&Value::Null));
    let mut doc = document(&cache);
    let (bolt, _) = doc
        .insert_library_component(&part(&rev), &InsertOptions::default())
        .unwrap();
    // The same design, its component of the version for a newer MitCad.
    let waits = keep(&cache, "2.0.0", &manifest(&json!(FAR)));
    let saved = doc.to_json().replace(&rev, &waits);
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.set_link_resolver(Some(Arc::new(LibraryResolver::new(cache))));
    let messages = opened.update_links(None).unwrap();
    assert!(
        messages.iter().any(
            |m| m.contains("Example bolts needs MitCad 999.0.0 or newer")
                && m.contains("keeps the bodies saved")
        ),
        "{messages:?}"
    );
    opened.recompute();
    assert_eq!(opened.component_bodies(bolt).len(), 1);
}

#[test]
fn a_field_that_is_no_version_stops_nothing_and_is_told() {
    for (version, oldest, told) in [
        ("1.0.0", Value::Null, None),
        ("1.0.0", json!(""), None),
        ("1.0.0", json!("soon"), Some("soon")),
        ("1.0.0", json!(999), Some("999 (a number)")),
    ] {
        let scratch = Scratch::new("library-needs-words");
        let cache = LibraryCache::new(scratch.join("cache"));
        let rev = keep(&cache, version, &manifest(&oldest));
        let found = command(&cache, json!({"cmd": "library_search"}));
        assert_eq!(found["components"][0]["rev"], rev, "{oldest}: {found}");
        assert_eq!(found["components"][0]["needs_mitcad"], Value::Null);
        let notes: Vec<String> = told
            .iter()
            .map(|told| {
                format!(
                    "Example bolts: min_mitcad \"{told}\" is not a version of MitCad and is not \
                     used"
                )
            })
            .collect();
        assert_eq!(found["notes"], json!(notes), "{oldest}");
        assert!(
            document(&cache)
                .insert_library_component(&part(""), &InsertOptions::default())
                .is_ok(),
            "{oldest}"
        );
    }
}

/// The materials and print profiles of the base library come from its newest
/// version that works.
#[test]
fn the_print_library_is_read_at_the_version_that_works() {
    let scratch = Scratch::new("library-needs-print");
    let cache = LibraryCache::new(scratch.join("cache"));
    let resolver = LibraryResolver::new(cache.clone());
    let keep = |version: &str, oldest: &str, item: &str| {
        let manifest = json!({"format": "mitcad-library", "version": 1, "id": BASE_LIBRARY,
            "name": "MitCad parts", "license": "MIT", "min_mitcad": oldest,
            "materials": [{"id": "pla", "path": "materials/pla.json"}]});
        let files = [
            (
                "mitcad-library.json".to_owned(),
                manifest.to_string().into_bytes(),
            ),
            ("materials/pla.json".to_owned(), item.as_bytes().to_vec()),
        ];
        cache
            .keep_snapshot("https://example.invalid/parts", version, 0, &files)
            .unwrap();
    };
    keep("2.0.0", FAR, "new");
    assert_eq!(resolver.print_library(), Ok(Vec::new()));
    keep("1.0.0", "0.1.0", "old");
    let newest = r#"{"format": "mitcad-library", "id": "mitcad-parts", "min_mitcad": "999.0.0",
        "materials": "of another form"}"#;
    cache
        .keep_snapshot(
            "https://example.invalid/parts",
            "3.0.0",
            1,
            &[("mitcad-library.json".to_owned(), newest.as_bytes().to_vec())],
        )
        .unwrap();
    let items = resolver.print_library().unwrap();
    assert_eq!(items, [("materials/pla.json".to_owned(), b"old".to_vec())]);
}

/// A library of a folder: Update fetches the version for a newer MitCad and
/// goes on with the one that works, also when this MitCad cannot read the
/// newer manifest at all.
#[test]
fn an_update_of_a_folder_goes_on_with_the_version_that_works() {
    let Some(cli) = system_git() else {
        return;
    };
    let scratch = Scratch::new("library-needs-folder");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = scratch.join("bolts");
    fs::create_dir_all(&dir).unwrap();
    let url = slashes(&dir);
    let release = |tag: &str, manifest: &Value| {
        fs::write(dir.join("mitcad-library.json"), manifest.to_string()).unwrap();
        fs::write(dir.join("hex-bolt.mitcad"), design("16 mm")).unwrap();
        if !dir.join(".git").exists() {
            git(&dir, &["init", "-q"]).unwrap();
        }
        git(&dir, &["add", "-A"]).unwrap();
        git(&dir, &["commit", "-q", "--allow-empty", "-m", tag]).unwrap();
        git(&dir, &["tag", tag]).unwrap();
        tip(&dir, "HEAD")
    };
    let fetch = || -> Value {
        let fetch = json!({"cmd": "library_fetch", "url": url});
        let answer = api::command(&fetch.to_string(), &cache, Some(&cli), None).unwrap();
        let answer: Value = serde_json::from_str(&answer).unwrap();
        assert_eq!(answer["error"], Value::Null, "{answer}");
        answer
    };
    let used = || {
        let resolver = LibraryResolver::new(cache.clone());
        let source = resolver.library_source(&LibraryRequest {
            library: "example-bolts".to_owned(),
            url: url.clone(),
            rev: String::new(),
            component: "hex-bolt".to_owned(),
        });
        source.map(|source| source.rev)
    };

    let works = release("v1.0.0", &manifest(&json!("0.1.0")));
    assert_eq!(fetch()["newer_needs_mitcad"], Value::Null);
    assert_eq!(used(), Ok(works.clone()));

    release("v2.0.0", &manifest(&json!(FAR)));
    let fetched = fetch();
    assert_eq!(fetched["needs_mitcad"], Value::Null, "{fetched}");
    assert_eq!(fetched["newer_needs_mitcad"]["text"], NEWER, "{fetched}");
    assert_eq!(fetched["versions"][0]["needs_mitcad"]["mitcad"], FAR);
    assert_eq!(used(), Ok(works.clone()), "not replaced");

    // A manifest of a form this MitCad does not know.
    let mut unknown = manifest(&json!(FAR));
    unknown["components"] = json!({"hex-bolt": {"path": "hex-bolt.mitcad"}});
    let newest = release("v3.0.0", &unknown);
    let fetched = fetch();
    assert_eq!(fetched["name"], "Example bolts", "{fetched}");
    assert_eq!(fetched["newer_needs_mitcad"]["text"], NEWER, "{fetched}");
    assert_eq!(used(), Ok(works));
    let refused = LibraryResolver::new(cache.clone()).library_source(&LibraryRequest {
        library: "example-bolts".to_owned(),
        url: url.clone(),
        rev: newest,
        component: "hex-bolt".to_owned(),
    });
    assert_eq!(
        refused.map(|source| source.rev),
        Err("Example bolts needs MitCad 999.0.0 or newer".to_owned())
    );
}
