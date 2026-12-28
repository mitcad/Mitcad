// SPDX-License-Identifier: MIT
//! The name a feature takes when none is given (mitcad#6699, GitHub
//! mitcad/Mitcad#1925; `reference/core.md`, "The name a feature takes by
//! default"): what the application shows in a command panel's name field
//! before OK, and what an emptied field gives. The same names as
//! `add_feature` gives by itself: `Extrude3`, or by type where asked
//! (`kind_names.rs`), or by the library rules a Sheet Rules is a copy of
//! (`sheet_rules_library.rs`).

use super::kind_names::{joint_kind_word, kind_word, numbered};
use super::sheet_rules_library::{copied_name, copy_name, is_copy_name};
use super::{Document, name_base};
use crate::features::{FeatureDef, ValueInput};
use crate::ids::FeatureUid;
use crate::joints::JointKind;
use crate::kernel::Kernel;

/// The word before the number of a default name, and the word of the type
/// of a Joint or a Motion Link (`Revolute`), which a name by type takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameWords {
    pub base: &'static str,
    pub kind: Option<&'static str>,
    /// The name of the library rules a Sheet Rules definition is a copy of
    /// (mitcad#7174), which the feature takes instead of a word.
    pub library: Option<String>,
}

impl NameWords {
    /// The words of a definition; `None` for a type the model does not
    /// know. A definition still incomplete (a panel waiting for its picks)
    /// is read by its `type`, a joint's `kind` and a link's
    /// `coupling.type`.
    pub fn of(def: &serde_json::Value) -> Option<Self> {
        if let Ok(def) = serde_json::from_value::<FeatureDef<ValueInput>>(def.clone()) {
            return Some(Self {
                base: name_base(&def),
                kind: kind_word(&def),
                library: copied_name(&def).map(str::to_owned),
            });
        }
        let type_name = def.get("type")?.as_str()?;
        let kind = match type_name {
            "joint" => def
                .get("kind")
                .and_then(|kind| serde_json::from_value::<JointKind>(kind.clone()).ok())
                .map(joint_kind_word),
            "motion_link" => def
                .get("coupling")
                .and_then(|coupling| coupling.get("type"))
                .and_then(serde_json::Value::as_str)
                .and_then(super::kind_names::coupling_type_word),
            _ => None,
        };
        Some(Self {
            base: FeatureDef::base_name_of(type_name)?,
            kind,
            library: None,
        })
    }
}

impl<K: Kernel> Document<K> {
    /// The default name of a feature of `words`: a new one's as
    /// `add_feature` gives it, or the one `uid` takes when its name is
    /// taken away. A name of `uid` that is a default one already (its word
    /// and a number) stays. `by_kind`: a Joint or a Motion Link by its type.
    /// A copy of a library's sheet rules is named after them, one the design
    /// has also when `words` do not say so.
    pub fn default_feature_name(
        &self,
        words: &NameWords,
        uid: Option<FeatureUid>,
        by_kind: bool,
    ) -> String {
        let kind = words.kind.filter(|_| by_kind);
        let own = uid.and_then(|uid| self.state.entry(uid));
        let library = words
            .library
            .as_deref()
            .or_else(|| own.and_then(|entry| copied_name(&entry.def)));
        if let Some(entry) = own
            && (numbered(&entry.name, kind.unwrap_or(words.base)).is_some()
                || library.is_some_and(|name| is_copy_name(&entry.name, name)))
        {
            return entry.name.clone();
        }
        if let Some(name) = library {
            return copy_name(&self.state, name, uid);
        }
        match kind {
            Some(word) => self.state.kind_default_name(word, uid),
            None => self.state.default_name_except(words.base, uid),
        }
    }

    /// The name `uid` has after an edit to `words` with `edit_feature`'s
    /// `follow_kind`: its own, or after its new type while it is automatic.
    /// `None` when there is no such feature.
    pub fn name_after_edit(
        &self,
        uid: FeatureUid,
        words: &NameWords,
        follow_kind: bool,
    ) -> Option<String> {
        let entry = self.state.entry(uid)?;
        let followed = follow_kind
            .then(|| {
                self.state
                    .followed_kind_name(uid, kind_word(&entry.def), words.kind)
            })
            .flatten();
        Some(followed.unwrap_or_else(|| entry.name.clone()))
    }
}
