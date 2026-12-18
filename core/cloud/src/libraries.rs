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
//! The JSON commands (`core/model-api/src/reference/linked-designs.md`, "Library Manager
//! and the Community library"): `community_groups`, `library_components`,
//! `library_info`, `my_libraries`, `library_placement`, `library_changes`,
//! `library_submit` and `community_library_fetch`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mitcad_vcs::library::LibraryCache;
use mitcad_vcs::library::edit::submit_problems;
use mitcad_vcs::library::manifest::{LIBRARY_MANIFEST, Manifest, read_json};
use mitcad_vcs::remote::Control;
use serde_json::{Value, json};

use crate::community::{has_account, json_of, public};
use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Service, encode};
use crate::session;
use crate::types::Role;
use crate::workcopy::{self, Origin, WorkingCopy};

/// The longest search text the catalogue and the tree take.
pub const MAX_QUERY: usize = 100;
/// A page's most components (the service's maximum).
pub const MAX_LIMIT: u32 = 48;
/// The largest file of a library version downloaded.
const MAX_FILE: u64 = 64 << 20;

fn text<'a>(command: &'a Value, name: &str) -> Option<&'a str> {
    command
        .get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn needed<'a>(command: &'a Value, name: &str) -> Result<&'a str> {
    text(command, name).ok_or_else(|| CloudError::invalid(format!("the command needs \"{name}\"")))
}

/// A library's id as a path segment (`a-z`, `0-9`, `-`, as manifests have
/// them).
fn library_segment(id: &str) -> Result<String> {
    if (2..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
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
/// name or synonyms hold it.
pub fn groups(service: &Service, q: &str) -> Result<Value> {
    let q: String = q.trim().chars().take(MAX_QUERY).collect();
    let path = if q.is_empty() {
        "community-groups".to_owned()
    } else {
        format!("community-groups?q={}", encode(&q))
    };
    public(service, &path, json_of)
}

/// What the catalogue is asked: words, a group (its id or path), a
/// library, a page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComponentSearch {
    pub text: String,
    pub category: String,
    pub library: String,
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

/// The files of a library folder that make its version: the manifest,
/// its licence's text, each component's design and previews.
fn library_files(dir: &Path, manifest: &Manifest) -> Vec<String> {
    let mut paths = vec![LIBRARY_MANIFEST.to_owned()];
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
    let own_words = matches!(
        error.code(),
        Some(
            "library_check"
                | "reserved_name"
                | "version_exists"
                | "not_public"
                | "no_manifest"
                | "library_taken"
        )
    );
    if !own_words {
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
    // The library's files as they are now; the B-rep files its designs
    // refer to, when it has a store.
    let paths = library_files(&dir, &manifest);
    for path in &paths {
        let data = std::fs::read(dir.join(path))
            .map_err(|e| CloudError::io(&format!("cannot read {path}"), &e))?;
        mitcad_model::file::write_atomically(&stage.join(path), &data)
            .map_err(|e| CloudError::io(&format!("cannot write {path}"), &e))?;
    }
    workcopy::copy_brep_store(&dir, &stage)?;
    // Copies of the library's files, which keep their own.
    let queued = copy.save_copies(&paths)?;
    let client = concat!("MitCad ", env!("CARGO_PKG_VERSION"));
    let uploaded = session::with_api(service, |api| copy.upload(api, control, client))?;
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
/// the current one is asked of the library's page first.
fn fetch_command(service: &Service, command: &Value) -> Result<Value> {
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
    if let Some(cached) = LibraryCache::new(&cache).kept_snapshot(&url, &wanted) {
        return Ok(json!({
            "library": library,
            "name": cached.manifest.name,
            "licence": cached.manifest.license.unwrap_or_default(),
            "version": wanted,
            "url": url,
            "rev": cached.kept.rev,
            "tag": cached.kept.tag,
            "files": cached.files,
            "cached": true,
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
        files.push((path.to_owned(), blob(service, library, &version, content)?));
        // The B-rep files a design refers to, named by their own hash.
        for reference in blobs.iter().skip(1) {
            let Some(sha) = reference["sha256"].as_str() else {
                continue;
            };
            let data = blob(service, library, &version, sha)?;
            let name = workcopy::brep_name(&data)?;
            let brep = mitcad_model::file::brep_path(&name);
            if !files.iter().any(|(p, _)| *p == brep) {
                files.push((brep, data));
            }
        }
    }
    let kept = LibraryCache::new(&cache)
        .keep_snapshot(&url, &version, time, &files)
        .map_err(|e| CloudError::new(ErrorClass::Other, e.to_string()))?;
    Ok(json!({
        "library": library,
        "name": snapshot["name"],
        "licence": snapshot["licence"],
        "version": version,
        "url": url,
        "rev": kept.rev,
        "tag": kept.tag,
        "files": files.len(),
        "cached": false,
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
                cursor: text(command, "cursor").unwrap_or("").to_owned(),
                limit: command
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map_or(0, |limit| u32::try_from(limit).unwrap_or(MAX_LIMIT)),
            };
            components(&service, &search)
        }
        "library_info" => {
            let page = library(&service, needed(command, "library")?)?;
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
        "library_placement" => placement(&service, needed(command, "library")?),
        "library_changes" => changes_command(&service, command),
        "library_submit" => submit_command(&service, command, control),
        "community_library_fetch" => fetch_command(&service, command),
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

    #[test]
    fn ids_and_versions_stay_in_their_segments() {
        assert!(library_segment("example-bolts").is_ok());
        assert!(library_segment("../x").is_err());
        assert!(library_segment("A").is_err());
        assert_eq!(version_segment("1.2.0").unwrap(), "1.2.0");
        assert!(version_segment("1/2").is_err());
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
