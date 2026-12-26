// SPDX-License-Identifier: MIT
//! The fake service's reorganizing (mitcad#2336, `api/openapi.yaml`'s
//! `updateResource`, `deleteResource`, `restoreResource` and
//! `getAccountUsage`): a folder or project renamed, moved within its space,
//! made private or public, restricted, deleted into the trash with
//! everything in it and taken back from there, and the caller's plan with
//! its personal space's storage.
//!
//! The rules, as the service v0.7 has them (mitcad#2386): a change needs
//! the Manager role on what changes (a space's owner is its Manager); a
//! move needs Editor on the folder it goes to, in the same space, never
//! into itself or below itself; a name already in the folder it goes to
//! is refused (409 `name_taken`). A private project in an organisation's
//! space always may be; in a personal space, while the paid tiers are off
//! (`World::paid_tiers`, the default) it is refused with 400
//! `always_public`, with them on it needs the "pro" plan (403
//! `pro_required`). A project made public needs a licence, its own or one
//! the same request sets (400 `licence_required`). A personal space's
//! folders are its owner's own: Restricted is refused there (400). A
//! delete is refused while someone else holds an edit lock below it (423
//! `locked`) and goes to the trash; the restore takes it back with what
//! went with it, as long as its folder is there (409 `parent_deleted` when
//! that is in the trash too) and its name is free (409 `name_taken`).
//!
//! The test script's control `/fake/spaces`: every folder and project with
//! its path and whether it is private, and the paths in the trash.

use std::collections::BTreeSet;

use mitcad_model::file::{empty_design, utc_text};
use serde_json::{Value, json};

use super::{GrantRow, Res, VersionRow, World, now};
use crate::fake::http::{Request, Response};
use crate::types::Role;

/// A delete in the trash: what it took, to put back as it was.
pub struct Trashed {
    /// What was deleted (its subtree went with it).
    pub id: String,
    /// Its path when it was deleted, for the control.
    pub path: String,
    pub deleted_at: u64,
    resources: Vec<Res>,
    versions: Vec<(String, Vec<VersionRow>)>,
    grants: Vec<GrantRow>,
    private: Vec<String>,
    tags: Vec<(String, Vec<String>)>,
    descriptions: Vec<(String, String)>,
}

/// The licences the service takes (SPDX ids), as `createResource` checks.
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

impl World {
    /// The account's plan: "pro", or the free "community" (every account's
    /// while the paid tiers are off).
    pub(super) fn plan_of(&self, account: &str) -> String {
        if !self.paid_tiers {
            return "community".to_owned();
        }
        self.plans
            .get(account)
            .cloned()
            .unwrap_or_else(|| "community".to_owned())
    }

    /// Whether a project under `parent` may be kept private by `account`.
    fn may_keep_private(&self, account: &str, parent: &str) -> bool {
        let Some(space) = self
            .resources
            .get(parent)
            .and_then(|res| self.spaces.iter().find(|s| s.id == res.space))
        else {
            return false;
        };
        space.kind != "personal" || self.plan_of(account) == "pro"
    }

    /// The refusal of a private project under `parent` for `account`
    /// (None: it may be): with the paid tiers off 400 `always_public`, else
    /// 403 `pro_required`, in the service's words.
    pub(super) fn private_refused(&self, account: &str, parent: &str) -> Option<Response> {
        if self.may_keep_private(account, parent) {
            return None;
        }
        Some(if self.paid_tiers {
            Response::error(
                403,
                "pro_required",
                "Free projects are public. Private projects come with Pro.",
                None,
            )
        } else {
            Response::error(
                400,
                "always_public",
                "Every project is public, from its first save.",
                None,
            )
        })
    }

    /// Whether `id` is a folder of a personal space (its owner's own).
    pub(super) fn own_folder(&self, id: &str) -> bool {
        self.resources.get(id).is_some_and(|res| {
            res.kind == "folder"
                && self
                    .spaces
                    .iter()
                    .any(|s| s.id == res.space && s.kind == "personal")
        })
    }

    /// The refusal of rights on a personal space's folder.
    pub(super) fn own_folder_refused() -> Response {
        Response::error(
            400,
            "bad_request",
            "A folder in your own space is only a place for your projects: give access to the projects in it.",
            None,
        )
    }

    /// Every resource below `id`, itself included.
    fn subtree(&self, id: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::from([id.to_owned()]);
        loop {
            let more: Vec<String> = self
                .resources
                .values()
                .filter(|r| {
                    r.parent.as_ref().is_some_and(|p| out.contains(p)) && !out.contains(&r.id)
                })
                .map(|r| r.id.clone())
                .collect();
            if more.is_empty() {
                return out;
            }
            out.extend(more);
        }
    }

    pub(super) fn spaces_api(&mut self, me: &str, request: &Request, parts: &[&str]) -> Response {
        let not_found = || {
            Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            )
        };
        let manager_only = || {
            Response::error(
                403,
                "forbidden",
                "Only a Manager may move, rename or delete it.",
                None,
            )
        };
        match (request.method.as_str(), parts) {
            ("GET", ["usage"]) => {
                let Some(account) = self.accounts.iter().find(|a| a.id == me) else {
                    return not_found();
                };
                let space = account.personal_space.clone();
                let limit = self
                    .spaces
                    .iter()
                    .find(|s| s.id == space)
                    .and_then(|s| s.limit);
                Response::json(
                    200,
                    &json!({"plan": self.plan_of(me), "resets_at": utc_text(now() + 86_400),
                            "downloads_bytes": {"used": 0, "limit": null},
                            "calls": {"used": 0, "limit": null},
                            "personal_space_id": space,
                            "personal_space": {"used_bytes": self.used(&space), "limit_bytes": limit,
                                               "blob_count": 0, "plan": self.plan_of(me)}}),
                )
            }
            ("DELETE", ["resources", id]) => {
                let id = (*id).to_owned();
                if !self.resources.contains_key(&id)
                    || !self.role(me, &id).is_some_and(Role::can_read)
                {
                    return not_found();
                }
                if self.resources[&id].kind == "space" {
                    return Response::error(
                        400,
                        "bad_request",
                        "A space cannot be deleted here.",
                        None,
                    );
                }
                if !self.role(me, &id).is_some_and(Role::can_manage) {
                    return manager_only();
                }
                let gone = self.subtree(&id);
                if self
                    .locks
                    .iter()
                    .any(|(file, lock)| gone.contains(file) && lock.holder != me)
                {
                    return Response::error(
                        423,
                        "locked",
                        "Someone is editing a file in it. Ask them to release the edit lock first.",
                        None,
                    );
                }
                self.trash_subtree(&id, &gone);
                self.broadcast(
                    json!({"type": "resource.deleted", "resource_id": id, "at": utc_text(now())}),
                );
                Response::empty(204)
            }
            ("POST", ["resources", id, "restore"]) => self.restore(me, id),
            ("PATCH", ["resources", id]) => {
                let id = (*id).to_owned();
                self.update(me, &id, &request.json())
            }
            _ => not_found(),
        }
    }

    /// Moves `id` and its subtree `gone` into the trash; edit locks and
    /// their requests below it end.
    fn trash_subtree(&mut self, id: &str, gone: &BTreeSet<String>) {
        let mut entry = Trashed {
            id: id.to_owned(),
            path: self.path(id),
            deleted_at: now(),
            resources: Vec::new(),
            versions: Vec::new(),
            grants: Vec::new(),
            private: Vec::new(),
            tags: Vec::new(),
            descriptions: Vec::new(),
        };
        for key in gone {
            if let Some(res) = self.resources.remove(key) {
                entry.resources.push(res);
            }
            if let Some(rows) = self.versions.remove(key) {
                entry.versions.push((key.clone(), rows));
            }
            if let Some(tags) = self.tags.remove(key) {
                entry.tags.push((key.clone(), tags));
            }
            if let Some(description) = self.descriptions.remove(key) {
                entry.descriptions.push((key.clone(), description));
            }
            if self.private.remove(key) {
                entry.private.push(key.clone());
            }
            self.locks.remove(key);
            self.requests.remove(key);
        }
        let (went, kept): (Vec<GrantRow>, Vec<GrantRow>) = std::mem::take(&mut self.grants)
            .into_iter()
            .partition(|g| gone.contains(&g.resource));
        self.grants = kept;
        entry.grants = went;
        self.trash.retain(|t| t.id != id);
        self.trash.push(entry);
    }

    /// `POST /resources/{id}/restore`: a delete taken back from the trash
    /// with what went with it (the Manager of where it was).
    fn restore(&mut self, me: &str, id: &str) -> Response {
        let not_found = || {
            Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            )
        };
        let Some(index) = self.trash.iter().position(|t| t.id == id) else {
            return not_found();
        };
        let Some((parent, name, kind)) = self.trash[index]
            .resources
            .iter()
            .find(|r| r.id == id)
            .map(|r| {
                (
                    r.parent.clone().unwrap_or_default(),
                    r.name.clone(),
                    r.kind.clone(),
                )
            })
        else {
            return not_found();
        };
        if !self.resources.contains_key(&parent) {
            let parent_deleted = self
                .trash
                .iter()
                .any(|t| t.resources.iter().any(|r| r.id == parent));
            return if parent_deleted {
                Response::error(
                    409,
                    "parent_deleted",
                    "The folder it was in is deleted too: restore that first.",
                    None,
                )
            } else {
                not_found()
            };
        }
        if self.role(me, &parent).is_none() {
            return not_found();
        }
        // Another's own folder (mitcad-cloud#52).
        if kind == "folder" && self.outsider(me, &parent) {
            return not_found();
        }
        if !self.role(me, &parent).is_some_and(Role::can_manage) {
            return Response::error(
                403,
                "forbidden",
                "Only a Manager of where it was may take it back.",
                None,
            );
        }
        if self
            .resources
            .values()
            .any(|r| r.parent.as_deref() == Some(parent.as_str()) && r.name == name)
        {
            return Response::error(
                409,
                "name_taken",
                "Something with this name is there now: rename it first.",
                None,
            );
        }
        let entry = self.trash.remove(index);
        for res in entry.resources {
            self.resources.insert(res.id.clone(), res);
        }
        self.versions.extend(entry.versions);
        self.tags.extend(entry.tags);
        self.descriptions.extend(entry.descriptions);
        self.private.extend(entry.private);
        self.grants.extend(entry.grants);
        self.broadcast(
            json!({"type": "resource.changed", "resource_id": id, "at": utc_text(now())}),
        );
        Response::json(200, &self.resource_json(me, id))
    }

    /// `PATCH /resources/{id}`: only the fields sent change.
    fn update(&mut self, me: &str, id: &str, body: &Value) -> Response {
        if !self.resources.contains_key(id) || !self.role(me, id).is_some_and(Role::can_read) {
            return Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            );
        }
        let kind = self.resources[id].kind.clone();
        if kind == "space" {
            return Response::error(400, "bad_request", "A space cannot be changed here.", None);
        }
        // A design, a file whose path ends in `.mitcad`, takes tags from an
        // Editor (mitcad-cloud#55); anything else needs a Manager.
        let design = kind == "file" && self.resources[id].name.ends_with(".mitcad");
        let only_tags = body
            .as_object()
            .is_some_and(|fields| fields.keys().all(|k| k == "tags"));
        if design && only_tags {
            if !self.role(me, id).is_some_and(Role::can_edit) {
                return Response::error(
                    403,
                    "forbidden",
                    "Only an Editor may change a design's tags.",
                    None,
                );
            }
        } else if !self.role(me, id).is_some_and(Role::can_manage) {
            return Response::error(
                403,
                "forbidden",
                "Only a Manager may move, rename or delete it.",
                None,
            );
        }
        // A project's or a design's tags (mitcad-cloud#52, #55): the whole
        // list replaced, normalized as the service does.
        let mut new_tags = None;
        if let Some(sent) = body.get("tags") {
            if kind != "project" && !design {
                return Response::error(
                    400,
                    "bad_request",
                    "Only projects and designs have tags.",
                    None,
                );
            }
            let Some(list) = sent.as_array() else {
                return Response::error(400, "bad_request", "Tags are a list of words.", None);
            };
            let tags = Self::normalized_tags(list.iter().filter_map(Value::as_str));
            if tags.len() > 12 {
                return Response::error(400, "bad_request", "At most 12 tags.", None);
            }
            new_tags = Some(tags);
        }
        // A project's description (mitcad-cloud#55): its page's.
        let mut new_description = None;
        if let Some(sent) = body.get("description") {
            if kind != "project" {
                return Response::error(
                    400,
                    "bad_request",
                    "Only a project has a description.",
                    None,
                );
            }
            let Some(text) = sent.as_str().filter(|t| t.chars().count() <= 20_000) else {
                return Response::error(
                    400,
                    "bad_request",
                    "A description is text of at most 20000 characters.",
                    None,
                );
            };
            new_description = Some(text.to_owned());
        }
        let name = match body.get("name") {
            Some(Value::String(name)) if !name.trim().is_empty() && !name.contains('/') => {
                name.trim().to_owned()
            }
            Some(_) => return Response::error(400, "bad_request", "That is not a name.", None),
            None => self.resources[id].name.clone(),
        };
        let parent = match body.get("parent_id") {
            Some(Value::String(parent)) => parent.clone(),
            Some(_) => return Response::error(400, "bad_request", "That is not a folder.", None),
            None => self.resources[id].parent.clone().unwrap_or_default(),
        };
        let moving = self.resources[id].parent.as_deref() != Some(parent.as_str());
        if moving {
            let Some(target) = self.resources.get(&parent) else {
                return Response::error(
                    404,
                    "not_found",
                    "The folder does not exist, or you cannot see it.",
                    None,
                );
            };
            if target.kind != "space" && target.kind != "folder" {
                return Response::error(400, "bad_request", "It can go into a folder only.", None);
            }
            if target.space != self.resources[id].space {
                return Response::error(403, "forbidden", "It cannot move to another space.", None);
            }
            if self.subtree(id).contains(&parent) {
                return Response::error(
                    400,
                    "bad_request",
                    "A folder cannot go into itself.",
                    None,
                );
            }
            if !self.role(me, &parent).is_some_and(Role::can_edit) {
                return Response::error(403, "forbidden", "You cannot add to that folder.", None);
            }
        }
        if (moving || name != self.resources[id].name)
            && self.resources.values().any(|r| {
                r.id != id && r.parent.as_deref() == Some(parent.as_str()) && r.name == name
            })
        {
            return Response::error(409, "name_taken", "The name is taken.", None);
        }
        if kind == "file"
            && name != self.resources[id].name
            && let Some(refused) = self.project_file_refused(&parent, &name)
        {
            return refused;
        }
        if let Some(licence) = body.get("licence").and_then(Value::as_str)
            && !LICENCES.contains(&licence)
        {
            return Response::error(
                400,
                "unknown_licence",
                "MitCad Cloud does not take that licence.",
                None,
            );
        }
        // Restricted (mitcad#2386): never on a personal space's folder, its
        // owner's own place.
        let restricted = body.get("restricted").and_then(Value::as_bool);
        if let Some(wanted) = restricted
            && wanted != self.resources[id].restricted
            && self.own_folder(id)
        {
            return Self::own_folder_refused();
        }
        if let Some(private) = body.get("private").and_then(Value::as_bool) {
            if kind != "project" {
                return Response::error(
                    400,
                    "bad_request",
                    "Only a project is private or public.",
                    None,
                );
            }
            if private && let Some(refused) = self.private_refused(me, &parent) {
                return refused;
            }
            // Made public: under its licence, or the one this request sets
            // (mitcad#2386).
            let licence = match body.get("licence") {
                Some(sent) => sent.as_str().map(str::to_owned),
                None => self.resources[id].licence.clone(),
            };
            if !private && self.private.contains(id) && licence.is_none() {
                return Response::error(
                    400,
                    "licence_required",
                    "Choose a licence for the project: everyone will be able to see and download what you save in it.",
                    Some(json!({"accepted": LICENCES})),
                );
            }
            if private {
                self.private.insert(id.to_owned());
            } else {
                self.private.remove(id);
            }
        }
        if let Some(tags) = new_tags {
            self.tags.insert(id.to_owned(), tags);
        }
        match new_description {
            Some(text) if text.is_empty() => {
                self.descriptions.remove(id);
            }
            Some(text) => {
                self.descriptions.insert(id.to_owned(), text);
            }
            None => {}
        }
        // A design renamed to another kind of file loses its tags.
        if kind == "file" && !name.ends_with(".mitcad") {
            self.tags.remove(id);
        }
        let res = self.resources.get_mut(id).expect("checked");
        res.name = name;
        res.parent = Some(parent);
        if let Some(licence) = body.get("licence") {
            res.licence = licence.as_str().map(str::to_owned);
        }
        if let Some(wanted) = restricted {
            res.restricted = wanted;
        }
        self.broadcast(
            json!({"type": "resource.changed", "resource_id": id, "at": utc_text(now())}),
        );
        Response::json(200, &self.resource_json(me, id))
    }

    /// The `GET /tags?q=` answer: the tags in use that start with `q`, the
    /// most used first.
    pub(super) fn suggested_tags(world: &World, q: &str, limit: usize) -> Vec<Value> {
        let prefix = q.trim().to_lowercase();
        let mut uses: std::collections::BTreeMap<&str, i64> = std::collections::BTreeMap::new();
        for list in world.tags.values() {
            for tag in list {
                if tag.starts_with(&prefix) {
                    *uses.entry(tag.as_str()).or_insert(0) += 1;
                }
            }
        }
        let mut found: Vec<(&str, i64)> = uses.into_iter().collect();
        found.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        found
            .into_iter()
            .take(limit)
            .map(|(tag, n)| json!({"tag": tag, "uses": n}))
            .collect()
    }

    /// Tags as the service keeps them: lower case, spaces as hyphens, letters,
    /// digits and hyphens only, 32 characters at most, no repeats.
    pub(super) fn normalized_tags<'a>(sent: impl Iterator<Item = &'a str>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for raw in sent {
            let word: String = raw
                .trim()
                .to_lowercase()
                .chars()
                .map(|c| if c.is_whitespace() { '-' } else { c })
                .filter(|c| c.is_alphanumeric() || *c == '-')
                .take(32)
                .collect();
            let word = word.trim_matches('-').to_owned();
            if !word.is_empty() && !out.contains(&word) {
                out.push(word);
            }
        }
        out
    }

    /// `/fake/spaces`: every folder and project with its path, and what
    /// is in the trash.
    pub(super) fn spaces_control(&self) -> Response {
        let list: Vec<Value> = self
            .resources
            .values()
            .filter(|r| r.kind == "folder" || r.kind == "project")
            .map(|r| json!({"path": self.path(&r.id), "kind": r.kind, "private": self.private.contains(&r.id)}))
            .collect();
        let trash: Vec<Value> = self
            .trash
            .iter()
            .map(|t| json!({"path": t.path, "deleted_at": utc_text(t.deleted_at)}))
            .collect();
        Response::json(200, &json!({"resources": list, "trash": trash}))
    }
}

/// The seeded world (`seeded`) with Ada's personal space filled for the
/// Start page's groups (mitcad#2336), Ada on the free plan with 5 GB:
/// the folder "Workshop" with the project "Roof trusses" (`truss.mitcad`),
/// the empty folder "Archive", and at the top the projects "Terrace"
/// (`deck.mitcad`) and "Lamp shade" (`shade.mitcad`), each public under
/// CC BY 4.0; the gallery's categories Mechanical, Household, Tools and
/// Enclosures, for publishing (mitcad#2363).
pub fn seeded_groups() -> World {
    let mut world = super::seeded();
    let ada = world.accounts[0].id.clone();
    let space = world.accounts[0].personal_space.clone();
    if let Some(entry) = world.spaces.iter_mut().find(|s| s.id == space) {
        entry.limit = Some(5_000_000_000);
    }
    let design = empty_design();
    let project = |world: &mut World, parent: &str, name: &str, file: &str| {
        let id = world.add_resource(parent, "project", name);
        world.resources.get_mut(&id).expect("added").licence = Some("CC-BY-4.0".to_owned());
        let marker = world.add_resource(&id, "file", ".mitcad/project.json");
        world.put_version(
            &marker,
            &ada,
            b"{\"format\": \"mitcad-project\", \"version\": 1}\n",
            &[],
        );
        let design_file = world.add_resource(&id, "file", file);
        world.put_version(&design_file, &ada, design.as_bytes(), &[]);
        id
    };
    let workshop = world.add_resource(&space, "folder", "Workshop");
    project(&mut world, &workshop, "Roof trusses", "truss.mitcad");
    world.add_resource(&space, "folder", "Archive");
    project(&mut world, &space, "Terrace", "deck.mitcad");
    project(&mut world, &space, "Lamp shade", "shade.mitcad");
    // The gallery's categories, for publishing (mitcad#2363).
    world.community.categories = ["Mechanical", "Household", "Tools", "Enclosures"]
        .map(str::to_owned)
        .to_vec();
    world.log.clear();
    world
}

/// `seeded_groups` with the paid tiers on, Ada on the "pro" plan and the
/// private project "Prototype jig" at her space's top.
pub fn seeded_groups_pro() -> World {
    let mut world = seeded_groups();
    let ada = world.accounts[0].id.clone();
    let space = world.accounts[0].personal_space.clone();
    world.paid_tiers = true;
    world.plans.insert(ada, "pro".to_owned());
    let jig = world.add_resource(&space, "project", "Prototype jig");
    world.private.insert(jig);
    world.log.clear();
    world
}
