// SPDX-License-Identifier: MIT
//! Joints and motion links named after their type (mitcad#5485, GitHub
//! mitcad/Mitcad#1751; `reference/assemblies.md`, "Joints and motion links
//! named after their type"). Asked for by the command (`add_feature`'s,
//! `add_joint`'s and `add_motion_link`'s `name_by_kind`), a new Joint is
//! named `<Kind><n>` (Rigid, Revolute, Slider, Cylindrical, PinSlot,
//! Planar, Ball) and a new Motion Link `<Kind><n>` (Gears, RackPinion,
//! Screw, Ratio, Cam) instead of Joint<n> or MotionLink<n>, numbered per
//! word as default names are per type. With `edit_feature`'s `follow_kind`
//! an edit that changes the type renames the feature in the same undo
//! step while its name is automatic (`Joint<n>`, `MotionLink<n>` or the
//! old type's word and a number): the word is replaced and the number kept
//! when that name is free, else the new word takes its next free number.
//! A name the user gave stays. Without them every name is as before.

use std::sync::Arc;

use super::{DocState, Document};
use crate::features::{Coupling, FeatureDef, FeatureEntry, ValueInput};
use crate::ids::FeatureUid;
use crate::joints::JointKind;
use crate::kernel::Kernel;

/// The word a joint of this kind is named after.
pub fn joint_kind_word(kind: JointKind) -> &'static str {
    match kind {
        JointKind::Rigid => "Rigid",
        JointKind::Revolute => "Revolute",
        JointKind::Slider => "Slider",
        JointKind::Cylindrical => "Cylindrical",
        JointKind::PinSlot => "PinSlot",
        JointKind::Planar => "Planar",
        JointKind::Ball => "Ball",
    }
}

/// The word a motion link of this coupling is named after: Gears, not
/// Gear, which is the Gear feature's default name.
pub fn coupling_word<P>(coupling: &Coupling<P>) -> &'static str {
    match coupling {
        Coupling::Gear { .. } => "Gears",
        Coupling::RackPinion { .. } => "RackPinion",
        Coupling::Screw { .. } => "Screw",
        Coupling::Ratio { .. } => "Ratio",
        Coupling::Cam { .. } => "Cam",
    }
}

/// [`coupling_word`] by the coupling's type name, for a definition still
/// incomplete (mitcad#6699); None for no such type.
pub(crate) fn coupling_type_word(type_name: &str) -> Option<&'static str> {
    match type_name {
        "gear" => Some("Gears"),
        "rack_pinion" => Some("RackPinion"),
        "screw" => Some("Screw"),
        "ratio" => Some("Ratio"),
        "cam" => Some("Cam"),
        _ => None,
    }
}

/// The word a Joint or a Motion Link is named after by its type; None
/// for every other feature.
pub fn kind_word<P>(def: &FeatureDef<P>) -> Option<&'static str> {
    match def {
        FeatureDef::Joint(joint) => Some(joint_kind_word(joint.kind)),
        FeatureDef::MotionLink(link) => Some(coupling_word(&link.coupling)),
        _ => None,
    }
}

/// Whether `name` is `word` followed by a number (`Revolute3`): the digits.
pub(super) fn numbered<'a>(name: &'a str, word: &str) -> Option<&'a str> {
    name.strip_prefix(word)
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether `name` is a joint's name by its kind (`Revolute3`, `PinSlot1`):
/// BUILD's joints named so still take `<part> on <target>`.
pub(crate) fn is_joint_kind_name(name: &str) -> bool {
    JointKind::ALL
        .iter()
        .any(|kind| numbered(name, joint_kind_word(*kind)).is_some())
}

impl DocState {
    /// The next name of `word` (`Revolute2`), as default names are made
    /// per type: after the number of other features of that word, the
    /// first that no other feature has. `except` (the feature renamed) is
    /// left out of both.
    pub(crate) fn kind_default_name(&self, word: &str, except: Option<FeatureUid>) -> String {
        let others: Vec<&FeatureEntry> = self
            .features
            .iter()
            .map(|f| &**f)
            .filter(|f| Some(f.uid) != except)
            .collect();
        let count = others
            .iter()
            .filter(|f| kind_word(&f.def) == Some(word))
            .count();
        (count + 1..)
            .map(|n| format!("{word}{n}"))
            .find(|name| others.iter().all(|f| &f.name != name))
            .expect("an unused name exists")
    }

    /// Renames the Joint or Motion Link `uid` after its type when an edit
    /// changed it from `old_word`'s, while its name is automatic: its
    /// type's default name (`Joint4`) or `old_word` and a number. The
    /// number is kept when the new word's name with it is free; else the
    /// new word's next name. A name the user gave stays.
    pub(crate) fn follow_kind_name(&mut self, uid: FeatureUid, old_word: Option<&str>) {
        let Some(position) = self.position(uid) else {
            return;
        };
        let new_word = kind_word(&self.features[position].def);
        if let Some(name) = self.followed_kind_name(uid, old_word, new_word) {
            Arc::make_mut(&mut self.features[position]).name = name;
        }
    }

    /// The name [`DocState::follow_kind_name`] gives `uid` when its type's
    /// word goes from `old_word` to `new_word`; None: its name stays.
    pub(crate) fn followed_kind_name(
        &self,
        uid: FeatureUid,
        old_word: Option<&str>,
        new_word: Option<&str>,
    ) -> Option<String> {
        let entry = self.entry(uid)?;
        let (old, new) = (old_word?, new_word?);
        if old == new {
            return None;
        }
        let number =
            numbered(&entry.name, entry.def.base_name()).or_else(|| numbered(&entry.name, old))?;
        let kept = format!("{new}{number}");
        Some(
            if self.features.iter().all(|f| f.uid == uid || f.name != kept) {
                kept
            } else {
                self.kind_default_name(new, Some(uid))
            },
        )
    }
}

impl<K: Kernel> Document<K> {
    /// The name a new feature of `def` takes by its type (`Revolute1`,
    /// `RackPinion1`; module docs); None for a feature that is not a Joint
    /// or a Motion Link, which takes its default name.
    pub fn kind_name(&self, def: &FeatureDef<ValueInput>) -> Option<String> {
        kind_word(def).map(|word| self.state.kind_default_name(word, None))
    }
}

#[cfg(test)]
mod tests {
    use super::{is_joint_kind_name, numbered};

    #[test]
    fn a_kind_name_is_the_word_and_a_number() {
        assert_eq!(numbered("Revolute12", "Revolute"), Some("12"));
        assert_eq!(numbered("Revolute", "Revolute"), None);
        assert_eq!(numbered("Revolute1a", "Revolute"), None);
        assert_eq!(numbered("Hinge1", "Revolute"), None);
        assert!(is_joint_kind_name("Rigid1"));
        assert!(is_joint_kind_name("PinSlot3"));
        assert!(!is_joint_kind_name("RigidGroup1"));
        assert!(!is_joint_kind_name("Gears1"));
        assert!(!is_joint_kind_name("Hinge"));
    }
}
