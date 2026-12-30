// SPDX-License-Identifier: MIT
//! The numbers that saved files have had: the user parameters'
//! (mitcad#6876), the features' and the occurrences' (mitcad#6877) and the
//! components' (mitcad#6879).
//!
//! A design that links this one as a skeleton follows its user parameters
//! by their numbers (`linked_parameters.rs`), and its sketches and
//! construction geometry by the features' and those of the occurrences they
//! are in (`link_references.rs`); one that links it with its components
//! follows those by their numbers and their occurrences' (`link_tree.rs`).
//! So a number a file has had is never another one's. The design hands out
//! none twice, but an undo brings back the state from before the parameter,
//! the feature, the occurrence or the component was added, and the next
//! number with it. So the document notes, outside the state that undo
//! changes, the numbers after the last ones in the files it wrote or was
//! opened from, or was saved over (mitcad#6878, mitcad#6880), and keeps the
//! numbers below them from new ones:
//!
//! - in the state that an undo, or a cancelled command, brings back, so
//!   that the design saved then and opened again does not give them either
//!   (the file's `next_parameter`, `next_feature`, `next_occurrence` and
//!   `next_component`). A state that is the saved file's stays as it is:
//!   unchanged, and the same file.
//! - in every edit, before it adds anything.
//!
//! A design that was never in a file is an earlier version of nothing: saved
//! over another design's file, it is numbered as anywhere else.
//!
//! One added and undone between two saves leaves no trace: no file has had
//! its number. The assembly shown around a design edited in place is never
//! in its file, so its numbers are not noted.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use super::{DocState, Document};
use crate::expr::ParamKind;
use crate::file::parameter_numbers::NextNumbers;
use crate::ids::{ComponentUid, FeatureUid};
use crate::kernel::Kernel;

/// The numbers after the last ones that saved files have had; 0 for a kind
/// no file has had one of. Noted through a shared reference, as a save has.
#[derive(Debug, Default)]
pub(super) struct SavedNumbers {
    parameters: AtomicU32,
    features: AtomicU64,
    occurrences: AtomicU32,
    components: AtomicU32,
    /// The design was opened from a file's text or written to a file.
    in_file: AtomicBool,
}

impl Clone for SavedNumbers {
    fn clone(&self) -> Self {
        Self {
            parameters: self.parameters.load(Ordering::Relaxed).into(),
            features: self.features.load(Ordering::Relaxed).into(),
            occurrences: self.occurrences.load(Ordering::Relaxed).into(),
            components: self.components.load(Ordering::Relaxed).into(),
            in_file: self.in_file.load(Ordering::Relaxed).into(),
        }
    }
}

impl SavedNumbers {
    /// New parameters, features, occurrences and components of `state` take
    /// none of the numbers saved files have had.
    pub(super) fn keep_from(&self, state: &mut DocState) {
        state.reserve_numbers(NextNumbers {
            parameters: self.parameters.load(Ordering::Relaxed),
            features: self.features.load(Ordering::Relaxed),
            occurrences: self.occurrences.load(Ordering::Relaxed),
            components: self.components.load(Ordering::Relaxed),
        });
    }

    /// A file has had the numbers below `next`.
    fn note(&self, next: NextNumbers) {
        self.parameters
            .fetch_max(next.parameters, Ordering::Relaxed);
        self.note_features(next.features);
        self.occurrences
            .fetch_max(next.occurrences, Ordering::Relaxed);
        self.components
            .fetch_max(next.components, Ordering::Relaxed);
    }

    /// Takes the features' number out while a feature is added under a uid
    /// of the caller's (`feature_uids.rs`), which puts it back with
    /// [`Self::note_features`].
    pub(super) fn take_features(&mut self) -> u64 {
        std::mem::take(self.features.get_mut())
    }

    pub(super) fn note_features(&self, after: u64) {
        self.features.fetch_max(after, Ordering::Relaxed);
    }
}

impl DocState {
    /// The numbers that the next parameter, feature, occurrence and
    /// component take.
    pub(crate) fn next_numbers(&self) -> NextNumbers {
        NextNumbers {
            parameters: self.parameters.table().next_id(),
            features: self.next_uid,
            occurrences: self.assembly.next_occurrence,
            components: self.assembly.next_component,
        }
    }

    /// The next ones take no number below `next`.
    pub(crate) fn reserve_numbers(&mut self, next: NextNumbers) {
        self.parameters.reserve_ids(next.parameters);
        self.next_uid = self.next_uid.max(next.features);
        let assembly = &mut self.assembly;
        assembly.next_occurrence = assembly.next_occurrence.max(next.occurrences);
        assembly.next_component = assembly.next_component.max(next.components);
    }

    /// The number after the last user parameter's, a linked design's among
    /// them; 0 without any. A feature's own parameter (`d1`) is known by
    /// its number to nothing outside the design.
    fn after_user_parameters(&self) -> u32 {
        self.parameters
            .iter()
            .filter(|p| matches!(p.kind(), ParamKind::User | ParamKind::Linked))
            .map(|p| p.id().raw().saturating_add(1))
            .max()
            .unwrap_or(0)
    }

    /// The number after the last feature's, those of the component `around`
    /// left out; 0 without any.
    fn after_features(&self, around: Option<ComponentUid>) -> u64 {
        self.features
            .iter()
            .filter(|f| Some(f.component) != around)
            .map(|f| f.uid.0.saturating_add(1))
            .max()
            .unwrap_or(0)
    }

    /// The number after the last occurrence's, those of the component
    /// `around` left out; 0 without any.
    fn after_occurrences(&self, around: Option<ComponentUid>) -> u32 {
        self.assembly
            .occurrences
            .iter()
            .filter(|o| Some(o.component) != around)
            .map(|o| o.uid.0.saturating_add(1))
            .max()
            .unwrap_or(0)
    }

    /// The number after the last component's, `around` left out; 0 without
    /// any but the root.
    fn after_components(&self, around: Option<ComponentUid>) -> u32 {
        self.assembly
            .components
            .iter()
            .filter(|c| Some(c.uid) != around)
            .map(|c| c.uid.0.saturating_add(1))
            .max()
            .unwrap_or(0)
    }
}

impl<K: Kernel> Document<K> {
    /// A file has the user parameters, features, occurrences and components
    /// of `state`: it was written, or the design was opened from it.
    pub(crate) fn note_saved_numbers(&self, state: &DocState) {
        // The assembly around a design edited in place (mitcad#2321) is in
        // no file of it.
        let around = self.in_place.as_ref().map(|mode| mode.component);
        self.note_numbers(NextNumbers {
            parameters: state.after_user_parameters(),
            features: state.after_features(around),
            occurrences: state.after_occurrences(around),
            components: state.after_components(around),
        });
    }

    /// The design was opened from a file's text, or written to a file.
    pub(crate) fn note_in_file(&self) {
        self.saved_numbers.in_file.store(true, Ordering::Relaxed);
    }

    /// Whether the design was ever in a file. One that was not is no
    /// version of the design whose file it is saved over.
    pub(crate) fn was_in_file(&self) -> bool {
        self.saved_numbers.in_file.load(Ordering::Relaxed)
    }

    /// A file this design is saved over has had the numbers below `next`
    /// (mitcad#6878, mitcad#6880, `file/parameter_numbers.rs`).
    pub(crate) fn note_numbers(&self, next: NextNumbers) {
        self.saved_numbers.note(next);
    }

    /// After the state went back to an earlier one, with its revision, or
    /// changed without an undo step: what is added to it takes no number a
    /// file has had. The saved file's own state stays as it is; an edit of
    /// it keeps them ([`Self::state_to_edit`]).
    pub(super) fn keep_saved_numbers(&mut self) {
        if self.is_modified() {
            self.saved_numbers.keep_from(&mut self.state);
        }
    }

    /// A copy of the state for an edit, or its preview, to change: what it
    /// adds takes no number a file has had.
    #[doc(hidden)]
    pub fn state_to_edit(&self) -> DocState {
        let mut state = self.state.clone();
        self.saved_numbers.keep_from(&mut state);
        // A design saved before mitcad#7673: its bodies' directions as they
        // are now, to follow the bodies through the edit.
        self.settle_body_directions(&mut state);
        state
    }

    /// The uid the next feature added gets.
    #[doc(hidden)]
    pub fn next_feature_uid(&self) -> FeatureUid {
        let saved = self.saved_numbers.features.load(Ordering::Relaxed);
        FeatureUid(self.state.next_uid.max(saved))
    }
}
