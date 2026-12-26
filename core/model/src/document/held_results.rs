// SPDX-License-Identifier: MIT
//! The results of the features a sketch edit rolls back, held until the
//! timeline rolls forward again (mitcad#4952, GitHub mitcad/Mitcad#1676).
//!
//! Edit Sketch moves the timeline marker to just after the sketch, so the
//! features after it are rolled back while the sketch is edited; leaving
//! the sketch (Finish Sketch, Cancel Sketch) moves the marker back. That
//! roll-forward takes each later feature's result from the cache when
//! nothing it read changed, but the cache drops the results used longest
//! ago once they exceed its memory budget ([`crate::recompute::Cache::trim`]),
//! sparing only those a result of the document holds. With the marker
//! rolled back the document's results hold nothing after the sketch, so on
//! a design whose results exceed the budget the later features' results
//! could go during the edit and leaving an unchanged sketch evaluated them
//! again.
//!
//! `set_marker` with `hold_results` ([`Document::set_marker_holding`])
//! therefore keeps the results from before the move held: the cache cannot
//! drop them, and the shapes keep their display meshes. They are released
//! once a recompute has brought the marker back to where it was or past it
//! (the roll-forward, whether by `set_marker` or by undoing the marker's
//! move), and the cache is trimmed to its budget at once; Recompute All
//! releases them too (its fresh cache has none of them). Outside a sketch
//! edit nothing is held, so the budget works as before.

use std::sync::Arc;

use super::{Document, ModelError};
use crate::kernel::Kernel;
use crate::recompute::FeatureResult;

/// The results of a document before a marker move that rolled features
/// back, with the marker they were evaluated at.
#[doc(hidden)]
pub struct HeldResults<S> {
    /// The marker before the move: a recompute at it or past it releases
    /// the results.
    marker: usize,
    /// The features' results, sharing their outputs with the cache.
    results: Vec<FeatureResult<S>>,
}

impl<S> HeldResults<S> {
    /// The held results, for the memory they take.
    #[doc(hidden)]
    pub fn results(&self) -> &[FeatureResult<S>] {
        &self.results
    }
}

impl<K: Kernel> Document<K> {
    /// Moves the timeline marker as [`Document::set_marker`] does, keeping
    /// the results from before the move held while the marker is before
    /// where it was (a sketch edit, see the module comment). A move forward,
    /// or to where the marker is, holds nothing; a hold made before is
    /// replaced. A failed or cancelled move keeps the hold made before.
    pub fn set_marker_holding(&mut self, position: usize) -> Result<(), ModelError> {
        let marker = self.state.marker;
        if position >= marker || position > self.state.features.len() {
            return self.set_marker(position);
        }
        let results = self
            .result
            .results
            .iter()
            .filter(|r| r.output.is_some())
            .map(|r| FeatureResult {
                uid: r.uid,
                status: r.status.clone(),
                output: r.output.as_ref().map(Arc::clone),
                applied_warnings: None,
            })
            .collect();
        // Held before the move: its recompute's trim must not drop them.
        let before = self.held_results.replace(HeldResults { marker, results });
        if let Err(error) = self.set_marker(position) {
            self.held_results = before;
            return Err(error);
        }
        Ok(())
    }

    /// Whether results from before a sketch edit's marker move are held
    /// (mitcad#4952).
    pub fn holds_results(&self) -> bool {
        self.held_results.is_some()
    }

    /// The marker before the move whose results are held, while they are.
    pub fn held_results_marker(&self) -> Option<usize> {
        self.held_results.as_ref().map(|held| held.marker)
    }

    /// Releases the held results once the document's results reach the
    /// marker they were held at, or the timeline's end (a feature removed
    /// during the edit, such as a block's own sketch, leaves it before that
    /// marker), and trims the cache to its budget then.
    /// Called after every recompute's results are taken.
    pub(super) fn settle_held_results(&mut self) {
        if self.held_results.as_ref().is_some_and(|held| {
            self.state.marker >= held.marker || self.state.marker == self.state.features.len()
        }) {
            self.release_held_results();
        }
    }

    /// Releases the held results, if any, and trims the cache to its
    /// budget.
    pub(super) fn release_held_results(&mut self) {
        if self.held_results.take().is_some() {
            self.cache.trim();
        }
    }
}
