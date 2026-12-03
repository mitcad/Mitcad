// SPDX-License-Identifier: MIT
//! The fake service's side of the installed app as an identity
//! (mitcad-cloud#36, the service's docs/app-identity.md): the bot check
//! with a trivial difficulty (ALTCHA's format), key challenges, installation
//! accounts made by a key, key sign-ins with the installation's scopes
//! (`feedback comment identity`: anything else answers 403
//! `insufficient_scope`), notices of replies and status changes, and the
//! one-time web link with its landing page.
//!
//! The test script's controls (`/fake/identity…`): what was registered and
//! opened, the bot check on or off, an e-mail address added on the web (the
//! account becomes ordinary) and a merge into another account.

use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use mitcad_model::file::utc_text;
use serde_json::{Value, json};

use super::{Account, World, now};
use crate::fake::http::{Request, Response};
use crate::identity::{PURPOSE_REGISTER, PURPOSE_SIGN_IN, signed_message};
use crate::workcopy::sha256_hex;

/// The bot check's difficulty here: trivial.
const BOT_MAX_NUMBER: u64 = 20;
/// The scopes of a key sign-in.
const SCOPE: &str = "feedback comment identity";

pub struct InstallationRow {
    pub account: String,
    /// base64url, 32 bytes.
    pub public_key: String,
    pub created: u64,
}

pub struct NoticeRow {
    pub id: String,
    pub account: String,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub link: String,
    pub created: u64,
    pub read: bool,
}

pub struct WebLinkRow {
    pub code: String,
    pub account: String,
    pub next: Option<String>,
    pub created: u64,
    pub used: bool,
}

pub struct IdentityWorld {
    /// The bot check is on (as on the service).
    pub bot_check: bool,
    pub installations: Vec<InstallationRow>,
    /// Key challenge → (expires, used).
    challenges: BTreeMap<String, (u64, bool)>,
    /// Bot check solutions taken (each works once).
    solved: BTreeSet<String>,
    /// Access tokens with the installation's scopes only.
    limited: BTreeSet<String>,
    pub notices: Vec<NoticeRow>,
    pub web_links: Vec<WebLinkRow>,
    /// Requests of the link's landing page (`/auth/app-link`).
    pub app_link_visits: u64,
}

impl Default for IdentityWorld {
    fn default() -> Self {
        Self {
            bot_check: true,
            installations: Vec::new(),
            challenges: BTreeMap::new(),
            solved: BTreeSet::new(),
            limited: BTreeSet::new(),
            notices: Vec::new(),
            web_links: Vec::new(),
            app_link_visits: 0,
        }
    }
}

fn bot_signature(challenge: &str) -> String {
    sha256_hex(format!("fake-bot-check:{challenge}").as_bytes())
}

impl World {
    /// The account as `GET /account` answers it.
    pub(super) fn account_json(&self, id: &str, limited: bool) -> Value {
        let Some(a) = self.accounts.iter().find(|a| a.id == id) else {
            return Value::Null;
        };
        json!({"id": a.id, "email": a.email, "display_name": a.name,
               "email_verified": !a.email.is_empty(), "totp_enabled": false, "webauthn_count": 0,
               "personal_space_id": a.personal_space, "created_at": utc_text(0),
               "kind": a.kind, "limited": limited,
               "installation_keys": self.identity.installations.iter().filter(|i| i.account == a.id).count()})
    }

    /// Whether the request's token has the installation's scopes only.
    pub(super) fn limited_token(&self, request: &Request) -> bool {
        request
            .bearer()
            .is_some_and(|token| self.identity.limited.contains(token))
    }

    /// What a limited token may call: feedback, uploads, comments, the
    /// account, notices and the web link.
    pub(super) fn in_installation_scope(parts: &[&str]) -> bool {
        matches!(
            parts,
            ["feedback", ..] | ["uploads", ..] | ["notifications", ..] | ["account", ..]
        )
    }

    /// `/api/v1/auth/…` of the app's identity; None for other paths.
    pub(super) fn identity_auth(&mut self, request: &Request, parts: &[&str]) -> Option<Response> {
        let response = match (request.method.as_str(), parts) {
            ("GET", ["auth", "challenge"]) => self.bot_challenge(),
            ("POST", ["auth", "key-challenge"]) => {
                let challenge = self.token("mck_");
                self.identity
                    .challenges
                    .insert(challenge.clone(), (now() + 60, false));
                Response::json(
                    201,
                    &json!({"challenge": challenge, "expires_at": utc_text(now() + 60)}),
                )
            }
            ("POST", ["auth", "installations"]) => self.register_installation(&request.json()),
            ("POST", ["auth", "key-token"]) => self.key_token(&request.json()),
            ("POST", ["auth", "web-link"]) => {
                let code = request.json()["code"].as_str().unwrap_or("").to_owned();
                match self
                    .identity
                    .web_links
                    .iter_mut()
                    .find(|l| l.code == code && !l.used && l.created + 60 >= now())
                {
                    Some(link) => {
                        link.used = true;
                        Response::json(200, &json!({"status": "signed_in", "limited": true}))
                    }
                    None => Response::error(401, "link_expired", "The link has expired.", None),
                }
            }
            _ => return None,
        };
        Some(response)
    }

    fn bot_challenge(&mut self) -> Response {
        if !self.identity.bot_check {
            return Response::json(200, &json!({"enabled": false}));
        }
        self.next += 1;
        let salt = format!("{:016x}?expires={}&", self.next * 7919, now() + 900);
        let number = self.next % (BOT_MAX_NUMBER + 1);
        let challenge = sha256_hex(format!("{salt}{number}").as_bytes());
        Response::json(
            200,
            &json!({"enabled": true, "algorithm": "SHA-256", "challenge": challenge,
                    "maxnumber": BOT_MAX_NUMBER, "salt": salt,
                    "signature": bot_signature(&challenge)}),
        )
    }

    /// Checks a bot check's solution (once each).
    fn bot_check_passes(&mut self, solution: Option<&str>) -> bool {
        if !self.identity.bot_check {
            return true;
        }
        let Some(solution) = solution else {
            return false;
        };
        let Some(payload) = STANDARD
            .decode(solution)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        else {
            return false;
        };
        let text = |name: &str| payload[name].as_str().unwrap_or("").to_owned();
        let (challenge, salt) = (text("challenge"), text("salt"));
        let Some(number) = payload["number"].as_u64() else {
            return false;
        };
        let expires = salt
            .split("expires=")
            .nth(1)
            .and_then(|rest| rest.split('&').next())
            .and_then(|n| n.parse::<u64>().ok())
            .unwrap_or(0);
        let good = text("algorithm") == "SHA-256"
            && sha256_hex(format!("{salt}{number}").as_bytes()) == challenge
            && text("signature") == bot_signature(&challenge)
            && expires >= now();
        good && self.identity.solved.insert(challenge)
    }

    /// Takes a key challenge (once, within its minute).
    fn take_challenge(&mut self, challenge: &str) -> bool {
        match self.identity.challenges.get_mut(challenge) {
            Some((expires, used)) if !*used && *expires >= now() => {
                *used = true;
                true
            }
            _ => false,
        }
    }

    fn signature_good(&self, body: &Value, purpose: &str) -> bool {
        let text = |name: &str| body[name].as_str().unwrap_or("");
        let (Ok(public), Ok(signature)) = (
            URL_SAFE_NO_PAD.decode(text("public_key")),
            URL_SAFE_NO_PAD.decode(text("signature")),
        ) else {
            return false;
        };
        if public.len() != 32 || signature.len() != 64 {
            return false;
        }
        let message = signed_message(purpose, &self.public_url, text("challenge"));
        ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, public)
            .verify(&message, &signature)
            .is_ok()
    }

    fn signed_in(&mut self, account: &str, status: u16) -> Response {
        let access = self.token("mca_");
        self.access.insert(
            access.clone(),
            (account.to_owned(), now() + self.access_seconds),
        );
        self.identity.limited.insert(access.clone());
        Response::json(
            status,
            &json!({"access_token": access, "token_type": "Bearer",
                    "expires_in": self.access_seconds, "scope": SCOPE,
                    "account": self.account_json(account, true)}),
        )
    }

    fn register_installation(&mut self, body: &Value) -> Response {
        if !self.bot_check_passes(body["bot_check"].as_str()) {
            return Response::error(
                400,
                "bot_check_failed",
                "The check that you are not a robot did not pass. Try again.",
                None,
            );
        }
        if !self.take_challenge(body["challenge"].as_str().unwrap_or("")) {
            return Response::error(401, "challenge_expired", "The challenge has expired.", None);
        }
        if !self.signature_good(body, PURPOSE_REGISTER) {
            return Response::error(401, "bad_signature", "The signature is not right.", None);
        }
        let public_key = body["public_key"].as_str().unwrap_or("").to_owned();
        if self
            .identity
            .installations
            .iter()
            .any(|i| i.public_key == public_key)
        {
            return Response::error(409, "key_registered", "The key is registered.", None);
        }
        let name = body["display_name"]
            .as_str()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or("MitCad app user")
            .to_owned();
        let id = self.id();
        self.accounts.push(Account {
            id: id.clone(),
            email: String::new(),
            name,
            personal_space: String::new(),
            kind: "installation".to_owned(),
        });
        self.identity.installations.push(InstallationRow {
            account: id.clone(),
            public_key,
            created: now(),
        });
        self.signed_in(&id, 201)
    }

    fn key_token(&mut self, body: &Value) -> Response {
        if !self.take_challenge(body["challenge"].as_str().unwrap_or("")) {
            return Response::error(401, "challenge_expired", "The challenge has expired.", None);
        }
        if !self.signature_good(body, PURPOSE_SIGN_IN) {
            return Response::error(401, "bad_signature", "The signature is not right.", None);
        }
        let public_key = body["public_key"].as_str().unwrap_or("");
        let Some(account) = self
            .identity
            .installations
            .iter()
            .find(|i| i.public_key == public_key)
            .map(|i| i.account.clone())
        else {
            return Response::error(401, "unknown_key", "The key is not registered here.", None);
        };
        self.signed_in(&account, 200)
    }

    /// `/api/v1/notifications…` and `/api/v1/account/web-link`.
    pub(super) fn identity_api(&mut self, me: &str, request: &Request, parts: &[&str]) -> Response {
        match (request.method.as_str(), parts) {
            ("GET", ["notifications"]) => {
                let unread_only = request.query.get("unread").map(String::as_str) == Some("true");
                let mine: Vec<&NoticeRow> = self
                    .identity
                    .notices
                    .iter()
                    .filter(|n| n.account == me)
                    .collect();
                let unread = mine.iter().filter(|n| !n.read).count();
                let items: Vec<Value> = mine
                    .iter()
                    .rev()
                    .filter(|n| !unread_only || !n.read)
                    .map(|n| {
                        json!({"id": n.id, "kind": n.kind, "title": n.title, "detail": n.detail,
                               "actor": "Mia Example", "link": n.link,
                               "created_at": utc_text(n.created), "read": n.read})
                    })
                    .collect();
                Response::json(
                    200,
                    &json!({"items": items, "unread": unread, "next_cursor": null}),
                )
            }
            ("POST", ["notifications", "read"]) => {
                let body = request.json();
                let all = body["all"].as_bool().unwrap_or(false);
                let ids: BTreeSet<&str> = body["ids"]
                    .as_array()
                    .map(|ids| ids.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                for notice in self
                    .identity
                    .notices
                    .iter_mut()
                    .filter(|n| n.account == me && (all || ids.contains(n.id.as_str())))
                {
                    notice.read = true;
                }
                let unread = self
                    .identity
                    .notices
                    .iter()
                    .filter(|n| n.account == me && !n.read)
                    .count();
                Response::json(200, &json!({"unread": unread}))
            }
            ("POST", ["account", "web-link"]) => {
                let next = request.json()["next"]
                    .as_str()
                    .filter(|n| n.starts_with('/'))
                    .map(str::to_owned);
                let code = self.token("mcw_");
                self.identity.web_links.push(WebLinkRow {
                    code: code.clone(),
                    account: me.to_owned(),
                    next: next.clone(),
                    created: now(),
                    used: false,
                });
                let query = next.map_or_else(String::new, |n| {
                    format!("?next={}", crate::http::encode(&n))
                });
                Response::json(
                    201,
                    &json!({"url": format!("{}/auth/app-link{query}#code={code}", self.public_url),
                            "expires_at": utc_text(now() + 60)}),
                )
            }
            _ => Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            ),
        }
    }

    /// The link's landing page (`/auth/app-link`): the browser's page
    /// posts the code from the fragment, which never reaches the server.
    pub(super) fn app_link_page(&mut self) -> Response {
        self.identity.app_link_visits += 1;
        Response {
            status: 200,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: b"<!doctype html><title>MitCad Cloud</title><p>Signing you in from the MitCad app.</p>"
                .to_vec(),
        }
    }

    /// A notice to every reporter of an issue (a reply of MitCad's team, a
    /// status change).
    pub(super) fn notify_reporters(&mut self, issue: &str, kind: &str, detail: &str) {
        let Some(row) = self.feedback.issues.iter().find(|i| i.id == issue) else {
            return;
        };
        let (title, link) = (row.title.clone(), format!("/feedback/{}", row.number));
        let reporters: BTreeSet<String> = self
            .feedback
            .reports
            .iter()
            .filter(|r| r.issue == issue && r.submitted)
            .map(|r| r.reporter.clone())
            .collect();
        for account in reporters {
            let id = self.id();
            self.identity.notices.push(NoticeRow {
                id,
                account,
                kind: kind.to_owned(),
                title: title.clone(),
                detail: detail.to_owned(),
                link: link.clone(),
                created: now(),
                read: false,
            });
        }
    }

    /// The test script's identity controls (`/fake/identity…`).
    pub(super) fn identity_control(&mut self, what: &str, body: &Value) -> Response {
        match what {
            // What was registered, linked and noticed.
            "identity" => {
                let installations: Vec<Value> = self
                    .identity
                    .installations
                    .iter()
                    .map(|i| {
                        let account = self.accounts.iter().find(|a| a.id == i.account);
                        json!({"name": account.map(|a| a.name.clone()),
                               "kind": account.map(|a| a.kind.clone()),
                               "email": account.map(|a| a.email.clone()),
                               "public_key_bytes": URL_SAFE_NO_PAD.decode(&i.public_key).map_or(0, |k| k.len()),
                               "registered_at": utc_text(i.created),
                               "reports": self.feedback.reports.iter()
                                   .filter(|r| r.reporter == i.account && r.submitted).count()})
                    })
                    .collect();
                let notices: Vec<Value> = self
                    .identity
                    .notices
                    .iter()
                    .map(|n| {
                        json!({"account": self.name_of(&n.account), "kind": n.kind,
                                    "title": n.title, "read": n.read})
                    })
                    .collect();
                Response::json(
                    200,
                    &json!({"installations": installations, "notices": notices,
                            "web_links": self.identity.web_links.len(),
                            "web_links_next": self.identity.web_links.iter()
                                .map(|l| l.next.clone()).collect::<Vec<_>>(),
                            "web_links_by": self.identity.web_links.iter()
                                .map(|l| self.name_of(&l.account)).collect::<Vec<_>>(),
                            "app_link_visits": self.identity.app_link_visits}),
                )
            }
            "identity-bot-check" => {
                self.identity.bot_check = body["enabled"].as_bool().unwrap_or(true);
                Response::json(200, &json!({"enabled": self.identity.bot_check}))
            }
            // An e-mail address added on the web: every installation
            // account becomes ordinary; reports and keys stay.
            "identity-ordinary" => {
                let email = body["email"].as_str().unwrap_or("app-user@example.invalid");
                let ids: BTreeSet<String> = self
                    .identity
                    .installations
                    .iter()
                    .map(|i| i.account.clone())
                    .collect();
                for account in self.accounts.iter_mut().filter(|a| ids.contains(&a.id)) {
                    account.kind = "ordinary".to_owned();
                    account.email = email.to_owned();
                }
                Response::json(200, &json!({"accounts": ids.len()}))
            }
            // Every installation account merged into the account with the
            // e-mail address `into`: its reports and keys move, it is gone
            // and its tokens answer 401.
            "identity-merge" => {
                let Some(target) = body["into"]
                    .as_str()
                    .and_then(|e| self.account_by_email(e))
                    .map(|a| a.id.clone())
                else {
                    return Response::error(400, "bad_request", "no such account", None);
                };
                let merged: BTreeSet<String> = self
                    .identity
                    .installations
                    .iter()
                    .map(|i| i.account.clone())
                    .filter(|a| *a != target)
                    .collect();
                for installation in &mut self.identity.installations {
                    if merged.contains(&installation.account) {
                        installation.account = target.clone();
                    }
                }
                for report in &mut self.feedback.reports {
                    if merged.contains(&report.reporter) {
                        report.reporter = target.clone();
                    }
                }
                self.accounts.retain(|a| !merged.contains(&a.id));
                self.access
                    .retain(|_, (account, _)| !merged.contains(account));
                Response::json(200, &json!({"merged": merged.len()}))
            }
            _ => Response::error(404, "not_found", "no such control", None),
        }
    }
}
