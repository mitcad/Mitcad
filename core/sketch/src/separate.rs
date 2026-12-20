// SPDX-License-Identifier: MIT
//! Separating a joint again (`sketch.separate_point`, mitcad#5551). Where
//! the ends of two or more curves are one point (a Coincident between two
//! curve ends merged them, mitcad#260; a curve was drawn from another's
//! end; Extend, Trim or Split at Point joined them), each curve but the
//! first gets an end of its own at the same place. Where separate ends are
//! held together by point-to-point Coincident constraints (older designs,
//! imports, points a merge refuses), those constraints go.
//!
//! The constraints and dimensions on the separated point go with the end
//! of the curve they belong to: one that names a curve of the joint goes to
//! that curve's end (the first such curve in the joint's order), the rest
//! stay on the first curve's end. Split at Point at a joint does the same
//! ([`SketchEdit::break_or_separate`]), and the sketch query lists the
//! joints that can be separated ([`joints`]), which sketch mode marks with
//! a Coincident symbol whose Delete separates them.

use std::collections::{BTreeMap, BTreeSet};

use super::cleanup::remap_dimension;
use super::def::SketchDef;
use super::edit::SketchEdit;
use super::modify::remap;
use super::offset::derived_entities;
use super::{ConstraintKind, ConstraintUid, EntityIndex, Ref};
use crate::ids::EntityUid;

/// A point where the ends of two or more curves meet: the point and the
/// curves, in the sketch's order (the first keeps the point when it is
/// separated).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joint {
    pub point: EntityUid,
    pub curves: Vec<EntityUid>,
}

/// What [`SketchEdit::separate_point`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Separation {
    /// The point separated; the curve that was not freed keeps it.
    pub point: EntityUid,
    /// Each curve that got an end of its own there, with its new point.
    pub freed: Vec<(EntityUid, EntityUid)>,
    /// The Coincident constraints that held other curves' ends at the
    /// point, removed.
    pub released: Vec<ConstraintUid>,
    /// The constraints and dimensions that went with a freed curve's new
    /// end.
    pub moved: Vec<ConstraintUid>,
    /// The constraints and dimensions on the point that stayed there.
    pub stayed: Vec<ConstraintUid>,
}

/// The curves with an end at `point`, in the sketch's order; a curve with
/// both ends there counts once. The sketch's axis lines are left out: the
/// origin stays theirs.
pub fn curves_ending_at(def: &SketchDef, point: EntityUid) -> Vec<EntityUid> {
    def.entities
        .iter()
        .filter(|e| e.axis.is_none())
        .filter(|e| e.kind.ends().is_some_and(|(s, t)| s == point || t == point))
        .map(|e| e.id)
        .collect()
}

/// The point-to-point Coincident constraints that hold `point`, an end of
/// a curve, at an end of another curve: each with that other point. None
/// when `point` ends no curve.
pub fn joining_constraints(def: &SketchDef, point: EntityUid) -> Vec<(ConstraintUid, EntityUid)> {
    if curves_ending_at(def, point).is_empty() {
        return Vec::new();
    }
    def.constraints
        .iter()
        .filter_map(|c| {
            let ConstraintKind::Coincident {
                point: Ref::Point(a),
                entity: Ref::Point(b),
            } = c.kind
            else {
                return None;
            };
            let other = match (a == point, b == point) {
                (true, false) => b,
                (false, true) => a,
                _ => return None,
            };
            (!curves_ending_at(def, other).is_empty()).then_some((c.id, other))
        })
        .collect()
}

/// The joints of the sketch's own geometry that [`SketchEdit::separate_point`]
/// separates: each point where the ends of two or more curves meet, but
/// not a point the model makes or moves itself (projected, computed by a
/// derived offset, a pattern's or a block instance's; see
/// [`SketchEdit::mergeable_point`]). In the order of their points' ids.
pub fn joints(def: &SketchDef) -> Vec<Joint> {
    let mut by_point: BTreeMap<EntityUid, Vec<EntityUid>> = BTreeMap::new();
    for e in def.entities.iter().filter(|e| e.axis.is_none()) {
        if let Some((s, t)) = e.kind.ends() {
            by_point.entry(s).or_default().push(e.id);
            if t != s {
                by_point.entry(t).or_default().push(e.id);
            }
        }
    }
    let derived = derived_entities(&def.offsets, &EntityIndex::new(&def.entities));
    by_point
        .into_iter()
        .filter(|(point, curves)| {
            curves.len() >= 2 && super::points::own_point(def, *point, &derived)
        })
        .map(|(point, curves)| Joint { point, curves })
        .collect()
}

/// Whether a curve ends at a point.
fn ends_at(def: &SketchDef, curve: EntityUid, point: EntityUid) -> bool {
    def.entity(curve)
        .and_then(|e| e.kind.ends())
        .is_some_and(|(s, t)| s == point || t == point)
}

/// "a constraint or dimension" or "3 constraints or dimensions".
fn counted(n: usize) -> String {
    if n == 1 {
        "a constraint or dimension".to_owned()
    } else {
        format!("{n} constraints or dimensions")
    }
}

fn names(ids: &[ConstraintUid]) -> String {
    ids.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl SketchEdit<'_> {
    /// Whether curves are joined at `point`, an end of a curve: another
    /// curve ends there too, or a Coincident holds another curve's end
    /// there.
    pub fn joined_at(&self, point: EntityUid) -> bool {
        curves_ending_at(&self.def, point).len() >= 2
            || !joining_constraints(&self.def, point).is_empty()
    }

    /// Separates the joint at `point` (mitcad#5551): each curve ending
    /// there but the first gets an end of its own at the same place, and
    /// the Coincident constraints that hold other curves' ends at it go.
    /// With `free` only those curves are freed (the others keep the point;
    /// when it names every curve ending there, the first keeps it) and only
    /// the constraints that hold their ends go. Constraints and dimensions
    /// on the point go with the end of the curve of the joint they name
    /// (the first such curve), the rest stay; the notes say what moved.
    /// Refused in words where nothing is joined, and for a shared point
    /// the model makes or moves itself.
    pub fn separate_point(
        &mut self,
        point: EntityUid,
        free: &[EntityUid],
    ) -> Result<Separation, String> {
        self.existing_point(point)?;
        let curves = curves_ending_at(&self.def, point);
        let joining = joining_constraints(&self.def, point);
        for curve in free {
            self.curve(*curve)?;
            let held = joining
                .iter()
                .any(|(_, other)| ends_at(&self.def, *curve, *other));
            if !curves.contains(curve) && !held {
                return Err(crate::said(
                    "the curve does not end at the point to separate",
                    format!(
                        "c{} does not end at p{} or at a point a Coincident holds there",
                        curve.0, point.0
                    ),
                ));
            }
        }
        let freed_curves: Vec<EntityUid> = if curves.len() < 2 {
            Vec::new()
        } else if free.is_empty() {
            curves[1..].to_vec()
        } else {
            let chosen: Vec<EntityUid> = curves
                .iter()
                .copied()
                .filter(|c| free.contains(c))
                .collect();
            if chosen.len() == curves.len() {
                curves[1..].to_vec()
            } else {
                chosen
            }
        };
        let released: Vec<ConstraintUid> = joining
            .iter()
            .filter(|(_, other)| {
                free.is_empty() || free.iter().any(|c| ends_at(&self.def, *c, *other))
            })
            .map(|(id, _)| *id)
            .collect();
        if freed_curves.is_empty() && released.is_empty() {
            return Err(crate::said(
                "nothing is joined at this point: no other curve ends there",
                format!(
                    "p{} is shared by no other curve's end and no Coincident holds another \
                     curve's end there",
                    point.0
                ),
            ));
        }
        if !freed_curves.is_empty() && !self.mergeable_point(point) {
            return Err(crate::said(
                "the curves meet at a point of projected geometry, of an offset that follows \
                 its source, of a pattern or of a block, which cannot be separated",
                format!(
                    "p{} is projected, computed by an offset or a point of a pattern or a block",
                    point.0
                ),
            ));
        }
        // Where the sketch shows the point now: the new ends start there.
        if let Ok(solved) = self.solved() {
            solved.store(&mut self.def.entities);
        }
        let at = self.at(point)?;
        let mut freed: Vec<(EntityUid, EntityUid)> = Vec::new();
        for curve in &freed_curves {
            let new = self.add_point(at);
            if let Some(e) = self.def.entity_mut(*curve) {
                e.kind.replace_point(point, new);
            }
            freed.push((*curve, new));
        }
        // What names the point goes with the end of the first curve of the
        // joint it names; the rest stays on the point.
        let new_end: BTreeMap<EntityUid, EntityUid> = freed.iter().copied().collect();
        let released_set: BTreeSet<ConstraintUid> = released.iter().copied().collect();
        let owner_end = |refs: &[Ref]| -> Option<EntityUid> {
            curves
                .iter()
                .find(|c| refs.contains(&Ref::Curve(**c)))
                .and_then(|c| new_end.get(c).copied())
        };
        let mut moved: Vec<ConstraintUid> = Vec::new();
        let mut stayed: Vec<ConstraintUid> = Vec::new();
        for c in &mut self.def.constraints {
            let refs = c.kind.refs();
            if released_set.contains(&c.id) || !refs.contains(&Ref::Point(point)) {
                continue;
            }
            match owner_end(&refs) {
                Some(new) => {
                    remap(&mut c.kind, &BTreeMap::from([(point, new)]));
                    moved.push(c.id);
                }
                None => stayed.push(c.id),
            }
        }
        for d in &mut self.def.dimensions {
            let refs = d.kind.refs();
            if !refs.contains(&Ref::Point(point)) {
                continue;
            }
            match owner_end(&refs) {
                Some(new) => {
                    remap_dimension(&mut d.kind, &BTreeMap::from([(point, new)]));
                    moved.push(d.id);
                }
                None => stayed.push(d.id),
            }
        }
        self.drop_constraints(&released_set);
        self.separation_notes(point, &freed, &released, &moved, &stayed);
        Ok(Separation {
            point,
            freed,
            released,
            moved,
            stayed,
        })
    }

    /// What a separation did, in words for the status line, with the ids
    /// for agents.
    fn separation_notes(
        &mut self,
        point: EntityUid,
        freed: &[(EntityUid, EntityUid)],
        released: &[ConstraintUid],
        moved: &[ConstraintUid],
        stayed: &[ConstraintUid],
    ) {
        if !freed.is_empty() {
            let said = if freed.len() == 1 {
                "the joint was separated: a curve got an end of its own where the curves met"
                    .to_owned()
            } else {
                format!(
                    "the joint was separated: {} curves got ends of their own where the curves met",
                    freed.len()
                )
            };
            let detail: Vec<String> = freed
                .iter()
                .map(|(c, p)| format!("c{} now ends at p{}", c.0, p.0))
                .collect();
            self.report.notes.push(crate::said(
                said,
                format!("p{} separated: {}", point.0, detail.join(", ")),
            ));
        }
        if !released.is_empty() {
            let said = if released.len() == 1 {
                "the Coincident constraint that held the curve ends together was removed".to_owned()
            } else {
                format!(
                    "{} Coincident constraints that held curve ends together were removed",
                    released.len()
                )
            };
            self.report.notes.push(crate::said(
                said,
                format!(
                    "{} removed: they held curve ends at p{}",
                    names(released),
                    point.0
                ),
            ));
        }
        if !moved.is_empty() {
            self.report.notes.push(crate::said(
                format!(
                    "{} went with the end of the curve it names",
                    counted(moved.len())
                ),
                format!("{} moved to the freed curves' new ends", names(moved)),
            ));
        }
        if !stayed.is_empty() && !freed.is_empty() {
            self.report.notes.push(crate::said(
                format!(
                    "{} stayed at the end of the curve that kept the point",
                    counted(stayed.len())
                ),
                format!("{} stay on p{}", names(stayed), point.0),
            ));
        }
    }
}
