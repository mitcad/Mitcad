// SPDX-License-Identifier: MIT
//! Where the items of a CAM library are read (mitcad#7226): the project's
//! library first, then the user's. Machines, posts, tool libraries,
//! holders, fixtures, templates and cutting data have the same folders and
//! files in both ([`super::library`]).
//!
//! - [`reading_places`] is the one list of the folders to read, for a
//!   project; of two items of the same name the first one found is used,
//!   which is the project's.
//! - Holders and fixtures have no count of their saves in their files (a
//!   fixture is any design file put in the folder, and a holder file an
//!   older MitCad writes would lose one): a save of theirs names the
//!   [`revision`] of the file it read, which its content gives.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::library::{
    self, CamLibrary, FIXTURES_DIR, HOLDERS_DIR, MACHINES_DIR, POSTS_DIR, library_folder,
};
use super::tool_library::TOOL_LIBRARIES_DIR;
use super::valid_id;
use crate::sha256::Sha256;

/// The kinds of items a CAM library keeps one file each of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CamItemKind {
    Machine,
    Post,
    ToolLibrary,
    Holder,
    Fixture,
    Template,
}

impl CamItemKind {
    pub const ALL: [CamItemKind; 6] = [
        CamItemKind::Machine,
        CamItemKind::Post,
        CamItemKind::ToolLibrary,
        CamItemKind::Holder,
        CamItemKind::Fixture,
        CamItemKind::Template,
    ];

    /// The kind's folder in a library folder.
    pub fn folder(self) -> &'static str {
        match self {
            CamItemKind::Machine => MACHINES_DIR,
            CamItemKind::Post => POSTS_DIR,
            CamItemKind::ToolLibrary => TOOL_LIBRARIES_DIR,
            CamItemKind::Holder => HOLDERS_DIR,
            CamItemKind::Fixture => FIXTURES_DIR,
            CamItemKind::Template => "cam/templates",
        }
    }

    /// The file of the item `id` (a fixture's name) in a library folder;
    /// None when there is none.
    pub fn file(self, folder: &Path, id: &str) -> Option<PathBuf> {
        if self == CamItemKind::Fixture {
            return library::find_fixture(folder, id).map(|f| f.path);
        }
        if !valid_id(id) {
            return None;
        }
        let path = folder.join(self.folder()).join(format!("{id}.json"));
        std::fs::symlink_metadata(&path)
            .is_ok_and(|m| m.is_file())
            .then_some(path)
    }
}

/// The library folders to read in, the first to be used first: the
/// project's (when there is a project), then the user's (when there is a
/// user library).
pub fn reading_places(project: Option<&Path>) -> Vec<(CamLibrary, PathBuf)> {
    [CamLibrary::Project, CamLibrary::User]
        .into_iter()
        .filter_map(|library| {
            library_folder(library, project)
                .ok()
                .map(|folder| (library, folder))
        })
        .collect()
}

/// The places to look an item up in: `library`'s alone when one is named
/// (refused in words when there is none), else [`reading_places`].
pub fn places_named(
    library: Option<CamLibrary>,
    project: Option<&Path>,
) -> Result<Vec<(CamLibrary, PathBuf)>, String> {
    match library {
        Some(library) => Ok(vec![(library, library_folder(library, project)?)]),
        None => Ok(reading_places(project)),
    }
}

/// The holders of the user's and the project's libraries, the project's
/// first, and what could not be read.
pub fn reachable_holders(project: Option<&Path>) -> (Vec<library::LibraryHolder>, Vec<String>) {
    let mut all = Vec::new();
    let mut problems = Vec::new();
    for (library, folder) in reading_places(project) {
        let (found, trouble) = library::read_holders(library, &folder);
        all.extend(found);
        problems.extend(trouble);
    }
    (all, problems)
}

/// The holder a tool's holder text names (case and spaces free): the
/// project's, else the user's.
pub fn reachable_holder(name: &str, project: Option<&Path>) -> Option<library::LibraryHolder> {
    let key = library::HolderFile::key(name);
    if key.is_empty() {
        return None;
    }
    reachable_holders(project)
        .0
        .into_iter()
        .find(|h| library::HolderFile::key(&h.holder.name) == key)
}

/// What a file holds now, to name in a save of it: the first 16 digits of
/// its content's SHA-256; None without a file.
pub fn revision(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(Sha256::of(&bytes).to_string().chars().take(16).collect())
}

/// Refuses a save or a delete of a file that changed since its `expected`
/// [`revision`] was read (empty: there must be no file yet). `what` is
/// the item's name, or whole words with a first capital.
pub fn check_revision(what: &str, expected: Option<&str>, path: &Path) -> Result<(), String> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let now = revision(path).unwrap_or_default();
    if now == expected {
        return Ok(());
    }
    Err(if expected.is_empty() {
        format!("{what} exists already.")
    } else {
        format!(
            "{what} was changed elsewhere since you opened it: open it again and repeat the change."
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model_testkit::temp::unique_temp_dir;

    #[test]
    fn a_revision_follows_the_content_and_refuses_a_save_in_between() {
        let dir = unique_temp_dir("cam-places-revision");
        let path = dir.join("a.json");
        assert_eq!(revision(&path), None);
        check_revision("Shrink 20", Some(""), &path).unwrap();
        std::fs::write(&path, "one").unwrap();
        let read = revision(&path).unwrap();
        assert_eq!(read.len(), 16);
        check_revision("Shrink 20", Some(&read), &path).unwrap();
        check_revision("Shrink 20", None, &path).unwrap();
        assert!(
            check_revision("Shrink 20", Some(""), &path)
                .unwrap_err()
                .contains("exists already")
        );
        std::fs::write(&path, "two").unwrap();
        assert!(
            check_revision("Shrink 20", Some(&read), &path)
                .unwrap_err()
                .contains("changed elsewhere")
        );
    }

    #[test]
    fn every_kind_has_a_folder_of_its_own() {
        for (i, kind) in CamItemKind::ALL.iter().enumerate() {
            for other in &CamItemKind::ALL[..i] {
                assert_ne!(kind.folder(), other.folder());
            }
        }
    }

    #[test]
    fn a_project_is_read_before_the_user() {
        let project = unique_temp_dir("cam-places-project");
        let places = reading_places(Some(&project));
        assert_eq!(places[0].0, CamLibrary::Project);
        assert_eq!(places[0].1, project.join(library::PROJECT_LIBRARY_DIR));
        assert!(
            reading_places(None)
                .iter()
                .all(|(l, _)| *l == CamLibrary::User)
        );
    }
}
