// SPDX-License-Identifier: MIT
//! The fake service's Community library (mitcad#2776; the service's
//! mitcad-cloud#89, `api/openapi.yaml` tag `libraries`): the curated tree
//! of groups with synonyms and its `q` search, the catalogue of the
//! approved versions' components by group (its id or path, its subgroups
//! too) and words, a library's page with its versions' review states (the
//! publisher sees those in review and rejected ones), its placement, a
//! version's snapshot and blobs, a component's preview picture (its
//! catalogue card's `preview_url`, as the service's), and a project's
//! files sent as a version in review (the manifest checked, the library's
//! id kept for its first project, a version sent twice refused).
//!
//! A component's page has its votes, the caller's vote and its open
//! reports; a vote (`PUT .../vote`, an account's, one per component, none
//! on one's own library) and a report (`POST /reports` on a component, no
//! account needed) are kept in memory (mitcad#1962). `/fake/libraries`
//! lists both, and `/fake/library-votes` (`refuse`: `email_unverified` or
//! `account_too_new`, "" none) refuses votes as the service does.
//!
//! A version's `components` (mitcad#8141): each component's table of sizes
//! and 3D view, refused where the service refuses them (its limits, a view
//! that is no blob of the project's space), given back on the component's
//! page (`configuration`, `sizes`, `viewer_url`, the file at `.../viewer`)
//! and listed in `/fake/libraries`.
//!
//! The catalogue comes in pages (`limit`, at most 48, and `cursor`, the
//! answer's `next_cursor`), at most 480 components deep, as the service's.
//!
//! What it simplifies: no curators' queue or group proposals' endpoints;
//! the votes' score stays 0;
//! the test script's control `/fake/library-review` is the curator: it
//! approves (each manifest category placed in the group the control names
//! for its path, else the group of the same path, made when there is none)
//! or rejects with a reason, also per component, and puts a
//! `library_review` entry in the publisher's activity. `/fake/libraries`:
//! every library's versions with their states, and the tree's paths.
//! A preview's ETag is its picture's hash; `If-None-Match` with it gets
//! 304, and `/fake/library-previews` renders a library's current pictures
//! again without a new version, as the service may (mitcad#4684), or has
//! every picture refused (`refuse`: 503; `too_many`: 429 with that many
//! seconds of `Retry-After`, 0 none any more, mitcad#7304). `/fake/state`
//! counts the pictures asked for with an account's sign-in and without one
//! (`preview_reads`). `/fake/library-newer` approves a newer
//! version of a library with other pictures (mitcad#6793), also one for a
//! newer MitCad (`min_mitcad`, mitcad#7272), which only the version's
//! manifest names, as in the service.
//! `/fake/library-downloads` (`used_up`) has the daily download allowance
//! of every account used up, or not: a version's blobs are then refused
//! (429) in the service's words, its file list is not (mitcad#6917).
//! `/fake/library-add` adds a library with a design the test made, approved
//! at once (mitcad#6182).
//! `/fake/library-group-move` moves a group of the tree with its subgroups
//! (mitcad#6930, the service's mitcad-cloud#190): the placements follow, as
//! they name groups by their ids; each group gives its earlier paths
//! (`former_paths`), and an earlier path finds it unless another group has
//! that path now.
//!
//! Subscriber libraries (mitcad#6093, the service's mitcad-cloud#172): with
//! the subscriptions on, a version has an access level (`everyone`, `pro`,
//! `enterprise`), the catalogue lists closed libraries only when asked
//! (`subscriber=true`), and a closed version's file list and blobs need a
//! subscription in force that covers it (403 `subscription_required`), or
//! to be the library's publisher. `/fake/library-subscription` gives,
//! changes and ends an account's subscription; staff are not modelled.
//! Whether the application shows them at all (mitcad-cloud#177) is
//! `subscriber_libraries_shown` beside the groups, which
//! `/fake/library-shown` sets for every caller: true, false (then no answer
//! holds a closed library) or null (left out, as an older service does).

use std::collections::BTreeMap;

use mitcad_model::file::{empty_design, utc_text};
use mitcad_vcs::library::edit::{place_text, same_place, valid_library_version};
use mitcad_vcs::library::manifest::{
    LIBRARY_MANIFEST, Manifest, PART_LIBRARY_LICENSE, is_part_library_license, read_json,
};
use mitcad_vcs::library::snapshot::is_closed;
use serde_json::{Value, json};

use super::activity::NewEntry;
use super::{World, now};
use crate::fake::http::{Request, Response};
use crate::types::Role;

/// How deep the catalogue's pages go, as the service's listing depth.
const PAGE_DEPTH: usize = 480;

/// A group of the curated Community tree.
pub struct GroupRow {
    pub id: String,
    pub parent: Option<String>,
    pub name: String,
    /// Other names (lower case) `q` finds it by.
    pub synonyms: Vec<String>,
    /// The paths it had before it was moved.
    pub former: Vec<String>,
}

/// A file of a library version: its path, content blob and the blobs it
/// references (hash, size).
pub struct VersionFile {
    pub path: String,
    pub content: (String, u64),
    pub refs: Vec<(String, u64)>,
}

/// What the app read and made for a component of a version (mitcad#8141):
/// its table of sizes and its 3D view's blob (hash, size).
#[derive(Clone, Default)]
pub struct ComponentInput {
    pub configuration: Option<Value>,
    pub viewer: Option<(String, u64)>,
}

/// The largest 3D view the service takes (`libraries.max_viewer_bytes`).
const MAX_VIEWER_BYTES: u64 = 8_000_000;

/// What is wrong with a component's table (`ConfigTable`); None for a right
/// one.
fn table_problem(table: &Value) -> Option<&'static str> {
    let text = |value: &Value, most: usize| {
        value
            .as_str()
            .is_some_and(|text| text.chars().count() <= most)
    };
    let names = |value: &Value, most: usize| {
        value
            .as_array()
            .is_some_and(|names| names.len() <= most && names.iter().all(|name| text(name, 60)))
    };
    if !names(&table["options"], 16) {
        return Some("Its options are not right.");
    }
    if !table["columns"].is_null() && !names(&table["columns"], 64) {
        return Some("Its columns are not right.");
    }
    let known = |name: &str| {
        [&table["options"], &table["columns"]]
            .into_iter()
            .filter_map(Value::as_array)
            .flatten()
            .any(|column| column == name)
    };
    let Some(rows) = table["rows"].as_array() else {
        return Some("It has no rows.");
    };
    let right = rows.iter().all(|row| {
        text(&row["name"], 120)
            && row["values"].as_object().is_some_and(|values| {
                values
                    .iter()
                    .all(|(column, value)| known(column) && text(value, 200))
            })
    });
    if !right {
        return Some("Its rows are not right.");
    }
    let default = &table["default"];
    if !default.is_null() && !rows.iter().any(|row| row["name"] == *default) {
        return Some("Its default is none of its rows.");
    }
    None
}

/// A version sent.
pub struct LibraryVersionRow {
    pub version: String,
    /// `in_review`, `approved` or `rejected`.
    pub state: String,
    pub reason: String,
    /// The components a rejection names, with their reasons.
    pub rejected: Vec<(String, String)>,
    pub notes: String,
    pub manifest: Value,
    pub files: Vec<VersionFile>,
    pub created: u64,
    pub reviewed: Option<u64>,
    /// Who fetches it (mitcad#6093): `everyone`, `pro` or `enterprise`.
    pub access: String,
    /// What came with it for its components, by their ids (mitcad#8141).
    pub inputs: BTreeMap<String, ComponentInput>,
}

/// A placed category: the manifest's id and path, its group, the version
/// that placed it.
pub struct PlacementRow {
    pub category: String,
    pub path: String,
    pub group: String,
    pub version: String,
    pub updated: u64,
}

/// A library of the Community library.
pub struct LibraryRow {
    pub key: String,
    /// The project its versions come from (its first one).
    pub project: String,
    pub space: String,
    pub publisher: String,
    /// The service's staff marked it as MitCad's own (mitcad#7305).
    pub official: bool,
    /// Oldest first.
    pub versions: Vec<LibraryVersionRow>,
    pub placement: Vec<PlacementRow>,
}

#[derive(Default)]
pub struct LibraryWorld {
    pub groups: Vec<GroupRow>,
    pub libraries: Vec<LibraryRow>,
    /// How often `/fake/library-previews` rendered pictures again.
    pub renders: u32,
    /// The pictures are refused now (503, mitcad#6793).
    pub refuse_previews: bool,
    /// The pictures are refused now as too many requests, with this many
    /// seconds of `Retry-After` (429, mitcad#7304); 0: they are not.
    pub too_many_previews: u64,
    /// The pictures asked for with a sign-in and without one (mitcad#7304).
    pub preview_reads: (u32, u32),
    /// The accounts' downloads of the day are used up (429, mitcad#6917).
    pub downloads_used_up: bool,
    /// The votes, 1 or -1: by (library, component, account) (mitcad#1962).
    pub votes: BTreeMap<(String, String, String), i64>,
    /// The reports of components as they were sent, with their
    /// `reporter` (an account's name, null without one).
    pub reports: Vec<Value>,
    /// The code votes are refused with now, "" none.
    pub refuse_votes: String,
    /// The library subscriptions are on (mitcad#6093).
    pub subscriptions_on: bool,
    /// `subscriber_libraries_shown` of the groups' answer; None: left out.
    pub libraries_shown: Option<bool>,
    /// The groups' answer leaves `former_paths` out, as an older service's.
    pub former_paths_untold: bool,
    /// Fields the cards have besides the service's own: by a component's id
    /// (mitcad#7833).
    pub card_fields: BTreeMap<String, Value>,
    /// The groups count under `unit_system` and `standards_region` when asked
    /// (`components_shown`, mitcad#7833); false: they are not looked at, as
    /// an older service does.
    pub counts_by_choice: bool,
    /// Each account's subscription: its level and whether it is in force.
    pub subscriptions: BTreeMap<String, (String, bool)>,
}

impl LibraryWorld {
    /// Whether the answers hold the closed libraries: with the
    /// subscriptions on and unless the application is not to show them.
    fn closed_exist(&self) -> bool {
        self.subscriptions_on && self.libraries_shown != Some(false)
    }

    /// A component's votes as `me` sees them.
    fn vote_state(&self, me: Option<&str>, library: &str, component: &str) -> Value {
        let (mut ups, mut downs, mut mine) = (0, 0, 0);
        for ((of, on, account), value) in &self.votes {
            if of == library && on == component {
                if *value > 0 {
                    ups += 1;
                } else {
                    downs += 1;
                }
                if me == Some(account.as_str()) {
                    mine = *value;
                }
            }
        }
        json!({"ups": ups, "downs": downs, "score": 0.0, "my_vote": mine})
    }

    fn open_reports(&self, library: &str, component: &str) -> usize {
        let reference = format!("{library}/{component}");
        self.reports
            .iter()
            .filter(|r| r["ref"].as_str() == Some(reference.as_str()))
            .count()
    }
}

impl LibraryRow {
    /// The newest approved version.
    fn current(&self) -> Option<&LibraryVersionRow> {
        self.versions.iter().rev().find(|v| v.state == "approved")
    }
}

/// Whether the pickers' Units and Standards filters on these choices show a
/// card: one that says neither is always shown (mitcad#7833).
fn card_shown(card: &Value, units: Option<&str>, region: Option<&str>) -> bool {
    let other = |system: &str| Some(system) != units && system != "both";
    let by_units = units.is_none() || !card["unit_system"].as_str().is_some_and(other);
    let regions = card["standards_regions"].as_array();
    let of = |name: &str| regions.is_some_and(|list| list.iter().any(|r| r == name));
    by_units && region.is_none_or(|region| regions.is_none() || of(region) || of("international"))
}

fn not_found() -> Response {
    Response::error(
        404,
        "not_found",
        "It does not exist, or you cannot see it.",
        None,
    )
}

/// The refusal of a download once the account's allowance of the day is used
/// up, as the service words it (mitcad#6917).
fn downloads_used_up() -> Response {
    Response::error(
        429,
        "too_many_requests",
        "Your daily download allowance is used up. It starts again at midnight UTC.",
        Some(
            json!({"limit": "download.account", "limit_value": 1_000_000,
                    "retry_after_seconds": 3600}),
        ),
    )
}

/// The refusal of a closed version's content, as the service words it.
fn subscription_required(level: &str, signed_in: bool) -> Response {
    let (name, need) = if level == "enterprise" {
        ("Enterprise", "an Enterprise subscription")
    } else {
        ("Pro", "a Pro or Enterprise subscription")
    };
    let message = if signed_in {
        format!(
            "This library is for MitCad {name} subscribers: its pictures and details are public, \
             but fetching it needs {need}."
        )
    } else {
        format!(
            "This library is for MitCad {name} subscribers: sign in with an account that has \
             {need} to fetch it. Its pictures and details are public."
        )
    };
    Response::error(
        403,
        "subscription_required",
        &message,
        Some(json!({"level": level})),
    )
}

fn manifest_of(version: &LibraryVersionRow) -> Manifest {
    serde_json::from_value(version.manifest.clone()).unwrap_or_default()
}

/// The content blob of a version's file at `path`.
fn file_blob<'a>(version: &'a LibraryVersionRow, path: &str) -> Option<&'a str> {
    if path.is_empty() {
        return None;
    }
    version
        .files
        .iter()
        .find(|f| f.path == path)
        .map(|f| f.content.0.as_str())
}

/// Where a component's preview is served, as the service names it.
fn preview_url(library: &str, component: &str) -> String {
    format!("/api/v1/libraries/{library}/components/{component}/preview")
}

/// Where a component's 3D view is served (mitcad#8141).
fn viewer_url(library: &str, component: &str) -> String {
    format!("/api/v1/libraries/{library}/components/{component}/viewer")
}

/// The manifest's paths of a component's categories, its home first.
fn component_paths(manifest: &Manifest, id: &str) -> Vec<(String, String)> {
    manifest
        .component(id)
        .map(|c| {
            manifest
                .component_groups(c)
                .into_iter()
                .map(|g| (g.category.clone(), place_text(&g.names)))
                .collect()
        })
        .unwrap_or_default()
}

impl World {
    /// The path of names of a group.
    fn group_path(&self, id: &str) -> String {
        let mut names = Vec::new();
        let mut at = Some(id.to_owned());
        let mut steps = 0;
        while let Some(current) = at {
            let Some(group) = self.libraries.groups.iter().find(|g| g.id == current) else {
                break;
            };
            names.push(group.name.clone());
            at = group.parent.clone();
            steps += 1;
            if steps > 64 {
                break;
            }
        }
        names.reverse();
        names.join("/")
    }

    fn group_ref(&self, id: &str) -> Value {
        let name = self
            .libraries
            .groups
            .iter()
            .find(|g| g.id == id)
            .map(|g| g.name.clone())
            .unwrap_or_default();
        json!({"id": id, "name": name, "path": self.group_path(id)})
    }

    /// The group whose path is `path` (any case), else the one that had it.
    fn group_at(&self, path: &str) -> Option<String> {
        let groups = &self.libraries.groups;
        groups
            .iter()
            .find(|g| same_place(&self.group_path(&g.id), path))
            .or_else(|| {
                groups
                    .iter()
                    .find(|g| g.former.iter().any(|former| same_place(former, path)))
            })
            .map(|g| g.id.clone())
    }

    /// The group whose path is `path` (any case, an earlier one too), made
    /// level by level when `make` and it is not there.
    fn group_of_path(&mut self, path: &str, make: bool) -> Option<String> {
        if let Some(id) = self.group_at(path) {
            return Some(id);
        }
        let names: Vec<String> = path
            .split('/')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .collect();
        let mut parent: Option<String> = None;
        for name in names {
            let found = self
                .libraries
                .groups
                .iter()
                .find(|g| g.parent == parent && g.name.eq_ignore_ascii_case(&name))
                .map(|g| g.id.clone());
            let id = match found {
                Some(id) => id,
                None if make => {
                    let id = self.id();
                    self.libraries.groups.push(GroupRow {
                        id: id.clone(),
                        parent: parent.clone(),
                        name,
                        synonyms: Vec::new(),
                        former: Vec::new(),
                    });
                    id
                }
                None => return None,
            };
            parent = Some(id);
        }
        parent
    }

    /// Adds a group below `parent` (a path, "" the top); returns its id.
    pub fn add_community_group(&mut self, parent: &str, name: &str, synonyms: &[&str]) -> String {
        let parent = if parent.is_empty() {
            None
        } else {
            self.group_of_path(parent, true)
        };
        let id = self.id();
        self.libraries.groups.push(GroupRow {
            id: id.clone(),
            parent,
            name: name.to_owned(),
            synonyms: synonyms.iter().map(|s| s.to_lowercase()).collect(),
            former: Vec::new(),
        });
        id
    }

    /// Moves the group at `from` with its subgroups to `to`, whose last name
    /// it gets, the groups above it made when they are not there. A refusal's
    /// code otherwise: no group there, another group has that path, or a
    /// place under itself or without a name.
    pub fn move_community_group(&mut self, from: &str, to: &str) -> Result<(), &'static str> {
        let own = |world: &Self, path: &str| {
            let groups = &world.libraries.groups;
            groups
                .iter()
                .find(|g| same_place(&world.group_path(&g.id), path))
                .map(|g| g.id.clone())
        };
        let Some(moved) = own(self, from) else {
            return Err("not_found");
        };
        let names: Vec<&str> = to
            .split('/')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .collect();
        let Some((name, above)) = names.split_last() else {
            return Err("bad_request");
        };
        if own(self, to).is_some() {
            return Err("group_taken");
        }
        if (1..=above.len()).any(|depth| same_place(&above[..depth].join("/"), from)) {
            return Err("bad_request");
        }
        let before: Vec<(String, String)> = self
            .libraries
            .groups
            .iter()
            .filter(|g| self.in_group(&g.id, &moved))
            .map(|g| (g.id.clone(), self.group_path(&g.id)))
            .collect();
        let parent = self.group_of_path(&above.join("/"), true);
        // An earlier path of its own leads back to it.
        if before.iter().any(|(id, _)| parent.as_ref() == Some(id)) {
            return Err("bad_request");
        }
        for group in &mut self.libraries.groups {
            if group.id == moved {
                group.parent.clone_from(&parent);
                (*name).clone_into(&mut group.name);
            }
            if let Some((_, path)) = before.iter().find(|(id, _)| *id == group.id)
                && !group.former.contains(path)
            {
                group.former.push(path.clone());
            }
        }
        Ok(())
    }

    /// `/fake/library-group-move` (mitcad#6930): the curator moves the group
    /// `from` with its subgroups to the path `to`. `former_paths` false: the
    /// groups' answer leaves that field out from now on, as an older
    /// service's; true: it gives it again.
    pub(super) fn library_group_move_control(&mut self, body: &Value) -> Response {
        if let Some(told) = body["former_paths"].as_bool() {
            self.libraries.former_paths_untold = !told;
        }
        let from = body["from"].as_str().unwrap_or("");
        let to = body["to"].as_str().unwrap_or("");
        match self.move_community_group(from, to) {
            Ok(()) => Response::json(200, &json!({"from": from, "to": to})),
            Err(code) => {
                let status = match code {
                    "not_found" => 404,
                    "group_taken" => 409,
                    _ => 400,
                };
                Response::error(status, code, code, None)
            }
        }
    }

    /// Whether `group` is `ancestor` or below it.
    fn in_group(&self, group: &str, ancestor: &str) -> bool {
        let mut at = Some(group.to_owned());
        let mut steps = 0;
        while let Some(current) = at {
            if current == ancestor {
                return true;
            }
            at = self
                .libraries
                .groups
                .iter()
                .find(|g| g.id == current)
                .and_then(|g| g.parent.clone());
            steps += 1;
            if steps > 64 {
                return false;
            }
        }
        false
    }

    /// Whether `me` (None: signed out) may fetch the content of version
    /// `at` of a library (mitcad#6093).
    fn fetches(&self, me: Option<&str>, index: usize, at: &LibraryVersionRow) -> bool {
        if !is_closed(&at.access) {
            return true;
        }
        let Some(me) = me else {
            return false;
        };
        if me == self.libraries.libraries[index].publisher {
            return true;
        }
        self.libraries.subscriptions_on
            && self
                .libraries
                .subscriptions
                .get(me)
                .is_some_and(|(level, active)| {
                    *active && (*level == at.access || level == "enterprise")
                })
    }

    /// `GET /account/subscription`: 404 while the subscriptions are off.
    pub(super) fn account_subscription(&self, me: &str) -> Response {
        if !self.libraries.subscriptions_on {
            return not_found();
        }
        let answer = match self.libraries.subscriptions.get(me) {
            Some((level, active)) => json!({"active": active, "level": level}),
            None => json!({"active": false, "level": null}),
        };
        Response::json(200, &answer)
    }

    /// `/fake/library-subscription` (mitcad#6093): the subscription of the
    /// account `email` (left out: the one that signs in) becomes `level`
    /// (`pro` or `enterprise`) in force; without a level the one it has
    /// ends. `on` turns the subscriptions on or off.
    pub(super) fn library_subscription_control(&mut self, body: &Value) -> Response {
        if let Some(on) = body["on"].as_bool() {
            self.libraries.subscriptions_on = on;
        }
        let account = match body["email"].as_str() {
            Some(email) => match self.account_by_email(email) {
                Some(account) => account.id.clone(),
                None => return Response::error(404, "not_found", "no such account", None),
            },
            None => self.sign_in_as.clone(),
        };
        match body["level"].as_str() {
            Some(level) if is_closed(level) => {
                self.libraries
                    .subscriptions
                    .insert(account.clone(), (level.to_owned(), true));
            }
            Some(_) => return Response::error(400, "bad_request", "no such level", None),
            None => {
                if let Some(subscription) = self.libraries.subscriptions.get_mut(&account) {
                    subscription.1 = false;
                }
            }
        }
        Response::json(
            200,
            &json!({"on": self.libraries.subscriptions_on,
                    "subscription": self.libraries.subscriptions.get(&account)
                        .map(|(level, active)| json!({"level": level, "active": active}))}),
        )
    }

    /// `/fake/library-shown` (mitcad#6093): `shown` true, false or null.
    pub(super) fn library_shown_control(&mut self, body: &Value) -> Response {
        self.libraries.libraries_shown = body["shown"].as_bool();
        Response::json(200, &json!({"shown": self.libraries.libraries_shown}))
    }

    /// Makes version `version` of the library `key` one for subscribers of
    /// `access` (`everyone`: an open one). False when there is none.
    pub fn set_library_access(&mut self, key: &str, version: &str, access: &str) -> bool {
        let Some(index) = self.library_index(key) else {
            return false;
        };
        let row = self.libraries.libraries[index]
            .versions
            .iter_mut()
            .find(|v| v.version == version);
        match row {
            Some(row) => {
                row.access = access.to_owned();
                true
            }
            None => false,
        }
    }

    /// Marks the library `key` as MitCad's own, or takes the mark back, as
    /// the service's staff do. False when there is none.
    pub fn set_library_official(&mut self, key: &str, official: bool) -> bool {
        let Some(index) = self.library_index(key) else {
            return false;
        };
        self.libraries.libraries[index].official = official;
        true
    }

    /// The parts of closed libraries among a publication's `library_uses`
    /// (`SubscriberPart`, mitcad#6093).
    pub(super) fn subscriber_parts(&self, uses: &Value) -> Vec<Value> {
        uses.as_array()
            .into_iter()
            .flatten()
            .filter_map(|used| {
                let library = self.library_index(used["library"].as_str()?)?;
                let library = &self.libraries.libraries[library];
                let manifest = manifest_of(library.current()?);
                let component = manifest.component(used["component"].as_str()?)?;
                let licence = manifest.license_of(component)?;
                is_part_library_license(&licence).then(|| {
                    json!({"library": library.key, "library_name": manifest.name,
                           "component": component.id, "name": component.name,
                           "licence": licence})
                })
            })
            .collect()
    }

    /// The listed components: each approved library's current version's
    /// components, each card with its home group (null until placed) and its
    /// votes as `me` sees them, and beside it the groups of all its
    /// categories, which the tree counts it in and lists it under. A closed
    /// library's only when `subscriber` and the subscriptions are on
    /// (mitcad#6093).
    fn listed_components(
        &self,
        me: Option<&str>,
        subscriber: bool,
    ) -> Vec<(usize, Value, Vec<String>)> {
        let mut out = Vec::new();
        for (index, library) in self.libraries.libraries.iter().enumerate() {
            let Some(current) = library.current() else {
                continue;
            };
            if is_closed(&current.access) && !(subscriber && self.libraries.closed_exist()) {
                continue;
            }
            let manifest = manifest_of(current);
            for component in &manifest.components {
                let paths = component_paths(&manifest, &component.id);
                let placed = |category: &str| {
                    library
                        .placement
                        .iter()
                        .find(|p| p.category == category)
                        .map(|p| p.group.clone())
                };
                let group = paths.first().and_then(|(category, _)| placed(category));
                let groups: Vec<String> = paths
                    .iter()
                    .filter_map(|(category, _)| placed(category))
                    .collect();
                let home = paths.into_iter().next();
                // A preview when the version has the component's picture.
                let preview = file_blob(current, &component.preview)
                    .map(|_| preview_url(&library.key, &component.id));
                let input = current
                    .inputs
                    .get(&component.id)
                    .cloned()
                    .unwrap_or_default();
                let sizes = input
                    .configuration
                    .as_ref()
                    .and_then(|t| t["rows"].as_array());
                // Shown to those who may fetch the version.
                let viewer = input
                    .viewer
                    .as_ref()
                    .filter(|_| self.fetches(me, index, current))
                    .map(|_| viewer_url(&library.key, &component.id));
                let votes = self.libraries.vote_state(me, &library.key, &component.id);
                let mut card = json!({
                    "library": {"key": library.key, "name": manifest.name,
                                "official": library.official,
                                "version": current.version, "access": current.access},
                    "key": component.id,
                    "name": component.name,
                    "standard": component.standard,
                    "category": home.map(|(_, path)| path).unwrap_or_default(),
                    "group": group.as_deref().map(|g| self.group_ref(g)),
                    "licence": manifest.license_of(component).unwrap_or_default(),
                    "tags": component.keywords,
                    "rows": sizes.map_or(0, Vec::len), "ups": votes["ups"], "downs": votes["downs"],
                    "score": votes["score"], "my_vote": votes["my_vote"],
                    "verified": false,
                    "open_reports": self.libraries.open_reports(&library.key, &component.id),
                    "used_in": 0,
                    "preview_url": preview, "viewer_url": viewer,
                    "updated_at": utc_text(current.reviewed.unwrap_or(current.created)),
                });
                let more = self.libraries.card_fields.get(&component.id);
                for (field, value) in more.and_then(Value::as_object).into_iter().flatten() {
                    card[field.as_str()] = value.clone();
                }
                out.push((index, card, groups));
            }
        }
        out
    }

    fn library_version_json(version: &LibraryVersionRow) -> Value {
        let size: u64 = version
            .files
            .iter()
            .map(|f| f.content.1 + f.refs.iter().map(|r| r.1).sum::<u64>())
            .sum();
        let rejected: Vec<Value> = version
            .rejected
            .iter()
            .map(|(component, reason)| json!({"component": component, "reason": reason}))
            .collect();
        json!({
            "version": version.version, "notes": version.notes,
            "components": manifest_of(version).components.len(),
            "size_bytes": size, "created_at": utc_text(version.created),
            "hidden": false, "hidden_reason": "",
            "state": version.state, "review_reason": version.reason,
            "rejected_components": rejected,
            "reviewed_at": version.reviewed.map(utc_text),
            "access": version.access,
            "licence": manifest_of(version).license.unwrap_or_default(),
        })
    }

    /// A library's page as `me` (None: no sign-in) sees it; None when it
    /// may not.
    fn library_json(&self, me: Option<&str>, index: usize) -> Option<Value> {
        let library = &self.libraries.libraries[index];
        let sees_review = me == Some(library.publisher.as_str())
            || me.is_some_and(|me| {
                self.role(me, &library.project)
                    .is_some_and(Role::can_manage)
            });
        let current = library.current();
        if current.is_none() && !sees_review {
            return None;
        }
        let shown = current.or_else(|| library.versions.last())?;
        // With the subscriptions off, or while the application is not to
        // show them, a closed library does not exist to others than its
        // publisher (mitcad#6093).
        let hidden = |v: &LibraryVersionRow| {
            is_closed(&v.access) && !self.libraries.closed_exist() && !sees_review
        };
        if hidden(shown) {
            return None;
        }
        let manifest = manifest_of(shown);
        let versions: Vec<Value> = library
            .versions
            .iter()
            .rev()
            .filter(|v| (sees_review || v.state == "approved") && !hidden(v))
            .map(Self::library_version_json)
            .collect();
        let mut page = json!({
            "key": library.key, "name": manifest.name, "description": manifest.description,
            "licence": manifest.license.clone().unwrap_or_default(), "authors": manifest.authors,
            "official": library.official, "ups": 0, "downs": 0, "score": 0.0,
            "version": current.map(|c| c.version.clone()).unwrap_or_default(),
            "publisher": {"handle": "publisher", "name": self.name_of(&library.publisher)},
            "components": manifest.components.len(), "verified_components": 0, "my_vote": 0,
            "updated_at": utc_text(shown.created), "homepage": manifest.homepage,
            "can_see_review": sees_review, "followers": 0, "following": false, "comments": 0,
            "can_see_reports": false, "part_reports": 0, "versions": versions,
            "open_reports": 0, "hidden": false, "can_curate": false, "can_manage": sees_review,
            "can_mark_official": false, "url": format!("/libraries/{}", library.key),
        });
        if let Some(current) = current {
            page["current"] = Self::library_version_json(current);
        }
        page["access"] = json!(shown.access);
        page["can_fetch"] = json!(self.fetches(me, index, shown));
        Some(page)
    }

    fn library_index(&self, key: &str) -> Option<usize> {
        self.libraries.libraries.iter().position(|l| l.key == key)
    }

    /// The version `name` of a library (`latest`: the current approved
    /// one) when `me` may read it.
    fn readable_version(&self, me: Option<&str>, index: usize, name: &str) -> Option<usize> {
        let library = &self.libraries.libraries[index];
        let at = if name == "latest" {
            library
                .versions
                .iter()
                .rposition(|v| v.state == "approved")?
        } else {
            library.versions.iter().position(|v| v.version == name)?
        };
        let approved = library.versions[at].state == "approved";
        (approved || me == Some(library.publisher.as_str())).then_some(at)
    }

    /// The Community library's public calls; None for any other.
    pub(super) fn libraries_public(
        &mut self,
        request: &Request,
        parts: &[&str],
    ) -> Option<Response> {
        let me = self.caller(request);
        let me = me.as_deref();
        let response = match (request.method.as_str(), parts) {
            ("GET", ["community-groups"]) => {
                let q = request
                    .query
                    .get("q")
                    .map(|q| q.trim().to_lowercase())
                    .unwrap_or_default();
                // The tree counts the closed libraries' components too.
                let listed = self.listed_components(me, true);
                let mut items: Vec<Value> = self
                    .libraries
                    .groups
                    .iter()
                    .filter(|g| {
                        q.is_empty()
                            || g.name.to_lowercase().contains(&q)
                            || g.synonyms.iter().any(|s| s.contains(&q))
                    })
                    .map(|g| {
                        let path = self.group_path(&g.id);
                        let count = listed
                            .iter()
                            .filter(|(_, _, groups)| {
                                groups.iter().any(|group| self.in_group(group, &g.id))
                            })
                            .count();
                        let mut group = json!({"id": g.id, "parent_id": g.parent, "name": g.name,
                               "depth": path.matches('/').count(), "path": path,
                               "synonyms": g.synonyms, "components": count});
                        let asked = |name: &str| request.query.get(name).map(String::as_str);
                        let units = asked("unit_system");
                        let region = asked("standards_region");
                        if self.libraries.counts_by_choice && (units.is_some() || region.is_some())
                        {
                            group["components_shown"] = json!(
                                listed
                                    .iter()
                                    .filter(|(_, card, groups)| {
                                        groups.iter().any(|group| self.in_group(group, &g.id))
                                            && card_shown(card, units, region)
                                    })
                                    .count()
                            );
                        }
                        if !self.libraries.former_paths_untold {
                            group["former_paths"] = json!(g.former);
                        }
                        group
                    })
                    .collect();
                items.sort_by(|a, b| {
                    a["path"]
                        .as_str()
                        .unwrap_or("")
                        .to_lowercase()
                        .cmp(&b["path"].as_str().unwrap_or("").to_lowercase())
                });
                let mut tree = json!({"items": items});
                if let Some(shown) = self.libraries.libraries_shown {
                    tree["subscriber_libraries_shown"] =
                        json!(shown && self.libraries.subscriptions_on);
                }
                Response::json(200, &tree)
            }
            ("GET", ["library-components"]) => {
                let q = request
                    .query
                    .get("q")
                    .map(|q| q.trim().to_lowercase())
                    .unwrap_or_default();
                let category = request.query.get("category").cloned().unwrap_or_default();
                let only = request.query.get("library").cloned().unwrap_or_default();
                let limit = request
                    .query
                    .get("limit")
                    .and_then(|l| l.parse::<usize>().ok())
                    .unwrap_or(24)
                    .clamp(1, 48);
                let bad = |message: &str| Response::error(400, "bad_request", message, None);
                let offset = match request.query.get("cursor").map(|c| c.parse::<usize>()) {
                    None => 0,
                    Some(Ok(offset)) if offset < PAGE_DEPTH => offset,
                    Some(_) => return Some(bad("Not a cursor.")),
                };
                // A group by its id or its path (any case); one that names
                // no group finds nothing.
                let wanted = if category.is_empty() {
                    None
                } else {
                    let by_id = self
                        .libraries
                        .groups
                        .iter()
                        .any(|g| g.id == category)
                        .then(|| category.clone());
                    Some(by_id.or_else(|| self.group_of_path(&category, false)))
                };
                let subscriber =
                    request.query.get("subscriber").map(String::as_str) == Some("true");
                let items: Vec<Value> = self
                    .listed_components(me, subscriber)
                    .into_iter()
                    .filter(|(index, card, groups)| {
                        let library = &self.libraries.libraries[*index];
                        let in_wanted = match &wanted {
                            None => true,
                            Some(None) => false,
                            Some(Some(wanted)) => groups.iter().any(|g| self.in_group(g, wanted)),
                        };
                        let words = q.is_empty()
                            || [&card["name"], &card["standard"]]
                                .iter()
                                .filter_map(|v| v.as_str())
                                .any(|t| t.to_lowercase().contains(&q))
                            || card["tags"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                                .any(|t| t.to_lowercase().contains(&q));
                        in_wanted && words && (only.is_empty() || library.key == only)
                    })
                    .skip(offset)
                    .take(limit)
                    .map(|(_, card, _)| card)
                    .collect();
                // As the service: a full page has a next one, which may be
                // empty, down to the listing's depth.
                let end = offset + limit;
                let next = (items.len() == limit && end < PAGE_DEPTH).then(|| end.to_string());
                Response::json(200, &json!({"items": items, "next_cursor": next}))
            }
            ("GET", ["libraries", key]) => match self.library_index(key) {
                Some(index) => match self.library_json(me, index) {
                    Some(page) => Response::json(200, &page),
                    None => not_found(),
                },
                None => not_found(),
            },
            ("GET", ["libraries", key, "placement"]) => {
                let Some(index) = self.library_index(key) else {
                    return Some(not_found());
                };
                let library = &self.libraries.libraries[index];
                let items: Vec<Value> = library
                    .placement
                    .iter()
                    .map(|p| {
                        json!({"category": p.category, "path": p.path,
                               "group": self.group_ref(&p.group), "version": p.version,
                               "updated_at": utc_text(p.updated)})
                    })
                    .collect();
                let version = library
                    .current()
                    .map(|c| c.version.clone())
                    .unwrap_or_default();
                Response::json(
                    200,
                    &json!({"library": library.key, "version": version, "items": items}),
                )
            }
            ("GET", ["libraries", key, "versions", version]) => {
                let Some(index) = self.library_index(key) else {
                    return Some(not_found());
                };
                let Some(at) = self.readable_version(me, index, version) else {
                    return Some(not_found());
                };
                let library = &self.libraries.libraries[index];
                let row = &library.versions[at];
                if !self.fetches(me, index, row) {
                    return Some(if self.libraries.closed_exist() {
                        subscription_required(&row.access, me.is_some())
                    } else {
                        not_found()
                    });
                }
                let manifest = manifest_of(row);
                let viewers: Vec<Value> = row
                    .inputs
                    .iter()
                    .filter_map(|(id, input)| {
                        let (sha, size) = input.viewer.as_ref()?;
                        Some(json!({"component": id, "sha256": sha, "size": size,
                                    "url": viewer_url(&library.key, id)}))
                    })
                    .collect();
                let files: Vec<Value> = row
                    .files
                    .iter()
                    .map(|f| {
                        let mut blobs = vec![json!({"sha256": f.content.0, "size": f.content.1})];
                        blobs.extend(
                            f.refs
                                .iter()
                                .map(|(sha, size)| json!({"sha256": sha, "size": size})),
                        );
                        json!({"path": f.path, "content_sha256": f.content.0,
                               "content_size": f.content.1, "blobs": blobs})
                    })
                    .collect();
                Response::json(
                    200,
                    &json!({"library": library.key, "name": manifest.name,
                            "licence": manifest.license.clone().unwrap_or_default(),
                            "version": Self::library_version_json(row), "manifest": row.manifest,
                            "files": files, "viewers": viewers,
                            "blob_url": format!("/api/v1/libraries/{}/versions/{}/blobs/{{sha256}}",
                                                library.key, row.version)}),
                )
            }
            // A component's page (mitcad#1962): its card with what only
            // the page tells.
            ("GET", ["libraries", key, "components", component]) => {
                let Some((index, mut page, _)) =
                    self.listed_components(me, true)
                        .into_iter()
                        .find(|(index, card, _)| {
                            self.libraries.libraries[*index].key == *key
                                && card["key"].as_str() == Some(*component)
                        })
                else {
                    return Some(not_found());
                };
                let library = &self.libraries.libraries[index];
                if let Some(found) = library
                    .current()
                    .map(manifest_of)
                    .as_ref()
                    .and_then(|m| m.component(component))
                {
                    page["description"] = json!(found.description);
                    page["path"] = json!(found.path);
                }
                let table = library
                    .current()
                    .and_then(|current| current.inputs.get(*component))
                    .and_then(|input| input.configuration.as_ref());
                if let Some(table) = table {
                    let sizes: Vec<&Value> = table["rows"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|row| &row["name"])
                        .collect();
                    page["sizes"] = json!(sizes);
                    page["configuration"] = table.clone();
                }
                page["removed"] = json!(false);
                page["hidden"] = json!(false);
                Response::json(200, &page)
            }
            // A component's 3D view (mitcad#8141): of a closed version only
            // for those who may fetch it.
            ("GET", ["libraries", key, "components", component, "viewer"]) => {
                let Some(index) = self.library_index(key) else {
                    return Some(not_found());
                };
                let library = &self.libraries.libraries[index];
                let Some(current) = library.current() else {
                    return Some(not_found());
                };
                if !self.fetches(me, index, current) {
                    return Some(if self.libraries.closed_exist() {
                        subscription_required(&current.access, me.is_some())
                    } else {
                        not_found()
                    });
                }
                let view = current
                    .inputs
                    .get(*component)
                    .and_then(|input| input.viewer.as_ref())
                    .and_then(|(sha, _)| self.blobs.get(&(library.space.clone(), sha.clone())));
                match view {
                    Some(data) => Response {
                        status: 200,
                        headers: vec![("Content-Type".to_owned(), "model/gltf-binary".to_owned())],
                        body: data.clone(),
                    },
                    None => not_found(),
                }
            }
            // A report of a component (mitcad#1962): no account needed.
            ("POST", ["reports"]) => self.report_component(me, &request.json()),
            ("GET", ["libraries", key, "components", component, "preview"]) => {
                let reads = &mut self.libraries.preview_reads;
                if me.is_some() {
                    reads.0 += 1;
                } else {
                    reads.1 += 1;
                }
                if self.libraries.refuse_previews {
                    return Some(Response::empty(503));
                }
                if self.libraries.too_many_previews > 0 {
                    let mut refused = Response::empty(429);
                    refused.headers.push((
                        "Retry-After".to_owned(),
                        self.libraries.too_many_previews.to_string(),
                    ));
                    return Some(refused);
                }
                let Some(index) = self.library_index(key) else {
                    return Some(not_found());
                };
                let library = &self.libraries.libraries[index];
                let Some(current) = library.current() else {
                    return Some(not_found());
                };
                let picture = manifest_of(current)
                    .component(component)
                    .and_then(|c| file_blob(current, &c.preview))
                    .and_then(|sha| {
                        self.blobs
                            .get(&(library.space.clone(), sha.to_owned()))
                            .map(|data| (sha, data))
                    });
                match picture {
                    // Its ETag the picture's hash, and a request naming
                    // it answered 304, as the service's (mitcad#4684).
                    Some((sha, data)) => {
                        let etag = format!("\"{sha}\"");
                        if request.header("if-none-match") == Some(etag.as_str()) {
                            Response {
                                status: 304,
                                headers: vec![("ETag".to_owned(), etag)],
                                body: Vec::new(),
                            }
                        } else {
                            Response {
                                status: 200,
                                headers: vec![
                                    ("Content-Type".to_owned(), "image/png".to_owned()),
                                    ("ETag".to_owned(), etag),
                                ],
                                body: data.clone(),
                            }
                        }
                    }
                    None => not_found(),
                }
            }
            ("GET", ["libraries", key, "versions", version, "blobs", sha]) => {
                let Some(index) = self.library_index(key) else {
                    return Some(not_found());
                };
                let Some(at) = self.readable_version(me, index, version) else {
                    return Some(not_found());
                };
                let library = &self.libraries.libraries[index];
                if !self.fetches(me, index, &library.versions[at]) {
                    return Some(if self.libraries.closed_exist() {
                        subscription_required(&library.versions[at].access, me.is_some())
                    } else {
                        not_found()
                    });
                }
                if self.libraries.downloads_used_up {
                    return Some(downloads_used_up());
                }
                let named = library.versions[at]
                    .files
                    .iter()
                    .any(|f| f.content.0 == *sha || f.refs.iter().any(|r| r.0 == *sha));
                match self.blobs.get(&(library.space.clone(), (*sha).to_owned())) {
                    Some(data) if named => Response::bytes(data.clone()),
                    _ => not_found(),
                }
            }
            _ => return None,
        };
        Some(response)
    }

    /// The newest version of each of a project's files: path, content and
    /// references.
    fn project_files(&self, project: &str) -> Vec<VersionFile> {
        self.resources
            .values()
            .filter(|r| r.kind == "file" && r.parent.as_deref() == Some(project))
            .filter_map(|r| {
                let newest = self.versions.get(&r.id)?.last()?;
                Some(VersionFile {
                    path: r.name.clone(),
                    content: newest.content.clone(),
                    refs: newest.refs.clone(),
                })
            })
            .collect()
    }

    /// The `components` of a version sent to a library of `space`, checked as
    /// the service checks them: a component of the manifest each, a right
    /// table, and a 3D view that was uploaded and is not too large. `Err`:
    /// the refusal of the whole version.
    fn component_inputs(
        &self,
        space: &str,
        manifest: &Manifest,
        body: &Value,
    ) -> Result<BTreeMap<String, ComponentInput>, Response> {
        let mut inputs = BTreeMap::new();
        for sent in body["components"].as_array().into_iter().flatten() {
            let id = sent["id"].as_str().unwrap_or_default();
            let refuse = |words: &str| {
                let message = format!("Component “{id}”: {words}");
                Response::error(400, "bad_request", &message, None)
            };
            if manifest.component(id).is_none() {
                return Err(refuse("It is not in the manifest."));
            }
            let mut input = ComponentInput::default();
            let table = &sent["configuration"];
            if !table.is_null() {
                if let Some(problem) = table_problem(table) {
                    return Err(refuse(problem));
                }
                input.configuration = Some(table.clone());
            }
            let viewer = &sent["viewer"];
            if !viewer.is_null() {
                let sha256 = viewer["sha256"].as_str().unwrap_or_default().to_owned();
                let size = viewer["size"].as_u64().unwrap_or_default();
                if size > MAX_VIEWER_BYTES {
                    return Err(refuse("Its 3D view is too large."));
                }
                let stored = self.blobs.get(&(space.to_owned(), sha256.clone()));
                if stored.map(|data| data.len() as u64) != Some(size) {
                    return Err(refuse("Its 3D view was not uploaded."));
                }
                input.viewer = Some((sha256, size));
            }
            inputs.insert(id.to_owned(), input);
        }
        Ok(inputs)
    }

    /// `POST /projects/{id}/library-versions`: the project's files as a
    /// new version of its library, in review.
    pub(super) fn publish_library_version(
        &mut self,
        me: &str,
        project: &str,
        body: &Value,
    ) -> Response {
        let is_project = self
            .resources
            .get(project)
            .is_some_and(|r| r.kind == "project");
        let role = self.role(me, project);
        if !is_project || role.is_none() {
            return not_found();
        }
        if !role.is_some_and(Role::can_manage) {
            return Response::error(
                403,
                "forbidden",
                "Only a project's Manager may send its library.",
                None,
            );
        }
        let check = |problems: Vec<String>| {
            let message = if problems.len() == 1 {
                format!("The library check found a problem: {}", problems[0])
            } else {
                format!(
                    "The library check found {} problems. The first: {}",
                    problems.len(),
                    problems[0]
                )
            };
            Response::error(
                400,
                "library_check",
                &message,
                Some(json!({"problems": problems})),
            )
        };
        let files = self.project_files(project);
        let space = self.resources[project].space.clone();
        let Some(manifest_file) = files.iter().find(|f| f.path == LIBRARY_MANIFEST) else {
            return Response::error(
                400,
                "no_manifest",
                "The project has no mitcad-library.json at its top.",
                None,
            );
        };
        let Some(raw) = self
            .blobs
            .get(&(space.clone(), manifest_file.content.0.clone()))
        else {
            return not_found();
        };
        let manifest: Manifest = match read_json(raw, LIBRARY_MANIFEST) {
            Ok(manifest) => manifest,
            Err(_) => {
                return check(vec!["The manifest is not valid JSON.".to_owned()]);
            }
        };
        let mut problems = Vec::new();
        if manifest.license.as_deref().is_none_or(str::is_empty) {
            problems.push("The library has no license.".to_owned());
        }
        if manifest.name.trim().is_empty() {
            problems.push("Give the library a name of 1 to 200 characters.".to_owned());
        }
        if !valid_library_version(&manifest.library_version) {
            problems.push("The library_version must be a version such as 1.0.0.".to_owned());
        }
        if manifest.components.is_empty() {
            problems.push("The library has no components.".to_owned());
        }
        for component in &manifest.components {
            if !files.iter().any(|f| f.path == component.path) {
                problems.push(format!(
                    "Component “{}”: “{}” is not in the project.",
                    component.name, component.path
                ));
            }
        }
        // The pictures of its ready connections (the service's
        // mitcad-cloud#229).
        for connection in &manifest.connections {
            let preview = connection["preview"].as_str().unwrap_or_default();
            if !preview.is_empty() && !files.iter().any(|f| f.path == preview) {
                problems.push(format!(
                    "Connection “{}”: “{preview}” is not in the project. Upload it.",
                    connection["name"].as_str().unwrap_or_default()
                ));
            }
        }
        if !problems.is_empty() {
            return check(problems);
        }
        let inputs = match self.component_inputs(&space, &manifest, body) {
            Ok(inputs) => inputs,
            Err(refusal) => return refusal,
        };
        let index = match self.library_index(&manifest.id) {
            Some(index) if self.libraries.libraries[index].project != project => {
                return Response::error(
                    409,
                    "library_taken",
                    "Another project publishes a library with this id.",
                    None,
                );
            }
            Some(index) => index,
            None => {
                self.libraries.libraries.push(LibraryRow {
                    key: manifest.id.clone(),
                    project: project.to_owned(),
                    space,
                    publisher: me.to_owned(),
                    official: false,
                    versions: Vec::new(),
                    placement: Vec::new(),
                });
                self.libraries.libraries.len() - 1
            }
        };
        let library = &mut self.libraries.libraries[index];
        if library
            .versions
            .iter()
            .any(|v| v.version == manifest.library_version)
        {
            return Response::error(
                409,
                "version_exists",
                "This version of the library was sent before. Give it a newer version.",
                None,
            );
        }
        library.versions.push(LibraryVersionRow {
            version: manifest.library_version.clone(),
            state: "in_review".to_owned(),
            reason: String::new(),
            rejected: Vec::new(),
            notes: body["notes"].as_str().unwrap_or("").to_owned(),
            manifest: serde_json::to_value(&manifest).unwrap_or(Value::Null),
            files,
            created: now(),
            reviewed: None,
            access: "everyone".to_owned(),
            inputs,
        });
        match self.library_json(Some(me), index) {
            Some(page) => Response::json(201, &page),
            None => not_found(),
        }
    }

    /// `GET /account/libraries`.
    pub(super) fn my_libraries(&self, me: &str) -> Response {
        let items: Vec<Value> = self
            .libraries
            .libraries
            .iter()
            .filter(|l| l.publisher == me)
            .filter_map(|l| {
                let newest = l.versions.last()?;
                let manifest = manifest_of(newest);
                Some(json!({
                    "key": l.key, "name": manifest.name,
                    "licence": manifest.license.clone().unwrap_or_default(),
                    "version": l.current().map(|c| c.version.clone()).unwrap_or_default(),
                    "newest_version": newest.version, "newest_state": newest.state,
                    "newest_reason": newest.reason, "official": l.official, "hidden": false,
                    "ups": 0, "downs": 0, "score": 0.0, "project_id": l.project,
                    "updated_at": utc_text(newest.created),
                }))
            })
            .collect();
        Response::json(200, &json!({"items": items}))
    }

    /// The curator's answer (`/fake/library-review`): `library`, `version`
    /// (the newest in review when left out), `decision` (`approve` or
    /// `reject`), `reason`, `components` (`component`, `reason`) and
    /// `groups` (a manifest path → the group's path it goes to).
    pub(super) fn library_review_control(&mut self, body: &Value) -> Response {
        let key = body["library"].as_str().unwrap_or("");
        let Some(index) = self.library_index(key) else {
            return Response::error(404, "not_found", "no such library", None);
        };
        let wanted = body["version"].as_str().map(str::to_owned);
        let Some(at) = self.libraries.libraries[index]
            .versions
            .iter()
            .rposition(|v| {
                v.state == "in_review" && wanted.as_ref().is_none_or(|w| *w == v.version)
            })
        else {
            return Response::error(409, "not_in_review", "no version in review", None);
        };
        let approve = body["decision"].as_str() == Some("approve");
        let reason = body["reason"].as_str().unwrap_or("").to_owned();
        if !approve && reason.trim().is_empty() {
            return Response::error(400, "bad_request", "a rejection needs a reason", None);
        }
        let mut placed = Vec::new();
        if approve {
            let manifest = manifest_of(&self.libraries.libraries[index].versions[at]);
            let mut categories: Vec<(String, String)> = Vec::new();
            for component in &manifest.components {
                for pair in component_paths(&manifest, &component.id) {
                    if !categories.contains(&pair) {
                        categories.push(pair);
                    }
                }
            }
            for (category, path) in categories {
                let target = body["groups"]
                    .as_object()
                    .and_then(|groups| {
                        groups
                            .iter()
                            .find(|(from, _)| same_place(from, &path))
                            .and_then(|(_, to)| to.as_str())
                    })
                    .map_or_else(|| path.clone(), str::to_owned);
                if let Some(group) = self.group_of_path(&target, true) {
                    placed.push((category, path, group));
                }
            }
        }
        let version = self.libraries.libraries[index].versions[at].version.clone();
        let publisher = self.libraries.libraries[index].publisher.clone();
        let name = manifest_of(&self.libraries.libraries[index].versions[at]).name;
        let row = &mut self.libraries.libraries[index].versions[at];
        row.state = if approve { "approved" } else { "rejected" }.to_owned();
        row.reason = if approve {
            String::new()
        } else {
            reason.clone()
        };
        row.rejected = body["components"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|_| !approve)
            .filter_map(|c| {
                Some((
                    c["component"].as_str()?.to_owned(),
                    c["reason"].as_str().unwrap_or("").to_owned(),
                ))
            })
            .collect();
        row.reviewed = Some(now());
        let library = &mut self.libraries.libraries[index];
        for (category, path, group) in placed {
            library.placement.retain(|p| p.category != category);
            library.placement.push(PlacementRow {
                category,
                path,
                group,
                version: version.clone(),
                updated: now(),
            });
        }
        let title = if approve {
            format!("Your library {name} {version} was approved")
        } else {
            format!("Your library {name} {version} was not approved")
        };
        let link = format!("/libraries/{key}");
        self.add_activity(
            &publisher,
            &NewEntry {
                kind: "library_review",
                actor: "MitCad curators",
                actor_handle: None,
                title: &title,
                detail: &reason,
                link: &link,
                subject_kind: "library",
                subject_ref: key,
                read: false,
            },
            0,
        );
        let state = self.libraries.libraries[index].versions[at].state.clone();
        Response::json(
            200,
            &json!({"library": key, "version": version, "state": state}),
        )
    }

    /// `/fake/library-previews` (mitcad#4684): the service renders the
    /// pictures of `library`'s current version again, without a new
    /// version: each component's preview a new picture (160 x 120, another
    /// colour) at the same address, with a new ETag. With `refuse` it only
    /// has every picture refused (true) or sent again (false), with
    /// `too_many` refused as too many requests for that many seconds at a
    /// time (0: sent again, mitcad#7304).
    pub(super) fn library_previews_control(&mut self, body: &Value) -> Response {
        if let Some(seconds) = body["too_many"].as_u64() {
            self.libraries.too_many_previews = seconds;
            return Response::json(200, &json!({"too_many": seconds}));
        }
        if let Some(refuse) = body["refuse"].as_bool() {
            self.libraries.refuse_previews = refuse;
            return Response::json(200, &json!({"refuse": refuse}));
        }
        // A library without an approved version is none of the catalogue's.
        let key = body["library"].as_str().unwrap_or("");
        let Some((index, at)) = self.library_index(key).and_then(|index| {
            self.libraries.libraries[index]
                .versions
                .iter()
                .rposition(|v| v.state == "approved")
                .map(|at| (index, at))
        }) else {
            return Response::error(404, "not_found", "no such library", None);
        };
        let rendered = self.render_previews(index, at, 160, 120);
        let version = &self.libraries.libraries[index].versions[at].version;
        Response::json(
            200,
            &json!({"library": key, "version": version, "previews": rendered}),
        )
    }

    /// `/fake/library-downloads` (mitcad#6917): `used_up` true or false.
    pub(super) fn library_downloads_control(&mut self, body: &Value) -> Response {
        self.libraries.downloads_used_up = body["used_up"].as_bool() == Some(true);
        Response::json(200, &json!({"used_up": self.libraries.downloads_used_up}))
    }

    /// New pictures of `width` x `height` for the components of the version
    /// `at` of the library `index`; how many.
    fn render_previews(&mut self, index: usize, at: usize, width: u32, height: u32) -> u32 {
        self.libraries.renders += 1;
        let renders = self.libraries.renders;
        let library = &mut self.libraries.libraries[index];
        let space = library.space.clone();
        let row = &mut library.versions[at];
        let previews: Vec<String> = manifest_of(row)
            .components
            .iter()
            .map(|c| c.preview.clone())
            .filter(|p| !p.is_empty())
            .collect();
        let mut rendered = 0u32;
        for file in row.files.iter_mut().filter(|f| previews.contains(&f.path)) {
            let data = super::community::picture(width, height, renders + rendered);
            let sha = crate::workcopy::sha256_hex(&data);
            file.content = (sha.clone(), data.len() as u64);
            self.blobs.insert((space.clone(), sha), data);
            rendered += 1;
        }
        rendered
    }

    /// `/fake/library-newer` (mitcad#6793): `library`'s current version
    /// approved again as the newer `version`, its designs the same and its
    /// pictures others, `width` wide (3:4 high). With `min_mitcad` its
    /// manifest names the oldest MitCad that can use it (mitcad#7272).
    pub(super) fn library_newer_control(&mut self, body: &Value) -> Response {
        let key = body["library"].as_str().unwrap_or("");
        let version = body["version"].as_str().unwrap_or("");
        let Some(index) = self.library_index(key) else {
            return Response::error(404, "not_found", "no such library", None);
        };
        let library = &self.libraries.libraries[index];
        let Some(current) = library.current().filter(|c| c.version != version) else {
            return Response::error(409, "version_taken", "The name is taken.", None);
        };
        if !valid_library_version(version) {
            return Response::error(400, "bad_request", "not a version", None);
        }
        let design = manifest_of(current)
            .components
            .first()
            .and_then(|c| file_blob(current, &c.path))
            .and_then(|sha| self.blobs.get(&(library.space.clone(), sha.to_owned())))
            .map(|data| String::from_utf8_lossy(data).into_owned())
            .unwrap_or_default();
        let access = current.access.clone();
        let mut manifest = current.manifest.clone();
        manifest["library_version"] = json!(version);
        if let Some(manifest) = manifest.as_object_mut() {
            manifest.remove("min_mitcad");
            if let Some(oldest) = body.get("min_mitcad") {
                manifest.insert("min_mitcad".to_owned(), oldest.clone());
            }
        }
        self.add_approved_version(key, &manifest, &design);
        self.set_library_access(key, version, &access);
        let at = self.libraries.libraries[index].versions.len() - 1;
        let width = body["width"]
            .as_u64()
            .and_then(|w| u32::try_from(w).ok())
            .unwrap_or(200)
            .clamp(16, 1024);
        let rendered = self.render_previews(index, at, width, width * 3 / 4);
        Response::json(
            200,
            &json!({"library": key, "version": version, "previews": rendered}),
        )
    }

    /// `/fake/library-add` (mitcad#6182): a library of Ben Example approved
    /// at once: its `manifest` and `design`, the design file's JSON, which
    /// every component of it gets. For a design the scenarios have none of
    /// (one with a table of sizes).
    pub(super) fn library_add_control(&mut self, body: &Value) -> Response {
        let manifest = &body["manifest"];
        let ben = self
            .account_by_email("ben@example.invalid")
            .map(|account| account.id.clone());
        let (Some(ben), Some(key), true) =
            (ben, manifest["id"].as_str(), body["design"].is_object())
        else {
            return Response::error(400, "bad_request", "no manifest or design", None);
        };
        if self.library_index(key).is_some() {
            return Response::error(409, "library_taken", "the library is there", None);
        }
        let key = self.add_approved_library(&ben, manifest, &body["design"].to_string());
        // Files of its own beside or instead of that design (mitcad#7161):
        // `files`, their texts by their paths.
        for (path, text) in body["files"].as_object().into_iter().flatten() {
            if let Some(text) = text.as_str() {
                self.put_library_file(&key, &ben, path, text.as_bytes());
            }
        }
        Response::json(200, &json!({"library": key}))
    }

    /// Puts a file into the newest version of the library `key`, in place of
    /// the one of its path.
    fn put_library_file(&mut self, key: &str, publisher: &str, path: &str, data: &[u8]) {
        let Some(index) = self.library_index(key) else {
            return;
        };
        let project = self.libraries.libraries[index].project.clone();
        let file = self.add_resource(&project, "file", path);
        self.put_version(&file, publisher, data, &[]);
        let sha = crate::workcopy::sha256_hex(data);
        if let Some(version) = self.libraries.libraries[index].versions.last_mut() {
            version.files.retain(|kept| kept.path != path);
            version.files.push(VersionFile {
                path: path.to_owned(),
                content: (sha, data.len() as u64),
                refs: Vec::new(),
            });
        }
    }

    /// `PUT /libraries/{key}/components/{component}/vote`.
    pub(super) fn vote_component(
        &mut self,
        me: &str,
        key: &str,
        component: &str,
        body: &Value,
    ) -> Response {
        let Some(value) = body["value"].as_i64().filter(|v| (-1..=1).contains(v)) else {
            return Response::error(
                400,
                "bad_request",
                "Vote up (1), down (-1) or take the vote back (0).",
                None,
            );
        };
        match self.libraries.refuse_votes.as_str() {
            "email_unverified" => {
                return Response::error(
                    403,
                    "email_unverified",
                    "Verify your e-mail address to vote: open the link we sent you, or ask for a new one under Account.",
                    None,
                );
            }
            "account_too_new" => {
                return Response::error(
                    403,
                    "account_too_new",
                    "New accounts can vote 3 days after signing up. You can report a problem with a component now.",
                    Some(json!({"vote_from": "2026-12-24T12:00:00Z"})),
                );
            }
            _ => {}
        }
        let listed = self.library_index(key).filter(|index| {
            self.libraries.libraries[*index]
                .current()
                .is_some_and(|v| manifest_of(v).component(component).is_some())
        });
        let Some(index) = listed else {
            return not_found();
        };
        if self.libraries.libraries[index].publisher == me {
            return Response::error(
                403,
                "own_library",
                "You cannot vote on your own library; others' votes rank it.",
                None,
            );
        }
        let vote = (key.to_owned(), component.to_owned(), me.to_owned());
        if value == 0 {
            self.libraries.votes.remove(&vote);
        } else {
            self.libraries.votes.insert(vote, value);
        }
        Response::json(200, &self.libraries.vote_state(Some(me), key, component))
    }

    /// `POST /reports` on a component: kept as it was sent.
    fn report_component(&mut self, me: Option<&str>, body: &Value) -> Response {
        if body["good_faith"].as_bool() != Some(true) {
            return Response::error(
                400,
                "bad_request",
                "Confirm that you believe in good faith that the report is accurate and complete.",
                None,
            );
        }
        let reference = body["ref"].as_str().unwrap_or("");
        let known = body["kind"].as_str() == Some("component")
            && reference.split_once('/').is_some_and(|(key, component)| {
                self.library_index(key).is_some_and(|index| {
                    self.libraries.libraries[index]
                        .current()
                        .is_some_and(|v| manifest_of(v).component(component).is_some())
                })
            });
        if !known {
            return Response::error(
                404,
                "not_found",
                "Could not report it: it is not available any more.",
                None,
            );
        }
        let mut report = body.clone();
        report["reporter"] = json!(me.map(|me| self.name_of(me)));
        self.libraries.reports.push(report);
        Response::empty(201)
    }

    /// `/fake/library-votes`: `refuse` votes with that code, "" none.
    pub(super) fn library_votes_control(&mut self, body: &Value) -> Response {
        body["refuse"]
            .as_str()
            .unwrap_or("")
            .clone_into(&mut self.libraries.refuse_votes);
        Response::json(200, &json!({"refuse": self.libraries.refuse_votes}))
    }

    /// `/fake/libraries`: every library's versions with their states, the
    /// tree's paths, and the votes and reports of components.
    pub(super) fn libraries_control(&self) -> Response {
        let libraries: Vec<Value> = self
            .libraries
            .libraries
            .iter()
            .map(|l| {
                let versions: Vec<Value> = l
                    .versions
                    .iter()
                    .map(|v| {
                        // What came with it for its components (mitcad#8141).
                        let components: serde_json::Map<String, Value> = v
                            .inputs
                            .iter()
                            .map(|(id, input)| {
                                let viewer = input.viewer.as_ref().map(|(_, size)| size);
                                let kept = json!({"configuration": input.configuration,
                                                  "viewer": viewer});
                                (id.clone(), kept)
                            })
                            .collect();
                        json!({"version": v.version, "state": v.state, "notes": v.notes,
                               "components": components})
                    })
                    .collect();
                json!({"key": l.key, "versions": versions,
                       "placement": l.placement.iter().map(|p| json!({"category": p.category,
                           "group": self.group_path(&p.group)})).collect::<Vec<_>>()})
            })
            .collect();
        let mut groups: Vec<String> = self
            .libraries
            .groups
            .iter()
            .map(|g| self.group_path(&g.id))
            .collect();
        groups.sort();
        let votes: Vec<Value> = self
            .libraries
            .votes
            .iter()
            .map(|((library, component, account), value)| {
                json!({"library": library, "component": component,
                       "account": self.name_of(account), "value": value})
            })
            .collect();
        Response::json(
            200,
            &json!({"libraries": libraries, "groups": groups, "votes": votes,
                    "reports": self.libraries.reports}),
        )
    }

    /// A library version's files as versions of `project`'s files (a file
    /// of the same path gets a new version): the manifest, the licence,
    /// each component's design (`design`) and its preview picture.
    fn put_library_files(
        &mut self,
        project: &str,
        publisher: &str,
        manifest: &Value,
        design: &str,
    ) -> Vec<VersionFile> {
        let mut files = Vec::new();
        let mut put = |world: &mut Self, path: &str, data: &[u8]| {
            let kept = world
                .resources
                .values()
                .find(|r| {
                    r.kind == "file" && r.parent.as_deref() == Some(project) && r.name == path
                })
                .map(|r| r.id.clone());
            let file = kept.unwrap_or_else(|| world.add_resource(project, "file", path));
            world.put_version(&file, publisher, data, &[]);
            let sha = crate::workcopy::sha256_hex(data);
            files.push(VersionFile {
                path: path.to_owned(),
                content: (sha, data.len() as u64),
                refs: Vec::new(),
            });
        };
        put(self, LIBRARY_MANIFEST, manifest.to_string().as_bytes());
        put(self, "LICENSE", b"MIT\n");
        for (seed, component) in manifest["components"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            if let Some(path) = component["path"].as_str() {
                put(self, path, design.as_bytes());
            }
            // Its preview: a picture of its own.
            if let Some(path) = component["preview"].as_str().filter(|p| !p.is_empty()) {
                let seed = u32::try_from(seed).unwrap_or(0);
                put(self, path, &super::community::picture(128, 96, seed));
            }
        }
        files
    }

    /// A newer version of the library `key`, approved at once (mitcad#4192,
    /// the scenario `library-versions`): its files new versions of the
    /// library's project's files, each component's design `design`. False
    /// when there is no such library.
    pub fn add_approved_version(&mut self, key: &str, manifest: &Value, design: &str) -> bool {
        let Some(index) = self.library_index(key) else {
            return false;
        };
        let project = self.libraries.libraries[index].project.clone();
        let publisher = self.libraries.libraries[index].publisher.clone();
        let files = self.put_library_files(&project, &publisher, manifest, design);
        self.libraries.libraries[index]
            .versions
            .push(LibraryVersionRow {
                version: manifest["library_version"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned(),
                state: "approved".to_owned(),
                reason: String::new(),
                rejected: Vec::new(),
                notes: "A newer version".to_owned(),
                manifest: manifest.clone(),
                files,
                created: now(),
                reviewed: Some(now()),
                access: "everyone".to_owned(),
                inputs: BTreeMap::new(),
            });
        true
    }

    /// An approved library of `publisher` in a new project of their
    /// personal space, its components placed by their paths, each
    /// component's design `design`.
    pub fn add_approved_library(
        &mut self,
        publisher: &str,
        manifest: &Value,
        design: &str,
    ) -> String {
        let space = self
            .accounts
            .iter()
            .find(|a| a.id == publisher)
            .map(|a| a.personal_space.clone())
            .expect("the publisher's account");
        let name = manifest["name"].as_str().unwrap_or("Library").to_owned();
        let project = self.add_resource(&space, "project", &name);
        self.resources.get_mut(&project).expect("added").licence =
            manifest["license"].as_str().map(str::to_owned);
        let files = self.put_library_files(&project, publisher, manifest, design);
        let parsed: Manifest = serde_json::from_value(manifest.clone()).unwrap_or_default();
        let key = parsed.id.clone();
        let mut placement = Vec::new();
        for component in &parsed.components {
            for (category, path) in component_paths(&parsed, &component.id) {
                if placement
                    .iter()
                    .any(|p: &PlacementRow| p.category == category)
                {
                    continue;
                }
                if let Some(group) = self.group_of_path(&path, true) {
                    placement.push(PlacementRow {
                        category,
                        path,
                        group,
                        version: parsed.library_version.clone(),
                        updated: now(),
                    });
                }
            }
        }
        self.libraries.libraries.push(LibraryRow {
            key: key.clone(),
            project,
            space,
            publisher: publisher.to_owned(),
            official: false,
            versions: vec![LibraryVersionRow {
                version: parsed.library_version.clone(),
                state: "approved".to_owned(),
                reason: String::new(),
                rejected: Vec::new(),
                notes: "First version".to_owned(),
                manifest: manifest.clone(),
                files,
                created: now(),
                reviewed: Some(now()),
                access: "everyone".to_owned(),
                inputs: BTreeMap::new(),
            }],
            placement,
        });
        key
    }
}

/// The seeded world (`seeded`) with the Community library (the UI tests'
/// scenario `libraries`, mitcad#2776):
///
/// - the curated tree Fasteners (synonyms hardware), Fasteners/Screws
///   (synonyms bolts), Fasteners/Nuts, Bearings and Brackets (synonyms
///   angles, mounts);
/// - Ben Example's approved library `example-bolts` 1.0.0 ("Example
///   bolts", MIT) with the Hex bolt in Fasteners/Screws and its preview
///   picture, in his project "Example bolts".
pub fn seeded_libraries() -> World {
    library_world(&empty_design(), &["1.0.0"])
}

/// A design with one body, a 20 x 10 x 5 mm block (design file format 1,
/// read as any design): what the scenario `library-versions` serves as
/// the Hex bolt's design, so that Insert from Library places it.
const BLOCK_DESIGN: &str = r#"{
  "format": "mitcad",
  "version": 1,
  "parameters": [
    { "name": "d1", "value": 20.0 },
    { "name": "d2", "value": 10.0 },
    { "name": "d3", "value": 5.0 }
  ],
  "features": [
    { "type": "sketch", "name": "Sketch1", "shapes": [
      { "type": "rectangle", "corner": [0.0, 0.0], "width": "d1", "height": "d2" }
    ] },
    { "type": "extrude", "name": "Extrude1", "sketch": "Sketch1", "profile": 0,
      "distance": "d3", "operation": "new_body" }
  ]
}
"#;

/// The scenario `libraries` with two approved versions of `example-bolts`
/// (mitcad#4192): 1.0.0 and the newer 1.1.0, the catalogue's current; the
/// Hex bolt's design a block that can be placed.
pub fn seeded_library_versions() -> World {
    library_world(BLOCK_DESIGN, &["1.0.0", "1.1.0"])
}

/// The scenarios' world: the tree of groups and Ben Example's library
/// `example-bolts` approved at each of `versions` (oldest first).
fn library_world(design: &str, versions: &[&str]) -> World {
    let mut world = super::seeded();
    world.add_community_group("", "Fasteners", &["hardware"]);
    world.add_community_group("Fasteners", "Screws", &["bolts"]);
    world.add_community_group("Fasteners", "Nuts", &[]);
    world.add_community_group("", "Bearings", &[]);
    world.add_community_group("", "Brackets", &["angles", "mounts"]);
    let ben = world
        .account_by_email("ben@example.invalid")
        .expect("Ben")
        .id
        .clone();
    let manifest = |version: &str| {
        json!({"format": "mitcad-library", "version": 1, "id": "example-bolts",
               "name": "Example bolts", "license": "MIT", "library_version": version,
               "categories": [{"id": "screws", "name": "Fasteners/Screws"}],
               "components": [{"id": "hex-bolt", "path": "screws/hex-bolt.mitcad",
                               "name": "Hex bolt", "standard": "ISO 4017",
                               "category": "screws", "keywords": ["bolt", "hexagon"],
                               "preview": "previews/hex-bolt.png"}]})
    };
    let (first, newer) = versions.split_first().expect("a version");
    world.add_approved_library(&ben, &manifest(first), design);
    for version in newer {
        world.add_approved_version("example-bolts", &manifest(version), design);
    }
    world.log.clear();
    world
}

/// A design with two sizes, a round pin 10 mm across and 20 mm (`M10x20`)
/// or 30 mm long (`M10x30`): what the subscriber libraries of the scenario
/// `subscriber-libraries` hold.
const PIN_DESIGN: &str = r#"{
  "format": "mitcad",
  "version": 2,
  "units": { "length": "mm", "angle": "deg" },
  "parameters": [
    { "name": "Length", "expression": "20 mm", "unit": "mm", "value": 20.0 },
    { "name": "d1", "expression": "10 mm", "unit": "mm", "value": 10.0,
      "comment": "Sketch1 diameter", "owner": "F1" },
    { "name": "d2", "expression": "Length", "unit": "mm", "value": 20.0,
      "comment": "Extrude1 distance", "owner": "F2" }
  ],
  "configurations": {
    "options": ["Length"], "closed": true, "parameters": [], "default": "M10x20",
    "rows": [
      { "name": "M10x20", "values": { "Length": "20 mm" } },
      { "name": "M10x30", "values": { "Length": "30 mm" } }
    ]
  },
  "features": [
    { "uid": "F1", "name": "Sketch1", "type": "sketch", "plane": "xy",
      "entities": [
        { "id": "c1", "type": "circle", "center": "p2", "radius": 5.0 },
        { "id": "p2", "type": "point", "at": [0.0, 0.0], "fixed": true }
      ],
      "dimensions": [{ "id": "k1", "type": "diameter", "curve": "c1", "value": "d1" }] },
    { "uid": "F2", "name": "Extrude1", "type": "extrude",
      "profiles": [{ "sketch": "F1", "region": "r{c1}" }],
      "extent": { "type": "distance", "distance": "d2" }, "operation": "new_body" }
  ],
  "bodies": [{ "uid": "F2.b0", "name": "Body1" }]
}
"#;

/// The scenario `libraries` with the library subscriptions on and two
/// libraries for subscribers (mitcad#6093), published by Ben Example:
/// `precision-pins` 1.0.0 for Pro ("Precision pins": the Dowel pin in
/// Fasteners/Pins) and `machine-pins` 1.0.0 for Enterprise ("Machine
/// pins": the Index pin there), both in two sizes and marked as MitCad's own
/// (mitcad#7305), which `example-bolts` is not. Ada Example, who signs in,
/// has no subscription until `/fake/library-subscription` gives one.
pub fn seeded_subscriber_libraries() -> World {
    let mut world = library_world(BLOCK_DESIGN, &["1.0.0"]);
    world.libraries.subscriptions_on = true;
    world.libraries.libraries_shown = Some(true);
    let ben = world
        .account_by_email("ben@example.invalid")
        .expect("Ben")
        .id
        .clone();
    for (key, component, access) in [
        ("precision-pins", "dowel-pin", "pro"),
        ("machine-pins", "index-pin", "enterprise"),
    ] {
        world.add_approved_library(
            &ben,
            &subscriber_manifest(key, component, "1.0.0"),
            PIN_DESIGN,
        );
        world.set_library_access(key, "1.0.0", access);
        world.set_library_official(key, true);
    }
    world.log.clear();
    world
}

/// The manifest of one of the scenario's subscriber libraries.
fn subscriber_manifest(key: &str, component: &str, version: &str) -> Value {
    let words = |id: &str| {
        let text = id.replace('-', " ");
        let mut letters = text.chars();
        letters.next().map_or_else(String::new, |first| {
            first.to_uppercase().collect::<String>() + letters.as_str()
        })
    };
    json!({"format": "mitcad-library", "version": 1, "id": key, "name": words(key),
           "license": PART_LIBRARY_LICENSE, "library_version": version,
           "authors": ["MitCad"],
           "categories": [{"id": "pins", "name": "Fasteners/Pins"}],
           "components": [{"id": component, "path": format!("pins/{component}.mitcad"),
                           "name": words(component), "standard": "ISO 2338",
                           "category": "pins", "keywords": ["pin"],
                           "designation": "{standard} {config}",
                           "preview": format!("previews/{component}.png")}]})
}

impl World {
    /// A newer version of the scenario's Pro library `precision-pins`,
    /// approved at once, for subscribers of `access`.
    pub fn add_precision_pins(&mut self, version: &str, access: &str) {
        let mut manifest = subscriber_manifest("precision-pins", "dowel-pin", version);
        if !is_closed(access) {
            manifest["license"] = json!("MIT");
        }
        assert!(self.add_approved_version("precision-pins", &manifest, PIN_DESIGN));
        self.set_library_access("precision-pins", version, access);
    }
}
