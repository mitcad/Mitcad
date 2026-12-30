// SPDX-License-Identifier: MIT
//! Assembly Pose (mitcad#3494, GitHub mitcad/Mitcad#1184; the data in
//! `crate::assembly_pose`): occurrences posed for this session apart from
//! the design, and the Assembly Pose of each turned on and off.
//!
//! A pose is no feature and no undo step, and no file keeps it: the
//! occurrence's own placement stays as it is. Posing recomputes the design
//! with the occurrence started where it is posed, so that what the view
//! shows, what a pick finds and what a Joint's or a Constraint's preview
//! solves agree; joints and constraints move it from there as always. An
//! Undo or Redo of the design keeps the poses as they are
//! (`Document::step`); the poses drags gave have a history of their own
//! ([`super::pose_history`]).

use std::collections::{BTreeMap, BTreeSet};

use super::{Document, ModelError, invalid};
use crate::assembly::{Assembly, inverse, is_rigid, solved_placement};
use crate::assembly_pose::AssemblyPoseState;
use crate::features::{FeatureDef, ValueInput};
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::joints::JointsState;
use crate::kernel::Kernel;
use crate::recompute::Recomputed;
use crate::transform::Transform;

impl<K: Kernel> Document<K> {
    /// The Assembly Pose of an occurrence: on or off, posed or not, joined
    /// or not.
    pub fn assembly_pose(&self, uid: OccurrenceUid) -> AssemblyPoseState {
        self.state.assembly.poses.state(uid)
    }

    /// Turns the Assembly Pose of `uid` on or off for this session: on, a
    /// posed occurrence shows its pose and a joined one where its joints
    /// and constraints place it; off, either shows where it is built. No
    /// undo step; the design is recomputed.
    pub fn set_assembly_pose(&mut self, uid: OccurrenceUid, on: bool) -> Result<(), ModelError> {
        self.pose_target(uid)?;
        if self.state.assembly.poses.is_on(uid) == on {
            return Ok(());
        }
        self.repose(|poses| poses.set_on(uid, on))
    }

    /// Moves the occurrence a path from the root ends in by `by`, a
    /// rotation and a translation in the design's coordinates, from where
    /// it is shown, for this session: its pose. Its Assembly Pose turns
    /// on. Refused for an occurrence that joints, constraints or a rigid
    /// group hold (a drag moves it along them), a grounded one, one a
    /// pattern places and one of a linked design.
    pub fn pose_occurrence(
        &mut self,
        path: &[OccurrenceUid],
        by: &Transform,
    ) -> Result<(), ModelError> {
        let Some(&uid) = path.last() else {
            return Err(invalid("pick a component to pose"));
        };
        let start = self.posed_start(path, by)?;
        self.repose(|poses| poses.set_pose(uid, start))
    }

    /// Poses the occurrences a Move of occurrences moves where its preview
    /// puts them (mitcad#3494: Pose Component, Move/Copy's panel and
    /// handles), without adding the Move: each listed occurrence posed as
    /// [`Document::pose_occurrence`] poses it. Returns the occurrences
    /// posed.
    pub fn pose_by_move(
        &mut self,
        def: &FeatureDef<ValueInput>,
        component: Option<ComponentUid>,
    ) -> Result<Vec<OccurrenceUid>, ModelError> {
        let FeatureDef::MoveOccurrence(moved) = def else {
            return Err(invalid(
                "Pose Component moves components: pick a component, not a body",
            ));
        };
        for uid in &moved.occurrences {
            self.pose_target(*uid)?;
            self.check_posable(*uid)?;
        }
        // The preview keeps nothing: no kept move the movement level or a
        // policy would refuse (mitcad#5279).
        self.movement_exempt = true;
        let report = self.preview_add_to(def, None, component);
        self.movement_exempt = false;
        // Nothing of the preview stays: the Move is not added.
        self.clear_preview();
        let report = report?;
        let mut starts = Vec::new();
        for uid in &moved.occurrences {
            // The outermost path that ends in it: an occurrence of a
            // component used more than once is placed alike in each.
            let Some((path, world)) = report
                .placements
                .iter()
                .filter(|(path, _)| path.last() == Some(uid))
                .min_by_key(|(path, _)| path.len())
            else {
                continue; // not moved
            };
            let now = self.path_transform(path);
            let by = world.after(&inverse(&now));
            starts.push((*uid, self.posed_start(path, &by)?));
        }
        if starts.is_empty() {
            return Ok(Vec::new());
        }
        let posed: Vec<OccurrenceUid> = starts.iter().map(|(uid, _)| *uid).collect();
        self.repose(|poses| {
            for (uid, start) in starts {
                poses.set_pose(uid, start);
            }
        })?;
        Ok(posed)
    }

    /// Takes the pose of `uid` away: it shows where it is built again (its
    /// Assembly Pose stays on). False when it had none.
    pub fn reset_assembly_pose(&mut self, uid: OccurrenceUid) -> Result<bool, ModelError> {
        self.pose_target(uid)?;
        if self.state.assembly.poses.pose(uid).is_none() {
            return Ok(false);
        }
        self.repose(|poses| {
            poses.reset(uid);
        })?;
        Ok(true)
    }

    /// An occurrence whose Assembly Pose can be set: it exists and no
    /// pattern places it.
    pub(super) fn pose_target(&self, uid: OccurrenceUid) -> Result<(), ModelError> {
        let a = &self.state.assembly;
        let Some(occurrence) = a.occurrence(uid) else {
            return Err(invalid(format!("occurrence {uid} does not exist")));
        };
        if occurrence.pattern.is_some() {
            return Err(invalid(
                "a component that a pattern places moves only with its pattern",
            ));
        }
        Ok(())
    }

    /// Refuses a pose of an occurrence that joints or constraints hold, a
    /// grounded one and one of a design that cannot be changed here.
    pub(super) fn check_posable(&self, uid: OccurrenceUid) -> Result<(), ModelError> {
        let a = &self.state.assembly;
        let occurrence = a
            .occurrence(uid)
            .ok_or_else(|| invalid(format!("occurrence {uid} does not exist")))?;
        if occurrence.grounded {
            return Err(invalid(
                "a grounded component is not posed: unground it to pose it",
            ));
        }
        if a.poses.is_joined(uid) {
            return Err(invalid(
                "a component that joints or constraints hold is not posed: drag it to move it \
                 along them",
            ));
        }
        // A part of a linked design (mitcad#4005): beside Edit in Place,
        // which the app's notice offers, Flexible on the design's
        // placement lets its parts move in this design.
        self.state.editable(occurrence.parent).map_err(|e| {
            match self.linked_flexible_pointer(uid) {
                Some(pointer) => invalid(format!("{e}. {pointer}")),
                None => e,
            }
        })
    }

    /// Where an occurrence at the end of `path` starts so that it shows
    /// moved by `by` (design coordinates) from where it is shown: the
    /// timeline's moves of it after its start move it on from there.
    pub(super) fn posed_start(
        &self,
        path: &[OccurrenceUid],
        by: &Transform,
    ) -> Result<Transform, ModelError> {
        let Some(&uid) = path.last() else {
            return Err(invalid("pick a component to pose"));
        };
        self.pose_target(uid)?;
        self.check_posable(uid)?;
        if !is_rigid(by) {
            return Err(invalid("a pose is a rotation and a translation"));
        }
        let occurrence = self.state.assembly.occurrence(uid).expect("checked");
        let parent = self.path_transform(&path[..path.len() - 1]);
        // The motion in the parent's coordinates.
        let motion = inverse(&parent).after(&by.after(&parent));
        // Where it starts now and where it is shown: the features between
        // them (a Move of it) apply after the start.
        let start = self
            .state
            .assembly
            .poses
            .start(uid)
            .unwrap_or(occurrence.transform);
        let shown = self.placement(uid).unwrap_or(start);
        let moved = start.after(&inverse(&shown).after(&motion.after(&shown)));
        Ok(solved_placement(&moved).unwrap_or(moved))
    }

    /// Changes the poses and recomputes the design with them. A cancelled
    /// recompute puts the poses back. A new revision, so that what reads
    /// the design by its revision reads it again; a saved design stays
    /// saved, as no file keeps the poses.
    pub(super) fn repose(
        &mut self,
        change: impl FnOnce(&mut crate::assembly_pose::AssemblyPoses),
    ) -> Result<(), ModelError> {
        let before = self.state.assembly.poses.clone();
        change(&mut self.state.assembly.poses);
        if let Err(error) = self.try_recompute() {
            self.state.assembly.poses = before;
            return Err(error);
        }
        let saved = !self.is_modified();
        let opened = self.only_opening_changed();
        self.state_changed();
        if saved {
            self.saved_revision = Some(self.revision);
        }
        // One that only its opening changed stays so too (mitcad#7823).
        if opened {
            self.opened_renamed = Some(self.revision);
        }
        Ok(())
    }
}

/// The occurrences joints, constraint sets and rigid groups hold, with how
/// many hold each: each side's occurrence placed in the joint's component
/// (after the chain of flexible occurrences it is brought through,
/// mitcad#1793), and every member of a rigid group.
pub(super) fn joined_occurrences(joints: &JointsState) -> BTreeMap<OccurrenceUid, usize> {
    let mut joined = BTreeMap::new();
    for joint in &joints.active {
        for path in [&joint.a, &joint.b] {
            if let Some(uid) = path.get(joint.under.len()) {
                *joined.entry(*uid).or_insert(0) += 1;
            }
        }
    }
    for (_, _, members) in &joints.groups {
        for uid in members {
            *joined.entry(*uid).or_insert(0) += 1;
        }
    }
    joined
}

/// Takes a recompute's joined occurrences into the poses
/// ([`crate::assembly_pose::AssemblyPoses::settle`]) and shows each joined
/// occurrence whose Assembly Pose is off where it was before the joints
/// placed it (`Recomputed::as_built`). Called with every result the
/// document takes.
pub(super) fn settle_poses<S>(assembly: &mut Assembly, result: &mut Recomputed<S>) {
    let joined = joined_occurrences(&result.joints);
    if joined.is_empty() && assembly.poses.is_unused() {
        return;
    }
    let exists: BTreeSet<OccurrenceUid> = assembly.occurrences.iter().map(|o| o.uid).collect();
    assembly.poses.settle(joined, |uid| exists.contains(&uid));
    for uid in assembly.poses.shown_as_built().collect::<Vec<_>>() {
        if let Some(at) = result.as_built.get(&uid) {
            result.placements.insert(uid, *at);
        }
    }
}
