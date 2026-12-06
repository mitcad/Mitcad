// SPDX-License-Identifier: MIT
//! One sketch dimension label per independent exact-offset distance
//! (mitcad#3468, GitHub mitcad/Mitcad#1179).
//!
//! An exact offset holds its distance with a dimension of its own between
//! each source line and its offset (a `line_distance`) and along a
//! construction line across the gap at each arc or circle (a `length` on
//! one of the offset's helpers), all bound to the offset's parameter
//! (`SketchEdit::offset_with`). The solve needs them; a person
//! needs one label of the distance, not one per curve. These dimensions are
//! the offset's distance dimensions here: those [`constraints_of`] counts
//! as the offset's own whose value is the offset's parameter. A Symmetric
//! pair (both sides on one parameter) has one distance, Two Sides two (one
//! per side), every other offset one. Dimensions the user added are never
//! among them, also not when they use the same parameter or expression, and
//! neither are separate offsets with the same expression.
//!
//! The definition keeps every dimension, the solve its equations and the
//! parameter its binding: only which of them a view draws follows from
//! here. A value set on any of them is the offset's distance
//! (`SketchEdit::set_dimension` edits the offset, as Edit Offset does).

use std::collections::{BTreeMap, BTreeSet};

use super::def::SketchDef;
use super::offset::{SketchOffset, constraints_of};
use super::{ConstraintUid, DimensionKind};
use crate::parameters::ParamId;

/// Where a dimension stands among those that show one offset distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffsetLabel {
    /// The offset whose distance it shows: the offset itself, of a
    /// Symmetric pair the one with the lower id (editing either edits
    /// both).
    pub offset: ConstraintUid,
    /// Its place in the order a view takes the label in: 0 is the label, a
    /// later one is drawn only when those before it cannot be drawn. Of a
    /// Symmetric pair the first side's come first; on each side the line
    /// distances, then the lengths across arcs, each in the order they
    /// were made.
    pub rank: usize,
}

/// The offset whose distance `offset` shares (its group's key): the lower
/// id of a Symmetric pair on one parameter, else its own.
fn group_of(offset: &SketchOffset<ParamId>, offsets: &[SketchOffset<ParamId>]) -> ConstraintUid {
    let Some(pair) = offset.pair.filter(|_| offset.symmetric) else {
        return offset.id;
    };
    let linked = offsets.iter().any(|o| {
        o.id == pair && o.pair == Some(offset.id) && o.symmetric && o.distance == offset.distance
    });
    if linked {
        offset.id.min(pair)
    } else {
        offset.id
    }
}

/// The distance dimensions of every offset of `def` ([module
/// docs](self)), each with its offset distance and its rank there.
pub fn offset_labels(def: &SketchDef) -> BTreeMap<ConstraintUid, OffsetLabel> {
    // Per distance: (the pair's second side, a length, the dimension).
    let mut groups: BTreeMap<ConstraintUid, Vec<(bool, bool, ConstraintUid)>> = BTreeMap::new();
    let mut taken: BTreeSet<ConstraintUid> = BTreeSet::new();
    for offset in &def.offsets {
        let group = group_of(offset, &def.offsets);
        let held = constraints_of(offset, &def.entities, &def.constraints, &def.dimensions);
        for d in &def.dimensions {
            if !held.contains(&d.id) || d.value != Some(offset.distance) || taken.contains(&d.id) {
                continue;
            }
            let length = match d.kind {
                DimensionKind::LineDistance { .. } => false,
                DimensionKind::Length { .. } => true,
                _ => continue,
            };
            taken.insert(d.id);
            groups
                .entry(group)
                .or_default()
                .push((offset.id != group, length, d.id));
        }
    }
    let mut out = BTreeMap::new();
    for (offset, mut members) in groups {
        members.sort();
        for (rank, (_, _, id)) in members.into_iter().enumerate() {
            out.insert(id, OffsetLabel { offset, rank });
        }
    }
    out
}

/// The offset whose distance dimension `dimension` is, if it is one
/// ([`offset_labels`]).
pub fn offset_of_label(def: &SketchDef, dimension: ConstraintUid) -> Option<ConstraintUid> {
    offset_labels(def).get(&dimension).map(|l| l.offset)
}
