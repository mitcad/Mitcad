// SPDX-License-Identifier: MIT
//! Image references, the direction of gravity, the CAM, mass overrides,
//! View › Show per occurrence and the values joints have in flexible
//! occurrences follow the moves (mitcad#6507): Reparent Occurrence
//! ([`DocState::follow_placed_paths`], [`DocState::follow_flexible_joints`])
//! and Move Features into a Component, also with an explicit destination,
//! and Move History into Component ([`DocState::follow_placed_moved`]).
//! Make Unique has its own (`document/copy/beside.rs`), over the same list
//! of references ([`DocState::placed_references_mut`]). They follow renames
//! too ([`DocState::rename_placed`], mitcad#6508): Save Component as Design
//! with Replace, Discard History, Replace Component, faces renamed.
//! Simulation studies follow the moves from here as well
//! (`document/follow_studies.rs`, mitcad#6512), and so do the items made
//! unselectable, the shown origins of occurrences and, through Move
//! Features into a Component, the analyses (mitcad#6520; through Reparent
//! Occurrence these are in its plan). The annotations are as the analyses,
//! and the places where sketches were made follow all the moves
//! (mitcad#6523).
//!
//! In a destination placed otherwise than the source the moved bodies are
//! built in other coordinates ([`DocState::rebase_masses`],
//! [`DocState::rebase_nests`], [`DocState::rebase_annotations`],
//! [`Document::hold_images`]).

use std::collections::{BTreeMap, BTreeSet};

use mitcad_vec3::dot;
use serde_json::Value;

use super::accepted_overlaps::follow_overlaps;
use super::analysis_references::{AnalysisChange, MovedAnalysis, follow_analysis};
use super::copy::Standing;
use super::follow_paths::renamed;
use super::follow_studies::StudyStanding;
use super::image_references::moved_place;
use super::mass_overrides::MassTarget;
use super::{DocState, Document, Unselectable};
use crate::assembly::inverse;
use crate::datum::DatumPlane;
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use crate::joints::Motion;
use crate::kernel::Kernel;
use crate::placed_references::{About, PlacedReference};
use crate::transform::Transform;

/// A path through `old` goes through `new`; whether it did.
pub(super) fn lead(
    path: &mut Vec<OccurrenceUid>,
    old: &[OccurrenceUid],
    new: &[OccurrenceUid],
) -> bool {
    if old.is_empty() || !path.starts_with(old) {
        return false;
    }
    let rest = path.split_off(old.len());
    path.clear();
    path.extend_from_slice(new);
    path.extend(rest);
    true
}

/// The names of a reference and its path renamed together, as `rename` may
/// read a name by the path beside it.
pub(super) fn rename_reference(
    reference: &mut PlacedReference<'_>,
    rename: &dyn Fn(&mut Value) -> bool,
) {
    let mut item = (reference.named(), reference.occurrence().cloned());
    if !renamed(&mut item, rename) {
        return;
    }
    let (named, path) = item;
    reference.set_named(named);
    if let (Some(kept), Some(path)) = (reference.occurrence_mut(), path) {
        *kept = path;
    }
}

/// The joint, its motion and the flexible occurrence of a kept value.
type ValueAt<T> = fn(&mut T) -> (FeatureUid, Motion, &mut Option<OccurrenceUid>);

/// A joint and the flexible occurrence it is moved in alone.
pub(super) type FlexibleJoint = (FeatureUid, OccurrenceUid);

impl DocState {
    /// The references kept beside the timeline as geometry with the
    /// occurrence it was picked at.
    pub(super) fn placed_references_mut(&mut self) -> Vec<PlacedReference<'_>> {
        let mut out: Vec<PlacedReference<'_>> = self
            .image_references
            .iter_mut()
            .map(|image| PlacedReference::chosen(&mut image.plane, &mut image.occurrence))
            .collect();
        if let Some(source) = self.gravity.as_mut().and_then(|g| g.source.as_mut()) {
            out.push(PlacedReference::geometry(
                &mut source.geometry,
                &mut source.occurrence,
            ));
        }
        out.extend(self.cam.placed_references_mut());
        out
    }

    fn change_mass_targets(&mut self, change: impl Fn(MassTarget) -> MassTarget) {
        if self.mass_overrides.is_empty() {
            return;
        }
        self.mass_overrides = std::mem::take(&mut self.mass_overrides)
            .into_iter()
            .map(|(target, value)| (change(target), value))
            .collect();
    }

    /// An occurrence moved to another parent: a path from the root through
    /// `old` leads through `new`.
    pub(super) fn follow_placed_paths(&mut self, old: &[OccurrenceUid], new: &[OccurrenceUid]) {
        for mut reference in self.placed_references_mut() {
            if let Some(path) = reference.occurrence_mut() {
                lead(&mut path.0, old, new);
            }
        }
        self.change_mass_targets(|mut target| {
            if let MassTarget::BodyAt(_, path) | MassTarget::Occurrence(path) = &mut target {
                lead(path, old, new);
            }
            target
        });
        self.lead_shown_scopes(&|path| lead(&mut path.0, old, new));
        // Simulation studies (mitcad#6512).
        self.follow_studies(&StudyStanding::default(), &|_, _, path| {
            lead(&mut path.0, old, new);
        });
        // What the view does not pick, and the shown origins (mitcad#6520).
        let unselectable = self.in_unselectable(old);
        self.follow_unselectable(&|item| {
            if let Some(mut path) = item.path()
                && lead(&mut path.0, old, new)
            {
                item.occurrence = path.to_string();
            }
        });
        if unselectable && !self.in_unselectable(new) {
            // It left the occurrence that is unselectable.
            self.display.unselectable.insert(Unselectable {
                body: None,
                sketch: None,
                occurrence: OccurrencePath(new.to_vec()).to_string(),
            });
        }
        self.follow_occurrence_origins(&|path| {
            lead(&mut path.0, old, new);
        });
        // Where sketches were made (mitcad#6523).
        self.follow_sketch_places(&|_, path| {
            lead(&mut path.0, old, new);
        });
    }

    /// Features and bodies went into another component: what names one of
    /// them at a path of the source has the path `to` gives for it (None:
    /// it is not the source's), as the selection sets' members
    /// ([`DocState::follow_set_members`]). `standing` is where the bodies
    /// stood before: it tells which of them a study's fan is on
    /// (mitcad#7701).
    #[doc(hidden)]
    pub fn follow_placed_moved(
        &mut self,
        features: &BTreeSet<FeatureUid>,
        bodies: &[BodyUid],
        to: &dyn Fn(&OccurrencePath) -> Option<OccurrencePath>,
        standing: &Standing,
    ) {
        for mut reference in self.placed_references_mut() {
            if !reference
                .about()
                .is_some_and(|about| about.is_among(features, bodies))
            {
                continue;
            }
            if let Some(path) = reference.occurrence_mut()
                && let Some(new) = to(path)
            {
                *path = new;
            }
        }
        self.change_mass_targets(|target| match target {
            MassTarget::BodyAt(body, path) if About::Body(body).is_among(features, bodies) => {
                match to(&OccurrencePath(path.clone())) {
                    Some(new) => MassTarget::body_at(body, new.0),
                    None => MassTarget::BodyAt(body, path),
                }
            }
            other => other,
        });
        // Simulation studies (mitcad#6512).
        self.follow_studies(&standing.studies, &|about, _, path| {
            if about.is_some_and(|about| about.is_among(features, bodies))
                && let Some(new) = to(path)
            {
                *path = new;
            }
        });
        // Analyses, and what the view does not pick (mitcad#6520).
        let moved = MovedAnalysis {
            features,
            bodies,
            to,
        };
        for analysis in &mut self.analyses {
            follow_analysis(&mut analysis.def, &moved);
        }
        // Accepted overlaps (mitcad#7242).
        follow_overlaps(&mut self.accepted_overlaps, &moved);
        // Annotations, and where sketches were made (mitcad#6523).
        for annotation in &mut self.annotations {
            for pick in annotation.picks_mut() {
                moved.pick(pick);
            }
        }
        self.follow_sketch_places(&|sketch, path| {
            if About::Feature(*sketch).is_among(features, bodies)
                && let Some(new) = to(path)
            {
                *path = new;
            }
        });
        self.follow_unselectable(&|item| {
            if item
                .about()
                .is_some_and(|about| about.is_among(features, bodies))
                && let Some(new) = item.path().and_then(|path| to(&path))
            {
                item.occurrence = new.to_string();
            }
        });
    }

    /// The measured centers and inertias of `bodies` in the coordinates of
    /// the component they went into, `rebase` taking the source's to those.
    #[doc(hidden)]
    pub fn rebase_masses(&mut self, bodies: &[BodyUid], rebase: &Transform) {
        for (target, value) in &mut self.mass_overrides {
            if let MassTarget::Body(body) | MassTarget::BodyAt(body, _) = target
                && bodies.contains(body)
            {
                *value = value.placed(rebase);
            }
        }
    }

    /// The copies of `bodies` on the nests' sheets stay where they are when
    /// the bodies are built in the coordinates of another component,
    /// `rebase` taking the source's to those (mitcad#6512).
    #[doc(hidden)]
    pub fn rebase_nests(&mut self, bodies: &[BodyUid], rebase: &Transform) {
        let back = inverse(rebase);
        for copy in self.cam.nests.iter_mut().flat_map(|n| &mut n.layout.copies) {
            if bodies.contains(&copy.body) {
                copy.placement = copy.placement.after(&back);
            }
        }
    }

    /// Annotations on `features` and `bodies` stay where they are when those
    /// are built in the coordinates of another component, `rebase` taking
    /// the source's to those (mitcad#6523): the point a note was picked at
    /// and the directions of an annotation's plane are in the coordinates of
    /// its first pick's component.
    #[doc(hidden)]
    pub fn rebase_annotations(
        &mut self,
        features: &BTreeSet<FeatureUid>,
        bodies: &[BodyUid],
        rebase: &Transform,
    ) {
        if rebase.is_identity() {
            return;
        }
        for annotation in &mut self.annotations {
            if !About::pick(&annotation.a).is_some_and(|about| about.is_among(features, bodies)) {
                continue;
            }
            if let Some(at) = &mut annotation.at {
                *at = rebase.apply_point(*at);
            }
            if let Some(plane) = &mut annotation.plane {
                for direction in [&mut plane.normal, &mut plane.x].into_iter().flatten() {
                    *direction = rebase.apply_vector(*direction);
                }
            }
        }
    }

    /// References renamed ([`super::Follow::Renamed`], mitcad#6508): the
    /// names of an item and its path are renamed together
    /// ([`rename_reference`]).
    pub(super) fn rename_placed(&mut self, rename: &dyn Fn(&mut Value) -> bool) {
        for mut reference in self.placed_references_mut() {
            rename_reference(&mut reference, rename);
        }
        self.rename_mass_targets(rename);
        self.lead_shown_scopes(&|path| {
            let mut item = (path.clone(),);
            // (No occurrence is the root's scope: the whole design's kinds
            // are kept apart.)
            let led = renamed(&mut item, rename) && !item.0.is_empty();
            if led {
                *path = item.0;
            }
            led
        });
    }

    /// An override's renamed target takes it, unless that has one of its
    /// own (a replacement's body). One of a body wherever it is placed
    /// stays beside it while that body is still in the design: placed
    /// outside what was replaced too.
    fn rename_mass_targets(&mut self, rename: &dyn Fn(&mut Value) -> bool) {
        if self.mass_overrides.is_empty() {
            return;
        }
        let mut followed = Vec::new();
        for (target, value) in std::mem::take(&mut self.mass_overrides) {
            let new = match &target {
                MassTarget::Body(body) => {
                    let mut new = *body;
                    renamed(&mut new, rename).then_some(MassTarget::Body(new))
                }
                MassTarget::BodyAt(body, path) => {
                    let mut item = (*body, OccurrencePath(path.clone()));
                    renamed(&mut item, rename).then(|| MassTarget::body_at(item.0, item.1.0))
                }
                MassTarget::Occurrence(path) => {
                    let mut item = (OccurrencePath(path.clone()),);
                    (renamed(&mut item, rename) && !item.0.is_empty())
                        .then_some(MassTarget::Occurrence(item.0.0))
                }
                MassTarget::Component(_) => None,
            };
            let stays = match (&target, &new) {
                (_, None) => true,
                (MassTarget::Body(old), Some(MassTarget::Body(new))) => {
                    old.feature != new.feature && self.entry(old.feature).is_some()
                }
                _ => false,
            };
            if stays {
                self.mass_overrides.insert(target, value);
            }
            followed.extend(new.map(|new| (new, value)));
        }
        for (target, value) in followed {
            self.mass_overrides.entry(target).or_insert(value);
        }
    }

    /// Whether a flexible occurrence moves a joint for itself alone.
    fn moves_alone(&self, (joint, occurrence): FlexibleJoint) -> bool {
        let (Some(entry), Some(o)) = (self.entry(joint), self.assembly.occurrence(occurrence))
        else {
            return false;
        };
        o.flexible.is_some()
            && !self
                .assembly
                .flexible_paths(o.component, entry.component)
                .is_empty()
    }

    /// The joints motion studies and Assembly Positions move for one
    /// flexible occurrence alone, for [`DocState::follow_flexible_joints`].
    pub(super) fn flexible_joints(&self) -> BTreeSet<FlexibleJoint> {
        let keys = self.motion_studies.iter().flat_map(|s| &s.keys);
        let values = self.assembly_positions.iter().flat_map(|p| &p.joints);
        keys.filter_map(|key| Some((key.joint, key.occurrence?)))
            .chain(values.filter_map(|value| Some((value.joint, value.occurrence?))))
            .filter(|at| self.moves_alone(*at))
            .collect()
    }

    /// The outermost flexible occurrence that moves a joint's component
    /// where the design places it; None when none does.
    fn flexible_holder(&self, joint: FeatureUid) -> Option<OccurrenceUid> {
        let component = self.entry(joint)?.component;
        let path = self.assembly.paths_to(component).into_iter().next()?;
        let flexible = |o: &&OccurrenceUid| {
            self.assembly
                .occurrence(**o)
                .is_some_and(|o| o.flexible.is_some())
        };
        let run = path.iter().rev().take_while(flexible).count();
        path.get(path.len() - run).copied()
    }

    /// Joints that left the flexible occurrence that moved them, with an
    /// occurrence that went to another parent: motion studies and Assembly
    /// Positions move them where they are now, in the flexible occurrence
    /// that holds them or as the joints they are. `before` is what
    /// [`DocState::flexible_joints`] gave before the move.
    pub(super) fn follow_flexible_joints(&mut self, before: &BTreeSet<FlexibleJoint>) {
        let left: BTreeMap<FlexibleJoint, Option<OccurrenceUid>> = before
            .iter()
            .filter(|at| !self.moves_alone(**at))
            .map(|at| (*at, self.flexible_holder(at.0)))
            .collect();
        if left.is_empty() {
            return;
        }
        for study in &mut self.motion_studies {
            follow_values(&mut study.keys, &left, |key| {
                (key.joint, key.motion, &mut key.occurrence)
            });
        }
        for position in &mut self.assembly_positions {
            follow_values(&mut position.joints, &left, |value| {
                (value.joint, value.motion, &mut value.occurrence)
            });
        }
    }
}

/// The values of joints that `left` their flexible occurrences; one takes
/// the place of a value the same motion had there, which it overrode.
fn follow_values<T>(
    values: &mut Vec<T>,
    left: &BTreeMap<FlexibleJoint, Option<OccurrenceUid>>,
    at: ValueAt<T>,
) {
    let mut taken = BTreeSet::new();
    let mut kept = Vec::with_capacity(values.len());
    for value in values.iter_mut() {
        let (joint, motion, occurrence) = at(value);
        let new = occurrence.and_then(|o| left.get(&(joint, o)));
        kept.push(new.map(|new| {
            *occurrence = *new;
            taken.insert((joint, motion, *new))
        }));
    }
    let mut kept = kept.into_iter();
    values.retain_mut(|value| {
        let (joint, motion, occurrence) = at(value);
        kept.next()
            .flatten()
            .unwrap_or_else(|| !taken.contains(&(joint, motion, *occurrence)))
    });
}

impl<K: Kernel> Document<K> {
    /// The images on planes and faces of `features` and `bodies`, each with
    /// its plane in the design now, for [`Document::hold_images`].
    #[doc(hidden)]
    pub fn images_on(
        &self,
        features: &BTreeSet<FeatureUid>,
        bodies: &[BodyUid],
    ) -> Vec<(String, DatumPlane)> {
        self.image_references()
            .iter()
            .filter(|image| {
                About::geometry(&image.plane).is_some_and(|about| about.is_among(features, bodies))
            })
            .filter_map(|image| {
                let plane = self
                    .analysis_plane(&image.plane, image.occurrence.as_ref())
                    .ok()?;
                Some((image.name.clone(), plane))
            })
            .collect()
    }

    /// Keeps `images` where they lay in the design after their planes were
    /// built in the coordinates of another component (Move Features into an
    /// existing component placed elsewhere): a plane's frame starts from its
    /// component's origin and axes, so the image's place in it is another.
    /// Part of the move's undo step.
    #[doc(hidden)]
    pub fn hold_images(&mut self, images: &[(String, DatumPlane)]) {
        for (name, was) in images {
            let Some(i) = self
                .state
                .image_references
                .iter()
                .position(|image| image.name == *name)
            else {
                continue;
            };
            let image = &self.state.image_references[i];
            let Ok(now) = self.analysis_plane(&image.plane, image.occurrence.as_ref()) else {
                continue;
            };
            let turn = dot(was.x_axis, now.y_axis)
                .atan2(dot(was.x_axis, now.x_axis))
                .to_degrees();
            let center = moved_place(was, &now, image.center);
            let image = &mut self.state.image_references[i];
            if turn.abs() > 1e-9 {
                let angle = image.angle + turn;
                image.angle = angle - 360.0 * (angle / 360.0).round();
            }
            if (0..2).any(|k| (center[k] - image.center[k]).abs() > 1e-9) {
                image.center = center;
            }
        }
    }
}
