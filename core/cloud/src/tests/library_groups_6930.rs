// SPDX-License-Identifier: MIT
//! A Community library's components stay in the curated groups once the
//! library is got (mitcad#6930), against the fake service: a library whose
//! three groups the curators moved under Workshop is listed there by the
//! catalogue, then by `library_search` and `library_show` as its placement
//! says, also offline; what the placement does not say, or no placement,
//! leaves the manifest's groups, as does the same library from a folder; a
//! placement read again moves them, a failed reading changes nothing.

use serde_json::{Value, json};

use mitcad_vcs::library::{LibraryCache, api};

use super::{Scratch, cmd, ok, scratch};
use crate::fake::{FakeService, seeded_libraries};

/// The library `opengrid`: three groups at the top, a component in each and
/// one in two of them; `more` a category of a newer version.
fn manifest(version: &str, more: bool) -> Value {
    let mut manifest = json!({"format": "mitcad-library", "version": 1, "id": "opengrid",
        "name": "Open grid", "license": "MIT", "library_version": version,
        "categories": [{"id": "standard", "name": "openGrid"},
                       {"id": "lite", "name": "openGrid Lite"},
                       {"id": "heavy", "name": "openGrid Heavy"}],
        "components": [
            {"id": "board", "path": "grid/board.mitcad", "name": "Board", "category": "standard"},
            {"id": "lite-board", "path": "grid/lite-board.mitcad", "name": "Lite board",
             "category": "lite"},
            {"id": "snap", "path": "grid/snap.mitcad", "name": "Snap",
             "category": ["heavy", "standard"]}]});
    if more {
        for (list, entry) in [
            (
                "categories",
                json!({"id": "tools", "name": "openGrid Tools"}),
            ),
            (
                "components",
                json!({"id": "key", "path": "grid/key.mitcad", "name": "Key", "category": "tools"}),
            ),
        ] {
            manifest[list].as_array_mut().expect("a list").push(entry);
        }
    }
    manifest
}

/// The stand-in with the library, its groups moved by the curators.
fn service() -> FakeService {
    let mut world = seeded_libraries();
    let ben = world
        .account_by_email("ben@example.invalid")
        .expect("Ben")
        .id
        .clone();
    world.add_approved_library(
        &ben,
        &manifest("1.0.0", false),
        &mitcad_model::file::empty_design(),
    );
    for (from, to) in [
        ("openGrid", "Workshop/openGrid/Standard"),
        ("openGrid Lite", "Workshop/openGrid/Lite"),
        ("openGrid Heavy", "Workshop/openGrid/Heavy"),
    ] {
        world.move_community_group(from, to).expect("moved");
    }
    FakeService::start(world)
}

fn library_command(cache: &LibraryCache, command: Value) -> Value {
    let answer = api::command(&command.to_string(), cache, None, None).expect("the command");
    serde_json::from_str(&answer).expect("JSON")
}

/// A component's groups as paths.
fn paths(component: &Value) -> Vec<String> {
    component["groups"]
        .as_array()
        .expect("groups")
        .iter()
        .map(|group| {
            let names: Vec<&str> = group["path"]
                .as_array()
                .expect("a path")
                .iter()
                .filter_map(Value::as_str)
                .collect();
            names.join("/")
        })
        .collect()
}

/// The component `id` of an answer.
fn component<'a>(answer: &'a Value, id: &str) -> &'a Value {
    answer["components"]
        .as_array()
        .expect("components")
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no {id}: {answer}"))
}

/// The groups of the component `id` as the search lists it: of MitCad
/// Cloud's library at `address`, or (`elsewhere`) of the other one.
fn searched(cache: &LibraryCache, address: &str, elsewhere: bool, id: &str) -> Vec<String> {
    let found = library_command(cache, json!({"cmd": "library_search"}));
    let one = found["components"]
        .as_array()
        .expect("components")
        .iter()
        .find(|c| c["id"] == id && (c["url"] != address) == elsewhere)
        .unwrap_or_else(|| panic!("no {id}: {found}"));
    paths(one)
}

fn fetch(fake: &FakeService, cache: &Scratch, version: &str) -> Value {
    ok(
        json!({"cmd": "community_library_fetch", "service": fake.address, "library": "opengrid",
             "version": version, "cache": cache.to_string_lossy()}),
    )
}

#[test]
fn a_library_got_stays_in_the_curated_groups() {
    let fake = service();
    let folder = scratch("library-groups").within("libraries");
    let cache = LibraryCache::new(folder.to_path_buf());

    // Before it is got: the catalogue's groups, each with the count of its
    // components, one of two groups in both.
    let listed = ok(json!({"cmd": "library_components", "service": fake.address,
                           "library": "opengrid"}));
    let homes: Vec<&str> = listed["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["group"]["path"].as_str())
        .collect();
    assert_eq!(
        homes,
        [
            "Workshop/openGrid/Standard",
            "Workshop/openGrid/Lite",
            "Workshop/openGrid/Heavy"
        ],
        "{listed}"
    );
    let tree = ok(json!({"cmd": "community_groups", "service": fake.address}));
    let group = |path: &str| {
        tree["items"]
            .as_array()
            .expect("items")
            .iter()
            .find(|g| g["path"] == path)
            .cloned()
            .unwrap_or_else(|| panic!("no {path}: {tree}"))
    };
    assert_eq!(group("Workshop")["components"], 3);
    assert_eq!(group("Workshop/openGrid/Standard")["components"], 2);
    assert_eq!(group("Workshop/openGrid/Heavy")["components"], 1);
    assert_eq!(
        group("Workshop/openGrid/Lite")["former_paths"],
        json!(["openGrid Lite"])
    );

    // Got: the same groups, each of its categories by the placement, the
    // manifest's category as it was.
    let got = fetch(&fake, &folder, "1.0.0");
    assert_eq!(got["placed"], true, "{got}");
    let address = got["url"].as_str().expect("its address");
    let check = |what: &str| {
        for answer in [
            library_command(&cache, json!({"cmd": "library_search"})),
            library_command(&cache, json!({"cmd": "library_show", "url": address})),
        ] {
            assert_eq!(
                paths(component(&answer, "board")),
                ["Workshop/openGrid/Standard"],
                "{what}"
            );
            assert_eq!(
                paths(component(&answer, "lite-board")),
                ["Workshop/openGrid/Lite"],
                "{what}"
            );
            assert_eq!(
                paths(component(&answer, "snap")),
                ["Workshop/openGrid/Heavy", "Workshop/openGrid/Standard"],
                "{what}"
            );
            let snap = component(&answer, "snap");
            assert_eq!(snap["category"], "heavy", "{what}");
            assert_eq!(snap["groups"][0]["category"], "heavy", "{what}");
        }
    };
    check("got");

    // Offline: the same, and a reading that fails changes nothing.
    let read_again = json!({"cmd": "library_placement", "service": fake.address,
                            "library": "opengrid", "cache": folder.to_string_lossy()});
    fake.world().offline = true;
    let failed = cmd(read_again.clone());
    assert!(failed["error"]["class"].is_string(), "{failed}");
    check("offline");
    fake.world().offline = false;

    // Moved again: read again, the components follow; then nothing is new.
    fake.world()
        .move_community_group("Workshop/openGrid", "Storage/openGrid")
        .expect("moved");
    check("moved, not read yet");
    assert_eq!(ok(read_again.clone())["changed"], true);
    assert_eq!(
        searched(&cache, address, false, "board"),
        ["Storage/openGrid/Standard"]
    );
    assert_eq!(ok(read_again)["changed"], false);

    // A newer version's category that the placement lacks: the manifest's
    // own group, beside the curated ones.
    fake.world().add_approved_version(
        "opengrid",
        &manifest("1.1.0", true),
        &mitcad_model::file::empty_design(),
    );
    fetch(&fake, &folder, "1.1.0");
    assert_eq!(searched(&cache, address, false, "key"), ["openGrid Tools"]);
    assert_eq!(
        searched(&cache, address, false, "lite-board"),
        ["Storage/openGrid/Lite"]
    );
}

#[test]
fn without_a_placement_the_manifests_groups_show() {
    let fake = service();
    let base = scratch("library-groups-manifest");
    let files = [(
        "mitcad-library.json".to_owned(),
        manifest("1.0.0", false).to_string().into_bytes(),
    )];
    let own = ["openGrid Heavy", "openGrid"];

    // Kept before MitCad read placements: the manifest's groups, until its
    // placement is read.
    let address = format!("{}/libraries/opengrid", fake.address);
    let cache = LibraryCache::new(base.join("libraries"));
    cache
        .keep_snapshot(&address, "1.0.0", 0, &files)
        .expect("kept");
    assert_eq!(searched(&cache, &address, false, "snap"), own);

    // The same library from a folder, beside it: its own groups, before and
    // after the other one's placement is read.
    let folder = base.join("opengrid").to_string_lossy().into_owned();
    cache
        .keep_snapshot(&folder, "1.0.0", 0, &files)
        .expect("kept");
    assert_eq!(searched(&cache, &address, true, "snap"), own);
    let read = ok(
        json!({"cmd": "library_placement", "service": fake.address, "library": "opengrid",
             "cache": base.join("libraries").to_string_lossy()}),
    );
    assert_eq!(read["changed"], true, "{read}");
    assert_eq!(
        searched(&cache, &address, false, "snap"),
        ["Workshop/openGrid/Heavy", "Workshop/openGrid/Standard"]
    );
    assert_eq!(searched(&cache, &address, true, "snap"), own);

    // A library that is not listed any more says nothing of its groups.
    fake.world().libraries.libraries.clear();
    let gone = ok(
        json!({"cmd": "library_placement", "service": fake.address, "library": "opengrid",
             "cache": base.join("libraries").to_string_lossy()}),
    );
    assert_eq!(gone["changed"], false, "{gone}");
    assert_eq!(
        searched(&cache, &address, false, "snap"),
        ["Workshop/openGrid/Heavy", "Workshop/openGrid/Standard"]
    );
}

#[test]
fn a_moved_group_keeps_its_earlier_path() {
    let fake = service();
    let in_group = |category: &str| {
        let page = ok(json!({"cmd": "library_components", "service": fake.address,
                             "category": category}));
        page["items"].as_array().expect("items").len()
    };
    assert_eq!(in_group("Workshop/openGrid"), 3);
    assert_eq!(in_group("opengrid lite"), 1);
    // Refused, nothing changed: under itself, a path another group has, a
    // group that is not there.
    for (from, to, code) in [
        ("Workshop", "Workshop/openGrid/Workshop", "bad_request"),
        ("Workshop/openGrid/Lite", "Bearings", "group_taken"),
        ("openGrid Lite", "Elsewhere", "not_found"),
    ] {
        let refused = fake.world().move_community_group(from, to);
        assert_eq!(refused, Err(code), "{from} to {to}");
    }
    assert_eq!(in_group("Workshop/openGrid"), 3);
    // An older service's answer has no earlier paths.
    fake.world().libraries.former_paths_untold = true;
    let tree = ok(json!({"cmd": "community_groups", "service": fake.address}));
    assert!(!tree.to_string().contains("former_paths"), "{tree}");
}
