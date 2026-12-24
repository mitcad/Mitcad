// SPDX-License-Identifier: MIT
//! The component browser's zip downloads (mitcad#1579, app/COMMANDS.md
//! "Component from Web"): lists the contents and unpacks the models the
//! application chose, including their glTF resources, within one budget.
//! And the zip kept open while its files are unpacked one by one, for the
//! web browser component's own package (mitcad#6299).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use mitcad_model::exchange::is_gltf_path;
use mitcad_model_api::ApiError;
use mitcad_zip::{Archive, Entry, LARGE_ENTRY_LIMIT};
use serde_json::{Value, json};

/// At most this many entries are listed: a model's zip holds a few files,
/// and a zip with more is not one to pick from.
const MAX_ENTRIES: usize = 10_000;

/// How many zips this process opened here ([`zip_opens`]).
static OPENS: AtomicU64 = AtomicU64::new(0);

/// Opens the zip at `zip`: reads the whole file into memory. Every zip of
/// this module is opened here, so that the count is complete.
fn open(zip: &str) -> Result<Archive, ApiError> {
    OPENS.fetch_add(1, Ordering::Relaxed);
    Archive::open(Path::new(zip)).map_err(|e| ApiError(format!("{zip}: {e}")))
}

/// An archive path with forward slashes and only normal components.
fn normalized_name(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    if name.starts_with('/') || name.ends_with('/') || name.contains([':', '\0']) {
        return None;
    }
    let parts: Vec<_> = name
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.is_empty() || parts.iter().any(|part| part.ends_with(['.', ' '])) {
        return None;
    }
    Some(parts.join("/"))
}

fn files(archive: &Archive) -> impl Iterator<Item = (String, &Entry)> {
    archive
        .entries()
        .iter()
        .filter(|entry| !entry.is_dir())
        .filter_map(|entry| normalized_name(&entry.name).map(|name| (name, entry)))
}

/// A zip read once and kept in memory while its files are listed and
/// written, however many they are (mitcad#6299).
pub struct OpenZip {
    zip: String,
    archive: Archive,
}

/// Opens the zip at `zip`; an error for a file that is not a zip.
pub fn zip_open(zip: &str) -> Result<Box<OpenZip>, ApiError> {
    Ok(Box::new(OpenZip {
        zip: zip.to_owned(),
        archive: open(zip)?,
    }))
}

/// How many zips were opened here since the process started.
pub fn zip_opens() -> u64 {
    OPENS.load(Ordering::Relaxed)
}

impl OpenZip {
    /// The files of the zip (not its folders), in the archive's order, as
    /// JSON `[{"name", "size"}]`: `name` the entry's path inside the
    /// archive with `/` between folders, `size` its uncompressed size in
    /// bytes. Entries whose names would leave their folder are left out.
    pub fn list(&self) -> String {
        let entries: Vec<Value> = files(&self.archive)
            .take(MAX_ENTRIES)
            .map(|(name, entry)| json!({"name": name, "size": entry.size}))
            .collect();
        Value::Array(entries).to_string()
    }

    /// Writes the entry `name` to the file `target` (its folders made),
    /// decompressed and its CRC checked; refused for a name that would
    /// leave its folder, an encrypted entry or one that declares more than
    /// 4 GiB or expands too far (mitcad-zip's limits).
    pub fn extract(&self, name: &str, target: &str) -> Result<(), ApiError> {
        let (_, entry) = files(&self.archive)
            .find(|(path, _)| path == name)
            .ok_or_else(|| ApiError(format!("{}: no file named {name}", self.zip)))?;
        let data = self
            .archive
            .read_with_limit(entry, LARGE_ENTRY_LIMIT)
            .map_err(|e| ApiError(format!("{name}: {e}")))?;
        let target = Path::new(target);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder)
                .map_err(|e| ApiError(format!("{}: {e}", folder.display())))?;
        }
        fs::write(target, data).map_err(|e| ApiError(format!("{}: {e}", target.display())))
    }
}

/// [`OpenZip::list`] of the zip at `zip`, opened for this call.
pub fn zip_list(zip: &str) -> Result<String, ApiError> {
    Ok(zip_open(zip)?.list())
}

/// [`OpenZip::extract`] of the zip at `zip`, opened for this call: for one
/// file; several are written from one [`zip_open`].
pub fn zip_extract(zip: &str, name: &str, target: &str) -> Result<(), ApiError> {
    zip_open(zip)?.extract(name, target)
}

/// A web download can unpack to at most 512 MiB, with the reader's
/// ordinary 256 MiB per-file limit. The installer for signed browser
/// packages uses the separate ZIP entry point ([`OpenZip`]) with its
/// original limits.
const MAX_WEB_UNPACK_BYTES: u64 = 512 << 20;

fn read_web_entry(
    archive: &Archive,
    entry: &Entry,
    remaining: &mut u64,
) -> Result<Vec<u8>, ApiError> {
    *remaining = remaining.checked_sub(entry.size).ok_or_else(|| {
        ApiError("The selected files and their resources exceed 512 MiB when unpacked.".into())
    })?;
    archive
        .read(entry)
        .map_err(|error| ApiError(format!("{}: {error}", entry.name)))
}

fn write_web_entry(root: &Path, name: &str, data: &[u8]) -> Result<(), ApiError> {
    let target = root.join(name);
    let write = || -> std::io::Result<()> {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::File::create_new(&target)?.write_all(data)
    };
    write().map_err(|error| ApiError(format!("{name}: {error}")))
}

/// Unpacks only the selected models and their in-archive resources, with
/// no overwrite and one shared budget for all output. The output directory
/// is new, inside the application's private download folder.
pub fn zip_web_extract(zip: &str, chosen: &str, root: &str) -> Result<(), ApiError> {
    let chosen: Vec<String> =
        serde_json::from_str(chosen).map_err(|error| ApiError(error.to_string()))?;
    let archive = open(zip)?;
    let mut entries = HashMap::new();
    for (name, entry) in files(&archive) {
        entries
            .entry(name)
            .and_modify(|known| *known = None)
            .or_insert(Some(entry));
    }
    let find = |name: &str| -> Result<&Entry, ApiError> {
        match entries.get(name) {
            Some(Some(entry)) => Ok(*entry),
            Some(None) => Err(ApiError(format!(
                "{name}: more than one entry has this name"
            ))),
            None => Err(ApiError(format!("{name}: no such file in the archive"))),
        }
    };
    let root = Path::new(root);
    fs::create_dir(root).map_err(|error| ApiError(error.to_string()))?;
    let mut remaining = MAX_WEB_UNPACK_BYTES;
    let mut extracted = HashSet::new();
    let selected: HashSet<_> = chosen.iter().collect();
    for name in &chosen {
        let entry = find(name)?;
        if !extracted.insert(name.clone()) {
            continue;
        }
        let data = read_web_entry(&archive, entry, &mut remaining)?;
        let dependencies = if is_gltf_path(name) {
            mitcad_gltf::external_resource_paths(&data)
                .map_err(|error| ApiError(format!("{name}: {error}")))?
        } else {
            Vec::new()
        };
        write_web_entry(root, name, &data)?;
        drop(data);
        let (parent, _) = name.rsplit_once('/').unwrap_or(("", name));
        for relative in dependencies {
            let relative = relative.to_string_lossy().replace('\\', "/");
            let dependency = if parent.is_empty() {
                relative
            } else {
                format!("{parent}/{relative}")
            };
            if !selected.contains(&dependency) && extracted.insert(dependency.clone()) {
                let entry = find(&dependency)?;
                let data = read_web_entry(&archive, entry, &mut remaining)?;
                write_web_entry(root, &dependency, &data)?;
            }
        }
    }
    Ok(())
}

/// Keeps a waiting model's companions at the same relative paths beside
/// its new copy. The browser may free its download folder immediately.
pub fn copy_web_gltf_resources(source: &str, target: &str) -> Result<(), ApiError> {
    let source = Path::new(source);
    let target = Path::new(target);
    let (Some(source_folder), Some(target_folder)) = (source.parent(), target.parent()) else {
        return Err(ApiError("The glTF file has no folder.".into()));
    };
    let data = fs::read(source).map_err(|error| ApiError(error.to_string()))?;
    let paths =
        mitcad_gltf::external_resource_paths(&data).map_err(|error| ApiError(error.to_string()))?;
    let mut copied = HashSet::new();
    for path in paths {
        if !copied.insert(path.clone()) {
            continue;
        }
        let resource =
            mitcad_gltf::resolve_external_resource(source_folder, &path).map_err(ApiError)?;
        let destination = target_folder.join(path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| ApiError(error.to_string()))?;
        }
        let mut input = fs::File::open(resource).map_err(|error| ApiError(error.to_string()))?;
        let mut output =
            fs::File::create_new(destination).map_err(|error| ApiError(error.to_string()))?;
        std::io::copy(&mut input, &mut output).map_err(|error| ApiError(error.to_string()))?;
    }
    Ok(())
}
