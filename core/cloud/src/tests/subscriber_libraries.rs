// SPDX-License-Identifier: MIT
//! MitCad's libraries for Pro and Enterprise subscribers (mitcad#6093)
//! against the fake service: listed only when asked for, described to
//! everybody, downloaded only with a subscription in force that covers the
//! version (Enterprise covers Pro too). A version got during a subscription
//! is inserted, changed to another size and copied after the subscription
//! ended, signed out and offline, without anything asked of the service; a
//! newer one is refused in words and the kept one stays. A design with such
//! a part opens on a computer without the library with the bodies saved in
//! it, and publishing a design tells the service which of them it uses.
//! The catalogue is read page by page to its end, each component once, with
//! and without the closed libraries (mitcad#6700).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use mitcad_model::library::PART_LIBRARY_LICENSE;
use mitcad_model::testing::MockKernel;
use mitcad_model::{ComponentUid, Document, InsertOptions, LibraryChange, LibraryPart};
use mitcad_vcs::library::{LibraryCache, LibraryResolver};
use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded_groups, seeded_subscriber_libraries};

/// The catalogue's libraries with their access levels, by their ids.
fn listed(fake: &FakeService, subscriber: bool) -> Vec<(String, String)> {
    let page = ok(json!({"cmd": "library_components", "service": fake.address,
                         "subscriber": subscriber}));
    let mut found: Vec<(String, String)> = page["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| {
            let field = |name: &str| {
                item["library"][name]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            };
            (field("key"), field("access"))
        })
        .collect();
    found.sort();
    found
}

/// Ada's subscription becomes `level` in force; None ends it.
fn subscribe(fake: &FakeService, level: Option<&str>) {
    let answer = control(fake, "library-subscription", &json!({"level": level}));
    assert_eq!(answer["on"], true, "{answer}");
}

/// Whether each version of `library` can be downloaded, newest first.
fn fetchable(fake: &FakeService, library: &str) -> Vec<(String, Value)> {
    let info = ok(json!({"cmd": "library_info", "service": fake.address, "library": library}));
    info["library"]["versions"]
        .as_array()
        .expect("versions")
        .iter()
        .map(|v| {
            (
                v["version"].as_str().unwrap_or_default().to_owned(),
                v["can_fetch"].clone(),
            )
        })
        .collect()
}

fn fetch(fake: &FakeService, cache: &Path, library: &str, version: Option<&str>) -> Value {
    let mut command = json!({"cmd": "community_library_fetch", "service": fake.address,
                             "library": library, "cache": cache.to_string_lossy()});
    if let Some(version) = version {
        command["version"] = json!(version);
    }
    cmd(command)
}

fn blob_reads(fake: &FakeService) -> usize {
    fake.world()
        .log
        .iter()
        .filter(|l| l.starts_with("GET ") && l.contains("/blobs/"))
        .count()
}

/// The refusal of a version for subscribers: its class, the level it needs
/// and words that name the subscription.
fn assert_refused(answer: &Value, level: &str, words: &str) {
    assert_eq!(
        answer["error"]["class"], "subscription_required",
        "{answer}"
    );
    assert_eq!(
        answer["error"]["detail"]["details"]["level"], level,
        "{answer}"
    );
    assert!(
        answer["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains(words)),
        "{answer}"
    );
}

/// A design whose library parts are read from the libraries kept in
/// `cache`; `text` opened, or an empty design.
fn design(cache: &Path, text: Option<&str>) -> Document<MockKernel> {
    let mut doc = match text {
        Some(text) => Document::from_json(text, MockKernel::default()).expect("the design opens"),
        None => Document::new(MockKernel::default()),
    };
    doc.set_link_resolver(Some(Arc::new(LibraryResolver::new(LibraryCache::new(
        cache.to_path_buf(),
    )))));
    doc
}

/// The Dowel pin of a fetched version in one of its sizes.
fn dowel_pin(fetched: &Value, size: &str) -> LibraryPart {
    LibraryPart {
        library: "precision-pins".to_owned(),
        url: fetched["url"].as_str().expect("the address").to_owned(),
        rev: fetched["rev"].as_str().expect("the version").to_owned(),
        component: "dowel-pin".to_owned(),
        config: Some(size.to_owned()),
        standard: String::new(),
        part: None,
    }
}

/// The name a part's library gives it and the licence it keeps.
fn record(doc: &Document<MockKernel>, component: ComponentUid) -> (String, String) {
    let library = doc
        .assembly()
        .component(component)
        .and_then(|c| c.library.clone())
        .expect("a library part");
    (library.designation, library.license)
}

#[test]
fn closed_libraries_are_listed_when_asked_for_and_described_to_everybody() {
    let fake = FakeService::start(seeded_subscriber_libraries());
    let open = ("example-bolts".to_owned(), "everyone".to_owned());
    assert_eq!(listed(&fake, false), std::slice::from_ref(&open));
    let all = [
        open,
        ("machine-pins".to_owned(), "enterprise".to_owned()),
        ("precision-pins".to_owned(), "pro".to_owned()),
    ];
    assert_eq!(listed(&fake, true), all);
    let meta = ok(json!({"cmd": "community", "service": fake.address}));
    assert_eq!(meta["subscriptions"], true, "{meta}");
    // Its page, licence and components signed out; no download.
    let info = ok(json!({"cmd": "library_info", "service": fake.address,
                         "library": "precision-pins"}));
    let page = &info["library"];
    assert_eq!(page["access"], "pro", "{info}");
    // They are MitCad's own, Ben Example's library is not (mitcad#7305): on
    // the page and in the catalogue.
    assert_eq!(page["official"], true, "{info}");
    let cards = ok(json!({"cmd": "library_components", "service": fake.address,
                          "subscriber": true}));
    let mut official: Vec<(&str, bool)> = cards["items"]
        .as_array()
        .expect("the components")
        .iter()
        .map(|card| {
            let library = &card["library"];
            (
                library["key"].as_str().expect("a key"),
                library["official"].as_bool().expect("whose it is"),
            )
        })
        .collect();
    official.sort_unstable();
    assert_eq!(
        official,
        [
            ("example-bolts", false),
            ("machine-pins", true),
            ("precision-pins", true)
        ]
    );
    assert_eq!(page["versions"][0]["access"], "pro", "{info}");
    assert_eq!(page["versions"][0]["licence"], PART_LIBRARY_LICENSE);
    assert_eq!(page["versions"][0]["can_fetch"], false, "{info}");
    // With the subscriptions off there are none.
    control(&fake, "library-subscription", &json!({"on": false}));
    assert_eq!(listed(&fake, true).len(), 1);
    let gone = cmd(json!({"cmd": "library_info", "service": fake.address,
                          "library": "precision-pins"}));
    assert_eq!(gone["error"]["class"], "not_found", "{gone}");
}

/// Whether the application shows the Pro and Enterprise libraries, as the
/// groups' answer says it to the caller.
fn shown(fake: &FakeService) -> Value {
    let tree = ok(json!({"cmd": "community_groups", "service": fake.address}));
    assert!(tree["items"].is_array(), "{tree}");
    tree["subscriber_libraries_shown"].clone()
}

#[test]
fn the_service_says_whether_the_application_shows_the_closed_libraries() {
    let fake = FakeService::start(seeded_subscriber_libraries());
    let base = scratch("subscriber-shown");
    let cache = base.join("libraries");
    assert_eq!(shown(&fake), true);
    sign_in(&fake);
    subscribe(&fake, Some("pro"));
    let got = fetch(&fake, &cache, "precision-pins", None);
    assert!(got["error"].is_null(), "{got}");

    // Turned off while the application runs: the next answers hold none of
    // them; the version on this computer works.
    control(&fake, "library-shown", &json!({"shown": false}));
    assert_eq!(shown(&fake), false);
    assert_eq!(listed(&fake, true).len(), 1);
    let gone = cmd(json!({"cmd": "library_info", "service": fake.address,
                          "library": "machine-pins"}));
    assert_eq!(gone["error"]["class"], "not_found", "{gone}");
    let kept = fetch(&fake, &cache, "precision-pins", Some("1.0.0"));
    assert_eq!(kept["cached"], true, "{kept}");
    let mut doc = design(&cache, None);
    doc.insert_library_component(&dowel_pin(&kept, "M10x20"), &InsertOptions::default())
        .expect("the kept version is inserted");

    // An older service does not say it: hidden.
    control(&fake, "library-shown", &json!({"shown": null}));
    assert_eq!(shown(&fake), false);
    // On again, also signed out; and off with the subscriptions.
    control(&fake, "library-shown", &json!({"shown": true}));
    assert_eq!(shown(&fake), true);
    ok(json!({"cmd": "sign_out", "service": fake.address}));
    assert_eq!(shown(&fake), true);
    assert_eq!(listed(&fake, true).len(), 3);
    control(
        &fake,
        "library-subscription",
        &json!({"on": false, "email": "ada@example.invalid"}),
    );
    assert_eq!(shown(&fake), false);
}

#[test]
fn a_download_needs_a_subscription_that_covers_the_library() {
    let fake = FakeService::start(seeded_subscriber_libraries());
    let base = scratch("subscriber-levels");
    let cache = base.join("libraries");
    let pro_words = "a MitCad Pro or Enterprise subscription";
    let enterprise_words = "a MitCad Enterprise subscription";
    let refused_both = || {
        assert_refused(
            &fetch(&fake, &cache, "precision-pins", None),
            "pro",
            pro_words,
        );
        assert_refused(
            &fetch(&fake, &cache, "machine-pins", Some("1.0.0")),
            "enterprise",
            enterprise_words,
        );
        assert_eq!(blob_reads(&fake), 0, "nothing downloaded");
        assert!(!cache.exists(), "nothing kept");
    };
    // Signed out, then an account without a subscription.
    refused_both();
    sign_in(&fake);
    refused_both();
    assert_eq!(
        fetchable(&fake, "precision-pins"),
        [("1.0.0".to_owned(), json!(false))]
    );
    // An ended one is none.
    subscribe(&fake, Some("enterprise"));
    subscribe(&fake, None);
    refused_both();

    // Pro gets the Pro library only.
    subscribe(&fake, Some("pro"));
    let pro = fetch(&fake, &cache, "precision-pins", None);
    assert!(pro["error"].is_null(), "{pro}");
    assert_eq!(pro["access"], "pro", "{pro}");
    assert_eq!(pro["licence"], PART_LIBRARY_LICENSE);
    assert_eq!(
        fetchable(&fake, "precision-pins"),
        [("1.0.0".to_owned(), json!(true))]
    );
    assert_eq!(
        fetchable(&fake, "machine-pins"),
        [("1.0.0".to_owned(), json!(false))]
    );
    assert_refused(
        &fetch(&fake, &cache, "machine-pins", None),
        "enterprise",
        enterprise_words,
    );

    // Enterprise gets both.
    subscribe(&fake, Some("enterprise"));
    let other = base.join("enterprise-libraries");
    for (library, access) in [("precision-pins", "pro"), ("machine-pins", "enterprise")] {
        assert_eq!(
            fetchable(&fake, library),
            [("1.0.0".to_owned(), json!(true))]
        );
        let got = fetch(&fake, &other, library, None);
        assert!(got["error"].is_null(), "{got}");
        assert_eq!(got["access"], access, "{got}");
    }
    // The open library needs none, signed out too.
    ok(json!({"cmd": "sign_out", "service": fake.address}));
    let open = fetch(&fake, &other, "example-bolts", None);
    assert!(open["error"].is_null(), "{open}");
    assert_eq!(open["access"], "everyone", "{open}");
}

#[test]
fn a_version_got_before_works_after_the_subscription_signed_out_and_offline() {
    let fake = FakeService::start(seeded_subscriber_libraries());
    let base = scratch("subscriber-ended");
    let cache = base.join("libraries");
    sign_in(&fake);
    subscribe(&fake, Some("pro"));
    let got = fetch(&fake, &cache, "precision-pins", None);
    assert!(got["error"].is_null(), "{got}");
    assert_eq!(got["cached"], false, "{got}");

    // The subscription ends and a newer version comes.
    subscribe(&fake, None);
    control(&fake, "precision-pins", &json!({"version": "1.1.0"}));
    assert_eq!(
        fetchable(&fake, "precision-pins"),
        [
            ("1.1.0".to_owned(), json!(false)),
            ("1.0.0".to_owned(), json!(false))
        ]
    );
    let downloaded = blob_reads(&fake);
    assert_refused(
        &fetch(&fake, &cache, "precision-pins", Some("1.1.0")),
        "pro",
        "a MitCad Pro or Enterprise subscription",
    );
    assert_eq!(blob_reads(&fake), downloaded, "nothing downloaded");

    ok(json!({"cmd": "sign_out", "service": fake.address}));
    fake.world().offline = true;
    let asked = fake.world().log.len();
    let kept = fetch(&fake, &cache, "precision-pins", Some("1.0.0"));
    assert_eq!(kept["cached"], true, "{kept}");
    assert_eq!(kept["rev"], got["rev"], "{kept}");
    assert_eq!(kept["access"], "pro", "{kept}");

    // Inserted, changed to another size, with options, and as a copy.
    let mut doc = design(&cache, None);
    let (pin, _) = doc
        .insert_library_component(&dowel_pin(&kept, "M10x20"), &InsertOptions::default())
        .expect("the kept version is inserted");
    let licence = PART_LIBRARY_LICENSE.to_owned();
    assert_eq!(
        record(&doc, pin),
        ("ISO 2338 M10x20".to_owned(), licence.clone())
    );
    doc.update_library_parts(&[LibraryChange {
        component: pin,
        rev: None,
        config: Some("M10x30".to_owned()),
    }])
    .expect("another size");
    assert_eq!(
        record(&doc, pin),
        ("ISO 2338 M10x30".to_owned(), licence.clone())
    );
    let with_options = InsertOptions {
        parameters: Some(BTreeMap::new()),
        ..InsertOptions::default()
    };
    let (options, _) = doc
        .insert_library_component(&dowel_pin(&kept, "M10x20"), &with_options)
        .expect("inserted with its options");
    assert_eq!(record(&doc, options).1, licence);
    let copied = InsertOptions {
        link: false,
        ..InsertOptions::default()
    };
    let (copy, _) = doc
        .insert_library_component(&dowel_pin(&kept, "M10x20"), &copied)
        .expect("inserted as a copy");
    assert!(
        doc.assembly()
            .component(copy)
            .is_some_and(|c| c.link.is_none()),
        "a copy follows no library"
    );
    assert_eq!(record(&doc, copy).1, licence);

    // Saved and opened again: the same, without a message.
    let saved = doc.to_json();
    let mut opened = design(&cache, Some(&saved));
    assert_eq!(opened.update_links(None), Ok(Vec::<String>::new()));
    // Opening reads only; the bodies come with the recompute, as in the app.
    opened.recompute();
    for component in [pin, options, copy] {
        assert_eq!(opened.component_bodies(component).len(), 1);
        assert_eq!(record(&opened, component), record(&doc, component));
    }
    assert_eq!(
        fake.world().log.len(),
        asked,
        "nothing asked of the service"
    );
}

#[test]
fn a_design_opens_without_the_subscriber_library() {
    let fake = FakeService::start(seeded_subscriber_libraries());
    let base = scratch("subscriber-elsewhere");
    let cache = base.join("libraries");
    sign_in(&fake);
    subscribe(&fake, Some("pro"));
    let got = fetch(&fake, &cache, "precision-pins", None);
    assert!(got["error"].is_null(), "{got}");
    let mut doc = design(&cache, None);
    let (pin, _) = doc
        .insert_library_component(&dowel_pin(&got, "M10x20"), &InsertOptions::default())
        .expect("inserted");
    let name = doc
        .assembly()
        .component(pin)
        .expect("the part")
        .name
        .clone();
    let saved = doc.to_json();

    // Another computer: an empty library cache.
    let elsewhere = base.join("elsewhere");
    let mut opened = design(&elsewhere, Some(&saved));
    assert_eq!(
        opened.update_links(None),
        Ok(vec![format!(
            "{name}: its library is not on this computer; it keeps the bodies saved with the design"
        )])
    );
    opened.recompute();
    let bodies = opened.component_bodies(pin);
    assert_eq!(bodies.len(), 1);
    assert!(
        opened.body_shape(bodies[0]).is_some(),
        "the saved body is shown"
    );
    assert_eq!(record(&opened, pin), record(&doc, pin));
}

/// The app tells the service which components of its libraries the
/// published designs use, and the service answers with those of closed
/// libraries, which it counts.
#[test]
fn publishing_tells_the_service_which_library_parts_are_used() {
    let mut world = seeded_groups();
    let libraries = seeded_subscriber_libraries().libraries;
    world.libraries = libraries;
    let fake = FakeService::start(world);
    sign_in(&fake);
    let base = scratch("subscriber-publish");
    // A design with the pin, and one of a library from elsewhere. The part
    // is written as a design keeps it; no library is read for publishing.
    let part = |library: &str, component: &str, url: &str, license: &str| {
        json!({"library": library, "url": url, "rev": "a".repeat(40), "label": "v1.0.0",
               "component": component, "path": format!("pins/{component}.mitcad"),
               "designation": format!("{component} M10x20"), "license": license})
    };
    let own = format!("{}/libraries/precision-pins", fake.address);
    let design = json!({"format": "mitcad", "version": 2, "components": [
        {"uid": "C1", "library": part("precision-pins", "dowel-pin", &own, PART_LIBRARY_LICENSE)},
        {"uid": "C2", "library": part("precision-pins", "dowel-pin", &own, PART_LIBRARY_LICENSE)},
        {"uid": "C3", "library": part("other", "nut", "https://example.org/other.git", "MIT")}]});
    let path = base.join("deck.mitcad");
    std::fs::write(&path, design.to_string()).expect("design");

    let parts: Value = serde_json::from_str(
        &mitcad_vcs::library::api::command(
            &json!({"cmd": "design_library_parts", "designs": [path.to_string_lossy()]})
                .to_string(),
            &LibraryCache::new(base.join("libraries")),
            None,
            None,
        )
        .expect("the design's parts"),
    )
    .expect("JSON");
    let named: Vec<(&str, bool)> = parts["parts"]
        .as_array()
        .expect("parts")
        .iter()
        .map(|p| {
            (
                p["name"].as_str().unwrap_or_default(),
                p["subscriber"] == true,
            )
        })
        .collect();
    assert_eq!(
        named,
        [("dowel-pin M10x20", true), ("nut M10x20", false)],
        "{parts}"
    );

    let spaces = ok(json!({"cmd": "spaces", "service": fake.address}));
    let space = spaces["spaces"]
        .as_array()
        .expect("spaces")
        .iter()
        .find(|s| s["kind"] == "personal")
        .expect("the personal space")
        .clone();
    let children = ok(json!({"cmd": "children", "service": fake.address, "id": space["root_id"]}));
    let terrace = children["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["name"] == "Terrace")
        .expect("the project")["id"]
        .clone();
    let published = ok(json!({"cmd": "publish", "service": fake.address,
                              "project_id": terrace, "space_id": space["id"],
                              "title": "Garden terrace", "category": "Household",
                              "licence": "CC-BY-4.0", "designs": [path.to_string_lossy()]}));
    assert_eq!(
        published["publication"]["subscriber_parts"],
        json!([{"library": "precision-pins", "library_name": "Precision pins",
                "component": "dowel-pin", "name": "Dowel pin", "licence": PART_LIBRARY_LICENSE}]),
        "{published}"
    );
    assert_eq!(published["publication"]["licence"], "CC-BY-4.0");
}

/// A library of `count` components in the group `group`, as its manifest.
fn large_manifest(key: &str, group: &str, count: usize) -> Value {
    let components: Vec<Value> = (1..=count)
        .map(|n| {
            json!({"id": format!("{key}-{n:02}"), "path": format!("parts/{key}-{n:02}.mitcad"),
                   "name": format!("{group} {n:02}"), "category": "all"})
        })
        .collect();
    json!({"format": "mitcad-library", "version": 1, "id": key, "name": group,
           "license": "MIT", "library_version": "1.0.0",
           "categories": [{"id": "all", "name": group}], "components": components})
}

/// Every page of a catalogue question (`fields` beside the command's), as
/// Insert from Library reads them: the sizes of the pages and the
/// components, `<library>/<component>`, in the order they came.
fn read_to_the_end(fake: &FakeService, fields: &Value) -> (Vec<usize>, Vec<String>) {
    let mut command = json!({"cmd": "library_components", "service": fake.address, "limit": 48});
    for (name, value) in fields.as_object().expect("fields") {
        command[name.as_str()] = value.clone();
    }
    let (mut pages, mut found) = (Vec::new(), Vec::new());
    loop {
        let page = ok(command.clone());
        let items = page["items"].as_array().expect("items");
        pages.push(items.len());
        found.extend(items.iter().map(|item| {
            format!(
                "{}/{}",
                item["library"]["key"].as_str().unwrap_or_default(),
                item["key"].as_str().unwrap_or_default()
            )
        }));
        assert!(pages.len() < 20, "the pages end: {pages:?}");
        match page["next_cursor"].as_str() {
            Some(cursor) => command["cursor"] = json!(cursor),
            None => return (pages, found),
        }
    }
}

#[test]
fn the_catalogue_is_read_page_by_page_open_and_closed() {
    let mut world = seeded_subscriber_libraries();
    let ben = world
        .account_by_email("ben@example.invalid")
        .expect("Ben")
        .id
        .clone();
    for (key, group, count, access) in [
        ("workshop-grid", "Workshop", 60, "everyone"),
        ("drive-motors", "Motors", 50, "pro"),
        ("lifting-gear", "Lifting", 6, "enterprise"),
        ("round-pages", "Shelves", 48, "everyone"),
    ] {
        world.add_approved_library(&ben, &large_manifest(key, group, count), "{}");
        assert!(world.set_library_access(key, "1.0.0", access));
    }
    let fake = FakeService::start(world);
    let once = |found: &[String]| {
        let distinct: BTreeSet<&String> = found.iter().collect();
        assert_eq!(distinct.len(), found.len(), "each comes once: {found:?}");
    };

    // The open ones: the Hex bolt and the two open libraries.
    let (pages, open) = read_to_the_end(&fake, &json!({}));
    assert_eq!(pages, [48, 48, 13]);
    once(&open);
    assert!(!open.iter().any(|c| c.starts_with("drive-motors/")));
    // With the closed ones, Lifting past the first page.
    let (pages, all) = read_to_the_end(&fake, &json!({"subscriber": true}));
    assert_eq!(pages, [48, 48, 48, 23]);
    once(&all);
    assert!(open.iter().all(|c| all.contains(c)));
    let lifting = |c: &String| c.starts_with("lifting-gear/");
    assert!(!all[..48].iter().any(lifting));
    assert_eq!(all.iter().filter(|c| lifting(c)).count(), 6);

    // A group, a search and a library of more than one page; a last page
    // that is full is followed by an empty one.
    let (pages, motors) =
        read_to_the_end(&fake, &json!({"subscriber": true, "category": "motors"}));
    assert_eq!(pages, [48, 2]);
    once(&motors);
    let (pages, _) = read_to_the_end(&fake, &json!({"category": "motors"}));
    assert_eq!(pages, [0]);
    let (pages, found) = read_to_the_end(&fake, &json!({"q": "workshop"}));
    assert_eq!(pages, [48, 12]);
    once(&found);
    let (pages, library) = read_to_the_end(&fake, &json!({"library": "round-pages"}));
    assert_eq!(pages, [48, 0]);
    once(&library);

    // The tree counts every one of them, whatever page it is on.
    let tree = ok(json!({"cmd": "community_groups", "service": fake.address}));
    let count = |path: &str| {
        tree["items"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|group| group["path"] == path)
            .map(|group| group["components"].clone())
    };
    assert_eq!(count("Workshop"), Some(json!(60)), "{tree}");
    assert_eq!(count("Motors"), Some(json!(50)), "{tree}");
    assert_eq!(count("Lifting"), Some(json!(6)), "{tree}");

    // A cursor that is none is refused.
    let refused = cmd(json!({"cmd": "library_components", "service": fake.address,
                             "cursor": "nowhere"}));
    assert!(refused["error"].is_object(), "{refused}");
}
