// SPDX-License-Identifier: MIT
//! The Community library (mitcad#2776) against the fake service: the
//! curated tree and its search by name and synonyms without a sign-in;
//! a library of one's own sent as a version (in review, invisible to
//! others and to the catalogue), refused before anything is sent while
//! the Community library still needs something or without an account;
//! rejected with the curator's reason, also per component, the answer in
//! the publisher's activity; sent again, approved with a group renamed
//! by the curator; the placement offered back; the catalogue listing the
//! component in its curated group; what a next version changes; and a
//! version fetched into the library cache as the commit a design pins.

use std::path::Path;

use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded_libraries, seeded_library_versions};

fn names(answer: &Value, field: &str) -> Vec<String> {
    answer["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item[field].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// A library of one's own on this computer: the manifest, its licence,
/// one design and its preview.
fn write_library(dir: &Path, version: &str, place: &str) {
    std::fs::create_dir_all(dir.join("brackets")).expect("folder");
    std::fs::create_dir_all(dir.join("previews")).expect("folder");
    let manifest = json!({"format": "mitcad-library", "version": 1, "id": "ada-brackets",
        "name": "Ada's brackets", "license": "MIT", "library_version": version,
        "description": "Brackets for shelves",
        "categories": [{"id": "angles", "name": place}],
        "components": [{"id": "angle", "path": "brackets/angle.mitcad", "name": "Angle bracket",
                        "category": "angles", "preview": "previews/angle.png"}]});
    std::fs::write(dir.join("mitcad-library.json"), manifest.to_string()).expect("manifest");
    std::fs::write(dir.join("LICENSE"), "MIT\n").expect("licence");
    std::fs::write(
        dir.join("brackets/angle.mitcad"),
        mitcad_model::file::empty_design(),
    )
    .expect("design");
    std::fs::write(dir.join("previews/angle.png"), b"\x89PNG\r\n\x1a\nfake").expect("preview");
}

#[test]
fn the_tree_and_the_catalogue_answer_without_a_sign_in() {
    let fake = FakeService::start(seeded_libraries());
    let tree = ok(json!({"cmd": "community_groups", "service": fake.address}));
    assert_eq!(
        names(&tree, "path"),
        [
            "Bearings",
            "Brackets",
            "Fasteners",
            "Fasteners/Nuts",
            "Fasteners/Screws"
        ]
    );
    let screws = tree["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["path"] == "Fasteners/Screws")
        .unwrap()
        .clone();
    assert_eq!(screws["components"], 1, "{screws}");
    // Similar names before a new group: by name and by synonym.
    let bolts = ok(json!({"cmd": "community_groups", "service": fake.address, "q": "Bolt"}));
    assert_eq!(names(&bolts, "path"), ["Fasteners/Screws"]);
    let mounts = ok(json!({"cmd": "community_groups", "service": fake.address, "q": "mount"}));
    assert_eq!(names(&mounts, "path"), ["Brackets"]);
    // The catalogue by group (a parent lists its subgroups' components),
    // by words, and a group that does not exist finds nothing.
    let fasteners =
        ok(json!({"cmd": "library_components", "service": fake.address, "category": "fasteners"}));
    assert_eq!(names(&fasteners, "name"), ["Hex bolt"]);
    assert_eq!(fasteners["items"][0]["library"]["name"], "Example bolts");
    assert_eq!(fasteners["items"][0]["group"]["path"], "Fasteners/Screws");
    let words = ok(json!({"cmd": "library_components", "service": fake.address, "q": "hexagon"}));
    assert_eq!(names(&words, "name"), ["Hex bolt"]);
    let none =
        ok(json!({"cmd": "library_components", "service": fake.address, "category": "Bearings"}));
    assert_eq!(names(&none, "name"), Vec::<String>::new());
    let info = ok(json!({"cmd": "library_info", "service": fake.address,
                         "library": "example-bolts"}));
    assert_eq!(info["review"]["state"], "approved", "{info}");
    assert_eq!(info["approved"], "1.0.0");
}

#[test]
fn a_library_goes_through_review_and_comes_back_placed() {
    let fake = FakeService::start(seeded_libraries());
    let base = scratch("library-review");
    let dir = base.join("ada-brackets");
    let stage = base.join("stage");
    write_library(&dir, "", "Shelf hardware/Angles");

    // What the Community library still needs, before anything is sent.
    let changes = ok(json!({"cmd": "library_changes", "service": fake.address,
                            "dir": dir.to_string_lossy()}));
    assert_eq!(changes["added"], json!(["angle"]), "{changes}");
    assert_eq!(changes["published"], false);
    assert_eq!(
        changes["missing"],
        json!(["The library needs a version, such as 1.0.0."])
    );
    let refused = cmd(json!({"cmd": "library_submit", "service": fake.address,
                             "dir": dir.to_string_lossy(), "stage": stage.to_string_lossy()}));
    assert_eq!(refused["error"]["class"], "invalid", "{refused}");
    assert!(!stage.exists(), "nothing made before the library is ready");
    write_library(&dir, "1.0.0", "Shelf hardware/Angles");
    // Without an account: refused before anything is sent.
    let signed_out = cmd(json!({"cmd": "library_submit", "service": fake.address,
                                "dir": dir.to_string_lossy(), "stage": stage.to_string_lossy()}));
    assert_eq!(signed_out["error"]["class"], "signed_out", "{signed_out}");

    sign_in(&fake);
    let sent = ok(json!({"cmd": "library_submit", "service": fake.address,
                         "dir": dir.to_string_lossy(), "stage": stage.to_string_lossy(),
                         "notes": "First version"}));
    assert_eq!(sent["review"]["state"], "in_review", "{sent}");
    assert_eq!(sent["review"]["version"], "1.0.0");
    assert!(stage.join("brackets/angle.mitcad").is_file());
    // In review: not in the catalogue; the publisher sees its state.
    let listed = ok(json!({"cmd": "library_components", "service": fake.address,
                           "q": "angle"}));
    assert_eq!(names(&listed, "name"), Vec::<String>::new());
    let mine = ok(json!({"cmd": "my_libraries", "service": fake.address}));
    assert_eq!(mine["items"][0]["newest_state"], "in_review", "{mine}");
    // The same version again: the service's words.
    let twice = cmd(json!({"cmd": "library_submit", "service": fake.address,
                           "dir": dir.to_string_lossy(), "stage": stage.to_string_lossy()}));
    assert!(
        twice["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("sent before")),
        "{twice}"
    );

    // Rejected with a reason, one component named; the answer in the
    // publisher's activity.
    let rejected = control(
        &fake,
        "library-review",
        &json!({"library": "ada-brackets", "decision": "reject",
                "reason": "The preview is not a picture of the bracket.",
                "components": [{"component": "angle", "reason": "Show the bracket itself."}]}),
    );
    assert_eq!(rejected["state"], "rejected", "{rejected}");
    let info = ok(json!({"cmd": "library_info", "service": fake.address,
                         "library": "ada-brackets"}));
    assert_eq!(info["review"]["state"], "rejected", "{info}");
    assert_eq!(
        info["review"]["reason"],
        "The preview is not a picture of the bracket."
    );
    assert_eq!(info["review"]["rejected"][0]["component"], "angle");
    let activity = ok(json!({"cmd": "activity", "service": fake.address}));
    assert!(
        activity.to_string().contains("was not approved"),
        "{activity}"
    );

    // Sent again with a new version; approved with the group renamed by
    // the curator.
    // The library's index of its designs goes with it (mitcad#6102).
    write_library(&dir, "1.0.1", "Shelf hardware/Angles");
    let index = json!({"cmd": "library_index", "dir": dir.to_string_lossy()});
    let cache = mitcad_vcs::library::LibraryCache::new(base.join("cache"));
    mitcad_vcs::library::api::command(&index.to_string(), &cache, None, None).expect("the index");
    let again = ok(json!({"cmd": "library_submit", "service": fake.address,
                          "dir": dir.to_string_lossy(), "stage": stage.to_string_lossy()}));
    assert_eq!(again["review"]["state"], "in_review", "{again}");
    assert!(stage.join("mitcad-library-index.json").is_file());
    let approved = control(
        &fake,
        "library-review",
        &json!({"library": "ada-brackets", "decision": "approve",
                "groups": {"Shelf hardware/Angles": "Brackets/Angles"}}),
    );
    assert_eq!(approved["state"], "approved", "{approved}");
    let placement = ok(json!({"cmd": "library_placement", "service": fake.address,
                              "library": "ada-brackets"}));
    assert_eq!(placement["items"][0]["category"], "angles", "{placement}");
    assert_eq!(placement["items"][0]["group"]["path"], "Brackets/Angles");
    // The catalogue lists it in the curated group, under its parent too.
    let brackets =
        ok(json!({"cmd": "library_components", "service": fake.address, "category": "Brackets"}));
    assert_eq!(names(&brackets, "name"), ["Angle bracket"]);

    // The next version: nothing changed yet but the version; then the
    // design changes.
    write_library(&dir, "1.1.0", "Shelf hardware/Angles");
    let next = ok(json!({"cmd": "library_changes", "service": fake.address,
                         "dir": dir.to_string_lossy()}));
    assert_eq!(next["base_version"], "1.0.1", "{next}");
    assert_eq!(next["added"], json!([]));
    assert_eq!(next["changed"], json!([]));
    assert_eq!(next["missing"], json!([]));
    std::fs::write(dir.join("brackets/angle.mitcad"), "{}").expect("design");
    let next = ok(json!({"cmd": "library_changes", "service": fake.address,
                         "dir": dir.to_string_lossy()}));
    assert_eq!(next["changed"], json!(["angle"]), "{next}");

    // Fetched when a component is inserted: kept as the commit a design
    // pins, at the library's address.
    let cache = base.join("libraries");
    let fetched = ok(
        json!({"cmd": "community_library_fetch", "service": fake.address,
                            "library": "ada-brackets", "cache": cache.to_string_lossy()}),
    );
    assert_eq!(fetched["version"], "1.0.1", "{fetched}");
    assert_eq!(
        fetched["url"],
        format!("{}/libraries/ada-brackets", fake.address)
    );
    let library_cache = mitcad_vcs::library::LibraryCache::new(cache.clone());
    let (repo, commit) = library_cache
        .find(
            "ada-brackets",
            fetched["url"].as_str().unwrap(),
            fetched["rev"].as_str().unwrap(),
        )
        .expect("the fetched version");
    assert_eq!(repo.manifest(commit).unwrap().name, "Ada's brackets");
}

/// How many blobs the stand-in has served.
fn blob_reads(fake: &FakeService) -> usize {
    fake.world()
        .log
        .iter()
        .filter(|l| l.starts_with("GET ") && l.contains("/blobs/"))
        .count()
}

#[test]
fn a_version_fetched_before_comes_from_the_cache() {
    let fake = FakeService::start(seeded_libraries());
    let cache = scratch("library-fetch-cache").within("libraries");
    let fetch = |version: Option<&str>| {
        let mut command = json!({"cmd": "community_library_fetch", "service": fake.address,
                                 "library": "example-bolts", "cache": cache.to_string_lossy()});
        if let Some(version) = version {
            command["version"] = json!(version);
        }
        ok(command)
    };
    let first = fetch(None);
    assert_eq!(first["cached"], false, "{first}");
    assert_eq!(first["version"], "1.0.0");
    let downloaded = blob_reads(&fake);
    assert!(downloaded > 0, "the first fetch downloads the files");
    // The current version again: the library's page is asked for it, and
    // the version kept before answers without a download (mitcad#4070).
    let again = fetch(None);
    assert_eq!(again["cached"], true, "{again}");
    assert_eq!(again["url"], first["url"]);
    for field in ["name", "licence", "version", "rev", "tag", "files"] {
        assert_eq!(again[field], first[field], "{field}: {again} {first}");
    }
    assert_eq!(blob_reads(&fake), downloaded, "no blob downloaded again");
    assert!(
        fake.world()
            .log
            .iter()
            .any(|l| l == "GET /api/v1/libraries/example-bolts"),
        "the current version is asked of the library's page"
    );
    // By its version: the same, without asking the service at all.
    let before = fake.world().log.len();
    let named = fetch(Some("1.0.0"));
    assert_eq!(named["cached"], true, "{named}");
    assert_eq!(named["rev"], first["rev"]);
    assert_eq!(
        fake.world().log.len(),
        before,
        "nothing asked of the service"
    );
    // A version never kept is fetched from the service.
    let missing = cmd(
        json!({"cmd": "community_library_fetch", "service": fake.address,
                             "library": "example-bolts", "version": "9.9.9",
                             "cache": cache.to_string_lossy()}),
    );
    assert_eq!(missing["error"]["class"], "not_found", "{missing}");
}

/// The account's downloads of the day used up (mitcad#6917): the refusal
/// names the limit and keeps the service's own words, nothing is kept; a
/// version on this computer still answers, and the next day it is got.
#[test]
fn a_used_up_daily_download_limit_is_named_in_the_services_words() {
    let fake = FakeService::start(seeded_libraries());
    let cache = scratch("library-daily-limit").within("libraries");
    let fetch = || {
        cmd(
            json!({"cmd": "community_library_fetch", "service": fake.address,
                   "library": "example-bolts", "version": "1.0.0",
                   "cache": cache.to_string_lossy()}),
        )
    };
    control(&fake, "library-downloads", &json!({"used_up": true}));
    let refused = fetch();
    let error = &refused["error"];
    assert_eq!(error["class"], "too_many_requests", "{refused}");
    assert_eq!(error["detail"]["details"]["limit"], "download.account");
    assert_eq!(
        error["detail"]["message"],
        "Your daily download allowance is used up. It starts again at midnight UTC."
    );
    // Its page is no download.
    let info = ok(json!({"cmd": "library_info", "service": fake.address,
                         "library": "example-bolts"}));
    assert_eq!(info["approved"], "1.0.0", "{info}");

    control(&fake, "library-downloads", &json!({"used_up": false}));
    let got = fetch();
    assert_eq!(got["cached"], false, "nothing was kept: {got}");
    control(&fake, "library-downloads", &json!({"used_up": true}));
    assert_eq!(fetch()["cached"], true);
}

#[test]
fn a_catalogue_component_names_its_preview() {
    let fake = FakeService::start(seeded_libraries());
    let page = ok(json!({"cmd": "library_components", "service": fake.address, "q": "hex"}));
    let url = page["items"][0]["preview_url"]
        .as_str()
        .unwrap_or_else(|| panic!("a preview: {page}"))
        .to_owned();
    assert_eq!(
        url,
        "/api/v1/libraries/example-bolts/components/hex-bolt/preview"
    );
    // Served as a PNG picture without a sign-in, as the service does.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let answer = reqwest::blocking::Client::new()
        .get(format!("{}{url}", fake.address))
        .send()
        .expect("preview");
    assert_eq!(answer.status().as_u16(), 200);
    assert_eq!(answer.headers()["content-type"], "image/png");
    let data = answer.bytes().expect("picture");
    assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"), "a PNG picture");
    let nut = url.replace("hex-bolt", "nut");
    let none = reqwest::blocking::Client::new()
        .get(format!("{}{nut}", fake.address))
        .send()
        .expect("no preview");
    assert_eq!(none.status().as_u16(), 404);
}

/// A preview's ETag (mitcad#4684): asked with it, the service answers 304
/// until it renders the library's pictures again; then the same address
/// sends the new picture with a new ETag, and that one gets 304. The
/// stand-in alone: the client that asks with the ETag is the application's
/// (`app/cloud/LibraryPreviews.cpp`).
#[test]
fn the_stand_in_sends_a_preview_again_only_when_it_changed() {
    let fake = FakeService::start(seeded_libraries());
    let url = format!(
        "{}/api/v1/libraries/example-bolts/components/hex-bolt/preview",
        fake.address
    );
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::blocking::Client::new();
    let get = |etag: Option<&str>| {
        let mut request = client.get(&url);
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        let answer = request.send().expect("preview");
        let status = answer.status().as_u16();
        let tag = answer
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        (status, tag, answer.bytes().expect("body").to_vec())
    };
    let (status, first, picture) = get(None);
    assert_eq!(status, 200);
    assert!(
        first.starts_with('"') && first.ends_with('"') && first.len() > 2,
        "a quoted ETag: {first}"
    );
    let (status, tag, body) = get(Some(&first));
    assert_eq!(status, 304, "unchanged");
    assert_eq!(tag, first);
    assert!(body.is_empty(), "a 304 has no picture");
    assert_eq!(
        get(Some("\"other\"")).0,
        200,
        "another ETag gets the picture"
    );

    let rendered = control(
        &fake,
        "library-previews",
        &json!({"library": "example-bolts"}),
    );
    assert_eq!(rendered["previews"], 1, "{rendered}");
    let (status, second, changed) = get(Some(&first));
    assert_eq!(status, 200, "rendered again");
    assert_ne!(second, first);
    assert_ne!(changed, picture);
    assert!(changed.starts_with(b"\x89PNG\r\n\x1a\n"), "a PNG picture");
    assert_eq!(get(Some(&second)).0, 304, "the new picture unchanged");
    let missing = control(&fake, "library-previews", &json!({"library": "nothing"}));
    assert_eq!(missing["code"], "not_found", "{missing}");
}

/// A newer version with other pictures (mitcad#6793): the catalogue names it
/// and its preview is the new picture, the older version stays; the pictures
/// refused, nothing else is.
#[test]
fn a_newer_version_has_pictures_of_its_own() {
    let fake = FakeService::start(seeded_libraries());
    let _ = rustls::crypto::ring::default_provider().install_default();
    let client = reqwest::blocking::Client::new();
    let get = |path: &str| {
        let answer = client
            .get(format!("{}/api/v1/{path}", fake.address))
            .send()
            .expect("an answer");
        (
            answer.status().as_u16(),
            answer.bytes().expect("body").to_vec(),
        )
    };
    let preview = "libraries/example-bolts/components/hex-bolt/preview";
    let (status, first) = get(preview);
    assert_eq!(status, 200);
    let newer = json!({"library": "example-bolts", "version": "1.1.0", "width": 200});
    let added = control(&fake, "library-newer", &newer);
    assert_eq!(added["previews"], 1, "{added}");
    let (status, second) = get(preview);
    assert_eq!(status, 200);
    assert_ne!(second, first);
    // The PNG header's width and height.
    assert_eq!(second[16..24], [0, 0, 0, 200, 0, 0, 0, 150]);
    let (_, page) = get("library-components?library=example-bolts");
    let page: Value = serde_json::from_slice(&page).expect("a page");
    assert_eq!(page["items"][0]["library"]["version"], "1.1.0", "{page}");
    let (_, info) = get("libraries/example-bolts");
    let info: Value = serde_json::from_slice(&info).expect("a library");
    assert_eq!(info["versions"].as_array().map(Vec::len), Some(2), "{info}");

    control(&fake, "library-previews", &json!({"refuse": true}));
    assert_eq!(get(preview).0, 503);
    assert_eq!(get("libraries/example-bolts").0, 200);
    control(&fake, "library-previews", &json!({"refuse": false}));
    assert_eq!(get(preview).1, second);
    let taken = control(&fake, "library-newer", &newer);
    assert_eq!(taken["code"], "version_taken", "{taken}");
}

/// The sign-in the application's own picture requests carry (mitcad#7304):
/// none without an account; the account's, which the stand-in knows; one
/// the service refuses is renewed once, the rotated refresh token handed
/// over; an ended sign-in gives none.
#[test]
fn a_library_picture_is_asked_for_with_the_accounts_sign_in() {
    let fake = FakeService::start(seeded_libraries());
    let command = json!({"cmd": "picture_sign_in", "service": fake.address});
    assert!(ok(command.clone())["bearer"].is_null());
    sign_in(&fake);
    let client = reqwest::blocking::Client::new();
    let get = |bearer: Option<&str>| {
        let mut request = client.get(format!(
            "{}/api/v1/libraries/example-bolts/components/hex-bolt/preview",
            fake.address
        ));
        if let Some(bearer) = bearer {
            request = request.header("Authorization", format!("Bearer {bearer}"));
        }
        request.send().expect("an answer")
    };
    let reads = || control(&fake, "state", &json!({}))["preview_reads"].clone();
    let first = ok(command.clone());
    let bearer = first["bearer"].as_str().expect("a sign-in").to_owned();
    assert_eq!(get(Some(&bearer)).status().as_u16(), 200);
    assert_eq!(reads(), json!({"signed_in": 1, "without": 0}));
    assert_eq!(get(None).status().as_u16(), 200);
    assert_eq!(reads(), json!({"signed_in": 1, "without": 1}));
    // The same one until it runs out or the service refuses it.
    assert_eq!(ok(command.clone())["bearer"], bearer.as_str());
    fake.world().expire_access_tokens();
    let again = json!({"cmd": "picture_sign_in", "service": fake.address, "refused": bearer});
    let renewed = ok(again.clone());
    assert_ne!(renewed["bearer"], bearer.as_str());
    assert!(renewed["session"]["refresh_token"].is_string());
    // Refused for a second picture too: renewed already.
    let second = ok(again);
    assert_eq!(second["bearer"], renewed["bearer"]);
    assert!(second["session"].is_null(), "{second}");

    // Too many requests: 429 and how long to wait.
    control(&fake, "library-previews", &json!({"too_many": 7}));
    let refused = get(None);
    assert_eq!(refused.status().as_u16(), 429);
    assert_eq!(refused.headers()["retry-after"], "7");
    control(&fake, "library-previews", &json!({"too_many": 0}));
    assert_eq!(get(None).status().as_u16(), 200);

    fake.world().revoke_all();
    let ended = cmd(json!({"cmd": "picture_sign_in", "service": fake.address,
                           "refused": renewed["bearer"]}));
    assert_eq!(ended["error"]["class"], "sign_in_ended", "{ended}");
    assert!(ok(command)["bearer"].is_null(), "signed out");
}

/// The web page's insert links (mitcad#6182): the component at the link's
/// older version is looked up without a sign-in and without fetching a file
/// of the library; what the service does not have is not found, each with
/// its code; a refused link sends nothing.
#[test]
fn an_insert_link_names_a_component_at_its_version() {
    let fake = FakeService::start(seeded_library_versions());
    let start = "mitcad://library/insert?library=example-bolts";
    let link =
        |text: &str| cmd(json!({"cmd": "link_target", "service": fake.address, "link": text}));
    let found = link(&format!(
        "{start}&version=1.0.0&component=hex-bolt&row=M5+%C3%97+16&copy=1"
    ));
    let target = &found["target"];
    assert_eq!(target["kind"], "library_component", "{found}");
    assert_eq!(target["title"], "Hex bolt");
    assert_eq!(target["author"], "Ben Example");
    assert_eq!(target["version"], "1.0.0");
    assert_eq!(target["row"], "M5 × 16");
    assert_eq!(target["copy"], true);
    let versions: Vec<&str> = target["library"]["versions"]
        .as_array()
        .expect("versions")
        .iter()
        .map(|v| v["version"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(versions, ["1.1.0", "1.0.0"], "{found}");
    // The card as the catalogue gives it, but at the link's version.
    let catalogue = ok(json!({"cmd": "library_components", "service": fake.address}));
    let (card, listed) = (&target["component"], &catalogue["items"][0]);
    assert_eq!(card["library"]["version"], "1.0.0");
    for field in [
        "key",
        "name",
        "standard",
        "category",
        "licence",
        "tags",
        "preview_url",
    ] {
        assert_eq!(card[field], listed[field], "{field}: {found} {catalogue}");
    }
    let plain = link(&format!("{start}&version=1.1.0&component=hex-bolt"));
    assert_eq!(plain["target"]["copy"], false, "{plain}");
    assert!(plain["target"]["row"].is_null(), "{plain}");
    for (missing, code) in [
        (
            "mitcad://library/insert?library=no-bolts&version=1.0.0&component=hex-bolt".to_owned(),
            "library_missing",
        ),
        (
            format!("{start}&version=9.9.9&component=hex-bolt"),
            "version_missing",
        ),
        (
            format!("{start}&version=1.0.0&component=nut"),
            "component_missing",
        ),
    ] {
        let answer = link(&missing);
        assert_eq!(answer["error"]["class"], "not_found", "{missing}: {answer}");
        assert_eq!(answer["error"]["detail"]["code"], code, "{answer}");
    }
    assert_eq!(blob_reads(&fake), 0, "a link fetches no file");
    fake.world().log.clear();
    let refused = link(&format!(
        "{start}&version=1.0.0&component=hex-bolt&host=127.0.0.1"
    ));
    assert_eq!(refused["error"]["class"], "invalid", "{refused}");
    assert!(fake.world().log.is_empty(), "a refused link sent something");
}

/// A version in review is its publisher's to see, but no link opens it.
#[test]
fn an_insert_link_to_a_version_in_review_is_not_found() {
    let fake = FakeService::start(seeded_library_versions());
    fake.world().libraries.libraries[0].versions[1].state = "in_review".to_owned();
    let answer = cmd(json!({"cmd": "link_target", "service": fake.address,
        "link": "mitcad://library/insert?library=example-bolts&version=1.1.0&component=hex-bolt"}));
    assert_eq!(
        answer["error"]["detail"]["code"], "version_missing",
        "{answer}"
    );
}

/// A library got once and a newer version approved since (mitcad#4192):
/// library_info lists both, newest first; the catalogue's component and
/// the one-library catalogue name the newer one; getting it keeps a
/// commit of its own beside the first, which stays as it was.
#[test]
fn a_newer_version_is_got_beside_the_kept_one() {
    let fake = FakeService::start(seeded_library_versions());
    let cache = scratch("library-versions-cache").within("libraries");
    let fetch = |version: Option<&str>| {
        let mut command = json!({"cmd": "community_library_fetch", "service": fake.address,
                                 "library": "example-bolts", "cache": cache.to_string_lossy()});
        if let Some(version) = version {
            command["version"] = json!(version);
        }
        ok(command)
    };
    let first = fetch(Some("1.0.0"));
    assert_eq!(first["cached"], false, "{first}");
    assert_eq!(first["version"], "1.0.0");
    let info =
        ok(json!({"cmd": "library_info", "service": fake.address, "library": "example-bolts"}));
    let versions: Vec<&str> = info["library"]["versions"]
        .as_array()
        .expect("versions")
        .iter()
        .map(|v| v["version"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(versions, ["1.1.0", "1.0.0"], "{info}");
    assert_eq!(info["approved"], "1.1.0", "{info}");
    let catalogue = ok(json!({"cmd": "library_components", "service": fake.address,
                              "library": "example-bolts"}));
    assert_eq!(names(&catalogue, "key"), ["hex-bolt"], "{catalogue}");
    assert_eq!(
        catalogue["items"][0]["library"]["version"], "1.1.0",
        "{catalogue}"
    );
    // The current version: the newer one, downloaded as a commit of its own.
    let newer = fetch(None);
    assert_eq!(newer["cached"], false, "{newer}");
    assert_eq!(newer["version"], "1.1.0");
    assert_eq!(newer["url"], first["url"]);
    assert_ne!(newer["rev"], first["rev"]);
    // The first kept as it was: got again from the cache, the same commit.
    let again = fetch(Some("1.0.0"));
    assert_eq!(again["cached"], true, "{again}");
    assert_eq!(again["rev"], first["rev"]);
}
