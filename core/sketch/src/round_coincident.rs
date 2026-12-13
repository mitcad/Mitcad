// SPDX-License-Identifier: MIT
//! A Coincident that puts a point on a circle, an arc, an ellipse or an
//! elliptical arc (mitcad#4497, GitHub mitcad/Mitcad#1458).
//!
//! The solver holds the point on the whole curve (its circle or ellipse),
//! and the step it takes moves every free unknown a little: the curve, the
//! curves offset from it and the point all moved, and where the point's
//! other constraints let it reach the curve at two places, either could
//! come out. When the Coincident is added, the sketch is first solved with
//! the curve held where it is (a fix the definition does not keep), and the
//! point pulled toward where it stood before: the point goes to the place
//! on the curve nearest there among those its other constraints allow, and
//! the curve, with what is offset from it, keeps its centre and size. That
//! solution is the start of the edit's own solve, which then has nothing to
//! move. When the point cannot reach the curve held still, the sketch is
//! solved as before and the curve may move.
//!
//! The same for the Coincident tool's clicks and a selection: the place is
//! measured from the point, not from where the curve was picked. A curve a
//! derived offset computes is left to its own hold
//! ([`crate::offset_hold`]).

use crate::edit::SketchEdit;
use crate::solve::{Goal, Solved};
use crate::{ConstraintKind, ConstraintUid, EntityKind, Ref};

/// A point this near its curve (millimetres) is on it already: the solve
/// takes it as it is.
const ON_CURVE: f64 = 1e-6;

impl SketchEdit<'_> {
    /// For the constraint `id` just added, a Coincident of a point of the
    /// sketch with a circle, an arc, an ellipse or an elliptical arc: the
    /// sketch's positions set to its solution with the curve held still and
    /// the point pulled toward where `before` (the sketch solved before the
    /// constraint was added) has it. Whether it did; nothing changes for any
    /// other constraint, a point on the curve already, a point that is fixed
    /// or projected, a curve a derived offset computes, or a sketch that
    /// does not solve with the curve held.
    pub fn place_on_round(&mut self, id: ConstraintUid, before: &Solved) -> bool {
        let Some((point, curve)) = self
            .def
            .constraints
            .iter()
            .find(|c| c.id == id)
            .and_then(|c| match c.kind {
                ConstraintKind::Coincident { point, entity } => match (point, entity) {
                    (Ref::Point(p), Ref::Curve(c)) | (Ref::Curve(c), Ref::Point(p)) => Some((p, c)),
                    _ => None,
                },
                _ => None,
            })
        else {
            return false;
        };
        let round = self.def.entity(curve).is_some_and(|e| {
            matches!(
                e.kind,
                EntityKind::Circle { .. }
                    | EntityKind::Arc { .. }
                    | EntityKind::Ellipse { .. }
                    | EntityKind::EllipticalArc { .. }
            ) && !e.kind.points().contains(&point)
        });
        let movable = self
            .def
            .entity(point)
            .is_some_and(|e| e.is_point() && !e.fixed && !e.reference);
        if !(round && movable)
            || self.computing_offset(curve).is_some()
            || self.computing_offset(point).is_some()
        {
            return false;
        }
        let (Some(&from), Some(shown)) = (before.points.get(&point), before.curves.get(&curve))
        else {
            return false;
        };
        if shown.closest(from).1 <= ON_CURVE {
            return false;
        }
        let mut held = self.def.clone();
        match held.entity_mut(curve) {
            Some(e) => e.fixed = true,
            None => return false,
        }
        let params = &*self.params;
        let solved = held.solve_goals(
            &mut |id| {
                params
                    .value(id)
                    .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
            },
            &|id| params.name(id),
            &[Goal::Point(point, from)],
        );
        match solved {
            Ok(solved) if solved.status.conflicts.is_empty() => {
                solved.store(&mut self.def.entities);
                true
            }
            _ => false,
        }
    }
}
