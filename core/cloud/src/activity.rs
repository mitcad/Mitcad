// SPDX-License-Identifier: MIT
//! The account's activity on its own things (mitcad#2347, the service's
//! mitcad-cloud#49; `api/openapi.yaml`, `/activity`): a vote up on its
//! publication, a comment on its publication, library or reported issue, a
//! public remix (fork) of its publication, MitCad's reply on its report and
//! a new follower, newest first, with the feed's unread count. The Start
//! page's MitCad Cloud card shows the newest few.
//!
//! An entry is one of the account's in-app notices (the same id): reading
//! it here reads it under the site's bell too, and a new one arrives on
//! the live events as `notification.created` ([`crate::events`]).
//!
//! Only an account's own sign-in reads it: the app's own identity
//! (mitcad-cloud#36) is refused here before anything is sent, with the
//! service's own answer for it (`403 no_account`), and nothing is sent
//! without a sign-in.
//!
//! The JSON commands (`core/model-api/src/reference/documents.md`, "MitCad Cloud: the
//! activity"): `activity` and `activity_read`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::Service;
use crate::session;

/// A page's entries when the command names none (the service's default).
pub const DEFAULT_LIMIT: u32 = 30;
/// A page's most entries (the service's maximum).
pub const MAX_LIMIT: u32 = 100;
/// The most ids one `activity_read` marks (the service's limit).
pub const MAX_READ_IDS: usize = 500;

/// One entry of the feed (`ActivityEntry`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityEntry {
    /// The notice's id.
    pub id: String,
    /// `vote`, `comment`, `remix`, `reply` or `follow`.
    pub kind: String,
    /// Who, by the name people see; "MitCad team" for a reply.
    #[serde(default)]
    pub actor: String,
    /// The person's public profile handle while it shows.
    #[serde(default)]
    pub actor_handle: Option<String>,
    /// What it is about: the publication's, library's or issue's title; for
    /// a follow the follower's name.
    #[serde(default)]
    pub title: String,
    /// The comment's or reply's start, the remix's name; empty for a vote
    /// and a follow.
    #[serde(default)]
    pub detail: String,
    /// The page on the site, a path (`/m/abc123`, `/p/<id>`, `/feedback/12`).
    #[serde(default)]
    pub link: String,
    /// The same page as a full address.
    #[serde(default)]
    pub url: String,
    /// What the link opens: `publication`, `project`, `feedback_issue`,
    /// `library` or `profile`.
    #[serde(default)]
    pub subject_kind: String,
    /// The publication's short id, the project's id, the issue's number,
    /// the library's key, the handle.
    #[serde(default)]
    pub subject_ref: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub read: bool,
}

/// One page of the feed (`ActivityPage`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ActivityPage {
    #[serde(default)]
    pub items: Vec<ActivityEntry>,
    /// The feed's unread entries, on every page.
    #[serde(default)]
    pub unread: u64,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// What `activity` asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActivityQuery {
    /// Only the unread entries.
    pub unread: bool,
    /// 0: the service's default.
    pub limit: u32,
    pub cursor: String,
}

impl ActivityQuery {
    /// The request's path and query.
    pub fn path(&self) -> String {
        let mut query = Vec::new();
        if self.unread {
            query.push("unread=true".to_owned());
        }
        if self.limit > 0 {
            query.push(format!("limit={}", self.limit.min(MAX_LIMIT)));
        }
        if !self.cursor.is_empty() {
            query.push(format!("cursor={}", crate::http::encode(&self.cursor)));
        }
        if query.is_empty() {
            "activity".to_owned()
        } else {
            format!("activity?{}", query.join("&"))
        }
    }
}

/// What `activity_read` marks: named entries, or all of the feed's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadMarks {
    Ids(Vec<String>),
    All,
}

impl ReadMarks {
    pub fn body(&self) -> Value {
        match self {
            Self::All => json!({"all": true}),
            Self::Ids(ids) => json!({"ids": ids.iter().take(MAX_READ_IDS).collect::<Vec<_>>()}),
        }
    }
}

/// The refusal of the app's own identity, as the service words it.
fn no_account() -> CloudError {
    CloudError::new(
        ErrorClass::Forbidden,
        "the activity is an account's: sign in with a MitCad Cloud account",
    )
    .with_detail(json!({"code": "no_account"}))
}

/// Refused before anything is sent unless signed in with an account.
fn check_account(service: &Service) -> Result<()> {
    if !session::info(service).signed_in {
        return Err(CloudError::new(
            ErrorClass::SignedOut,
            "not signed in to MitCad Cloud",
        ));
    }
    if session::is_key_session(service) {
        return Err(no_account());
    }
    Ok(())
}

/// One page of the account's activity, newest first. An entry without a
/// full address gets one from its path on the service.
pub fn activity(service: &Service, query: &ActivityQuery) -> Result<ActivityPage> {
    check_account(service)?;
    let path = query.path();
    let mut page = session::with_api(service, |api| api.activity(&path))?;
    for entry in &mut page.items {
        if entry.url.is_empty() && entry.link.starts_with('/') && !entry.link.starts_with("//") {
            entry.url = format!("{}{}", service.address, entry.link);
        }
    }
    Ok(page)
}

/// Marks entries read; the feed's unread count after it.
pub fn mark_read(service: &Service, marks: &ReadMarks) -> Result<u64> {
    check_account(service)?;
    let body = marks.body();
    let answer = session::with_api(service, |api| api.read_activity(&body))?;
    Ok(answer.get("unread").and_then(Value::as_u64).unwrap_or(0))
}

/// The JSON commands of the activity (reference/documents.md "MitCad Cloud: the
/// activity").
pub(crate) fn command(name: &str, command: &Value) -> Result<Value> {
    let service = Service::parse(
        command
            .get("service")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| CloudError::invalid("the command needs \"service\""))?,
    )?;
    match name {
        "activity" => {
            let query = ActivityQuery {
                unread: command
                    .get("unread")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                limit: command
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map_or(0, |limit| u32::try_from(limit).unwrap_or(MAX_LIMIT)),
                cursor: command
                    .get("cursor")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            };
            Ok(json!(activity(&service, &query)?))
        }
        "activity_read" => {
            let all = command.get("all").and_then(Value::as_bool).unwrap_or(false);
            let marks = if all {
                ReadMarks::All
            } else {
                ReadMarks::Ids(
                    command
                        .get("ids")
                        .and_then(Value::as_array)
                        .map(|ids| {
                            ids.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default(),
                )
            };
            Ok(json!({"unread": mark_read(&service, &marks)?}))
        }
        _ => Err(CloudError::invalid(format!(
            "not a MitCad Cloud command: {name}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_is_the_services() {
        assert_eq!(ActivityQuery::default().path(), "activity");
        let query = ActivityQuery {
            unread: true,
            limit: 500,
            cursor: "a b".to_owned(),
        };
        assert_eq!(query.path(), "activity?unread=true&limit=100&cursor=a%20b");
        assert_eq!(
            ActivityQuery {
                limit: 5,
                ..ActivityQuery::default()
            }
            .path(),
            "activity?limit=5"
        );
    }

    #[test]
    fn read_marks_are_ids_or_all() {
        assert_eq!(ReadMarks::All.body(), json!({"all": true}));
        assert_eq!(
            ReadMarks::Ids(vec!["a".to_owned(), "b".to_owned()]).body(),
            json!({"ids": ["a", "b"]})
        );
        let many = ReadMarks::Ids((0..600).map(|n| n.to_string()).collect());
        assert_eq!(
            many.body()["ids"].as_array().map(Vec::len),
            Some(MAX_READ_IDS)
        );
    }

    #[test]
    fn an_entry_reads_with_missing_fields() {
        let entry: ActivityEntry = serde_json::from_value(
            json!({"id": "n1", "kind": "vote", "actor": "Ben Example", "actor_handle": null,
                   "title": "Cable clip", "detail": "", "link": "/m/p2",
                   "subject_kind": "publication", "subject_ref": "p2",
                   "created_at": "2026-11-23T10:00:00Z", "read": false}),
        )
        .expect("entry");
        assert_eq!(entry.kind, "vote");
        assert!(entry.url.is_empty());
        assert!(entry.actor_handle.is_none());
    }
}
