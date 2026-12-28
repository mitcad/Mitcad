// SPDX-License-Identifier: MIT
//! The closed flat profiles of the 3D sketches out of their sketch planes
//! (mitcad#7383, [`crate::features::curve_loop::spatial_loops`]) as the
//! application asks for them: worked out once for each evaluation of a
//! sketch and only when asked, since only a profile input that is waiting
//! for a click needs them.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::Document;
use crate::features::curve_loop::spatial_loops::{SpatialLoop, loops_taken, spatial_loops};
use crate::features::{FeatureDef, ProfileCurves};
use crate::ids::{EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::recompute::Version;
use crate::topo::RegionKey;

/// How many sketch evaluations' profiles a document keeps.
const KEPT_EVALUATIONS: usize = 16;

/// The profiles kept, per sketch evaluation, the newest first.
#[derive(Debug, Default)]
pub(crate) struct KeptSpatialLoops(Vec<(FeatureUid, Version, Arc<Vec<SpatialLoop>>)>);

impl<K: Kernel> Document<K> {
    /// The closed flat profiles of a 3D sketch out of its sketch plane;
    /// none for any other feature, and for a sketch that did not solve or
    /// is not evaluated. Its regions in the sketch plane are
    /// [`Document::profiles`]'s.
    pub fn spatial_loops(&self, sketch: FeatureUid) -> Arc<Vec<SpatialLoop>> {
        let Some(output) = self.spatial_sketch(sketch) else {
            return Arc::default();
        };
        let version = self
            .feature_result(sketch)
            .and_then(|r| r.output.as_ref())
            .map(|o| o.version);
        if let Some(version) = version
            && let Ok(kept) = self.spatial_loops_kept.lock()
            && let Some((_, _, loops)) = kept
                .0
                .iter()
                .find(|(uid, of, _)| *uid == sketch && *of == version)
        {
            return loops.clone();
        }
        // Found without the lock: another thread's reads go on meanwhile.
        let in_plane: BTreeSet<EntityUid> = self
            .sketch_output(sketch)
            .map(|planar| planar.solved.curves.keys().copied().collect())
            .unwrap_or_default();
        let loops = Arc::new(spatial_loops(sketch, output, &in_plane));
        if let Some(version) = version
            && let Ok(mut kept) = self.spatial_loops_kept.lock()
        {
            kept.0.insert(0, (sketch, version, loops.clone()));
            kept.0.truncate(KEPT_EVALUATIONS);
        }
        loops
    }

    /// The profile named `region` of a 3D sketch out of its sketch plane;
    /// None for a region of its sketch plane, one that is gone and any
    /// other sketch's.
    pub fn spatial_loop(&self, sketch: FeatureUid, region: &RegionKey) -> Option<SpatialLoop> {
        if !matches!(self.feature(sketch)?.def, FeatureDef::SpatialSketch(_)) {
            return None;
        }
        self.spatial_loops(sketch)
            .iter()
            .find(|l| l.key == *region)
            .cloned()
    }

    /// The profiles out of the sketch plane that a feature's profile of
    /// curves takes now ([`loops_taken`]); none when it takes anything
    /// else.
    pub fn spatial_loops_taken(&self, entries: &[ProfileCurves]) -> Vec<SpatialLoop> {
        let [entry] = entries else {
            return Vec::new();
        };
        match self.spatial_sketch(entry.sketch) {
            Some(output) => loops_taken(output, &self.spatial_loops(entry.sketch), entries),
            None => Vec::new(),
        }
    }
}
