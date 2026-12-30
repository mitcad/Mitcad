// SPDX-License-Identifier: MIT
//! How many faces the sides of a Sweep round a closed path have in an older
//! design (mitcad#7741), settled once, when the design is read.
//!
//! A path that closes at the profile ends on the other side of the profile's
//! plane than it starts, by a rounding. Before MitCad 0.97 the crossing there
//! was missed, and the sweep started where the path crosses the plane again:
//! the path was cut there, and each side of the ring was two faces. Since
//! then (mitcad#6896) it starts at the profile and each side is one face.
//! The solid is the same, but the pieces that later features leave of the
//! sides are others, and a chamfer on one of their edges finds it no more.
//! So that an older design opens as it was, its sweeps are marked
//! ([`crate::features::SweepDef::older_start`]), and the mark stays through
//! edits and saves. The file lists the marked ones at its top level
//! ([`FIELD`]), apart from the features, so that a MitCad without the list
//! still opens the design.
//!
//! A file with the list, an empty one too, says all. One without it, saved
//! last by a MitCad before 0.97, as an older design's extrusions are told
//! ([`extrude_directions::saved`]), has every sweep marked; whether a path
//! closes at the profile only the kernel sees, and where it does not the mark
//! changes nothing. In any other file no sweep is marked. Every save of a
//! design with solid sweeps writes the list, an empty one too, so that a new
//! sweep is not taken for an older one by a stamp that a program without
//! statistics keeps.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde_json::Value;

use super::{DesignStatistics, extrude_directions};
use crate::document::DocState;
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::FeatureUid;

/// The file's field that lists the marked sweeps.
pub(super) const FIELD: &str = "sweeps_with_older_start";

/// Whether the design file's object `value` was saved last by a program
/// that made such sweeps, and does not list them.
pub(super) fn saved_before(value: &Value, statistics: Option<&DesignStatistics>) -> bool {
    value.get(FIELD).is_none()
        && extrude_directions::saved(value, statistics) == extrude_directions::Saved::Before
}

/// Marks the sweeps the file listed, `listed`.
pub(super) fn take(entries: &mut [Arc<FeatureEntry>], listed: &BTreeSet<FeatureUid>) {
    for entry in entries.iter_mut().filter(|e| listed.contains(&e.uid)) {
        mark(entry);
    }
}

fn mark(entry: &mut Arc<FeatureEntry>) {
    if is_solid_sweep(entry)
        && let FeatureDef::Sweep(sweep) = &mut Arc::make_mut(entry).def
    {
        sweep.older_start = Some(true);
    }
}

/// (A surface sweep's walls start where their curves lie, then as now.)
fn is_solid_sweep(entry: &FeatureEntry) -> bool {
    matches!(&entry.def, FeatureDef::Sweep(sweep) if !sweep.surface)
}

/// Marks every sweep of a design that [`saved_before`] tells of.
pub(super) fn settle(state: &mut DocState) {
    for entry in &mut state.features {
        mark(entry);
    }
}

/// The sweeps a file lists: those marked, an empty list where the design has
/// solid sweeps but none is; None, no list, in a design without them.
pub(super) fn written(state: &DocState) -> Option<Vec<FeatureUid>> {
    let marked: Vec<FeatureUid> = state
        .features
        .iter()
        .filter(|f| matches!(&f.def, FeatureDef::Sweep(s) if s.older_start == Some(true)))
        .map(|f| f.uid)
        .collect();
    let listed = !marked.is_empty() || state.features.iter().any(|f| is_solid_sweep(f));
    listed.then_some(marked)
}
