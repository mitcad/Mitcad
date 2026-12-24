// SPDX-License-Identifier: MIT
//! The fake service's settings profiles (mitcad#1959, the service's
//! mitcad-cloud#10; `api/openapi.yaml`, `/sync/…`): a Default profile per
//! account, whole-document versions with compare-and-swap, computers tied
//! to their sign-in, organization profiles with locked keys under personal
//! ones, and the live events to every stream of the account.
//!
//! The test script's controls: `/fake/sync` (the profiles with their newest
//! documents, and the computers), `/fake/sync-save` (another computer saves
//! `values` in `profile`, now or, with `before_next`, just before the next
//! save, which then loses its race), `/fake/sync-switch` (the web makes a
//! computer follow `profile`) and `/fake/sync-lock` (an organization
//! profile's `locked` keys).

use std::collections::BTreeMap;

use mitcad_model::file::utc_text;
use serde_json::{Map, Value, json};

use super::{Role, World, now, seeded};
use crate::fake::http::{Request, Response};
use crate::settings::catalogue::default_categories;
use crate::settings::merge::is_locked;

/// The largest document, as the service's `sync.max_document_bytes`.
const MAX_DOCUMENT: usize = 1 << 20;

pub struct SyncVersionRow {
    pub number: i64,
    pub document: Value,
    pub summary: String,
    pub device: Option<String>,
    pub created: u64,
}

pub struct SyncProfileRow {
    pub id: String,
    pub name: String,
    /// The account's, or an organization's (its space).
    pub account: Option<String>,
    pub organization: Option<String>,
    pub space: String,
    pub is_default: bool,
    pub layer: bool,
    pub base: Option<String>,
    pub categories: Vec<String>,
    pub locked: Vec<String>,
    pub versions: Vec<SyncVersionRow>,
}

impl SyncProfileRow {
    fn head(&self) -> i64 {
        self.versions.last().map_or(0, |v| v.number)
    }

    fn document(&self) -> Value {
        self.versions
            .last()
            .map_or_else(|| json!({"values": {}}), |v| v.document.clone())
    }
}

pub struct SyncDeviceRow {
    pub id: String,
    pub account: String,
    /// The sign-in it is tied to.
    pub family: String,
    pub name: String,
    pub platform: String,
    pub app_version: String,
    pub profile: String,
}

/// A save another computer makes just before the next one of the app.
struct Before {
    profile: String,
    values: Value,
    device: String,
}

#[derive(Default)]
pub struct SyncWorld {
    pub profiles: Vec<SyncProfileRow>,
    pub devices: Vec<SyncDeviceRow>,
    before: Option<Before>,
    /// A scenario's other computer: its name and what it saves in the same
    /// profile right after the app's first save.
    after_first: Option<(&'static str, Value)>,
    /// A scenario's web page: the first later save that changes this
    /// setting makes the computer that saved follow this profile.
    switch_on: Option<(&'static str, &'static str)>,
    saves: usize,
}

impl SyncWorld {
    /// Without the scenario's answers to the app's saves.
    #[cfg(test)]
    pub fn forget_scenario(&mut self) {
        self.after_first = None;
        self.switch_on = None;
    }
}

/// A new profile's fields.
struct NewProfile<'a> {
    name: &'a str,
    account: Option<&'a str>,
    organization: Option<&'a str>,
}

impl World {
    fn sync_add(&mut self, new: &NewProfile<'_>) -> usize {
        let space = match (new.account, new.organization) {
            (Some(account), _) => self
                .accounts
                .iter()
                .find(|a| a.id == account)
                .map(|a| a.personal_space.clone())
                .unwrap_or_default(),
            (None, organization) => organization.unwrap_or_default().to_owned(),
        };
        let id = self.id();
        self.sync.profiles.push(SyncProfileRow {
            id,
            name: new.name.to_owned(),
            account: new.account.map(str::to_owned),
            organization: new.organization.map(str::to_owned),
            space,
            is_default: false,
            layer: false,
            base: None,
            categories: default_categories(),
            locked: Vec::new(),
            versions: Vec::new(),
        });
        self.sync.profiles.len() - 1
    }

    fn sync_ensure_default(&mut self, me: &str) {
        let has = |p: &SyncProfileRow| p.is_default && p.account.as_deref() == Some(me);
        if !self.sync.profiles.iter().any(has) {
            let at = self.sync_add(&NewProfile {
                name: "Default",
                account: Some(me),
                organization: None,
            });
            self.sync.profiles[at].is_default = true;
        }
    }

    /// A profile's place when `me` may use it.
    fn sync_at(&self, me: &str, id: &str) -> Option<usize> {
        self.sync.profiles.iter().position(|p| {
            p.id == id
                && (p.account.as_deref() == Some(me)
                    || p.organization
                        .as_ref()
                        .is_some_and(|org| self.sync_member(me, org).is_some()))
        })
    }

    fn sync_member(&self, me: &str, organization: &str) -> Option<Role> {
        self.spaces
            .iter()
            .find(|s| s.id == organization)
            .and_then(|s| s.members.get(me))
            .copied()
    }

    fn sync_base(&self, me: &str, at: usize) -> Option<usize> {
        let id = self.sync.profiles[at].base.clone()?;
        self.sync_at(me, &id)
    }

    fn sync_profile_json(&self, me: &str, at: usize) -> Value {
        let p = &self.sync.profiles[at];
        let base = p.base.as_ref().map(|id| {
            self.sync_base(me, at).map_or_else(
                || json!({"id": id, "available": false}),
                |b| {
                    let b = &self.sync.profiles[b];
                    json!({"id": id, "name": b.name, "available": true, "version": b.head(),
                           "locked_keys": b.locked})
                },
            )
        });
        let organization = p
            .organization
            .as_ref()
            .and_then(|org| self.spaces.iter().find(|s| s.id == *org));
        let role = match (&p.account, &p.organization) {
            (None, Some(org)) if self.sync_member(me, org) != Some(Role::Manager) => "reader",
            _ => "manager",
        };
        json!({
            "id": p.id, "name": p.name,
            "owner": if p.account.is_some() { "account" } else { "organisation" },
            "organisation_id": p.organization, "organisation_name": organization.map(|o| o.name.clone()),
            "is_default": p.is_default, "layer": p.layer, "base": base,
            "categories": p.categories, "locked_keys": p.locked, "head_version": p.head(),
            "role": role, "space_id": p.space,
            "devices": self.sync.devices.iter().filter(|d| d.profile == p.id && d.account == me).count(),
            "created_at": utc_text(now()), "updated_at": utc_text(p.versions.last().map_or(0, |v| v.created)),
        })
    }

    fn sync_device_json(&self, at: usize, family: &str) -> Value {
        let d = &self.sync.devices[at];
        let profile = self.sync.profiles.iter().find(|p| p.id == d.profile);
        json!({"id": d.id, "name": d.name, "platform": d.platform, "app_version": d.app_version,
               "profile_id": profile.map(|p| p.id.clone()), "profile_name": profile.map(|p| p.name.clone()),
               "layer": profile.is_some_and(|p| p.layer), "current": d.family == family,
               "created_at": utc_text(now()), "last_seen_at": utc_text(now()), "last_sync_at": Value::Null})
    }

    fn sync_event(&mut self, kind: &str, id: &str, account: &str) {
        self.notify_account(
            account,
            json!({"type": kind, "resource_id": id, "account_id": account, "at": utc_text(now())}),
        );
    }

    /// The profile to follow for `id`: one's own, or the layer over an
    /// organization's.
    fn sync_follow(&mut self, me: &str, id: &str) -> Option<String> {
        let at = self.sync_at(me, id)?;
        if self.sync.profiles[at].account.is_some() {
            return Some(id.to_owned());
        }
        let is_layer = |p: &&SyncProfileRow| {
            p.layer && p.account.as_deref() == Some(me) && p.base.as_deref() == Some(id)
        };
        if let Some(layer) = self.sync.profiles.iter().find(is_layer) {
            return Some(layer.id.clone());
        }
        let name = self.sync.profiles[at].name.clone();
        let layer = self.sync_add(&NewProfile {
            name: &name,
            account: Some(me),
            organization: None,
        });
        let layer = &mut self.sync.profiles[layer];
        layer.layer = true;
        layer.base = Some(id.to_owned());
        Some(layer.id.clone())
    }

    fn sync_store(&mut self, at: usize, document: Value, summary: &str, device: Option<String>) {
        let profile = &mut self.sync.profiles[at];
        let number = profile.head() + 1;
        profile.versions.push(SyncVersionRow {
            number,
            document,
            summary: summary.to_owned(),
            device,
            created: now(),
        });
        let (id, account) = (profile.id.clone(), profile.account.clone());
        if let Some(account) = account {
            self.sync_event("sync.profile.version", &id, &account);
        }
        self.sync_tell_based(&id);
    }

    /// The profiles based on `id` hear of its change.
    fn sync_tell_based(&mut self, id: &str) {
        let based: Vec<(String, String)> = self
            .sync
            .profiles
            .iter()
            .filter(|p| p.base.as_deref() == Some(id))
            .filter_map(|p| Some((p.id.clone(), p.account.clone()?)))
            .collect();
        for (profile, account) in based {
            self.sync_event("sync.profile.base_changed", &profile, &account);
        }
    }

    /// Another computer changes `values` (null: back to the default) in a
    /// profile.
    fn sync_other_saves(&mut self, at: usize, values: &Value, device: &str) {
        let mut document = self.sync.profiles[at].document();
        for (key, value) in values.as_object().into_iter().flatten() {
            if value.is_null() {
                if let Some(all) = document["values"].as_object_mut() {
                    all.remove(key);
                }
            } else {
                document["values"][key.as_str()] = value.clone();
            }
        }
        self.sync_store(at, document, "", Some(device.to_owned()));
    }

    /// `/api/v1/sync/…`, for an account's own sign-in.
    pub(super) fn sync_api(&mut self, me: &str, request: &Request, parts: &[&str]) -> Response {
        let missing = || {
            Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            )
        };
        let family = request
            .bearer()
            .and_then(|token| self.families.get(token))
            .cloned()
            .unwrap_or_default();
        let body = request.json();
        self.sync_ensure_default(me);
        match (request.method.as_str(), parts) {
            ("GET", ["sync", "profiles"]) => {
                let items: Vec<Value> = (0..self.sync.profiles.len())
                    .filter(|at| {
                        let p = &self.sync.profiles[*at];
                        !p.layer && self.sync_at(me, &p.id).is_some()
                    })
                    .map(|at| self.sync_profile_json(me, at))
                    .collect();
                Response::json(200, &json!({"items": items}))
            }
            ("POST", ["sync", "profiles"]) => {
                let name = body["name"].as_str().unwrap_or("").trim().to_owned();
                if name.is_empty() {
                    return Response::error(400, "bad_request", "Name the profile.", None);
                }
                if self.sync_name_taken(me, &name, "") {
                    return name_taken(&name);
                }
                let copied = match body["copy_from"].as_str() {
                    Some(id) => match self.sync_at(me, id) {
                        Some(from) => Some(self.sync.profiles[from].document()),
                        None => return missing(),
                    },
                    None => None,
                };
                let at = self.sync_add(&NewProfile {
                    name: &name,
                    account: Some(me),
                    organization: None,
                });
                if let Some(list) = texts(&body["categories"]) {
                    self.sync.profiles[at].categories = list;
                }
                if let Some(base) = body["base_id"].as_str() {
                    self.sync.profiles[at].base = Some(base.to_owned());
                }
                if let Some(document) = copied {
                    self.sync_store(at, document, "", None);
                }
                Response::json(201, &self.sync_profile_json(me, at))
            }
            ("GET", ["sync", "devices"]) => {
                let items: Vec<Value> = (0..self.sync.devices.len())
                    .filter(|at| self.sync.devices[*at].account == me)
                    .map(|at| self.sync_device_json(at, &family))
                    .collect();
                Response::json(200, &json!({"items": items}))
            }
            ("POST", ["sync", "devices"]) => self.sync_register(me, &family, &body),
            ("PATCH", ["sync", "devices", id]) => {
                let Some(at) = self
                    .sync
                    .devices
                    .iter()
                    .position(|d| d.id == *id && d.account == me)
                else {
                    return missing();
                };
                if let Some(name) = body["name"].as_str() {
                    self.sync.devices[at].name = name.to_owned();
                }
                if let Some(profile) = body["profile_id"].as_str() {
                    let Some(followed) = self.sync_follow(me, profile) else {
                        return missing();
                    };
                    self.sync.devices[at].profile = followed;
                }
                self.sync_event("sync.device.changed", id, me);
                Response::json(200, &self.sync_device_json(at, &family))
            }
            (method, ["sync", "profiles", id, rest @ ..]) => {
                let Some(at) = self.sync_at(me, id) else {
                    return missing();
                };
                self.sync_profile_api(me, at, method, rest, &body, &family)
            }
            _ => missing(),
        }
    }

    fn sync_name_taken(&self, me: &str, name: &str, but: &str) -> bool {
        self.sync
            .profiles
            .iter()
            .any(|p| !p.layer && p.account.as_deref() == Some(me) && p.name == name && p.id != but)
    }

    fn sync_register(&mut self, me: &str, family: &str, body: &Value) -> Response {
        let text = |name: &str| body[name].as_str().unwrap_or("").to_owned();
        let place = self.sync.devices.iter().position(|d| d.family == family);
        let (status, at) = match place {
            Some(at) => (200, at),
            None => {
                let wanted = match body["profile_id"].as_str() {
                    Some(id) => match self.sync_follow(me, id) {
                        Some(id) => id,
                        None => {
                            return Response::error(404, "not_found", "No such profile.", None);
                        }
                    },
                    None => self.sync_default(me),
                };
                let id = self.id();
                self.sync.devices.push(SyncDeviceRow {
                    id,
                    account: me.to_owned(),
                    family: family.to_owned(),
                    name: String::new(),
                    platform: String::new(),
                    app_version: String::new(),
                    profile: wanted,
                });
                (201, self.sync.devices.len() - 1)
            }
        };
        let device = &mut self.sync.devices[at];
        device.name = text("name");
        device.platform = text("platform");
        device.app_version = text("app_version");
        let id = device.id.clone();
        self.sync_event("sync.device.changed", &id, me);
        Response::json(status, &self.sync_device_json(at, family))
    }

    fn sync_default(&self, me: &str) -> String {
        self.sync
            .profiles
            .iter()
            .find(|p| p.is_default && p.account.as_deref() == Some(me))
            .map(|p| p.id.clone())
            .unwrap_or_default()
    }

    fn sync_profile_api(
        &mut self,
        me: &str,
        at: usize,
        method: &str,
        rest: &[&str],
        body: &Value,
        family: &str,
    ) -> Response {
        let missing = || Response::error(404, "not_found", "It does not exist.", None);
        let id = self.sync.profiles[at].id.clone();
        match (method, rest) {
            ("GET", []) => Response::json(200, &self.sync_profile_json(me, at)),
            ("PATCH", []) => {
                if let Some(name) = body["name"].as_str() {
                    if self.sync_name_taken(me, name, &id) {
                        return name_taken(name);
                    }
                    self.sync.profiles[at].name = name.to_owned();
                }
                if let Some(list) = texts(&body["categories"]) {
                    self.sync.profiles[at].categories = list;
                }
                if let Some(base) = body["base_id"].as_str() {
                    if self.sync_at(me, base).is_none() {
                        return missing();
                    }
                    self.sync.profiles[at].base = Some(base.to_owned());
                }
                if body["clear_base"] == true {
                    self.sync.profiles[at].base = None;
                }
                if body["make_default"] == true {
                    for p in &mut self.sync.profiles {
                        if p.account.as_deref() == Some(me) {
                            p.is_default = p.id == id;
                        }
                    }
                }
                self.sync_event("sync.profile.changed", &id, me);
                Response::json(200, &self.sync_profile_json(me, at))
            }
            ("DELETE", []) => {
                if self.sync.profiles[at].is_default {
                    return Response::error(
                        409,
                        "default_profile",
                        "The Default profile cannot be deleted.",
                        None,
                    );
                }
                self.sync.profiles.remove(at);
                let default = self.sync_default(me);
                for device in &mut self.sync.devices {
                    if device.profile == id {
                        device.profile.clone_from(&default);
                    }
                }
                self.sync_event("sync.profile.deleted", &id, me);
                Response::empty(204)
            }
            ("GET", ["effective"]) => Response::json(200, &self.sync_effective(me, at)),
            ("GET", ["versions"]) => {
                let items: Vec<Value> = self.sync.profiles[at]
                    .versions
                    .iter()
                    .rev()
                    .map(version_json)
                    .collect();
                Response::json(200, &json!({"items": items, "keep": 50}))
            }
            ("GET", ["versions", number]) => {
                let found = self.sync.profiles[at]
                    .versions
                    .iter()
                    .find(|v| v.number.to_string() == *number);
                match found {
                    Some(version) => {
                        let mut answer = version_json(version);
                        answer["document"] = version.document.clone();
                        Response::json(200, &answer)
                    }
                    None => missing(),
                }
            }
            ("POST", ["versions"]) => self.sync_save(me, at, body, family),
            ("GET", ["files", sha]) => {
                let space = self.sync.profiles[at].space.clone();
                match self.blobs.get(&(space, (*sha).to_owned())) {
                    Some(data) => Response::bytes(data.clone()),
                    None => missing(),
                }
            }
            _ => missing(),
        }
    }

    fn sync_save(&mut self, me: &str, at: usize, body: &Value, family: &str) -> Response {
        let id = self.sync.profiles[at].id.clone();
        if self.sync.before.as_ref().is_some_and(|b| b.profile == id)
            && let Some(before) = self.sync.before.take()
        {
            self.sync_other_saves(at, &before.values, &before.device);
        }
        let (name, head) = {
            let profile = &self.sync.profiles[at];
            (profile.name.clone(), profile.head())
        };
        if body["base_version"].as_i64() != Some(head) {
            return Response::error(
                409,
                "version_conflict",
                "Another computer saved the profile first.",
                Some(json!({"head_version": head})),
            );
        }
        let document = body["document"].clone();
        if document.to_string().len() > MAX_DOCUMENT {
            return Response::error(
                413,
                "document_too_large",
                &format!(
                    "Could not save “{name}”: the settings are over the 1 MB limit of one profile."
                ),
                None,
            );
        }
        if let Some(base) = self.sync_base(me, at) {
            let locks = &self.sync.profiles[base].locked;
            let locked: Vec<&String> = document["values"]
                .as_object()
                .into_iter()
                .flat_map(Map::keys)
                .filter(|key| is_locked(key, locks))
                .collect();
            if !locked.is_empty() {
                return Response::error(
                    409,
                    "locked_setting",
                    "The organization's profile locks a setting of it.",
                    Some(json!({"keys": locked})),
                );
            }
        }
        for file in document["files"].as_array().into_iter().flatten() {
            let key = (
                self.sync.profiles[at].space.clone(),
                file["sha256"].as_str().unwrap_or("").to_owned(),
            );
            if !self.blobs.contains_key(&key) {
                return Response::error(400, "missing_blobs", "Upload the files first.", None);
            }
        }
        let device = self
            .sync
            .devices
            .iter()
            .find(|d| d.family == family)
            .map(|d| d.name.clone());
        let summary = body["summary"].as_str().unwrap_or("").to_owned();
        let old = self.sync.profiles[at].document();
        let switched = self.sync.switch_on.filter(|(key, _)| {
            self.sync.saves > 0 && old["values"][*key] != document["values"][*key]
        });
        self.sync_store(at, document, &summary, device);
        let answer = self.sync.profiles[at].versions.last().map(version_json);
        self.sync.saves += 1;
        if let Some((device, values)) = self.sync.after_first.take() {
            self.sync_other_saves(at, &values, device);
        }
        if let Some((_, name)) = switched {
            self.sync.switch_on = None;
            let to = self.sync.profiles.iter().find(|p| p.name == name);
            let to = to.map(|p| p.id.clone());
            let place = self.sync.devices.iter().position(|d| d.family == family);
            if let (Some(to), Some(place)) = (to, place) {
                self.sync.devices[place].profile = to;
                let id = self.sync.devices[place].id.clone();
                self.sync_event("sync.device.changed", &id, me);
            }
        }
        Response::json(201, &answer.unwrap_or(Value::Null))
    }

    fn sync_effective(&self, me: &str, at: usize) -> Value {
        let own = &self.sync.profiles[at];
        let base = self.sync_base(me, at).map(|b| &self.sync.profiles[b]);
        let locks: &[String] = base.map_or(&[], |b| b.locked.as_slice());
        let mut values = Map::new();
        let mut files: BTreeMap<String, Value> = BTreeMap::new();
        let mut take = |profile: &SyncProfileRow, locks: &[String]| {
            let document = profile.document();
            for (key, value) in document["values"].as_object().into_iter().flatten() {
                if !is_locked(key, locks) {
                    values.insert(key.clone(), value.clone());
                }
            }
            for file in document["files"].as_array().into_iter().flatten() {
                let path = file["path"].as_str().unwrap_or("");
                if !is_locked(path, locks) {
                    let mut file = file.clone();
                    file["profile_id"] = json!(profile.id);
                    files.insert(path.to_owned(), file);
                }
            }
        };
        if let Some(base) = base {
            take(base, &[]);
        }
        take(own, locks);
        let profile = self.sync_profile_json(me, at);
        json!({"profile": profile, "own_version": own.head(), "base": profile["base"],
               "values": values, "files": files.into_values().collect::<Vec<_>>(), "meta": {},
               "locked_keys": locks, "overridden": [], "ignored": []})
    }

    /// The test script's controls (`/fake/sync…`).
    pub(super) fn sync_control(&mut self, what: &str, body: &Value) -> Response {
        let named = |world: &Self, name: &Value| {
            world
                .sync
                .profiles
                .iter()
                .position(|p| Some(p.name.as_str()) == name.as_str())
        };
        let bad = || Response::error(400, "bad_request", "no such profile", None);
        match what {
            "sync" => {
                let profiles: Vec<Value> = self
                    .sync
                    .profiles
                    .iter()
                    .map(|p| {
                        json!({"name": p.name, "versions": p.versions.len(), "layer": p.layer,
                               "categories": p.categories, "document": p.document(),
                               "summary": p.versions.last().map(|v| v.summary.clone())})
                    })
                    .collect();
                let devices: Vec<Value> = (0..self.sync.devices.len())
                    .map(|at| self.sync_device_json(at, ""))
                    .collect();
                Response::json(200, &json!({"profiles": profiles, "devices": devices}))
            }
            "sync-save" => {
                let Some(at) = named(self, &body["profile"]) else {
                    return bad();
                };
                let device = body["device"].as_str().unwrap_or("Laptop").to_owned();
                if body["before_next"] == true {
                    self.sync.before = Some(Before {
                        profile: self.sync.profiles[at].id.clone(),
                        values: body["values"].clone(),
                        device,
                    });
                } else {
                    self.sync_other_saves(at, &body["values"], &device);
                }
                Response::json(200, &json!({}))
            }
            "sync-switch" => {
                let Some(at) = named(self, &body["profile"]) else {
                    return bad();
                };
                let id = self.sync.profiles[at].id.clone();
                let Some(device) = self
                    .sync
                    .devices
                    .iter()
                    .position(|d| Some(d.name.as_str()) == body["device"].as_str())
                else {
                    return bad();
                };
                let account = self.sync.devices[device].account.clone();
                if let Some(followed) = self.sync_follow(&account, &id) {
                    self.sync.devices[device].profile = followed;
                }
                let device = self.sync.devices[device].id.clone();
                self.sync_event("sync.device.changed", &device, &account);
                Response::json(200, &json!({}))
            }
            "sync-lock" => {
                let Some(at) = named(self, &body["profile"]) else {
                    return bad();
                };
                self.sync.profiles[at].locked = texts(&body["locked"]).unwrap_or_default();
                let id = self.sync.profiles[at].id.clone();
                self.sync_tell_based(&id);
                Response::json(200, &json!({}))
            }
            _ => Response::error(404, "not_found", "no such control", None),
        }
    }
}

fn texts(value: &Value) -> Option<Vec<String>> {
    Some(
        value
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
    )
}

fn name_taken(name: &str) -> Response {
    Response::error(
        409,
        "name_taken",
        &format!("There is a profile named “{name}” already. Choose another name."),
        None,
    )
}

fn version_json(version: &SyncVersionRow) -> Value {
    json!({"id": format!("version-{}", version.number), "number": version.number,
           "size_bytes": version.document.to_string().len(), "summary": version.summary,
           "summary_kind": "save", "summary_args": {}, "device_name": version.device,
           "created_at": utc_text(version.created)})
}

/// The seeded world with Ada's settings profiles (`cloud test-server
/// --scenario sync`): her Default profile, empty; "Workshop PC", saved by
/// another computer (a dark theme, inches, a shortcut); and her
/// organization's "Example standard", which locks the units of new designs
/// (millimeters). Right after the app's first save another computer turns
/// off the version in the view in the same profile; once Snap to grid was
/// changed there, the web makes the app's computer follow "Workshop PC".
pub fn seeded_sync() -> World {
    let mut world = seeded();
    let ada = world.accounts[0].id.clone();
    let organization = world
        .spaces
        .iter()
        .find(|s| s.kind == "organisation")
        .map(|s| s.id.clone())
        .expect("the seeded organization");
    world.sync_ensure_default(&ada);
    let workshop = world.sync_add(&NewProfile {
        name: "Workshop PC",
        account: Some(&ada),
        organization: None,
    });
    world.sync_store(
        workshop,
        json!({"values": {
            "appearance/theme": "dark", "units/newDesigns": "in",
            "view/grid": false, "view/orbitSpeed": 1.5, "shortcuts/inspect.measure": "M"}}),
        "5 settings changed",
        Some("Workshop PC".to_owned()),
    );
    let standard = world.sync_add(&NewProfile {
        name: "Example standard",
        account: None,
        organization: Some(&organization),
    });
    world.sync.profiles[standard].locked = vec!["units/newDesigns".to_owned()];
    world.sync_store(
        standard,
        json!({"values": {"units/newDesigns": "mm", "sketch/fitOnEdit": true}}),
        "2 settings changed",
        None,
    );
    world.sync.after_first = Some(("Laptop", json!({"view/showVersion": false})));
    world.sync.switch_on = Some(("view/snapToGrid", "Workshop PC"));
    world.log.clear();
    world
}

/// [`seeded_sync`] for a computer that takes "Workshop PC" (`cloud
/// test-server --scenario sync-second`, mitcad#6355): the profile also has
/// an autosave interval of 10 minutes and joint names by type. Right after
/// the app's first save another computer changes what MitCad starts with
/// and the text size (read only at a start) in it; the web switches
/// nothing.
pub fn seeded_sync_second() -> World {
    let mut world = seeded_sync();
    let more = [
        ("autosave/minutes", json!(10)),
        ("assembly/jointNamesByType", json!(true)),
    ];
    let workshop = world
        .sync
        .profiles
        .iter_mut()
        .find(|p| p.name == "Workshop PC")
        .and_then(|p| p.versions.last_mut())
        .expect("the seeded profile");
    for (key, value) in more {
        workshop.document["values"][key] = value;
    }
    world.sync.after_first = Some((
        "Laptop",
        json!({"documents/startAction": "new_design", "appearance/textSize": "110"}),
    ));
    world.sync.switch_on = None;
    world
}
