// SPDX-License-Identifier: MIT
//! Where the occurrences are shown while a sketch is edited with the
//! timeline rolled back (mitcad#6125).
//!
//! Edit Sketch moves the timeline marker to just after the sketch. A
//! component that only a later feature places (a joint made after its
//! sketch, a Move) would then be shown where the features up to the sketch
//! leave it, usually at the design's origin, away from the assembly the
//! user opened the sketch in. `set_marker` with `hold_placements`
//! ([`Document::set_marker_holding_placements`]) therefore keeps the
//! placements from before the move, and everything that shows the design
//! reads them: [`Document::placement`], [`Document::path_transform`],
//! [`Document::instances`] and the queries made from them, so the bodies,
//! the sketch, its dimensions and what is picked are at one place.
//!
//! What the features read is not changed: an evaluation, and so a linked
//! projection of another component's geometry, takes the placements at the
//! sketch's point of the timeline ([`crate::links`]), as the design does
//! once the sketch is finished. Geometry that a rolled-back feature moves
//! relative to the sketch's component is therefore not where a link would
//! have it (mitcad#6140, [`Document::moved_link_transform`]): what is picked
//! in the sketch, the `plane_geometry` query and a projection without a
//! link, takes it where it is shown, which is where the finished assembly
//! has it, and a linked projection of it is refused, or made without its
//! link when the command says so ([`Document::unlinking_moved`]).
//!
//! The hold is the edit's: it ends with the recompute that moves the marker
//! off the sketch, forward (Finish Sketch, Cancel Sketch) or elsewhere, or
//! that finds the sketch gone. An occurrence made by a feature rolled back
//! (a component pattern's) is not shown by it.

use std::collections::BTreeMap;

use super::{Document, ModelError};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::Flexed;
use crate::kernel::Kernel;
use crate::links::{OccurrenceLink, seen_transform};
use crate::transform::Transform;
use mitcad_model_base::internal::datum::LINEAR;

/// Why a linked projection is refused (mitcad#6140).
pub(super) const MOVED_LINK: &str = "a later feature, such as a joint, moves the picked geometry \
    relative to the sketch's component, so a linked projection would not stay where the geometry \
    is shown: project it without Projection Link";

/// What a projection made without its link says (mitcad#6140).
pub(super) const MOVED_UNLINKED: &str = "projected where it is shown, without Projection Link: a \
    later feature, such as a joint, moves the geometry relative to the sketch's component, so the \
    projection does not follow later changes";

/// The occurrences' placements before a marker move that rolled features
/// back for a sketch edit.
pub(crate) struct HeldPlacements {
    /// The marker before the move: at it or past it the edit is over.
    marker: usize,
    /// The feature the marker was moved to just after (the sketch).
    edited: Option<FeatureUid>,
    /// Each occurrence's placement in its parent.
    placements: BTreeMap<OccurrenceUid, Transform>,
    /// Those inside flexible occurrences.
    flexed: Flexed,
}

impl<K: Kernel> Document<K> {
    /// Moves the timeline marker as [`Document::set_marker_holding`] does
    /// (the results from before the move held), and keeps showing the
    /// occurrences where they were before the move while the marker stays
    /// after the same feature (see the module comment). A move forward, or
    /// to where the marker is, holds nothing. A failed or cancelled move
    /// keeps the hold made before.
    pub fn set_marker_holding_placements(&mut self, position: usize) -> Result<(), ModelError> {
        let marker = self.state.marker;
        if position >= marker {
            return self.set_marker_holding(position);
        }
        let held = HeldPlacements {
            marker,
            edited: self.feature_before(position),
            placements: self.result.placements.clone(),
            flexed: self.result.joints.flexed.clone(),
        };
        let before = self.held_placements.replace(held);
        if let Err(error) = self.set_marker_holding(position) {
            self.held_placements = before;
            return Err(error);
        }
        Ok(())
    }

    /// Whether the occurrences are shown where they were before a sketch
    /// edit's marker move (mitcad#6125).
    pub fn holds_placements(&self) -> bool {
        self.held_placements.is_some()
    }

    /// Where a sketch edit holds an occurrence, if it does.
    pub(super) fn held_placement(&self, uid: OccurrenceUid) -> Option<Transform> {
        self.held_placements
            .as_ref()
            .and_then(|held| held.placements.get(&uid).copied())
    }

    /// The placements inside flexible occurrences as the design shows them:
    /// a sketch edit's held ones, else those at the marker.
    pub(super) fn shown_flexed(&self) -> &Flexed {
        self.held_placements
            .as_ref()
            .map_or(&self.result.joints.flexed, |held| &held.flexed)
    }

    /// The transform of `link` for a feature of `component` by the
    /// placements at the timeline marker, as the features there read it.
    pub(super) fn evaluated_link_transform(
        &self,
        component: ComponentUid,
        link: &OccurrenceLink,
    ) -> Result<Transform, String> {
        seen_transform(
            link,
            &self.state.assembly,
            component,
            &mut |o| self.marker_placement(o),
            &self.result.joints.flexed,
        )
    }

    /// The transform of `link` by the placements a sketch edit holds, when
    /// they put the source elsewhere against `component` than `evaluated`
    /// ([`Document::evaluated_link_transform`]) does: a feature rolled back
    /// by the edit (a joint, a Move) moves one of the two (mitcad#6140).
    /// None when no edit holds placements, and when both agree within the
    /// model's tolerance (both moved together, a joint that keeps them).
    pub(super) fn moved_link_transform(
        &self,
        component: ComponentUid,
        link: &OccurrenceLink,
        evaluated: &Transform,
    ) -> Option<Transform> {
        let held = self.held_placements.as_ref()?;
        let shown = seen_transform(
            link,
            &self.state.assembly,
            component,
            &mut |o| {
                held.placements
                    .get(&o)
                    .copied()
                    .unwrap_or_else(|| self.marker_placement(o))
            },
            &held.flexed,
        )
        .ok()?;
        moved_apart(evaluated, &shown).then_some(shown)
    }

    /// Whether a feature that a sketch edit rolled back moves the source of
    /// `link` relative to the component of `sketch` (mitcad#6140): a record
    /// that follows the source through the link would not be where the
    /// source is shown.
    pub fn link_moved_later(&self, sketch: FeatureUid, link: &OccurrenceLink) -> bool {
        self.state.entry(sketch).is_some_and(|entry| {
            self.evaluated_link_transform(entry.component, link)
                .is_ok_and(|evaluated| {
                    self.moved_link_transform(entry.component, link, &evaluated)
                        .is_some()
                })
        })
    }

    /// An occurrence's placement in its parent at the timeline marker, its
    /// own where the timeline gives it none.
    fn marker_placement(&self, uid: OccurrenceUid) -> Transform {
        self.result
            .placements
            .get(&uid)
            .copied()
            .unwrap_or_else(|| {
                self.state
                    .assembly
                    .occurrence(uid)
                    .map_or(Transform::IDENTITY, |o| o.transform)
            })
    }

    /// Ends the hold once the marker is no longer just after the sketch it
    /// was made for, or nothing is rolled back. Called after every
    /// recompute's results are taken.
    pub(super) fn settle_held_placements(&mut self) {
        let marker = self.state.marker;
        let before = self.feature_before(marker);
        if self.held_placements.as_ref().is_some_and(|held| {
            marker >= held.marker || marker == self.state.features.len() || before != held.edited
        }) {
            self.held_placements = None;
        }
    }

    /// The feature just before a marker position.
    fn feature_before(&self, position: usize) -> Option<FeatureUid> {
        let index = position.checked_sub(1)?;
        self.state.features.get(index).map(|entry| entry.uid)
    }
}

/// Whether two placements put geometry at different places: by more than
/// the model's tolerance, relative to how far away they are, or turned
/// against each other. A joint's solve gives the place it keeps a component
/// at only to its last digits.
fn moved_apart(a: &Transform, b: &Transform) -> bool {
    let far = a
        .translation
        .iter()
        .chain(&b.translation)
        .fold(1.0_f64, |m, v| m.max(v.abs()));
    let turned = (0..3).any(|r| (0..3).any(|c| (a.linear[r][c] - b.linear[r][c]).abs() > LINEAR));
    turned || (0..3).any(|i| (a.translation[i] - b.translation[i]).abs() > LINEAR * far)
}
