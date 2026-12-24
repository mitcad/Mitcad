// SPDX-License-Identifier: MIT
//! A trial version's channel (mitcad#5973) against the fake service: the
//! newest build with its manifest, each refusal as a state, the consent to
//! untested builds, and a file's address, which must be the service's own.

use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, sign_in};
use crate::fake::{FakeService, seeded_trials};

const RUNNING: &str = "0.95.0-simulation.20261221.1";
const NEWER: &str = "0.95.0-simulation.20261222.1";

fn build(fake: &FakeService, version: &str, kind: &str) -> String {
    let made = control(
        fake,
        "trials-build",
        &json!({"version": version, "kind": kind, "platform": "linux-x64", "notes": "New loads.",
                "manifest": format!("signed {version}"), "content": "the file"}),
    );
    made["id"].as_str().expect("a build's id").to_owned()
}

fn manifest(fake: &FakeService) -> Value {
    ok(
        json!({"cmd": "trial_manifest", "service": fake.address, "channel": "simulation",
              "platform": "linux-x64", "running": RUNNING}),
    )
}

fn link(fake: &FakeService, build: &str) -> Value {
    ok(
        json!({"cmd": "trial_link", "service": fake.address, "channel": "simulation",
              "build": build, "platform": "linux-x64"}),
    )
}

fn channel_calls(fake: &FakeService) -> usize {
    fake.world()
        .log
        .iter()
        .filter(|line| line.contains("/app/channels/"))
        .count()
}

#[test]
fn the_newest_build_and_its_file() {
    let fake = FakeService::start(seeded_trials());
    sign_in(&fake);
    let none = manifest(&fake);
    assert_eq!(none["state"], "ok");
    assert!(none["answer"]["build"].is_null());
    assert_eq!(none["answer"]["running"]["state"], "unknown");

    build(&fake, RUNNING, "prerelease");
    let id = build(&fake, NEWER, "prerelease");
    let newest = manifest(&fake);
    assert_eq!(newest["answer"]["build"]["id"], id.as_str());
    assert_eq!(newest["answer"]["build"]["notes"], "New loads.");
    assert_eq!(newest["answer"]["manifest"], format!("signed {NEWER}"));
    assert_eq!(newest["answer"]["running"]["state"], "published");

    let link = link(&fake, &id);
    assert_eq!(link["state"], "ok");
    let url = link["url"].as_str().expect("url");
    assert!(
        url.starts_with(&format!("{}/downloads/", fake.address)),
        "{url}"
    );
    let data = reqwest::blocking::get(url).unwrap().bytes().unwrap();
    assert_eq!(&data[..], b"the file");
    assert_eq!(link["size"], 8);
}

#[test]
fn each_refusal_is_a_state() {
    let fake = FakeService::start(seeded_trials());
    // Nothing is sent without an account's sign-in.
    assert_eq!(manifest(&fake)["state"], "signed_out");
    assert_eq!(channel_calls(&fake), 0);
    sign_in(&fake);
    let id = build(&fake, RUNNING, "prerelease");

    control(&fake, "trials-terms", &json!({"accepted": false}));
    let terms = manifest(&fake);
    assert_eq!(terms["state"], "terms");
    assert_eq!(terms["page"], format!("{}/account/trials", fake.address));
    control(&fake, "trials-terms", &json!({"accepted": true}));

    control(
        &fake,
        "trials-withdraw",
        &json!({"version": RUNNING, "reason": "It loses loads."}),
    );
    let withdrawn = manifest(&fake);
    assert_eq!(withdrawn["answer"]["running"]["state"], "withdrawn");
    assert_eq!(withdrawn["answer"]["running"]["reason"], "It loses loads.");
    let refused = link(&fake, &id);
    assert_eq!(refused["state"], "withdrawn");
    assert_eq!(refused["reason"], "It loses loads.");
    assert_eq!(link(&fake, "no-such-build")["state"], "gone");

    control(&fake, "trials-close", &json!({"closed": true}));
    assert_eq!(manifest(&fake)["state"], "closed");
    control(&fake, "trials-close", &json!({"closed": false}));

    control(
        &fake,
        "trials-member",
        &json!({"as": "ada@example.invalid", "member": false}),
    );
    assert_eq!(manifest(&fake)["state"], "not_member");
}

#[test]
fn the_apps_own_identity_is_no_member() {
    let fake = FakeService::start(seeded_trials());
    ok(json!({"cmd": "installation_register", "service": fake.address}));
    assert_eq!(manifest(&fake)["state"], "installation");
    assert_eq!(channel_calls(&fake), 0);
}

#[test]
fn an_untested_build_needs_the_consent_once() {
    let fake = FakeService::start(seeded_trials());
    sign_in(&fake);
    let id = build(&fake, NEWER, "untested");
    assert!(manifest(&fake)["answer"]["build"].is_null());
    assert_eq!(link(&fake, &id)["state"], "untested_consent");
    let consent =
        ok(json!({"cmd": "trial_consent", "service": fake.address, "channel": "simulation"}));
    assert_eq!(consent["state"], "ok");
    assert_eq!(manifest(&fake)["answer"]["build"]["kind"], "untested");
    assert_eq!(link(&fake, &id)["state"], "ok");
}

#[test]
fn a_channel_name_is_checked_before_anything_is_sent() {
    let fake = FakeService::start(seeded_trials());
    sign_in(&fake);
    for channel in ["../account", "Simulation", "a/b"] {
        let answer = cmd(
            json!({"cmd": "trial_manifest", "service": fake.address, "channel": channel,
                  "platform": "linux-x64", "running": RUNNING}),
        );
        assert_eq!(answer["error"]["class"], "invalid", "{answer}");
    }
    assert_eq!(channel_calls(&fake), 0);
}
