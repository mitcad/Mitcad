// SPDX-License-Identifier: MIT
//! Assembly Pose (mitcad#3494, GitHub mitcad/Mitcad#1184): where the
//! occurrences are posed for this session, apart from the design.
//!
//! An occurrence that no joint, constraint or rigid group holds (unjoined)
//! shows where it is built by default: its own placement, moved by the
//! timeline's features. Its Assembly Pose turned on, it can be posed: put
//! somewhere else for a while, to see and pick what it hid, without a
//! Move feature in the timeline. An occurrence that joints or constraints
//! hold has its Assembly Pose on by default: it shows where they place it,
//! and turned off it shows where it was before they placed it (as built).
//!
//! The poses are not part of the design: no file keeps them, no step of its
//! undo counts them (a drag's pose is taken back by a history of its own,
//! `document/pose_history.rs`), and two states that differ only in them are the same
//! design ([`AssemblyPoses`] compares equal to any other). They are kept in
//! the assembly so that a recompute starts each posed occurrence where it
//! is posed (`recompute.rs`): every query, pick and preview then sees the
//! occurrence where the view shows it. Joints and constraints placed after
//! that move it as they always do: the pose is only where they start from
//! (where a free motion of theirs stays), never a limit of theirs.
//!
//! A pose never changes a shape (mitcad#4340, GitHub mitcad/Mitcad#1508):
//! a posed occurrence keeps its as-built shape and the pose moves it
//! rigidly. The features that build geometry from another occurrence (a
//! cut through it, linked geometry, a pattern of it, an envelope) read
//! every occurrence where it is built ([`Unposed`]); only the features
//! that place occurrences ([`reads_pose`]: Move of components, captured
//! positions, joints, constraints, rigid groups, motion links) read the
//! poses, so that they start from where the view shows them.

use std::collections::{BTreeMap, BTreeSet};

use crate::features::{FeatureDef, PlacementChange};
use crate::ids::OccurrenceUid;
use crate::transform::Transform;

/// The session's Assembly Pose of each occurrence (see the module).
#[derive(Debug, Clone, Default)]
pub struct AssemblyPoses {
    /// Assembly Pose turned on (true) or off (false) by the user; an
    /// occurrence not listed has the default: on when joined, off when not.
    settings: BTreeMap<OccurrenceUid, bool>,
    /// Where each posed occurrence is posed: its placement in its parent
    /// component, in place of its own placement while its Assembly Pose is
    /// on. Kept while the Assembly Pose is off, so that turning it on again
    /// brings the pose back.
    poses: BTreeMap<OccurrenceUid, Transform>,
    /// The occurrences joints, constraints and rigid groups held at the
    /// last recompute, with how many held each ([`AssemblyPoses::settle`]).
    joined: BTreeMap<OccurrenceUid, usize>,
}

/// The poses are not the design: any two compare equal, so that a state
/// that differs only in them is no change (no undo step, no modified
/// design) and a recompute's resume point stays (a pose change recomputes
/// from the start, `document/assembly_poses.rs`).
impl PartialEq for AssemblyPoses {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// An occurrence's Assembly Pose as it is seen: on or off, and its pose
/// (mitcad#7378: what a drag's step in the poses' history goes back to).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PoseEntry {
    on: bool,
    pose: Option<Transform>,
}

/// An occurrence's Assembly Pose as it is kept: the user's setting, None
/// the default, and its pose (mitcad#7378: what a step of the design did to
/// it).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct KeptPose {
    setting: Option<bool>,
    pose: Option<Transform>,
}

/// What the Browser and the view show of an occurrence's Assembly Pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssemblyPoseState {
    /// The Assembly Pose is on: a posed occurrence shows its pose, a
    /// joined one where its joints and constraints place it.
    pub on: bool,
    /// A pose is kept for it (shown while `on`).
    pub posed: bool,
    /// Joints, constraints or a rigid group hold it.
    pub joined: bool,
}

impl AssemblyPoses {
    /// Whether nothing is posed or set.
    pub fn is_empty(&self) -> bool {
        self.settings.is_empty() && self.poses.is_empty()
    }

    /// Whether nothing is posed or set and nothing was joined: a recompute
    /// without joints has nothing to settle.
    pub fn is_unused(&self) -> bool {
        self.is_empty() && self.joined.is_empty()
    }

    /// Whether a recompute starts every occurrence where it starts it with
    /// `other` ([`Self::start`]). (`==` holds for any two.)
    pub(crate) fn start_as(&self, other: &Self) -> bool {
        self.poses
            .keys()
            .chain(other.poses.keys())
            .all(|uid| self.start(*uid) == other.start(*uid))
    }

    /// Where a recompute starts `uid`: its pose while its Assembly Pose is
    /// on, else None (its own placement).
    pub fn start(&self, uid: OccurrenceUid) -> Option<Transform> {
        let pose = self.poses.get(&uid)?;
        self.is_on(uid).then_some(*pose)
    }

    /// Whether the Assembly Pose of `uid` is on: as set, else on when it is
    /// joined.
    pub fn is_on(&self, uid: OccurrenceUid) -> bool {
        self.settings
            .get(&uid)
            .copied()
            .unwrap_or_else(|| self.is_joined(uid))
    }

    /// Whether joints, constraints or a rigid group held `uid` at the last
    /// recompute.
    pub fn is_joined(&self, uid: OccurrenceUid) -> bool {
        self.joined.contains_key(&uid)
    }

    /// The state of `uid`.
    pub fn state(&self, uid: OccurrenceUid) -> AssemblyPoseState {
        AssemblyPoseState {
            on: self.is_on(uid),
            posed: self.poses.contains_key(&uid),
            joined: self.is_joined(uid),
        }
    }

    /// The pose kept for `uid`, shown or not.
    pub fn pose(&self, uid: OccurrenceUid) -> Option<Transform> {
        self.poses.get(&uid).copied()
    }

    /// Turns the Assembly Pose of `uid` on or off; the default (on when
    /// joined, off when not) is not kept as a setting.
    pub fn set_on(&mut self, uid: OccurrenceUid, on: bool) {
        if on == self.is_joined(uid) {
            self.settings.remove(&uid);
        } else {
            self.settings.insert(uid, on);
        }
    }

    /// Poses `uid` at `placement` (in its parent component) and turns its
    /// Assembly Pose on.
    pub fn set_pose(&mut self, uid: OccurrenceUid, placement: Transform) {
        self.poses.insert(uid, placement);
        self.set_on(uid, true);
    }

    /// Takes the pose of `uid` away: it shows where it is built again. Its
    /// Assembly Pose stays as it is. True when there was one.
    pub fn reset(&mut self, uid: OccurrenceUid) -> bool {
        self.poses.remove(&uid).is_some()
    }

    /// The Assembly Pose of `uid` as it is seen.
    pub(crate) fn entry(&self, uid: OccurrenceUid) -> PoseEntry {
        PoseEntry {
            on: self.is_on(uid),
            pose: self.pose(uid),
        }
    }

    /// Makes the Assembly Pose of `uid` what [`Self::entry`] gave.
    pub(crate) fn put(&mut self, uid: OccurrenceUid, entry: PoseEntry) {
        match entry.pose {
            Some(pose) => self.poses.insert(uid, pose),
            None => self.poses.remove(&uid),
        };
        self.set_on(uid, entry.on);
    }

    /// The occurrences with a setting or a pose of their own (some twice).
    pub(crate) fn kept(&self) -> impl Iterator<Item = OccurrenceUid> + '_ {
        self.settings.keys().chain(self.poses.keys()).copied()
    }

    /// What is kept of `uid`. A pose shown because joints hold it, on by
    /// default, is said to be on: brought back with the occurrence, a
    /// recompute starts from it before it knows the joints.
    pub(crate) fn kept_of(&self, uid: OccurrenceUid) -> KeptPose {
        let pose = self.pose(uid);
        let shown = pose.is_some() && self.is_on(uid);
        KeptPose {
            setting: self
                .settings
                .get(&uid)
                .copied()
                .or_else(|| shown.then_some(true)),
            pose,
        }
    }

    /// Keeps for `uid` what [`Self::kept_of`] gave; the next recompute
    /// settles it ([`Self::settle`]).
    pub(crate) fn put_kept(&mut self, uid: OccurrenceUid, kept: KeptPose) {
        match kept.setting {
            Some(on) => self.settings.insert(uid, on),
            None => self.settings.remove(&uid),
        };
        match kept.pose {
            Some(pose) => self.poses.insert(uid, pose),
            None => self.poses.remove(&uid),
        };
    }

    /// The occurrences whose Assembly Pose is off while joints or
    /// constraints hold them: they show where they were before those placed
    /// them.
    pub fn shown_as_built(&self) -> impl Iterator<Item = OccurrenceUid> + '_ {
        self.joined
            .keys()
            .copied()
            .filter(|uid| self.settings.get(uid) == Some(&false))
    }

    /// Takes the joined occurrences of a recompute, each with how many
    /// joints, constraint rows and rigid groups hold it: one held by more
    /// than at the last one has its Assembly Pose on, as a Joint or
    /// Constraint added to it turns it on; one no longer joined keeps what
    /// was set for it. Occurrences that are gone lose their settings and
    /// poses.
    pub fn settle(
        &mut self,
        joined: BTreeMap<OccurrenceUid, usize>,
        exists: impl Fn(OccurrenceUid) -> bool,
    ) {
        for (uid, count) in &joined {
            let before = self.joined.get(uid).copied().unwrap_or(0);
            if *count > before && self.settings.get(uid) == Some(&false) {
                self.settings.remove(uid);
            }
        }
        // The default of an occurrence no longer joined is off: one that
        // had it on by default and is posed keeps it on, as the user saw
        // it.
        let unjoined: BTreeSet<OccurrenceUid> = self
            .joined
            .keys()
            .filter(|uid| !joined.contains_key(uid))
            .copied()
            .collect();
        for uid in unjoined {
            if !self.settings.contains_key(&uid) && self.poses.contains_key(&uid) {
                self.settings.insert(uid, true);
            }
        }
        self.joined = joined;
        // Explicit defaults are not kept.
        let joined = &self.joined;
        self.settings
            .retain(|uid, on| *on != joined.contains_key(uid) && exists(*uid));
        self.poses.retain(|uid, _| exists(*uid));
    }
}

/// Whether a feature reads the occurrences where they are posed
/// (mitcad#4340): one that places occurrences, which starts from where
/// the view shows them (mitcad#3494). Every other feature reads them where
/// they are built ([`Unposed`]), so that a pose changes no shape.
pub(crate) fn reads_pose(def: &FeatureDef) -> bool {
    matches!(
        def,
        FeatureDef::MoveOccurrence(_) | FeatureDef::CapturePosition(_)
    ) || crate::joints::applies(def)
}

/// Where the posed occurrences are built at a point of a recompute
/// (mitcad#4340): the placements the features that build geometry read
/// ([`reads_pose`]). Each posed occurrence starts where it is built beside
/// where it is posed and is moved by the same Moves of the timeline as its
/// pose; once a feature puts it somewhere (a captured position, a pattern,
/// a joint, a constraint), it is built where that puts it and no longer
/// followed. Empty without a pose: the features then read the walk's own
/// placements.
#[derive(Debug, Clone, Default)]
pub(crate) struct Unposed {
    /// Each posed occurrence still followed, where it is built.
    built: BTreeMap<OccurrenceUid, Transform>,
    /// The walk's placements with `built` in place of the poses; empty
    /// while `built` is.
    placements: BTreeMap<OccurrenceUid, Transform>,
}

impl Unposed {
    /// Where a recompute starts: each occurrence whose Assembly Pose puts
    /// it elsewhere than its own placement is built at its own placement.
    /// `placements` are the walk's first ones (the poses in them).
    pub(crate) fn start(
        assembly: &crate::assembly::Assembly,
        placements: &BTreeMap<OccurrenceUid, Transform>,
    ) -> Self {
        let mut unposed = Self::default();
        if assembly.poses.is_empty() {
            return unposed;
        }
        for o in assembly.occurrences.iter().filter(|o| o.pattern.is_none()) {
            if assembly
                .poses
                .start(o.uid)
                .is_some_and(|pose| pose != o.transform)
            {
                unposed.built.insert(o.uid, o.transform);
            }
        }
        unposed.rebuild(placements);
        unposed
    }

    /// Whether no posed occurrence is followed: the walk's placements are
    /// the ones built.
    pub(crate) fn is_empty(&self) -> bool {
        self.built.is_empty()
    }

    /// The placements a feature reads: where the occurrences are built,
    /// or `posed` (the walk's) for a feature that reads the poses and
    /// while nothing is posed.
    pub(crate) fn placements<'a>(
        &'a self,
        def: &FeatureDef,
        posed: &'a BTreeMap<OccurrenceUid, Transform>,
    ) -> &'a BTreeMap<OccurrenceUid, Transform> {
        if self.is_empty() || reads_pose(def) {
            posed
        } else {
            &self.placements
        }
    }

    /// Where `uid` is built, when it is posed and followed.
    pub(crate) fn built(&self, uid: OccurrenceUid) -> Option<Transform> {
        self.built.get(&uid).copied()
    }

    /// Follows a feature's placement changes: `before` and `after` are the
    /// walk's placements around it, `changes` what it applied (a Move with
    /// the rigid groups it takes along). A posed occurrence that only Moves
    /// moved is moved alike where it is built; one put anywhere else (a
    /// Set, a joint, a constraint, a level's carry) is built where it is
    /// put from then on.
    pub(crate) fn follow(
        &mut self,
        before: &BTreeMap<OccurrenceUid, Transform>,
        changes: &[PlacementChange],
        after: &BTreeMap<OccurrenceUid, Transform>,
    ) {
        if before == after {
            return;
        }
        self.built.retain(|uid, built| {
            let (was, now) = (before.get(uid), after.get(uid));
            if was == now {
                return true;
            }
            let (Some(was), Some(now)) = (was, now) else {
                return false;
            };
            // The Moves of it, as `recompute::place` applies them.
            let mut moved = *was;
            let mut kept = *built;
            for change in changes {
                match change {
                    PlacementChange::Move(o, by) if o == uid => {
                        moved = by.after(&moved);
                        kept = by.after(&kept);
                    }
                    PlacementChange::Set(o, _) if o == uid => return false,
                    _ => {}
                }
            }
            if moved != *now {
                return false;
            }
            *built = kept;
            true
        });
        self.rebuild(after);
    }

    /// `placements` again from the walk's.
    pub(crate) fn rebuild(&mut self, posed: &BTreeMap<OccurrenceUid, Transform>) {
        self.built.retain(|uid, _| posed.contains_key(uid));
        if self.built.is_empty() {
            self.placements.clear();
            return;
        }
        self.placements = posed.clone();
        for (uid, built) in &self.built {
            self.placements.insert(*uid, *built);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shift(x: f64) -> Transform {
        Transform::translation([x, 0.0, 0.0])
    }

    /// Joined occurrences, each held once.
    fn held(uids: &[OccurrenceUid]) -> BTreeMap<OccurrenceUid, usize> {
        uids.iter().map(|uid| (*uid, 1)).collect()
    }

    #[test]
    fn an_unjoined_occurrence_starts_where_it_is_posed_while_on() {
        let o = OccurrenceUid(1);
        let mut poses = AssemblyPoses::default();
        assert!(!poses.is_on(o));
        assert_eq!(poses.start(o), None);
        poses.set_pose(o, shift(10.0));
        assert!(poses.is_on(o));
        assert_eq!(poses.start(o), Some(shift(10.0)));
        // Off: as built, the pose kept for the next on.
        poses.set_on(o, false);
        assert_eq!(poses.start(o), None);
        assert!(poses.state(o).posed);
        poses.set_on(o, true);
        assert_eq!(poses.start(o), Some(shift(10.0)));
        assert!(poses.reset(o));
        assert_eq!(poses.start(o), None);
        assert!(poses.is_on(o));
    }

    #[test]
    fn joined_occurrences_are_on_by_default_and_a_new_joint_turns_one_on() {
        let (a, b) = (OccurrenceUid(1), OccurrenceUid(2));
        let mut poses = AssemblyPoses::default();
        poses.set_on(a, false); // the default: not kept
        assert!(poses.is_empty());
        poses.settle(held(&[b]), |_| true);
        assert!(poses.is_on(b));
        poses.set_on(b, false);
        assert_eq!(poses.shown_as_built().collect::<Vec<_>>(), vec![b]);
        // A joint added to `a`, off as an unjoined one is: on now.
        assert!(!poses.is_on(a));
        poses.settle(held(&[a, b]), |_| true);
        assert!(poses.is_on(a));
        assert!(!poses.is_on(b));
        // `b` no longer joined: off, as an unjoined one is by default.
        poses.settle(held(&[a]), |_| true);
        assert!(!poses.is_on(b));
        assert_eq!(poses.shown_as_built().count(), 0);
    }

    #[test]
    fn another_joint_on_an_occurrence_shown_as_built_turns_it_on() {
        let b = OccurrenceUid(2);
        let mut poses = AssemblyPoses::default();
        poses.settle(held(&[b]), |_| true);
        poses.set_on(b, false);
        // A recompute with the same joints: it stays off.
        poses.settle(held(&[b]), |_| true);
        assert!(!poses.is_on(b));
        // A second joint holds it now.
        poses.settle([(b, 2)].into_iter().collect(), |_| true);
        assert!(poses.is_on(b));
    }

    #[test]
    fn a_posed_occurrence_that_loses_its_joints_stays_posed() {
        let o = OccurrenceUid(4);
        let mut poses = AssemblyPoses::default();
        poses.set_pose(o, shift(2.0));
        poses.settle(held(&[o]), |_| true);
        assert!(poses.is_on(o));
        poses.settle(BTreeMap::new(), |_| true);
        assert_eq!(poses.start(o), Some(shift(2.0)));
    }

    /// A followed occurrence `o` built at x 0 and posed at x 5, beside
    /// another at x 1.
    fn followed(
        o: OccurrenceUid,
        other: OccurrenceUid,
    ) -> (Unposed, BTreeMap<OccurrenceUid, Transform>) {
        let posed: BTreeMap<OccurrenceUid, Transform> =
            [(o, shift(5.0)), (other, shift(1.0))].into_iter().collect();
        let mut unposed = Unposed::default();
        unposed.built.insert(o, Transform::IDENTITY);
        unposed.rebuild(&posed);
        (unposed, posed)
    }

    #[test]
    fn a_posed_occurrence_is_built_where_the_same_moves_take_it() {
        let (o, other) = (OccurrenceUid(1), OccurrenceUid(2));
        let (mut unposed, posed) = followed(o, other);
        assert_eq!(unposed.placements[&o], Transform::IDENTITY);
        assert_eq!(unposed.placements[&other], shift(1.0));
        // A Move of 2 along y moves both where it is posed and where it is
        // built.
        let by = Transform::translation([0.0, 2.0, 0.0]);
        let mut after = posed.clone();
        after.insert(o, by.after(&shift(5.0)));
        unposed.follow(&posed, &[PlacementChange::Move(o, by)], &after);
        assert_eq!(unposed.built(o), Some(by));
        assert_eq!(unposed.placements[&o], by);
    }

    #[test]
    fn a_posed_occurrence_put_somewhere_is_built_there() {
        let (o, other) = (OccurrenceUid(1), OccurrenceUid(2));
        // A captured position.
        let (mut unposed, posed) = followed(o, other);
        let mut after = posed.clone();
        after.insert(o, shift(9.0));
        unposed.follow(&posed, &[PlacementChange::Set(o, shift(9.0))], &after);
        assert!(unposed.is_empty());
        assert!(unposed.placements.is_empty());
        // A joint (no change of its own listed).
        let (mut unposed, posed) = followed(o, other);
        let mut after = posed.clone();
        after.insert(o, shift(7.0));
        unposed.follow(&posed, &[], &after);
        assert!(unposed.is_empty());
    }

    #[test]
    fn another_occurrence_moved_leaves_a_posed_one_built_where_it_was() {
        let (o, other) = (OccurrenceUid(1), OccurrenceUid(2));
        let (mut unposed, posed) = followed(o, other);
        let by = shift(3.0);
        let mut after = posed.clone();
        after.insert(other, by.after(&shift(1.0)));
        unposed.follow(&posed, &[PlacementChange::Move(other, by)], &after);
        assert_eq!(unposed.built(o), Some(Transform::IDENTITY));
        assert_eq!(unposed.placements[&other], shift(4.0));
    }

    #[test]
    fn poses_are_not_the_design() {
        let mut posed = AssemblyPoses::default();
        posed.set_pose(OccurrenceUid(1), shift(5.0));
        assert_eq!(posed, AssemblyPoses::default());
    }

    #[test]
    fn occurrences_that_are_gone_lose_their_poses() {
        let o = OccurrenceUid(3);
        let mut poses = AssemblyPoses::default();
        poses.set_pose(o, shift(1.0));
        poses.settle(BTreeMap::new(), |_| false);
        assert!(poses.is_empty());
    }
}
