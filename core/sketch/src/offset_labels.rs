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
//!
//! A derived offset (of a chain with an ellipse, an elliptical arc or a
//! spline, or of another derived offset's curves) has no dimension: the
//! solve does not know its curves. Its label comes from its record
//! ([`derived_labels`], mitcad#7206, GitHub mitcad/Mitcad#2005): the source,
//! the copy and the offset's parameter, with where it stands across the gap.
//! It is named by the offset itself, and a value set on that name is the
//! offset's distance as well. Nothing is stored and no dimension is made.

use std::collections::{BTreeMap, BTreeSet};

use super::def::SketchDef;
use super::geometry::{Curve2, P2, add, dist, norm, perp, scale};
use super::offset::{SketchOffset, constraints_of};
use super::solve::Solved;
use super::{ConstraintUid, DimensionKind, EntityIndex};
use crate::ids::EntityUid;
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
pub(crate) fn group_of(
    offset: &SketchOffset<ParamId>,
    offsets: &[SketchOffset<ParamId>],
) -> ConstraintUid {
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

/// The offset whose distance `id` shows: the offset of a distance dimension
/// ([`offset_labels`]), or the derived offset `id` names itself, whose label
/// is no dimension ([`derived_labels`]).
pub fn offset_of_label(def: &SketchDef, id: ConstraintUid) -> Option<ConstraintUid> {
    offset_labels(def).get(&id).map(|l| l.offset).or_else(|| {
        def.offsets
            .iter()
            .find(|o| o.id == id && o.derived)
            .map(|o| o.id)
    })
}

/// The label of a derived offset's distance (mitcad#7206): from a source
/// curve straight across the gap to that curve's copy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DerivedLabel {
    /// The offset whose distance it shows, as [`OffsetLabel::offset`]: of a
    /// Symmetric pair the one with the lower id.
    pub offset: ConstraintUid,
    /// The offset's parameter, whose value it shows.
    pub distance: ParamId,
    /// The source curve it starts on and the copy it ends on.
    pub source: EntityUid,
    pub copy: EntityUid,
    pub from: P2,
    pub to: P2,
}

/// Where along a source curve the labels of derived offsets stand, as
/// shares of its parameter range: the first label at the middle, the ones
/// after it beside that. Offsets of one curve, and offsets of their copies,
/// lie side by side: all at the middle, their values would cover each other.
const PLACES: [f64; 5] = [0.5, 0.625, 0.375, 0.75, 0.25];

/// Where the offset of `source` at the share `place` of its range is on
/// `copy`, by the signed distance `left` along the source's left normal, and
/// the source point it belongs to. Where the copy is trimmed short of there,
/// the nearest place it does reach.
fn across(source: &Curve2, copy: &Curve2, left: f64, place: f64) -> (P2, P2) {
    let (lo, hi) = source.domain();
    let [from, along, _] = source.eval(lo + (hi - lo) * place);
    let normal = scale(perp(along), 1.0 / norm(along).max(1e-300));
    let exact = add(from, scale(normal, left));
    let to = copy.point(copy.closest(exact).0);
    // The copy is within the offset's tolerance of the exact offset.
    if dist(to, exact) <= 10.0 * super::offset::TOLERANCE {
        return (from, to);
    }
    (source.point(source.closest(to).0), to)
}

/// The labels of the derived offsets of `def`, one per distance (a
/// Symmetric pair one, Two Sides two), in the offsets' order. `solved` is
/// the sketch's solution, which has the curves of both the sources and the
/// copies; `value` gives a parameter's value. An offset without them has
/// none.
pub fn derived_labels(
    def: &SketchDef,
    solved: &Solved,
    value: &dyn Fn(ParamId) -> Option<f64>,
) -> Vec<DerivedLabel> {
    if !def.offsets.iter().any(|o| o.derived) {
        return Vec::new();
    }
    let index = EntityIndex::new(&def.entities);
    // The curve of the sketch each copy goes back to, through every offset
    // between them, and the labels on each such curve so far.
    let mut roots: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
    let mut placed: BTreeMap<EntityUid, usize> = BTreeMap::new();
    let mut out = Vec::new();
    for offset in def.offsets.iter().filter(|o| o.derived) {
        let pairs = offset.pairs();
        for (source, copy) in &pairs {
            let root = roots.get(source).copied().unwrap_or(*source);
            roots.insert(*copy, root);
        }
        // A Symmetric pair's label is the first side's.
        if group_of(offset, &def.offsets) != offset.id {
            continue;
        }
        let Some(distance) = value(offset.distance) else {
            continue;
        };
        let forward = offset.directions(&index);
        let found = pairs.into_iter().find_map(|(source, copy)| {
            let at = offset.curves.iter().position(|c| *c == source)?;
            let runs = forward.get(at).copied().unwrap_or(true);
            Some((
                (source, solved.curves.get(&source)?),
                (copy, solved.curves.get(&copy)?),
                if offset.left == runs {
                    distance
                } else {
                    -distance
                },
            ))
        });
        let Some(((source, source_curve), (copy, copy_curve), left)) = found else {
            continue;
        };
        let root = roots.get(&source).copied().unwrap_or(source);
        let nth = placed.entry(root).or_insert(0);
        let (from, to) = across(source_curve, copy_curve, left, PLACES[*nth % PLACES.len()]);
        *nth += 1;
        out.push(DerivedLabel {
            offset: offset.id,
            distance: offset.distance,
            source,
            copy,
            from,
            to,
        });
    }
    out
}
