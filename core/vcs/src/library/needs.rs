// SPDX-License-Identifier: MIT
//! The oldest MitCad that can use a library's version (mitcad#7272): its
//! manifest's `min_mitcad` against the running program. A version that
//! needs a newer MitCad is listed and says so, but is not inserted from, and
//! the newest version that this MitCad can use is taken in its place
//! ([`LibraryRepo::newest`]).
//!
//! The field is read also from a manifest that this MitCad cannot read
//! otherwise: a library for a newer MitCad may have blocks of another form.
//! One that is missing or empty stops nothing; one that is no version stops
//! nothing either and is told ([`unread_note`]), once in the application's
//! log.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use gix::ObjectId;
use serde::Deserialize;
use serde_json::{Value, json};

use super::manifest::{LIBRARY_MANIFEST, read_json, version_text};
use super::{LibraryRepo, LibraryVersion};
use crate::VcsError;

/// What a library's version needs that the running MitCad is not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeedsMitcad {
    /// The library's name for people.
    pub library: String,
    /// The oldest MitCad that can use the version (`0.97.0`).
    pub mitcad: String,
}

impl NeedsMitcad {
    /// What the version of the library named `library` needs, when the
    /// running MitCad is older than its `min_mitcad`.
    pub fn of(library: &str, min_mitcad: &str) -> Option<Self> {
        Self::against(library, min_mitcad, mitcad_appinfo::version())
    }

    /// [`NeedsMitcad::of`] for the MitCad `running`.
    pub fn against(library: &str, min_mitcad: &str, running: &str) -> Option<Self> {
        let needed = numbers(min_mitcad)?;
        let have = numbers(running)?;
        (order(&have, &needed) == Ordering::Less).then(|| Self {
            library: library.to_owned(),
            mitcad: without_v(min_mitcad).to_owned(),
        })
    }

    /// Why nothing is inserted from the version, for a sentence.
    pub fn reason(&self) -> String {
        format!("{} needs MitCad {} or newer", self.library, self.mitcad)
    }

    /// The version's `needs_mitcad` in the answers.
    pub fn json(&self) -> Value {
        let text = format!("{} needs MitCad {} or newer.", self.library, self.mitcad);
        json!({"library": self.library, "mitcad": self.mitcad, "text": text})
    }

    /// `newer_needs_mitcad` in the answers: what a newer version than the
    /// one in use waits for.
    pub fn newer_json(&self) -> Value {
        let text = format!(
            "A newer version of {} needs MitCad {} or newer.",
            self.library, self.mitcad
        );
        json!({"library": self.library, "mitcad": self.mitcad, "text": text})
    }
}

/// `needs_mitcad` of an answer, null when nothing is needed.
pub fn needs_json(needs: Option<&NeedsMitcad>) -> Value {
    needs.map_or(Value::Null, NeedsMitcad::json)
}

/// `newer_needs_mitcad` of an answer, null when no newer version waits.
pub fn newer_json(newer: Option<&NeedsMitcad>) -> Value {
    newer.map_or(Value::Null, NeedsMitcad::newer_json)
}

/// Whether a `min_mitcad` is a version of MitCad (`0.97.0`).
pub fn is_mitcad_version(text: &str) -> bool {
    numbers(text).is_some()
}

/// What the log says of a library whose `min_mitcad` is no version; None
/// for a good, an empty and a missing one.
pub fn unread_note(library: &str, min_mitcad: &str) -> Option<String> {
    let text = min_mitcad.trim();
    if text.is_empty() || is_mitcad_version(text) {
        return None;
    }
    let shown: String = text.chars().take(40).collect();
    Some(format!(
        "{library}: min_mitcad \"{shown}\" is not a version of MitCad and is not used"
    ))
}

fn without_v(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix(['v', 'V']).unwrap_or(text)
}

/// The numbers of a version: one to four of at most nine digits, a label
/// after `-` left out (a trial version of 0.97.0 is taken as 0.97.0, as the
/// tutorials take it). None for a text that is no version.
fn numbers(text: &str) -> Option<Vec<u64>> {
    let text = without_v(text);
    let head = text.split_once('-').map_or(text, |(head, _)| head);
    let numbers: Vec<u64> = head
        .split('.')
        .map(|part| {
            ((1..=9).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit()))
                .then(|| part.parse().ok())
                .flatten()
        })
        .collect::<Option<_>>()?;
    (numbers.len() <= 4).then_some(numbers)
}

/// Part by part, a missing one as 0.
fn order(a: &[u64], b: &[u64]) -> Ordering {
    let at = |list: &[u64], i: usize| list.get(i).copied().unwrap_or(0);
    (0..a.len().max(b.len()))
        .map(|i| at(a, i).cmp(&at(b, i)))
        .find(|order| *order != Ordering::Equal)
        .unwrap_or(Ordering::Equal)
}

/// What is read of a version's manifest to know what it needs, also of one
/// that this MitCad cannot read as a whole.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VersionHead {
    pub id: String,
    pub name: String,
    pub min_mitcad: String,
}

impl VersionHead {
    /// Read from a manifest's text; a field of another form is as missing.
    fn read(data: &[u8]) -> Self {
        #[derive(Deserialize)]
        struct Head {
            #[serde(default)]
            id: Value,
            #[serde(default)]
            name: Value,
            #[serde(default, deserialize_with = "version_text")]
            min_mitcad: String,
        }
        let Ok(head) = read_json::<Head>(data, LIBRARY_MANIFEST) else {
            return Self::default();
        };
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        Self {
            id: text(&head.id),
            name: text(&head.name),
            min_mitcad: head.min_mitcad,
        }
    }

    /// The library's name for people, else its id.
    pub fn shown_name(&self) -> &str {
        if self.name.trim().is_empty() {
            &self.id
        } else {
            &self.name
        }
    }

    pub fn needs(&self) -> Option<NeedsMitcad> {
        NeedsMitcad::of(self.shown_name(), &self.min_mitcad)
    }
}

/// The heads read, by commit: a commit never changes, and a head is small.
fn heads() -> &'static Mutex<HashMap<ObjectId, Arc<VersionHead>>> {
    static HEADS: OnceLock<Mutex<HashMap<ObjectId, Arc<VersionHead>>>> = OnceLock::new();
    HEADS.get_or_init(Mutex::default)
}

/// The version that a library is used at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsedVersion {
    pub version: LibraryVersion,
    /// What it needs when this MitCad can use no version of the library.
    pub needs: Option<NeedsMitcad>,
    /// What the newest version needs when it waits for a newer MitCad and
    /// an older one is used.
    pub newer: Option<NeedsMitcad>,
}

impl LibraryRepo {
    /// The head of the manifest at `commit`; empty for a commit without one.
    pub fn version_head(&self, commit: ObjectId) -> Arc<VersionHead> {
        let lock = || heads().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(head) = lock().get(&commit) {
            return head.clone();
        }
        // The manifest itself, which the callers read next and which is kept
        // for them; only one that cannot be read is read for its head.
        let head = match self.manifest(commit) {
            Ok(manifest) => VersionHead {
                id: manifest.id.clone(),
                name: manifest.name.clone(),
                min_mitcad: manifest.min_mitcad.clone(),
            },
            Err(VcsError::File(_)) => match self.read(commit, LIBRARY_MANIFEST) {
                Ok(Some(data)) => VersionHead::read(&data),
                _ => return Arc::default(),
            },
            Err(_) => return Arc::default(),
        };
        let head = Arc::new(head);
        lock().insert(commit, head.clone());
        head
    }

    /// What the library's version at `commit` needs that this MitCad is not.
    pub fn needs(&self, commit: ObjectId) -> Option<NeedsMitcad> {
        self.version_head(commit).needs()
    }

    /// What the log says of the version at `commit` whose `min_mitcad` is no
    /// version ([`unread_note`]).
    pub fn unread_note(&self, commit: ObjectId) -> Option<String> {
        let head = self.version_head(commit);
        unread_note(head.shown_name(), &head.min_mitcad)
    }

    /// What each of `versions` ([`LibraryRepo::versions`], newest first)
    /// needs, down to the first that this MitCad can use: the older ones are
    /// not read for it.
    pub fn version_needs(&self, versions: &[LibraryVersion]) -> Vec<Option<NeedsMitcad>> {
        let mut out = vec![None; versions.len()];
        for (needs, version) in out.iter_mut().zip(versions) {
            *needs = ObjectId::from_hex(version.rev.as_bytes())
                .ok()
                .and_then(|commit| self.needs(commit));
            if needs.is_none() {
                break;
            }
        }
        out
    }

    /// The one of `versions` that the library is used at: the newest that
    /// this MitCad can use, else the newest of all with what it needs.
    pub fn used_of(&self, versions: &[LibraryVersion]) -> Option<UsedVersion> {
        let mut needs = self.version_needs(versions);
        let newest = needs.first_mut()?.take();
        match (newest, needs.iter().skip(1).position(Option::is_none)) {
            (Some(newest), Some(older)) => Some(UsedVersion {
                version: versions[older + 1].clone(),
                needs: None,
                newer: Some(newest),
            }),
            (newest, _) => Some(UsedVersion {
                version: versions[0].clone(),
                needs: newest,
                newer: None,
            }),
        }
    }

    /// [`LibraryRepo::used_of`] of all its versions.
    pub fn used(&self) -> Result<Option<UsedVersion>, VcsError> {
        Ok(self.used_of(&self.versions()?))
    }

    /// The commit that a design without a version of its own reads: the
    /// default branch's tip, or the newest version that this MitCad can use
    /// when the tip needs a newer one.
    pub(super) fn default_commit(&self) -> Result<ObjectId, VcsError> {
        let tip = self.resolve("")?;
        if self.needs(tip).is_none() {
            return Ok(tip);
        }
        match self.used()? {
            Some(used) if used.needs.is_none() => self.resolve(&used.version.rev),
            _ => Ok(tip),
        }
    }
}
