// SPDX-License-Identifier: MIT
//! Profile Boundary (mitcad#2551): curves of the face's outline that the
//! sketch got when it was made ([`crate::Projection::automatic`]) chosen
//! to bound profiles as the user's own curves do. A boss's circle on the
//! face then makes a hole in an area the user's curves close around it (an
//! inset of the outline), while the circle stays linked to the face's
//! edge ([`crate::Projection::boundaries`]).
//!
//! An offset that runs outward around a whole closed loop of that outline
//! (mitcad#3184, [`outward_loop`]) chooses the loop so: the band between
//! the loop and its offset is a profile of its own, its inner boundary
//! still linked to the face.

use std::collections::BTreeSet;
use std::f64::consts::TAU;

use super::edit::SketchEdit;
use super::geometry::{Curve2, P2};
use super::solve::Solved;
use crate::ids::EntityUid;

impl SketchEdit<'_> {
    /// Whether `id` is a curve of the face's outline that the sketch got
    /// when it was made ([`crate::Projection::automatic`]).
    pub(crate) fn automatic_outline_curve(&self, id: EntityUid) -> bool {
        self.def
            .projections
            .iter()
            .any(|p| p.automatic && p.entities.iter().any(|r| !r.is_point() && r.uid() == id))
    }

    /// Makes `curves` bound profiles as own curves (`on`) or go back to
    /// automatic boundaries (not `on`). Each must be a curve of an
    /// automatic outline; a curve already so is left as it is.
    pub fn set_profile_boundary(&mut self, curves: &[EntityUid], on: bool) -> Result<(), String> {
        if curves.is_empty() {
            return Err("\"curves\" is empty".to_owned());
        }
        for id in curves {
            self.curve(*id)?;
            if !self.automatic_outline_curve(*id) {
                return Err(crate::said(
                    "only curves of the face's outline that the sketch got when it was made \
                     can be chosen to bound profiles",
                    format!(
                        "c{} is not a curve of the sketch's automatic face outline",
                        id.0
                    ),
                ));
            }
        }
        let chosen: BTreeSet<EntityUid> = curves.iter().copied().collect();
        for projection in self.def.projections.iter_mut().filter(|p| p.automatic) {
            let listed: Vec<EntityUid> = projection
                .entities
                .iter()
                .filter(|r| !r.is_point())
                .map(|r| r.uid())
                .filter(|id| chosen.contains(id))
                .collect();
            if on {
                for id in listed {
                    if !projection.boundaries.contains(&id) {
                        projection.boundaries.push(id);
                    }
                }
                projection.boundaries.sort_unstable();
            } else {
                projection.boundaries.retain(|id| !listed.contains(id));
            }
        }
        Ok(())
    }
}

/// The curves of `chain` (in order, each with whether it runs forward
/// along the chain) when an offset by `d` (signed: to the right of the
/// chain's direction when positive) runs outside the whole loop they close
/// (mitcad#3184): `closed`, and the right of the chain's direction is its
/// outside when the loop runs counter-clockwise. None for an open chain,
/// an offset inward, or a curve without geometry in `solved`.
pub(crate) fn outward_loop(
    chain: &[(EntityUid, bool)],
    closed: bool,
    solved: &Solved,
    d: f64,
) -> Option<Vec<EntityUid>> {
    if !closed || chain.is_empty() {
        return None;
    }
    let area = loop_area(chain, solved)?;
    (area * d > 0.0).then(|| chain.iter().map(|(id, _)| *id).collect())
}

/// Twice the signed area a closed chain encloses, counter-clockwise
/// positive, from points along its curves in the chain's direction.
fn loop_area(chain: &[(EntityUid, bool)], solved: &Solved) -> Option<f64> {
    let mut points: Vec<P2> = Vec::new();
    for (id, forward) in chain {
        let curve = solved.curves.get(id)?;
        let (t0, mut t1) = curve.domain();
        // An arc runs counter-clockwise from its start to its end.
        if matches!(curve, Curve2::Arc { .. } | Curve2::EllipticalArc { .. }) && t1 < t0 {
            t1 += TAU;
        }
        let mut sampled = curve.sample(t0, t1);
        if !forward {
            sampled.reverse();
        }
        points.extend(sampled);
    }
    let n = points.len();
    if n < 3 {
        return None;
    }
    Some(
        (0..n)
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % n]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum(),
    )
}
