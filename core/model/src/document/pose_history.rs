// SPDX-License-Identifier: MIT
//! The history of the poses that drags gave (mitcad#7378, GitHub
//! mitcad/Mitcad#2013): the last drags of components that no joint holds,
//! taken back and made again one by one.
//!
//! A pose is no step of the design's undo ([`super::assembly_poses`]): it
//! adds no feature, no file keeps it and [`Document::undo_depth`] does not
//! count it. Its drags have a history of their own beside the design's.
//! Each step knows how many of the design's steps were made before it
//! (`beside`), so that whoever offers one Undo for both takes the newest
//! first: [`Document::pose_undo_step`] gives a pose's step only while no
//! step of the design came after it, else None, and Undo is the design's.
//! Redo is the same the other way.
//!
//! A step keeps each occurrence's Assembly Pose before and after the drag,
//! not the way it went: taking it back gives exactly what was there. An
//! occurrence that anything else posed since (Reset Pose, Pose Component,
//! its Assembly Pose turned off), that a joint holds now, or that is gone,
//! is left as it is; a step with none left to move is passed over. So no
//! step ever moves a component from where the user did not leave it.
//!
//! A drag drops the poses' own Redo and leaves the design's: posing a
//! component for a look loses no undone edit. A step of the design drops
//! both.
//!
//! What a step of the design itself does to the poses (a component deleted
//! with its pose, a drag along joints that takes the pose it started from
//! into the design) goes back and forth with that step ([`KeptChange`]);
//! every other pose stays as it is through Undo and Redo.

use std::collections::BTreeSet;

use super::{Document, ModelError, invalid};
use crate::assembly::Assembly;
use crate::assembly_pose::{KeptPose, PoseEntry};
use crate::ids::OccurrenceUid;
use crate::kernel::Kernel;
use crate::transform::Transform;

/// A drag that moves by less than this moved nothing (mm, and the entries
/// of the rotation).
const STILL_MM: f64 = 1e-4;
const STILL_TURN: f64 = 1e-7;

/// Whether `a` and `b` are the same place, to well below what is seen.
pub(super) fn same_place(a: &Transform, b: &Transform) -> bool {
    (0..3).all(|r| {
        (a.translation[r] - b.translation[r]).abs() <= STILL_MM
            && (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() <= STILL_TURN)
    })
}

/// An occurrence's Assembly Pose before and after a drag.
#[derive(Debug, Clone, Copy)]
struct PoseChange {
    uid: OccurrenceUid,
    before: PoseEntry,
    after: PoseEntry,
}

/// One drag: every occurrence it posed.
#[derive(Debug, Clone)]
struct PoseStep {
    /// No other step of the document had it.
    id: u64,
    /// The design's undo steps (on the redo side, its redo steps) that are
    /// older than this one.
    beside: usize,
    /// The edit in place it was made in (mitcad#2321), by the revision the
    /// mode began at.
    in_place: Option<u64>,
    changes: Vec<PoseChange>,
}

/// The drags that can be taken back and those taken back, the newest last.
#[derive(Debug, Clone, Default)]
pub(super) struct PoseHistory {
    undo: Vec<PoseStep>,
    redo: Vec<PoseStep>,
    last_id: u64,
}

/// The drags taken back, set aside with the design's Redo
/// ([`Document::set_redo_aside`]).
#[derive(Default)]
pub(super) struct PosesAside(Vec<PoseStep>);

impl PoseHistory {
    /// The design gets a new step on its first `depth` ones: the drags so
    /// far are older, and none is made again.
    pub(super) fn design_step(&mut self, depth: usize) {
        older_than(&mut self.undo, depth);
        self.redo.clear();
    }

    /// The design's step goes to the other side (`to_redo`), on the
    /// `depth` ones there: the drags there are older.
    pub(super) fn design_step_moved(&mut self, to_redo: bool, depth: usize) {
        older_than(
            if to_redo {
                &mut self.redo
            } else {
                &mut self.undo
            },
            depth,
        );
    }

    /// The history as it was at a checkpoint; the numbers given since are
    /// not given again.
    pub(super) fn go_back_to(&mut self, kept: Self) {
        let last_id = self.last_id.max(kept.last_id);
        *self = Self { last_id, ..kept };
    }

    pub(super) fn take_redo(&mut self) -> PosesAside {
        PosesAside(std::mem::take(&mut self.redo))
    }

    pub(super) fn put_redo_back(&mut self, aside: PosesAside) {
        self.redo = aside.0;
    }
}

/// Steps that stood beside more of the design's than the `depth` there are
/// (some were merged, or taken back out of turn) stand beside those: the
/// step that comes next is newer.
fn older_than(steps: &mut [PoseStep], depth: usize) {
    for step in steps {
        step.beside = step.beside.min(depth);
    }
}

/// What a step of the design did to an occurrence's pose, as the poses
/// keep it.
#[derive(Debug, Clone)]
pub(crate) struct KeptChange {
    uid: OccurrenceUid,
    before: KeptPose,
    after: KeptPose,
}

/// What going from `before` to `after` does to the poses: an occurrence
/// that is gone has none.
pub(super) fn kept_changes(before: &Assembly, after: &Assembly) -> Vec<KeptChange> {
    let uids: BTreeSet<OccurrenceUid> = before.poses.kept().chain(after.poses.kept()).collect();
    let kept = |a: &Assembly, uid| {
        if a.occurrence(uid).is_some() {
            a.poses.kept_of(uid)
        } else {
            KeptPose::default()
        }
    };
    uids.into_iter()
        .filter_map(|uid| {
            let (before, after) = (kept(before, uid), kept(after, uid));
            (before != after).then_some(KeptChange { uid, before, after })
        })
        .collect()
}

/// Puts back what the step did, where nothing changed the pose since.
pub(super) fn take_back_kept(poses: &mut crate::assembly_pose::AssemblyPoses, did: &[KeptChange]) {
    for change in did {
        if poses.kept_of(change.uid) == change.after {
            poses.put_kept(change.uid, change.before);
        }
    }
}

/// What steps made one did, the oldest first.
pub(super) fn joined_changes(steps: impl Iterator<Item = KeptChange>) -> Vec<KeptChange> {
    let mut joined: Vec<KeptChange> = Vec::new();
    for change in steps {
        match joined.iter_mut().find(|c| c.uid == change.uid) {
            Some(first) => first.after = change.after,
            None => joined.push(change),
        }
    }
    joined.retain(|c| c.before != c.after);
    joined
}

/// A drag taken back or made again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseStepTaken {
    /// The step's number ([`Document::pose_undo_step`]).
    pub step: u64,
    /// The occurrences it moved.
    pub occurrences: Vec<OccurrenceUid>,
    /// `Pose Arm:1, Cover:1`.
    pub label: String,
}

impl<K: Kernel> Document<K> {
    /// Poses the occurrences the paths end in by the one motion `by` (a
    /// rotation and a translation in the design's coordinates), each from
    /// where it is shown, as [`Document::pose_occurrence`] poses one: a
    /// drag's release (mitcad#7378), one step of the poses' history. All or
    /// none are posed. One inside another of them moves with that one.
    /// Returns the step's number; None, and nothing posed, for a motion
    /// that moves nothing.
    pub fn pose_occurrences(
        &mut self,
        paths: &[Vec<OccurrenceUid>],
        by: &Transform,
    ) -> Result<Option<u64>, ModelError> {
        let mut starts: Vec<(OccurrenceUid, Transform)> = Vec::new();
        for path in paths {
            let carried = paths
                .iter()
                .any(|outer| outer.len() < path.len() && path.starts_with(outer));
            let start = self.posed_start(path, by)?;
            let uid = *path.last().expect("a path with a start");
            if !carried && !starts.iter().any(|(o, _)| *o == uid) {
                starts.push((uid, start));
            }
        }
        if starts.is_empty() {
            return Err(invalid("pick a component to pose"));
        }
        if same_place(by, &Transform::IDENTITY) {
            return Ok(None);
        }
        let before: Vec<PoseEntry> = starts
            .iter()
            .map(|(uid, _)| self.state.assembly.poses.entry(*uid))
            .collect();
        self.repose(|poses| {
            for (uid, start) in &starts {
                poses.set_pose(*uid, *start);
            }
        })?;
        let poses = &self.state.assembly.poses;
        let changes = starts
            .iter()
            .zip(before)
            .map(|((uid, _), before)| PoseChange {
                uid: *uid,
                before,
                after: poses.entry(*uid),
            })
            .collect();
        let in_place = self.in_place_began();
        let depth = self.undo.len();
        let history = &mut self.pose_history;
        history.last_id += 1;
        let id = history.last_id;
        older_than(&mut history.undo, depth);
        history.undo.push(PoseStep {
            id,
            beside: depth,
            in_place,
            changes,
        });
        history.redo.clear();
        Ok(Some(id))
    }

    /// The number of the drag that Undo takes back next; None when a step
    /// of the design is newer, or no drag is left to take back.
    pub fn pose_undo_step(&self) -> Option<u64> {
        self.next_pose(true).map(|at| self.pose_history.undo[at].id)
    }

    /// The number of the drag that Redo makes again next; None when a step
    /// of the design comes first, or there is none.
    pub fn pose_redo_step(&self) -> Option<u64> {
        self.next_pose(false)
            .map(|at| self.pose_history.redo[at].id)
    }

    /// Takes the drag [`Document::pose_undo_step`] names back: each of its
    /// occurrences posed as it was before it, or not posed. None when there
    /// is none. A cancelled recompute changes nothing.
    pub fn undo_pose(&mut self) -> Result<Option<PoseStepTaken>, ModelError> {
        self.step_pose(true)
    }

    /// Makes the drag [`Document::pose_redo_step`] names again.
    pub fn redo_pose(&mut self) -> Result<Option<PoseStepTaken>, ModelError> {
        self.step_pose(false)
    }

    /// Takes the drag `step` back (the button of the warning after it): as
    /// [`Document::undo_pose`] when it is the one Undo takes next, else out
    /// of turn, its step gone from the history. None when nothing of it is
    /// left to take back.
    pub fn take_back_pose(&mut self, step: u64) -> Result<Option<PoseStepTaken>, ModelError> {
        if self.pose_undo_step() == Some(step) {
            return self.undo_pose();
        }
        let Some(at) = self.pose_history.undo.iter().position(|s| s.id == step) else {
            return Ok(None);
        };
        let changes = self.changes_left(&self.pose_history.undo[at], true);
        if changes.is_empty() {
            return Ok(None);
        }
        self.repose_step(&changes, true)?;
        self.pose_history.undo.remove(at);
        Ok(Some(self.taken(step, &changes)))
    }

    fn step_pose(&mut self, back: bool) -> Result<Option<PoseStepTaken>, ModelError> {
        let Some(at) = self.next_pose(back) else {
            return Ok(None);
        };
        let step = self.pose_steps(back)[at].clone();
        let changes = self.changes_left(&step, back);
        self.repose_step(&changes, back)?;
        let taken = self.taken(step.id, &changes);
        let beside = if back {
            self.redo.len()
        } else {
            self.undo.len()
        };
        let history = &mut self.pose_history;
        let (from, to) = if back {
            (&mut history.undo, &mut history.redo)
        } else {
            (&mut history.redo, &mut history.undo)
        };
        // The step, and those passed over that had nothing left to move.
        from.truncate(at);
        older_than(to, beside);
        to.push(PoseStep {
            beside,
            changes,
            ..step
        });
        Ok(Some(taken))
    }

    fn pose_steps(&self, back: bool) -> &[PoseStep] {
        if back {
            &self.pose_history.undo
        } else {
            &self.pose_history.redo
        }
    }

    /// The place of the drag that is next on its side: newer than the
    /// design's steps there, and with something left to move. While the
    /// design is edited in place only one made in the mode, as the design's
    /// own steps (mitcad#2321).
    fn next_pose(&self, back: bool) -> Option<usize> {
        let design = if back {
            self.undo.len()
        } else {
            self.redo.len()
        };
        let (at, step) = self
            .pose_steps(back)
            .iter()
            .enumerate()
            .rev()
            .take_while(|(_, step)| step.beside >= design)
            .find(|(_, step)| !self.changes_left(step, back).is_empty())?;
        let mode = self.in_place_began();
        (mode.is_none() || step.in_place == mode).then_some(at)
    }

    /// Those of a step's occurrences that are as the step left them.
    fn changes_left(&self, step: &PoseStep, back: bool) -> Vec<PoseChange> {
        step.changes
            .iter()
            .filter(|c| {
                let left = if back { c.after } else { c.before };
                self.state.assembly.poses.entry(c.uid) == left
                    && self.pose_target(c.uid).is_ok()
                    && self.check_posable(c.uid).is_ok()
            })
            .copied()
            .collect()
    }

    fn repose_step(&mut self, changes: &[PoseChange], back: bool) -> Result<(), ModelError> {
        self.repose(|poses| {
            for c in changes {
                poses.put(c.uid, if back { c.before } else { c.after });
            }
        })
    }

    fn taken(&self, step: u64, changes: &[PoseChange]) -> PoseStepTaken {
        let occurrences: Vec<OccurrenceUid> = changes.iter().map(|c| c.uid).collect();
        let names: Vec<String> = occurrences
            .iter()
            .map(|uid| self.state.assembly.occurrence_name(*uid))
            .collect();
        PoseStepTaken {
            step,
            label: format!("Pose {}", names.join(", ")),
            occurrences,
        }
    }

    /// The revision the edit in place began at, while the design is edited
    /// so.
    fn in_place_began(&self) -> Option<u64> {
        self.in_place_mode().map(|mode| mode.revision)
    }
}
