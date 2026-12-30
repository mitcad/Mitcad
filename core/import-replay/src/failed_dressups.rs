// SPDX-License-Identifier: MIT
//! A rounding or bevel that failed in the file, not evaluated (mitcad#5288).
//!
//! A fillet or chamfer whose operation the file's history shows left every
//! body as it was (or that names an earlier item's operation, so that the
//! history holds none of its own) failed in the file: the replay skips it
//! as failed in the file (`FAILED_IN_FILE`), with a placeholder, once none
//! of its definitions gives its state. No definition of a rounding or
//! bevel can: where it builds, it adds or takes away material along its
//! edges, so its body is no longer the one before it; where it fails, it
//! gives nothing. Its definitions were still evaluated, each to its error
//! or its result off the state, and then tried again on the file's state
//! exactly (as any fillet the kernel failed on): in a reported assembly a
//! nut's rounding along the edges of its thread's crest, which the file
//! itself could not make (the ball wider than the crest's face), took 67 s
//! of the design's 304 s that way (five definitions, one of 41 s, and the
//! retry), for the same skipped item.
//!
//! Such an item's definitions are translated as before (its edges found,
//! so that it counts as one whose definitions were there), and not
//! evaluated: the try ends with [`NOT_EVALUATED`], which no retry follows,
//! and the item is skipped as failed in the file as before, its state the
//! one before it. Left as before: an item whose operations before its own
//! may be its own (`StoredGeometry::item_start`: a try from there can give
//! its state), an import without fallbacks (its note is its definitions'
//! error), the learning dump (which keeps every definition evaluated), and
//! an item whose deviating result the user chose to keep (a definition
//! that builds is kept parametric there).

use mitcad_dump::{Detail, TimelineItem};

use crate::Importer;

/// Why the definitions of a rounding or bevel that failed in the file are
/// not evaluated (see the module): the error its try ends with.
pub const NOT_EVALUATED: &str = "its definitions are not evaluated: a rounding or bevel always \
                                 changes the body it is made on, and in the file its operation \
                                 left every body as it was";

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// Whether the item at timeline index `index` is a fillet or chamfer
    /// that failed in the file and whose definitions are not evaluated
    /// (see the module).
    pub(crate) fn dressup_failed_in_file(&mut self, index: i64, item: &TimelineItem) -> bool {
        matches!(&item.detail, Some(Detail::Fillet(_) | Detail::Chamfer(_)))
            && self.options.falls_back()
            && self.learn.is_none()
            && !self.options.accept_deviations.accepts(index)
            && self.oracle.item_start(index).is_none()
            && (self.oracle.item_unchanged(index) || self.oracle.item_shares_operation(index))
    }
}
