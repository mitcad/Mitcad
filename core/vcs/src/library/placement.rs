// SPDX-License-Identifier: MIT
//! Where the curators of MitCad Cloud put a Community library's categories
//! in the one tree of groups (mitcad#6930), kept beside the library's clone
//! in the library cache.
//!
//! A library's manifest is its publisher's proposal; the curators may have
//! put a category elsewhere. The catalogue lists the library's components in
//! the curated groups before the library is got, so they stay there after it
//! is got, also offline: [`Placement::component_groups`] is the one place
//! that decides the groups of a library's component, for every list and
//! picker. Only a library got from MitCad Cloud has a placement; any other
//! library, and a folder of one's own, has the manifest's groups. The
//! library's files and its commits are never changed.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::manifest::{GroupPath, Manifest, ManifestComponent, path_names};
use super::{LibraryCache, LibraryRepo};
use crate::VcsError;
use crate::remote::check_url;

/// The placement's file in a clone's folder, beside the repository.
const PLACEMENT_FILE: &str = "mitcad-placement.json";

/// The place of a curated group's names in the groups' order: after the
/// groups of the libraries' own lists, then by name, as the application
/// orders the groups of the catalogue's components.
pub const CURATED_ORDER: usize = 100_000;

/// A library's categories in the curated tree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    /// The curated group's names from the top, by the category's path in
    /// the manifest ([`path_key`]).
    #[serde(default)]
    groups: BTreeMap<String, Vec<String>>,
}

/// A path of group names as it is compared: trimmed, in lower case.
fn path_key(names: &[String]) -> String {
    names
        .iter()
        .map(|name| name.trim().to_lowercase())
        .collect::<Vec<_>>()
        .join("/")
}

/// The placement kept in the clone's folder `dir`; an empty one without it
/// or when it cannot be read.
fn kept(dir: &Path) -> Placement {
    std::fs::read(dir.join(PLACEMENT_FILE))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default()
}

impl Placement {
    /// The placement of MitCad Cloud's answer (`library_placement`: `items`
    /// with each category's `path` in the manifest and its `group`). None
    /// when the answer names no version: the library is not listed now, which
    /// says nothing of its groups.
    pub fn of_answer(answer: &Value) -> Option<Self> {
        answer["version"].as_str().filter(|v| !v.is_empty())?;
        let mut groups = BTreeMap::new();
        for item in answer["items"].as_array()? {
            let path = path_names(item["path"].as_str().unwrap_or_default());
            let group = path_names(item["group"]["path"].as_str().unwrap_or_default());
            if !path.is_empty() && !group.is_empty() {
                groups.insert(path_key(&path), group);
            }
        }
        Some(Self { groups })
    }

    /// The groups of a component, one per category, its home first: each
    /// category's curated group by the category's path, and the manifest's
    /// own for a category the placement lacks (a newer one, or a change of
    /// one's own).
    pub fn component_groups(
        &self,
        manifest: &Manifest,
        component: &ManifestComponent,
    ) -> Vec<GroupPath> {
        let mut groups = manifest.component_groups(component);
        for group in &mut groups {
            if let Some(names) = self.groups.get(&path_key(&group.names)) {
                group.names.clone_from(names);
                group.order = vec![CURATED_ORDER; names.len()];
            }
        }
        groups
    }
}

impl LibraryRepo {
    /// The curated placement kept beside this clone; an empty one for a
    /// library that is not MitCad Cloud's, or whose placement was never
    /// read.
    pub fn placement(&self) -> Placement {
        kept(self.dir())
    }
}

impl LibraryCache {
    /// Keeps the curated placement of the library at `url` beside its clone;
    /// whether it differs from the one kept before. Nothing when the library
    /// is not kept here.
    pub fn keep_placement(&self, url: &str, placement: &Placement) -> Result<bool, VcsError> {
        let url = check_url(url).map_err(|e| VcsError::Command(e.to_string()))?;
        let dir = self.dir_for(&url);
        if !dir.join("HEAD").is_file() || kept(&dir) == *placement {
            return Ok(false);
        }
        let path = dir.join(PLACEMENT_FILE);
        let data = serde_json::to_vec(placement).map_err(|e| VcsError::Command(e.to_string()))?;
        mitcad_model::file::write_atomically(&path, &data)
            .map_err(|e| crate::io_error("write", &path, e))?;
        Ok(true)
    }
}
