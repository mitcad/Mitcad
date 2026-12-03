// SPDX-License-Identifier: MIT
//! The fake service's link hand-overs (mitcad#2460; the service's
//! mitcad-cloud#63): the "Opening … in MitCad" web page asks for a one-off
//! id, adds it to the `mitcad://` link as `handoff`, and MitCad reports
//! what became of the link, so that the page can go back to the project's
//! page. No sign-in on any of them.
//!
//! - `POST /link-handoffs`: a new id, 22 base64url characters, alive for
//!   ten minutes (`201 {"id", "expires_in"}`).
//! - `PUT /link-handoffs/{id}` with `{"state"}`, one of `received`,
//!   `opened`, `cancelled`, `failed`: `204`; another state `400
//!   bad_request`; an id the stand-in does not know or whose ten minutes
//!   have passed `404 not_found`.
//! - `GET /link-handoffs/{id}`: `{"id", "state"}` (`waiting` until the first
//!   report, then the newest); `404` as for `PUT`.
//!
//! The test script's controls: `/fake/handoffs-expire` ends every id's ten
//! minutes now. `/fake/state` has every id's reports in order
//! (`handoffs`, `{"<id>": ["received", "opened"]}`), so that the UI tests
//! check what MitCad reported.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::World;
use crate::fake::http::{Request, Response};

/// How long an id lives.
pub const HANDOFF_LIFETIME: Duration = Duration::from_secs(600);
/// The states MitCad reports.
const STATES: &[&str] = &["received", "opened", "cancelled", "failed"];

/// A hand-over of the fake.
pub struct Handoff {
    pub created: Instant,
    /// Ended by `/fake/handoffs-expire` before its time.
    pub expired: bool,
    /// The reports so far, oldest first.
    pub states: Vec<String>,
}

impl Handoff {
    fn alive(&self) -> bool {
        !self.expired && self.created.elapsed() < HANDOFF_LIFETIME
    }
}

#[derive(Default)]
pub struct HandoffWorld {
    pub handoffs: BTreeMap<String, Handoff>,
    next: u64,
}

impl HandoffWorld {
    /// A new id: 22 base64url characters, unique in this stand-in.
    pub fn create(&mut self) -> String {
        self.next += 1;
        let id = format!("fakeHandoff-{:010}", self.next);
        self.handoffs.insert(
            id.clone(),
            Handoff {
                created: Instant::now(),
                expired: false,
                states: Vec::new(),
            },
        );
        id
    }

    /// Every id's reports in order (`/fake/state`).
    pub fn states(&self) -> Value {
        let states: serde_json::Map<String, Value> = self
            .handoffs
            .iter()
            .map(|(id, handoff)| (id.clone(), json!(handoff.states)))
            .collect();
        Value::Object(states)
    }
}

impl World {
    /// `/link-handoffs`, without a sign-in; None for another path.
    pub(super) fn handoffs_api(&mut self, request: &Request, parts: &[&str]) -> Option<Response> {
        let not_found = || {
            Response::error(
                404,
                "not_found",
                "It does not exist, or it has expired.",
                None,
            )
        };
        match (request.method.as_str(), parts) {
            ("POST", ["link-handoffs"]) => {
                let id = self.handoffs.create();
                Some(Response::json(
                    201,
                    &json!({"id": id, "expires_in": HANDOFF_LIFETIME.as_secs()}),
                ))
            }
            ("PUT", ["link-handoffs", id]) => {
                let Some(handoff) = self
                    .handoffs
                    .handoffs
                    .get_mut(*id)
                    .filter(|handoff| handoff.alive())
                else {
                    return Some(not_found());
                };
                let state = request.json()["state"].as_str().unwrap_or("").to_owned();
                if !STATES.contains(&state.as_str()) {
                    return Some(Response::error(
                        400,
                        "bad_request",
                        "The state is received, opened, cancelled or failed.",
                        None,
                    ));
                }
                handoff.states.push(state);
                Some(Response::empty(204))
            }
            ("GET", ["link-handoffs", id]) => {
                let Some(handoff) = self
                    .handoffs
                    .handoffs
                    .get(*id)
                    .filter(|handoff| handoff.alive())
                else {
                    return Some(not_found());
                };
                let state = handoff.states.last().map_or("waiting", String::as_str);
                Some(Response::json(200, &json!({"id": id, "state": state})))
            }
            (_, ["link-handoffs", ..]) => Some(Response::error(
                405,
                "method_not_allowed",
                "Not a method of the hand-overs.",
                None,
            )),
            _ => None,
        }
    }

    /// `/fake/handoffs-expire`: every id's ten minutes end now.
    pub(super) fn handoffs_control(&mut self, what: &str) -> Response {
        match what {
            "handoffs-expire" => {
                for handoff in self.handoffs.handoffs.values_mut() {
                    handoff.expired = true;
                }
                Response::json(200, &json!({}))
            }
            _ => Response::error(404, "not_found", "no such control", None),
        }
    }
}
