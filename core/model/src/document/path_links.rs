// SPDX-License-Identifier: MIT
//! Paths of a Pipe, a Sweep (and a Surface Sweep) or a Loft along curves
//! of another component (mitcad#5438), through their `datum_links`, when
//! the component is saved as a design of its own or its design is edited
//! in place. A linked component keeps none of those curves, so a path
//! along curves outside the saved component becomes fixed curves where its
//! link shows them now (`{"fixed_curves": ...}` as an imported path's,
//! mitcad#548), its link gone: a curve feature's curve (mitcad#5438), and
//! a sketch's or a 3D sketch's curves (mitcad#5456), the same pieces in the
//! same order and direction as the path takes them
//! ([`CurvePath::resolve_from`]). A path whose curves have no result, or
//! hold a piece no fixed path holds (a helix), stays as it is and is listed
//! as left out with its reason, as sketch profiles that cannot be copied
//! are (`profile_links.rs`).
//!
//! The other operations carry the links as they carry a construction
//! feature's `datum_links`: copies (`copy.rs`), occurrences moved to
//! another parent (`reparent.rs`), Move Features into a Component
//! (`move_features.rs`, `move_destination.rs`), Replace with a Link and
//! Discard History (`save_component.rs#relink`) and Replace Component
//! (`replace_component/picks.rs`).

use super::save_component::{CutKind, CutReference, note_left_out};
use super::{Document, ModelError};
use crate::features::geom_ref::{FixedCurve, PathRef};
use crate::features::path::{CurvePath, SketchResult};
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::sweeps::PathCurve;
use crate::transform::Transform;

/// Why a path outside could not be frozen, for the person saving.
const NO_RESULT: &str = "its curves have no result to freeze";
const NOT_FIXED: &str = "a fixed path cannot hold one of its curves";

impl<K: Kernel> Document<K> {
    /// Freezes the paths `def` (the definition of `entry`, a feature of a
    /// saved component) runs along curves outside it (see the module
    /// documentation), each noted in `references`.
    pub(super) fn freeze_paths(
        &self,
        entry: &FeatureEntry,
        def: &mut FeatureDef,
        outside: &dyn Fn(&OccurrenceLink) -> bool,
        references: &mut Vec<CutReference>,
    ) -> Result<(), ModelError> {
        let Some(links) = def.path_links() else {
            return Ok(());
        };
        let cut: Vec<(FeatureUid, OccurrenceLink)> = links
            .iter()
            .filter(|(_, link)| outside(link))
            .map(|(feature, link)| (*feature, link.clone()))
            .collect();
        for (feature, link) in cut {
            let transform = self.frozen_transform(entry.component, &link)?;
            // Each path along the feature's curves on its own: a path and a
            // rail may run along other curves of one sketch.
            let mut left: Option<&'static str> = None;
            for path in def.linked_paths_mut() {
                if path.linkable_feature() != Some(feature) {
                    continue;
                }
                match self.frozen_path(feature, path, &transform) {
                    Ok(fixed) => *path = CurvePath::Path(PathRef::Fixed(fixed)),
                    Err(why) => left = Some(why),
                }
            }
            // The link stays while a path still runs along the curves.
            if left.is_none()
                && let Some(links) = def.path_links_mut()
            {
                links.remove(&feature);
            }
            note_left_out(
                references,
                entry,
                CutKind::Path,
                self.state.assembly.path_name(&link.source.0),
                left,
            );
        }
        Ok(())
    }

    /// The pieces of `path`, which runs along the curves of `feature` (a
    /// curve feature, a sketch or a 3D sketch), as fixed curves moved by
    /// `transform` (from the feature's component into the saved one's
    /// coordinates); why not, in words, when the curves have no result or
    /// hold a piece no fixed path holds.
    fn frozen_path(
        &self,
        feature: FeatureUid,
        path: &CurvePath,
        transform: &Transform,
    ) -> Result<Vec<FixedCurve>, &'static str> {
        let pieces: Vec<PathCurve> = match path {
            CurvePath::Path(PathRef::FeatureCurve(_)) => {
                self.feature_curve(feature).ok_or(NO_RESULT)?.to_vec()
            }
            path => {
                let entry = self.state.entry(feature).ok_or(NO_RESULT)?;
                let sketch = SketchResult {
                    def: &entry.def,
                    name: &entry.name,
                    planar: self.sketch_output(feature),
                    spatial: self.spatial_sketch(feature),
                };
                path.resolve_from(&sketch).map_err(|_| NO_RESULT)?
            }
        };
        if pieces.is_empty() {
            return Err(NO_RESULT);
        }
        pieces
            .iter()
            .map(|piece| {
                FixedCurve::of(&crate::sketch::project::transform_curve(
                    transform,
                    &piece.curve,
                ))
            })
            .collect::<Option<Vec<_>>>()
            .ok_or(NOT_FIXED)
    }
}
