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
//! The poses are not part of the design: no file keeps them, no undo step
//! takes them back, and two states that differ only in them are the same
//! design ([`AssemblyPoses`] compares equal to any other). They are kept in
//! the assembly so that a recompute starts each posed occurrence where it
//! is posed (`recompute.rs`): every query, pick and preview then sees the
//! occurrence where the view shows it. Joints and constraints placed after
//! that move it as they always do: the pose is only where they start from
//! (where a free motion of theirs stays), never a limit of theirs.

use std::collections::{BTreeMap, BTreeSet};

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
