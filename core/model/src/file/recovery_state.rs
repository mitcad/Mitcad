// SPDX-License-Identifier: MIT
//! The state a recovery copy is written from (mitcad#5863): the definition
//! state of a document at a finished change, held apart from the document.
//!
//! The application takes one after each change and keeps the newest. When
//! its window stops answering (a graphics driver that does not return),
//! another thread writes the recovery copy from it: the document itself may
//! be in the middle of a change then, or in use on the model's worker, and
//! is not read.

use std::collections::BTreeSet;

use super::{DesignPreview, DesignStatistics, v2};
use crate::document::{DocState, Document};
use crate::kernel::Kernel;

/// What [`Document::to_json`] writes, taken now and written later, on any
/// thread. Taking it costs what an undo step does: the features and the
/// B-rep data are shared (`Arc`), and nothing is serialized.
pub struct RecoveryState {
    state: DocState,
    statistics: DesignStatistics,
    preview: Option<DesignPreview>,
    conversation: Option<serde_json::Value>,
    looks_shown: Option<BTreeSet<String>>,
}

/// It is written on another thread than the one that took it, while the
/// document it came from goes on being used.
const _: () = {
    const fn crosses_threads<T: Send + Sync>() {}
    crosses_threads::<RecoveryState>();
};

impl RecoveryState {
    /// The design file, as [`Document::to_json`] of the document gave it
    /// when this was taken.
    pub fn to_json(&self) -> String {
        v2::save_with_shown(
            &self.state,
            &self.statistics,
            self.preview.as_ref(),
            self.conversation.as_ref(),
            self.looks_shown.as_ref(),
        )
    }
}

impl<K: Kernel> Document<K> {
    /// The document's state now, for a recovery copy written later. With
    /// `marker`, the timeline marker is there (clamped to the timeline), as
    /// in [`Document::to_json_with_marker`]. The document does not change.
    pub fn recovery_state(&self, marker: Option<usize>) -> RecoveryState {
        let mut state = self.saved_state().into_owned();
        if let Some(marker) = marker {
            let marker = marker.min(state.features.len());
            if marker != state.marker {
                state.put_marker(marker, None, self.marker_side.as_ref());
            }
        }
        RecoveryState {
            looks_shown: self.looks_shown(&state),
            statistics: self.design_statistics(),
            preview: self.kept_design_preview(),
            conversation: self.kept_conversation(),
            state,
        }
    }
}
