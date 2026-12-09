// SPDX-License-Identifier: MIT
//! Maintain Source Construction Mode of a sketch offset (mitcad#3835,
//! GitHub mitcad/Mitcad#1335): the offset of a construction curve is a
//! construction curve, that of an ordinary curve an ordinary one.
//!
//! The option is stored with the offset
//! ([`SketchOffset::keep_construction`]); off (the default and every
//! offset made before it), each result is made an ordinary curve, as
//! before. On, when a result is made it takes its source's flag:
//!
//! - a result of a source curve is construction when that curve is and
//!   every curve whose offset runs on along it (`merged`, mitcad#1244) is
//!   too, from the source-to-result pairs after the chain is ordered and
//!   what vanishes is left out ([`SketchOffset::pairs`]);
//! - a corner arc (Corners: Round, or a derived offset's round join) is
//!   construction when the sources of both results it joins are.
//!
//! When the offset is made again (Edit Offset, a source change that makes
//! a curve vanish or come back), each result and corner arc that is there
//! before and after keeps the flag it had, also one changed by hand with
//! Construction; one that comes back, or a new one, takes it from its
//! sources then. A source toggled later does not change the results. The
//! other side of an offset (Two Sides, Symmetric, or one added by Edit
//! Offset) uses the option of the first.

use std::collections::BTreeMap;

use super::ConstraintUid;
use super::edit::SketchEdit;
use super::offset::SketchOffset;
use crate::ids::EntityUid;
use crate::parameters::ParamId;

/// The construction flags of an offset's results (by id) and corner arcs
/// (by the results each joins) before it is made again.
#[derive(Debug, Clone, Default)]
pub(crate) struct MadeFlags {
    results: BTreeMap<EntityUid, bool>,
    corners: BTreeMap<Vec<EntityUid>, bool>,
}

impl SketchEdit<'_> {
    fn is_construction(&self, id: EntityUid) -> bool {
        self.def.entity(id).is_some_and(|e| e.construction)
    }

    /// The results of `offset` a corner arc joins: those that share an end
    /// point with it, in id order.
    fn corner_joins(&self, offset: &SketchOffset<ParamId>, arc: EntityUid) -> Vec<EntityUid> {
        let ends = |id: EntityUid| self.def.entity(id).and_then(|e| e.kind.ends());
        let Some((s, e)) = ends(arc) else {
            return Vec::new();
        };
        let mut out: Vec<EntityUid> = offset
            .results
            .iter()
            .copied()
            .filter(|r| ends(*r).is_some_and(|(a, b)| [a, b].iter().any(|p| *p == s || *p == e)))
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The construction flags of `offset`'s results and corner arcs now.
    pub(crate) fn made_flags(&self, offset: &SketchOffset<ParamId>) -> MadeFlags {
        let results = offset
            .results
            .iter()
            .map(|r| (*r, self.is_construction(*r)))
            .collect();
        let corners = offset
            .corners
            .iter()
            .filter_map(|c| {
                let joins = self.corner_joins(offset, c.arc);
                (!joins.is_empty()).then(|| (joins, self.is_construction(c.arc)))
            })
            .collect();
        MadeFlags { results, corners }
    }

    /// Stores Maintain Source Construction Mode with the new offset `id`
    /// and, when on, gives its results and corner arcs their sources'
    /// flags.
    pub(crate) fn keep_source_construction(&mut self, id: ConstraintUid, keep: bool) {
        if !keep {
            return;
        }
        if let Some(o) = self.def.offsets.iter_mut().find(|o| o.id == id) {
            o.keep_construction = true;
        }
        self.mark_offset_construction(id, &MadeFlags::default());
    }

    /// Gives the results and corner arcs of offset `id`, when it keeps its
    /// sources' construction mode, their flags: those in `before` (made
    /// again: there before and after) as they were, the others their
    /// source curves' (see the module).
    pub(crate) fn mark_offset_construction(&mut self, id: ConstraintUid, before: &MadeFlags) {
        let Some(offset) = self.def.offsets.iter().find(|o| o.id == id).cloned() else {
            return;
        };
        if !offset.keep_construction {
            return;
        }
        let pairs = offset.pairs();
        // Whether every source curve the results come from is construction.
        let from_sources = |results: &[EntityUid]| {
            !results.is_empty()
                && results.iter().all(|r| {
                    pairs.iter().find(|(_, x)| x == r).is_some_and(|(s, _)| {
                        std::iter::once(*s)
                            .chain(
                                offset
                                    .merged
                                    .iter()
                                    .filter(|m| m.into == *s)
                                    .map(|m| m.curve),
                            )
                            .all(|c| self.is_construction(c))
                    })
                })
        };
        let mut flags: Vec<(EntityUid, bool)> = Vec::new();
        for (_, result) in &pairs {
            let flag = match before.results.get(result) {
                Some(kept) => *kept,
                None => from_sources(&[*result]),
            };
            flags.push((*result, flag));
        }
        for corner in &offset.corners {
            let joins = self.corner_joins(&offset, corner.arc);
            let flag = match before.corners.get(&joins) {
                Some(kept) if !joins.is_empty() => *kept,
                _ => from_sources(&joins),
            };
            flags.push((corner.arc, flag));
        }
        for (curve, flag) in flags {
            if let Some(e) = self.def.entity_mut(curve) {
                e.construction = flag;
            }
        }
    }

    /// Whether every curve offset `id` made (results and corner arcs) is a
    /// construction curve: it bounds no profile.
    pub(crate) fn offset_all_construction(&self, id: ConstraintUid) -> bool {
        self.def
            .offsets
            .iter()
            .find(|o| o.id == id)
            .is_some_and(|o| {
                let made = o.made();
                !made.is_empty() && made.iter().all(|c| self.is_construction(*c))
            })
    }
}
