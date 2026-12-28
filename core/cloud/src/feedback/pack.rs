// SPDX-License-Identifier: MIT
//! The files of an imported assembly as one zip for a report (mitcad#7096).
//!
//! The zip has exactly the files the import read, each once. Their paths in
//! it start at their nearest common folder, so that an assembly's
//! references still resolve once it is unpacked, and say nothing of the
//! path above it, which can hold the user's name. A user's own folder and
//! a drive are never crossed: files of another drive, or outside the
//! user's folder the assembly is in, go into a folder of their own
//! (`other-folder-1`) beside the main assembly, where the imports search by
//! name.
//!
//! [`LIST_FILE`] in the zip names the main file and says how the assembly
//! names each file, cut to the part that agrees with its path in the zip.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use mitcad_vcs::remote::Control;
use mitcad_zip::StreamWriter;
use serde::Deserialize;
use serde_json::json;

use super::size_text;
use crate::error::{CloudError, ErrorClass, Result};
use crate::turns::stop_when_cancelled;

/// The list in the zip.
pub(super) const LIST_FILE: &str = "mitcad-files.json";
/// The folder of the files that share no folder with the main file.
const OTHER: &str = "other-folder-";
/// The progress while the files are packed.
const PACKING: &str = "Packing the files";

/// What `feedback_send` packs: the field `imported_files`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct ImportedFiles {
    /// Where the zip is made (absolute); it goes with the report.
    pub zip: String,
    /// Its name in the report.
    pub name: String,
    /// The file the design was imported from.
    pub main: String,
    /// The other files the import read.
    #[serde(default)]
    pub files: Vec<ImportedFile>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(super) struct ImportedFile {
    /// Where the import found it.
    pub path: String,
    /// Its path as the assembly names it.
    #[serde(default)]
    pub saved: String,
}

/// The zip made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Packed {
    pub files: usize,
    /// Files that are gone or cannot be read since the import.
    pub left_out: usize,
    pub size: u64,
}

/// A file of the zip.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Planned {
    /// Its path in the zip.
    name: String,
    path: String,
    /// How the assembly names it, cut to what its path in the zip has too;
    /// more than one when it is referenced by several paths.
    saved: Vec<String>,
}

/// A path taken apart, whichever system wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    /// The drive, the share or `/`, in lower case where case says nothing.
    root: String,
    folders: Vec<String>,
    name: String,
    /// A path of a system where case says nothing.
    windows: bool,
}

impl Place {
    fn of(path: &str) -> Option<Self> {
        let plain = path.strip_prefix(r"\\?\").unwrap_or(path);
        let plain = match plain.strip_prefix(r"UNC\") {
            Some(share) if plain.len() < path.len() => format!(r"\\{share}"),
            _ => plain.to_owned(),
        };
        let bytes = plain.as_bytes();
        let drive = bytes.len() > 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'\\' | b'/');
        let share = plain.starts_with(r"\\") || plain.starts_with("//");
        let windows = drive || share;
        let mut parts: Vec<String> = Vec::new();
        for part in plain.split(|c| c == '/' || (windows && c == '\\')) {
            match part {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                part => parts.push(part.to_owned()),
            }
        }
        let heads = if share { 2 } else { usize::from(drive) };
        if parts.len() <= heads {
            return None;
        }
        let name = parts.pop()?;
        let folders = parts.split_off(heads);
        Some(Self {
            root: if windows {
                parts.join("/").to_lowercase()
            } else {
                "/".to_owned()
            },
            folders,
            name,
            windows,
        })
    }

    /// `part` as two paths of this place's system are compared.
    fn same(&self, part: &str) -> String {
        if self.windows {
            part.to_lowercase()
        } else {
            part.to_owned()
        }
    }

    /// How many of its first folders lead to a user's own place or to a
    /// drive the system mounted: a common folder is never above it.
    /// `home` is this user's folder.
    fn own_depth(&self, home: Option<&Place>) -> usize {
        let is = |at: usize, names: &[&str]| {
            self.folders
                .get(at)
                .is_some_and(|folder| names.iter().any(|name| folder.eq_ignore_ascii_case(name)))
        };
        let has = |count: usize| self.folders.len() >= count;
        // An older Windows' "Documents and Settings".
        let settings = |at: usize| {
            self.folders.get(at).is_some_and(|folder| {
                let folder = folder.to_lowercase();
                folder.split(' ').eq(["documents", "and", "settings"])
            })
        };
        // The folder that holds the users' folders: /home, C:\Users,
        // /var/home, /mnt/c/Users.
        let mut depth = (0..3)
            .find(|at| (is(*at, &["home", "users"]) || settings(*at)) && has(at + 2))
            .map_or(0, |at| at + 2);
        if !self.windows {
            if is(0, &["run"]) && is(1, &["media"]) && has(4) {
                depth = depth.max(4);
            } else if is(0, &["media"]) && has(3) {
                depth = depth.max(3);
            } else if is(0, &["volumes"]) && has(2) {
                depth = depth.max(2);
            } else if is(0, &["root"]) {
                depth = depth.max(1);
            }
        }
        if let Some(home) = home
            && home.root == self.root
        {
            // The user's folder is a path of its own: its last part too.
            let mut own: Vec<String> = home.folders.iter().map(|f| self.same(f)).collect();
            own.push(self.same(&home.name));
            let mine: Vec<String> = self.folders.iter().map(|f| self.same(f)).collect();
            if mine.starts_with(&own) {
                depth = depth.max(own.len());
            }
        }
        depth
    }

    /// The drive or the user's folder it is in: files of one key have a
    /// common folder.
    fn key(&self, depth: usize) -> String {
        let own: Vec<String> = self.folders[..depth].iter().map(|f| self.same(f)).collect();
        format!("{}|{}", self.root, own.join("/"))
    }

    fn identity(&self) -> String {
        let folders: Vec<String> = self.folders.iter().map(|f| self.same(f)).collect();
        format!(
            "{}|{}|{}",
            self.root,
            folders.join("/"),
            self.same(&self.name)
        )
    }
}

/// How many first folders all of `places` share, at least `least`.
fn common_folders(places: &[&Place], least: usize) -> usize {
    let Some((first, rest)) = places.split_first() else {
        return least;
    };
    let mut common = first.folders.len();
    for place in rest {
        let same = first
            .folders
            .iter()
            .zip(&place.folders)
            .take_while(|(a, b)| first.same(a) == first.same(b))
            .count();
        common = common.min(same);
    }
    common.max(least)
}

/// The end of the path `saved` that the file's path `inside` a common
/// folder has too, at least the file's name: nothing of where the assembly
/// was saved.
fn saved_tail(saved: &str, inside: &[String]) -> Option<String> {
    let parts: Vec<&str> = saved
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .collect();
    let agree = parts
        .iter()
        .rev()
        .zip(inside.iter().rev())
        .take_while(|(a, b)| a.to_lowercase() == b.to_lowercase())
        .count()
        .max(1);
    let tail = parts.get(parts.len().checked_sub(agree)?..)?;
    let separator = if saved.contains('\\') { "\\" } else { "/" };
    (!tail.is_empty()).then(|| tail.join(separator))
}

/// The zip's files, the main one first; none when `files.main` is no path.
fn plan(files: &ImportedFiles, home: Option<&str>) -> Vec<Planned> {
    let home = home.and_then(Place::of);
    let mut places: Vec<(Place, String, Vec<String>)> = Vec::new();
    let mut known: BTreeMap<String, usize> = BTreeMap::new();
    let main = ImportedFile {
        path: files.main.clone(),
        saved: String::new(),
    };
    for file in std::iter::once(&main).chain(&files.files) {
        let Some(place) = Place::of(&file.path) else {
            if places.is_empty() {
                return Vec::new();
            }
            continue;
        };
        let at = *known.entry(place.identity()).or_insert_with(|| {
            places.push((place, file.path.clone(), Vec::new()));
            places.len() - 1
        });
        if !file.saved.is_empty() && !places[at].2.contains(&file.saved) {
            places[at].2.push(file.saved.clone());
        }
    }

    // The files by the drive or the user's folder they are in, the main
    // file's first.
    let mut groups: Vec<(String, usize, Vec<usize>)> = Vec::new();
    for (index, (place, _, _)) in places.iter().enumerate() {
        let depth = place.own_depth(home.as_ref());
        let key = place.key(depth);
        match groups.iter_mut().find(|(known, _, _)| *known == key) {
            Some((_, _, members)) => members.push(index),
            None => groups.push((key, depth, vec![index])),
        }
    }

    let mut inside: Vec<Vec<String>> = vec![Vec::new(); places.len()];
    let mut beside: Vec<String> = Vec::new();
    let mut taken: HashSet<String> = HashSet::new();
    let mut other = 0;
    for (number, (_, depth, members)) in groups.iter().enumerate() {
        let of: Vec<&Place> = members.iter().map(|index| &places[*index].0).collect();
        let common = common_folders(&of, *depth);
        // Another group's folder stands beside the main file, under a name
        // nothing there has.
        let mut prefix: Vec<String> = Vec::new();
        if number > 0 {
            prefix.clone_from(&beside);
            loop {
                other += 1;
                let name = format!("{OTHER}{other}");
                if !taken.contains(&name) {
                    prefix.push(name);
                    break;
                }
            }
        }
        for index in members {
            let place = &places[*index].0;
            let mut path = prefix.clone();
            path.extend(place.folders[common..].iter().cloned());
            path.push(place.name.clone());
            inside[*index] = path;
        }
        if number == 0 {
            beside = inside[0][..inside[0].len() - 1].to_vec();
            taken = members
                .iter()
                .filter(|index| inside[**index].starts_with(&beside))
                .filter_map(|index| inside[*index].get(beside.len()))
                .map(|name| name.to_lowercase())
                .collect();
        }
    }

    places
        .into_iter()
        .zip(inside)
        .map(|((_, path, saved), inside)| {
            let mut tails: Vec<String> = Vec::new();
            for saved in &saved {
                if let Some(tail) = saved_tail(saved, &inside)
                    && !tails.contains(&tail)
                {
                    tails.push(tail);
                }
            }
            Planned {
                name: inside.join("/"),
                path,
                saved: tails,
            }
        })
        .collect()
}

/// The zip's file while it fits: past `room` it goes, and what follows is
/// only counted, so that the size can be told.
struct Room {
    file: Option<fs::File>,
    path: PathBuf,
    written: u64,
    room: u64,
}

impl Room {
    fn make(path: &Path, room: u64) -> io::Result<Self> {
        Ok(Self {
            file: Some(fs::File::create(path)?),
            path: path.to_owned(),
            written: 0,
            room,
        })
    }

    fn remove(&mut self) {
        if self.file.take().is_some() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

impl Write for Room {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.written += bytes.len() as u64;
        if self.written > self.room {
            self.remove();
        }
        if let Some(file) = &mut self.file {
            file.write_all(bytes)?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().map_or(Ok(()), Write::flush)
    }
}

/// The packed files do not fit in the report: their size, and the limit.
fn over(size: u64, limit: u64) -> CloudError {
    CloudError::new(
        ErrorClass::TooLarge,
        format!(
            "The imported files are {} packed. With them the report is larger than the {} a report takes.",
            size_text(size),
            size_text(limit)
        ),
    )
    .with_detail(json!({"code": "files_too_large", "size": size, "limit": limit}))
}

/// Packs `files` into their zip. Over `room` (what the report's `limit`
/// leaves for it) nothing is kept and the error says the size; nor is
/// anything kept when it is cancelled or fails.
pub(super) fn pack(
    files: &ImportedFiles,
    room: u64,
    limit: u64,
    home: Option<&str>,
    control: Option<&Control>,
) -> Result<Packed> {
    let zip = Path::new(&files.zip);
    if let Some(folder) = zip.parent() {
        fs::create_dir_all(folder)
            .map_err(|e| CloudError::io("cannot make the reports' folder", &e))?;
    }
    let sink = Room::make(zip, room).map_err(|e| CloudError::io("cannot pack the files", &e))?;
    let made = write(files, sink, limit, home, control);
    if made.is_err() {
        // Nothing half-made stays in the reports' folder.
        let _ = fs::remove_file(zip);
    }
    made
}

fn write(
    files: &ImportedFiles,
    sink: Room,
    limit: u64,
    home: Option<&str>,
    control: Option<&Control>,
) -> Result<Packed> {
    let planned = plan(files, home);
    let Some(main) = planned.first() else {
        return Err(CloudError::invalid("the imported file is not there"));
    };
    let total: u64 = planned
        .iter()
        .filter_map(|file| fs::metadata(&file.path).ok())
        .map(|data| data.len())
        .sum::<u64>()
        .max(1);
    let room = sink.room;
    let mut writer = StreamWriter::new(sink);
    let mut done = 0u64;
    let mut step = |bytes: u64| -> io::Result<()> {
        done += bytes;
        if let Some(control) = control {
            if control.is_cancelled() {
                return Err(io::Error::other("cancelled"));
            }
            let percent = done.saturating_mul(100) / total;
            control.report(PACKING, Some(percent.min(100) as u8));
        }
        Ok(())
    };
    let failed = |error: &io::Error| match stop_when_cancelled(control) {
        Err(cancelled) => cancelled,
        Ok(()) => CloudError::io("cannot pack the files", error),
    };
    if let Some(control) = control {
        control.report(PACKING, Some(0));
    }
    let mut rows = Vec::new();
    let mut packed = 0;
    let mut left_out = 0;
    for file in &planned {
        stop_when_cancelled(control)?;
        let mut data = match fs::File::open(&file.path) {
            Ok(data) => data,
            // The file that shows the fault: without it the zip is none.
            Err(error) if packed == 0 => return Err(failed(&error)),
            Err(_) => {
                left_out += 1;
                continue;
            }
        };
        writer
            .add_from(&file.name, &mut data, &mut step)
            .map_err(|error| failed(&error))?;
        packed += 1;
        if file.saved.is_empty() {
            rows.push(json!({"file": file.name}));
        }
        rows.extend(
            file.saved
                .iter()
                .map(|saved| json!({"file": file.name, "saved": saved})),
        );
    }
    let list = json!({"main": main.name, "files": rows});
    let list = serde_json::to_vec_pretty(&list).map_err(|e| CloudError::invalid(e.to_string()))?;
    writer
        .add_from(LIST_FILE, &mut list.as_slice(), &mut |_| Ok(()))
        .map_err(|error| failed(&error))?;
    let size = writer.size();
    if size > room {
        return Err(over(size, limit));
    }
    writer.finish().map_err(|error| failed(&error))?;
    Ok(Packed {
        files: packed,
        left_out,
        size,
    })
}

/// This user's folder, which no path in a zip shows.
pub(super) fn home() -> Option<String> {
    ["HOME", "USERPROFILE"]
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .filter(|home| !home.is_empty())
}

#[cfg(test)]
#[path = "pack_tests.rs"]
mod tests;
