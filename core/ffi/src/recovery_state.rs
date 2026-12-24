// SPDX-License-Identifier: MIT
//! The state a recovery copy is written from (mitcad#5863): the
//! application's side of `mitcad_model::file::RecoveryState`.
//!
//! The window takes one after each finished change, on the thread that owns
//! the idle document, and `app/files/RecoveryFiles.cpp` keeps the newest.
//! It holds nothing of the document's that changes, so the thread that
//! writes the copies when the window does not answer reads it without the
//! document.

use crate::Document;

/// SAFETY (threads): unlike [`Document`], it may be read by any thread at
/// any time; `mitcad_model` checks at compile time that it is `Send` and
/// `Sync`.
pub struct RecoveryState(mitcad_model::file::RecoveryState);

impl Document {
    /// The document's state now; `marker` below zero leaves the timeline
    /// marker where it is.
    pub(crate) fn recovery_state(&self, marker: i64) -> Box<RecoveryState> {
        let marker = usize::try_from(marker).ok();
        Box::new(RecoveryState(self.0.recovery_state(marker)))
    }
}

impl RecoveryState {
    pub(crate) fn design_json(&self) -> String {
        self.0.to_json()
    }
}
