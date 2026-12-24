// SPDX-License-Identifier: MIT
//! Votes on and reports of a Community component (mitcad#1962) against the
//! fake service: a vote up, changed, taken back, counted once per account
//! and seen by another one; refused without an account before anything is
//! sent, on one's own library and by an account that may not vote yet, in
//! the service's words; a report with the wrong dimension, with an account
//! and without one, counted on the component's page.

use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, sign_in};
use crate::fake::{FakeService, seeded_libraries};

fn asked(fake: &FakeService, name: &str, more: &Value) -> Value {
    let mut command = json!({"cmd": name, "service": fake.address,
                             "library": "example-bolts", "component": "hex-bolt"});
    for (key, value) in more.as_object().expect("an object") {
        command[key] = value.clone();
    }
    command
}

fn vote(fake: &FakeService, value: i64) -> Value {
    asked(fake, "library_component_vote", &json!({"value": value}))
}

fn page(fake: &FakeService) -> Value {
    ok(asked(fake, "library_component", &json!({})))
}

/// Signs in as `email` (out first).
fn sign_in_as(fake: &FakeService, email: &str) {
    ok(json!({"cmd": "sign_out", "service": fake.address}));
    let mut world = fake.world();
    let account = world.account_by_email(email).expect("account").id.clone();
    world.sign_in_as = account;
    drop(world);
    sign_in(fake);
}

#[test]
fn a_component_is_voted_up_and_down_once_per_account() {
    let fake = FakeService::start(seeded_libraries());
    let before = page(&fake);
    assert_eq!(before["name"], "Hex bolt", "{before}");
    assert_eq!(
        [&before["ups"], &before["downs"], &before["my_vote"]],
        [&json!(0), &json!(0), &json!(0)]
    );
    // Without an account: refused before anything is sent.
    let signed_out = cmd(vote(&fake, 1));
    assert_eq!(signed_out["error"]["class"], "signed_out", "{signed_out}");
    assert!(
        !fake.world().log.iter().any(|l| l.starts_with("PUT ")),
        "nothing sent"
    );

    sign_in(&fake);
    let up = ok(vote(&fake, 1));
    assert_eq!([&up["ups"], &up["my_vote"]], [&json!(1), &json!(1)], "{up}");
    let again = ok(vote(&fake, 1));
    assert_eq!(again["ups"], 1, "one vote per account: {again}");
    let down = ok(vote(&fake, -1));
    assert_eq!(
        [&down["ups"], &down["downs"], &down["my_vote"]],
        [&json!(0), &json!(1), &json!(-1)],
        "{down}"
    );
    // The catalogue's card says the same, the account's vote with it.
    let card = ok(json!({"cmd": "library_components", "service": fake.address, "q": "hex"}));
    assert_eq!(card["items"][0]["downs"], 1, "{card}");
    assert_eq!(card["items"][0]["my_vote"], -1);
    let back = ok(vote(&fake, 0));
    assert_eq!(
        [&back["ups"], &back["downs"], &back["my_vote"]],
        [&json!(0), &json!(0), &json!(0)],
        "{back}"
    );
    let wrong = cmd(vote(&fake, 2));
    assert_eq!(wrong["error"]["class"], "invalid", "{wrong}");

    // Voted up again; signed out, the count stays and the vote is nobody's.
    ok(vote(&fake, 1));
    ok(json!({"cmd": "sign_out", "service": fake.address}));
    let seen = page(&fake);
    assert_eq!([&seen["ups"], &seen["my_vote"]], [&json!(1), &json!(0)]);
}

#[test]
fn a_vote_the_service_refuses_says_why() {
    let fake = FakeService::start(seeded_libraries());
    // The library's publisher.
    sign_in_as(&fake, "ben@example.invalid");
    let own = cmd(vote(&fake, 1));
    assert_eq!(own["error"]["class"], "forbidden", "{own}");
    assert_eq!(own["error"]["detail"]["code"], "own_library");
    assert_eq!(
        own["error"]["message"],
        "You cannot vote on your own library; others' votes rank it."
    );
    // An account that may not vote yet.
    sign_in_as(&fake, "ada@example.invalid");
    for (code, words) in [
        ("email_unverified", "Verify your e-mail address to vote"),
        ("account_too_new", "New accounts can vote"),
    ] {
        control(&fake, "library-votes", &json!({"refuse": code}));
        let refused = cmd(vote(&fake, 1));
        assert_eq!(refused["error"]["detail"]["code"], code, "{refused}");
        assert!(
            refused["error"]["message"]
                .as_str()
                .is_some_and(|m| m.starts_with(words)),
            "{refused}"
        );
    }
    assert_eq!(page(&fake)["ups"], 0, "no refused vote is counted");
}

#[test]
fn a_component_is_reported_with_and_without_an_account() {
    let fake = FakeService::start(seeded_libraries());
    let dimension = json!({"reason": "wrong_dimensions", "good_faith": true, "row": "M5x16",
                           "dimension": "k", "standard_value": "3.5 mm", "model_value": "3 mm",
                           "details": "Measured on the model."});
    // Not confirmed: refused before anything is sent.
    let mut unconfirmed = dimension.clone();
    unconfirmed["good_faith"] = json!(false);
    let refused = cmd(asked(&fake, "library_component_report", &unconfirmed));
    assert_eq!(refused["error"]["class"], "invalid", "{refused}");
    assert!(!fake.world().log.iter().any(|l| l.ends_with("/reports")));

    // Without an account, an e-mail address given for the decision.
    let mut visitor = dimension.clone();
    visitor["email"] = json!("visitor@example.invalid");
    let sent = ok(asked(&fake, "library_component_report", &visitor));
    assert_eq!(sent["with_account"], false, "{sent}");
    sign_in(&fake);
    let sent = ok(asked(&fake, "library_component_report", &dimension));
    assert_eq!(sent["with_account"], true, "{sent}");

    let world = control(&fake, "libraries", &json!({}));
    let reports = world["reports"].as_array().expect("reports");
    assert_eq!(reports.len(), 2, "{world}");
    assert_eq!(reports[0]["reporter"], Value::Null);
    assert_eq!(reports[0]["email"], "visitor@example.invalid");
    assert_eq!(reports[1]["reporter"], "Ada Example");
    assert_eq!(reports[1]["kind"], "component");
    assert_eq!(reports[1]["ref"], "example-bolts/hex-bolt");
    assert_eq!(
        reports[1]["part"],
        json!({"row": "M5x16", "dimension": "k", "standard_value": "3.5 mm",
               "model_value": "3 mm"})
    );
    assert_eq!(page(&fake)["open_reports"], 2);

    // A component the service does not have.
    let mut gone = asked(&fake, "library_component_report", &dimension);
    gone["component"] = json!("nut");
    let gone = cmd(gone);
    assert_eq!(gone["error"]["class"], "not_found", "{gone}");
}
