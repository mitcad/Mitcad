// SPDX-License-Identifier: MIT
//! The installed app as an identity (mitcad-cloud#36) against the fake
//! service: "Send without an account" registers a key behind the bot check
//! and files the report; the account's notices of the team's reply and the
//! status; the one-time web link (used once); the installation's scopes;
//! a new sign-in by the key when the token expires, also after the account
//! became ordinary or was merged into another; the service's refusals (a
//! missing bot check, a reused challenge, a signature for another service,
//! an unknown key).

use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, scratch};
use crate::fake::{FakeService, seeded, seeded_feedback};
use crate::identity::{InstallationKey, PURPOSE_SIGN_IN, signed_message};

/// `GET /auth/challenge` of the fake.
fn bot_challenge(fake: &FakeService) -> Value {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let text = reqwest::blocking::get(format!("{}/api/v1/auth/challenge", fake.address))
        .expect("challenge")
        .text()
        .expect("answer");
    serde_json::from_str(&text).expect("JSON")
}

/// A call of the fake's API without a sign-in: the status and the JSON.
fn post(fake: &FakeService, path: &str, body: &Value) -> (u16, Value) {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let answer = reqwest::blocking::Client::new()
        .post(format!("{}/api/v1/{path}", fake.address))
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .expect("request");
    let status = answer.status().as_u16();
    let text = answer.text().unwrap_or_default();
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

fn report(title: &str) -> Value {
    json!({"kind": "bug", "title": title, "text": "### Description\n\nThe sketch snaps to the wrong point.",
           "text_visibility": "public", "diagnostics": "MitCad 0.70", "diagnostics_visibility": "public",
           "version": "0.70.0", "platform": "linux"})
}

#[test]
fn send_without_an_account_registers_a_key_and_files_the_report() {
    let fake = FakeService::start(seeded_feedback());
    let registered = ok(json!({"cmd": "installation_register", "service": fake.address}));
    assert_eq!(
        registered["account"]["kind"], "installation",
        "{registered}"
    );
    assert_eq!(registered["account"]["display_name"], "MitCad app user");
    assert_eq!(registered["account"]["email"], "");
    assert_eq!(registered["account"]["limited"], true);
    // The key goes to the application's keychain; no refresh token.
    let key = registered["installation_key"].as_str().expect("key");
    assert!(InstallationKey::from_text(key).is_ok());
    assert!(registered["session"].is_null(), "{registered}");
    let session = ok(json!({"cmd": "session", "service": fake.address}));
    assert_eq!(session["signed_in"], true);
    assert_eq!(session["installation"], true, "{session}");

    // The report goes to Triage as any other.
    let outbox = scratch("identity-outbox");
    let sent = ok(json!({"cmd": "feedback_send", "service": fake.address,
                         "outbox": outbox.to_string_lossy(),
                         "report": report("Bug: Sketch snaps to the wrong point"), "attachments": []}));
    assert_eq!(sent["report"]["number"], 2, "{sent}");
    let world = control(&fake, "identity", &json!({}));
    assert_eq!(
        world["installations"].as_array().map(Vec::len),
        Some(1),
        "{world}"
    );
    assert_eq!(world["installations"][0]["public_key_bytes"], 32);
    assert_eq!(world["installations"][0]["reports"], 1);
    assert_eq!(world["installations"][0]["kind"], "installation");

    // My Reports: the team's reply; the notices of the reply and the status.
    let reports = ok(json!({"cmd": "feedback_reports", "service": fake.address}));
    assert_eq!(reports["items"][0]["status"], "needs_info", "{reports}");
    assert_eq!(reports["items"][0]["replies_count"], 1);
    let notices = ok(json!({"cmd": "notices", "service": fake.address}));
    assert_eq!(notices["unread"], 2, "{notices}");
    let kinds: Vec<&str> = notices["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|n| n["kind"].as_str())
        .collect();
    assert!(
        kinds.contains(&"feedback.reply") && kinds.contains(&"feedback.status"),
        "{notices}"
    );
    assert_eq!(
        notices["items"][0]["url"],
        format!("{}/feedback/2", fake.address)
    );
    assert_eq!(
        notices["items"][0]["title"],
        "Bug: Sketch snaps to the wrong point"
    );
    let id = notices["items"][0]["id"].clone();
    assert_eq!(
        ok(json!({"cmd": "notices_read", "service": fake.address, "ids": [id]}))["unread"],
        1
    );
    assert_eq!(
        ok(json!({"cmd": "notices_read", "service": fake.address, "all": true}))["unread"],
        0
    );
    assert_eq!(
        ok(json!({"cmd": "notices", "service": fake.address}))["items"],
        json!([])
    );
    // A later reply is a new notice.
    control(
        &fake,
        "feedback-reply",
        &json!({"title": "Bug: Sketch snaps to the wrong point", "text": "Fixed in the next version.",
                "status": "fixed", "fixed_in": "0.71"}),
    );
    assert_eq!(
        ok(json!({"cmd": "notices", "service": fake.address}))["unread"],
        2
    );

    // Open in MitCad Cloud: the one-time link, on the service, the code in
    // the fragment; it works once.
    let link = ok(json!({"cmd": "web_link", "service": fake.address, "next": "/feedback/2"}));
    let url = link["url"].as_str().expect("url");
    let prefix = format!("{}/auth/app-link?next=%2Ffeedback%2F2#code=", fake.address);
    assert!(url.starts_with(&prefix), "{url}");
    let code = &url[prefix.len()..];
    assert!(code.starts_with("mcw_"), "{url}");
    assert_eq!(post(&fake, "auth/web-link", &json!({"code": code})).0, 200);
    let again = post(&fake, "auth/web-link", &json!({"code": code}));
    assert_eq!(
        (again.0, again.1["code"].clone()),
        (401, json!("link_expired"))
    );
    // A next that is not a path on the site is left out.
    let elsewhere =
        ok(json!({"cmd": "web_link", "service": fake.address, "next": "https://example.invalid/"}));
    assert!(
        elsewhere["url"]
            .as_str()
            .is_some_and(|u| u.starts_with(&format!("{}/auth/app-link#code=", fake.address))),
        "{elsewhere}"
    );

    // The installation's scopes: feedback, comments, the account; not
    // projects.
    let browse = cmd(json!({"cmd": "browse", "service": fake.address}));
    assert_eq!(browse["error"]["class"], "forbidden", "{browse}");
    assert_eq!(browse["error"]["detail"]["code"], "insufficient_scope");
}

#[test]
fn the_key_signs_in_again_also_after_the_account_became_ordinary_or_merged() {
    let fake = FakeService::start(seeded_feedback());
    let registered = ok(
        json!({"cmd": "installation_register", "service": fake.address,
                               "display_name": "Workshop laptop"}),
    );
    assert_eq!(registered["account"]["display_name"], "Workshop laptop");
    let key = registered["installation_key"]
        .as_str()
        .expect("key")
        .to_owned();
    let id = registered["account"]["id"].clone();
    let outbox = scratch("identity-again");
    ok(json!({"cmd": "feedback_send", "service": fake.address,
              "outbox": outbox.to_string_lossy(), "report": report("Bug: Kept"), "attachments": []}));

    // The token expires: the key signs a new challenge, no sign-in asked.
    fake.world().expire_access_tokens();
    let reports = ok(json!({"cmd": "feedback_reports", "service": fake.address}));
    assert_eq!(
        reports["items"].as_array().map(Vec::len),
        Some(1),
        "{reports}"
    );

    // An e-mail address added on the web: ordinary, the same id and key.
    control(
        &fake,
        "identity-ordinary",
        &json!({"email": "workshop@example.invalid"}),
    );
    let resumed = ok(
        json!({"cmd": "installation_resume", "service": fake.address,
                            "installation_key": key}),
    );
    assert_eq!(resumed["account"]["kind"], "ordinary", "{resumed}");
    assert_eq!(resumed["account"]["id"], id);
    assert_eq!(resumed["account"]["email"], "workshop@example.invalid");
    assert_eq!(
        ok(json!({"cmd": "feedback_reports", "service": fake.address}))["items"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );

    // Merged into Ada's account: the old tokens end, the key signs in to
    // Ada's account, with the report.
    control(
        &fake,
        "identity-merge",
        &json!({"into": "ada@example.invalid"}),
    );
    let reports = ok(json!({"cmd": "feedback_reports", "service": fake.address}));
    assert_eq!(reports["items"][0]["title"], "Bug: Kept", "{reports}");
    let session = ok(json!({"cmd": "session", "service": fake.address}));
    assert_eq!(
        session["account"]["display_name"], "Ada Example",
        "{session}"
    );
    assert_eq!(session["account"]["kind"], "ordinary");
    assert_ne!(session["account"]["id"], id);
    assert_eq!(session["installation"], true);
}

#[test]
fn the_service_refuses_what_it_must() {
    let fake = FakeService::start(seeded());
    // The bot check is on, with the fake's trivial difficulty.
    let check = bot_challenge(&fake);
    assert_eq!(check["enabled"], true, "{check}");
    assert_eq!(check["maxnumber"], 20);

    let key = InstallationKey::generate().expect("key");
    let challenge = |fake: &FakeService| -> String {
        let (status, answer) = post(fake, "auth/key-challenge", &Value::Null);
        assert_eq!(status, 201, "{answer}");
        answer["challenge"].as_str().expect("challenge").to_owned()
    };
    // No bot check: refused.
    let first = challenge(&fake);
    let proof = json!({"public_key": key.public_key(), "challenge": first,
                       "signature": key.sign(&signed_message("register", &fake.address, &first))});
    let (status, answer) = post(&fake, "auth/installations", &proof);
    assert_eq!(
        (status, answer["code"].clone()),
        (400, json!("bot_check_failed"))
    );

    // An unknown key: the sign-in ended, with the service's code.
    let unknown = cmd(
        json!({"cmd": "installation_resume", "service": fake.address,
                             "installation_key": key.to_text()}),
    );
    assert_eq!(unknown["error"]["class"], "sign_in_ended", "{unknown}");
    assert_eq!(unknown["error"]["detail"]["code"], "unknown_key");

    // Registered (with the check solved), then: a challenge works once, and
    // a signature for another service or purpose does not.
    let registered = ok(json!({"cmd": "installation_register", "service": fake.address}));
    let kept = InstallationKey::from_text(registered["installation_key"].as_str().expect("key"))
        .expect("kept key");
    let once = challenge(&fake);
    let signin = json!({"public_key": kept.public_key(), "challenge": once,
                        "signature": kept.sign(&signed_message(PURPOSE_SIGN_IN, &fake.address, &once))});
    assert_eq!(post(&fake, "auth/key-token", &signin).0, 200);
    let (status, answer) = post(&fake, "auth/key-token", &signin);
    assert_eq!(
        (status, answer["code"].clone()),
        (401, json!("challenge_expired"))
    );
    let other = challenge(&fake);
    let staging = json!({"public_key": kept.public_key(), "challenge": other,
                         "signature": kept.sign(&signed_message(PURPOSE_SIGN_IN,
                                                                "https://cloud-staging.mitcad.org", &other))});
    let (status, answer) = post(&fake, "auth/key-token", &staging);
    assert_eq!(
        (status, answer["code"].clone()),
        (401, json!("bad_signature"))
    );

    // The check turned off: registered without solving anything.
    control(&fake, "identity-bot-check", &json!({"enabled": false}));
    let check = bot_challenge(&fake);
    assert_eq!(check, json!({"enabled": false}));
    let world = control(&fake, "identity", &json!({}));
    assert_eq!(world["installations"].as_array().map(Vec::len), Some(1));
}
