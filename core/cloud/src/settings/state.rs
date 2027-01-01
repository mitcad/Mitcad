// SPDX-License-Identifier: MIT
//! What this computer remembers of its settings sync (mitcad#1959), in a
//! file of the application's data folder: whether the user turned it on
//! here, the profile it follows, what was last synced (the merge's base)
//! and what waits to be applied. No token and no unsynced setting is in it.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::files::FileMap;
use super::merge::Values;
use crate::error::{CloudError, Result};

const VERSION: u32 = 1;

/// The profile followed before a switch made elsewhere, for Undo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Followed {
    pub id: String,
    pub name: String,
}

/// A setting the profile brings that the application has not taken yet.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Incoming {
    pub value: Value,
    /// What this computer had when it was decided: a setting changed since
    /// then stays as the user just made it.
    pub was: Value,
}

/// A file the profile brings: its data waits in the staging folder.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IncomingFile {
    /// Empty: the file goes.
    pub sha256: String,
    pub size: u64,
    /// The file's hash here when it was decided (empty: none).
    pub was: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub version: u32,
    /// The user turned sync on here. Signing in never sets it.
    pub on: bool,
    pub service: String,
    /// The account sync was turned on with: another account's sign-in
    /// syncs nothing.
    pub account_id: String,
    pub device_id: String,
    pub device_name: String,
    pub profile_id: String,
    pub profile_name: String,
    /// It follows an organization's profile directly: its own changes go
    /// to the personal layer over it.
    pub layer: bool,
    pub categories: Vec<String>,
    /// The base of the next merge: the synced settings and files as the
    /// profile and this computer last agreed on.
    pub base: Values,
    pub base_files: FileMap,
    /// How many rows of `catalogue::CHANGED_DEFAULTS` the base was made
    /// with; none in a file of a version before them.
    pub defaults_known: usize,
    pub incoming: BTreeMap<String, Incoming>,
    pub incoming_files: BTreeMap<String, IncomingFile>,
    /// The organization profile under it: its name ("" none), what it
    /// locks, and that it is no longer shared with the user.
    pub organization: String,
    pub locks: Vec<String>,
    pub organization_gone: bool,
    /// This platform keeps its own keyboard shortcuts.
    pub own_shortcuts: bool,
    /// Settings kept in the profile that this platform cannot use.
    pub not_here: Vec<String>,
    pub last_sync: String,
    /// The newest version of the profile this computer has seen: a later
    /// one is another computer's.
    pub seen_version: i64,
    /// The computer whose changes the last merge joined with this one's
    /// ("" one without a known name), and how many changes came; 0 when
    /// none came from another computer.
    pub merged_from: String,
    pub merged_count: usize,
    /// Why the last sync failed ("" it did not), its class.
    pub problem: String,
    /// The profile followed before the web switched it.
    pub before: Option<Followed>,
    /// How many settings that switch changed here.
    pub switched_changes: usize,
}

impl State {
    /// The state in `path`; a missing file is a computer that never
    /// synced. A file that cannot be read counts as sync off: nothing is
    /// sent on a guess.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read(path) else {
            return Self::default();
        };
        match serde_json::from_slice::<Self>(&text) {
            Ok(state) if state.version <= VERSION => state,
            _ => Self::default(),
        }
    }

    pub fn save(&mut self, path: &Path) -> Result<()> {
        self.version = VERSION;
        let failed =
            |e: std::io::Error| CloudError::io("cannot keep the state of settings sync", &e);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        let text =
            serde_json::to_vec_pretty(self).map_err(|e| CloudError::invalid(e.to_string()))?;
        mitcad_model::file::write_atomically(path, &text).map_err(|e| {
            CloudError::invalid(format!("cannot keep the state of settings sync: {e}"))
        })
    }

    /// Sync works for this account on this service.
    pub fn is_for(&self, service: &str, account: &str) -> bool {
        self.on && self.service == service && !account.is_empty() && self.account_id == account
    }

    /// Nothing synced yet: the next merge starts from here.
    pub fn forget_synced(&mut self) {
        self.base.clear();
        self.base_files.clear();
        self.incoming.clear();
        self.incoming_files.clear();
        self.locks.clear();
        self.organization.clear();
        self.organization_gone = false;
        self.not_here.clear();
        self.seen_version = 0;
    }

    /// Off: what the profile brought stays as this computer's own settings,
    /// and no lock holds any more.
    pub fn turn_off(&mut self) {
        self.on = false;
        self.forget_synced();
        self.problem.clear();
        self.merged_from.clear();
        self.merged_count = 0;
        self.before = None;
        self.switched_changes = 0;
    }
}
