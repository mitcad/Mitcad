// SPDX-License-Identifier: MIT
//! The Community library of MitCad Cloud (mitcad#2776; the service's
//! mitcad-cloud#89, `api/openapi.yaml` tag `libraries`): the curated tree
//! of groups and its search by name and synonyms, the catalogue's
//! components by group or words, a library's versions with their review
//! states, its curated placement, what a new version changes against the
//! last approved one, sending a library of one's own as a new version
//! (in review), and a version fetched into the library cache when one of
//! its components is inserted.
//!
//! A library is the unit sent, not a design: its folder (a library of
//! one's own, `mitcad-library.json` with its designs and previews) is
//! copied into a working copy of a MitCad Cloud project kept for it on
//! this computer (`stage`), uploaded there, and the project's files are
//! sent as a version. The version is in review: nobody else sees it until
//! a curator approves it; a rejection gives the curator's reason, also
//! per component. Publish Design to MitCad Cloud is different: it makes a
//! design a project of its own at once (`crate::publish`).
//!
//! The catalogue, the tree, a library's page and its placement are public:
//! their calls go without a sign-in, or with the account's (as the
//! community's, [`crate::community::public`]). Sending a version needs an
//! account. A fetched version becomes a commit of the library cache's
//! clone of its address (`<service>/libraries/<id>`,
//! `mitcad_vcs::library::LibraryCache::keep_snapshot`), so the component
//! is pinned in the design as every library component is.
//!
//! MitCad's own libraries for Pro and Enterprise subscribers (mitcad#6093;
//! the service's mitcad-cloud#172): their pictures and metadata are public
//! and listed when the search asks (`subscriber`); each version has its
//! access level, and only a subscription that covers it downloads it. The
//! service alone decides that, before any file: its refusal is the class
//! `subscription_required`. A version in the library cache is answered from
//! there and never asked about, whatever became of the subscription.
//!
//! The curated placement of a library got is kept beside its clone
//! (mitcad#6930, `mitcad_vcs::library::placement`), so its components stay
//! in the groups the catalogue lists them in, also offline.
//!
//! The JSON commands (`core/model-api/src/reference/linked-designs.md`, "Library Manager
//! and the Community library"): `community_groups`, `library_components`,
//! `library_info`, `my_libraries`, `library_placement`, `library_changes`,
//! `library_submit` and `community_library_fetch`. A web page's link to a
//! component (`mitcad://library/insert`, [`crate::link`], mitcad#6182) is
//! looked up by [`link_target`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mitcad_vcs::library::edit::{place_text, submit_problems};
use mitcad_vcs::library::index::LIBRARY_INDEX;
use mitcad_vcs::library::manifest::{LIBRARY_MANIFEST, Manifest, read_json};
use mitcad_vcs::library::placement::Placement;
use mitcad_vcs::library::snapshot::is_closed;
use mitcad_vcs::library::{LibraryCache, LibraryRepo};
use mitcad_vcs::remote::Control;
use serde_json::{Value, json};

use crate::community::{has_account, json_of, public};
use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Service, encode};
use crate::session;
use crate::turns;
use crate::types::Role;
use crate::workcopy::{self, Origin, WorkingCopy};

/// The longest search text the catalogue and the tree take.
pub const MAX_QUERY: usize = 100;
/// A page's most components (the service's maximum).
pub const MAX_LIMIT: u32 = 48;
/// The largest file of a library version downloaded.
const MAX_FILE: u64 = 64 << 20;

pub(crate) fn text<'a>(command: &'a Value, name: &str) -> Option<&'a str> {
    command
        .get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub(crate) fn needed<'a>(command: &'a Value, name: &str) -> Result<&'a str> {
    text(command, name).ok_or_else(|| CloudError::invalid(format!("the command needs \"{name}\"")))
}

/// Whether `id` is a library's id in the Community library: 2 to 64 of
/// `a-z`, `0-9` and `-`, as manifests have them.
pub fn is_library(id: &str) -> bool {
    (2..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether `id` is a component's id as the service takes it: 1 to 64
/// letters, digits, `.`, `_` and `-`, starting with a letter or digit.
pub fn is_component(id: &str) -> bool {
    id.len() <= 64
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Whether `text` names a library's version as the service takes it: one
/// to four numbers of at most nine digits (`2.0.0`, also `v2.0.0`), and a
/// label after `-` (`2.0.0-rc1`), 1 to 40 letters, digits, `.` and `-`
/// starting with a letter or digit.
pub fn is_version(text: &str) -> bool {
    let text = text.strip_prefix('v').unwrap_or(text);
    let (numbers, label) = match text.split_once('-') {
        Some((numbers, label)) => (numbers, Some(label)),
        None => (text, None),
    };
    numbers.split('.').count() <= 4
        && numbers
            .split('.')
            .all(|n| (1..=9).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
        && label.is_none_or(|label| {
            label.len() <= 40
                && label.starts_with(|c: char| c.is_ascii_alphanumeric())
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        })
}

/// A library's id as a path segment ([`is_library`]).
pub(crate) fn library_segment(id: &str) -> Result<String> {
    if is_library(id) {
        Ok(id.to_owned())
    } else {
        Err(CloudError::invalid("not a library of MitCad Cloud"))
    }
}

/// A version (`1.2.0`) as a path segment.
fn version_segment(version: &str) -> Result<String> {
    if !version.is_empty()
        && version.len() <= 64
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+' | b'_'))
    {
        Ok(encode(version))
    } else {
        Err(CloudError::invalid("not a version of a library"))
    }
}

/// The address a fetched library is known by in designs and in the
/// library cache: `<service>/libraries/<id>`.
pub fn library_url(service: &Service, library: &str) -> String {
    format!("{}/libraries/{library}", service.address)
}

/// `GET /community-groups`: the curated tree, or with `q` the groups whose
/// name or synonyms hold it. Beside them `subscriber_libraries_shown`
/// (mitcad#6093, the service's mitcad-cloud#177): whether the application
/// shows the caller the Pro and Enterprise libraries at all; false when the
/// service does not say it.
pub fn groups(service: &Service, q: &str) -> Result<Value> {
    let q: String = q.trim().chars().take(MAX_QUERY).collect();
    let path = if q.is_empty() {
        "community-groups".to_owned()
    } else {
        format!("community-groups?q={}", encode(&q))
    };
    let mut tree: Value = public(service, &path, json_of)?;
    if let Some(tree) = tree.as_object_mut() {
        let shown = tree.get(LIBRARIES_SHOWN).and_then(Value::as_bool) == Some(true);
        tree.insert(LIBRARIES_SHOWN.to_owned(), json!(shown));
    }
    Ok(tree)
}

/// The field of the groups' answer that shows the caller the Pro and
/// Enterprise libraries.
const LIBRARIES_SHOWN: &str = "subscriber_libraries_shown";

/// What the catalogue is asked: words, a group (its id or path), a
/// library, a page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComponentSearch {
    pub text: String,
    pub category: String,
    pub library: String,
    /// MitCad's Pro and Enterprise libraries too (mitcad#6093); without it
    /// the service lists the open ones only.
    pub subscriber: bool,
    pub cursor: String,
    pub limit: u32,
}

impl ComponentSearch {
    /// `library-components?q=…&category=…&limit=24`.
    pub fn path(&self) -> String {
        let mut query = Vec::new();
        let text: String = self.text.trim().chars().take(200).collect();
        if !text.is_empty() {
            query.push(format!("q={}", encode(&text)));
        }
        let category: String = self.category.trim().chars().take(200).collect();
        if !category.is_empty() {
            query.push(format!("category={}", encode(&category)));
        }
        if !self.library.is_empty() {
            query.push(format!("library={}", encode(&self.library)));
        }
        if self.subscriber {
            query.push("subscriber=true".to_owned());
        }
        let limit = if self.limit == 0 {
            24
        } else {
            self.limit.min(MAX_LIMIT)
        };
        query.push(format!("limit={limit}"));
        if !self.cursor.is_empty() {
            query.push(format!("cursor={}", encode(&self.cursor)));
        }
        format!("library-components?{}", query.join("&"))
    }
}

/// `GET /library-components`: one page of the catalogue.
pub fn components(service: &Service, search: &ComponentSearch) -> Result<Value> {
    let mut page: Value = public(service, &search.path(), json_of)?;
    if page["next_cursor"].as_str().is_some_and(str::is_empty) {
        page["next_cursor"] = Value::Null;
    }
    Ok(page)
}

/// `GET /libraries/{ref}`: the library's page, with its versions and their
/// review states as the caller may see them.
pub fn library(service: &Service, library: &str) -> Result<Value> {
    public(
        service,
        &format!("libraries/{}", library_segment(library)?),
        json_of,
    )
}

/// The access level of a version, a card or a page (mitcad#6093);
/// `everyone` for a service that names none.
fn access_of(value: &Value) -> &str {
    value["access"].as_str().unwrap_or("everyone")
}

/// Whether a subscription of level `have` ("" none) opens a version of
/// level `need`: Enterprise includes the Pro libraries.
fn covers(have: &str, need: &str) -> bool {
    match need {
        "pro" => is_closed(have),
        "enterprise" => have == "enterprise",
        _ => true,
    }
}

/// The level of the account's subscription in force: "" for none, also
/// signed out; None when the service did not say.
fn subscription_level(service: &Service) -> Option<String> {
    if !has_account(service) {
        return Some(String::new());
    }
    match session::with_api(service, |api| api.get_json("account/subscription")) {
        Ok(record) if record["active"].as_bool() == Some(true) => {
            Some(record["level"].as_str().unwrap_or("").to_owned())
        }
        Ok(_) => Some(String::new()),
        // The subscriptions are off.
        Err(error) if error.class == ErrorClass::NotFound => Some(String::new()),
        Err(_) => None,
    }
}

/// Marks each version of a library's page with `can_fetch` (mitcad#6093):
/// whether the caller may download it; null when it is not known (the
/// download then says). The page itself says so of its current version
/// only, so that the account's subscription is asked (once, `level`) for a
/// version that does not follow from it.
fn mark_fetchable(page: &mut Value, level: impl Fn() -> Option<String>) {
    let shown = if page["current"].is_object() {
        access_of(&page["current"]).to_owned()
    } else {
        access_of(page).to_owned()
    };
    let allowed = page["can_fetch"].as_bool();
    let manages = page["can_manage"].as_bool() == Some(true);
    let mut asked: Option<Option<String>> = None;
    for version in page["versions"].as_array_mut().into_iter().flatten() {
        let need = access_of(version).to_owned();
        let opened = is_closed(&shown) && allowed == Some(true) && covers(&shown, &need);
        let fetch = if !is_closed(&need) || manages || opened {
            Some(true)
        } else if is_closed(&shown) && allowed == Some(false) && covers(&need, &shown) {
            Some(false)
        } else {
            asked
                .get_or_insert_with(&level)
                .as_deref()
                .map(|have| covers(have, &need))
        };
        version["can_fetch"] = json!(fetch);
    }
}

/// The newest version sent and its review, from a library's page: its
/// `version`, `state` (`in_review`, `approved` or `rejected`), the
/// curator's `reason` and the components a rejection names (`rejected`).
pub fn newest_review(library: &Value) -> Value {
    let Some(newest) = library["versions"].as_array().and_then(|v| v.first()) else {
        return Value::Null;
    };
    json!({
        "version": newest["version"],
        "state": newest["state"].as_str().unwrap_or("approved"),
        "reason": newest["review_reason"].as_str().unwrap_or(""),
        "rejected": newest["rejected_components"].as_array().cloned().unwrap_or_default(),
        "created_at": newest["created_at"],
        "reviewed_at": newest["reviewed_at"],
    })
}

/// The newest approved version's name, from a library's page ("" none).
pub fn approved_version(library: &Value) -> String {
    if let Some(current) = library["current"]["version"].as_str() {
        return current.to_owned();
    }
    library["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|v| v["state"].as_str().is_none_or(|s| s == "approved"))
        .and_then(|v| v["version"].as_str())
        .unwrap_or("")
        .to_owned()
}

/// `GET /libraries/{ref}/placement`: where the library's categories went
/// in the Community tree; a library never approved has none.
pub fn placement(service: &Service, library: &str) -> Result<Value> {
    let path = format!("libraries/{}/placement", library_segment(library)?);
    match public(service, &path, json_of) {
        Err(error) if error.class == ErrorClass::NotFound => {
            Ok(json!({"library": library, "version": "", "items": []}))
        }
        other => other,
    }
}

/// Keeps a placement read (mitcad#6930) beside the library's clone in the
/// library cache `cache`, so that its components stay in the curated groups
/// once it is got: whether it changed what was kept; None when it was not
/// kept, what was kept before standing.
fn keep_placement(
    cache: &LibraryCache,
    service: &Service,
    library: &str,
    answer: &Value,
) -> Option<bool> {
    let placement = Placement::of_answer(answer)?;
    cache
        .keep_placement(&library_url(service, library), &placement)
        .ok()
}

/// `library_placement`: the placement; with `cache`, the library cache's
/// folder, it is kept there too, `changed` telling whether the groups of the
/// library's components changed.
fn placement_command(service: &Service, command: &Value) -> Result<Value> {
    let library = needed(command, "library")?;
    let mut answer = placement(service, library)?;
    if let Some(cache) = text(command, "cache") {
        let kept = keep_placement(&LibraryCache::new(cache), service, library, &answer);
        answer["changed"] = json!(kept == Some(true));
    }
    Ok(answer)
}

/// `GET /libraries/{ref}/versions/{version}`: a version's manifest and
/// files (`latest`: the current approved one).
pub fn snapshot(service: &Service, library: &str, version: &str) -> Result<Value> {
    let path = format!(
        "libraries/{}/versions/{}",
        library_segment(library)?,
        version_segment(version)?
    );
    public(service, &path, json_of)
}

/// What a link names that the service does not have, by `code`
/// (`library_missing`, `version_missing`, `component_missing`), which the
/// app says in words.
fn missing(code: &str, message: &str) -> CloudError {
    CloudError::new(ErrorClass::NotFound, message).with_detail(json!({"code": code}))
}

/// `link_target` of `mitcad://library/insert` (mitcad#6182): the component
/// a web page's link names, looked up in the library's page and in the
/// manifest of that version, without a sign-in; none of the library's files
/// is fetched. `target` has `kind` `library_component`, `title` (the
/// component's name), `author` (the publisher's), the `library` (`key`,
/// `name`, its `versions` as `library_info` lists them), the `component` as
/// the catalogue's card gives one, at the link's version, and the link's
/// `version`, `row` (null without one) and `copy`. Whether the version has
/// that row shows once its files are here: the table is in the design.
pub fn link_target(
    service: &Service,
    library: &str,
    version: &str,
    component: &str,
    row: Option<&str>,
    copy: bool,
) -> Result<Value> {
    let gone = |error: CloudError, code: &str, message: &str| match error.class {
        ErrorClass::NotFound | ErrorClass::Forbidden => missing(code, message),
        _ => error,
    };
    let page = self::library(service, library).map_err(|error| {
        gone(
            error,
            "library_missing",
            "the library is not in the Community library",
        )
    })?;
    // Only what Insert from Library offers: approved, and not hidden as
    // broken.
    let offered = page["versions"].as_array().into_iter().flatten().find(|v| {
        v["version"].as_str() == Some(version)
            && v["state"].as_str().is_none_or(|s| s == "approved")
            && v["hidden"].as_bool() != Some(true)
    });
    let no_version = "the Community library does not offer that version of the library";
    let Some(offered) = offered else {
        return Err(missing("version_missing", no_version));
    };
    let snapshot = snapshot(service, library, version)
        .map_err(|error| gone(error, "version_missing", no_version))?;
    let manifest: Manifest =
        serde_json::from_value(snapshot["manifest"].clone()).map_err(|_| {
            CloudError::new(
                ErrorClass::Other,
                "MitCad Cloud sent a library version that cannot be read",
            )
        })?;
    let Some(found) = manifest.component(component) else {
        return Err(missing(
            "component_missing",
            "the component is not in that version of the library",
        ));
    };
    let category = manifest
        .component_groups(found)
        .first()
        .map(|group| place_text(&group.names))
        .unwrap_or_default();
    // Where the service serves a component's picture, as its cards name it.
    let preview = if found.preview.is_empty() {
        Value::Null
    } else {
        json!(format!(
            "/api/v1/libraries/{library}/components/{component}/preview"
        ))
    };
    Ok(json!({"target": {
        "kind": "library_component",
        "title": found.name,
        "author": page["publisher"]["name"].as_str().unwrap_or_default(),
        "library": {"key": library, "name": manifest.name, "versions": page["versions"]},
        "component": {
            "library": {"key": library, "name": manifest.name, "version": version,
                        "official": page["official"].as_bool().unwrap_or(false),
                        "access": access_of(offered)},
            "key": found.id, "name": found.name, "standard": found.standard,
            "category": category, "licence": manifest.license_of(found).unwrap_or_default(),
            "tags": found.keywords, "preview_url": preview,
        },
        "version": version, "row": row, "copy": copy,
    }}))
}

fn bytes_of(response: reqwest::blocking::Response) -> Result<Vec<u8>> {
    use std::io::Read;
    if !response.status().is_success() {
        return Err(crate::http::failure(response));
    }
    let mut data = Vec::new();
    response
        .take(MAX_FILE + 1)
        .read_to_end(&mut data)
        .map_err(|e| {
            CloudError::new(ErrorClass::Network, format!("the download broke off: {e}"))
        })?;
    if data.len() as u64 > MAX_FILE {
        return Err(CloudError::new(
            ErrorClass::TooLarge,
            "a file of the library is larger than MitCad takes",
        ));
    }
    Ok(data)
}

/// One blob of a version.
fn blob(service: &Service, library: &str, version: &str, sha256: &str) -> Result<Vec<u8>> {
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CloudError::invalid("not a file of the library"));
    }
    let path = format!(
        "libraries/{}/versions/{}/blobs/{sha256}",
        library_segment(library)?,
        version_segment(version)?
    );
    let data = public(service, &path, bytes_of)?;
    if workcopy::sha256_hex(&data) != sha256.to_ascii_lowercase() {
        return Err(CloudError::new(
            ErrorClass::Other,
            "a file of the library arrived damaged",
        ));
    }
    Ok(data)
}

fn read_manifest(dir: &Path) -> Result<Manifest> {
    let data = std::fs::read(dir.join(LIBRARY_MANIFEST))
        .map_err(|e| CloudError::io("the library's manifest cannot be read", &e))?;
    read_json(&data, LIBRARY_MANIFEST).map_err(CloudError::invalid)
}

/// The files of a library folder that make its version: the manifest, the
/// index of its designs when it has one (mitcad#6102), its licence's text,
/// each component's design and previews.
fn library_files(dir: &Path, manifest: &Manifest) -> Vec<String> {
    let mut paths = vec![LIBRARY_MANIFEST.to_owned()];
    if dir.join(LIBRARY_INDEX).is_file() {
        paths.push(LIBRARY_INDEX.to_owned());
    }
    for licence in ["LICENSE", "LICENSE.md", "LICENSE.txt"] {
        if dir.join(licence).is_file() {
            paths.push(licence.to_owned());
        }
    }
    for component in &manifest.components {
        let mut add = |path: &str| {
            if !path.is_empty() && !paths.iter().any(|p| p == path) {
                paths.push(path.to_owned());
            }
        };
        add(&component.path);
        add(&component.preview);
        for preview in component.row_previews.values() {
            add(preview);
        }
    }
    paths
}

/// What a new version of the library in `dir` changes against the last
/// approved one (`approved`: its snapshot, None for a library never
/// approved): components `added`, `removed` and `changed` (by their ids;
/// changed: their manifest entry or a file of theirs), and the library's
/// `fields` that changed.
pub fn changes(dir: &Path, manifest: &Manifest, approved: Option<&Value>) -> Value {
    let Some(approved) = approved else {
        let added: Vec<&str> = manifest.components.iter().map(|c| c.id.as_str()).collect();
        return json!({"added": added, "removed": [], "changed": [], "fields": [], "base_version": ""});
    };
    let before: Manifest = serde_json::from_value(approved["manifest"].clone()).unwrap_or_default();
    let hashes: BTreeMap<&str, &str> = approved["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| Some((f["path"].as_str()?, f["content_sha256"].as_str()?)))
        .collect();
    let file_changed = |path: &str| -> bool {
        if path.is_empty() {
            return false;
        }
        let now = std::fs::read(dir.join(path))
            .map(|data| workcopy::sha256_hex(&data))
            .unwrap_or_default();
        hashes.get(path).copied() != Some(now.as_str())
    };
    let mut added = Vec::new();
    let mut changed = Vec::new();
    for component in &manifest.components {
        match before.component(&component.id) {
            None => added.push(component.id.clone()),
            Some(old) => {
                let files_changed = file_changed(&component.path)
                    || file_changed(&component.preview)
                    || component.row_previews.values().any(|p| file_changed(p));
                if old != component || files_changed {
                    changed.push(component.id.clone());
                }
            }
        }
    }
    let removed: Vec<&str> = before
        .components
        .iter()
        .filter(|c| manifest.component(&c.id).is_none())
        .map(|c| c.id.as_str())
        .collect();
    let mut fields = Vec::new();
    if before.name != manifest.name {
        fields.push("name");
    }
    if before.description != manifest.description {
        fields.push("description");
    }
    if before.license != manifest.license {
        fields.push("licence");
    }
    if before.homepage != manifest.homepage {
        fields.push("homepage");
    }
    if before.authors != manifest.authors {
        fields.push("authors");
    }
    json!({"added": added, "removed": removed, "changed": changed, "fields": fields,
           "base_version": approved["version"]["version"].as_str().unwrap_or("")})
}

/// The versions of a library's page by their names, with their states.
fn versions_sent(library: &Value) -> Vec<(String, String)> {
    library["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            Some((
                v["version"].as_str()?.to_owned(),
                v["state"].as_str().unwrap_or("approved").to_owned(),
            ))
        })
        .collect()
}

/// `library_changes`: what sending the library in `dir` now would bring
/// (against the last approved version), what the Community library still
/// needs of it (`missing`, words), and the newest version's review.
fn changes_command(service: &Service, command: &Value) -> Result<Value> {
    let dir = PathBuf::from(needed(command, "dir")?);
    let manifest = read_manifest(&dir)?;
    let mut missing = submit_problems(&manifest);
    let page = match library(service, &manifest.id) {
        Ok(page) => Some(page),
        Err(error) if error.class == ErrorClass::NotFound => None,
        Err(error) => return Err(error),
    };
    let approved = page.as_ref().map(approved_version).unwrap_or_default();
    let snapshot = if approved.is_empty() {
        None
    } else {
        Some(snapshot(service, &manifest.id, &approved)?)
    };
    let version = manifest.library_version.trim();
    if let Some(page) = &page
        && !version.is_empty()
        && versions_sent(page).iter().any(|(sent, _)| sent == version)
    {
        missing.push("This version was sent before: give the library a newer version.".to_owned());
    }
    let mut answer = changes(&dir, &manifest, snapshot.as_ref());
    answer["missing"] = json!(missing);
    answer["library"] = json!(manifest.id);
    answer["version"] = json!(version);
    answer["review"] = page.as_ref().map_or(Value::Null, newest_review);
    answer["published"] = json!(page.is_some());
    Ok(answer)
}

/// The words a refusal of a version comes with: the service's own
/// sentence for a library check, a taken id, a version sent before, a
/// project that is not public.
fn refusal(error: CloudError) -> CloudError {
    in_service_words(
        error,
        &[
            "library_check",
            "reserved_name",
            "version_exists",
            "not_public",
            "no_manifest",
            "library_taken",
        ],
    )
}

/// A refusal with one of `codes` in the service's own sentence (its short
/// `message`); any other as it is.
pub(crate) fn in_service_words(error: CloudError, codes: &[&str]) -> CloudError {
    if !error.code().is_some_and(|code| codes.contains(&code)) {
        return error;
    }
    let said = error
        .detail
        .as_ref()
        .and_then(|d| d.get("message"))
        .and_then(Value::as_str)
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|text| !text.is_empty() && text.chars().count() <= 600);
    match said {
        Some(words) => CloudError {
            message: words,
            ..error
        },
        None => error,
    }
}

/// `library_submit`: the library in `dir` sent to the Community library as
/// a new version, in review. Its files are copied into the working copy
/// `stage` (made the first time, a public project with the library's
/// name and licence in `parent_id`, else the account's personal space),
/// uploaded, and the project's files sent with `notes`.
fn submit_command(service: &Service, command: &Value, control: Option<&Control>) -> Result<Value> {
    let dir = PathBuf::from(needed(command, "dir")?);
    let stage = PathBuf::from(needed(command, "stage")?);
    let notes: String = text(command, "notes")
        .unwrap_or("")
        .chars()
        .take(4000)
        .collect();
    let manifest = read_manifest(&dir)?;
    let missing = submit_problems(&manifest);
    if let Some(first) = missing.first() {
        return Err(CloudError::invalid(first.clone()).with_detail(json!({"missing": missing})));
    }
    if !has_account(service) {
        return Err(CloudError::new(
            ErrorClass::SignedOut,
            "sending a library to the Community library needs a MitCad Cloud account",
        ));
    }
    // The library's project: the working copy kept for it, or a new one.
    let mut copy = match WorkingCopy::find(&stage) {
        Ok(copy) if copy.root == stage && copy.state.project_id.is_some() => copy,
        _ => {
            if stage.exists() && std::fs::read_dir(&stage).is_ok_and(|mut d| d.next().is_some()) {
                return Err(CloudError::invalid(
                    "the folder for the library's project is not empty",
                ));
            }
            let name: String = manifest.name.trim().chars().take(200).collect();
            let name = name.replace('/', "-");
            let licence = manifest.license.clone();
            let parent = text(command, "parent_id").map(str::to_owned);
            let (project, space) = session::with_api(service, |api| {
                let spaces = api.spaces()?;
                let parent = match &parent {
                    Some(parent) => parent.clone(),
                    None => spaces
                        .iter()
                        .find(|space| space.kind == "personal")
                        .map(|space| space.root_id.clone())
                        .ok_or_else(|| {
                            CloudError::new(
                                ErrorClass::Forbidden,
                                "the account has no personal space for the library's project",
                            )
                        })?,
                };
                let project =
                    api.create_project_private(&parent, &name, licence.as_deref(), false)?;
                let space_id = project.space_id.clone().unwrap_or_default();
                let space = spaces.into_iter().find(|space| space.id == space_id);
                Ok((project, space))
            })?;
            let (space_name, space_kind) =
                space.as_ref().map_or((String::new(), String::new()), |s| {
                    (s.name.clone(), s.kind.clone())
                });
            workcopy::init(
                &stage,
                Origin {
                    service,
                    space_id: project.space_id.as_deref().unwrap_or_default(),
                    space_name: &space_name,
                    space_kind: &space_kind,
                    project_id: Some(&project.id),
                    project_name: &project.name,
                    role: project.access.or(Some(Role::Manager)),
                    license: project.licence.clone().or_else(|| manifest.license.clone()),
                },
            )?
        }
    };
    let project_id = copy
        .state
        .project_id
        .clone()
        .ok_or_else(|| CloudError::invalid("the library's working copy has no project"))?;
    // The library's files as they are now; the B-rep and drafting files its
    // designs refer to, when it has them.
    let paths = library_files(&dir, &manifest);
    for path in &paths {
        let data = std::fs::read(dir.join(path))
            .map_err(|e| CloudError::io(&format!("cannot read {path}"), &e))?;
        mitcad_model::file::write_atomically(&stage.join(path), &data)
            .map_err(|e| CloudError::io(&format!("cannot write {path}"), &e))?;
    }
    crate::stores::copy_stores(&dir, &stage)?;
    // Copies of the library's files, which keep their own.
    let queued = copy.save_copies(&paths)?;
    let client = mitcad_appinfo::program();
    let uploaded = session::with_api(service, |api| copy.upload(api, control, &client))?;
    if !copy.state.queue.is_empty() {
        return Err(CloudError::new(
            ErrorClass::Network,
            "the library's files could not all be uploaded; try again",
        )
        .with_detail(json!({"status": workcopy::status_json(&copy)})));
    }
    let body = json!({"notes": notes});
    let library = session::with_api(service, |api| {
        api.post_json(
            &format!(
                "projects/{}/library-versions",
                crate::http::segment(&project_id)?
            ),
            &body,
        )
    })
    .map_err(refusal)?;
    Ok(json!({
        "library": library,
        "review": newest_review(&library),
        "project_id": project_id,
        "root": copy.root.to_string_lossy(),
        "queued": queued,
        "uploaded": uploaded,
    }))
}

/// `community_library_fetch`: a version of a Community library (`version`, else the
/// current one) fetched into the library cache `cache` as a commit of the
/// clone of its address; the answer names what a design pins (`url`,
/// `rev`) and the version. A version kept before is answered from the
/// cache without downloading its files again (mitcad#4070, `cached`);
/// the current one is asked of the library's page first. A Pro or
/// Enterprise version without a subscription that covers it is refused by
/// its file list, before anything is downloaded (mitcad#6093). One fetch
/// writes a library's clone at a time (mitcad#6498): a second one waits and
/// finds the version kept. Cancelled, nothing is kept. The curated placement
/// is read with a version downloaded and kept beside it (mitcad#6930,
/// `placed`); without it the version is usable all the same.
fn fetch_command(service: &Service, command: &Value, control: Option<&Control>) -> Result<Value> {
    let library = needed(command, "library")?;
    let cache = PathBuf::from(needed(command, "cache")?);
    let asked = text(command, "version").unwrap_or("latest");
    let url = library_url(service, library);
    let wanted = if asked == "latest" {
        approved_version(&self::library(service, library)?)
    } else {
        version_segment(asked)?;
        asked.to_owned()
    };
    let _turn = turns::take(&format!("library {url} in {}", cache.display()), control)?;
    if let Some(cached) = LibraryCache::new(&cache).kept_snapshot(&url, &wanted) {
        return Ok(json!({
            "library": library,
            "name": cached.manifest.name,
            "licence": cached.manifest.license.clone().unwrap_or_default(),
            "version": wanted,
            "access": LibraryRepo::open(&cached.kept.dir)
                .map(|repo| repo.access_of(&cached.kept.tag, cached.manifest.license.as_deref()))
                .ok()
                .filter(|access| !access.is_empty()),
            "url": url,
            "rev": cached.kept.rev,
            "tag": cached.kept.tag,
            "files": cached.files,
            "cached": true,
            "placed": false,
        }));
    }
    let snapshot = snapshot(
        service,
        library,
        if wanted.is_empty() {
            asked
        } else {
            wanted.as_str()
        },
    )?;
    let version = snapshot["version"]["version"]
        .as_str()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| CloudError::invalid("MitCad Cloud sent a library version without a name"))?
        .to_owned();
    let time = snapshot["version"]["created_at"]
        .as_str()
        .and_then(workcopy::rfc3339_seconds)
        .unwrap_or(0);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for file in snapshot["files"].as_array().into_iter().flatten() {
        let path = file["path"].as_str().unwrap_or_default();
        let blobs = file["blobs"].as_array().cloned().unwrap_or_default();
        let Some(content) = blobs.first().and_then(|b| b["sha256"].as_str()) else {
            continue;
        };
        turns::stop_when_cancelled(control)?;
        files.push((path.to_owned(), blob(service, library, &version, content)?));
        // The stored files a design refers to, each named as a B-rep file:
        // the service computes the version's commit with these paths, so a
        // drawing's drafting stays under them too (mitcad#6461).
        for reference in blobs.iter().skip(1) {
            let Some(sha) = reference["sha256"].as_str() else {
                continue;
            };
            turns::stop_when_cancelled(control)?;
            let data = blob(service, library, &version, sha)?;
            let name = workcopy::brep_name(&data)?;
            let brep = mitcad_model::file::brep_path(&name);
            if !files.iter().any(|(p, _)| *p == brep) {
                files.push((brep, data));
            }
        }
    }
    turns::stop_when_cancelled(control)?;
    let library_cache = LibraryCache::new(&cache);
    let kept = library_cache
        .keep_snapshot(&url, &version, time, &files)
        .map_err(|e| CloudError::new(ErrorClass::Other, e.to_string()))?;
    // Its access level beside it (mitcad#6093), told with the version from
    // then on; the version is kept and usable also when that fails.
    let access = access_of(&snapshot["version"]).to_owned();
    let _ = library_cache.keep_access(&url, &version, &access);
    let placed = placement(service, library)
        .ok()
        .and_then(|answer| keep_placement(&library_cache, service, library, &answer))
        .is_some();
    Ok(json!({
        "library": library,
        "name": snapshot["name"],
        "licence": snapshot["licence"],
        "version": version,
        "access": access,
        "url": url,
        "rev": kept.rev,
        "tag": kept.tag,
        "files": files.len(),
        "cached": false,
        "placed": placed,
    }))
}

/// The JSON commands of the Community library.
pub(crate) fn command(name: &str, command: &Value, control: Option<&Control>) -> Result<Value> {
    let service = Service::parse(needed(command, "service")?)?;
    match name {
        "community_groups" => groups(&service, text(command, "q").unwrap_or("")),
        "library_components" => {
            let search = ComponentSearch {
                text: text(command, "q").unwrap_or("").to_owned(),
                category: text(command, "category").unwrap_or("").to_owned(),
                library: text(command, "library").unwrap_or("").to_owned(),
                subscriber: command["subscriber"].as_bool() == Some(true),
                cursor: text(command, "cursor").unwrap_or("").to_owned(),
                limit: command
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map_or(0, |limit| u32::try_from(limit).unwrap_or(MAX_LIMIT)),
            };
            components(&service, &search)
        }
        "library_info" => {
            let mut page = library(&service, needed(command, "library")?)?;
            mark_fetchable(&mut page, || subscription_level(&service));
            Ok(
                json!({"review": newest_review(&page), "approved": approved_version(&page),
                      "library": page}),
            )
        }
        "my_libraries" => {
            if !has_account(&service) {
                return Err(CloudError::new(
                    ErrorClass::SignedOut,
                    "your libraries in MitCad Cloud need an account's sign-in",
                ));
            }
            session::with_api(&service, |api| api.get_json("account/libraries"))
        }
        "library_placement" => placement_command(&service, command),
        "library_changes" => changes_command(&service, command),
        "library_submit" => submit_command(&service, command, control),
        "community_library_fetch" => fetch_command(&service, command, control),
        _ => Err(CloudError::invalid(format!(
            "not a MitCad Cloud command: {name}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_catalogue_search_names_only_what_it_asks() {
        assert_eq!(
            ComponentSearch::default().path(),
            "library-components?limit=24"
        );
        let search = ComponentSearch {
            text: " hex bolt ".to_owned(),
            category: "Fasteners/Screws".to_owned(),
            limit: 100,
            ..ComponentSearch::default()
        };
        assert_eq!(
            search.path(),
            "library-components?q=hex%20bolt&category=Fasteners%2FScrews&limit=48"
        );
    }

    /// mitcad#6093: Enterprise opens the Pro versions too; what the page
    /// says of its current version decides those it covers, and the
    /// account's subscription is asked once, only for the others.
    #[test]
    fn each_version_says_whether_it_can_be_fetched() {
        let page = |current: &str, can_fetch: bool, versions: &[&str]| {
            let versions: Vec<Value> = versions.iter().map(|a| json!({"access": a})).collect();
            json!({"current": {"access": current}, "can_fetch": can_fetch, "versions": versions})
        };
        let marked = |mut page: Value, level: Option<&str>| -> (Vec<Value>, usize) {
            let asked = std::cell::Cell::new(0);
            mark_fetchable(&mut page, || {
                asked.set(asked.get() + 1);
                level.map(str::to_owned)
            });
            let fetch = page["versions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v["can_fetch"].clone())
                .collect();
            (fetch, asked.get())
        };
        // The page's own answer is enough.
        assert_eq!(
            marked(page("pro", true, &["pro", "pro"]), None),
            (vec![json!(true), json!(true)], 0)
        );
        assert_eq!(
            marked(page("enterprise", true, &["enterprise", "pro"]), None),
            (vec![json!(true), json!(true)], 0)
        );
        assert_eq!(
            marked(page("pro", false, &["pro", "enterprise"]), None),
            (vec![json!(false), json!(false)], 0)
        );
        // A Pro subscriber at an Enterprise library with an older Pro version.
        assert_eq!(
            marked(
                page("enterprise", false, &["enterprise", "pro", "pro"]),
                Some("pro")
            ),
            (vec![json!(false), json!(true), json!(true)], 1)
        );
        // A library released as open: its closed versions stay closed.
        let released = ["everyone", "pro"];
        assert_eq!(
            marked(page("everyone", true, &released), Some("")),
            (vec![json!(true), json!(false)], 1)
        );
        assert_eq!(
            marked(page("everyone", true, &released), None),
            (vec![json!(true), Value::Null], 1)
        );
        // A service that names no levels: every version is everyone's.
        let mut old = json!({"versions": [{"version": "1.0.0"}]});
        mark_fetchable(&mut old, || None);
        assert_eq!(old["versions"][0]["can_fetch"], true);
    }

    #[test]
    fn ids_and_versions_stay_in_their_segments() {
        assert!(library_segment("example-bolts").is_ok());
        assert!(library_segment("../x").is_err());
        assert!(library_segment("A").is_err());
        assert_eq!(version_segment("1.2.0").unwrap(), "1.2.0");
        assert!(version_segment("1/2").is_err());
    }

    /// The service's own rules (mitcad#6182, a link's values).
    #[test]
    fn a_links_ids_and_versions_are_the_services() {
        for good in ["1", "1.2.0", "v2.0.0", "2026.11", "1.0.0-rc1", "1.0-a.b-c"] {
            assert!(is_version(good), "{good}");
        }
        for bad in [
            "",
            "v",
            "1.",
            ".1",
            "1..2",
            "1.2.3.4.5",
            "1234567890",
            "1.0.0-",
            "1.0.0--a",
            "1.0.0+b",
            "latest",
            "1_0",
        ] {
            assert!(!is_version(bad), "{bad}");
        }
        for good in ["a", "iso4762", "Hex_Bolt.2"] {
            assert!(is_component(good), "{good}");
        }
        for bad in ["", ".", "..", "-a", "a/b", "a b"] {
            assert!(!is_component(bad), "{bad}");
        }
        assert!(is_library("mitcad-parts"));
        assert!(!is_library("a"));
        assert!(!is_library("Bolts"));
    }

    #[test]
    fn the_newest_review_and_the_approved_version_are_read() {
        let page = json!({"current": {"version": "1.0.0"}, "versions": [
            {"version": "1.1.0", "state": "rejected", "review_reason": "Previews are missing",
             "rejected_components": [{"component": "pin", "reason": "No preview"}]},
            {"version": "1.0.0", "state": "approved", "review_reason": ""}]});
        let review = newest_review(&page);
        assert_eq!(review["state"], "rejected");
        assert_eq!(review["reason"], "Previews are missing");
        assert_eq!(review["rejected"][0]["component"], "pin");
        assert_eq!(approved_version(&page), "1.0.0");
        assert_eq!(
            approved_version(&json!({"versions": [{"version": "1.0.0",
            "state": "in_review"}]})),
            ""
        );
        assert!(newest_review(&json!({})).is_null());
    }
}
