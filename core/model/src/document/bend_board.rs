// SPDX-License-Identifier: MIT
//! Bend Board features in the document (`features/bend_board.rs`): what
//! their last evaluation found ([`Document::bend_board_output`], the
//! previewed one's [`Document::preview_bend_board`]).

use std::sync::Arc;

use super::Document;
use crate::features::BendBoardOutput;
use crate::features::bend_board::pairs::BoardPair;
use crate::ids::FeatureUid;
use crate::kernel::Kernel;

impl<K: Kernel> Document<K> {
    /// What the last evaluation of the Bend Board feature `uid` found: its
    /// hinges, segment transforms and reports. None when it was not
    /// evaluated (suppressed, after the marker) or failed.
    pub fn bend_board_output(&self, uid: FeatureUid) -> Option<Arc<BendBoardOutput>> {
        self.feature_result(uid)?
            .output
            .as_deref()?
            .extras
            .bend_board
            .clone()
    }

    /// The board on both sides of each bend in effect after the Bend Board,
    /// Flatten Board or Bend Again `uid`, in bending order (a Bend Board's
    /// own last).
    /// Empty when it was not evaluated or failed. Shapes for tests of the
    /// model: nothing of the application shows them.
    #[doc(hidden)]
    pub fn bend_board_pairs(&self, uid: FeatureUid) -> Vec<BoardPair<K::Shape>> {
        self.feature_result(uid)
            .and_then(|result| result.output.as_deref()?.board_pairs.as_deref())
            .map_or_else(Vec::new, |pairs| pairs.pairs.clone())
    }

    /// [`Self::bend_board_output`] of the previewed feature (a previewed
    /// `add_feature` or `edit_feature` of a Bend Board feature): its
    /// panel's result lines.
    pub fn preview_bend_board(&self) -> Option<Arc<BendBoardOutput>> {
        let preview = self.preview.as_ref()?;
        preview
            .result
            .result(preview.uid)?
            .output
            .as_deref()?
            .extras
            .bend_board
            .clone()
    }
}
