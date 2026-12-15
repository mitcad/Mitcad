// SPDX-License-Identifier: MIT
//! Project Sketch Again (mitcad#4678, GitHub mitcad/Mitcad#1615): the
//! sketch's side of bringing a whole sketch's projection up to date. A
//! whole sketch projected is one linked projection per curve of it
//! ([`crate::SketchEntityRef`]); the document finds which of them still
//! have their curve in the sketch (or, for another earlier sketch picked in
//! its place, which of its curves takes their place: [`match_projections`]),
//! and here
//!
//! - a projection whose curve is there but which no longer follows it, or
//!   whose source becomes another sketch's curve, is projected anew from
//!   that curve as Project Again projects one
//!   ([`SketchEdit::project_onto`]): its ids, constraints and dimensions
//!   kept where they map;
//! - a projection whose curve is gone is taken out
//!   ([`SketchEdit::drop_projections`]): its entities go, those something
//!   still needs (a constraint, a dimension, a curve of the user's ending
//!   on its point) stay as construction references, as Project Again keeps
//!   them, and the result says what holds them.

use std::collections::{BTreeMap, BTreeSet};

use super::again::{Plan, ProjectedAgain};
use super::def::SketchDef;
use super::edit::SketchEdit;
use super::project::{self, Projected, ProjectionFollow};
use super::{Entity, ProjectionSource};
use crate::ids::EntityUid;

impl SketchEdit<'_> {
    /// The linked projection at `k` (its index in the definition's
    /// `projections`) projected anew from `current`, its source's curves
    /// projected onto the sketch's plane, with `source` as its source: as
    /// [`SketchEdit::project_again`] projects one, the constraints and
    /// dimensions on its old entities carried over to the new ones where
    /// they map, and a new entity that takes an old one's place taking its
    /// id. Fails for a projection the sketch does not have.
    pub fn project_onto(
        &mut self,
        k: usize,
        source: ProjectionSource,
        current: Vec<Projected>,
    ) -> Result<ProjectedAgain, String> {
        if k >= self.def.projections.len() {
            return Err(crate::said(
                "the sketch has no such projection",
                format!("the sketch has no projection {k}"),
            ));
        }
        self.def.projections[k].source = source;
        let report = ProjectionFollow {
            projection: k,
            current,
            ..ProjectionFollow::default()
        };
        self.project_one_again(k, &report)
    }

    /// The linked projections at `projections` (indices in the
    /// definition's `projections`) taken out: their entities go, except
    /// points another projection shares and those something still needs,
    /// which stay as construction references (what Project Again does with
    /// old entities that find no new one, [`ProjectedAgain::kept`]). In the
    /// order given.
    pub fn drop_projections(
        &mut self,
        projections: &[usize],
    ) -> Result<Vec<ProjectedAgain>, String> {
        if let Some(k) = projections
            .iter()
            .find(|k| **k >= self.def.projections.len())
        {
            return Err(crate::said(
                "the sketch has no such projection",
                format!("the sketch has no projection {k}"),
            ));
        }
        // From the last record to the first: projected again onto nothing, a
        // record is left without entities, and taking out its old entities
        // takes out the record too (`drop_entities`); one whose old entities
        // all stay as references is still there and goes here. Either way
        // only the records after it move, so the indices still to come hold.
        let mut order: Vec<usize> = projections.to_vec();
        order.sort_unstable();
        order.dedup();
        let mut done: BTreeMap<usize, ProjectedAgain> = BTreeMap::new();
        for k in order.into_iter().rev() {
            let report = ProjectionFollow {
                projection: k,
                ..ProjectionFollow::default()
            };
            let count = self.def.projections.len();
            let again = self.project_one_again(k, &report)?;
            if self.def.projections.len() == count {
                self.def.projections.remove(k);
            }
            done.insert(k, again);
        }
        Ok(projections
            .iter()
            .filter_map(|k| done.get(k).cloned())
            .collect())
    }
}

/// Which curve of another sketch takes the place of each of the linked
/// projections `old` (indices in `def`'s `projections`, each a projection
/// of one curve of a sketch), the other sketch's curves given as `new`
/// (each projected onto the sketch's plane): the old outline is laid over
/// the new one and each old curve goes to the new curve that covers the
/// most of it, as Project Again maps them. A projection goes to a curve
/// only when all its curves go to that one curve and no other projection
/// goes to it too; None for one that cannot be mapped for sure (no curve,
/// or a curve two projections would share).
pub fn match_projections(
    def: &SketchDef,
    old: &[usize],
    new: &[Vec<Projected>],
) -> Vec<Option<usize>> {
    let listed = |k: usize| -> Vec<EntityUid> {
        def.projections
            .get(k)
            .map(|p| p.entities.iter().map(|r| r.uid()).collect())
            .unwrap_or_default()
    };
    let own: BTreeSet<EntityUid> = old
        .iter()
        .flat_map(|k| listed(*k))
        .filter(|id| def.entity(*id).is_some())
        .collect();
    // The new curves, each knowing which of the other sketch's curves it is
    // of.
    let mut next = project::FRESH;
    let mut fresh: Vec<Entity> = Vec::new();
    let mut owner: BTreeMap<EntityUid, usize> = BTreeMap::new();
    for (i, curves) in new.iter().enumerate() {
        let made = project::entities(curves, &mut || {
            next += 1;
            EntityUid(next)
        });
        for e in &made {
            owner.insert(e.id, i);
        }
        fresh.extend(made);
    }
    let plan = Plan::new(&def.entities, &own, &fresh);
    let mut found: Vec<Option<usize>> = old
        .iter()
        .map(|k| {
            let curves: Vec<EntityUid> = listed(*k)
                .into_iter()
                .filter(|id| def.entity(*id).is_some_and(|e| !e.is_point()))
                .collect();
            if curves.is_empty() {
                return None;
            }
            let mut targets: BTreeSet<usize> = BTreeSet::new();
            for c in &curves {
                let to = plan.curve_to.get(c).and_then(|n| owner.get(n))?;
                targets.insert(*to);
            }
            if targets.len() == 1 {
                targets.into_iter().next()
            } else {
                None
            }
        })
        .collect();
    // A curve two projections would go to is sure for neither.
    let mut taken: BTreeMap<usize, usize> = BTreeMap::new();
    for i in found.iter().flatten() {
        *taken.entry(*i).or_default() += 1;
    }
    for slot in &mut found {
        if slot.is_some_and(|i| taken.get(&i).copied().unwrap_or(0) > 1) {
            *slot = None;
        }
    }
    found
}
