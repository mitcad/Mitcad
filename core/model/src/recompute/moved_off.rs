// SPDX-License-Identifier: MIT
//! Constraint rows a later feature moves off (mitcad#3727).
//!
//! A constraint set places the occurrences where it is in the timeline;
//! a feature after it that places them again (a Move of occurrences, a
//! captured position) is not followed by it, so a row can hold where its
//! set is and no longer hold at the marker. The walk checks, after each
//! such feature, the rows in effect that it moved a side of: a row that
//! held where its set is and does not hold where the feature leaves the
//! occurrences is recorded with that feature (the first one after which
//! it no longer held; one after which it holds again takes the record
//! away). At the end of the recompute, the rows recorded that do not hold
//! at the marker are marked with the feature (`RowResult::moved_off_by`)
//! and warn on their set, in words, the occurrences the feature moved as
//! the warning's places. Nothing is moved back: the later feature keeps
//! its effect.
//!
//! A move along a direction the row leaves free, or one of both sides
//! together (an occurrence on the part both paths share), keeps the row
//! holding and records nothing. Joints have their own warning for an
//! occurrence placed again after them (mitcad#1745); rows brought into a
//! flexible occurrence's solve are that occurrence's.

use std::collections::{BTreeMap, BTreeSet};

use super::Recomputed;
use crate::document::DocState;
use crate::features::PlacementChange;
use crate::features::constraint_set::row_label;
use crate::ids::{FeatureUid, OccurrenceUid};
use crate::joints::{ActiveJoint, JointsState, MovedOff, relation_holds};

/// After the feature `by` placed occurrences (`changes`, with those rigid
/// groups take along): records the constraint rows it moved off, and takes
/// the record away from those it put back.
pub(super) fn check<S>(by: FeatureUid, changes: &[PlacementChange], done: &mut Recomputed<S>) {
    let moved: BTreeSet<OccurrenceUid> = changes
        .iter()
        .map(|change| match change {
            PlacementChange::Move(o, _) | PlacementChange::Set(o, _) => *o,
        })
        .collect();
    let placements = &done.placements;
    let JointsState {
        active,
        constraints,
        flexed,
        moved_off,
        ..
    } = &mut done.joints;
    for joint in active.iter() {
        let Some(row) = joint.row else {
            continue;
        };
        if !joint.under.is_empty() {
            continue;
        }
        let paths = moved_sides(joint, &moved);
        if paths.is_empty() {
            continue;
        }
        // Where its set is (the rows' results before the recompute's end).
        let held = constraints
            .get(&joint.uid)
            .and_then(|set| set.rows.get(row))
            .is_some_and(|r| r.holds);
        if !held {
            continue;
        }
        let key = (joint.uid, row);
        if relation_holds(joint, placements, flexed) {
            moved_off.remove(&key);
        } else {
            moved_off.entry(key).or_insert(MovedOff { by, paths });
        }
    }
}

/// The sides of a row that `moved` places: each side's path up to the
/// first occurrence of it after the part both paths share that is among
/// them.
fn moved_sides(joint: &ActiveJoint, moved: &BTreeSet<OccurrenceUid>) -> Vec<Vec<OccurrenceUid>> {
    let shared = joint
        .a
        .iter()
        .zip(&joint.b)
        .take_while(|(a, b)| a == b)
        .count();
    let mut paths: Vec<Vec<OccurrenceUid>> = Vec::new();
    for side in [&joint.a, &joint.b] {
        if let Some(i) = (shared..side.len()).find(|i| moved.contains(&side[*i])) {
            let path = side[..=i].to_vec();
            if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    paths
}

/// At the end of the recompute, after the rows' results were taken where
/// the occurrences are at the marker: marks the rows recorded that do not
/// hold there with the feature that moved them off, and adds a warning
/// for each to its set's result.
pub(super) fn warn<S>(state: &DocState, done: &mut Recomputed<S>) {
    if done.joints.moved_off.is_empty() {
        return;
    }
    let assembly = &state.assembly;
    let mut warnings: BTreeMap<FeatureUid, Vec<String>> = BTreeMap::new();
    let JointsState {
        constraints,
        moved_off,
        ..
    } = &mut done.joints;
    for ((uid, i), off) in moved_off.iter() {
        let Some(row) = constraints
            .get_mut(uid)
            .and_then(|set| set.rows.get_mut(*i))
        else {
            continue;
        };
        if row.holds {
            continue;
        }
        row.moved_off_by = Some(off.by);
        let (Some(set), Some(by)) = (state.entry(*uid), state.entry(off.by)) else {
            continue;
        };
        let label = row_label(*i, row.kind);
        let message = format!(
            "{label} no longer holds: {}, later in the timeline, moves a component it \
             constrains, and a constraint does not follow the moves after it",
            by.name
        );
        let names: Vec<String> = off.paths.iter().map(|p| assembly.path_name(p)).collect();
        let detail = format!(
            "{} {label} no longer holds: {}, later in the timeline, moves {}",
            set.name,
            by.name,
            crate::joints::listed(&names)
        );
        let places = off
            .paths
            .iter()
            .filter_map(|p| crate::joints::occurrence_place(assembly, set.component, p));
        warnings
            .entry(*uid)
            .or_default()
            .push(crate::notice::said_at(message, detail, places));
    }
    for result in &mut done.results {
        if !result.status.is_ok() {
            continue;
        }
        let Some(added) = warnings.remove(&result.uid) else {
            continue;
        };
        let mut all = result.warnings().to_vec();
        for warning in added {
            if !all.contains(&warning) {
                all.push(warning);
            }
        }
        result.applied_warnings = Some(all);
    }
}
