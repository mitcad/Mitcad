// SPDX-License-Identifier: MIT
//! The fake service's state and its endpoints.

mod activity;
mod community;
mod feedback;
// The links' hand-overs to the web page (mitcad#2460).
mod handoffs;
mod identity;
mod spaces;
// Tutorial courses (mitcad#2401).
mod tutorials;
// The Community library (mitcad#2776).
mod libraries;
// Open from the Community without an account or a fork (mitcad#2983).
mod community_open;
// Projects with instructions for AI assistants (mitcad#6100).
mod instructions;
// Settings profiles (mitcad#1959).
mod sync;
// Trial versions' channel (mitcad#5973).
mod trials;
// What a project's files may be (mitcad#6461).
mod project_files;

pub use activity::seeded_activity;
pub use community::{seeded_community, seeded_links};
pub use feedback::seeded_feedback;
pub use instructions::seeded_instructions;
pub use libraries::{seeded_libraries, seeded_library_versions, seeded_subscriber_libraries};
pub use spaces::{seeded_groups, seeded_groups_pro};
pub use sync::{seeded_sync, seeded_sync_second};
pub use trials::seeded_trials;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mitcad_model::file::{empty_design, utc_text};
use serde_json::{Value, json};
use tungstenite::protocol::{Role as WsRole, WebSocket};
use tungstenite::{Message, Utf8Bytes};

use super::http::{Request, Response};
use crate::types::Role;
use crate::workcopy::sha256_hex;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub struct Account {
    pub id: String,
    pub email: String,
    pub name: String,
    pub personal_space: String,
    /// `ordinary`, or `installation` (made by the app's key,
    /// mitcad-cloud#36).
    pub kind: String,
}

pub struct Space {
    pub id: String,
    pub kind: String,
    pub name: String,
    /// Members' roles in an organisation's space (its Managers are its
    /// admins); a personal space's owner is its Manager.
    pub members: BTreeMap<String, Role>,
    pub limit: Option<u64>,
}

pub struct Res {
    pub id: String,
    /// `space`, `folder`, `project` or `file`.
    pub kind: String,
    pub name: String,
    pub space: String,
    pub parent: Option<String>,
    pub restricted: bool,
    /// A project's licence (an SPDX id).
    pub licence: Option<String>,
}

pub struct GrantRow {
    pub id: String,
    pub resource: String,
    pub account: String,
    pub role: Role,
}

pub struct VersionRow {
    pub id: String,
    pub number: u64,
    pub parent: Option<String>,
    pub content: (String, u64),
    pub refs: Vec<(String, u64)>,
    pub author: String,
    pub created: u64,
}

pub struct LockRow {
    pub holder: String,
    pub client: String,
    pub acquired: u64,
    pub renewed: u64,
    pub idle_seconds: u64,
    pub poll_seconds: u64,
}

pub struct RequestRow {
    pub id: String,
    pub requester: String,
    pub message: String,
    pub state: String,
    pub created: u64,
}

struct Code {
    account: String,
    challenge: String,
    redirect: String,
}

/// An event stream's sender, the resources it follows and its account.
type Listener = (Sender<Value>, Arc<Mutex<BTreeSet<String>>>, String);

/// The fake service's whole state.
pub struct World {
    pub accounts: Vec<Account>,
    pub spaces: Vec<Space>,
    pub resources: BTreeMap<String, Res>,
    pub grants: Vec<GrantRow>,
    pub versions: BTreeMap<String, Vec<VersionRow>>,
    /// (space, sha256) → bytes.
    pub blobs: BTreeMap<(String, String), Vec<u8>>,
    pub locks: BTreeMap<String, LockRow>,
    pub requests: BTreeMap<String, Vec<RequestRow>>,
    /// The account the next browser sign-in approves.
    pub sign_in_as: String,
    /// Connections are dropped without an answer (the test's offline).
    pub offline: bool,
    /// Offline, or the storage full, until then (a scenario's actions).
    pub offline_until: Option<std::time::Instant>,
    pub full_until: Option<std::time::Instant>,
    /// Edit locks' releases get no answer, and free nothing, until this is
    /// off again (`/fake/hold-releases`, mitcad#6469).
    pub hold_releases: bool,
    /// A design's new version is stored, but its upload gets no answer
    /// until this is off again (`/fake/hold-uploads`, mitcad#6484).
    pub hold_uploads: bool,
    /// Any other request is carried out, but its answer kept back, while
    /// its `METHOD path` holds this text (`/fake/hold-answers`,
    /// mitcad#6498).
    pub hold_answers: Option<String>,
    /// Access tokens live this long.
    pub access_seconds: u64,
    codes: BTreeMap<String, Code>,
    access: BTreeMap<String, (String, u64)>,
    /// Refresh token → (account, used).
    refresh: BTreeMap<String, (String, bool)>,
    /// Access and refresh tokens → the sign-in they come from (the
    /// service's token family), which a computer of settings sync is tied
    /// to.
    families: BTreeMap<String, String>,
    tickets: BTreeMap<String, String>,
    listeners: Vec<Listener>,
    next: u64,
    /// Requests seen, for tests (`METHOD path`).
    pub log: Vec<String>,
    /// What other accounts do in reaction to the user (a scenario, so
    /// that a test script without its own network steps meets them).
    pub rules: Vec<Rule>,
    /// Feedback and bug reports (mitcad#1961).
    pub feedback: feedback::FeedbackWorld,
    /// The service's own address (`FakeService` sets it), which the app's
    /// key signs (mitcad-cloud#36).
    pub public_url: String,
    /// The installed app as an identity (mitcad-cloud#36).
    pub identity: identity::IdentityWorld,
    /// The community's gallery and forks (mitcad#2335).
    pub community: community::CommunityWorld,
    /// The projects kept private (mitcad#2336).
    pub private: BTreeSet<String>,
    /// Projects' tags (mitcad-cloud#52) and designs' (mitcad-cloud#55),
    /// normalized as the service does.
    pub tags: BTreeMap<String, Vec<String>>,
    /// Projects' descriptions (mitcad-cloud#55): their pages' in the
    /// Community.
    pub descriptions: BTreeMap<String, String>,
    /// The accounts' plans ("pro"); an account not listed has the free
    /// "community" plan (mitcad#2336).
    pub plans: BTreeMap<String, String>,
    /// The accounts' activity feeds (mitcad#2347).
    pub activity: activity::ActivityWorld,
    /// The trial channel (mitcad#5973).
    pub trials: trials::TrialWorld,
    /// What was deleted, each delete with everything that went with it,
    /// until `restoreResource` takes it back (mitcad-cloud#48, mitcad#2386).
    pub trash: Vec<spaces::Trashed>,
    /// The paid tiers (Pro and up) are on. Off, as the service runs now,
    /// every account is on the free plan and a private project in a
    /// personal space is refused with 400 `always_public`; on, with 403
    /// `pro_required` without Pro (mitcad#2386).
    pub paid_tiers: bool,
    /// Tutorial courses (mitcad#2401, the service's mitcad-cloud#60).
    pub tutorials: tutorials::TutorialWorld,
    /// The links' hand-overs to the web page (mitcad#2460, the service's
    /// mitcad-cloud#63).
    pub handoffs: handoffs::HandoffWorld,
    /// The Community library: the curated tree, the libraries and their
    /// versions in review (mitcad#2776, the service's mitcad-cloud#89).
    pub libraries: libraries::LibraryWorld,
    /// Settings profiles and computers (mitcad#1959, the service's
    /// mitcad-cloud#10).
    pub sync: sync::SyncWorld,
}

/// What sets a rule off: an account's own `nth` version of a file (the
/// seeded ones not counted), or its lock request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Version { nth: usize },
    LockRequest,
}

/// What another account then does to the same file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Saves a version of its own.
    Save,
    /// Takes the edit lock (whoever held it loses it).
    TakeLock,
    /// Releases the lock it holds.
    Release,
    /// The service drops every connection for that many seconds.
    GoOffline { seconds: u64 },
    /// The storage is full for that many seconds.
    FillStorage { seconds: u64 },
}

#[derive(Debug, Clone)]
pub struct Rule {
    /// Whose action sets it off.
    pub by: String,
    pub on: Trigger,
    /// Who reacts.
    pub actor: String,
    pub then: Action,
    pub done: bool,
}

impl World {
    pub fn new() -> Self {
        Self {
            accounts: Vec::new(),
            spaces: Vec::new(),
            resources: BTreeMap::new(),
            grants: Vec::new(),
            versions: BTreeMap::new(),
            blobs: BTreeMap::new(),
            locks: BTreeMap::new(),
            requests: BTreeMap::new(),
            sign_in_as: String::new(),
            offline: false,
            offline_until: None,
            full_until: None,
            hold_releases: false,
            hold_uploads: false,
            hold_answers: None,
            access_seconds: 3600,
            codes: BTreeMap::new(),
            access: BTreeMap::new(),
            refresh: BTreeMap::new(),
            families: BTreeMap::new(),
            tickets: BTreeMap::new(),
            listeners: Vec::new(),
            next: 0,
            log: Vec::new(),
            rules: Vec::new(),
            feedback: feedback::FeedbackWorld::default(),
            public_url: String::new(),
            identity: identity::IdentityWorld::default(),
            community: community::CommunityWorld::default(),
            private: BTreeSet::new(),
            tags: BTreeMap::new(),
            descriptions: BTreeMap::new(),
            plans: BTreeMap::new(),
            activity: activity::ActivityWorld::default(),
            trials: trials::TrialWorld::default(),
            trash: Vec::new(),
            paid_tiers: false,
            tutorials: tutorials::TutorialWorld::default(),
            handoffs: handoffs::HandoffWorld::default(),
            libraries: libraries::LibraryWorld::default(),
            sync: sync::SyncWorld::default(),
        }
    }

    pub fn id(&mut self) -> String {
        self.next += 1;
        format!("00000000-0000-4000-8000-{:012x}", self.next)
    }

    fn token(&mut self, kind: &str) -> String {
        self.next += 1;
        format!("{kind}{:x}{}", self.next, crate::auth::random_text(12))
    }

    /// Adds an account with its personal space; returns its id.
    pub fn add_account(&mut self, email: &str, name: &str) -> String {
        let id = self.id();
        let space = self.id();
        self.accounts.push(Account {
            id: id.clone(),
            email: email.to_owned(),
            name: name.to_owned(),
            personal_space: space.clone(),
            kind: "ordinary".to_owned(),
        });
        self.spaces.push(Space {
            id: space.clone(),
            kind: "personal".to_owned(),
            name: name.to_owned(),
            members: BTreeMap::from([(id.clone(), Role::Manager)]),
            limit: None,
        });
        self.resources.insert(
            space.clone(),
            Res {
                id: space.clone(),
                kind: "space".to_owned(),
                name: name.to_owned(),
                space: space.clone(),
                parent: None,
                restricted: false,
                licence: None,
            },
        );
        if self.sign_in_as.is_empty() {
            self.sign_in_as = id.clone();
        }
        id
    }

    pub fn add_space(&mut self, name: &str, members: &[(&str, Role)]) -> String {
        let space = self.id();
        self.spaces.push(Space {
            id: space.clone(),
            kind: "organisation".to_owned(),
            name: name.to_owned(),
            members: members.iter().map(|(a, r)| ((*a).to_owned(), *r)).collect(),
            limit: None,
        });
        self.resources.insert(
            space.clone(),
            Res {
                id: space.clone(),
                kind: "space".to_owned(),
                name: name.to_owned(),
                space: space.clone(),
                parent: None,
                restricted: false,
                licence: None,
            },
        );
        space
    }

    pub fn add_resource(&mut self, parent: &str, kind: &str, name: &str) -> String {
        let id = self.id();
        let space = self.resources[parent].space.clone();
        self.resources.insert(
            id.clone(),
            Res {
                id: id.clone(),
                kind: kind.to_owned(),
                name: name.to_owned(),
                space,
                parent: Some(parent.to_owned()),
                restricted: false,
                licence: None,
            },
        );
        id
    }

    pub fn grant(&mut self, resource: &str, account: &str, role: Role) -> String {
        self.grants
            .retain(|g| !(g.resource == resource && g.account == account));
        let id = self.id();
        self.grants.push(GrantRow {
            id: id.clone(),
            resource: resource.to_owned(),
            account: account.to_owned(),
            role,
        });
        id
    }

    pub fn state_has_project(&self, name: &str) -> bool {
        self.resources
            .values()
            .any(|r| r.kind == "project" && r.name == name)
    }

    pub fn account_by_email(&self, email: &str) -> Option<&Account> {
        self.accounts
            .iter()
            .find(|a| a.email.eq_ignore_ascii_case(email))
    }

    fn account(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    fn name_of(&self, id: &str) -> String {
        self.account(id)
            .map_or_else(String::new, |a| a.name.clone())
    }

    /// Stores a version as `account` (no lock or base checked): a test's
    /// "someone else saved".
    pub fn put_version(
        &mut self,
        file: &str,
        account: &str,
        content: &[u8],
        refs: &[Vec<u8>],
    ) -> String {
        let space = self.resources[file].space.clone();
        let sha = sha256_hex(content);
        self.blobs
            .insert((space.clone(), sha.clone()), content.to_vec());
        let mut ref_list = Vec::new();
        for data in refs {
            let sha = sha256_hex(data);
            self.blobs
                .insert((space.clone(), sha.clone()), data.clone());
            ref_list.push((sha, data.len() as u64));
        }
        let id = self.id();
        let rows = self.versions.entry(file.to_owned()).or_default();
        let number = rows.last().map_or(1, |v| v.number + 1);
        let parent = rows.last().map(|v| v.id.clone());
        rows.push(VersionRow {
            id: id.clone(),
            number,
            parent,
            content: (sha, content.len() as u64),
            refs: ref_list,
            author: account.to_owned(),
            created: now(),
        });
        let project = self.resources[file].parent.clone();
        self.broadcast(
            json!({"type": "version.created", "resource_id": file, "project_id": project,
                              "version_id": id, "account_id": account, "at": utc_text(now())}),
        );
        id
    }

    /// Ancestors of a resource, itself first.
    fn chain(&self, id: &str) -> Vec<&Res> {
        let mut out = Vec::new();
        let mut at = self.resources.get(id);
        while let Some(res) = at {
            out.push(res);
            at = res.parent.as_ref().and_then(|p| self.resources.get(p));
        }
        out
    }

    /// The account's effective role: grants on the resource and its
    /// ancestors up to the nearest Restricted one, and its space role
    /// unless Restricted stops it (a space's Managers always reach).
    pub fn role(&self, account: &str, id: &str) -> Option<Role> {
        let chain = self.chain(id);
        let space = chain
            .first()
            .and_then(|r| self.spaces.iter().find(|s| s.id == r.space))?;
        let mut best = None;
        let mut restricted = false;
        for res in &chain {
            for grant in self
                .grants
                .iter()
                .filter(|g| g.resource == res.id && g.account == account)
            {
                best = best.max(Some(grant.role));
            }
            if res.restricted {
                restricted = true;
                break;
            }
        }
        if let Some(member) = space.members.get(account)
            && (!restricted || *member == Role::Manager)
        {
            best = best.max(Some(*member));
        }
        best
    }

    fn path(&self, id: &str) -> String {
        let mut names: Vec<&str> = self.chain(id).iter().map(|r| r.name.as_str()).collect();
        names.reverse();
        names.join("/")
    }

    /// Whether `account` sees `id` as someone else's: in a personal space
    /// that is not theirs, where the owner's folders are the owner's own
    /// (mitcad-cloud#52, mitcad#2336).
    fn outsider(&self, account: &str, id: &str) -> bool {
        let res = &self.resources[id];
        self.spaces
            .iter()
            .find(|s| s.id == res.space)
            .is_some_and(|s| s.kind == "personal" && s.members.get(account) != Some(&Role::Manager))
    }

    /// The path an outsider sees: from the project down, no folders.
    fn public_path(&self, id: &str) -> String {
        let mut names = Vec::new();
        let mut at = Some(id);
        while let Some(current) = at {
            let res = &self.resources[current];
            if res.kind == "folder" || res.kind == "space" {
                break;
            }
            names.push(res.name.as_str());
            if res.kind == "project" {
                break;
            }
            at = res.parent.as_deref();
        }
        names.reverse();
        names.join("/")
    }

    pub(crate) fn resource_json(&self, account: &str, id: &str) -> Value {
        let res = &self.resources[id];
        let role = self.role(account, id);
        if !role.is_some_and(Role::can_read) && res.kind != "space" {
            return json!({"id": res.id, "kind": res.kind, "name": res.name, "access": null});
        }
        // Someone else's personal space: its folders are never shown, a
        // project sits at the space's top and its path starts at it.
        if self.outsider(account, id) && res.kind != "space" {
            if res.kind == "folder" {
                return json!({"id": res.id, "kind": res.kind, "name": res.name, "access": null});
            }
            let parent = if res.kind == "project" {
                Some(res.space.clone())
            } else {
                res.parent.clone()
            };
            return json!({"id": res.id, "kind": res.kind, "name": res.name, "space_id": res.space,
                   "parent_id": parent, "path": self.public_path(id), "restricted": res.restricted,
                   "access": role, "head_version_id": self.versions.get(id).and_then(|v| v.last()).map(|v| v.id.clone()),
                   "licence": res.licence, "private": self.private.contains(id),
                   "tags": self.tags.get(id).cloned().unwrap_or_default(),
                   "description": self.descriptions.get(id).cloned().unwrap_or_default()});
        }
        json!({"id": res.id, "kind": res.kind, "name": res.name, "space_id": res.space,
               "parent_id": res.parent, "path": self.path(id), "restricted": res.restricted,
               "access": role, "head_version_id": self.versions.get(id).and_then(|v| v.last()).map(|v| v.id.clone()),
               "licence": res.licence, "private": self.private.contains(id),
               "tags": self.tags.get(id).cloned().unwrap_or_default(),
               "description": self.descriptions.get(id).cloned().unwrap_or_default()})
    }

    fn version_json(&self, file: &str, v: &VersionRow) -> Value {
        let refs: Vec<Value> = v
            .refs
            .iter()
            .map(|(s, n)| json!({"sha256": s, "size": n}))
            .collect();
        let size = v.content.1 + v.refs.iter().map(|(_, n)| n).sum::<u64>();
        json!({"id": v.id, "file_id": file, "number": v.number, "parent_version_id": v.parent,
               "content": {"sha256": v.content.0, "size": v.content.1}, "blob_refs": refs,
               "size_bytes": size, "message": "", "author_id": v.author,
               "author_name": self.name_of(&v.author), "created_at": utc_text(v.created)})
    }

    fn lock_json(&self, file: &str) -> Value {
        let lock = self.locks.get(file).map(|l| {
            json!({"file_id": file, "holder_id": l.holder, "holder_name": self.name_of(&l.holder),
                   "client": l.client, "state": "active", "acquired_at": utc_text(l.acquired),
                   "renewed_at": utc_text(l.renewed), "idle_seconds": l.idle_seconds,
                   "poll_seconds": l.poll_seconds,
                   "stale_at": utc_text(l.renewed + l.idle_seconds + 2 * l.poll_seconds)})
        });
        let requests: Vec<Value> = self
            .requests
            .get(file)
            .into_iter()
            .flatten()
            .map(|r| {
                json!({"id": r.id, "file_id": file, "requester_id": r.requester,
                       "requester_name": self.name_of(&r.requester), "message": r.message,
                       "state": r.state, "created_at": utc_text(r.created),
                       "renewed_at": utc_text(r.created)})
            })
            .collect();
        json!({"file_id": file, "lock": lock, "requests": requests})
    }

    fn broadcast(&mut self, event: Value) {
        let resource = event["resource_id"].as_str().unwrap_or("").to_owned();
        let project = event["project_id"].as_str().unwrap_or("").to_owned();
        self.listeners.retain(|(sender, followed, _)| {
            let followed = followed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if followed.contains(&resource) || followed.contains(&project) {
                sender.send(event.clone()).is_ok()
            } else {
                true
            }
        });
    }

    /// Whether an event stream follows `id`: a test waits for it before the
    /// change its stream is to tell of.
    pub fn follows(&self, id: &str) -> bool {
        self.listeners.iter().any(|(_, followed, _)| {
            followed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .contains(id)
        })
    }

    /// An event to every stream of `account`, whatever they follow
    /// (`notification.created`, mitcad#2347).
    fn notify_account(&mut self, account: &str, event: Value) {
        self.listeners
            .retain(|(sender, _, owner)| owner != account || sender.send(event.clone()).is_ok());
    }

    fn lock_event(&mut self, kind: &str, file: &str, account: &str) {
        let project = self.resources.get(file).and_then(|r| r.parent.clone());
        let state = self.lock_json(file);
        self.broadcast(
            json!({"type": kind, "resource_id": file, "project_id": project,
                              "account_id": account, "at": utc_text(now()), "lock": state}),
        );
    }

    /// Whether connections are dropped now.
    pub fn is_offline(&self) -> bool {
        self.offline
            || self
                .offline_until
                .is_some_and(|until| std::time::Instant::now() < until)
    }

    /// A space's storage limit now (0 while a scenario fills it).
    fn limit_of(&self, space: &str) -> Option<u64> {
        if self
            .full_until
            .is_some_and(|until| std::time::Instant::now() < until)
        {
            return Some(0);
        }
        self.spaces
            .iter()
            .find(|s| s.id == space)
            .and_then(|s| s.limit)
    }

    fn used(&self, space: &str) -> u64 {
        self.blobs
            .iter()
            .filter(|((s, _), _)| s == space)
            .map(|(_, data)| data.len() as u64)
            .sum()
    }

    fn caller(&self, request: &Request) -> Option<String> {
        let token = request.bearer()?;
        let (account, expires) = self.access.get(token)?;
        (*expires > now()).then(|| account.clone())
    }

    /// Answers one request.
    pub fn route(&mut self, request: &Request) -> Response {
        self.log
            .push(format!("{} {}", request.method, request.path));
        if let Some(rest) = request.path.strip_prefix("/fake/") {
            return self.control(rest, request);
        }
        // The app's one-time web link lands on this page (mitcad-cloud#36).
        if request.path == "/auth/app-link" {
            return self.app_link_page();
        }
        // A trial build's file (mitcad#5973).
        if let Some(token) = request.path.strip_prefix("/downloads/") {
            return self.trial_download(token);
        }
        let Some(path) = request.path.strip_prefix("/api/v1/") else {
            return Response::error(404, "not_found", "Not found.", None);
        };
        let parts: Vec<String> = path.split('/').map(str::to_owned).collect();
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        match (request.method.as_str(), parts.as_slice()) {
            ("GET", ["oauth", "authorize"]) => return self.authorize(request),
            ("POST", ["oauth", "token"]) => return self.token_endpoint(request),
            ("POST", ["oauth", "revoke"]) => {
                if let Some(token) = request.form().get("token") {
                    self.refresh.remove(token);
                }
                return Response::empty(200);
            }
            _ => {}
        }
        if let Some(response) = self.identity_auth(request, &parts) {
            return response;
        }
        // The community's gallery is public (mitcad#2335).
        if let Some(response) = self.community_public(request, &parts) {
            return response;
        }
        // Tutorial courses (mitcad#2401): the course public, its package an
        // account's download.
        if let Some(response) = self.tutorials_api(request, &parts) {
            return response;
        }
        // The links' hand-overs (mitcad#2460): no sign-in.
        if let Some(response) = self.handoffs_api(request, &parts) {
            return response;
        }
        // The Community library's tree, catalogue and pages are public
        // (mitcad#2776).
        if let Some(response) = self.libraries_public(request, &parts) {
            return response;
        }
        if let Some(response) = self.public_feedback_policy(request, &parts) {
            return response;
        }
        let Some(me) = self.caller(request) else {
            return Response::error(401, "unauthorized", "Sign in to MitCad Cloud.", None);
        };
        // The activity is an account's own (mitcad#2347): the app's own
        // identity is told it has no account.
        if self.limited_token(request) && parts.first() == Some(&"activity") {
            return Response::error(
                403,
                "no_account",
                "Sign in with a MitCad Cloud account for this.",
                None,
            );
        }
        // A key sign-in's token: feedback, comments and the account only.
        if self.limited_token(request) && !Self::in_installation_scope(&parts) {
            return Response::error(
                403,
                "insufficient_scope",
                "Sign in on the web for this.",
                None,
            );
        }
        self.api(&me, request, &parts)
    }

    fn authorize(&mut self, request: &Request) -> Response {
        let q = &request.query;
        let redirect = q.get("redirect_uri").cloned().unwrap_or_default();
        let loopback =
            redirect.starts_with("http://127.0.0.1:") || redirect.starts_with("http://[::1]:");
        if q.get("client_id").map(String::as_str) != Some("mitcad-app")
            || !loopback
            || q.get("code_challenge_method").map(String::as_str) != Some("S256")
            || q.get("response_type").map(String::as_str) != Some("code")
        {
            return Response::error(400, "bad_request", "Not a valid sign-in request.", None);
        }
        let code = self.token("code");
        self.codes.insert(
            code.clone(),
            Code {
                account: self.sign_in_as.clone(),
                challenge: q.get("code_challenge").cloned().unwrap_or_default(),
                redirect: redirect.clone(),
            },
        );
        let state = q.get("state").cloned().unwrap_or_default();
        Response::redirect(&format!(
            "{redirect}?code={code}&state={}",
            crate::http::encode(&state)
        ))
    }

    fn issue(&mut self, account: &str, family: Option<String>) -> Response {
        let access = self.token("at");
        let refresh = self.token("rt");
        let family = family.unwrap_or_else(|| self.token("family"));
        self.families.insert(access.clone(), family.clone());
        self.families.insert(refresh.clone(), family);
        self.access.insert(
            access.clone(),
            (account.to_owned(), now() + self.access_seconds),
        );
        self.refresh
            .insert(refresh.clone(), (account.to_owned(), false));
        Response::json(
            200,
            &json!({"access_token": access, "token_type": "Bearer", "expires_in": self.access_seconds,
                    "refresh_token": refresh, "scope": "read write manage"}),
        )
    }

    fn token_endpoint(&mut self, request: &Request) -> Response {
        let form = request.form();
        let invalid = || Response::json(400, &json!({"error": "invalid_grant"}));
        match form.get("grant_type").map(String::as_str) {
            Some("authorization_code") => {
                let Some(code) = form.get("code").and_then(|c| self.codes.remove(c)) else {
                    return invalid();
                };
                let verifier = form.get("code_verifier").cloned().unwrap_or_default();
                if crate::auth::challenge(&verifier) != code.challenge
                    || form.get("redirect_uri") != Some(&code.redirect)
                {
                    return invalid();
                }
                self.issue(&code.account, None)
            }
            Some("refresh_token") => {
                let token = form.get("refresh_token").cloned().unwrap_or_default();
                match self.refresh.get_mut(&token) {
                    Some((account, used)) if !*used => {
                        *used = true;
                        let account = account.clone();
                        let family = self.families.get(&token).cloned();
                        self.issue(&account, family)
                    }
                    Some((account, _)) => {
                        // Reuse revokes the chain (here: every token of
                        // the account).
                        let account = account.clone();
                        self.refresh.retain(|_, (a, _)| *a != account);
                        invalid()
                    }
                    None => invalid(),
                }
            }
            _ => invalid(),
        }
    }

    /// Ends every access token now (a test's "the access token expired").
    pub fn expire_access_tokens(&mut self) {
        self.access.clear();
    }

    /// Revokes every sign-in (a test's "the sign-in was revoked").
    pub fn revoke_all(&mut self) {
        self.access.clear();
        self.refresh.clear();
    }

    fn api(&mut self, me: &str, request: &Request, parts: &[&str]) -> Response {
        let not_found = || {
            Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            )
        };
        let forbidden = || {
            Response::error(
                403,
                "forbidden",
                "You do not have the right for this.",
                None,
            )
        };
        let body = request.json();
        match (request.method.as_str(), parts) {
            ("GET", ["account"]) => {
                if self.account(me).is_none() {
                    return not_found();
                }
                Response::json(200, &self.account_json(me, self.limited_token(request)))
            }
            ("GET", ["spaces"]) => {
                let list: Vec<Value> = self
                    .spaces
                    .iter()
                    .filter(|s| s.members.contains_key(me))
                    .map(|s| {
                        json!({"id": s.id, "kind": s.kind, "name": s.name, "root_id": s.id, "folders": true,
                                     "role": s.members.get(me)})
                    })
                    .collect();
                Response::json(200, &json!(list))
            }
            ("GET", ["spaces", space, "usage"]) => {
                let Some(s) = self
                    .spaces
                    .iter()
                    .find(|s| s.id == *space && s.members.contains_key(me))
                else {
                    return not_found();
                };
                Response::json(
                    200,
                    &json!({"used_bytes": self.used(space), "limit_bytes": s.limit, "blob_count": 0}),
                )
            }
            ("GET", ["shared"]) => {
                let mine: BTreeSet<&str> = self
                    .spaces
                    .iter()
                    .filter(|s| s.members.contains_key(me))
                    .map(|s| s.id.as_str())
                    .collect();
                let ids: Vec<String> = self
                    .grants
                    .iter()
                    .filter(|g| g.account == me)
                    .filter(|g| {
                        self.resources
                            .get(&g.resource)
                            .is_some_and(|r| !mine.contains(r.space.as_str()))
                    })
                    .map(|g| g.resource.clone())
                    .collect();
                let list: Vec<Value> = ids.iter().map(|id| self.resource_json(me, id)).collect();
                Response::json(200, &json!(list))
            }
            ("POST", ["resources"]) => {
                let parent = body["parent_id"].as_str().unwrap_or("").to_owned();
                let kind = body["kind"].as_str().unwrap_or("").to_owned();
                let name = body["name"].as_str().unwrap_or("").to_owned();
                if !self.resources.contains_key(&parent)
                    || !self.role(me, &parent).is_some_and(Role::can_read)
                {
                    return not_found();
                }
                if !self.role(me, &parent).is_some_and(Role::can_edit) {
                    return forbidden();
                }
                let parent_kind = self.resources[&parent].kind.clone();
                let allowed = match kind.as_str() {
                    "folder" | "project" => parent_kind == "space" || parent_kind == "folder",
                    "file" => parent_kind == "project",
                    _ => false,
                };
                if !allowed || name.is_empty() {
                    return Response::error(400, "bad_request", "That cannot be made there.", None);
                }
                if kind == "file"
                    && let Some(refused) = self.project_file_refused(&parent, &name)
                {
                    return refused;
                }
                if self
                    .resources
                    .values()
                    .any(|r| r.parent.as_deref() == Some(&parent) && r.name == name)
                {
                    return Response::error(409, "name_taken", "The name is taken.", None);
                }
                // The service's accepted licences (SPDX ids, exact spelling).
                const LICENCES: [&str; 10] = [
                    "CC0-1.0",
                    "CC-BY-4.0",
                    "CC-BY-SA-4.0",
                    "CC-BY-NC-4.0",
                    "CC-BY-NC-SA-4.0",
                    "MIT",
                    "Apache-2.0",
                    "CERN-OHL-P-2.0",
                    "CERN-OHL-W-2.0",
                    "CERN-OHL-S-2.0",
                ];
                if let Some(licence) = body["licence"].as_str()
                    && !LICENCES.contains(&licence)
                {
                    return Response::error(
                        400,
                        "unknown_licence",
                        "MitCad Cloud does not take that license.",
                        None,
                    );
                }
                // A private project (mitcad#2336): Pro in a personal space,
                // never while the paid tiers are off (mitcad#2386).
                let private = kind == "project" && body["private"].as_bool() == Some(true);
                if private && let Some(refused) = self.private_refused(me, &parent) {
                    return refused;
                }
                let id = self.add_resource(&parent, &kind, &name);
                if kind == "project" {
                    let licence = body["licence"].as_str().map(str::to_owned);
                    self.resources.get_mut(&id).expect("added").licence = licence;
                }
                if private {
                    self.private.insert(id.clone());
                }
                Response::json(201, &self.resource_json(me, &id))
            }
            ("GET", ["resources", id]) => {
                if !self.resources.contains_key(*id) || self.role(me, id).is_none() {
                    return not_found();
                }
                Response::json(200, &self.resource_json(me, id))
            }
            ("GET", ["resources", id, "children"]) => {
                if !self.resources.contains_key(*id)
                    || !self.role(me, id).is_some_and(Role::can_read)
                {
                    return not_found();
                }
                // A Restricted entry the caller cannot read is hidden;
                // others it cannot read are listed with `access: null`.
                let children: Vec<String> = self
                    .resources
                    .values()
                    .filter(|r| r.parent.as_deref() == Some(*id))
                    .filter(|r| !r.restricted || self.role(me, &r.id).is_some_and(Role::can_read))
                    .map(|r| r.id.clone())
                    .collect();
                let items: Vec<Value> =
                    children.iter().map(|c| self.resource_json(me, c)).collect();
                Response::json(200, &json!({"items": items, "next_cursor": null}))
            }
            ("GET", ["resources", id, "access"]) => {
                if !self.resources.contains_key(*id)
                    || !self.role(me, id).is_some_and(Role::can_read)
                {
                    return not_found();
                }
                let mut entries = Vec::new();
                for account in &self.accounts {
                    let Some(role) = self.role(&account.id, id) else {
                        continue;
                    };
                    let mut reasons = Vec::new();
                    for res in self.chain(id) {
                        for g in self
                            .grants
                            .iter()
                            .filter(|g| g.resource == res.id && g.account == account.id)
                        {
                            reasons.push(json!({"kind": "grant", "role": g.role, "grant_id": g.id,
                                "resource_id": res.id, "resource_name": res.name, "inherited": res.id != *id}));
                        }
                        if res.restricted {
                            break;
                        }
                    }
                    let space = &self.resources[*id].space;
                    if let Some(member) = self
                        .spaces
                        .iter()
                        .find(|s| s.id == *space)
                        .and_then(|s| s.members.get(&account.id))
                    {
                        reasons.push(json!({"kind": if *member == Role::Manager { "organisation_admin" } else { "grant" },
                            "role": member, "resource_id": space, "resource_name": self.resources[space].name,
                            "inherited": true}));
                    }
                    entries.push(json!({"subject_kind": "account", "subject_id": account.id,
                        "subject_name": account.name, "role": role, "reasons": reasons}));
                }
                let restricted_at = self
                    .chain(id)
                    .iter()
                    .find(|r| r.restricted)
                    .map(|r| r.id.clone());
                Response::json(
                    200,
                    &json!({"resource_id": id, "restricted_at": restricted_at, "entries": entries}),
                )
            }
            ("GET", ["resources", id, "grants"]) => {
                if !self.resources.contains_key(*id)
                    || !self.role(me, id).is_some_and(Role::can_read)
                {
                    return not_found();
                }
                let list: Vec<Value> = self
                    .grants
                    .iter()
                    .filter(|g| g.resource == *id)
                    .map(|g| json!({"id": g.id, "resource_id": g.resource, "subject_kind": "account",
                        "subject_id": g.account, "subject_name": self.name_of(&g.account), "role": g.role,
                        "created_at": utc_text(0)}))
                    .collect();
                Response::json(200, &json!(list))
            }
            ("POST", ["resources", id, "grants"]) => {
                if !self.resources.contains_key(*id)
                    || !self.role(me, id).is_some_and(Role::can_read)
                {
                    return not_found();
                }
                if !self.role(me, id).is_some_and(Role::can_manage) {
                    return forbidden();
                }
                // A personal space's folder is only a place, its owner's
                // own: it takes no grants (mitcad-cloud#52, mitcad#2386).
                if self.own_folder(id) {
                    return Self::own_folder_refused();
                }
                let Some(account) = body["subject_email"]
                    .as_str()
                    .and_then(|e| self.account_by_email(e))
                    .map(|a| a.id.clone())
                else {
                    return Response::error(
                        400,
                        "bad_request",
                        "No account has that e-mail address.",
                        None,
                    );
                };
                let Ok(role) = serde_json::from_value::<Role>(body["role"].clone()) else {
                    return Response::error(400, "bad_request", "Not a role.", None);
                };
                let grant = self.grant(id, &account, role);
                Response::json(
                    201,
                    &json!({"id": grant, "resource_id": id, "subject_kind": "account",
                    "subject_id": account, "subject_name": self.name_of(&account), "role": role,
                    "created_at": utc_text(now())}),
                )
            }
            ("DELETE", ["grants", grant]) => {
                let Some(row) = self.grants.iter().find(|g| g.id == *grant) else {
                    return not_found();
                };
                if !self
                    .role(me, &row.resource.clone())
                    .is_some_and(Role::can_manage)
                {
                    return forbidden();
                }
                self.grants.retain(|g| g.id != *grant);
                Response::empty(204)
            }
            ("GET", ["files", file, "versions"]) => {
                if !self.is_file(file) || !self.role(me, file).is_some_and(Role::can_read) {
                    return not_found();
                }
                let limit: usize = request
                    .query
                    .get("limit")
                    .and_then(|l| l.parse().ok())
                    .unwrap_or(100);
                let items: Vec<Value> = self
                    .versions
                    .get(*file)
                    .into_iter()
                    .flatten()
                    .rev()
                    .take(limit)
                    .map(|v| self.version_json(file, v))
                    .collect();
                Response::json(200, &json!({"items": items, "next_cursor": null}))
            }
            ("POST", ["files", file, "versions"]) => self.create_version(me, file, &body),
            ("GET", ["files", file, "versions", version]) => {
                if !self.is_file(file) || !self.role(me, file).is_some_and(Role::can_read) {
                    return not_found();
                }
                match self
                    .versions
                    .get(*file)
                    .and_then(|v| v.iter().find(|v| v.id == *version))
                {
                    Some(v) => Response::json(200, &self.version_json(file, v)),
                    None => not_found(),
                }
            }
            ("GET", ["files", file, "versions", version, "blobs", sha]) => {
                if !self.is_file(file) || !self.role(me, file).is_some_and(Role::can_read) {
                    return not_found();
                }
                let Some(v) = self
                    .versions
                    .get(*file)
                    .and_then(|v| v.iter().find(|v| v.id == *version))
                else {
                    return not_found();
                };
                if v.content.0 != *sha && !v.refs.iter().any(|(s, _)| s == sha) {
                    return not_found();
                }
                let space = self.resources[*file].space.clone();
                match self.blobs.get(&(space, (*sha).to_owned())) {
                    Some(data) => Response::bytes(data.clone()),
                    None => not_found(),
                }
            }
            ("POST", ["spaces", space, "blobs", "missing"]) => {
                if !self.spaces.iter().any(|s| s.id == *space) {
                    return not_found();
                }
                let wanted: Vec<(String, u64)> = body["blobs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|b| Some((b["sha256"].as_str()?.to_owned(), b["size"].as_u64()?)))
                    .collect();
                let missing: Vec<&(String, u64)> = wanted
                    .iter()
                    .filter(|(sha, _)| {
                        !self.blobs.contains_key(&((*space).to_owned(), sha.clone()))
                    })
                    .collect();
                let new_bytes: u64 = missing.iter().map(|(_, n)| n).sum();
                if let Some(limit) = self.limit_of(space)
                    && self.used(space) + new_bytes > limit
                {
                    return Response::error(
                        413,
                        "quota_exceeded",
                        "The storage is full.",
                        Some(json!({"limit_bytes": limit, "used_bytes": self.used(space)})),
                    );
                }
                let list: Vec<Value> = missing
                    .iter()
                    .map(|(s, n)| json!({"sha256": s, "size": n}))
                    .collect();
                Response::json(200, &json!({"upload_mode": "api", "missing": list}))
            }
            ("PUT", ["spaces", space, "blobs", sha]) => {
                if !self.spaces.iter().any(|s| s.id == *space) {
                    return not_found();
                }
                if sha256_hex(&request.body) != *sha {
                    return Response::error(
                        400,
                        "hash_mismatch",
                        "The data does not match its hash.",
                        None,
                    );
                }
                if let Some(limit) = self.limit_of(space)
                    && self.used(space) + request.body.len() as u64 > limit
                {
                    return Response::error(413, "quota_exceeded", "The storage is full.", None);
                }
                self.blobs.insert(
                    ((*space).to_owned(), (*sha).to_owned()),
                    request.body.clone(),
                );
                Response::json(201, &json!({"sha256": sha, "size": request.body.len()}))
            }
            ("GET", ["files", file, "lock"]) => {
                if !self.is_file(file) || !self.role(me, file).is_some_and(Role::can_read) {
                    return not_found();
                }
                Response::json(200, &self.lock_json(file))
            }
            ("POST", ["files", file, "lock"]) => {
                if !self.is_file(file) || !self.role(me, file).is_some_and(Role::can_read) {
                    return not_found();
                }
                if !self.role(me, file).is_some_and(Role::can_edit) {
                    return forbidden();
                }
                self.acquire(me, file, body["client"].as_str().unwrap_or(""))
            }
            ("DELETE", ["files", file, "lock"]) => {
                if !self.is_file(file) || !self.role(me, file).is_some_and(Role::can_read) {
                    return not_found();
                }
                let force = request.query.get("force").is_some_and(|f| f == "true");
                let Some(lock) = self.locks.get(*file) else {
                    return Response::json(200, &self.lock_json(file));
                };
                if lock.holder != me
                    && !(force && self.role(me, file).is_some_and(Role::can_manage))
                {
                    return forbidden();
                }
                self.locks.remove(*file);
                if let Some(to) = request.query.get("hand_to") {
                    let t = now();
                    self.locks.insert(
                        (*file).to_owned(),
                        LockRow {
                            holder: to.clone(),
                            client: String::new(),
                            acquired: t,
                            renewed: t,
                            idle_seconds: 600,
                            poll_seconds: 30,
                        },
                    );
                    if let Some(list) = self.requests.get_mut(*file) {
                        list.retain(|r| r.requester != *to);
                    }
                }
                self.lock_event("lock.released", file, me);
                Response::json(200, &self.lock_json(file))
            }
            ("POST", ["files", file, "lock", "requests"]) => {
                if !self.is_file(file) || !self.role(me, file).is_some_and(Role::can_read) {
                    return not_found();
                }
                if !self.role(me, file).is_some_and(Role::can_edit) {
                    return forbidden();
                }
                self.request_lock(file, me, body["message"].as_str().unwrap_or(""));
                Response::json(200, &self.lock_json(file))
            }
            ("PATCH", ["files", file, "lock", "requests", request_id]) => {
                if !self.locks.get(*file).is_some_and(|l| l.holder == me) {
                    return forbidden();
                }
                let answer = body["answer"].as_str().unwrap_or("").to_owned();
                let Some(row) = self
                    .requests
                    .get_mut(*file)
                    .and_then(|l| l.iter_mut().find(|r| r.id == *request_id))
                else {
                    return not_found();
                };
                row.state = answer;
                self.lock_event("lock.answered", file, me);
                Response::json(200, &self.lock_json(file))
            }
            ("DELETE", ["files", file, "lock", "requests", request_id]) => {
                if let Some(list) = self.requests.get_mut(*file) {
                    list.retain(|r| !(r.id == *request_id && r.requester == me));
                }
                Response::empty(204)
            }
            ("POST", ["events", "ticket"]) => {
                let ticket = self.token("tk");
                self.tickets.insert(ticket.clone(), me.to_owned());
                Response::json(
                    201,
                    &json!({"ticket": ticket, "expires_at": utc_text(now() + 60)}),
                )
            }
            // Feedback and bug reports (mitcad#1961).
            (_, ["feedback", ..] | ["uploads", ..]) => self.feedback_api(me, request, parts),
            ("POST", ["publications", reference, "fork"]) => {
                self.fork_publication(me, reference, &body)
            }
            // A draft's fork (forkProject, mitcad#2360).
            ("POST", ["projects", project, "fork"]) => self.fork_project(me, project, &body),
            // Publishing a project (mitcad#2363).
            ("POST", ["projects", project, "publications"]) => {
                self.create_publication(me, project, &body)
            }
            (_, ["notifications", ..] | ["account", "web-link"]) => {
                self.identity_api(me, request, parts)
            }
            // Reorganizing and the plan (mitcad#2336); the trash's restore
            // (mitcad#2386).
            ("PATCH" | "DELETE", ["resources", _])
            | ("GET", ["usage"])
            | ("POST", ["resources", _, "restore"]) => self.spaces_api(me, request, parts),
            // The account's activity (mitcad#2347).
            (_, ["activity", ..]) => self.activity_api(me, request, parts),
            // Settings profiles (mitcad#1959).
            (_, ["sync", ..]) => self.sync_api(me, request, parts),
            // A trial version's channel (mitcad#5973).
            (_, ["app", "channels", ..]) => self.trials_api(me, request, parts),
            // A library sent to the Community library, and the account's
            // libraries (mitcad#2776).
            ("POST", ["projects", project, "library-versions"]) => {
                self.publish_library_version(me, project, &body)
            }
            ("GET", ["account", "libraries"]) => self.my_libraries(me),
            // A vote on a component (mitcad#1962).
            ("PUT", ["libraries", key, "components", component, "vote"]) => {
                self.vote_component(me, key, component, &body)
            }
            // Its subscription to MitCad's libraries (mitcad#6093).
            ("GET", ["account", "subscription"]) => self.account_subscription(me),
            _ => not_found(),
        }
    }

    fn is_file(&self, id: &str) -> bool {
        self.resources.get(id).is_some_and(|r| r.kind == "file")
    }

    fn acquire(&mut self, me: &str, file: &str, client: &str) -> Response {
        let t = now();
        if let Some(lock) = self.locks.get(file) {
            let stale = lock.renewed + lock.idle_seconds + 2 * lock.poll_seconds < t;
            if lock.holder != me && !stale {
                return Response::error(
                    409,
                    "locked",
                    "Someone else is editing it.",
                    Some(self.lock_json(file)),
                );
            }
        }
        let renewing = self.locks.get(file).is_some_and(|l| l.holder == me);
        let acquired = if renewing {
            self.locks[file].acquired
        } else {
            t
        };
        self.locks.insert(
            file.to_owned(),
            LockRow {
                holder: me.to_owned(),
                client: client.to_owned(),
                acquired,
                renewed: t,
                idle_seconds: 600,
                poll_seconds: 30,
            },
        );
        if let Some(list) = self.requests.get_mut(file) {
            list.retain(|r| r.requester != me);
        }
        self.lock_event(
            if renewing {
                "lock.renewed"
            } else {
                "lock.acquired"
            },
            file,
            me,
        );
        Response::json(200, &self.lock_json(file))
    }

    /// Runs the rules `by`'s action on `file` sets off, once each.
    fn react(&mut self, by: &str, file: &str, happened: Trigger) {
        let due: Vec<(String, Action)> = self
            .rules
            .iter_mut()
            .filter(|rule| !rule.done && rule.by == by && rule.on == happened)
            .map(|rule| {
                rule.done = true;
                (rule.actor.clone(), rule.then)
            })
            .collect();
        for (actor, action) in due {
            match action {
                Action::Save => {
                    let content = empty_design();
                    self.put_version(file, &actor, content.as_bytes(), &[]);
                }
                Action::TakeLock => {
                    self.locks.remove(file);
                    self.take_lock(file, &actor);
                }
                Action::Release => self.release(file),
                Action::GoOffline { seconds } => {
                    self.offline_until =
                        Some(std::time::Instant::now() + Duration::from_secs(seconds));
                }
                Action::FillStorage { seconds } => {
                    self.full_until =
                        Some(std::time::Instant::now() + Duration::from_secs(seconds));
                }
            }
        }
    }

    /// Takes a lock as `account` (a test's "someone else is editing").
    pub fn take_lock(&mut self, file: &str, account: &str) {
        let _ = self.acquire(account, file, "another computer");
    }

    /// Asks the holder of a lock for it as `account` (Ask to Edit).
    pub fn request_lock(&mut self, file: &str, account: &str, message: &str) {
        let id = self.id();
        let list = self.requests.entry(file.to_owned()).or_default();
        list.retain(|r| r.requester != account);
        list.push(RequestRow {
            id,
            requester: account.to_owned(),
            message: message.to_owned(),
            state: "sent".to_owned(),
            created: now(),
        });
        self.lock_event("lock.requested", file, account);
        self.react(account, file, Trigger::LockRequest);
    }

    pub fn release(&mut self, file: &str) {
        if let Some(lock) = self.locks.remove(file) {
            self.lock_event("lock.released", file, &lock.holder);
        }
    }

    /// Whether the answer to this request is kept back
    /// ([`World::hold_uploads`], [`World::hold_answers`]).
    pub fn holds_answer(&self, method: &str, path: &str) -> bool {
        self.holds_upload(method, path)
            || (!path.starts_with("/fake/")
                && self
                    .hold_answers
                    .as_deref()
                    .is_some_and(|held| format!("{method} {path}").contains(held)))
    }

    /// A new version of a design, not of the project's own files (its
    /// picture goes before each design).
    fn holds_upload(&self, method: &str, path: &str) -> bool {
        self.hold_uploads
            && method == "POST"
            && path
                .strip_suffix("/versions")
                .and_then(|file| file.rsplit('/').next())
                .and_then(|id| self.resources.get(id))
                .is_some_and(|file| file.name.ends_with(".mitcad"))
    }

    fn create_version(&mut self, me: &str, file: &str, body: &Value) -> Response {
        if !self.is_file(file) || !self.role(me, file).is_some_and(Role::can_read) {
            return Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            );
        }
        if !self.role(me, file).is_some_and(Role::can_edit) {
            return Response::error(
                403,
                "forbidden",
                "You do not have the right for this.",
                None,
            );
        }
        let name = &self.resources[file].name;
        if let Some(project) = &self.resources[file].parent
            && let Some(refused) = self.project_file_refused(project, name)
        {
            return refused;
        }
        match self.locks.get(file) {
            None => {
                return Response::error(423, "lock_required", "Saving needs the edit lock.", None);
            }
            Some(lock) if lock.holder != me => {
                return Response::error(
                    423,
                    "locked",
                    "Someone else is editing it.",
                    Some(self.lock_json(file)),
                );
            }
            Some(_) => {}
        }
        let head = self
            .versions
            .get(file)
            .and_then(|v| v.last())
            .map(|v| v.id.clone());
        let base = body["base_version_id"].as_str().map(str::to_owned);
        if base != head {
            return Response::error(
                409,
                "not_newest",
                "Someone else saved a newer version first.",
                Some(json!({"newest_version_id": head})),
            );
        }
        let space = self.resources[file].space.clone();
        let content = body["content_sha256"].as_str().unwrap_or("").to_owned();
        let mut refs = Vec::new();
        for sha in body["blob_refs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            match self.blobs.get(&(space.clone(), sha.to_owned())) {
                Some(data) => refs.push((sha.to_owned(), data.len() as u64)),
                None => return Response::error(400, "unknown_blob", "A blob is not stored.", None),
            }
        }
        let Some(data) = self.blobs.get(&(space.clone(), content.clone())) else {
            return Response::error(400, "unknown_blob", "The content is not stored.", None);
        };
        let size = data.len() as u64;
        let id = self.id();
        let rows = self.versions.entry(file.to_owned()).or_default();
        let number = rows.last().map_or(1, |v| v.number + 1);
        rows.push(VersionRow {
            id: id.clone(),
            number,
            parent: head,
            content: (content, size),
            refs,
            author: me.to_owned(),
            created: now(),
        });
        let project = self.resources[file].parent.clone();
        self.broadcast(
            json!({"type": "version.created", "resource_id": file, "project_id": project,
                              "version_id": id, "account_id": me, "at": utc_text(now())}),
        );
        let nth = self.versions[file]
            .iter()
            .filter(|v| v.author == me)
            .count();
        // The scenarios answer the user's designs, not the project's own
        // files (`.mitcad/`: the picture each save writes, mitcad#2357).
        if !self.resources[file].name.starts_with(".mitcad/") {
            self.react(me, file, Trigger::Version { nth });
        }
        let row = self.versions[file]
            .iter()
            .find(|v| v.id == id)
            .expect("just added");
        Response::json(201, &self.version_json(file, row))
    }

    /// The test script's controls (`/fake/<what>`).
    fn control(&mut self, what: &str, request: &Request) -> Response {
        let body = request.json();
        let account = |world: &Self| {
            body["as"]
                .as_str()
                .and_then(|e| world.account_by_email(e))
                .map(|a| a.id.clone())
        };
        let file = |world: &Self| {
            let path = body["path"].as_str().unwrap_or("");
            world
                .resources
                .values()
                .find(|r| r.kind == "file" && r.name == path)
                .map(|r| r.id.clone())
        };
        match what {
            "sign-in-as" => match account(self) {
                Some(id) => {
                    self.sign_in_as = id;
                    Response::json(200, &json!({}))
                }
                None => Response::error(400, "bad_request", "no such account", None),
            },
            "offline" => {
                self.offline = body["offline"].as_bool().unwrap_or(true);
                Response::json(200, &json!({"offline": self.offline}))
            }
            "hold-releases" => {
                self.hold_releases = body["hold"].as_bool().unwrap_or(true);
                Response::json(200, &json!({"hold": self.hold_releases}))
            }
            "hold-uploads" => {
                self.hold_uploads = body["hold"].as_bool().unwrap_or(true);
                Response::json(200, &json!({"hold": self.hold_uploads}))
            }
            "hold-answers" => {
                self.hold_answers = body["of"].as_str().map(str::to_owned);
                Response::json(200, &json!({"of": self.hold_answers}))
            }
            "quota" => {
                let limit = body["limit_bytes"].as_u64();
                let name = body["space"].as_str().unwrap_or("");
                for space in self
                    .spaces
                    .iter_mut()
                    .filter(|s| s.name == name || name.is_empty())
                {
                    space.limit = limit;
                }
                Response::json(200, &json!({}))
            }
            "save" => match (account(self), file(self)) {
                (Some(who), Some(id)) => {
                    let content = body["content"]
                        .as_str()
                        .map_or_else(empty_design, str::to_owned);
                    let version = self.put_version(&id, &who, content.as_bytes(), &[]);
                    Response::json(200, &json!({"version_id": version}))
                }
                _ => Response::error(400, "bad_request", "needs as and path", None),
            },
            "lock" => match (account(self), file(self)) {
                (Some(who), Some(id)) => {
                    self.take_lock(&id, &who);
                    Response::json(200, &self.lock_json(&id))
                }
                _ => Response::error(400, "bad_request", "needs as and path", None),
            },
            "unlock" => match file(self) {
                Some(id) => {
                    self.release(&id);
                    Response::json(200, &self.lock_json(&id))
                }
                None => Response::error(400, "bad_request", "needs path", None),
            },
            // Ask to Edit by someone else (mitcad#6900).
            "lock-request" => match (account(self), file(self)) {
                (Some(who), Some(id)) => {
                    self.request_lock(&id, &who, body["message"].as_str().unwrap_or(""));
                    Response::json(200, &self.lock_json(&id))
                }
                _ => Response::error(400, "bad_request", "needs as and path", None),
            },
            // A role on one file (mitcad#6900); it needs `role` too.
            "grant" => {
                let role = serde_json::from_value::<Role>(body["role"].clone()).ok();
                match (account(self), file(self), role) {
                    (Some(who), Some(id), Some(role)) => {
                        let grant = self.grant(&id, &who, role);
                        Response::json(200, &json!({"id": grant}))
                    }
                    _ => Response::error(400, "bad_request", "needs as and path", None),
                }
            }
            "revoke" => {
                self.revoke_all();
                Response::json(200, &json!({}))
            }
            "state" => {
                let files: Vec<Value> = self
                    .resources
                    .values()
                    .filter(|r| r.kind == "file")
                    .map(|r| {
                        let versions = self.versions.get(&r.id).map_or(0, Vec::len);
                        let lock = self.locks.get(&r.id).map(|l| self.name_of(&l.holder));
                        let requests = self.requests.get(&r.id).map_or(0, Vec::len);
                        // The newest version's content, for a test that a
                        // working copy's files are as they came (mitcad#6100).
                        let sha256 = self
                            .versions
                            .get(&r.id)
                            .and_then(|rows| rows.last())
                            .map(|row| row.content.0.clone());
                        // Its id for the links' tests (mitcad#2403).
                        json!({"path": self.path(&r.id), "name": r.name, "versions": versions,
                               "lock": lock, "requests": requests, "id": r.id, "sha256": sha256})
                    })
                    .collect();
                let projects: Vec<String> = self
                    .resources
                    .values()
                    .filter(|r| r.kind == "project")
                    .map(|r| self.path(&r.id))
                    .collect();
                let grants: Vec<Value> = self
                    .grants
                    .iter()
                    .map(|g| json!({"path": self.path(&g.resource), "account": self.name_of(&g.account), "role": g.role}))
                    .collect();
                // The projects' ids by their paths, for the links' tests
                // (mitcad#2403).
                let project_ids: serde_json::Map<String, Value> = self
                    .resources
                    .values()
                    .filter(|r| r.kind == "project")
                    .map(|r| (self.path(&r.id), json!(r.id)))
                    .collect();
                // The tags kept on each project and design by their paths
                // (mitcad#2480: a published design's copy keeps the card's).
                let tags: serde_json::Map<String, Value> = self
                    .tags
                    .iter()
                    .filter(|(id, list)| !list.is_empty() && self.resources.contains_key(*id))
                    .map(|(id, list)| (self.path(id), json!(list)))
                    .collect();
                Response::json(
                    200,
                    &json!({"files": files, "projects": projects, "grants": grants,
                            "project_ids": project_ids, "tags": tags,
                            // What was fetched or forked so far: a link
                            // cancelled fetches nothing (mitcad#2403).
                            "blob_reads": self.log.iter().filter(|l| l.starts_with("GET ") && l.contains("/blobs/")).count(),
                            // Library pictures asked for with an account's
                            // sign-in and without one (mitcad#7304).
                            "preview_reads": {"signed_in": self.libraries.preview_reads.0,
                                              "without": self.libraries.preview_reads.1},
                            "forks": self.log.iter().filter(|l| l.starts_with("POST ") && l.ends_with("/fork")).count(),
                            // Tutorial courses (mitcad#2401): their ids by
                            // title, and the packages served (a refused try
                            // downloads nothing).
                            "tutorials": self.tutorials.ids(),
                            "package_reads": self.tutorials.downloads,
                            // The links' hand-overs (mitcad#2460): each
                            // id's reports in order.
                            "handoffs": self.handoffs.states()}),
                )
            }
            feedback if feedback.starts_with("feedback") => self.feedback_control(feedback, &body),
            identity if identity.starts_with("identity") => self.identity_control(identity, &body),
            "community" => self.community_control(what),
            "spaces" => self.spaces_control(),
            activity if activity.starts_with("activity") => self.activity_control(activity, &body),
            tutorials if tutorials.starts_with("tutorials") => {
                self.tutorials_control(tutorials, &body)
            }
            handoffs if handoffs.starts_with("handoffs") => self.handoffs_control(handoffs),
            // Settings profiles (mitcad#1959).
            sync if sync.starts_with("sync") => self.sync_control(sync, &body),
            // The Community library's curator and state (mitcad#2776).
            "library-review" => self.library_review_control(&body),
            "libraries" => self.libraries_control(),
            // The service renders a library's pictures again (mitcad#4684).
            "library-previews" => self.library_previews_control(&body),
            // A newer version of a library, its pictures others (mitcad#6793).
            "library-newer" => self.library_newer_control(&body),
            // The day's downloads used up (mitcad#6917).
            "library-downloads" => self.library_downloads_control(&body),
            // Votes refused as the service refuses some (mitcad#1962).
            "library-votes" => self.library_votes_control(&body),
            // A library with a test's own design (mitcad#6182).
            "library-add" => self.library_add_control(&body),
            // A group of the curated tree moved (mitcad#6930).
            "library-group-move" => self.library_group_move_control(&body),
            // The trial channel (mitcad#5973).
            trials if trials.starts_with("trials-") => self.trials_control(trials, &body),
            // An account's library subscription, a version's access level and
            // a newer version of the Pro library (mitcad#6093).
            "library-subscription" => self.library_subscription_control(&body),
            "library-shown" => self.library_shown_control(&body),
            "library-access" => {
                let field = |name: &str| body[name].as_str().unwrap_or_default();
                if !self.set_library_access(field("library"), field("version"), field("access")) {
                    return Response::error(404, "not_found", "no such version", None);
                }
                Response::json(200, &json!({"access": field("access")}))
            }
            "precision-pins" => {
                let version = body["version"].as_str().unwrap_or("1.1.0");
                let access = body["access"].as_str().unwrap_or("pro");
                self.add_precision_pins(version, access);
                self.libraries_control()
            }
            _ => Response::error(404, "not_found", "no such control", None),
        }
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

/// The world of the UI tests and of most crate tests:
///
/// - Ada Example (`ada@example.invalid`) and Ben Example
///   (`ben@example.invalid`), each with a personal space; the sign-in
///   approves Ada;
/// - the organisation space "Example Machines" (Ben Manager, Ada Editor)
///   with the folder "Drivetrain" and in it the project "Gearbox":
///   `housing.mitcad` and `shaft.mitcad` (one version each, by Ben) and
///   `motor-mount.mitcad`, Restricted with Ben's grant only (hidden from
///   Ada);
/// - in Ben's personal space the project "Fixtures" with `clamp.mitcad`,
///   granted to Ada as Reader alone (Shared with you).
pub fn seeded() -> World {
    let mut world = World::new();
    let ada = world.add_account("ada@example.invalid", "Ada Example");
    let ben = world.add_account("ben@example.invalid", "Ben Example");
    let org = world.add_space(
        "Example Machines",
        &[(&ben, Role::Manager), (&ada, Role::Editor)],
    );
    let folder = world.add_resource(&org, "folder", "Drivetrain");
    let project = world.add_resource(&folder, "project", "Gearbox");
    let design = empty_design();
    for name in ["housing.mitcad", "shaft.mitcad", "motor-mount.mitcad"] {
        let file = world.add_resource(&project, "file", name);
        world.put_version(&file, &ben, design.as_bytes(), &[]);
        if name == "motor-mount.mitcad" {
            world.resources.get_mut(&file).expect("added").restricted = true;
            world.grant(&file, &ben, Role::Manager);
        }
    }
    let marker = world.add_resource(&project, "file", ".mitcad/project.json");
    world.put_version(
        &marker,
        &ben,
        b"{\"format\": \"mitcad-project\", \"version\": 1}\n",
        &[],
    );
    let ben_space = world.accounts[1].personal_space.clone();
    let fixtures = world.add_resource(&ben_space, "project", "Fixtures");
    let clamp = world.add_resource(&fixtures, "file", "clamp.mitcad");
    world.put_version(&clamp, &ben, design.as_bytes(), &[]);
    world.grant(&clamp, &ada, Role::Reader);
    world.log.clear();
    world
}

/// The seeded world with the app journeys' scenario (the UI tests'
/// shared script): Ada's first saved version of a design makes Ben take
/// its edit lock (Ada's band then says Ben is editing; the window turns
/// read-only), and Ada's Ask to Edit makes Ben release it (Ada's band says
/// Ben finished editing; Start Editing takes the lock).
pub fn seeded_journeys() -> World {
    let mut world = seeded();
    let ada = world.accounts[0].id.clone();
    let ben = world.accounts[1].id.clone();
    world.rules = vec![
        Rule {
            by: ada.clone(),
            on: Trigger::Version { nth: 1 },
            actor: ben.clone(),
            then: Action::TakeLock,
            done: false,
        },
        Rule {
            by: ada,
            on: Trigger::LockRequest,
            actor: ben,
            then: Action::Release,
            done: false,
        },
    ];
    world
}

/// The seeded world with the troubles' scenario (the UI tests' second
/// shared script): Ada's first saved version of a design makes Ben save
/// one of his own and the service go offline for 6 s (Ada's next save
/// waits, and after the outage it lost its race); her second makes the
/// storage full for 6 s (her third save is kept on her computer).
pub fn seeded_troubles() -> World {
    let mut world = seeded();
    let ada = world.accounts[0].id.clone();
    let ben = world.accounts[1].id.clone();
    let rule = |on: usize, then: Action| Rule {
        by: ada.clone(),
        on: Trigger::Version { nth: on },
        actor: ben.clone(),
        then,
        done: false,
    };
    world.rules = vec![
        rule(1, Action::Save),
        rule(1, Action::GoOffline { seconds: 6 }),
        rule(2, Action::FillStorage { seconds: 6 }),
    ];
    world
}

/// One WebSocket connection of `/api/v1/events`: the upgrade, then the
/// client's subscriptions and the events of what it follows.
pub(super) fn events_connection(
    mut stream: TcpStream,
    request: &Request,
    world: &Arc<Mutex<World>>,
    stop: &Arc<AtomicBool>,
) {
    let account = {
        let mut w = world
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let by_ticket = request
            .query
            .get("ticket")
            .and_then(|t| w.tickets.remove(t));
        by_ticket.or_else(|| w.caller(request))
    };
    let Some(account) = account else {
        let _ = stream.write_all(
            b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    };
    let key = request.header("sec-websocket-key").unwrap_or("").to_owned();
    let accept = crate::events::accept_key(&key);
    if stream
        .write_all(format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n").as_bytes())
        .is_err()
    {
        return;
    }
    let followed = Arc::new(Mutex::new(BTreeSet::new()));
    let (sender, receiver): (Sender<Value>, Receiver<Value>) = channel();
    world
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .listeners
        .push((sender, Arc::clone(&followed), account));
    let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
    let mut socket = WebSocket::from_raw_socket(stream, WsRole::Server, None);
    while !stop.load(Ordering::SeqCst) {
        if world
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_offline()
        {
            return;
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                if let Ok(message) = serde_json::from_str::<Value>(text.as_str()) {
                    let ids: Vec<String> = message["resource_ids"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect();
                    let mut set = followed
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if message["type"] == "unsubscribe" {
                        for id in &ids {
                            set.remove(id);
                        }
                    } else {
                        set.extend(ids);
                    }
                    drop(set);
                    let reply =
                        json!({"type": "subscribed", "resource_id": "", "at": utc_text(now())});
                    if socket
                        .send(Message::Text(Utf8Bytes::from(reply.to_string())))
                        .is_err()
                    {
                        return;
                    }
                }
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return,
        }
        while let Ok(event) = receiver.try_recv() {
            if socket
                .send(Message::Text(Utf8Bytes::from(event.to_string())))
                .is_err()
            {
                return;
            }
        }
        let _ = socket.flush();
    }
}
