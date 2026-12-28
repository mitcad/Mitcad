// SPDX-License-Identifier: MIT
//! The fake service's feedback and bug reports (mitcad#1961), as the
//! service's OpenAPI document describes them: the policy, reports with
//! attachments uploaded resumably through `/uploads/{id}`, submitting,
//! the user's own reports with their issue's status and replies, similar
//! issues and Me Too. Reports with the same duplicate key join one issue.
//! A design attachment is always private (public is refused). The report
//! kinds and the vote limits of mitcad-cloud#84–#86: the caller's kinds
//! (`/feedback/report-kinds`), a closed kind refused at create and submit
//! (`report_kind_closed`), the question kind, the board's rows with
//! `can_vote`, `vote_blocked`, `votes_for_card` and `votes_needed`, its
//! counts by kind, and a vote refused (`vote_karma`). Files added to a sent
//! report (mitcad-cloud#194, `/feedback/issues/{id}/files`): recorded,
//! uploaded and submitted as a report, private always, then the reporter's
//! own report's files, the text a reply.
//!
//! The test script's controls (`/fake/feedback…`): the organisation whose
//! members' reports are private (and whether it forces it), the size
//! limit (for the next `limited_reports` reports only, when it says so), the closed kinds and the vote limits (`feedback-limits`), a
//! service without added files (`issue_files` false of `feedback-policy`),
//! a report whose comments are closed (`feedback-close`), an attachment's
//! bytes (`feedback-file`), a chunk that breaks off, a reply of MitCad's team with a status,
//! the staff's view of everything and what a visitor sees. Replies and
//! status changes are noticed to the issue's reporters (`identity.rs`).

use std::collections::BTreeMap;

use mitcad_model::file::utc_text;
use serde_json::{Value, json};

use super::{World, now};
use crate::fake::http::{Request, Response};
use crate::workcopy::sha256_hex;

/// The service's default `feedback.max_report_bytes`, 512 MiB
/// (mitcad-cloud#194).
const MAX_REPORT_BYTES: u64 = 512 << 20;

pub struct AttachmentRow {
    pub id: String,
    pub name: String,
    pub section: String,
    pub size: u64,
    pub sha256: String,
    pub visibility: String,
    pub upload: String,
    pub data: Vec<u8>,
    pub stored: bool,
}

pub struct ReportRow {
    pub id: String,
    pub issue: String,
    pub reporter: String,
    pub organisation: Option<String>,
    pub text: String,
    pub text_visibility: String,
    pub diagnostics: String,
    pub diagnostics_visibility: String,
    pub version: String,
    pub platform: String,
    pub contact: Option<String>,
    pub submitted: bool,
    /// How many times the reporter's program submitted it.
    pub submits: u32,
    pub created: u64,
    pub attachments: Vec<AttachmentRow>,
    /// Files added to the reporter's sent report, not a report of its own
    /// (gone once submitted: the files are then the report's).
    pub addition: bool,
}

pub struct ReplyRow {
    pub author: String,
    pub staff: bool,
    pub text: String,
    pub created: u64,
}

pub struct IssueRow {
    pub id: String,
    pub number: u64,
    pub kind: String,
    pub title: String,
    pub status: String,
    pub fixed_in: Option<String>,
    pub key: Option<String>,
    /// The first report's visibility (the issue's).
    pub visibility: String,
    pub organisation: Option<String>,
    pub votes: u64,
    pub replies: Vec<ReplyRow>,
    pub updated: u64,
    /// Comments and added files are closed.
    pub closed: bool,
}

#[derive(Default)]
pub struct FeedbackWorld {
    pub reports: Vec<ReportRow>,
    pub issues: Vec<IssueRow>,
    /// Upload id → (report id, attachment id).
    pub uploads: BTreeMap<String, (String, String)>,
    /// The organisation (its space's name) whose members' reports are
    /// private by default.
    pub organisation: Option<String>,
    /// Its policy forces private reports.
    pub forced_private: bool,
    /// 0: the service's 512 MiB.
    pub max_report_bytes: u64,
    /// `max_report_bytes` holds for this many reports more, then the
    /// service's own limit does; None: for all.
    pub limited_reports: Option<u64>,
    /// An older service: the policy does not say `issue_files`, and the
    /// path is not there.
    pub no_issue_files: bool,
    /// The next chunk breaks off after this many of its bytes (a test's
    /// broken connection): they arrive, the answer does not.
    pub break_after: Option<u64>,
    /// MitCad's team answers every new issue at once with this status and
    /// reply (the UI tests' My Reports).
    pub auto_reply: Option<(String, String)>,
    /// The reporter kinds (bug, tweak, feature, question) the reporting
    /// limits close for every caller (mitcad-cloud#84; the service's are
    /// per reporter by karma): refused with `report_kind_closed`.
    pub closed_kinds: Vec<String>,
    /// Every caller's karma is below the minimum to vote (mitcad-cloud#85):
    /// `can_vote` false, a vote refused with `vote_karma`, Me Too adds no
    /// vote.
    pub vote_blocked: bool,
    /// The votes a public issue needs before review (0: off): below them
    /// its rows carry `votes_for_card` and `votes_needed`.
    pub votes_for_card: u64,
}

/// The reporting limits' kind of a report kind (the service's
/// `limitsKind`): a wish follows feature, anything else not listed bug.
fn limits_kind(kind: &str) -> &'static str {
    match kind {
        "feature" | "wish" => "feature",
        "tweak" => "tweak",
        "question" => "question",
        _ => "bug",
    }
}

/// The service's refusal of a closed kind: the kind in words, no number.
fn kind_closed(kind: &str) -> Response {
    let words = match kind {
        "feature" => "a feature request",
        "tweak" => "a tweak",
        "question" => "a question",
        _ => "a bug report",
    };
    Response::error(
        400,
        "report_kind_closed",
        &format!(
            "Could not send the report: {words} needs more karma from your earlier reports than you have now."
        ),
        Some(json!({"kind": kind})),
    )
}

impl FeedbackWorld {
    fn limit(&self) -> u64 {
        if self.max_report_bytes == 0 || self.limited_reports == Some(0) {
            MAX_REPORT_BYTES
        } else {
            self.max_report_bytes
        }
    }

    /// The reporting limits' refusal of `kind`, None when it is open.
    fn refused(&self, kind: &str) -> Option<Response> {
        let limited = limits_kind(kind);
        self.closed_kinds
            .iter()
            .any(|k| k == limited)
            .then(|| kind_closed(limited))
    }
}

fn visibility(value: &Value, default: &str) -> String {
    match value.as_str() {
        Some("public") => "public".to_owned(),
        Some("private") => "private".to_owned(),
        _ => default.to_owned(),
    }
}

impl World {
    /// The organisation whose policy holds for `account` (a member of the
    /// configured organisation's space).
    fn feedback_organisation(&self, account: &str) -> Option<String> {
        let name = self.feedback.organisation.as_ref()?;
        self.spaces
            .iter()
            .find(|s| {
                &s.name == name && s.kind == "organisation" && s.members.contains_key(account)
            })
            .map(|s| s.name.clone())
    }

    pub(super) fn public_feedback_policy(
        &self,
        request: &Request,
        parts: &[&str],
    ) -> Option<Response> {
        if request.method != "GET"
            || parts != ["feedback", "policy"]
            || request.header("authorization").is_some()
        {
            return None;
        }
        if request.query.contains_key("organisation_id") {
            return Some(Response::error(
                401,
                "unauthorized",
                "Sign in to MitCad Cloud.",
                None,
            ));
        }
        Some(Response::json(200, &self.policy_json(None)))
    }

    fn policy_json(&self, account: Option<&str>) -> Value {
        let organisation = account.and_then(|account| self.feedback_organisation(account));
        let member = organisation.is_some();
        let forced = member && self.feedback.forced_private;
        let open = if member { "private" } else { "public" };
        let organisation_id = organisation.as_ref().and_then(|name| {
            self.spaces
                .iter()
                .find(|s| &s.name == name)
                .map(|s| s.id.clone())
        });
        let mut policy = json!({
            "organisation_id": organisation_id,
            "organisation_name": organisation,
            "forced_private": forced,
            "defaults": {"text": open, "diagnostics": open, "screenshot": "private",
                         "logs": "private", "design": "private", "files": "private"},
            "max_report_bytes": self.feedback.limit(),
            "max_attachments": 50,
        });
        if !self.feedback.no_issue_files {
            policy["issue_files"] = json!(true);
        }
        policy
    }

    fn feedback_issue(&self, id: &str) -> Option<&IssueRow> {
        self.feedback.issues.iter().find(|i| i.id == id)
    }

    fn report_json(&self, row: &ReportRow, with_replies: bool) -> Value {
        let issue = self.feedback_issue(&row.issue);
        let occurrences = self
            .feedback
            .reports
            .iter()
            .filter(|r| r.issue == row.issue && r.submitted)
            .count();
        let attachments: Vec<Value> = row
            .attachments
            .iter()
            .map(|a| {
                json!({"id": a.id, "name": a.name, "section": a.section, "size": a.size,
                       "sha256": a.sha256, "visibility": a.visibility,
                       "state": if a.stored { "stored" } else { "uploading" },
                       "upload_id": if a.stored { Value::Null } else { json!(a.upload) }})
            })
            .collect();
        let replies: Vec<Value> = issue
            .map(|i| {
                i.replies
                    .iter()
                    .map(|r| {
                        json!({"id": format!("reply-{}", r.created), "author_name": r.author,
                               "staff": r.staff, "text": r.text, "created_at": utc_text(r.created)})
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut value = json!({
            "id": row.id,
            "issue_id": row.issue,
            "number": issue.map_or(0, |i| i.number),
            "title": issue.map_or("", |i| i.title.as_str()),
            "kind": issue.map_or("other", |i| i.kind.as_str()),
            "status": issue.map_or("new", |i| i.status.as_str()),
            "fixed_in": issue.and_then(|i| i.fixed_in.clone()),
            "visibility": row.text_visibility,
            "organisation_name": row.organisation,
            "url": format!("/feedback/{}", issue.map_or(0, |i| i.number)),
            "duplicate_of_known": occurrences > 1 || (!row.submitted && occurrences > 0),
            "occurrences": occurrences.max(1),
            "submitted": row.submitted,
            "created_at": utc_text(row.created),
            "updated_at": utc_text(issue.map_or(row.created, |i| i.updated)),
            "attachments": attachments,
            "replies_count": replies.len(),
            "last_reply": replies.last().cloned(),
        });
        if with_replies {
            value["replies"] = json!(replies);
        }
        value
    }

    /// A board row of an issue with its votes: whether the caller may vote
    /// (mitcad-cloud#85) and, while a public issue gathers votes before
    /// review, how many more it needs.
    fn issue_row_json(&self, issue: &IssueRow) -> Value {
        let mut row = json!({"id": issue.id, "number": issue.number, "kind": issue.kind,
                             "title": issue.title, "status": issue.status,
                             "visibility": issue.visibility, "votes": issue.votes,
                             "organisation_name": issue.organisation,
                             "url": format!("/feedback/{}", issue.number),
                             "can_vote": !self.feedback.vote_blocked});
        if self.feedback.vote_blocked {
            row["vote_blocked"] = json!("karma");
        }
        let goal = self.feedback.votes_for_card;
        if goal > 0 && issue.visibility == "public" && issue.votes < goal {
            row["votes_for_card"] = json!(goal);
            row["votes_needed"] = json!(goal - issue.votes);
        }
        row
    }

    /// `/api/v1/feedback/…` and `/api/v1/uploads/…`.
    pub(super) fn feedback_api(&mut self, me: &str, request: &Request, parts: &[&str]) -> Response {
        let not_found = || {
            Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            )
        };
        let body = request.json();
        match (request.method.as_str(), parts) {
            ("GET", ["feedback", "policy"]) => Response::json(200, &self.policy_json(Some(me))),
            ("GET", ["feedback", "report-kinds"]) => {
                let kinds: Vec<Value> = ["bug", "tweak", "feature", "question"]
                    .iter()
                    .map(
                        |kind| json!({"kind": kind, "open": self.feedback.refused(kind).is_none()}),
                    )
                    .collect();
                Response::json(200, &json!({"kinds": kinds}))
            }
            ("POST", ["feedback", "reports"]) => self.create_report(me, &body),
            ("GET", ["feedback", "reports"]) => {
                let mut items: Vec<Value> = self
                    .feedback
                    .reports
                    .iter()
                    .filter(|r| r.reporter == me && r.submitted)
                    .map(|r| self.report_json(r, false))
                    .collect();
                items.reverse();
                Response::json(200, &json!({"items": items, "next_cursor": null}))
            }
            ("GET", ["feedback", "reports", id]) => {
                match self
                    .feedback
                    .reports
                    .iter()
                    .find(|r| r.id == *id && r.reporter == me)
                {
                    Some(row) => Response::json(200, &self.report_json(row, true)),
                    None => not_found(),
                }
            }
            ("POST", ["feedback", "reports", id, "submit"]) => {
                let Some(index) = self
                    .feedback
                    .reports
                    .iter()
                    .position(|r| r.id == *id && r.reporter == me)
                else {
                    return not_found();
                };
                if let Some(open) = self.feedback.reports[index]
                    .attachments
                    .iter()
                    .find(|a| !a.stored)
                {
                    return Response::error(
                        409,
                        "incomplete",
                        "An attachment has not arrived.",
                        Some(json!({"attachment_id": open.id})),
                    );
                }
                // The reporting limits checked again at submit (never for
                // a crash report, which has a duplicate key).
                let refusal = self
                    .feedback_issue(&self.feedback.reports[index].issue)
                    .filter(|i| i.key.is_none())
                    .and_then(|i| self.feedback.refused(&i.kind));
                if let Some(refusal) = refusal
                    && !self.feedback.reports[index].addition
                {
                    return refusal;
                }
                if self.feedback.reports[index].addition {
                    return self.submit_addition(me, index);
                }
                self.feedback.limited_reports =
                    self.feedback.limited_reports.map(|n| n.saturating_sub(1));
                self.feedback.reports[index].submitted = true;
                self.feedback.reports[index].submits += 1;
                let issue = self.feedback.reports[index].issue.clone();
                let reply = self.feedback.auto_reply.clone();
                let mut answered = None;
                if let Some(row) = self.feedback.issues.iter_mut().find(|i| i.id == issue) {
                    row.updated = now();
                    if let Some((status, text)) = reply
                        && row.replies.is_empty()
                    {
                        row.status = status.clone();
                        row.replies.push(ReplyRow {
                            author: "Mia Example".to_owned(),
                            staff: true,
                            text: text.clone(),
                            created: now(),
                        });
                        answered = Some((status, text));
                    }
                }
                // The reporter's notices (mitcad-cloud#36): the reply and
                // the status.
                if let Some((status, text)) = answered {
                    self.notify_reporters(&issue, "feedback.reply", &text);
                    self.notify_reporters(&issue, "feedback.status", &status);
                }
                Response::json(200, &self.report_json(&self.feedback.reports[index], false))
            }
            ("GET", ["uploads", upload]) => match self.upload_of(me, upload) {
                Some((r, a)) => Response::json(200, &self.upload_json(upload, r, a)),
                None => not_found(),
            },
            ("PATCH", ["uploads", upload]) => self.append(me, upload, request),
            ("POST", ["uploads", upload, "complete"]) => {
                let Some((r, a)) = self.upload_of(me, upload) else {
                    return not_found();
                };
                let attachment = &mut self.feedback.reports[r].attachments[a];
                if attachment.data.len() as u64 != attachment.size
                    || sha256_hex(&attachment.data) != attachment.sha256
                {
                    return Response::error(
                        400,
                        "hash_mismatch",
                        "The file did not arrive whole.",
                        None,
                    );
                }
                attachment.stored = true;
                Response::json(
                    201,
                    &json!({"sha256": attachment.sha256, "size": attachment.size}),
                )
            }
            ("GET", ["feedback", "issues"]) => {
                let query = request
                    .query
                    .get("q")
                    .cloned()
                    .unwrap_or_default()
                    .to_lowercase();
                let mine = self.feedback_organisation(me);
                let shown: Vec<&IssueRow> = self
                    .feedback
                    .issues
                    .iter()
                    .filter(|i| {
                        let submitted = self
                            .feedback
                            .reports
                            .iter()
                            .any(|r| r.issue == i.id && r.submitted);
                        let visible = i.visibility == "public"
                            || (i.organisation.is_some() && i.organisation == mine);
                        submitted && visible
                    })
                    .collect();
                // The board's counts by tab (a question has its own,
                // mitcad-cloud#86).
                let mut counts = json!({"all": shown.len(), "bug": 0, "tweak": 0, "feature": 0,
                                        "question": 0, "wish": 0, "other": 0, "mine": 0});
                for issue in &shown {
                    if let Some(count) = counts.get_mut(issue.kind.as_str()) {
                        *count = json!(count.as_u64().unwrap_or(0) + 1);
                    }
                    if self
                        .feedback
                        .reports
                        .iter()
                        .any(|r| r.issue == issue.id && r.reporter == me)
                    {
                        counts["mine"] = json!(counts["mine"].as_u64().unwrap_or(0) + 1);
                    }
                }
                let items: Vec<Value> = shown
                    .iter()
                    .filter(|i| {
                        query
                            .split_whitespace()
                            .any(|word| i.title.to_lowercase().contains(word))
                    })
                    .take(5)
                    .map(|i| self.issue_row_json(i))
                    .collect();
                Response::json(
                    200,
                    &json!({"items": items, "counts": counts, "next_cursor": null}),
                )
            }
            ("GET", ["feedback", "known"]) => {
                let key = request.query.get("key").cloned().unwrap_or_default();
                let mine = self.feedback_organisation(me);
                let found = self.feedback.issues.iter().find(|i| {
                    let reporter = self
                        .feedback
                        .reports
                        .iter()
                        .any(|r| r.issue == i.id && r.reporter == me);
                    let submitted = self
                        .feedback
                        .reports
                        .iter()
                        .any(|r| r.issue == i.id && r.submitted);
                    let visible = i.visibility == "public"
                        || reporter
                        || (i.organisation.is_some() && i.organisation == mine);
                    i.key.as_deref() == Some(key.as_str()) && submitted && visible
                });
                match found {
                    Some(i) => {
                        let occurrences = self
                            .feedback
                            .reports
                            .iter()
                            .filter(|r| r.issue == i.id && r.submitted)
                            .count();
                        Response::json(
                            200,
                            &json!({"id": i.id, "number": i.number, "title": i.title,
                                    "status": i.status, "fixed_in": i.fixed_in,
                                    "visibility": i.visibility, "occurrences": occurrences,
                                    "url": format!("/feedback/{}", i.number)}),
                        )
                    }
                    None => not_found(),
                }
            }
            ("POST", ["feedback", "issues", id, "comments"]) => {
                let text = body["text"].as_str().unwrap_or("").trim().to_owned();
                if text.is_empty() {
                    return Response::error(400, "bad_request", "The comment needs a text.", None);
                }
                let reporter = self
                    .feedback
                    .reports
                    .iter()
                    .any(|r| r.issue == *id && r.reporter == me);
                let name = self.name_of(me);
                let Some(issue) = self.feedback.issues.iter_mut().find(|i| i.id == *id) else {
                    return not_found();
                };
                if !reporter && issue.visibility != "public" {
                    return not_found();
                }
                issue.replies.push(ReplyRow {
                    author: name.clone(),
                    staff: false,
                    text: text.clone(),
                    created: now(),
                });
                // The reporter answered the team's question.
                if reporter && issue.status == "needs_info" {
                    issue.status = "new".to_owned();
                }
                issue.updated = now();
                Response::json(
                    201,
                    &json!({"id": format!("comment-{}", now()), "author_name": name,
                            "staff": false, "text": text, "created_at": utc_text(now()),
                            "hidden": false}),
                )
            }
            ("POST", ["feedback", "issues", id, "files"]) if !self.feedback.no_issue_files => {
                self.add_files(me, id, &body)
            }
            ("POST", ["feedback", "issues", id, "me-too"]) => {
                let blocked = self.feedback.vote_blocked;
                let Some(issue) = self.feedback.issues.iter_mut().find(|i| i.id == *id) else {
                    return not_found();
                };
                // Below the minimum karma to vote Me Too keeps its
                // occurrence and subscription and adds no vote.
                if !blocked {
                    issue.votes += 1;
                }
                Response::json(
                    200,
                    &json!({"votes": issue.votes, "voted": !blocked, "subscribed": true}),
                )
            }
            ("PUT", ["feedback", "issues", id, "vote"]) => {
                if self.feedback.vote_blocked {
                    return Response::error(
                        403,
                        "vote_karma",
                        "Could not vote: voting needs more karma from your earlier reports than you have now.",
                        None,
                    );
                }
                let Some(issue) = self.feedback.issues.iter_mut().find(|i| i.id == *id) else {
                    return not_found();
                };
                issue.votes += 1;
                Response::json(
                    200,
                    &json!({"votes": issue.votes, "voted": true, "subscribed": true}),
                )
            }
            _ => not_found(),
        }
    }

    fn upload_of(&self, me: &str, upload: &str) -> Option<(usize, usize)> {
        let (report, attachment) = self.feedback.uploads.get(upload)?;
        let r = self
            .feedback
            .reports
            .iter()
            .position(|row| &row.id == report && row.reporter == me)?;
        let a = self.feedback.reports[r]
            .attachments
            .iter()
            .position(|row| &row.id == attachment)?;
        Some((r, a))
    }

    fn upload_json(&self, upload: &str, r: usize, a: usize) -> Value {
        let attachment = &self.feedback.reports[r].attachments[a];
        json!({"id": upload, "space_id": null, "sha256": attachment.sha256, "size": attachment.size,
               "offset": attachment.data.len(), "expires_at": utc_text(now() + 86400)})
    }

    fn append(&mut self, me: &str, upload: &str, request: &Request) -> Response {
        let Some((r, a)) = self.upload_of(me, upload) else {
            return Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            );
        };
        let offset: Option<u64> = request.header("upload-offset").and_then(|o| o.parse().ok());
        let have = self.feedback.reports[r].attachments[a].data.len() as u64;
        if offset != Some(have) {
            return Response::error(
                409,
                "offset_mismatch",
                "The upload continues elsewhere.",
                Some(json!({"offset": have})),
            );
        }
        let size = self.feedback.reports[r].attachments[a].size;
        let mut chunk = request.body.as_slice();
        let broken = self.feedback.break_after.take();
        if let Some(after) = broken {
            chunk = &chunk[..usize::try_from(after)
                .unwrap_or(usize::MAX)
                .min(chunk.len())];
        }
        if have + chunk.len() as u64 > size {
            return Response::error(400, "bad_request", "More bytes than the file has.", None);
        }
        self.feedback.reports[r].attachments[a]
            .data
            .extend_from_slice(chunk);
        if broken.is_some() {
            return Response::error(503, "internal", "The connection broke off.", None);
        }
        Response::json(200, &self.upload_json(upload, r, a))
    }

    fn create_report(&mut self, me: &str, body: &Value) -> Response {
        let title = body["title"].as_str().unwrap_or("").trim().to_owned();
        let kind = body["kind"].as_str().unwrap_or("");
        if title.is_empty()
            || !matches!(
                kind,
                "bug" | "tweak" | "feature" | "question" | "wish" | "other"
            )
        {
            return Response::error(
                400,
                "bad_request",
                "The report needs a kind and a title.",
                None,
            );
        }
        // The reporting limits (mitcad-cloud#84); never for a crash report.
        if body["duplicate_key"].as_str().is_none()
            && let Some(refusal) = self.feedback.refused(kind)
        {
            return refusal;
        }
        let organisation = self.feedback_organisation(me);
        let forced = organisation.is_some() && self.feedback.forced_private;
        let open = if organisation.is_some() {
            "private"
        } else {
            "public"
        };
        let text_visibility = visibility(&body["text_visibility"], open);
        let diagnostics_visibility = visibility(&body["diagnostics_visibility"], open);
        let given: Vec<Value> = body["attachments"].as_array().cloned().unwrap_or_default();
        let mut public = text_visibility == "public" || diagnostics_visibility == "public";
        let mut total = 0;
        if given.iter().any(|a| {
            a["section"].as_str() == Some("design") && a["visibility"].as_str() == Some("public")
        }) {
            return Response::error(400, "design_private", "A design is always private.", None);
        }
        for a in &given {
            public |= a["visibility"].as_str() == Some("public");
            total += a["size"].as_u64().unwrap_or(0);
        }
        if forced && public {
            return Response::error(
                403,
                "policy_private",
                "Your organization keeps reports private.",
                None,
            );
        }
        if total > self.feedback.limit() {
            return Response::error(
                413,
                "too_large",
                "Reports take up to 200 MB.",
                Some(json!({"limit": self.feedback.limit()})),
            );
        }
        let key = body["duplicate_key"].as_str().map(str::to_owned);
        let known = key.as_ref().and_then(|key| {
            self.feedback
                .issues
                .iter()
                .find(|i| i.key.as_ref() == Some(key))
                .map(|i| i.id.clone())
        });
        let issue = match known {
            Some(issue) => issue,
            None => {
                let id = self.id();
                let number = self.feedback.issues.len() as u64 + 1;
                self.feedback.issues.push(IssueRow {
                    id: id.clone(),
                    number,
                    kind: kind.to_owned(),
                    title: title.clone(),
                    status: "new".to_owned(),
                    fixed_in: None,
                    key,
                    visibility: text_visibility.clone(),
                    organisation: organisation.clone(),
                    votes: 0,
                    replies: Vec::new(),
                    updated: now(),
                    closed: false,
                });
                id
            }
        };
        let report_id = self.id();
        let attachments = self.attachment_rows(&report_id, &given);
        let row = ReportRow {
            id: report_id,
            issue,
            reporter: me.to_owned(),
            organisation,
            text: body["text"].as_str().unwrap_or("").to_owned(),
            text_visibility,
            diagnostics: body["diagnostics"].as_str().unwrap_or("").to_owned(),
            diagnostics_visibility,
            version: body["version"].as_str().unwrap_or("").to_owned(),
            platform: body["platform"].as_str().unwrap_or("").to_owned(),
            contact: body["contact"].as_str().map(str::to_owned),
            submitted: false,
            submits: 0,
            created: now(),
            attachments,
            addition: false,
        };
        let answer = self.report_json(&row, false);
        self.feedback.reports.push(row);
        Response::json(201, &answer)
    }

    /// The rows of the attachments `given` of a report, each with its
    /// upload.
    fn attachment_rows(&mut self, report_id: &str, given: &[Value]) -> Vec<AttachmentRow> {
        let mut attachments = Vec::new();
        for a in given {
            let id = self.id();
            let upload = self.id();
            let size = a["size"].as_u64().unwrap_or(0);
            let sha256 = a["sha256"].as_str().unwrap_or("").to_owned();
            self.feedback
                .uploads
                .insert(upload.clone(), (report_id.to_owned(), id.clone()));
            attachments.push(AttachmentRow {
                id,
                name: a["name"].as_str().unwrap_or("file").to_owned(),
                section: a["section"].as_str().unwrap_or("file").to_owned(),
                size,
                stored: size == 0 && sha256 == sha256_hex(&[]),
                sha256,
                visibility: visibility(&a["visibility"], "private"),
                upload,
                data: Vec::new(),
            });
        }
        attachments
    }

    /// Files added to the caller's own sent report (mitcad-cloud#194).
    fn add_files(&mut self, me: &str, issue: &str, body: &Value) -> Response {
        let own = self
            .feedback
            .reports
            .iter()
            .any(|r| r.issue == issue && r.reporter == me && r.submitted && !r.addition);
        let Some(closed) = self.feedback_issue(issue).map(|i| i.closed).filter(|_| own) else {
            return Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            );
        };
        if closed {
            return Response::error(
                403,
                "forbidden",
                "Comments on this report are closed.",
                None,
            );
        }
        let text = body["text"].as_str().unwrap_or("").trim().to_owned();
        let mut given: Vec<Value> = body["attachments"].as_array().cloned().unwrap_or_default();
        if text.is_empty() && given.is_empty() {
            return Response::error(400, "bad_request", "Add a file or write an answer.", None);
        }
        let total: u64 = given.iter().filter_map(|a| a["size"].as_u64()).sum();
        if total > self.feedback.limit() {
            return Response::error(
                413,
                "too_large",
                "Pick fewer files.",
                Some(json!({"limit_bytes": self.feedback.limit(), "total_bytes": total})),
            );
        }
        for a in &mut given {
            // Private, whatever the client sends.
            a["visibility"] = json!("private");
        }
        let report_id = self.id();
        let attachments = self.attachment_rows(&report_id, &given);
        let row = ReportRow {
            id: report_id,
            issue: issue.to_owned(),
            reporter: me.to_owned(),
            organisation: self.feedback_organisation(me),
            text,
            text_visibility: "private".to_owned(),
            diagnostics: String::new(),
            diagnostics_visibility: "private".to_owned(),
            version: String::new(),
            platform: String::new(),
            contact: None,
            submitted: false,
            submits: 0,
            created: now(),
            attachments,
            addition: true,
        };
        let answer = self.report_json(&row, false);
        self.feedback.reports.push(row);
        Response::json(201, &answer)
    }

    /// An addition whose files have arrived: they are the reporter's own
    /// report's now, its text a reply, and the team's question answered.
    fn submit_addition(&mut self, me: &str, index: usize) -> Response {
        let name = self.name_of(me);
        let added = self.feedback.reports.remove(index);
        let answer = self.report_json(&added, false);
        if let Some(issue) = self
            .feedback
            .issues
            .iter_mut()
            .find(|i| i.id == added.issue)
        {
            if !added.text.is_empty() {
                issue.replies.push(ReplyRow {
                    author: name,
                    staff: false,
                    text: added.text.clone(),
                    created: now(),
                });
            }
            if issue.status == "needs_info" {
                issue.status = "new".to_owned();
            }
            issue.updated = now();
        }
        if let Some(report) = self
            .feedback
            .reports
            .iter_mut()
            .find(|r| r.issue == added.issue && r.reporter == me && r.submitted)
        {
            report.attachments.extend(added.attachments);
        }
        Response::json(200, &answer)
    }

    /// The test script's feedback controls (`/fake/feedback…`).
    pub(super) fn feedback_control(&mut self, what: &str, body: &Value) -> Response {
        match what {
            "feedback-policy" => {
                self.feedback.organisation = body["organisation"].as_str().map(str::to_owned);
                self.feedback.forced_private = body["forced"].as_bool().unwrap_or(false);
                self.feedback.max_report_bytes = body["max_report_bytes"].as_u64().unwrap_or(0);
                self.feedback.limited_reports = body["limited_reports"].as_u64();
                self.feedback.no_issue_files = body["issue_files"].as_bool() == Some(false);
                Response::json(200, &json!({}))
            }
            // The reporting limits and the vote limits (mitcad-cloud#84,
            // #85): {"closed": ["feature"], "vote_blocked": true,
            // "votes_for_card": 10}; each left out turns it off.
            "feedback-limits" => {
                self.feedback.closed_kinds = body["closed"]
                    .as_array()
                    .map(|kinds| {
                        kinds
                            .iter()
                            .filter_map(Value::as_str)
                            .map(|kind| limits_kind(kind).to_owned())
                            .collect()
                    })
                    .unwrap_or_default();
                self.feedback.vote_blocked = body["vote_blocked"].as_bool().unwrap_or(false);
                self.feedback.votes_for_card = body["votes_for_card"].as_u64().unwrap_or(0);
                Response::json(200, &json!({}))
            }
            // A report whose comments a moderator closed ({"title": …}).
            "feedback-close" => {
                let title = body["title"].as_str().unwrap_or("");
                let Some(issue) = self.feedback.issues.iter_mut().find(|i| i.title == title) else {
                    return Response::error(400, "bad_request", "no such issue", None);
                };
                issue.closed = true;
                Response::json(200, &json!({}))
            }
            // The bytes of a report's stored attachment ({"title": …,
            // "name": …}).
            "feedback-file" => {
                let title = body["title"].as_str().unwrap_or("");
                let name = body["name"].as_str().unwrap_or("");
                let issue = self.feedback.issues.iter().find(|i| i.title == title);
                let found = self
                    .feedback
                    .reports
                    .iter()
                    .filter(|r| issue.is_some_and(|i| i.id == r.issue) && r.submitted)
                    .flat_map(|r| r.attachments.iter())
                    .find(|a| a.name == name && a.stored);
                match found {
                    Some(attachment) => Response::bytes(attachment.data.clone()),
                    None => Response::error(404, "not_found", "no such attachment", None),
                }
            }
            "feedback-break" => {
                self.feedback.break_after = body["after_bytes"].as_u64();
                Response::json(200, &json!({}))
            }
            "feedback-reply" => {
                let title = body["title"].as_str().unwrap_or("");
                let Some(issue) = self.feedback.issues.iter_mut().find(|i| i.title == title) else {
                    return Response::error(400, "bad_request", "no such issue", None);
                };
                let id = issue.id.clone();
                if let Some(text) = body["text"].as_str() {
                    issue.replies.push(ReplyRow {
                        author: body["author"].as_str().unwrap_or("MitCad team").to_owned(),
                        staff: true,
                        text: text.to_owned(),
                        created: now(),
                    });
                }
                if let Some(status) = body["status"].as_str() {
                    issue.status = status.to_owned();
                }
                if let Some(version) = body["fixed_in"].as_str() {
                    issue.fixed_in = Some(version.to_owned());
                }
                issue.updated = now();
                if let Some(text) = body["text"].as_str() {
                    self.notify_reporters(&id, "feedback.reply", text);
                }
                if let Some(status) = body["status"].as_str() {
                    self.notify_reporters(&id, "feedback.status", status);
                }
                Response::json(200, &json!({}))
            }
            // Everything, as MitCad's developers see it.
            "feedback" => {
                let reports: Vec<Value> = self
                    .feedback
                    .reports
                    .iter()
                    .map(|r| {
                        let issue = self.feedback_issue(&r.issue);
                        json!({
                            "title": issue.map(|i| i.title.clone()),
                            "number": issue.map(|i| i.number),
                            "key": issue.and_then(|i| i.key.clone()),
                            "submitted": r.submitted,
                            "submits": r.submits,
                            "visibility": r.text_visibility,
                            "organisation": r.organisation,
                            "text": r.text,
                            "diagnostics": r.diagnostics,
                            "diagnostics_visibility": r.diagnostics_visibility,
                            "contact": r.contact,
                            "version": r.version,
                            "platform": r.platform,
                            "attachments": r.attachments.iter().map(|a| json!({
                                "name": a.name, "section": a.section, "size": a.size,
                                "visibility": a.visibility, "stored": a.stored,
                                "sha256": sha256_hex(&a.data)})).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                let issues: Vec<Value> = self
                    .feedback
                    .issues
                    .iter()
                    .map(|i| {
                        json!({"number": i.number, "title": i.title, "status": i.status,
                               "occurrences": self.feedback.reports.iter()
                                   .filter(|r| r.issue == i.id && r.submitted).count()})
                    })
                    .collect();
                Response::json(200, &json!({"reports": reports, "issues": issues}))
            }
            // What a visitor without an account sees: public issues, their
            // public text, diagnostics and attachments only.
            "feedback-public" => {
                let issues: Vec<Value> = self
                    .feedback
                    .issues
                    .iter()
                    .filter(|i| i.visibility == "public")
                    .filter_map(|i| {
                        let reports: Vec<&ReportRow> = self
                            .feedback
                            .reports
                            .iter()
                            .filter(|r| r.issue == i.id && r.submitted)
                            .collect();
                        let first = reports.first()?;
                        let attachments: Vec<Value> = reports
                            .iter()
                            .flat_map(|r| r.attachments.iter())
                            .filter(|a| a.visibility == "public")
                            .map(|a| json!({"name": a.name, "section": a.section}))
                            .collect();
                        Some(json!({
                            "number": i.number,
                            "title": i.title,
                            "status": i.status,
                            "text": (first.text_visibility == "public").then(|| first.text.clone()),
                            "diagnostics": (first.diagnostics_visibility == "public")
                                .then(|| first.diagnostics.clone()),
                            "attachments": attachments,
                        }))
                    })
                    .collect();
                Response::json(200, &json!({"issues": issues}))
            }
            _ => Response::error(404, "not_found", "no such control", None),
        }
    }
}

/// The world of the feedback UI tests (`cloud test-server --scenario
/// feedback`): the seeded world, a public issue Ben Example reported
/// ("Fillet fails on a shelled body", 3 votes) that Similar reports finds,
/// and MitCad's team (Mia Example) answering each new issue at once ("Needs info" with a
/// question) so that My Reports shows a status and a reply.
pub fn seeded_feedback() -> World {
    let mut world = super::seeded();
    let ben = world.accounts[1].id.clone();
    let issue = world.id();
    let report = world.id();
    world.feedback.issues.push(IssueRow {
        id: issue.clone(),
        number: 1,
        kind: "bug".to_owned(),
        title: "Fillet fails on a shelled body".to_owned(),
        status: "confirmed".to_owned(),
        fixed_in: None,
        key: None,
        visibility: "public".to_owned(),
        organisation: None,
        votes: 3,
        replies: Vec::new(),
        updated: now(),
        closed: false,
    });
    world.feedback.reports.push(ReportRow {
        id: report,
        issue,
        reporter: ben,
        organisation: None,
        text: "A fillet on the edges of a shelled body fails.".to_owned(),
        text_visibility: "public".to_owned(),
        diagnostics: String::new(),
        diagnostics_visibility: "public".to_owned(),
        version: String::new(),
        platform: String::new(),
        contact: None,
        submitted: true,
        submits: 1,
        created: now(),
        attachments: Vec::new(),
        addition: false,
    });
    world.feedback.auto_reply = Some((
        "needs_info".to_owned(),
        "Thank you. Which version of the design shows it?".to_owned(),
    ));
    world
}
