// SPDX-License-Identifier: MIT
//! Projection Link of projected geometry (mitcad#3836, GitHub
//! mitcad/Mitcad#1337; the sketch's side in the sketch crate's
//! `projection_link.rs`): Project with Projection Link off that remembers
//! its source, and the link turned off and on again, each one undo step.
//!
//! Turned on, the projection must find its source: one whose source is
//! gone, or whose curves no longer match it, is refused in words and the
//! design stays as it was (the geometry where it is, unlinked), so that a
//! link that would only keep the geometry where it is is never made.

use super::{Document, EditReport, ModelError, invalid};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::sketch::Ref;
use crate::sketch::projection_link::LinkChange;

impl<K: Kernel> Document<K> {
    /// Runs `command` (a `sketch.project` with Projection Link off) so that
    /// the projections it makes remember their sources in the sketch's
    /// `unlinked_projections` (mitcad#3836); afterwards projections without
    /// a link remember nothing again, as before.
    pub fn keeping_unlinked_sources<T>(&mut self, command: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.keep_unlinked_sources, true);
        let out = command(self);
        self.keep_unlinked_sources = before;
        out
    }

    /// Runs `command` (a linked `sketch.project`) so that geometry which a
    /// feature after the sketch moves relative to the sketch's component is
    /// projected where a sketch edit shows it, without the link, and the
    /// report's notes say so (mitcad#6140); outside it such a projection is
    /// refused.
    pub fn unlinking_moved<T>(&mut self, command: impl FnOnce(&mut Self) -> T) -> T {
        let before = std::mem::replace(&mut self.unlink_moved, true);
        let out = command(self);
        self.unlink_moved = before;
        out
    }

    /// Projection Link (mitcad#3836): the projections of the sketch that
    /// list any of `entities` follow their sources again (`linked`) or keep
    /// their entities where they are, remembering the sources; one undo
    /// step. Turned on, a projection whose source is gone or no longer
    /// matches its curves is refused, and nothing changes.
    pub fn set_projection_link(
        &mut self,
        sketch: FeatureUid,
        entities: &[Ref],
        linked: bool,
    ) -> Result<(LinkChange, EditReport), ModelError> {
        let label = if linked {
            "Projection Link On in {sketch}"
        } else {
            "Projection Link Off in {sketch}"
        };
        self.all_or_nothing(|doc| {
            let (change, report) = doc.edit_sketch(sketch, label, |edit| {
                edit.set_projection_link(entities, linked)
            })?;
            if linked {
                doc.check_relinked(sketch, &change)?;
            }
            Ok((change, report))
        })
    }

    /// Whether the projections Projection Link turned on found their
    /// sources at the evaluation after it (the sketch's follow reports):
    /// a refusal in words when one did not.
    fn check_relinked(&self, sketch: FeatureUid, change: &LinkChange) -> Result<(), ModelError> {
        let Some(output) = self.sketch_output(sketch) else {
            return Ok(());
        };
        for report in output.follow.iter() {
            if !change.relinked.contains(&report.projection) {
                continue;
            }
            if report.lost {
                return Err(invalid(
                    "Projection Link cannot turn on: the source of the selected geometry is gone; \
                     the geometry stays where it is, unlinked",
                ));
            }
            if report.kept {
                return Err(invalid(
                    "Projection Link cannot turn on: the source of the selected geometry no longer \
                     matches its curves; the geometry stays where it is, unlinked (Project its \
                     source again to link it)",
                ));
            }
        }
        Ok(())
    }
}
