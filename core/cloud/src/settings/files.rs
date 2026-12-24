// SPDX-License-Identifier: MIT
//! The files of a settings profile (mitcad#1959): the user's own drawing
//! templates, materials with their appearances and print profiles, in the
//! user's library folder. Only the folders of the catalogue
//! ([`super::catalogue::FILE_FOLDERS`]) and only JSON files are read or
//! written; a path of the profile that would leave them is not used.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::catalogue;
use super::merge::Values;
use crate::error::{CloudError, Result};
use crate::tutorial::package_path;
use crate::workcopy::sha256_hex;

/// The largest file synced (a sheet template with images).
pub const MAX_FILE: u64 = 16 << 20;
/// Files synced at most, and folders read below a library folder.
const MAX_FILES: usize = 2000;
const MAX_DEPTH: usize = 4;

/// A file by its content.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRef {
    pub sha256: String,
    pub size: u64,
}

/// Files by their path in the profile (`drawing-templates/a3.json`).
pub type FileMap = BTreeMap<String, FileRef>;

/// The files for the merge, a file being its hash and size.
pub fn as_values(files: &FileMap) -> Values {
    files
        .iter()
        .map(|(path, file)| {
            (
                path.clone(),
                json!({"sha256": file.sha256, "size": file.size}),
            )
        })
        .collect()
}

pub fn from_values(values: &Values) -> FileMap {
    values
        .iter()
        .filter_map(|(path, value)| Some((path.clone(), file_of(value)?)))
        .collect()
}

pub fn file_of(value: &Value) -> Option<FileRef> {
    serde_json::from_value(value.clone()).ok()
}

/// Whether a path of a profile may be used here: in a synced folder, on
/// every system the same, and in a category that is on.
pub fn usable(path: &str, categories: &[String]) -> bool {
    package_path(path)
        && catalogue::file_category(path).is_some_and(|c| categories.iter().any(|on| on == c))
}

/// The place of a profile's path below `folder`.
pub fn place(folder: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(folder.to_path_buf(), |at, part| at.join(part))
}

/// The files of the library `folder` that are synced; links are not
/// followed and files over [`MAX_FILE`] stay on the computer.
pub fn read(folder: &Path, categories: &[String]) -> FileMap {
    let mut out = FileMap::new();
    if folder.as_os_str().is_empty() {
        return out;
    }
    for (start, category) in catalogue::FILE_FOLDERS {
        if categories.iter().any(|on| on == category) {
            read_into(folder, start.trim_end_matches('/'), 0, categories, &mut out);
        }
    }
    out
}

fn read_into(folder: &Path, at: &str, depth: usize, categories: &[String], out: &mut FileMap) {
    let Ok(entries) = fs::read_dir(place(folder, at)) else {
        return;
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let path = format!("{at}/{name}");
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            if depth < MAX_DEPTH {
                read_into(folder, &path, depth + 1, categories, out);
            }
        } else if kind.is_file()
            && out.len() < MAX_FILES
            && usable(&path, categories)
            && entry.metadata().is_ok_and(|meta| meta.len() <= MAX_FILE)
            && let Ok(data) = fs::read(entry.path())
        {
            out.insert(
                path,
                FileRef {
                    sha256: sha256_hex(&data),
                    size: data.len() as u64,
                },
            );
        }
    }
}

/// The hash of the file at a profile's path (empty: none).
pub fn hash_at(folder: &Path, path: &str) -> String {
    fs::read(place(folder, path)).map_or_else(|_| String::new(), |data| sha256_hex(&data))
}

/// Where a downloaded file waits until the application takes it: beside
/// the state file, by its hash.
pub fn staged(state: &Path, sha256: &str) -> PathBuf {
    state.with_extension("files").join(sha256)
}

/// Writes a file of the profile into the library folder.
pub fn write(folder: &Path, path: &str, data: &[u8]) -> Result<()> {
    let to = place(folder, path);
    let failed =
        |e: std::io::Error| CloudError::io("cannot write a file of the settings profile", &e);
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    mitcad_model::file::write_atomically(&to, data).map_err(failed)
}
