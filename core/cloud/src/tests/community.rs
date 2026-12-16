// SPDX-License-Identifier: MIT
//! The community (mitcad#2335) against the fake service: the gallery's
//! categories and licences without a sign-in, the search by text,
//! category and tags (mitcad#2386) with its pages, Explore over projects
//! with drafts, a publication's page and its pictures kept in a
//! file, the same with an account's sign-in, and the fork: refused before
//! anything is sent without an account (no sign-in, the app's own
//! identity), refused by the original's licence rule, made in the
//! account's personal space under a free name, and opened as a working
//! copy with the publication's design. Drafts listed only when asked by
//! the command `community_projects`
//! (mitcad-cloud#54), and Insert from Community's part (mitcad#2360):
//! refused without an account, fetched by a fork into the cache with its
//! record and attribution, taken from the cache again without a call, and
//! fetched beside an unfinished folder with the earlier fork reused; a
//! draft fetched by its project's fork and kept while it has no newer save.

use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded_community};

fn titles(answer: &Value) -> Vec<String> {
    answer["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|card| card["title"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn forks_sent(fake: &FakeService) -> usize {
    fake.world()
        .log
        .iter()
        .filter(|line| line.starts_with("POST /api/v1/publications/") && line.ends_with("/fork"))
        .count()
}

#[test]
fn the_gallery_answers_without_a_sign_in() {
    let fake = FakeService::start(seeded_community());
    let meta = ok(json!({"cmd": "community", "service": fake.address}));
    assert_eq!(
        meta["categories"],
        json!(["Mechanical", "Household", "Tools", "Enclosures"]),
        "{meta}"
    );
    let licences = meta["licences"].as_array().expect("licences");
    assert_eq!(licences.len(), 10);
    let share_alike = licences
        .iter()
        .find(|l| l["id"] == "CC-BY-SA-4.0")
        .expect("CC BY-SA");
    assert_eq!(share_alike["fork_to"], json!(["CC-BY-SA-4.0"]));
    assert!(share_alike["rule"].as_str().is_some_and(|r| !r.is_empty()));

    let all = ok(json!({"cmd": "publications", "service": fake.address}));
    assert_eq!(all["total"], 5, "{all}");
    assert_eq!(all["items"].as_array().map(Vec::len), Some(5));
    assert!(all["next_cursor"].is_null());
    for card in all["items"].as_array().expect("items") {
        // The thumbnail is the publication's own file 0.
        assert_eq!(card["thumbnail_ord"], 0, "{card}");
        assert_eq!(card["author"]["name"], "Cleo Example");
    }

    // The text searches the title, tags, category and description.
    let gears = ok(json!({"cmd": "publications", "service": fake.address, "q": "gear"}));
    assert_eq!(titles(&gears), ["Planetary gear set"]);
    let workshop = ok(json!({"cmd": "publications", "service": fake.address, "q": "WORKSHOP"}));
    assert_eq!(workshop["total"], 2);
    let tools = ok(json!({"cmd": "publications", "service": fake.address, "category": "Tools"}));
    let mut found = titles(&tools);
    found.sort();
    assert_eq!(found, ["Bench vise jaw pads", "Hex key holder"]);
    let both = ok(
        json!({"cmd": "publications", "service": fake.address, "category": "Tools", "q": "hex"}),
    );
    assert_eq!(titles(&both), ["Hex key holder"]);
    let none = ok(json!({"cmd": "publications", "service": fake.address, "q": "turbine"}));
    assert_eq!(none["total"], 0);
    assert!(
        fake.world()
            .log
            .iter()
            .any(|line| line == "GET /api/v1/publications")
    );

    // Pages of two, as the service allows them.
    let mut seen = Vec::new();
    let mut cursor = Value::Null;
    for _ in 0..5 {
        let page = ok(
            json!({"cmd": "publications", "service": fake.address, "limit": 2,
                             "cursor": cursor}),
        );
        assert!(page["items"].as_array().is_some_and(|i| i.len() <= 2));
        seen.extend(titles(&page));
        cursor = page["next_cursor"].clone();
        if cursor.is_null() {
            break;
        }
    }
    assert_eq!(seen.len(), 5, "{seen:?}");
    assert!(cursor.is_null());
    // Never deeper than the listing's depth.
    fake.world().community.max_page_depth = 3;
    let first = ok(json!({"cmd": "publications", "service": fake.address, "limit": 2}));
    let second = ok(
        json!({"cmd": "publications", "service": fake.address, "limit": 2,
                           "cursor": first["next_cursor"]}),
    );
    assert_eq!(second["items"].as_array().map(Vec::len), Some(1));
    assert!(second["next_cursor"].is_null());
}

#[test]
fn the_gallery_narrows_by_tags() {
    // mitcad#2386: every tag must match, as the service keeps them.
    let fake = FakeService::start(seeded_community());
    let workshop =
        ok(json!({"cmd": "publications", "service": fake.address, "tags": ["workshop"]}));
    let mut found = titles(&workshop);
    found.sort();
    assert_eq!(
        found,
        ["Bench vise jaw pads", "Hex key holder"],
        "{workshop}"
    );
    assert!(
        fake.world()
            .log
            .iter()
            .any(|line| line == "GET /api/v1/publications"),
    );
    // Typed as people do: the service's spelling.
    let both = ok(
        json!({"cmd": "publications", "service": fake.address, "tags": ["Workshop", "hex key"]}),
    );
    assert_eq!(titles(&both), ["Hex key holder"], "{both}");
    let printable =
        ok(json!({"cmd": "publications", "service": fake.address, "tags": ["printable"]}));
    assert_eq!(
        titles(&printable),
        ["Single-board computer case", "Planetary gear set"]
    );
    // With a category and the text too.
    let tools = ok(json!({"cmd": "publications", "service": fake.address,
                          "tags": ["printable"], "category": "Tools"}));
    assert_eq!(tools["total"], 0, "{tools}");
    let text = ok(json!({"cmd": "publications", "service": fake.address,
                         "tags": ["workshop"], "q": "vise"}));
    assert_eq!(titles(&text), ["Bench vise jaw pads"]);
    // A card names its tags.
    assert!(
        text["items"][0]["tags"]
            .as_array()
            .is_some_and(|tags| tags.contains(&json!("workshop")))
    );
    // At most five, refused before anything is sent.
    let before = fake.world().log.len();
    let many = cmd(json!({"cmd": "publications", "service": fake.address,
                          "tags": ["a", "b", "c", "d", "e", "f"]}));
    assert_eq!(many["error"]["class"], "invalid", "{many}");
    assert_eq!(fake.world().log.len(), before);
    // The stand-in refuses six as the service does (the test's own client
    // needs the provider the crate's client installs).
    let _ = rustls::crypto::ring::default_provider().install_default();
    let raw = reqwest::blocking::get(format!(
        "{}/api/v1/publications?tag=a&tag=b&tag=c&tag=d&tag=e&tag=f",
        fake.address
    ))
    .expect("answer");
    assert_eq!(raw.status().as_u16(), 400);
}

#[test]
fn explore_lists_projects_by_tags_with_drafts_when_asked() {
    // The service's v0.7 `GET /projects` (mitcad-cloud#54): every public
    // project of a personal space from its first save, flat.
    let fake = FakeService::start(seeded_community());
    let _ = rustls::crypto::ring::default_provider().install_default();
    let get = |query: &str| -> Value {
        let text = reqwest::blocking::get(format!("{}/api/v1/projects?{query}", fake.address))
            .expect("answer")
            .text()
            .expect("text");
        serde_json::from_str(&text).expect("JSON")
    };
    let titles_of = |page: &Value| -> Vec<String> {
        let mut out: Vec<String> = page["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|card| card["title"].as_str().unwrap_or_default().to_owned())
            .collect();
        out.sort();
        out
    };
    // Published ones only by default: the five publications' projects.
    let published = get("limit=48");
    assert_eq!(published["total"], 5, "{published}");
    assert!(
        published["items"]
            .as_array()
            .expect("items")
            .iter()
            .all(|card| card["state"] == "published" && card["publication_short_id"].is_string())
    );
    let workshop = get("tag=workshop");
    assert_eq!(
        titles_of(&workshop),
        ["Bench vise jaw pads", "Hex key holder"]
    );
    // With the drafts: the saved, unpublished Desk organizer too.
    let drafts = get("tag=workshop&include_drafts=true");
    assert_eq!(
        titles_of(&drafts),
        ["Bench vise jaw pads", "Desk organizer", "Hex key holder"],
        "{drafts}"
    );
    let draft = drafts["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|card| card["name"] == "Desk organizer")
        .expect("the draft")
        .clone();
    assert_eq!(draft["state"], "draft");
    assert!(draft["publication_short_id"].is_null());
    assert!(draft["published_at"].is_null());
    assert_eq!(draft["owner"]["name"], "Cleo Example");
    // Flat: no folder named anywhere in a card.
    assert!(draft.get("parent_id").is_none() && draft.get("path").is_none());
    assert_eq!(get("tag=workshop&tag=desk&include_drafts=true")["total"], 1);
    assert_eq!(get("owner=nobody&include_drafts=true")["total"], 0);
}

#[test]
fn a_publication_and_its_pictures() {
    let fake = FakeService::start(seeded_community());
    let answer = ok(json!({"cmd": "publication", "service": fake.address, "ref": "p1"}));
    let publication = &answer["publication"];
    assert_eq!(publication["title"], "Planetary gear set", "{answer}");
    assert_eq!(publication["licence"], "CC-BY-4.0");
    assert_eq!(publication["project_name"], "Planetary gears");
    assert_eq!(answer["account"], false);
    assert!(
        publication["url"]
            .as_str()
            .is_some_and(|url| url.starts_with(&fake.address)),
        "{publication}"
    );
    // The design, not the project's marker.
    let designs = publication["designs"].as_array().expect("designs");
    assert_eq!(designs.len(), 1);
    assert_eq!(designs[0]["path"], "planetary-gear-set.mitcad");
    let kinds: Vec<&str> = publication["files"]
        .as_array()
        .expect("files")
        .iter()
        .filter_map(|f| f["kind"].as_str())
        .collect();
    assert_eq!(kinds, ["thumb", "image"]);

    let dir = scratch("community-pictures");
    for ord in [0, 1] {
        let path = dir.join(format!("p1-{ord}.png"));
        let kept = ok(
            json!({"cmd": "publication_file", "service": fake.address, "ref": "p1",
                             "ord": ord, "path": path.to_string_lossy()}),
        );
        let data = std::fs::read(&path).expect("the picture kept");
        assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"), "not a PNG");
        assert_eq!(kept["size"], data.len());
    }
    let missing = cmd(
        json!({"cmd": "publication_file", "service": fake.address, "ref": "p1",
                             "ord": 7, "path": dir.join("p1-7.png").to_string_lossy()}),
    );
    assert_eq!(missing["error"]["class"], "not_found", "{missing}");
    assert!(!dir.join("p1-7.png").exists());
    let gone = cmd(json!({"cmd": "publication", "service": fake.address, "ref": "p99"}));
    assert_eq!(gone["error"]["class"], "not_found");
    // A reference is one path segment, never a path.
    let bad = cmd(json!({"cmd": "publication", "service": fake.address, "ref": "../spaces"}));
    assert_eq!(bad["error"]["class"], "invalid");
}

#[test]
fn copying_needs_an_account() {
    let fake = FakeService::start(seeded_community());
    let refused = cmd(json!({"cmd": "publication_fork", "service": fake.address, "ref": "p1"}));
    assert_eq!(refused["error"]["class"], "signed_out", "{refused}");
    assert_eq!(forks_sent(&fake), 0, "nothing sent without a sign-in");

    // The app's own identity browses, but does not copy.
    ok(json!({"cmd": "installation_register", "service": fake.address}));
    let browsed = ok(json!({"cmd": "publications", "service": fake.address, "q": "clip"}));
    assert_eq!(titles(&browsed), ["Cable clip"]);
    let shown = ok(json!({"cmd": "publication", "service": fake.address, "ref": "p2"}));
    assert_eq!(shown["account"], false);
    let refused = cmd(json!({"cmd": "publication_fork", "service": fake.address, "ref": "p2"}));
    assert_eq!(refused["error"]["class"], "signed_out", "{refused}");
    assert_eq!(
        forks_sent(&fake),
        0,
        "nothing sent for the app's own identity"
    );
    assert!(fake.world().community.forks.is_empty());
}

#[test]
fn a_fork_is_a_project_of_ones_own() {
    let fake = FakeService::start(seeded_community());
    sign_in(&fake);
    // Signed in with an account, the gallery answers as before.
    let page =
        ok(json!({"cmd": "publications", "service": fake.address, "category": "Mechanical"}));
    assert_eq!(titles(&page), ["Planetary gear set"]);
    let shown = ok(json!({"cmd": "publication", "service": fake.address, "ref": "p1"}));
    assert_eq!(shown["account"], true);

    // The original's licence decides what the copy may carry.
    let refused = cmd(
        json!({"cmd": "publication_fork", "service": fake.address, "ref": "p3",
                             "licence": "CC0-1.0"}),
    );
    assert_eq!(refused["error"]["class"], "bad_request", "{refused}");
    assert_eq!(refused["error"]["detail"]["code"], "licence_not_allowed");

    let forked = ok(json!({"cmd": "publication_fork", "service": fake.address, "ref": "p1"}));
    let project = &forked["fork"]["project"];
    assert_eq!(project["name"], "Planetary gears", "{forked}");
    assert_eq!(project["licence"], "CC-BY-4.0");
    assert_eq!(project["access"], "manager");
    assert_eq!(forked["space_name"], "Ada Example");
    assert_eq!(forked["fork"]["files"].as_array().map(Vec::len), Some(2));
    assert!(
        forked["fork"]["attribution_text"]
            .as_str()
            .is_some_and(|t| t.contains("Cleo Example"))
    );
    // Opened as a working copy: the publication's design is there.
    let dir = scratch("community-fork").within("Planetary gears");
    let opened = ok(
        json!({"cmd": "open", "service": fake.address, "id": project["id"],
                           "dir": dir.to_string_lossy()}),
    );
    let root = std::path::PathBuf::from(opened["root"].as_str().expect("root"));
    assert!(root.join("planetary-gear-set.mitcad").is_file());

    // A second copy takes a free name; a licence the original allows.
    let again = ok(
        json!({"cmd": "publication_fork", "service": fake.address, "ref": "p1",
                          "licence": "CC-BY-SA-4.0"}),
    );
    assert_eq!(again["fork"]["project"]["name"], "Planetary gears (2)");
    assert_eq!(again["fork"]["project"]["licence"], "CC-BY-SA-4.0");
    let state = control(&fake, "community", &json!({}));
    let forks = state["forks"].as_array().expect("forks");
    assert_eq!(forks.len(), 2, "{state}");
    assert_eq!(forks[0]["account"], "Ada Example");
    assert_eq!(forks[0]["project"], "Ada Example/Planetary gears");
    assert_eq!(state["publications"][0]["remixes"], 2);
}

#[test]
fn drafts_only_when_asked() {
    // Every project is a draft or published (mitcad-cloud#54): published
    // ones by default, the drafts too with Show drafts.
    // Through the command `community_projects` (Explore over projects).
    let fake = FakeService::start(seeded_community());
    let published = ok(json!({"cmd": "community_projects", "service": fake.address}));
    assert_eq!(
        published["items"].as_array().map(Vec::len),
        Some(5),
        "{published}"
    );
    for card in published["items"].as_array().expect("items") {
        assert_eq!(card["state"], "published", "{card}");
        // The current publication's thumbnail, by its file.
        assert_eq!(card["thumbnail_ord"], 0, "{card}");
        assert!(card["publication_short_id"].is_string());
    }
    assert!(!titles(&published).contains(&"Desk organizer".to_owned()));
    assert!(
        fake.world()
            .log
            .iter()
            .any(|line| line == "GET /api/v1/projects")
    );
    // The drafts are the service's: every saved project of a personal space
    // without a publication, Cleo's "Desk organizer" and Ben's "Fixtures"
    // (from the seeded world) alike.
    let all =
        ok(json!({"cmd": "community_projects", "service": fake.address, "include_drafts": true}));
    assert_eq!(all["items"].as_array().map(Vec::len), Some(7), "{all}");
    let mut drafts: Vec<String> = all["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|card| card["state"] == "draft")
        .filter_map(|card| card["title"].as_str().map(str::to_owned))
        .collect();
    drafts.sort();
    assert_eq!(drafts, ["Desk organizer", "Fixtures"], "{all}");
    let draft = all["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|card| card["title"] == "Desk organizer")
        .expect("the draft")
        .clone();
    assert_eq!(draft["state"], "draft");
    assert!(draft["publication_short_id"].is_null());
    assert!(draft["thumbnail_ord"].is_null());
    // Its thumbnail is its project's preview picture (mitcad#3997), kept
    // by `project_picture`.
    let picture = &draft["thumbnail_picture"];
    assert_eq!(picture["project"], draft["id"], "{draft}");
    assert_eq!(picture["picture"], "");
    assert!(picture["version"].as_str().is_some_and(|v| !v.is_empty()));
    let dir = scratch("community-draft-pictures");
    let path = dir.join("draft.png");
    let kept = ok(json!({"cmd": "project_picture", "service": fake.address,
                         "project": picture["project"], "version": picture["version"],
                         "path": path.to_string_lossy()}));
    let data = std::fs::read(&path).expect("the draft's picture kept");
    assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"), "not a PNG");
    assert_eq!(kept["size"], data.len());
    let missing = cmd(json!({"cmd": "project_picture", "service": fake.address,
                             "project": "no-such-project",
                             "path": dir.join("none.png").to_string_lossy()}));
    assert_eq!(missing["error"]["class"], "not_found", "{missing}");
    assert!(!dir.join("none.png").exists());
    // A published card's thumbnail stays its publication's file.
    for card in published["items"].as_array().expect("items") {
        assert!(card["thumbnail_picture"].is_null(), "{card}");
    }
    // Searched with the text too.
    let desk = ok(json!({"cmd": "community_projects", "service": fake.address, "q": "desk"}));
    assert_eq!(titles(&desk), ["Cable clip"]);
    let desk = ok(
        json!({"cmd": "community_projects", "service": fake.address, "q": "desk",
               "include_drafts": true}),
    );
    let mut found = titles(&desk);
    found.sort();
    assert_eq!(found, ["Cable clip", "Desk organizer"]);
    // The publications' search has no drafts.
    let publications =
        ok(json!({"cmd": "publications", "service": fake.address, "include_drafts": true}));
    assert_eq!(publications["total"], 5);
}

#[test]
fn a_draft_is_fetched_by_its_projects_fork() {
    use crate::community_parts::{ATTRIBUTION_FILE, RECORD_FILE};

    let fake = FakeService::start(seeded_community());
    let draft = {
        let world = fake.world();
        world
            .resources
            .values()
            .find(|r| r.kind == "project" && r.name == "Desk organizer")
            .map(|r| r.id.clone())
            .expect("the draft")
    };
    let cache = scratch("community-draft-parts");
    let refused = cmd(
        json!({"cmd": "publication_part", "service": fake.address, "project": draft,
                             "dir": cache.to_string_lossy()}),
    );
    assert_eq!(refused["error"]["class"], "signed_out", "{refused}");
    sign_in(&fake);
    let fetched = ok(
        json!({"cmd": "publication_part", "service": fake.address, "project": draft,
                           "dir": cache.to_string_lossy()}),
    );
    assert_eq!(fetched["cached"], false, "{fetched}");
    let root = std::path::PathBuf::from(fetched["root"].as_str().expect("root"));
    assert!(
        root.ends_with(format!("draft-{draft}")),
        "{}",
        root.display()
    );
    assert!(root.join("desk-organizer.mitcad").is_file());
    assert!(root.join(RECORD_FILE).is_file() && root.join(ATTRIBUTION_FILE).is_file());
    let origin = &fetched["part"]["publication"];
    assert_eq!(origin["state"], "draft");
    assert_eq!(origin["project_id"], draft.as_str());
    assert_eq!(origin["licence"], "CC-BY-4.0");
    assert_eq!(origin["author"], "Cleo Example");
    assert_eq!(origin["id"], "");
    assert!(
        fake.world()
            .log
            .iter()
            .any(|line| line == &format!("POST /api/v1/projects/{draft}/fork"))
    );
    // Again: from the cache while the draft has no newer save.
    let again = ok(
        json!({"cmd": "publication_part", "service": fake.address, "project": draft,
                           "dir": cache.to_string_lossy()}),
    );
    assert_eq!(again["cached"], true, "{again}");
    let state = control(&fake, "community", &json!({}));
    assert_eq!(state["forks"].as_array().map(Vec::len), Some(1), "{state}");
}

#[test]
fn a_part_is_fetched_once_with_its_attribution() {
    use crate::community_parts::{ATTRIBUTION_FILE, RECORD_FILE};

    let fake = FakeService::start(seeded_community());
    let cache = scratch("community-parts");
    // Without an account nothing is forked or written (the fork's rule).
    let refused = cmd(
        json!({"cmd": "publication_part", "service": fake.address, "ref": "p1",
                             "dir": cache.to_string_lossy()}),
    );
    assert_eq!(refused["error"]["class"], "signed_out", "{refused}");
    assert_eq!(forks_sent(&fake), 0);
    assert!(
        std::fs::read_dir(&cache).is_ok_and(|mut entries| entries.next().is_none()),
        "nothing kept"
    );

    sign_in(&fake);
    let fetched = ok(
        json!({"cmd": "publication_part", "service": fake.address, "ref": "p1",
                           "dir": cache.to_string_lossy()}),
    );
    assert_eq!(fetched["cached"], false, "{fetched}");
    let root = std::path::PathBuf::from(fetched["root"].as_str().expect("root"));
    assert!(root.starts_with(&cache), "{}", root.display());
    let designs = fetched["designs"].as_array().expect("designs");
    assert_eq!(designs.len(), 1, "{fetched}");
    let design = std::path::PathBuf::from(designs[0].as_str().expect("design"));
    assert_eq!(design, root.join("planetary-gear-set.mitcad"));
    assert!(design.is_file());
    // A plain local folder: nothing uploads from it.
    assert!(!root.join(crate::workcopy::STATE_FILE).exists());
    // Its licence and attribution kept with it.
    let attribution = std::fs::read_to_string(root.join(ATTRIBUTION_FILE)).expect("attribution");
    assert!(
        attribution.contains("Planetary gear set by Cleo Example"),
        "{attribution}"
    );
    let record: Value =
        serde_json::from_str(&std::fs::read_to_string(root.join(RECORD_FILE)).expect("record"))
            .expect("JSON record");
    assert_eq!(record["format"], "mitcad-community-part");
    assert_eq!(record["service"], fake.address);
    let origin = &record["publication"];
    assert_eq!(origin["short_id"], "p1");
    assert_eq!(origin["title"], "Planetary gear set");
    assert_eq!(origin["licence"], "CC-BY-4.0");
    assert_eq!(origin["author"], "Cleo Example");
    assert_eq!(origin["state"], "published");
    assert!(
        origin["project_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
    assert!(
        origin["url"]
            .as_str()
            .is_some_and(|url| url.ends_with("/m/p1"))
    );
    assert_eq!(record["designs"][0]["path"], "planetary-gear-set.mitcad");
    assert!(
        record["designs"][0]["version_id"]
            .as_str()
            .is_some_and(|v| !v.is_empty())
    );
    assert_eq!(record["fork"]["reused"], false);
    assert_eq!(record["attribution"][0]["authors"], json!(["Cleo Example"]));
    assert_eq!(fetched["part"], record);
    assert_eq!(forks_sent(&fake), 1);
    let state = control(&fake, "community", &json!({}));
    assert_eq!(state["forks"].as_array().map(Vec::len), Some(1), "{state}");

    // Asked again: from the cache, nothing sent.
    let sent = fake.world().log.len();
    let again = ok(
        json!({"cmd": "publication_part", "service": fake.address, "ref": "p1",
                           "dir": cache.to_string_lossy()}),
    );
    assert_eq!(again["cached"], true, "{again}");
    assert_eq!(again["root"], fetched["root"]);
    assert_eq!(forks_sent(&fake), 1);
    assert!(
        fake.world().log[sent..]
            .iter()
            .all(|line| !line.starts_with("POST ") && !line.contains("/blobs/")),
        "only the publication's page asked"
    );

    // A cache that lost its design: fetched into a free folder beside the
    // unfinished one (nothing removed), the earlier fork reused.
    std::fs::remove_file(&design).expect("design removed");
    let refetched = ok(
        json!({"cmd": "publication_part", "service": fake.address, "ref": "p1",
                           "dir": cache.to_string_lossy()}),
    );
    assert_eq!(refetched["cached"], false, "{refetched}");
    assert_ne!(refetched["root"], fetched["root"]);
    assert!(
        refetched["root"]
            .as_str()
            .is_some_and(|r| r.ends_with("-2"))
    );
    assert_eq!(refetched["part"]["fork"]["reused"], true);
    let state = control(&fake, "community", &json!({}));
    assert_eq!(state["forks"].as_array().map(Vec::len), Some(1), "{state}");
    assert_eq!(state["publications"][0]["remixes"], 1);

    // A publication that is not there.
    let missing = cmd(
        json!({"cmd": "publication_part", "service": fake.address, "ref": "p99",
                             "dir": cache.to_string_lossy()}),
    );
    assert_eq!(missing["error"]["class"], "not_found", "{missing}");
}
