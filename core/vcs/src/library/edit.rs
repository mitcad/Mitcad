// SPDX-License-Identifier: MIT
//! The Library Manager's side of a library of one's own (mitcad#2776): the
//! manifest read for people (the library's metadata, each component with
//! its places in the tree of groups and the sizes of its configuration
//! table), edits written back to the manifest, the curated placement of
//! MitCad Cloud's Community tree taken into it, and what the Community
//! library needs before a version is sent ([`submit_problems`]).
//!
//! Places are paths of group names (`Fasteners/Screws`, the tree's own
//! words, docs/libraries.md "Groups"); the manifest keeps categories, so a
//! place is the category whose path it is, or a new category named by the
//! path. The manifest stays the publisher's own: nothing here sends it.
//!
//! The JSON commands (`core/model-api/src/reference/linked-designs.md`, "Library Manager
//! and the Community library"): `library_manifest`, `library_edit` and
//! `library_placement_apply`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::manifest::{Category, CategoryIds, LIBRARY_MANIFEST, Manifest, read_json};
use super::publish::check_folder;
use super::{LibraryCache, read_file};
use crate::VcsError;
use crate::api::text;

/// The most authors the Community library takes.
pub const MAX_AUTHORS: usize = 20;

fn invalid(message: impl Into<String>) -> VcsError {
    VcsError::Command(message.into())
}

fn folder(command: &Value) -> Result<PathBuf, VcsError> {
    crate::absolute(Path::new(text(command, "dir")?))
}

fn read_manifest(dir: &Path) -> Result<Manifest, VcsError> {
    let data = read_file(&dir.join(LIBRARY_MANIFEST))?;
    read_json(&data, LIBRARY_MANIFEST).map_err(VcsError::File)
}

fn write_manifest(dir: &Path, manifest: &Manifest) -> Result<(), VcsError> {
    let mut text = serde_json::to_string_pretty(manifest).expect("a manifest serializes");
    text.push('\n');
    let path = dir.join(LIBRARY_MANIFEST);
    mitcad_model::file::write_atomically(&path, text.as_bytes())
        .map_err(|e| crate::io_error("write", &path, e))
}

/// A path of group names as one text (`Fasteners/Screws`), each name
/// trimmed, empty names left out.
pub fn place_text(names: &[String]) -> String {
    names
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// The same place by the tree's rule: names compared trimmed and in any
/// case (docs/libraries.md "Groups").
pub fn same_place(a: &str, b: &str) -> bool {
    let key = |text: &str| -> Vec<String> {
        text.split('/')
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty())
            .collect()
    };
    key(a) == key(b)
}

/// The category whose place `place` is, or a new one named by the path
/// (its id made from the names, unique in the library); None for an
/// empty place.
pub fn place_category(manifest: &mut Manifest, place: &str) -> Option<String> {
    let names: Vec<String> = place
        .split('/')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    if names.is_empty() {
        return None;
    }
    let wanted = names.join("/");
    if let Some(category) = manifest
        .categories
        .iter()
        .find(|c| same_place(&place_text(&manifest.group_path(&c.id).names), &wanted))
    {
        return Some(category.id.clone());
    }
    let id = new_category_id(manifest, &names);
    manifest.categories.push(Category {
        id: id.clone(),
        name: wanted,
        parent: String::new(),
    });
    Some(id)
}

/// An id for a new category from its names (`fasteners-screws`): lower
/// case letters, digits and `-`, at most 64, unique in the library.
fn new_category_id(manifest: &Manifest, names: &[String]) -> String {
    let mut base = String::new();
    for c in names.join("-").chars() {
        if c.is_ascii_alphanumeric() {
            base.push(c.to_ascii_lowercase());
        } else if !base.ends_with('-') {
            base.push('-');
        }
    }
    let mut base: String = base.trim_matches('-').chars().take(56).collect();
    if base.len() < 2 {
        base = "group".to_owned();
    }
    let taken = |id: &str| manifest.categories.iter().any(|c| c.id == id);
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .expect("a free id")
}

/// Whether `version` is a version the Community library takes: numbers
/// separated by dots (`1.0.0`, `2026.11`), optionally `-` and a label.
pub fn valid_library_version(version: &str) -> bool {
    let (numbers, label) = match version.split_once('-') {
        Some((numbers, label)) => (numbers, Some(label)),
        None => (version, None),
    };
    !numbers.is_empty()
        && numbers.split('.').all(|part| {
            !part.is_empty() && part.len() <= 9 && part.bytes().all(|b| b.is_ascii_digit())
        })
        && label.is_none_or(|label| {
            !label.is_empty()
                && label.len() <= 20
                && label.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

/// What the Community library of MitCad Cloud needs of a library before
/// a version is sent, in words: a name, a license, a version, at least
/// one component, each with a name and a place in the tree of groups, an
/// https homepage when it has one, and at most [`MAX_AUTHORS`] authors.
/// Empty: nothing is missing. A component is named by its name.
pub fn submit_problems(manifest: &Manifest) -> Vec<String> {
    let mut out = Vec::new();
    if manifest.name.trim().is_empty() {
        out.push("The library needs a name.".to_owned());
    }
    if manifest
        .license
        .as_deref()
        .is_none_or(|l| l.trim().is_empty())
    {
        out.push("The library needs a license.".to_owned());
    }
    if manifest.library_version.trim().is_empty() {
        out.push("The library needs a version, such as 1.0.0.".to_owned());
    } else if !valid_library_version(manifest.library_version.trim()) {
        out.push(
            "The library's version must be numbers separated by dots, such as 1.0.0.".to_owned(),
        );
    }
    let homepage = manifest.homepage.trim();
    if !homepage.is_empty() && !homepage.starts_with("https://") {
        out.push("The homepage must be an https address.".to_owned());
    }
    if manifest.authors.len() > MAX_AUTHORS {
        out.push(format!("Name at most {MAX_AUTHORS} authors."));
    }
    if manifest.components.is_empty() {
        out.push("The library has no components: add one with Publish to Library.".to_owned());
    }
    for (index, component) in manifest.components.iter().enumerate() {
        let name = component.name.trim();
        if name.is_empty() {
            out.push(format!("Component {} has no name.", index + 1));
            continue;
        }
        if component.category_ids().is_empty() {
            out.push(format!("“{name}” has no place in the tree of groups."));
        }
    }
    out
}

/// The sizes of a component's configuration table: its rows' names.
fn rows_of(dir: &Path, path: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(dir.join(path)) else {
        return Vec::new();
    };
    let Ok(design) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return Vec::new();
    };
    design["configurations"]["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["name"].as_str())
        .map(str::to_owned)
        .collect()
}

/// The library as the Library Manager shows it, with `library check`'s
/// problems and what the Community library still needs.
pub fn manifest_json(dir: &Path, manifest: &Manifest, cache: Option<&LibraryCache>) -> Value {
    let checked = check_folder(dir, manifest, cache);
    let categories: Vec<Value> = manifest
        .categories
        .iter()
        .map(|c| {
            json!({"id": c.id, "name": c.name, "parent": c.parent,
                   "path": place_text(&manifest.group_path(&c.id).names)})
        })
        .collect();
    let components: Vec<Value> = manifest
        .components
        .iter()
        .map(|c| {
            let places: Vec<String> = manifest
                .component_groups(c)
                .iter()
                .map(|group| place_text(&group.names))
                .collect();
            let preview = if c.preview.is_empty() {
                String::new()
            } else {
                dir.join(&c.preview).to_string_lossy().into_owned()
            };
            json!({
                "id": c.id,
                "path": c.path,
                "name": c.name,
                "description": c.description,
                "standard": c.standard,
                "keywords": c.keywords,
                "license": c.license.clone().unwrap_or_default(),
                "categories": c.category_ids(),
                "places": places,
                "preview": preview,
                "rows": rows_of(dir, &c.path),
            })
        })
        .collect();
    json!({
        "dir": dir.to_string_lossy(),
        "id": manifest.id,
        "name": manifest.name,
        "description": manifest.description,
        "license": manifest.license.clone().unwrap_or_default(),
        "homepage": manifest.homepage,
        "authors": manifest.authors,
        "sources": manifest.sources,
        "library_version": manifest.library_version,
        "categories": categories,
        "components": components,
        "check": {"ok": checked.is_ok(), "errors": checked.errors, "warnings": checked.warnings},
        "missing": submit_problems(manifest),
    })
}

/// `library_manifest`: the library in `dir` as the Library Manager shows it.
pub(super) fn manifest_command(
    command: &Value,
    cache: Option<&LibraryCache>,
) -> Result<Value, VcsError> {
    let dir = folder(command)?;
    let manifest = read_manifest(&dir)?;
    Ok(manifest_json(&dir, &manifest, cache))
}

fn strings_of(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// `library_edit`: the library's metadata (`library`) and its components'
/// (`components`, each by its `id`, with `places` as paths of group names,
/// the first its home) written to the manifest; fields left out stay. The
/// answer is `library_manifest`'s.
pub(super) fn edit_command(
    command: &Value,
    cache: Option<&LibraryCache>,
) -> Result<Value, VcsError> {
    let dir = folder(command)?;
    let mut manifest = read_manifest(&dir)?;
    if let Some(library) = command.get("library").filter(|l| l.is_object()) {
        let field = |name: &str| library.get(name).and_then(Value::as_str).map(str::trim);
        if let Some(name) = field("name") {
            manifest.name = name.to_owned();
        }
        if let Some(description) = field("description") {
            manifest.description = description.to_owned();
        }
        if let Some(license) = field("license") {
            manifest.license = (!license.is_empty()).then(|| license.to_owned());
        }
        if let Some(homepage) = field("homepage") {
            manifest.homepage = homepage.to_owned();
        }
        if let Some(version) = field("library_version") {
            manifest.library_version = version.to_owned();
        }
        if let Some(authors) = library.get("authors") {
            manifest.authors = strings_of(authors);
        }
        if let Some(sources) = library.get("sources") {
            manifest.sources = strings_of(sources);
        }
    }
    for edit in command
        .get("components")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = edit
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("each component's edit needs its \"id\""))?;
        let Some(at) = manifest.components.iter().position(|c| c.id == id) else {
            return Err(invalid("the library has no such component"));
        };
        let field = |name: &str| edit.get(name).and_then(Value::as_str).map(str::trim);
        // Places first: they may add categories to the manifest.
        let places: Option<Vec<String>> = edit.get("places").map(strings_of);
        let mut ids: Vec<String> = Vec::new();
        if let Some(places) = &places {
            for place in places {
                if let Some(category) = place_category(&mut manifest, place)
                    && !ids.contains(&category)
                {
                    ids.push(category);
                }
            }
        }
        let component = &mut manifest.components[at];
        if let Some(name) = field("name") {
            component.name = name.to_owned();
        }
        if let Some(description) = field("description") {
            component.description = description.to_owned();
        }
        if let Some(standard) = field("standard") {
            component.standard = standard.to_owned();
        }
        if let Some(license) = field("license") {
            component.license = (!license.is_empty()).then(|| license.to_owned());
        }
        if let Some(keywords) = edit.get("keywords") {
            component.keywords = strings_of(keywords);
        }
        if places.is_some() {
            component.category = CategoryIds(ids);
            component.categories.clear();
        }
    }
    let problems = manifest.problems();
    if !problems.is_ok() {
        return Err(invalid(format!(
            "the library's manifest would not be valid: {}",
            problems.errors.join("; ")
        )));
    }
    write_manifest(&dir, &manifest)?;
    Ok(manifest_json(&dir, &manifest, cache))
}

/// `library_placement_apply`: MitCad Cloud's curated placement taken into
/// the manifest (`placement`: entries with the manifest's `category` id
/// and the Community `group`'s path): each category whose place differs
/// becomes that group's path, so the next version proposes no group the
/// curators placed already. Categories the placement does not name stay.
/// The answer is `library_manifest`'s with `changed` (each category's
/// `category`, `from` and `to`).
pub(super) fn placement_command(
    command: &Value,
    cache: Option<&LibraryCache>,
) -> Result<Value, VcsError> {
    let dir = folder(command)?;
    let mut manifest = read_manifest(&dir)?;
    // The places before any change, for the answer.
    let before: Vec<(String, String)> = manifest
        .categories
        .iter()
        .map(|c| (c.id.clone(), place_text(&manifest.group_path(&c.id).names)))
        .collect();
    let mut wanted: Vec<(String, String)> = Vec::new();
    for entry in command
        .get("placement")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = entry.get("category").and_then(Value::as_str).unwrap_or("");
        let group = entry
            .get("group")
            .and_then(|g| g.as_str().or_else(|| g.get("path").and_then(Value::as_str)))
            .unwrap_or("");
        let group = group
            .split('/')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .collect::<Vec<_>>()
            .join("/");
        if id.is_empty() || group.is_empty() || !before.iter().any(|(known, _)| known == id) {
            continue;
        }
        wanted.push((id.to_owned(), group));
    }
    // A category set to its group's path keeps it whatever its parent
    // does; one left as it was may move with a parent set later, so a
    // second round sets those too.
    for _ in 0..2 {
        for (id, group) in &wanted {
            let now = place_text(&manifest.group_path(id).names);
            if same_place(&now, group) {
                continue;
            }
            if let Some(category) = manifest.categories.iter_mut().find(|c| &c.id == id) {
                category.name = group.clone();
                category.parent.clear();
            }
        }
    }
    let mut changed = Vec::new();
    for (id, from) in &before {
        let to = place_text(&manifest.group_path(id).names);
        if to != *from {
            changed.push(json!({"category": id, "from": from, "to": to}));
        }
    }
    if !changed.is_empty() {
        write_manifest(&dir, &manifest)?;
    }
    let mut answer = manifest_json(&dir, &manifest, cache);
    answer["changed"] = json!(changed);
    Ok(answer)
}
