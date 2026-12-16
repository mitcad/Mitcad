// SPDX-License-Identifier: MIT
//! The reporting limits, the vote limit and the question kind of MitCad
//! Cloud's feedback (mitcad#2725; the service's mitcad-cloud#84–#86)
//! against the fake service: the caller's report kinds with the closed
//! ones, a closed kind refused in the service's own words and never left
//! waiting, a question sent and answered, and the votes a board row
//! carries (whether the caller may vote, the votes still needed before
//! review) with the board's counts by kind.

use serde_json::{Value, json};

use super::feedback::control;
use super::{cmd, ok, scratch, sign_in};
use crate::fake::{FakeService, seeded};

fn report(kind: &str, title: &str) -> Value {
    json!({
        "kind": kind,
        "title": title,
        "text": "### Description\n\nHow do I mirror a component?",
        "text_visibility": "public",
        "diagnostics": "",
        "diagnostics_visibility": "public",
        "version": "0.70.0",
        "platform": "linux",
    })
}

#[test]
fn the_report_kinds_say_which_are_open() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    // No limits (production's now): every kind open.
    let open = ok(json!({"cmd": "feedback_report_kinds", "service": fake.address}));
    assert_eq!(open["kinds"].as_array().map(Vec::len), Some(4), "{open}");
    for kind in ["bug", "tweak", "feature", "question", "wish", "other"] {
        assert_eq!(open["open"][kind], true, "{kind}: {open}");
    }

    control(&fake, "feedback-limits", &json!({"closed": ["feature"]}));
    let closed = ok(json!({"cmd": "feedback_report_kinds", "service": fake.address}));
    assert_eq!(closed["open"]["feature"], false, "{closed}");
    // The form's Wish follows feature, Other follows bug.
    assert_eq!(closed["open"]["wish"], false);
    assert_eq!(closed["open"]["other"], true);
    assert_eq!(closed["open"]["bug"], true);
    assert_eq!(closed["open"]["question"], true);
}

#[test]
fn a_closed_kind_is_refused_in_the_service_s_words_and_never_waits() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let outbox = scratch("feedback-kind-closed").within("outbox");
    control(&fake, "feedback-limits", &json!({"closed": ["feature"]}));
    let answer = cmd(json!({"cmd": "feedback_send", "service": fake.address,
                            "outbox": outbox.to_string_lossy(),
                            "report": report("wish", "Thread sizes in the hole tool"),
                            "attachments": []}));
    let error = &answer["error"];
    assert_eq!(error["class"], "bad_request", "{answer}");
    assert_eq!(error["detail"]["code"], "report_kind_closed");
    assert_eq!(
        error["message"],
        "Could not send the report: a feature request needs more karma from your earlier \
         reports than you have now.",
        "the service's sentence, not \"MitCad Cloud refused the request\""
    );
    // Refused, not queued for a retry.
    assert_eq!(answer["waiting"], 0, "{answer}");
    let waiting = ok(json!({"cmd": "feedback_waiting", "outbox": outbox.to_string_lossy()}));
    assert_eq!(waiting["waiting"], 0, "{waiting}");
    let staff = control(&fake, "feedback", &json!({}));
    assert!(
        staff["reports"]
            .as_array()
            .is_some_and(|reports| reports.is_empty()),
        "nothing recorded: {staff}"
    );

    // A report that waited offline and is refused when it goes is
    // removed, not kept for another retry.
    control(&fake, "feedback-limits", &json!({}));
    fake.world().offline = true;
    let offline = cmd(json!({"cmd": "feedback_send", "service": fake.address,
                             "outbox": outbox.to_string_lossy(),
                             "report": report("question", "Mirror a component"),
                             "attachments": []}));
    assert_eq!(offline["error"]["class"], "network", "{offline}");
    assert_eq!(offline["waiting"], 1);
    fake.world().offline = false;
    control(&fake, "feedback-limits", &json!({"closed": ["question"]}));
    let retried = ok(json!({"cmd": "feedback_retry", "service": fake.address,
                            "outbox": outbox.to_string_lossy()}));
    assert_eq!(
        retried["refused"],
        json!(["Mirror a component"]),
        "{retried}"
    );
    assert_eq!(retried["waiting"], 0);

    // A crash report is never limited.
    control(&fake, "feedback-limits", &json!({"closed": ["bug"]}));
    let mut crash = report("bug", "Crash: SIGSEGV [mitcad-0123456789ab]");
    crash["duplicate_key"] = json!("0123456789ab");
    let sent = cmd(json!({"cmd": "feedback_send", "service": fake.address,
                          "outbox": outbox.to_string_lossy(), "report": crash,
                          "attachments": []}));
    assert!(sent["error"].is_null(), "{sent}");
}

#[test]
fn a_question_is_sent_and_answered() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let outbox = scratch("feedback-question").within("outbox");
    let sent = ok(json!({"cmd": "feedback_send", "service": fake.address,
                         "outbox": outbox.to_string_lossy(),
                         "report": report("question", "Question: Mirror a component"),
                         "attachments": []}));
    assert_eq!(sent["report"]["kind"], "question", "{sent}");
    control(
        &fake,
        "feedback-reply",
        &json!({"title": "Question: Mirror a component", "status": "answered",
                "text": "Use Mirror in the Assemble group."}),
    );
    let reports = ok(json!({"cmd": "feedback_reports", "service": fake.address}));
    assert_eq!(reports["items"][0]["status"], "answered", "{reports}");
    assert_eq!(reports["items"][0]["kind"], "question");
}

#[test]
fn board_rows_carry_the_vote_limits_and_the_counts_carry_questions() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let outbox = scratch("feedback-votes").within("outbox");
    for (kind, title) in [
        ("bug", "Fillet fails on a shelled body"),
        ("question", "Fillet radius on a shelled body"),
    ] {
        ok(json!({"cmd": "feedback_send", "service": fake.address,
                  "outbox": outbox.to_string_lossy(), "report": report(kind, title),
                  "attachments": []}));
    }
    // No limits: the caller may vote, no votes needed.
    let free = ok(json!({"cmd": "feedback_similar", "service": fake.address, "q": "shelled"}));
    let item = &free["items"][0];
    assert_eq!(item["can_vote"], true, "{free}");
    assert!(item.get("vote_blocked").is_none());
    assert!(item.get("votes_needed").is_none());

    control(
        &fake,
        "feedback-limits",
        &json!({"vote_blocked": true, "votes_for_card": 10}),
    );
    let held = ok(json!({"cmd": "feedback_similar", "service": fake.address, "q": "shelled"}));
    let items = held["items"].as_array().expect("items");
    assert_eq!(items.len(), 2, "{held}");
    for item in items {
        assert_eq!(item["can_vote"], false, "{item}");
        assert_eq!(item["vote_blocked"], "karma");
        assert_eq!(item["votes_for_card"], 10);
        assert_eq!(item["votes_needed"], 10);
    }
    // Me Too below the minimum karma: taken (its occurrence and the
    // subscription), no vote added.
    ok(json!({"cmd": "feedback_me_too", "service": fake.address,
              "issue_id": items[0]["id"]}));
    let after = ok(json!({"cmd": "feedback_similar", "service": fake.address, "q": "shelled"}));
    assert_eq!(after["items"][0]["votes"], 0, "{after}");

    // The board's counts by kind, the question its own.
    let page = crate::session::with_api(
        &crate::http::Service::parse(&fake.address).expect("service"),
        |api| api.similar_issues_page("shelled"),
    )
    .expect("page");
    assert_eq!(page.counts.get("question"), Some(&1), "{:?}", page.counts);
    assert_eq!(page.counts.get("bug"), Some(&1));
    assert_eq!(page.counts.get("all"), Some(&2));
}

#[test]
fn a_vote_below_the_minimum_karma_is_refused_in_words() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let outbox = scratch("feedback-vote-karma").within("outbox");
    let sent = ok(json!({"cmd": "feedback_send", "service": fake.address,
                         "outbox": outbox.to_string_lossy(),
                         "report": report("bug", "Sketch snaps lost"),
                         "attachments": []}));
    let issue = sent["report"]["issue_id"]
        .as_str()
        .expect("issue")
        .to_owned();
    control(&fake, "feedback-limits", &json!({"vote_blocked": true}));
    let refused = crate::session::with_api(
        &crate::http::Service::parse(&fake.address).expect("service"),
        |api| api.vote_issue(&issue),
    )
    .expect_err("refused");
    assert_eq!(refused.code(), Some("vote_karma"));
    assert_eq!(
        refused.message,
        "Could not vote: voting needs more karma from your earlier reports than you have now."
    );
}
