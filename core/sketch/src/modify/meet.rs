// SPDX-License-Identifier: MIT
//! Extend to Meet (mitcad#2178): two curves (lines and arcs) extended or
//! shortened to the point where they meet, so that they end in one shared
//! corner point.
//!
//! The meeting points are found on the whole carriers: the endless line
//! through a line's ends and the whole circle of an arc (two lines: one
//! point; a line and an arc or two arcs: none, one where they touch, or
//! two). Each curve keeps the part that was picked, as Trim reads its pick:
//! the end on the meeting point's side of the pick moves, and an arc
//! reaches a meeting point in its gap either way round, the end nearer the
//! pick first. The results are ranked by how near their meeting point is to
//! the two picks (the sum of the distances; results at one point in the
//! order above), and `result` takes one of them, counted round, so that the
//! application's Tab steps through them. The meeting points and the
//! results are found by `mitcad_geom2d::meet` (mitcad#4730), re-exported
//! here; the application's tool computes the same list for its preview
//! (`app/sketch/ExtendToMeet.cpp`, which follows that file formula for
//! formula).

use super::{SketchEdit, TANGENT_JOIN, sketch_size};
use crate::geometry::{Curve2, P2, cross, sub};
use crate::ids::EntityUid;
use crate::{ConstraintKind, ConstraintUid, EntityKind, Ref};
use mitcad_geom2d::meet::{distance, length};

pub use mitcad_geom2d::meet::{MeetEnd, MeetResult, NoMeet, meet_results};

/// What `sketch.extend_to_meet` did: the shared corner point, how many
/// results there were and which one was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Met {
    pub point: EntityUid,
    pub results: usize,
    pub result: usize,
}

/// The direction of a solved line or arc at its point `x`.
fn direction_at(curve: &Curve2, x: P2) -> P2 {
    match *curve {
        Curve2::Line { a, b } => sub(b, a),
        Curve2::Arc { center, .. } => {
            let v = sub(x, center);
            [-v[1], v[0]]
        }
        _ => [0.0, 0.0],
    }
}

/// The refusal for curves that do not meet: a message in words, the
/// curves named in its detail for agents and the log.
fn refusal(why: NoMeet, a: EntityUid, b: EntityUid, lines: (bool, bool)) -> String {
    let named = |text: &str| format!("c{} and c{}: {text}", a.0, b.0);
    let said = match why {
        NoMeet::NotLineOrArc => "only lines and arcs can be extended to meet",
        NoMeet::Parallel => "the two lines are parallel and never meet",
        NoMeet::Collinear => "the two lines lie on one line and have no single point to meet at",
        NoMeet::Apart => match lines {
            (true, false) | (false, true) => "the line misses the arc's circle, so they never meet",
            _ => "the circles of the two arcs do not reach each other, so the arcs never meet",
        },
        NoMeet::Concentric => "the two arcs have the same centre and never meet",
        NoMeet::Collapses => {
            "the curves meet only where one of them would shrink to nothing or close on itself"
        }
    };
    crate::said(said, named(said))
}

impl SketchEdit<'_> {
    /// Extends or shortens the curves `a` and `b` (lines and arcs) to a
    /// point where they meet, the two ends becoming one point (Extend to
    /// Meet, mitcad#2178): of the results [`meet_results`] lists for the
    /// picks `at_a` and `at_b`, the one `result` names, counted round. The
    /// end that moves keeps its constraints and dimensions where this
    /// curve alone uses it (they measure the new place, as with Extend), a
    /// length or an arc length takes the new value (mitcad#362), a
    /// midpoint on either curve goes; where the curves meet tangentially, a
    /// `tangent` holds them when the sketch still solves with it. Refused
    /// in words for one curve picked twice, a curve that is no line or arc,
    /// curves that do not meet and ends that already meet there; projected
    /// and computed curves first need converting, and an offset's or a
    /// pattern's curve is first freed, as with Trim.
    pub fn extend_to_meet(
        &mut self,
        a: EntityUid,
        at_a: P2,
        b: EntityUid,
        at_b: P2,
        result: usize,
    ) -> Result<Met, String> {
        if a == b {
            return Err(crate::said(
                "pick two different curves to extend to meet",
                format!("c{} was picked twice", a.0),
            ));
        }
        let mut lines = (false, false);
        for (id, line) in [(a, &mut lines.0), (b, &mut lines.1)] {
            match &self.curve(id)?.kind {
                EntityKind::Line { .. } => *line = true,
                EntityKind::Arc { .. } => {}
                _ => {
                    return Err(crate::said(
                        "only lines and arcs can be extended to meet",
                        format!("c{} is not a line or an arc", id.0),
                    ));
                }
            }
        }
        // Offsets' curves are first freed from their sources (mitcad#1755),
        // patterns' from their patterns (mitcad#2007).
        self.free_offsets_of(&[a, b])?;
        // A linked Convert to Curve spline from its record (mitcad#4153).
        self.free_curve_fits_of(&[a, b], false)?;
        self.free_patterns_of(&[a, b]);
        // A projected pick is named by its order in words (mitcad#2840,
        // GitHub mitcad/Mitcad#906): an ordinary curve drawn over a
        // projected one looks the same, so the person sees which pick to
        // convert.
        let picks = [
            (
                a,
                "the first picked curve is projected and keeps the shape of its source; convert \
                 it with Convert to Unlinked Sketch Geometry first",
            ),
            (
                b,
                "the second picked curve is projected and keeps the shape of its source; convert \
                 it with Convert to Unlinked Sketch Geometry first",
            ),
        ];
        for (id, said) in picks {
            self.shape_editable(id).map_err(|why| {
                if self.projected(id) {
                    crate::said(said, why)
                } else {
                    why
                }
            })?;
        }
        let solved = self.solved()?;
        let curve_of = |id: EntityUid| {
            solved
                .curves
                .get(&id)
                .cloned()
                .ok_or_else(|| format!("curve c{} does not exist", id.0))
        };
        let (ca, cb) = (curve_of(a)?, curve_of(b)?);
        let results =
            meet_results(&ca, at_a, &cb, at_b).map_err(|why| refusal(why, a, b, lines))?;
        let index = result % results.len();
        let chosen = results[index].clone();
        let x = chosen.point;
        let tol = 1e-9 * sketch_size(&solved.curves) * 10.0;
        let old_end = |id: EntityUid, moves_end: bool| -> Result<EntityUid, String> {
            let (s, e) = self.curve(id)?.kind.ends().ok_or("an open curve")?;
            Ok(if moves_end { e } else { s })
        };
        let old_a = old_end(a, chosen.a.moves_end)?;
        let old_b = old_end(b, chosen.b.moves_end)?;
        let at = |p: EntityUid| solved.points.get(&p).copied();
        if old_a == old_b && at(old_a).is_some_and(|p| distance(p, x) <= tol) {
            return Err(crate::said(
                "the two curves already meet there",
                format!("c{} and c{} already end at p{}", a.0, b.0, old_a.0),
            ));
        }
        // The solve after the edit starts where the sketch is shown, as
        // Trim's and Extend's do (mitcad#2788, mitcad#3042): the moved ends
        // go to the meeting point as solved, and the stored positions of the
        // rest may be apart from it after a parameter change outside the
        // sketch.
        solved.store(&mut self.def.entities);
        // A midpoint on either curve, or a constraint on its midpoint
        // (mitcad#3356): its middle moves.
        let midpoints: std::collections::BTreeSet<ConstraintUid> = self
            .def
            .constraints
            .iter()
            .filter(|c| c.kind.holds_middle_of(a) || c.kind.holds_middle_of(b))
            .map(|c| c.id)
            // And a dimension from its midpoint (mitcad#4587).
            .chain(
                self.def
                    .dimensions
                    .iter()
                    .filter(|d| d.kind.holds_middle_of(a) || d.kind.holds_middle_of(b))
                    .map(|d| d.id),
            )
            .collect();
        self.drop_constraints(&midpoints);
        let shared: &[EntityUid] = if old_a == old_b { &[a, b] } else { &[a] };
        let pa = self.meet_end(shared, old_a, x, &solved, tol);
        let pb = if old_a == old_b {
            pa
        } else {
            self.meet_end(&[b], old_b, x, &solved, tol)
        };
        let corner = if pa == pb {
            pa
        } else if self.mergeable_point(pb) {
            self.merge_points(pa, pb)?;
            pa
        } else if self.mergeable_point(pa) {
            self.merge_points(pb, pa)?;
            pb
        } else {
            self.add_constraint(ConstraintKind::Coincident {
                point: Ref::Point(pb),
                entity: Ref::Point(pa),
            });
            pa
        };
        // The dimensions on the corner and on the curves measure the new
        // place: a length or an arc length takes the new value.
        let mut after = solved.clone();
        for p in [pa, pb] {
            after.points.insert(p, x);
        }
        after.curves.insert(a, chosen.a.curve.clone());
        after.curves.insert(b, chosen.b.curve.clone());
        self.remeasure_dimensions(
            &[Ref::Point(pa), Ref::Point(pb), Ref::Curve(a), Ref::Curve(b)],
            &after,
        );
        // Meeting tangentially: held tangent, as a trim's joined end is
        // (mitcad#1220).
        let (da, db) = (
            direction_at(&chosen.a.curve, x),
            direction_at(&chosen.b.curve, x),
        );
        let touching = length(da) > 0.0
            && length(db) > 0.0
            && (cross(da, db) / (length(da) * length(db))).abs() <= TANGENT_JOIN;
        if touching && self.takes_tangent(a, b) && !self.tangent_holds(a, b, &[corner]) {
            self.add_tangent_if_safe(a, b);
        }
        Ok(Met {
            point: corner,
            results: results.len(),
            result: index,
        })
    }

    /// The point a curve's end `old` becomes at the meeting point `x`:
    /// `old` itself where it is there already, or moved there (keeping
    /// its constraints and dimensions) when only the `curves` use it and it
    /// may move; else a new point at `x` that takes its place in the
    /// curves, `old` going when nothing uses it any more.
    fn meet_end(
        &mut self,
        curves: &[EntityUid],
        old: EntityUid,
        x: P2,
        solved: &crate::solve::Solved,
        tol: f64,
    ) -> EntityUid {
        let there = solved
            .points
            .get(&old)
            .is_some_and(|p| distance(*p, x) <= tol);
        if there {
            return old;
        }
        let only_ours = self.users(old).iter().all(|u| curves.contains(u));
        let movable = only_ours
            && self.mergeable_point(old)
            && self.def.entity(old).is_some_and(|e| !e.fixed);
        if movable {
            if let Some(e) = self.def.entity_mut(old) {
                e.kind = EntityKind::Point { at: x };
            }
            return old;
        }
        let p = self.add_point(x);
        for c in curves {
            if let Some(e) = self.def.entity_mut(*c) {
                e.kind.replace_point(old, p);
            }
        }
        self.drop_if_unused(old);
        p
    }
}
