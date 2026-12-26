// SPDX-License-Identifier: MIT
//! Points that become one: a curve end that Extend brings to an existing
//! point joins it (mitcad#259), as does a Trim cut end on one (mitcad#1191),
//! and a Coincident constraint between the ends of two curves merges them
//! (mitcad#260), so that the curves share a point as curves drawn from the
//! same point do. Offset and the chain selection join curves only through
//! shared points.
//!
//! [`SketchEdit::merge_points`] moves everything that refers to one point
//! (curve ends, constraints, dimensions, text frames) to the other, drops
//! the constraints and dimensions that then say nothing, and removes the
//! point. The repairs (`repair.rs`, `cleanup.rs`) make points one the same
//! way ([`SketchEdit::unite_points`], mitcad#6467), where a pattern's
//! centre may become the joined point. Points the model makes again or
//! moves itself are never merged away by `merge_points`: projected points
//! (they follow their source), points a derived offset computes, the points
//! of patterns (originals, copies and centres) and the points of sketch
//! block instances. A joint is separated again by `separate.rs`
//! (mitcad#5551).

use std::collections::{BTreeMap, BTreeSet};

use super::cleanup::remap_dimension;
use super::def::SketchDef;
use super::edit::SketchEdit;
use super::geometry::{P2, dist};
use super::modify::remap;
use super::offset::derived_entities;
use super::pattern::{PatternKind, SketchPattern};
use super::{ConstraintKind, ConstraintUid, EntityIndex, Ref};
use crate::ids::EntityUid;
use crate::spline_handles::HandleRef;

impl SketchEdit<'_> {
    /// Merges the point `drop` into `keep`: curve ends, constraints,
    /// dimensions and text frames on `drop` refer to `keep`, which is fixed
    /// when either was; the constraints on `keep` that then say nothing (a
    /// point at itself, a point on a curve it ends, the same constraint
    /// twice) and the dimensions between the two go, and `drop` is
    /// removed. Positions are not changed: the next solve places `keep`.
    /// Refused for a point the model makes or moves itself (see the module
    /// documentation).
    pub fn merge_points(&mut self, keep: EntityUid, drop: EntityUid) -> Result<(), String> {
        if keep == drop {
            return Err(format!("p{} cannot be merged with itself", keep.0));
        }
        self.at(keep)?;
        self.at(drop)?;
        if !self.mergeable_point(drop) {
            return Err(format!(
                "p{} is projected, computed by an offset or part of a pattern: it cannot be \
                 merged into another point",
                drop.0
            ));
        }
        self.merge_into(keep, drop);
        Ok(())
    }

    /// The merge of [`SketchEdit::merge_points`] and of the repairs
    /// (`repair.rs`, `cleanup.rs`), without its checks: what named `drop`
    /// names `keep` ([`SketchEdit::rename_item`]), which is fixed when
    /// either was; what then says nothing goes, and `drop` with it unless
    /// something still names it.
    pub(super) fn merge_into(&mut self, keep: EntityUid, drop: EntityUid) {
        self.rename_item(drop, keep);
        if self.def.entity(drop).is_some_and(|e| e.fixed)
            && let Some(e) = self.def.entity_mut(keep)
        {
            e.fixed = true;
        }
        self.drop_idle_on(keep);
        if self.def.entity(drop).is_some() && !self.referred_to(drop, drop) {
            self.drop_entities(&BTreeSet::from([drop]));
        }
    }

    /// The point or curve `from` becomes `to` wherever the sketch names it:
    /// curves' points, constraints, dimensions, text frames, circular
    /// patterns' centres and rectangular patterns' guides. A pattern that
    /// has `to` among its originals or copies keeps its centre and guide.
    pub(super) fn rename_item(&mut self, from: EntityUid, to: EntityUid) {
        let map = BTreeMap::from([(from, to)]);
        for e in &mut self.def.entities {
            e.kind.replace_point(from, to);
        }
        for c in &mut self.def.constraints {
            remap(&mut c.kind, &map);
            // A point symmetric to itself about a line lies on the line,
            // about a centre (mitcad#3394) at the centre; a point that
            // became the centre has its pair there too.
            if let ConstraintKind::Symmetric {
                a: Ref::Point(a),
                b: Ref::Point(b),
                axis,
                ..
            } = c.kind
            {
                if a == b {
                    c.kind = ConstraintKind::Coincident {
                        point: Ref::Point(a),
                        entity: axis,
                    };
                } else if axis == Ref::Point(a) || axis == Ref::Point(b) {
                    c.kind = ConstraintKind::Coincident {
                        point: Ref::Point(a),
                        entity: Ref::Point(b),
                    };
                }
            }
        }
        for d in &mut self.def.dimensions {
            remap_dimension(&mut d.kind, &map);
        }
        for t in &mut self.def.texts {
            for p in &mut t.frame {
                if *p == from {
                    *p = to;
                }
            }
        }
        let own: Vec<bool> = self
            .def
            .patterns
            .iter()
            .map(|pattern| pattern_lists(&self.def, pattern, to))
            .collect();
        for (pattern, own) in self.def.patterns.iter_mut().zip(own) {
            if own {
                continue;
            }
            match &mut pattern.kind {
                PatternKind::Circular { center, .. } if *center == from => *center = to,
                PatternKind::Rectangular {
                    guide: Some(guide), ..
                } if guide.curve == from => guide.curve = to,
                _ => {}
            }
        }
    }

    /// Which of two points that a repair makes one stays, `first` where
    /// both could go: (kept, gone). A point of a pattern's originals or
    /// copies, of a block instance, of an airfoil or of a derived offset
    /// never goes, nor a projected one for a point of the sketch's own; None
    /// when neither can go.
    pub(super) fn merge_order(
        &self,
        first: EntityUid,
        other: EntityUid,
    ) -> Option<(EntityUid, EntityUid)> {
        let projected = |p: EntityUid| projected_point(&self.def, p);
        let other_goes = self.can_go(other, first);
        let first_goes = self.can_go(first, other) && (!projected(first) || projected(other));
        if other_goes && !(first_goes && projected(other) && !projected(first)) {
            Some((first, other))
        } else if first_goes {
            Some((other, first))
        } else {
            None
        }
    }

    /// Whether the point `p` can become the point `into` without taking a
    /// pattern, a block instance, an airfoil or a derived offset apart.
    fn can_go(&self, p: EntityUid, into: EntityUid) -> bool {
        let def = &self.def;
        !block_point(def, p)
            && !airfoil_point(def, p)
            && !def.patterns.iter().any(|pattern| {
                pattern_lists(def, pattern, p)
                    || (pattern_centre(pattern) == Some(p) && pattern_lists(def, pattern, into))
            })
            && (def.offsets.is_empty()
                || !derived_entities(&def.offsets, &EntityIndex::new(&def.entities)).contains(&p))
    }

    /// Makes two points one for a repair ([`SketchEdit::merge_order`]):
    /// (kept, gone). Where neither can go a Coincident holds them together;
    /// None when both are also fixed, which leaves them as they are.
    pub(super) fn unite_points(
        &mut self,
        first: EntityUid,
        other: EntityUid,
    ) -> Option<(EntityUid, EntityUid)> {
        if let Some((keep, gone)) = self.merge_order(first, other) {
            self.merge_into(keep, gone);
            return Some((keep, gone));
        }
        let fixed = |p: EntityUid| self.def.entity(p).is_some_and(|e| e.fixed);
        if fixed(first) && fixed(other) {
            return None;
        }
        self.add_constraint(ConstraintKind::coincident(first, Ref::Point(other)));
        Some((first, other))
    }

    /// Removes the constraints and dimensions on `point` that say nothing
    /// after a merge: one that names it twice, one that names a tangent
    /// handle there which its spline no longer has (mitcad#6584), a
    /// point-on-curve on a curve it is a point of, and a constraint the same
    /// as an earlier one. Of the same constraint twice the active one stays
    /// (mitcad#723): an inactive duplicate of an active one holds nothing.
    pub(super) fn drop_idle_on(&mut self, point: EntityUid) {
        let index = EntityIndex::new(&self.def.entities);
        let on_point = |refs: &[Ref]| refs.contains(&Ref::Point(point));
        // Only the handles at this point: a repair that merges several points
        // one by one has handles elsewhere that are still to be moved.
        let lost = |mut handles: Vec<HandleRef>| {
            handles.retain(|h| h.point == point);
            crate::spline_handles::any_lost(&index, &handles)
        };
        let mut gone: BTreeSet<ConstraintUid> = BTreeSet::new();
        // Two points coincident say the same either way round.
        let normal = |kind: &ConstraintKind| match *kind {
            ConstraintKind::Coincident {
                point: Ref::Point(p),
                entity: Ref::Point(q),
            } if q < p => ConstraintKind::coincident(q, Ref::Point(p)),
            ref other => other.clone(),
        };
        let mut seen: Vec<ConstraintKind> = Vec::new();
        // The active ones first, so that a duplicate keeps the active one.
        let active_first = self
            .def
            .constraints
            .iter()
            .filter(|c| c.active)
            .chain(self.def.constraints.iter().filter(|c| !c.active));
        for c in active_first {
            let refs = c.kind.refs();
            if !on_point(&refs) {
                continue;
            }
            let own = matches!(c.kind, ConstraintKind::Coincident { point: Ref::Point(p), entity: Ref::Curve(on) }
                if index.get(on).is_some_and(|e| e.kind.points().contains(&p)));
            let kind = normal(&c.kind);
            if c.kind.names_twice() || lost(c.kind.handles()) || own || seen.contains(&kind) {
                gone.insert(c.id);
            } else {
                seen.push(kind);
            }
        }
        for d in &self.def.dimensions {
            if on_point(&d.kind.refs()) && (d.kind.names_twice() || lost(d.kind.handles())) {
                gone.insert(d.id);
            }
        }
        self.drop_constraints(&gone);
    }

    /// Whether a point may be merged into another or become the end of
    /// another curve: not projected (a reference point, or one a linked
    /// projection lists), not computed by a derived offset, not a point
    /// of a pattern and not a block instance's.
    pub(crate) fn mergeable_point(&self, p: EntityUid) -> bool {
        let derived = derived_entities(&self.def.offsets, &EntityIndex::new(&self.def.entities));
        own_point(&self.def, p, &derived)
    }

    /// Whether a point is an end of a curve.
    fn curve_end(&self, p: EntityUid) -> bool {
        self.def
            .entities
            .iter()
            .any(|e| e.kind.ends().is_some_and(|(s, t)| s == p || t == p))
    }

    /// The points a Coincident constraint of the command merges (mitcad#260):
    /// (kept, removed) when it puts the end of a curve at the end of another
    /// curve, else None and it stays a constraint. A constraint stays when
    /// either point is no curve end (a lone point, a centre, a spline's
    /// inner point), when one curve has both points, when both are fixed,
    /// and for points the model makes or moves itself
    /// ([`SketchEdit::mergeable_point`]). Kept is a fixed point over a free
    /// one, else the one more constraints and dimensions name, else the
    /// lower id.
    pub fn coincident_merge(&self, kind: &ConstraintKind) -> Option<(EntityUid, EntityUid)> {
        let ConstraintKind::Coincident {
            point: Ref::Point(a),
            entity: Ref::Point(b),
        } = *kind
        else {
            return None;
        };
        let (ea, eb) = (self.def.entity(a)?, self.def.entity(b)?);
        if a == b || !ea.is_point() || !eb.is_point() {
            return None;
        }
        if !self.curve_end(a) || !self.curve_end(b) || (ea.fixed && eb.fixed) {
            return None;
        }
        let together = self.def.entities.iter().any(|e| {
            let points = e.kind.points();
            points.contains(&a) && points.contains(&b)
        });
        if together || !self.mergeable_point(a) || !self.mergeable_point(b) {
            return None;
        }
        let weight = |p: EntityUid| {
            let names = |refs: Vec<Ref>| refs.contains(&Ref::Point(p));
            self.def
                .constraints
                .iter()
                .filter(|c| names(c.kind.refs()))
                .count()
                + self
                    .def
                    .dimensions
                    .iter()
                    .filter(|d| names(d.kind.refs()))
                    .count()
        };
        let keep_a = match (ea.fixed, eb.fixed) {
            (true, false) => true,
            (false, true) => false,
            _ => match weight(a).cmp(&weight(b)) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Less => false,
                std::cmp::Ordering::Equal => a < b,
            },
        };
        Some(if keep_a { (a, b) } else { (b, a) })
    }

    /// A Coincident constraint `id` just added between two curve ends
    /// ([`SketchEdit::coincident_merge`]) becomes the merge of `drop` into
    /// `keep`: the sketch is solved with it first, where it solves, so the
    /// kept point is where the solve puts the coincidence; then the points
    /// merge, and the constraint, which now names one point twice, is
    /// neither in the result's new constraints nor in its removed ones.
    pub fn merge_coincident(
        &mut self,
        id: ConstraintUid,
        keep: EntityUid,
        drop: EntityUid,
    ) -> Result<(), String> {
        // A constraint or dimension between the two (a distance) may keep
        // it from solving; the merge drops it, and the solve after the edit
        // decides.
        if let Ok(solved) = self.solved() {
            solved.store(&mut self.def.entities);
        }
        self.merge_points(keep, drop)?;
        let name = id.to_string();
        self.report.constraints.retain(|k| *k != id);
        self.report.removed.retain(|r| *r != name);
        Ok(())
    }

    /// The existing point an extension (or a trim's cut, mitcad#1191) that
    /// ends at `at` on the curve `target` reaches (mitcad#259): one within
    /// `tol` of `at` (where `points`, the solved positions, have it), the
    /// target's own points first, then any other, the lower id where
    /// several are; never a point of the extended (or trimmed) curve
    /// `curve`. With whether the curve can end at it ([`SketchEdit::mergeable_point`]); one
    /// it cannot is held there by a point-to-point coincident constraint.
    pub(super) fn point_reached(
        &self,
        at: P2,
        points: &BTreeMap<EntityUid, P2>,
        target: EntityUid,
        curve: EntityUid,
        tol: f64,
    ) -> Option<(EntityUid, bool)> {
        let own: Vec<EntityUid> = self
            .def
            .entity(curve)
            .map(|e| e.kind.points())
            .unwrap_or_default();
        let target_points: Vec<EntityUid> = self
            .def
            .entity(target)
            .map(|e| e.kind.points())
            .unwrap_or_default();
        let near = |p: &EntityUid| {
            !own.contains(p)
                && points
                    .get(p)
                    .copied()
                    .or_else(|| self.at(*p).ok())
                    .is_some_and(|q| dist(q, at) <= tol)
        };
        let found = target_points
            .iter()
            .copied()
            .filter(|p| near(p))
            .min()
            .or_else(|| {
                self.def
                    .entities
                    .iter()
                    .filter(|e| e.is_point())
                    .map(|e| e.id)
                    .filter(|p| near(p))
                    .min()
            })?;
        Some((found, self.mergeable_point(found)))
    }
}

/// [`SketchEdit::mergeable_point`] of a definition, with the entities its
/// derived offsets compute (`derived`, [`derived_entities`]): a point of
/// the sketch's own, which may be merged into another or separated again
/// (mitcad#5551).
pub(crate) fn own_point(def: &SketchDef, p: EntityUid, derived: &BTreeSet<EntityUid>) -> bool {
    def.entity(p).is_some()
        && !projected_point(def, p)
        && !derived.contains(&p)
        && !pattern_point(def, p)
        && !block_point(def, p)
        && !airfoil_point(def, p)
}

/// Whether an airfoil draws a point (mitcad#6184): merged away or separated,
/// the airfoil would lose its shape; a Coincident on it stays a constraint.
fn airfoil_point(def: &SketchDef, p: EntityUid) -> bool {
    !def.airfoils.is_empty() && {
        let index = EntityIndex::new(&def.entities);
        def.airfoils.iter().any(|a| a.members(&index).contains(&p))
    }
}

/// Whether a point is projected: a reference point, or one a linked
/// projection lists.
fn projected_point(def: &SketchDef, p: EntityUid) -> bool {
    def.entity(p).is_some_and(|e| e.reference)
        || def
            .projections
            .iter()
            .any(|pr| pr.entities.contains(&Ref::Point(p)))
}

/// Whether a block instance owns a point (mitcad#2110): one of its
/// points, its base point or its direction line's tip. Merging it away
/// would drop the instance (its base point gone) or leave its geometry
/// naming a point it does not own; a Coincident on it stays a
/// constraint.
pub(super) fn block_point(def: &SketchDef, p: EntityUid) -> bool {
    def.blocks.iter().any(|b| {
        b.base == p
            || b.entities.values().any(|r| *r == Ref::Point(p))
            || def
                .entity(b.direction)
                .is_some_and(|e| e.kind.points().contains(&p))
    })
}

/// Whether a pattern uses a point: its centre, an original or a point
/// of an original curve, or a copy.
fn pattern_point(def: &SketchDef, p: EntityUid) -> bool {
    def.patterns
        .iter()
        .any(|pattern| pattern_centre(pattern) == Some(p) || pattern_lists(def, pattern, p))
}

/// The point a circular pattern turns about.
pub(super) fn pattern_centre<P>(pattern: &SketchPattern<P>) -> Option<EntityUid> {
    match pattern.kind {
        PatternKind::Circular { center, .. } => Some(center),
        PatternKind::Rectangular { .. } => None,
    }
}

/// Whether `id` is one of a pattern's originals, a point of an original
/// curve, or a copy.
pub(super) fn pattern_lists<P>(def: &SketchDef, pattern: &SketchPattern<P>, id: EntityUid) -> bool {
    pattern.entities.iter().any(|r| {
        r.uid() == id
            || def
                .entity(r.uid())
                .is_some_and(|e| e.kind.points().contains(&id))
    }) || pattern.copies.iter().any(|c| {
        c.entities
            .iter()
            .any(|(o, m)| o.uid() == id || m.uid() == id)
    })
}
