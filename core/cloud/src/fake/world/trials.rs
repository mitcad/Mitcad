// SPDX-License-Identifier: MIT
//! The fake service's trial channels (mitcad#5973, the service's
//! mitcad-cloud#164; `api/openapi.yaml`, `/app/channels`): one channel,
//! "simulation", with its members, the trial terms, untested builds for who
//! consented, withdrawn builds, a closed channel, and a build's file behind
//! a download address of its own (`/downloads/{token}`).
//!
//! The test script's controls (`/fake/trials-…`): `trials-build` publishes
//! a build (`version`, `kind`, `platform`, `notes`, `manifest` the signed
//! text, `file` a path on this computer or `content`), `trials-withdraw`
//! (`version`, `reason`), `trials-member` (`as`, `member`), `trials-close`
//! (`closed`), `trials-terms` (`accepted`), and `trials-release` (`manifest`
//! of a release, which `/fake/trials-release-manifest` then serves in the
//! place of the release server's).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::World;
use crate::fake::http::{Request, Response};

/// The channel's name.
const CHANNEL: &str = "simulation";

pub struct TrialBuild {
    id: String,
    version: String,
    kind: String,
    platform: String,
    notes: String,
    manifest: String,
    file: Vec<u8>,
    /// The reason of a withdrawn one.
    withdrawn: Option<String>,
}

pub struct TrialWorld {
    /// The members' account ids.
    members: BTreeSet<String>,
    /// Who takes untested builds.
    untested: BTreeSet<String>,
    closed: bool,
    terms_accepted: bool,
    /// Oldest first.
    builds: Vec<TrialBuild>,
    /// The download addresses given: token and build id.
    links: BTreeMap<String, String>,
    release_manifest: Option<String>,
}

impl Default for TrialWorld {
    fn default() -> Self {
        Self {
            members: BTreeSet::new(),
            untested: BTreeSet::new(),
            closed: false,
            terms_accepted: true,
            builds: Vec::new(),
            links: BTreeMap::new(),
            release_manifest: None,
        }
    }
}

fn not_found() -> Response {
    Response::error(404, "not_found", "Not found.", None)
}

/// The SHA-256 in hex.
fn sha256(data: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, data)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl World {
    /// `/api/v1/app/channels/…` for the signed-in account `me`.
    pub(super) fn trials_api(&mut self, me: &str, request: &Request, parts: &[&str]) -> Response {
        let ["app", "channels", channel, rest @ ..] = parts else {
            return not_found();
        };
        if *channel != CHANNEL || !self.trials.members.contains(me) {
            return not_found();
        }
        if self.trials.closed {
            return Response::error(410, "channel_closed", "The channel is closed.", None);
        }
        if request.method == "POST" && matches!(rest, ["untested-consent"]) {
            self.trials.untested.insert(me.to_owned());
            return Response::json(200, &json!({"untested": true}));
        }
        if !self.trials.terms_accepted {
            return Response::error(
                403,
                "trial_terms",
                "Accept the trial terms first.",
                Some(json!({"page": "/account/trials"})),
            );
        }
        match (request.method.as_str(), rest) {
            ("GET", ["manifest"]) => self.trial_manifest(me, request),
            ("POST", ["builds", build, "files", platform, "link"]) => {
                self.trial_link(me, build, platform)
            }
            _ => not_found(),
        }
    }

    fn trial_manifest(&self, me: &str, request: &Request) -> Response {
        let asked = |name: &str| request.query.get(name).cloned().unwrap_or_default();
        let (platform, running) = (asked("platform"), asked("running"));
        let untested = self.trials.untested.contains(me);
        let newest = self.trials.builds.iter().rev().find(|build| {
            build.platform == platform
                && build.withdrawn.is_none()
                && (untested || build.kind != "untested")
        });
        let state = match self.trials.builds.iter().find(|b| b.version == running) {
            None => json!({"state": "unknown"}),
            Some(build) => match &build.withdrawn {
                Some(reason) => json!({"state": "withdrawn", "reason": reason}),
                None => json!({"state": "published"}),
            },
        };
        let build = newest.map(|build| {
            json!({"id": build.id, "version": build.version, "kind": build.kind, "commit": "",
                   "notes": build.notes, "platform": build.platform, "file_name": "trial",
                   "size": build.file.len(), "sha256": sha256(&build.file)})
        });
        Response::json(
            200,
            &json!({"build": build, "manifest": newest.map(|build| &build.manifest),
                    "running": state}),
        )
    }

    fn trial_link(&mut self, me: &str, id: &str, platform: &str) -> Response {
        let Some(build) = self
            .trials
            .builds
            .iter()
            .find(|build| build.id == id && build.platform == platform)
        else {
            return not_found();
        };
        if let Some(reason) = &build.withdrawn {
            return Response::error(
                410,
                "build_withdrawn",
                "The build was withdrawn.",
                Some(json!({"reason": reason})),
            );
        }
        if build.kind == "untested" && !self.trials.untested.contains(me) {
            return Response::error(403, "untested_consent", "An untested build.", None);
        }
        let (size, digest) = (build.file.len(), sha256(&build.file));
        let token = self.token("dl");
        self.trials.links.insert(token.clone(), id.to_owned());
        Response::json(
            201,
            &json!({"url": format!("{}/downloads/{token}", self.public_url),
                    "file_name": "trial", "size": size, "sha256": digest}),
        )
    }

    /// `/downloads/{token}`: the file's bytes, without a sign-in.
    pub(super) fn trial_download(&self, token: &str) -> Response {
        self.trials
            .links
            .get(token)
            .and_then(|id| self.trials.builds.iter().find(|build| &build.id == id))
            .filter(|build| build.withdrawn.is_none())
            .map_or_else(not_found, |build| Response::bytes(build.file.clone()))
    }

    /// The test script's controls (`/fake/trials-…`).
    pub(super) fn trials_control(&mut self, what: &str, body: &Value) -> Response {
        let text = |name: &str| body[name].as_str().unwrap_or("").to_owned();
        let done = || Response::json(200, &json!({}));
        match what {
            "trials-build" => {
                let file = match body["file"].as_str() {
                    Some(path) => match std::fs::read(path) {
                        Ok(data) => data,
                        Err(e) => {
                            return Response::error(400, "bad_request", &e.to_string(), None);
                        }
                    },
                    None => text("content").into_bytes(),
                };
                let id = self.id();
                self.trials.builds.push(TrialBuild {
                    id: id.clone(),
                    version: text("version"),
                    kind: text("kind"),
                    platform: text("platform"),
                    notes: text("notes"),
                    manifest: text("manifest"),
                    file,
                    withdrawn: None,
                });
                Response::json(200, &json!({"id": id}))
            }
            "trials-withdraw" => {
                let (version, reason) = (text("version"), text("reason"));
                for build in &mut self.trials.builds {
                    if build.version == version {
                        build.withdrawn = Some(reason.clone());
                    }
                }
                done()
            }
            "trials-member" => {
                let Some(id) = self.account_by_email(&text("as")).map(|a| a.id.clone()) else {
                    return Response::error(400, "bad_request", "no such account", None);
                };
                if body["member"].as_bool().unwrap_or(true) {
                    self.trials.members.insert(id);
                } else {
                    self.trials.members.remove(&id);
                }
                done()
            }
            "trials-close" => {
                self.trials.closed = body["closed"].as_bool().unwrap_or(true);
                done()
            }
            "trials-terms" => {
                self.trials.terms_accepted = body["accepted"].as_bool().unwrap_or(true);
                done()
            }
            "trials-release" => {
                self.trials.release_manifest = body["manifest"].as_str().map(str::to_owned);
                done()
            }
            "trials-release-manifest" => match &self.trials.release_manifest {
                Some(manifest) => Response::bytes(manifest.clone().into_bytes()),
                None => not_found(),
            },
            _ => Response::error(404, "not_found", "no such control", None),
        }
    }
}

/// The seeded world with Ada a member of the trial channel "simulation",
/// which has no build yet.
pub fn seeded_trials() -> World {
    let mut world = super::seeded();
    let ada = world.accounts[0].id.clone();
    world.trials.members.insert(ada);
    world
}
