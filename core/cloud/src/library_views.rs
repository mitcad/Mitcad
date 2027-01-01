// SPDX-License-Identifier: MIT
//! What goes with a library's version for each component besides its files
//! (mitcad#8141; `components` of the service's `LibraryVersionCreate`): its
//! table of sizes, read here from its design
//! (`mitcad_vcs::library::size_table`), and its 3D view, a binary glTF file
//! uploaded as a blob into the space of the library's project.
//!
//! The geometry kernel is not here, so the views are made by who sends the
//! library (the application's dialogs, `mitcad-cli`): `library_views` names
//! the designs that need one, `library_submit` takes the files (`views`).
//! A view stands for a design as it is, its [`design_key`]. The views sent
//! are recorded beside the library's working copy ([`RECORD`]), so a view is
//! made again only when its design has changed, or when the service no longer
//! has it; components of one design share it.
//!
//! No view stops a library: a component without one is sent without it, and
//! the answer says why (`views.without`). So does a table that the service
//! would refuse (`tables.without`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use mitcad_model::file::{linked_paths, write_atomically};
use mitcad_vcs::library::manifest::{Manifest, ManifestComponent};
use mitcad_vcs::library::size_table::size_table;
use mitcad_vcs::remote::Control;
use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Api, Service};
use crate::session;
use crate::turns::stop_when_cancelled;
use crate::workcopy::{WorkingCopy, sha256_hex};

/// The largest 3D view sent: the service's `libraries.max_viewer_bytes` (8
/// MB); a larger one refuses the whole version.
pub const MAX_VIEW_BYTES: u64 = 8_000_000;
/// How the views are made; another number makes all of them again.
const MADE: &str = "mitcad library view 1";
/// The views of the library's last version, in its working copy's own state.
const RECORD: &str = ".mitcad/local/library-views.json";
/// How many blobs one request asks for.
const BLOBS_ASKED: usize = 1000;
/// The most linked designs followed for one key.
const MAX_LINKED: usize = 10_000;

/// A 3D view on the service: its hash and size.
type Blob = (String, u64);

/// What a design's view is made of: the design file and the design files it
/// links, each by its content, read through. Of a linked file that is not
/// there only its path counts.
fn design_key(design: &Path) -> Result<String> {
    let mut text = MADE.to_owned();
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    let mut waiting = vec![design.to_path_buf()];
    while let Some(path) = waiting.pop() {
        let data = match std::fs::read(&path) {
            Ok(data) => data,
            Err(error) if path == design => {
                return Err(CloudError::io(
                    "a component's design cannot be read",
                    &error,
                ));
            }
            Err(_) => {
                text.push_str("\nmissing");
                continue;
            }
        };
        text.push('\n');
        text.push_str(&sha256_hex(&data));
        let folder = path.parent().unwrap_or(Path::new(""));
        for linked in linked_paths(&String::from_utf8_lossy(&data)) {
            let linked = folder.join(linked);
            let known = std::fs::canonicalize(&linked).unwrap_or_else(|_| linked.clone());
            if seen.len() < MAX_LINKED && seen.insert(known) {
                waiting.push(linked);
            }
        }
    }
    Ok(sha256_hex(text.as_bytes()))
}

/// Each component of the library in `dir` with its design's key.
fn keys<'a>(dir: &Path, manifest: &'a Manifest) -> Result<Vec<(&'a ManifestComponent, String)>> {
    let mut by_path: BTreeMap<&str, String> = BTreeMap::new();
    let mut out = Vec::with_capacity(manifest.components.len());
    for component in &manifest.components {
        let key = match by_path.get(component.path.as_str()) {
            Some(key) => key.clone(),
            None => design_key(&dir.join(&component.path))?,
        };
        by_path.insert(&component.path, key.clone());
        out.push((component, key));
    }
    Ok(out)
}

/// The views recorded with the library's last version, by their designs'
/// keys; none without a record, or with one that cannot be read.
fn recorded(stage: &Path) -> BTreeMap<String, Blob> {
    let read = || -> Option<BTreeMap<String, Blob>> {
        let data = std::fs::read(stage.join(RECORD)).ok()?;
        let record: Value = serde_json::from_slice(&data).ok()?;
        serde_json::from_value(record.get("views")?.clone()).ok()
    };
    read().unwrap_or_default()
}

/// Of the views recorded for `keys`, those that the space still has.
fn kept(
    service: &Service,
    stage: &Path,
    space: &str,
    keys: &BTreeSet<&str>,
) -> Result<BTreeMap<String, Blob>> {
    let mut views = recorded(stage);
    views.retain(|key, _| keys.contains(key.as_str()));
    if views.is_empty() {
        return Ok(views);
    }
    let asked: Vec<Blob> = views.values().cloned().collect();
    let missing = session::with_api(service, |api| {
        let mut missing: BTreeSet<String> = BTreeSet::new();
        for part in asked.chunks(BLOBS_ASKED) {
            match api.missing_blobs(space, part) {
                Ok(answer) => missing.extend(answer.missing.into_iter().map(|b| b.sha256)),
                // The space is gone, or it lacks some and has no room.
                Err(error)
                    if matches!(
                        error.class,
                        ErrorClass::NotFound | ErrorClass::QuotaExceeded
                    ) =>
                {
                    missing.extend(part.iter().map(|(sha256, _)| sha256.clone()));
                }
                Err(error) => return Err(error),
            }
        }
        Ok(missing)
    })?;
    views.retain(|_, (sha256, _)| !missing.contains(sha256));
    Ok(views)
}

fn name_of(component: &ManifestComponent) -> &str {
    let name = component.name.trim();
    if name.is_empty() { &component.id } else { name }
}

/// `library_views`: the designs of the library in `dir` whose 3D view has to
/// be made before it is sent (`needed`: the component to give the view for,
/// its name, its design's absolute path and `key`), how many views the
/// service has already, and the largest one it takes.
pub(crate) fn needed_views(
    service: &Service,
    dir: &Path,
    stage: &Path,
    manifest: &Manifest,
) -> Result<Value> {
    let keys = keys(dir, manifest)?;
    let distinct: BTreeSet<&str> = keys.iter().map(|(_, key)| key.as_str()).collect();
    let kept = match WorkingCopy::find(stage) {
        Ok(copy) if copy.root == stage => kept(service, stage, &copy.state.space_id, &distinct)?,
        _ => BTreeMap::new(),
    };
    let mut listed: BTreeSet<&str> = BTreeSet::new();
    let mut needed = Vec::new();
    for (component, key) in &keys {
        if !kept.contains_key(key) && listed.insert(key) {
            needed.push(json!({
                "component": component.id,
                "name": name_of(component),
                "design": dir.join(&component.path).to_string_lossy(),
                "key": key,
            }));
        }
    }
    Ok(json!({"needed": needed, "kept": kept.len(), "max_bytes": MAX_VIEW_BYTES}))
}

/// A 3D view given to `library_submit`: its component, the file or why there
/// is none, and the design it was made of (its key), when the caller says.
pub(crate) struct Given {
    component: String,
    file: std::result::Result<PathBuf, String>,
    key: Option<String>,
}

/// The `views` of a `library_submit` command. One of no component of the
/// library, or with neither `file` nor `error`, is refused.
pub(crate) fn given(command: &Value, manifest: &Manifest) -> Result<Vec<Given>> {
    if command["make_views"].as_bool() == Some(true) {
        return Err(CloudError::invalid(
            "the 3D views are made by mitcad-cli (cloud command) or given in \"views\"",
        ));
    }
    let mut out = Vec::new();
    for view in command["views"].as_array().into_iter().flatten() {
        let id = view["component"].as_str().unwrap_or_default();
        if manifest.component(id).is_none() {
            return Err(CloudError::invalid(format!(
                "a 3D view is for “{id}”, which is no component of the library"
            )));
        }
        let file = match (view["file"].as_str(), view["error"].as_str()) {
            (Some(file), _) if Path::new(file).is_absolute() => Ok(PathBuf::from(file)),
            (Some(_), _) => {
                return Err(CloudError::invalid(
                    "a 3D view's file needs an absolute path",
                ));
            }
            (None, Some(error)) => Err(error.to_owned()),
            (None, None) => {
                return Err(CloudError::invalid(
                    "a 3D view needs its \"file\", or the \"error\" that left it out",
                ));
            }
        };
        out.push(Given {
            component: id.to_owned(),
            file,
            key: view["key"].as_str().map(str::to_owned),
        });
    }
    Ok(out)
}

/// The bytes of a view file; `Err`: why it is not sent, in words.
fn view_file(path: &Path) -> std::result::Result<Vec<u8>, String> {
    let unreadable = |e: std::io::Error| format!("its 3D view cannot be read: {e}");
    let size = std::fs::metadata(path).map_err(unreadable)?.len();
    if size > MAX_VIEW_BYTES {
        return Err("its 3D view is larger than MitCad Cloud takes".to_owned());
    }
    let data = std::fs::read(path).map_err(unreadable)?;
    if !data.starts_with(b"glTF") {
        return Err("its 3D view is not a binary glTF file".to_owned());
    }
    Ok(data)
}

/// Uploads those of `blobs` that the space lacks, read from `files`; how
/// many. One that the storage has no room for goes to `refused`.
fn upload(
    api: &Api,
    space: &str,
    blobs: &[Blob],
    files: &BTreeMap<String, PathBuf>,
    control: Option<&Control>,
    refused: &mut BTreeSet<String>,
) -> Result<usize> {
    let missing = match api.missing_blobs(space, blobs) {
        Ok(answer) => answer.missing,
        Err(error) if error.class == ErrorClass::QuotaExceeded => {
            if let [(sha256, _)] = blobs {
                refused.insert(sha256.clone());
                return Ok(0);
            }
            // Not all of them fit: those that do go one by one.
            let mut uploaded = 0;
            for blob in blobs {
                let one = std::slice::from_ref(blob);
                uploaded += upload(api, space, one, files, control, refused)?;
            }
            return Ok(uploaded);
        }
        Err(error) => return Err(error),
    };
    let mut uploaded = 0;
    for blob in &missing {
        stop_when_cancelled(control)?;
        let Some(data) = files.get(&blob.sha256).and_then(|f| std::fs::read(f).ok()) else {
            refused.insert(blob.sha256.clone());
            continue;
        };
        match api.upload_blob(space, blob, data) {
            Ok(()) => uploaded += 1,
            Err(error) if error.class == ErrorClass::QuotaExceeded => {
                refused.insert(blob.sha256.clone());
            }
            Err(error) => return Err(error),
        }
    }
    Ok(uploaded)
}

/// What a version says of its components, and what the answer of
/// `library_submit` says of that.
pub(crate) struct Components {
    /// The request's `components`.
    pub body: Vec<Value>,
    /// The answer's `views`: `sent`, `uploaded`, `without`.
    pub views: Value,
    /// The answer's `tables`: `sent`, `without`.
    pub tables: Value,
}

/// The tables of sizes and the 3D views of the library in `dir`, the views
/// `given` uploaded into the `space` of its working copy `stage` where it
/// lacks them, those of unchanged designs named as they are there.
pub(crate) fn components(
    service: &Service,
    (dir, stage, space): (&Path, &Path, &str),
    manifest: &Manifest,
    given: &[Given],
    control: Option<&Control>,
) -> Result<Components> {
    let keys = keys(dir, manifest)?;
    let mut why: BTreeMap<&str, String> = BTreeMap::new();
    let mut views: BTreeMap<String, Blob> = BTreeMap::new();
    let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
    for view in given {
        let Some((_, key)) = keys.iter().find(|(c, _)| c.id == view.component) else {
            continue;
        };
        if view.key.as_ref().is_some_and(|made_of| made_of != key) {
            why.insert(
                key,
                "its design changed while its 3D view was made".to_owned(),
            );
            continue;
        }
        let read = view
            .file
            .as_ref()
            .map_err(Clone::clone)
            .and_then(|path| Ok((path, view_file(path)?)));
        match read {
            Ok((path, data)) => {
                let sha256 = sha256_hex(&data);
                files.insert(sha256.clone(), path.clone());
                views.insert(key.clone(), (sha256, data.len() as u64));
            }
            Err(words) => {
                why.insert(key, words);
            }
        }
    }
    let blobs: Vec<Blob> = views
        .values()
        .cloned()
        .collect::<BTreeSet<Blob>>()
        .into_iter()
        .collect();
    let mut refused = BTreeSet::new();
    let mut uploaded = 0;
    if !blobs.is_empty() {
        if let Some(control) = control {
            control.report("Uploading the 3D views", None);
        }
        uploaded = session::with_api(service, |api| {
            let mut uploaded = 0;
            for part in blobs.chunks(BLOBS_ASKED) {
                uploaded += upload(api, space, part, &files, control, &mut refused)?;
            }
            Ok(uploaded)
        })?;
    }
    for (_, key) in &keys {
        if views.get(key).is_some_and(|(sha, _)| refused.contains(sha)) {
            views.remove(key);
            why.insert(key, "your storage has no room for its 3D view".to_owned());
        }
    }
    let others: BTreeSet<&str> = keys
        .iter()
        .map(|(_, key)| key.as_str())
        .filter(|key| !views.contains_key(*key))
        .collect();
    views.extend(kept(service, stage, space, &others)?);
    // Recorded once they are on the service, so that a version that is
    // refused does not have them made again.
    let record = json!({"format": 1, "views": views});
    write_atomically(&stage.join(RECORD), record.to_string().as_bytes())
        .map_err(|e| CloudError::io("cannot write the record of the library's 3D views", &e))?;

    let mut body = Vec::new();
    let (mut with_view, mut with_table) = (0, 0);
    let (mut no_view, mut no_table) = (Vec::new(), Vec::new());
    let without = |component: &ManifestComponent, reason: &str| json!({"component": component.id, "name": name_of(component), "reason": reason});
    for (component, key) in &keys {
        let mut entry = json!({"id": component.id});
        let design = std::fs::read(dir.join(&component.path))
            .map_err(|e| CloudError::io("a component's design cannot be read", &e))?;
        match size_table(component, &design) {
            Ok(Some(table)) => {
                entry["configuration"] = table;
                with_table += 1;
            }
            Ok(None) => {}
            Err(reason) => no_table.push(without(component, &reason)),
        }
        match views.get(key) {
            Some((sha256, size)) => {
                entry["viewer"] = json!({"sha256": sha256, "size": size});
                with_view += 1;
            }
            None => {
                let reason = why.get(key.as_str()).map(String::as_str);
                no_view.push(without(
                    component,
                    reason.unwrap_or("no 3D view of it was given"),
                ));
            }
        }
        if entry.as_object().is_some_and(|entry| entry.len() > 1) {
            body.push(entry);
        }
    }
    Ok(Components {
        body,
        views: json!({"sent": with_view, "uploaded": uploaded, "without": no_view}),
        tables: json!({"sent": with_table, "without": no_table}),
    })
}
