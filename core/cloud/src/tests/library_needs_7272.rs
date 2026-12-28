// SPDX-License-Identifier: MIT
//! Libraries of MitCad Cloud whose versions need a newer MitCad
//! (mitcad#7272), against the fake service, whose list of versions does not
//! give the field, as the service's does not: the newest version that this
//! MitCad can use is offered and downloaded, one that needs a newer MitCad
//! is refused before any file of it, and an update by `latest` never brings
//! one.

use std::path::Path;

use mitcad_vcs::library::{LibraryCache, api};
use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, scratch};
use crate::fake::{FakeService, seeded_libraries};

const FAR: &str = "999.0.0";

/// Approves `version` of the library, for MitCad `oldest` or newer.
fn approve(fake: &FakeService, version: &str, oldest: &Value) {
    let mut body = json!({"library": "example-bolts", "version": version});
    if !oldest.is_null() {
        body["min_mitcad"] = oldest.clone();
    }
    let answer = control(fake, "library-newer", &body);
    assert_eq!(answer["version"], version, "{answer}");
}

fn fetch(fake: &FakeService, cache: &Path, version: Option<&str>) -> Value {
    let mut command = json!({"cmd": "community_library_fetch", "service": fake.address,
                             "library": "example-bolts", "cache": cache.to_string_lossy()});
    if let Some(version) = version {
        command["version"] = json!(version);
    }
    cmd(command)
}

fn info(fake: &FakeService, cache: Option<&Path>) -> Value {
    let mut command =
        json!({"cmd": "library_info", "service": fake.address, "library": "example-bolts"});
    if let Some(cache) = cache {
        command["cache"] = json!(cache.to_string_lossy());
    }
    ok(command)
}

/// The requests whose line has `part`.
fn asked(fake: &FakeService, part: &str) -> usize {
    fake.world()
        .log
        .iter()
        .filter(|l| l.starts_with("GET ") && l.contains(part))
        .count()
}

/// The versions of the library in `cache`, by their tags.
fn kept(cache: &Path) -> Vec<String> {
    let answer = api::command(
        r#"{"cmd": "library_list"}"#,
        &LibraryCache::new(cache.to_path_buf()),
        None,
        None,
    )
    .expect("library_list");
    let answer: Value = serde_json::from_str(&answer).expect("JSON");
    answer["libraries"][0]["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v["label"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn assert_refused(answer: &Value) {
    assert_eq!(answer["error"]["class"], "needs_mitcad", "{answer}");
    assert_eq!(answer["error"]["detail"]["mitcad"], FAR, "{answer}");
    assert_eq!(
        answer["error"]["message"], "Example bolts needs MitCad 999.0.0 or newer",
        "{answer}"
    );
}

#[test]
fn the_older_version_that_works_is_offered_and_downloaded() {
    let fake = FakeService::start(seeded_libraries());
    let folder = scratch("library-needs").within("libraries");
    // 1.0.0 names no MitCad; the two newer ones need one that is not out.
    approve(&fake, "1.1.0", &json!(FAR));
    approve(&fake, "1.2.0", &json!(FAR));

    let told = info(&fake, None);
    assert_eq!(told["approved"], "1.2.0", "{told}");
    assert_eq!(told["offered"], "1.0.0", "{told}");
    assert_eq!(told["needs_mitcad"], Value::Null, "{told}");
    assert_eq!(
        told["newer_needs_mitcad"],
        json!({"library": "Example bolts", "mitcad": FAR,
               "text": "A newer version of Example bolts needs MitCad 999.0.0 or newer."}),
        "{told}"
    );
    let versions = told["library"]["versions"].as_array().expect("versions");
    let marks: Vec<(&str, bool)> = versions
        .iter()
        .map(|v| {
            (
                v["version"].as_str().unwrap_or_default(),
                v["needs_mitcad"].is_null(),
            )
        })
        .collect();
    assert_eq!(marks, [("1.2.0", false), ("1.1.0", false), ("1.0.0", true)]);
    assert_eq!(asked(&fake, "/blobs/"), 0, "read from the manifests alone");
    // A version never changes: asked once in the process.
    let lists = asked(&fake, "/versions/");
    assert_eq!(lists, 3);
    assert_eq!(info(&fake, None)["offered"], "1.0.0");
    assert_eq!(asked(&fake, "/versions/"), lists);

    // The newer one by its name is refused, nothing of it downloaded.
    assert_refused(&fetch(&fake, &folder, Some("1.2.0")));
    assert_eq!(asked(&fake, "/blobs/"), 0);
    assert!(kept(&folder).is_empty());

    // The current one asked for: the one that works comes.
    let got = fetch(&fake, &folder, None);
    assert!(got["error"].is_null(), "{got}");
    assert_eq!(got["version"], "1.0.0", "{got}");
    assert_eq!(kept(&folder), ["v1.0.0"]);

    // An update brings nothing in its place while the newer ones wait, and
    // the next version that works when it comes.
    let again = fetch(&fake, &folder, None);
    assert_eq!(again["cached"], true, "{again}");
    assert_eq!(again["rev"], got["rev"], "{again}");
    approve(&fake, "1.3.0", &json!("0.1.0"));
    let newer = fetch(&fake, &folder, None);
    assert_eq!(newer["version"], "1.3.0", "{newer}");
    assert_eq!(kept(&folder), ["v1.3.0", "v1.0.0"]);
}

#[test]
fn a_library_with_only_newer_versions_says_so_and_is_not_downloaded() {
    let fake = FakeService::start(seeded_libraries());
    {
        let mut world = fake.world();
        let version = &mut world.libraries.libraries[0].versions[0];
        version.manifest["min_mitcad"] = json!(FAR);
        version.created = 1_700_000_000;
    }
    let folder = scratch("library-needs-all").within("libraries");
    let told = info(&fake, Some(&folder));
    assert_eq!(told["offered"], "", "{told}");
    assert_eq!(told["newer_needs_mitcad"], Value::Null, "{told}");
    assert_eq!(
        told["needs_mitcad"],
        json!({"library": "Example bolts", "mitcad": FAR, "text": "Example bolts needs MitCad 999.0.0 or newer."}),
        "{told}"
    );
    // Its components are listed all the same.
    let listed = ok(json!({"cmd": "library_components", "service": fake.address}));
    assert_eq!(listed["items"][0]["key"], "hex-bolt", "{listed}");
    for version in [None, Some("latest"), Some("1.0.0")] {
        assert_refused(&fetch(&fake, &folder, version));
    }
    assert_eq!(asked(&fake, "/blobs/"), 0, "nothing downloaded");
    assert!(!folder.exists(), "nothing kept");

    // A web page's link to it names what the version needs.
    let found = ok(json!({"cmd": "link_target", "service": fake.address,
        "link": "mitcad://library/insert?library=example-bolts&version=1.0.0&component=hex-bolt"}));
    let version = &found["target"]["library"]["versions"][0];
    assert_eq!(version["needs_mitcad"]["mitcad"], FAR, "{found}");
}

#[test]
fn a_field_that_is_no_version_stops_nothing() {
    let fake = FakeService::start(seeded_libraries());
    let folder = scratch("library-needs-words").within("libraries");
    approve(&fake, "1.1.0", &json!("the next one"));
    let told = info(&fake, None);
    assert_eq!(told["offered"], "1.1.0", "{told}");
    assert_eq!(
        told["notes"],
        json!([
            "Example bolts: min_mitcad \"the next one\" is not a version of MitCad and is not used"
        ])
    );
    assert_eq!(fetch(&fake, &folder, None)["version"], "1.1.0");
    // The version in the cache answers without the service.
    let lists = asked(&fake, "/versions/");
    approve(&fake, "1.2.0", &Value::Null);
    let told = info(&fake, Some(&folder));
    assert_eq!(told["offered"], "1.2.0", "{told}");
    assert_eq!(told["notes"], json!([]), "{told}");
    assert_eq!(asked(&fake, "/versions/"), lists + 1);
}
