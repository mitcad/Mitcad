// SPDX-License-Identifier: MIT
//! The account's activity (mitcad#2347) against the fake service: the
//! newest entries with the unread count and full addresses, a page and the
//! next one, only the unread, read marks by id and all; nothing sent
//! without a sign-in or as the app's own identity (refused as the service
//! refuses it, `no_account`), and a new entry told on the live events as
//! `notification.created`.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, sign_in};
use crate::fake::{FakeService, seeded_activity};

fn kinds(answer: &Value) -> Vec<String> {
    answer["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|entry| {
            format!(
                "{} {}",
                entry["kind"].as_str().unwrap_or_default(),
                entry["title"].as_str().unwrap_or_default()
            )
        })
        .collect()
}

fn activity_calls(fake: &FakeService) -> usize {
    fake.world()
        .log
        .iter()
        .filter(|line| line.contains("/api/v1/activity"))
        .count()
}

#[test]
fn the_newest_entries_with_the_unread_count() {
    let fake = FakeService::start(seeded_activity());
    sign_in(&fake);
    let page = ok(json!({"cmd": "activity", "service": fake.address, "limit": 5}));
    assert_eq!(
        kinds(&page),
        [
            "vote Cable clip",
            "vote Hex key holder",
            "comment Cable clip",
            "remix Cable clip",
            "reply Sketch snaps to the wrong point"
        ],
        "{page}"
    );
    assert_eq!(page["unread"], 3);
    assert_eq!(page["next_cursor"], "5");
    let newest = &page["items"][0];
    assert_eq!(newest["read"], false);
    assert_eq!(newest["actor"], "Ben Example");
    assert_eq!(newest["actor_handle"], "ben");
    assert_eq!(newest["subject_kind"], "publication");
    assert_eq!(newest["subject_ref"], "a1");
    assert_eq!(newest["link"], "/m/a1");
    assert_eq!(newest["url"], format!("{}/m/a1", fake.address));
    let reply = &page["items"][4];
    assert_eq!(reply["subject_kind"], "feedback_issue");
    assert_eq!(reply["subject_ref"], "12");
    assert_eq!(reply["actor_handle"], Value::Null);
    assert_eq!(reply["read"], true);
    // The next page: the follow, the oldest.
    let next = ok(
        json!({"cmd": "activity", "service": fake.address, "limit": 5,
                         "cursor": page["next_cursor"]}),
    );
    assert_eq!(kinds(&next), ["follow Ben Example"], "{next}");
    assert!(next["next_cursor"].is_null());
    // The service's default page holds all six; only the unread three.
    let all = ok(json!({"cmd": "activity", "service": fake.address}));
    assert_eq!(all["items"].as_array().map(Vec::len), Some(6));
    let unread = ok(json!({"cmd": "activity", "service": fake.address, "unread": true}));
    assert_eq!(
        kinds(&unread),
        ["vote Cable clip", "comment Cable clip", "remix Cable clip"]
    );
    assert!(fake.world().log.iter().any(|l| l == "GET /api/v1/activity"));
}

#[test]
fn entries_are_marked_read_by_id_and_all() {
    let fake = FakeService::start(seeded_activity());
    sign_in(&fake);
    let page = ok(json!({"cmd": "activity", "service": fake.address, "limit": 5}));
    let newest = page["items"][0]["id"].clone();
    let read = ok(json!({"cmd": "activity_read", "service": fake.address, "ids": [newest]}));
    assert_eq!(read["unread"], 2, "{read}");
    let again = ok(json!({"cmd": "activity", "service": fake.address, "limit": 5}));
    assert_eq!(again["items"][0]["read"], true);
    assert_eq!(again["unread"], 2);
    let all = ok(json!({"cmd": "activity_read", "service": fake.address, "all": true}));
    assert_eq!(all["unread"], 0);
    let world = control(&fake, "activity", &json!({}));
    assert_eq!(world["unread"], 0, "{world}");
    assert!(
        world["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .all(|e| e["account"] == "Ada Example" && e["read"] == true)
    );
}

#[test]
fn nothing_is_sent_without_an_account() {
    let fake = FakeService::start(seeded_activity());
    // No sign-in.
    let answer = cmd(json!({"cmd": "activity", "service": fake.address}));
    assert_eq!(answer["error"]["class"], "signed_out", "{answer}");
    let answer = cmd(json!({"cmd": "activity_read", "service": fake.address, "all": true}));
    assert_eq!(answer["error"]["class"], "signed_out", "{answer}");
    // The app's own identity: refused as the service refuses it.
    ok(json!({"cmd": "installation_register", "service": fake.address}));
    let answer = cmd(json!({"cmd": "activity", "service": fake.address}));
    assert_eq!(answer["error"]["class"], "forbidden", "{answer}");
    assert_eq!(answer["error"]["detail"]["code"], "no_account");
    let answer = cmd(json!({"cmd": "activity_read", "service": fake.address, "ids": ["x"]}));
    assert_eq!(answer["error"]["detail"]["code"], "no_account", "{answer}");
    assert_eq!(activity_calls(&fake), 0);
    // Nothing was marked.
    assert_eq!(control(&fake, "activity", &json!({}))["unread"], 3);
}

#[test]
fn a_new_entry_comes_as_a_live_event() {
    let fake = FakeService::start(seeded_activity());
    sign_in(&fake);
    // The stream follows something; the notice comes whatever it follows.
    let space = fake.world().accounts[0].personal_space.clone();
    ok(json!({"cmd": "watch", "service": fake.address, "resource_ids": [space]}));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ok(json!({"cmd": "events", "service": fake.address}))["connected"]
        .as_bool()
        .unwrap_or(false)
    {
        assert!(Instant::now() < deadline, "the event stream did not open");
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(300));
    let added = control(
        &fake,
        "activity-add",
        &json!({"for": "ada@example.invalid", "kind": "comment", "actor": "Cleo Example",
                "title": "Hex key holder", "detail": "Nice stand.", "link": "/m/a2",
                "subject_kind": "publication", "subject_ref": "a2"}),
    );
    assert!(added["id"].is_string(), "{added}");
    let ada = fake.world().accounts[0].id.clone();
    let mut told = false;
    while !told && Instant::now() < deadline {
        let polled = ok(json!({"cmd": "events", "service": fake.address}));
        told = polled["events"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|e| e["type"] == "notification.created" && e["resource_id"] == json!(ada));
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(told, "no notification.created");
    ok(json!({"cmd": "unwatch", "service": fake.address}));
    let page = ok(json!({"cmd": "activity", "service": fake.address, "limit": 1}));
    assert_eq!(kinds(&page), ["comment Hex key holder"]);
    assert_eq!(page["unread"], 4);
}
