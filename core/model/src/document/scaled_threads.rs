// SPDX-License-Identifier: MIT
//! What the scales of a body made of the threads it had before them
//! (mitcad#7249, `crate::body_history`), as the document at the marker has
//! them: asked by the `threads` query, by CAM, by the callouts and by the
//! bolts of a simulation.

use super::Document;
use crate::body_history::{BodyHistory, BodySteps, BodyStretch, WallsBefore};
use crate::datum::Vec3;
use crate::features::FeatureDef;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::topo::FaceName;

impl<K: Kernel> Document<K> {
    /// The features that moved, scaled, joined, split and copied bodies.
    pub(super) fn body_steps(&self) -> BodySteps {
        BodySteps::of(&self.state.features, &self.result.results)
    }

    /// The timeline with its results and `steps`, its [`Self::body_steps`].
    pub(super) fn body_history<'a>(&'a self, steps: &'a BodySteps) -> BodyHistory<'a, K> {
        BodyHistory {
            kernel: &self.kernel,
            features: &self.state.features,
            results: &self.result.results,
            steps,
        }
    }

    /// How much wider and longer the scales of its bodies made a wall since
    /// the feature `by` threaded it (a Hole its own): of the copy that
    /// `copies` name, outermost first, of the face `original` on `body`, of
    /// the face itself without any. What the copiers scaled their copies by
    /// is not in it. None where a scale left the wall not round.
    pub fn stretch_since(
        &self,
        by: FeatureUid,
        body: BodyUid,
        copies: &[(FeatureUid, String)],
        original: &FaceName,
    ) -> Option<BodyStretch> {
        if !self.has_scales() {
            return Some(BodyStretch::NONE);
        }
        let steps = self.body_steps();
        self.body_history(&steps)
            .in_place(by, body, copies, original)
    }

    /// The bodies that `body` was joined to after the feature `by`
    /// (mitcad#7252).
    pub(super) fn bodies_joined_to(&self, by: FeatureUid, body: BodyUid) -> Vec<BodyUid> {
        let steps = self.body_steps();
        self.body_history(&steps).bodies_joined_to(by, body)
    }

    /// The bodies now with the wall `face` that the feature `by` threaded on
    /// `body`, because that one was joined to them since (mitcad#7252).
    pub fn wall_joined_to(&self, by: FeatureUid, body: BodyUid, face: &FaceName) -> Vec<BodyUid> {
        let steps = self.body_steps();
        self.body_history(&steps)
            .wall_joined_to(by, body, face, &WallsBefore::default())
    }

    /// The direction of the axis of `face` as the feature `by` made it, or
    /// found it before it threaded it.
    pub fn axis_as_made(&self, by: FeatureUid, face: &FaceName) -> Option<Vec3> {
        let steps = self.body_steps();
        self.body_history(&steps).made_axis(by, face)
    }

    /// Whether a body or one it was made of was scaled more one way than
    /// another: a cylinder or a cone of it is a spline then, and what that
    /// lies on has to be asked of the kernel.
    pub fn scaled_unevenly(&self, body: BodyUid) -> bool {
        self.has_scales() && self.body_steps().uneven(body)
    }

    /// Whether the timeline has a Scale: without one, which is asked for each
    /// hole of a body, nothing has to be followed.
    fn has_scales(&self) -> bool {
        let mut features = self.state.features.iter();
        features.any(|entry| matches!(entry.def, FeatureDef::Scale(_)))
    }
}
