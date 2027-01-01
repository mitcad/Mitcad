// SPDX-License-Identifier: MIT
//! MitCad Cloud projects (mitcad#1957): the third kind of project beside
//! Local and Cloud (git), kept by a hosted service with a REST API instead
//! of a git server. The API's contract is the service's OpenAPI document,
//! a copy of which is `api/openapi.yaml`; this crate is written against it.
//!
//! - **Sign-in** ([`auth`], [`session`]): OAuth 2.0's authorization code
//!   flow with PKCE and a loopback redirect; the access token stays in
//!   memory, the rotating refresh token goes to the application, which
//!   keeps it in the system keychain.
//! - **Working copies** ([`workcopy`]): a project's files the user can
//!   read, at their newest versions, in a folder laid out as any MitCad
//!   project, so the model's relative links and B-rep store work
//!   unchanged. A save is written locally at once and uploaded later
//!   (missing blobs first, then the version on the version it started
//!   from); offline saves wait; a lost race waits for the user's choice.
//! - **Edit locks** (`lock_*` commands): one editor per file, with
//!   requests and stale locks, through the service.
//! - **Rights** ([`rights`]): who has access and why; grants.
//! - **Live events** ([`events`]): the service's WebSocket on a thread of
//!   its own, polled by the application.
//! - **Feedback** ([`feedback`], mitcad#1961): Help › Send Feedback and the
//!   error reports sent to the service with private attachments, resumable
//!   uploads, an outbox for reports that wait, and the user's own reports.
//! - **The app as an identity** ([`identity`], mitcad-cloud#36): reports
//!   without an account, signed in with an Ed25519 key of this computer;
//!   notices of replies; the one-time web link to the service.
//! - **The community** ([`community`], mitcad#2335): the gallery's
//!   categories and licences, the search over the current publications, a
//!   publication's page and pictures, and the fork into the user's own
//!   projects (the Start page's Community row).
//! - **Community parts** ([`community_parts`], mitcad#2360): Insert from
//!   Community's fetch of a publication into this computer's cache of
//!   Community parts, by a fork that is reused, with its licence and
//!   attribution kept beside its designs.
//! - **Open from the Community** ([`community_open`], mitcad#2983): a
//!   publication fetched into the same cache to look at it read-only, with
//!   or without an account and without a fork.
//!
//! - **Spaces and reorganizing** ([`spaces`], mitcad#2336): the account's
//!   spaces with its plan and their storage, and a project or folder
//!   renamed, moved, made private or public, deleted, a folder made, from
//!   the Start page's groups.
//! - **The activity** ([`activity`], mitcad#2347): votes, comments, remixes,
//!   replies and followers of the account's own things, newest first, with
//!   the unread count and read marks (the Start page's MitCad Cloud card).
//! - **Publishing** ([`publish`], mitcad#2363): a project published in the
//!   gallery with the pictures the app made, and its public page with its
//!   publications (the Start page's project card).
//! - **Links** ([`link`], mitcad#2403): `mitcad://cloud/open` links read by a
//!   strict parser, and what such a link opens, from the configured service
//!   only.
//! - **Tutorial courses** ([`tutorial`], mitcad#2401): courses published in
//!   MitCad Cloud installed into the app's tutorial store from the
//!   service's package (its hash checked, unpacked only into the course's
//!   own folder), updated and removed as the service serves them; opened
//!   by `mitcad://cloud/tutorial` links.
//!
//! - **Settings sync** ([`settings`], mitcad#1959): the application's
//!   settings through sync profiles, only on a computer where the user
//!   turned it on: the catalogue that says what may be sent, the
//!   three-way merge by key, and the profiles, computers and live changes.
//!
//! The application and mitcad-cli use the JSON commands of [`api`]
//! (`core/model-api/src/reference/documents.md`, "MitCad Cloud"). The service's
//! address is configurable; nothing of the service's own code is here.
//! [`fake`] (the feature `fake-server`) is an in-process stand-in for the
//! service for tests.

pub mod activity;
pub mod api;
pub mod auth;
pub mod community;
pub mod community_parts;
pub mod error;
pub mod events;
pub mod feedback;
pub mod http;
pub mod identity;
pub mod link;
pub mod publish;
pub mod rights;
pub mod session;
pub mod spaces;
pub mod types;
pub mod workcopy;
// The stored files a design names, B-rep and 2D drafting (mitcad#6461).
mod stores;
// Which files go as files of a project (mitcad#6480).
mod project_files;
// Tutorial courses of MitCad Cloud (mitcad#2401).
pub mod tutorial;
// The Community library: its tree, catalogue, review states and versions
// sent and fetched (mitcad#2776).
pub mod libraries;
// The 3D views and size tables sent with a library (mitcad#8141).
mod library_views;
// Open from the Community: a publication read-only, without an account or a
// fork (mitcad#2983).
pub mod community_open;
// The application's settings through sync profiles (mitcad#1959).
pub mod settings;
// Votes on and reports of the Community library's components (mitcad#1962).
pub mod library_votes;
// A trial version's channel (mitcad#5973).
pub mod trials;
// The saved versions an interrupted move still has to upload (mitcad#6491).
pub mod history;
// Work that keeps something here, one at a time by its name (mitcad#6498).
mod turns;
// The piping libraries that the account may download (mitcad#7161).
pub mod piping;

#[cfg(any(test, feature = "fake-server"))]
pub mod fake;

#[cfg(test)]
mod tests;

pub use error::{CloudError, ErrorClass};
pub use http::Service;

/// Runs a JSON command (see [`api`]); the answer in JSON.
pub fn command(json: &str, control: Option<&mitcad_vcs::remote::Control>) -> String {
    api::run(json, control)
}
