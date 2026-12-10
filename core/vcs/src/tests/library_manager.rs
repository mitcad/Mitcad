// SPDX-License-Identifier: MIT
//! The Library Manager (mitcad#2776): a library of one's own read with its
//! components' places, sizes and what the Community library still needs;
//! metadata and places written back (a new place a new category, a known
//! one its category again); Publish to Library's place from the group
//! picker; MitCad Cloud's curated placement taken into the manifest; and
//! a Community library's version kept as a clone the resolver reads at
//! the same commit on every computer. Nothing goes over the network.

use serde_json::{Value, json};

use super::*;
use crate::library::edit::{same_place, submit_problems, valid_library_version};
use crate::library::manifest::Manifest;
use crate::library::{LibraryCache, LibraryRepo, api};

fn library_command(cache: &LibraryCache, command: Value) -> Value {
    serde_json::from_str(&api::command(&command.to_string(), cache, None, None).unwrap()).unwrap()
}

fn library_error(cache: &LibraryCache, command: Value) -> String {
    api::command(&command.to_string(), cache, None, None)
        .unwrap_err()
        .to_string()
}

/// A library of one's own made with library_init and two components,
/// one in a group and one with a configuration table and no group.
fn own_library(scratch: &Scratch, cache: &LibraryCache) -> PathBuf {
    let dir = scratch.join("mine");
    library_command(
        cache,
        json!({"cmd": "library_init", "dir": dir, "id": "test-brackets", "name": "Brackets",
               "license": "MIT"}),
    );
    let design = Document::new(MockKernel::default()).to_json();
    let added = library_command(
        cache,
        json!({"cmd": "library_add", "dir": dir, "text": design, "id": "angle",
               "name": "Angle bracket", "place": "Hardware / Brackets"}),
    );
    assert_eq!(added["errors"], json!([]), "{added}");
    // Publish to Library's place (the group picker): the category made for
    // the path, the design in its folder.
    assert_eq!(
        added["component"]["path"], "hardware-brackets/angle.mitcad",
        "{added}"
    );
    // A design with a configuration table of two sizes.
    let mut sized = Document::new(MockKernel::default());
    for command in [
        json!({"cmd": "add_parameter", "name": "Width", "expression": "100 mm"}),
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Width"], "default": "S",
            "rows": [{"name": "S", "values": {"Width": "100 mm"}},
                     {"name": "L", "values": {"Width": "200 mm"}}]}}),
    ] {
        sized
            .command(&command.to_string())
            .unwrap_or_else(|e| panic!("{command}: {e}"));
    }
    let added = library_command(
        cache,
        json!({"cmd": "library_add", "dir": dir, "text": sized.to_json(), "id": "plate",
               "name": "Plate"}),
    );
    assert_eq!(added["errors"], json!([]), "{added}");
    dir
}

#[test]
fn the_manager_reads_and_edits_a_library_of_ones_own() {
    let scratch = Scratch::new("library-manager-edit");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = own_library(&scratch, &cache);
    let shown = library_command(&cache, json!({"cmd": "library_manifest", "dir": dir}));
    assert_eq!(shown["name"], "Brackets", "{shown}");
    let components = shown["components"].as_array().unwrap();
    assert_eq!(components.len(), 2);
    assert_eq!(components[0]["places"], json!(["Hardware/Brackets"]));
    assert_eq!(components[1]["places"], json!([]));
    assert_eq!(components[1]["rows"], json!(["S", "L"]));
    // What the Community library still needs, in words: a place for the
    // plate (library_init gives the version 0.1.0, so none is missing).
    assert_eq!(shown["library_version"], "0.1.0", "{shown}");
    let missing: Vec<String> = serde_json::from_value(shown["missing"].clone()).unwrap();
    assert_eq!(
        missing,
        ["“Plate” has no place in the tree of groups."],
        "{missing:?}"
    );
    assert!(shown["check"]["ok"].as_bool().unwrap(), "{shown}");

    // Metadata and places written back: a known place is its category
    // again (any case), a new one a new category; the home first.
    let edited = library_command(
        &cache,
        json!({"cmd": "library_edit", "dir": dir,
               "library": {"description": "Brackets for shelves", "library_version": "1.0.0",
                           "homepage": "https://example.invalid/brackets",
                           "sources": ["Own measurements"], "authors": ["Ada Example"]},
               "components": [
                   {"id": "plate", "description": "A flat plate", "keywords": ["flat", " plate "],
                    "license": "CC-BY-4.0",
                    "places": ["Hardware/Plates", "hardware/BRACKETS"]}]}),
    );
    assert_eq!(edited["missing"], json!([]), "{edited}");
    assert_eq!(edited["library_version"], "1.0.0");
    let plate = &edited["components"][1];
    assert_eq!(
        plate["places"],
        json!(["Hardware/Plates", "Hardware/Brackets"])
    );
    assert_eq!(
        plate["categories"],
        json!(["hardware-plates", "hardware-brackets"])
    );
    assert_eq!(plate["keywords"], json!(["flat", "plate"]));
    assert_eq!(plate["license"], "CC-BY-4.0");
    let manifest: Manifest =
        serde_json::from_str(&fs::read_to_string(dir.join("mitcad-library.json")).unwrap())
            .unwrap();
    assert_eq!(manifest.categories.len(), 2, "{:?}", manifest.categories);
    assert_eq!(manifest.sources, vec!["Own measurements".to_owned()]);
    // A component the library does not have is refused in words.
    let error = library_error(
        &cache,
        json!({"cmd": "library_edit", "dir": dir, "components": [{"id": "nothing"}]}),
    );
    assert!(error.contains("no such component"), "{error}");
}

#[test]
fn the_curated_placement_is_taken_into_the_manifest() {
    let scratch = Scratch::new("library-manager-placement");
    let cache = LibraryCache::new(scratch.join("cache"));
    let dir = own_library(&scratch, &cache);
    library_command(
        &cache,
        json!({"cmd": "library_edit", "dir": dir,
               "components": [{"id": "plate", "places": ["Hardware/Brackets/Plates"]}]}),
    );
    // The curators put Hardware/Brackets under Fasteners/Brackets; the
    // plates' category, a child by path, gets its own entry.
    let applied = library_command(
        &cache,
        json!({"cmd": "library_placement_apply", "dir": dir,
               "placement": [
                   {"category": "hardware-brackets", "path": "Hardware/Brackets",
                    "group": {"id": "g1", "name": "Brackets", "path": "Fasteners/Brackets"}},
                   {"category": "hardware-brackets-plates", "path": "Hardware/Brackets/Plates",
                    "group": {"id": "g2", "name": "Plates", "path": "Fasteners/Brackets/Plates"}},
                   {"category": "unknown", "path": "X", "group": {"path": "Y"}}]}),
    );
    let changed = applied["changed"].as_array().unwrap();
    assert_eq!(changed.len(), 2, "{applied}");
    assert_eq!(changed[0]["to"], "Fasteners/Brackets");
    assert_eq!(
        applied["components"][0]["places"],
        json!(["Fasteners/Brackets"])
    );
    assert_eq!(
        applied["components"][1]["places"],
        json!(["Fasteners/Brackets/Plates"])
    );
    // Again: nothing more to change.
    let again = library_command(
        &cache,
        json!({"cmd": "library_placement_apply", "dir": dir,
               "placement": [{"category": "hardware-brackets",
                              "group": {"path": "fasteners / brackets"}}]}),
    );
    assert_eq!(again["changed"], json!([]), "{again}");
}

#[test]
fn the_community_library_needs_words_not_ids() {
    assert!(valid_library_version("1.0.0"));
    assert!(valid_library_version("2026.11"));
    assert!(valid_library_version("1.2.0-rc1"));
    assert!(!valid_library_version("v1.0"));
    assert!(!valid_library_version("1..0"));
    assert!(!valid_library_version("1.0-"));
    assert!(same_place("Wood / Boards", "wood/boards"));
    assert!(!same_place("Wood", "Wood/Boards"));
    let manifest: Manifest = serde_json::from_value(json!({
        "format": "mitcad-library", "version": 1, "id": "test-x", "name": " ",
        "homepage": "http://example.invalid",
        "components": [{"id": "a", "path": "a.mitcad", "name": ""}]}))
    .unwrap();
    let problems = submit_problems(&manifest);
    assert_eq!(
        problems,
        vec![
            "The library needs a name.",
            "The library needs a license.",
            "The library needs a version, such as 1.0.0.",
            "The homepage must be an https address.",
            "Component 1 has no name.",
        ]
    );
}

#[test]
fn a_community_version_is_kept_as_the_same_commit_everywhere() {
    let scratch = Scratch::new("library-manager-snapshot");
    let design = Document::new(MockKernel::default()).to_json();
    let manifest = json!({"format": "mitcad-library", "version": 1, "id": "test-cloud",
        "name": "Cloud parts", "license": "MIT", "library_version": "1.0.0",
        "components": [{"id": "pin", "path": "parts/pin.mitcad", "name": "Pin"}]});
    let files = vec![
        (
            "mitcad-library.json".to_owned(),
            manifest.to_string().into_bytes(),
        ),
        ("parts/pin.mitcad".to_owned(), design.clone().into_bytes()),
    ];
    let url = "https://cloud.example.invalid/libraries/test-cloud";
    let here = LibraryCache::new(scratch.join("here"));
    let there = LibraryCache::new(scratch.join("there"));
    let kept = here
        .keep_snapshot(url, "1.0.0", 1_790_000_000, &files)
        .unwrap();
    let again = there
        .keep_snapshot(url, "1.0.0", 1_790_000_000, &files)
        .unwrap();
    assert_eq!(kept.rev, again.rev, "the same commit on both computers");
    assert_eq!(kept.tag, "v1.0.0");
    // Kept again: the same commit, no error.
    assert_eq!(
        here.keep_snapshot(url, "1.0.0", 1_790_000_000, &files)
            .unwrap()
            .rev,
        kept.rev
    );
    // The resolver's lookup finds the component at the pinned commit.
    let (repo, commit) = here.find("test-cloud", url, &kept.rev).unwrap();
    assert_eq!(repo.manifest(commit).unwrap().name, "Cloud parts");
    let versions = LibraryRepo::open(&kept.dir).unwrap().versions().unwrap();
    assert!(versions.iter().any(|v| v.label == "v1.0.0"), "{versions:?}");
    // An older version kept later leaves the default branch on the newest.
    let older = here
        .keep_snapshot(url, "0.9.0", 1_780_000_000, &files)
        .unwrap();
    let repo = LibraryRepo::open(&kept.dir).unwrap();
    assert_eq!(
        repo.head().unwrap().map(|id| id.to_string()),
        Some(kept.rev.clone())
    );
    assert_ne!(older.rev, kept.rev);
    // A version kept before is found by its tag, with its manifest and
    // files (mitcad#4070); one never kept, or another library, is not.
    let cached = here.kept_snapshot(url, "1.0.0").expect("kept before");
    assert_eq!(cached.kept, kept);
    assert_eq!(cached.manifest.name, "Cloud parts");
    assert_eq!(cached.files, 2);
    assert!(here.kept_snapshot(url, "3.0.0").is_none());
    let other = "https://cloud.example.invalid/libraries/other";
    assert!(here.kept_snapshot(other, "1.0.0").is_none());
    assert!(there.kept_snapshot(url, "0.9.0").is_none());
    // A snapshot without a manifest or with a path outside is refused.
    assert!(here.keep_snapshot(url, "2.0.0", 0, &files[1..]).is_err());
    let outside = vec![files[0].clone(), ("../x".to_owned(), Vec::new())];
    assert!(here.keep_snapshot(url, "2.0.0", 0, &outside).is_err());
}
