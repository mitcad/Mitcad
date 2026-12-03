// SPDX-License-Identifier: MIT
//! The fake service's activity feed (mitcad#2347, the service's
//! mitcad-cloud#49; `api/openapi.yaml`, `/activity`): the entries of an
//! account's own things, newest first in pages of an offset cursor (30 by
//! default, at most 100), with the feed's unread count and read marks. An
//! account's own sign-in reads it; the app's own identity gets `403
//! no_account` (`World::route`). A new entry is sent to every event stream
//! of its account as `notification.created`.
//!
//! The test script's controls: `/fake/activity` (the entries with their
//! read marks) and `/fake/activity-add` (a new entry for an account).

use std::collections::BTreeSet;

use mitcad_model::file::utc_text;
use serde_json::{Value, json};

use super::{World, now};
use crate::fake::http::{Request, Response};

/// The service's default page and its largest.
const DEFAULT_LIMIT: usize = 30;
const MAX_LIMIT: usize = 100;

/// One entry of an account's feed.
pub struct ActivityRow {
    pub id: String,
    /// Whose feed it is in.
    pub account: String,
    /// `vote`, `comment`, `remix`, `reply` or `follow`.
    pub kind: String,
    pub actor: String,
    pub actor_handle: Option<String>,
    pub title: String,
    pub detail: String,
    pub link: String,
    pub subject_kind: String,
    pub subject_ref: String,
    pub created: u64,
    pub read: bool,
}

/// What a new entry says (the rows of a scenario, `/fake/activity-add`).
pub struct NewEntry<'a> {
    pub kind: &'a str,
    pub actor: &'a str,
    pub actor_handle: Option<&'a str>,
    pub title: &'a str,
    pub detail: &'a str,
    pub link: &'a str,
    pub subject_kind: &'a str,
    pub subject_ref: &'a str,
    pub read: bool,
}

#[derive(Default)]
pub struct ActivityWorld {
    /// Oldest first.
    pub entries: Vec<ActivityRow>,
}

impl World {
    /// Adds an entry to `account`'s feed, newest, `age` seconds old; tells
    /// the account's event streams.
    pub fn add_activity(&mut self, account: &str, entry: &NewEntry<'_>, age: u64) -> String {
        let id = self.id();
        self.activity.entries.push(ActivityRow {
            id: id.clone(),
            account: account.to_owned(),
            kind: entry.kind.to_owned(),
            actor: entry.actor.to_owned(),
            actor_handle: entry.actor_handle.map(str::to_owned),
            title: entry.title.to_owned(),
            detail: entry.detail.to_owned(),
            link: entry.link.to_owned(),
            subject_kind: entry.subject_kind.to_owned(),
            subject_ref: entry.subject_ref.to_owned(),
            created: now().saturating_sub(age),
            read: entry.read,
        });
        self.notify_account(
            account,
            json!({"type": "notification.created", "resource_id": account, "at": utc_text(now())}),
        );
        id
    }

    fn entry_json(&self, row: &ActivityRow) -> Value {
        json!({"id": row.id, "kind": row.kind, "actor": row.actor, "actor_handle": row.actor_handle,
               "title": row.title, "detail": row.detail, "link": row.link,
               "url": format!("{}{}", self.public_url, row.link),
               "subject_kind": row.subject_kind, "subject_ref": row.subject_ref,
               "created_at": utc_text(row.created), "read": row.read})
    }

    fn unread_activity(&self, me: &str) -> usize {
        self.activity
            .entries
            .iter()
            .filter(|row| row.account == me && !row.read)
            .count()
    }

    /// `/api/v1/activity…`, for an account's own sign-in.
    pub(super) fn activity_api(&mut self, me: &str, request: &Request, parts: &[&str]) -> Response {
        match (request.method.as_str(), parts) {
            ("GET", ["activity"]) => {
                let unread_only = request.query.get("unread").map(String::as_str) == Some("true");
                let limit = request
                    .query
                    .get("limit")
                    .and_then(|l| l.parse::<usize>().ok())
                    .unwrap_or(DEFAULT_LIMIT)
                    .clamp(1, MAX_LIMIT);
                let start = request
                    .query
                    .get("cursor")
                    .and_then(|c| c.parse::<usize>().ok())
                    .unwrap_or(0);
                let mine: Vec<&ActivityRow> = self
                    .activity
                    .entries
                    .iter()
                    .rev()
                    .filter(|row| row.account == me && (!unread_only || !row.read))
                    .collect();
                let items: Vec<Value> = mine
                    .iter()
                    .skip(start)
                    .take(limit)
                    .map(|row| self.entry_json(row))
                    .collect();
                let next = (start + limit < mine.len()).then(|| (start + limit).to_string());
                Response::json(
                    200,
                    &json!({"items": items, "unread": self.unread_activity(me), "next_cursor": next}),
                )
            }
            ("POST", ["activity", "read"]) => {
                let body = request.json();
                let all = body["all"].as_bool().unwrap_or(false);
                let ids: BTreeSet<&str> = body["ids"]
                    .as_array()
                    .map(|ids| ids.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                if !all && body["ids"].as_array().is_none() {
                    return Response::error(400, "bad_request", "Name the entries, or all.", None);
                }
                for row in self
                    .activity
                    .entries
                    .iter_mut()
                    .filter(|row| row.account == me && (all || ids.contains(row.id.as_str())))
                {
                    row.read = true;
                }
                Response::json(200, &json!({"unread": self.unread_activity(me)}))
            }
            _ => Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            ),
        }
    }

    /// The test script's activity controls (`/fake/activity…`).
    pub(super) fn activity_control(&mut self, what: &str, body: &Value) -> Response {
        match what {
            // The entries, oldest first, with whose feed and the read marks.
            "activity" => {
                let entries: Vec<Value> = self
                    .activity
                    .entries
                    .iter()
                    .map(|row| {
                        json!({"account": self.name_of(&row.account), "kind": row.kind,
                               "title": row.title, "link": row.link, "read": row.read})
                    })
                    .collect();
                let unread = self.activity.entries.iter().filter(|r| !r.read).count();
                Response::json(200, &json!({"entries": entries, "unread": unread}))
            }
            // A new entry in the feed of the account with the e-mail
            // address `for`.
            "activity-add" => {
                let Some(account) = body["for"]
                    .as_str()
                    .and_then(|e| self.account_by_email(e))
                    .map(|a| a.id.clone())
                else {
                    return Response::error(400, "bad_request", "no such account", None);
                };
                let text = |name: &str| body[name].as_str().unwrap_or("").to_owned();
                let (kind, actor, title, detail, link, subject_kind, subject_ref) = (
                    text("kind"),
                    text("actor"),
                    text("title"),
                    text("detail"),
                    text("link"),
                    text("subject_kind"),
                    text("subject_ref"),
                );
                let id = self.add_activity(
                    &account,
                    &NewEntry {
                        kind: &kind,
                        actor: &actor,
                        actor_handle: body["actor_handle"].as_str(),
                        title: &title,
                        detail: &detail,
                        link: &link,
                        subject_kind: &subject_kind,
                        subject_ref: &subject_ref,
                        read: false,
                    },
                    0,
                );
                Response::json(200, &json!({"id": id}))
            }
            _ => Response::error(404, "not_found", "no such control", None),
        }
    }
}

/// The seeded world with Ada Example's activity (the Start page's MitCad
/// Cloud card, mitcad#2347): six entries on her own things, newest first:
///
/// 1. Ben Example's vote up on her publication "Cable clip" (unread);
/// 2. Cleo Example's vote up on "Hex key holder" (read);
/// 3. Ben's comment on "Cable clip" (unread);
/// 4. Cleo's remix of "Cable clip" into her project "Cable clip, wider"
///    (unread);
/// 5. MitCad team's reply on her report "Sketch snaps to the wrong point"
///    (issue 12, read);
/// 6. Ben following her (read).
///
/// Three unread; the card shows the newest five.
pub fn seeded_activity() -> World {
    let mut world = super::seeded();
    world.add_account("cleo@example.invalid", "Cleo Example");
    let ada = world.accounts[0].id.clone();
    let remix = world.id();
    let remix_link = format!("/p/{remix}");
    let entries = [
        NewEntry {
            kind: "follow",
            actor: "Ben Example",
            actor_handle: Some("ben"),
            title: "Ben Example",
            detail: "",
            link: "/u/ben",
            subject_kind: "profile",
            subject_ref: "ben",
            read: true,
        },
        NewEntry {
            kind: "reply",
            actor: "MitCad team",
            actor_handle: None,
            title: "Sketch snaps to the wrong point",
            detail: "Fixed in the next version. Thank you for the report.",
            link: "/feedback/12",
            subject_kind: "feedback_issue",
            subject_ref: "12",
            read: true,
        },
        NewEntry {
            kind: "remix",
            actor: "Cleo Example",
            actor_handle: Some("cleo"),
            title: "Cable clip",
            detail: "Cable clip, wider",
            link: &remix_link,
            subject_kind: "project",
            subject_ref: &remix,
            read: false,
        },
        NewEntry {
            kind: "comment",
            actor: "Ben Example",
            actor_handle: Some("ben"),
            title: "Cable clip",
            detail: "Printed it in PETG; it holds a 6 mm cable.",
            link: "/m/a1",
            subject_kind: "publication",
            subject_ref: "a1",
            read: false,
        },
        NewEntry {
            kind: "vote",
            actor: "Cleo Example",
            actor_handle: Some("cleo"),
            title: "Hex key holder",
            detail: "",
            link: "/m/a2",
            subject_kind: "publication",
            subject_ref: "a2",
            read: true,
        },
        NewEntry {
            kind: "vote",
            actor: "Ben Example",
            actor_handle: Some("ben"),
            title: "Cable clip",
            detail: "",
            link: "/m/a1",
            subject_kind: "publication",
            subject_ref: "a1",
            read: false,
        },
    ];
    let count = entries.len() as u64;
    for (age, entry) in entries.iter().enumerate() {
        // Oldest first: an hour apart, the newest an hour old.
        world.add_activity(&ada, entry, (count - age as u64) * 3600);
    }
    world.log.clear();
    world
}
