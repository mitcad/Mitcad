// SPDX-License-Identifier: MIT
//! Offset's joins through the sketch's own Coincident constraints
//! (mitcad#3832, GitHub mitcad/Mitcad#1336).
//!
//! A Coincident between two curve ends usually merges them into one point
//! ([`crate::edit::SketchEdit::coincident_merge`]). Where a point may not be
//! merged (a linked projection's end, a pattern's or a block's point, one a
//! derived offset computes, or two fixed points) the constraint stays and
//! the curves keep a point each. Offset orders its curves by their shared
//! ends ([`crate::OffsetPointAliases`]); these joins make such an end and
//! the other end its active Coincident holds one end for Offset, while the
//! points and the projection keep their ids. Ends that only lie at the same
//! place, or that an inactive Coincident names, stay apart.

use std::collections::{BTreeMap, BTreeSet};

use crate::def::SketchDef;
use crate::ids::EntityUid;
use crate::{ConstraintKind, OffsetPointAliases, Ref};

/// `aliases` (the joins linked projections share through their sources)
/// with the joins of the sketch's active point-to-point Coincident
/// constraints between ends of different curves added: every point of a
/// joined group names the group's representative, the lowest id of the
/// groups it joined.
pub fn with_coincident_joins(
    def: &SketchDef,
    mut aliases: OffsetPointAliases,
) -> OffsetPointAliases {
    // The curves that end at each point.
    let mut ends: BTreeMap<EntityUid, BTreeSet<EntityUid>> = BTreeMap::new();
    for entity in &def.entities {
        if let Some((start, end)) = entity.kind.ends() {
            ends.entry(start).or_default().insert(entity.id);
            ends.entry(end).or_default().insert(entity.id);
        }
    }
    let joined = def.constraints.iter().filter(|c| c.active).filter_map(|c| {
        let ConstraintKind::Coincident {
            point: Ref::Point(a),
            entity: Ref::Point(b),
        } = c.kind
        else {
            return None;
        };
        // Both ends of curves, and not the two ends of one curve.
        match (ends.get(&a), ends.get(&b)) {
            (Some(at_a), Some(at_b)) if a != b && at_a.is_disjoint(at_b) => Some((a, b)),
            _ => None,
        }
    });
    let mut changed = false;
    for (a, b) in joined.collect::<Vec<_>>() {
        let (ra, rb) = (representative(&aliases, a), representative(&aliases, b));
        if ra != rb {
            aliases.insert(ra.max(rb), ra.min(rb));
            changed = true;
        }
    }
    if !changed {
        return aliases;
    }
    // Each point names its representative directly.
    aliases
        .keys()
        .map(|p| (*p, representative(&aliases, *p)))
        .filter(|(p, r)| p != r)
        .collect()
}

/// The point a group of joined points is known by.
fn representative(aliases: &OffsetPointAliases, mut point: EntityUid) -> EntityUid {
    while let Some(&next) = aliases.get(&point) {
        if next == point {
            break;
        }
        point = next;
    }
    point
}
