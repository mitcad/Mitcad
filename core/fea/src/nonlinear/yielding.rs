// SPDX-License-Identifier: MIT
//! Newton's iterations of a study with plastic bodies, without rubber and
//! without contacts that open or slide (mitcad#6954, GitHub
//! mitcad/Mitcad#1989).
//!
//! Past yield a body's stiffness is a small part of its elastic one, and
//! that of a converged state is the elastic one again, as nothing flows
//! until the load moves on. Newton's method from that state goes far off
//! first, and each iteration factorises a new stiffness, which is nearly all
//! the time a large study takes. So here:
//!
//! - **The start** is where the last increment was heading (`Run::start`):
//!   what flowed goes on flowing, and the stiffness there is that of the
//!   flow.
//! - **A correction that goes past the balance** is shortened. The plastic
//!   law's update has a potential, whose slope along the correction is the
//!   work the forces out of balance do on it (Simo and Hughes,
//!   "Computational Inelasticity", section 4.2; Crisfield, "Non-linear Finite
//!   Element Analysis of Solids and Structures", section 9.2). What is
//!   calculated at the place taken is the next iteration's, so a correction
//!   taken whole costs no evaluation more.
//! - **A stiffness serves the next corrections too** while they converge fast
//!   (modified Newton, Bathe, "Finite Element Procedures", section 8.4.1):
//!   the share of the residual a Newton correction leaves is about the share
//!   the next one leaves with the same stiffness, both being how far the
//!   stiffness changes over the correction. When at that rate `REUSES` more
//!   reach the tolerance, the factor is kept; when one falls behind, the next
//!   takes the stiffness where it is.
//! - **A correction is as exact as its iteration can use** (an inexact Newton
//!   method; Eisenstat and Walker, "Choosing the forcing terms in an inexact
//!   Newton method", SIAM J. Sci. Comput. 17, 1996; mitcad#7338): while a
//!   correction takes a tenth off the forces out of balance, the iterative
//!   solver's seventh digit of it is lost work, and its third as well
//!   ([`exactness`], [`roughness`]). Conjugate gradients stopped early still
//!   give a correction the forces push along: what counts of it is the energy
//!   it takes, so they stop when that is nearly all there (Deuflhard, "Newton
//!   Methods for Nonlinear Problems", 2004, section 4.3).
//! - **A stiffness that is not positive definite** is not used: the last one
//!   that was goes on, and the increment fails when the forces do not fall
//!   with it. No state is so reached that would not stand on its own. The
//!   direct solver sees it in the pivots; conjugate gradients may meet it only
//!   in their last digits, so near the balance ([`NEAR`]) none is used that
//!   has not solved a correction to them.
//! - **An increment has all its iterations.** While a section yields through,
//!   the forces out of balance hardly fall for ten iterations, and then fall
//!   at once: their rate until then does not tell an increment that converges
//!   from one that does not.
//!
//! None of it changes what is solved: the residual, its tolerance and the
//! material's law are those of every nonlinear study.

use std::time::Instant;

use mitcad_vec3::{self as v3, Vec3};

use super::{
    Balance, Converged, Evaluation, Failure, LEFT, Outcome, Run, SEARCHES, Start, State, dot, norm,
    total_size,
};
use crate::carried;
use crate::compute::Rough;
use crate::constraints::NodeBasis;
use crate::control::{LoadStep, LoopProgress};
use crate::error::FeaError;
use crate::sliding::Known;
use crate::solver::{self, Aim, Method, Prepared, SolverSettings};
use crate::sparse::CsrMatrix;

/// The corrections a stiffness is kept for: as many as reach the tolerance
/// at the rate the last one converged.
const REUSES: usize = 3;

/// The iterative solver's least tolerance for a correction, unless the
/// settings' is wider: the next residual is the elements' own, so what is left
/// of this one only has to be small beside what the correction leaves anyway.
const CORRECTION: f64 = 1e-7;

/// Its widest by the residual alone ([`exactness`]). A yielded section gives
/// way a thousand times more than an elastic one, so a small force left there
/// is a large part of the correction: wider needs a look at the energy too
/// ([`roughness`]).
const LOOSE: f64 = 1e-3;

/// Near the balance: a residual of at most so many times the tolerance. From
/// further off a correction as loose as [`LOOSE`] does not end the increment.
const NEAR: f64 = 1e4;

/// While a stiffness is refused, the last of so many residuals must be at
/// most half the first.
const PACE: usize = 4;

/// A place on the way to the balance and the forces there.
struct Place {
    x: Vec<f64>,
    u: Vec<Vec3>,
    bases: Vec<NodeBasis>,
    evaluation: Evaluation,
    /// The nodes' forces out of balance, and the same on the equations.
    residual: Vec<Vec3>,
    r: Vec<f64>,
    /// The size of the forces acting, and of those out of balance over it.
    acting: f64,
    relative: f64,
}

/// What came of a stiffness: the correction it gives, or why it cannot be
/// used.
enum Solved {
    Correction(Vec<f64>),
    Unusable(String),
}

impl Run<'_> {
    /// Newton's iterations from `start` to the load factor `live.to`, the
    /// elements from the converged states of `state`. `live` tells each
    /// iteration.
    pub(super) fn iterate_yielding(
        &self,
        state: &mut State,
        start: Start,
        live: &mut LoadStep,
    ) -> Result<(Outcome, Vec<f64>), FeaError> {
        let to = live.to;
        let limit = self.settings.max_iterations;
        let goal = self.settings.tolerance;
        // The first correction moves the prescribed components.
        let moves = start.scale != to;
        let mut most = state.most;
        let began = Instant::now();
        let first = self.look(state, start.x, start.scale, to, true, most);
        state.elements_time += began.elapsed();
        let mut here = match first {
            Ok(place) => place,
            Err(Failure::Fatal(e)) => return Err(e),
            Err(Failure::Diverged(why)) => return Ok((Outcome::Failed(why), Vec::new())),
        };
        most = most.max(here.acting);
        let mut residuals = vec![here.relative];
        if unbounded(here.relative) {
            return Ok((grew(), residuals));
        }
        // The last stiffness that could be used, whether the next correction
        // takes the one where it starts instead, and the residual where that
        // was not positive definite, until it has halved.
        let mut kept: Option<Prepared> = None;
        let mut stale = true;
        let mut refused: Option<f64> = None;
        // Whether the last stiffness is known to be positive definite: by its
        // pivots, or by a correction solved to the last digits.
        let mut proven = false;
        let exact = self.solver.tolerance.max(CORRECTION);
        let digits = Aim::to(exact);
        let mut tangents = 0;
        for iteration in 1..=limit {
            let first = iteration == 1 && moves;
            if iteration > 1 {
                live.iteration = iteration;
                self.control.report_loop(LoopProgress::Load(*live));
            }
            let right: Vec<f64> = here
                .r
                .iter()
                .zip(&here.evaluation.prescribed)
                .map(|(r, p)| p - r)
                .collect();
            // The first correction moves the prescribed components: an elastic
            // body is in balance after it.
            let near = first || here.relative <= NEAR * goal;
            let before = residuals.len().checked_sub(2).map(|k| residuals[k]);
            let loose = Aim {
                tolerance: exactness(here.relative, before, goal).max(exact),
                rough: Rough(roughness(here.relative, before)),
            };
            let mut found = None;
            if kept.is_none() || ((stale || (near && !proven)) && refused.is_none()) {
                let began = Instant::now();
                let matrix = self.stiffness(state, &mut here);
                state.elements_time += began.elapsed();
                let matrix = match matrix {
                    Ok(matrix) => matrix,
                    Err(Failure::Fatal(e)) => return Err(e),
                    Err(Failure::Diverged(why)) => return Ok((Outcome::Failed(why), residuals)),
                };
                tangents += 1;
                // The one before stays at hand when both fit in the memory.
                let before = kept
                    .take()
                    .filter(|k| k.memory().saturating_mul(2) <= self.solver.memory_limit);
                let held = before.as_ref().map_or(0, Prepared::memory);
                let aim = if near { digits } else { loose };
                match self.solve_with(state, matrix, held, &here, &right, to, aim)? {
                    (Solved::Correction(dx), prepared) => {
                        found = Some(dx);
                        proven = near
                            || prepared
                                .as_ref()
                                .is_some_and(|p| p.method() == Method::Direct);
                        kept = prepared;
                    }
                    (Solved::Unusable(why), _) => {
                        if before.is_none() {
                            return Ok((Outcome::Failed(why), residuals));
                        }
                        kept = before;
                        refused = Some(here.relative);
                    }
                }
            }
            let dx = match (found, &kept) {
                (Some(dx), _) => dx,
                (None, Some(prepared)) => {
                    let aim = if near && !proven { digits } else { loose };
                    match self.correction(state, prepared, &here, &right, to, aim)? {
                        Solved::Correction(dx) => {
                            proven |= near;
                            dx
                        }
                        Solved::Unusable(why) => return Ok((Outcome::Failed(why), residuals)),
                    }
                }
                (None, None) => return Ok((Outcome::Failed(singular()), residuals)),
            };
            let began = Instant::now();
            let taken = if first {
                let x = moved(&here.x, &dx, 1.0);
                self.look(state, x, to, to, false, most)
                    .map(|place| Some((1.0, place)))
            } else {
                self.along(state, &here, &dx, dot(&right, &dx), to, most)
                    .map_err(Failure::Fatal)
            };
            state.elements_time += began.elapsed();
            let (share, next) = match taken {
                Ok(Some(taken)) => taken,
                Ok(None) => {
                    return Ok((
                        Outcome::Failed("an element turned inside out".to_string()),
                        residuals,
                    ));
                }
                Err(Failure::Fatal(e)) => return Err(e),
                Err(Failure::Diverged(why)) => return Ok((Outcome::Failed(why), residuals)),
            };
            most = most.max(next.acting);
            state.reached.clone_from(&next.u);
            residuals.push(next.relative);
            if unbounded(next.relative) {
                return Ok((grew(), residuals));
            }
            if next.relative <= goal {
                return Ok((
                    Outcome::Converged(Box::new(Converged {
                        x: next.x,
                        pressures: Vec::new(),
                        u: next.u,
                        states: next.evaluation.states,
                        residual: next.residual,
                        iterations: iteration,
                        tangents,
                        contact: None,
                        known: Known::new(),
                    })),
                    residuals,
                ));
            }
            let whole = share == 1.0 && !first && iteration + REUSES < limit;
            stale = !(whole && serves(here.relative, next.relative, goal));
            if let Some(size) = refused {
                if next.relative <= 0.5 * size {
                    refused = None;
                } else if residuals.len() > PACE
                    && next.relative > 0.5 * residuals[residuals.len() - PACE]
                {
                    return Ok((Outcome::Failed(singular()), residuals));
                }
            }
            here = next;
        }
        Ok((
            Outcome::Failed(format!(
                "the out-of-balance forces did not fall below the tolerance in {limit} iterations"
            )),
            residuals,
        ))
    }

    /// The forces at the free components `x`, the prescribed ones at `scale`
    /// times their full values, under the loads at the factor `to`; the
    /// tangent and what moving the prescribed components on to `to` adds to
    /// the right-hand side when `tangent`. `most`: the largest forces met so
    /// far.
    fn look(
        &self,
        state: &State,
        x: Vec<f64>,
        scale: f64,
        to: f64,
        tangent: bool,
        most: f64,
    ) -> Result<Place, Failure> {
        let step = to - scale;
        let Balance {
            u,
            bases,
            evaluation,
            external,
            residual,
            r,
            ..
        } = self.balance(&x, scale, to, &state.states, &[], None, tangent, step)?;
        let forces = norm(&self.system.to_equations(&bases, &external))
            .max(total_size(&evaluation.internal));
        let acting = forces.max(norm(&evaluation.prescribed));
        // A part that only turns on its pin ends without any forces, and
        // rounding is all that is left of them.
        let over = forces.max(1e-6 * most.max(acting));
        let size = norm(&r);
        let relative = if over > 0.0 {
            size / over
        } else if size == 0.0 {
            0.0
        } else {
            f64::INFINITY
        };
        Ok(Place {
            x,
            u,
            bases,
            evaluation,
            residual,
            r,
            acting,
            relative,
        })
    }

    /// The tangent at `here`, calculated there unless the place was looked at
    /// with it.
    fn stiffness(&self, state: &State, here: &mut Place) -> Result<CsrMatrix, Failure> {
        let mut matrix = match here.evaluation.matrix.take() {
            Some(matrix) => matrix,
            None => self
                .evaluate(&here.u, &here.bases, &state.states, &[], true, 0.0)?
                .matrix
                .expect("the tangent was asked for"),
        };
        // The circle's own part of the tangent: where the pin pushes a
        // node, its direction turns with the arc.
        for pin in &self.system.on_pins {
            let push = v3::dot(here.residual[pin.node], here.bases[pin.node].axes[0]);
            matrix.add(pin.equation, pin.equation, -push / pin.radius);
        }
        Ok(matrix)
    }

    /// The correction the stiffness `matrix` gives at `here`, solved as
    /// exactly as `aim` says, and the stiffness ready for more of them; `held`
    /// bytes are taken by another one meanwhile.
    #[allow(clippy::too_many_arguments)]
    fn solve_with(
        &self,
        state: &mut State,
        matrix: CsrMatrix,
        held: u64,
        here: &Place,
        right: &[f64],
        to: f64,
        aim: Aim,
    ) -> Result<(Solved, Option<Prepared>), FeaError> {
        // The linear solver's stages would hide the load step's
        // (mitcad#6789).
        let inner = self.control.quiet();
        let settings = SolverSettings {
            tolerance: self.solver.tolerance.max(CORRECTION),
            ..*self.solver
        };
        let began = Instant::now();
        let plan = self.plan_of(&matrix, &inner)?;
        let name = |number: usize| self.system.owner[number];
        let near = Some(self.near);
        let prepared = solver::prepare_planned(matrix, plan, &settings, &inner, &name, near);
        state.solver_time += began.elapsed();
        state.preparing += began.elapsed();
        state.stiffnesses += 1;
        let prepared = match prepared {
            Ok(prepared) => prepared,
            Err(FeaError::Singular { .. }) => return Ok((Solved::Unusable(singular()), None)),
            Err(e) => return Err(e),
        };
        state.method = prepared.method();
        state.memory = state.memory.max(prepared.memory().saturating_add(held));
        prepared.device().clone_into(&mut state.device);
        state.gpu_full = prepared.gpu_full();
        let solved = self.correction(state, &prepared, here, right, to, aim)?;
        Ok((solved, Some(prepared)))
    }

    /// The correction from `here` with a stiffness that is ready, solved as
    /// `aim` says, the loads that turn with their faces taken in as they are
    /// at `here`. Whether the body stands with those is read from small
    /// differences of their answers, so they are solved to the last digits.
    fn correction(
        &self,
        state: &mut State,
        prepared: &Prepared,
        here: &Place,
        right: &[f64],
        to: f64,
        aim: Aim,
    ) -> Result<Solved, FeaError> {
        let began = Instant::now();
        let inner = self.control.quiet();
        let turning = self.loading.turning(self.mesh(), &here.u, to)?;
        let columns: Vec<Vec<f64>> = turning
            .iter()
            .flat_map(|t| &t.unit_moments)
            .map(|forces| self.system.to_equations(&here.bases, forces))
            .collect();
        let blocks: Vec<[Vec3; 3]> = turning.iter().map(|t| t.d).collect();
        let aim = if columns.is_empty() {
            aim
        } else {
            Aim::to(self.solver.tolerance.max(CORRECTION))
        };
        let mut iterations = 0;
        let mut solve = |b: &[f64]| -> Result<Vec<f64>, FeaError> {
            let (z, more) = prepared.solve_to(b, aim, &inner)?;
            iterations += more;
            Ok(z)
        };
        let solved = solve(right).and_then(|dx| {
            if columns.is_empty() {
                Ok(Some(dx))
            } else {
                carried::corrected(dx, &columns, &blocks, &mut solve)
            }
        });
        state.linear_iterations += iterations;
        state.solver_time += began.elapsed();
        match solved {
            Ok(Some(dx)) => Ok(Solved::Correction(dx)),
            Ok(None) | Err(FeaError::Singular { .. }) => Ok(Solved::Unusable(singular())),
            Err(e @ FeaError::NotConverged { .. }) => Ok(Solved::Unusable(e.to_string())),
            Err(e) => Err(e),
        }
    }

    /// The share of the correction `dx` from `here` to take and the place it
    /// leads to: all of it, or when that goes well past the balance where the
    /// forces out of balance do no more work along it (`slope` is the work at
    /// its start); none when an element turns inside out however short it is.
    fn along(
        &self,
        state: &State,
        here: &Place,
        dx: &[f64],
        slope: f64,
        to: f64,
        most: f64,
    ) -> Result<Option<(f64, Place)>, FeaError> {
        let limit = LEFT * slope;
        let mut found = None;
        // The furthest place known where the forces still push along the
        // correction, and the nearest where they push back (without its work
        // when it is no state of the body).
        let mut low = (0.0, slope);
        let mut high: Option<(f64, Option<f64>)> = None;
        let mut share = 1.0;
        for _ in 0..SEARCHES {
            self.control.check()?;
            match self.look(state, moved(&here.x, dx, share), to, to, false, most) {
                Ok(place) => {
                    let work = -dot(&place.r, dx);
                    if work.is_finite() {
                        found = Some((share, place));
                        let whole = share == 1.0;
                        if slope <= 0.0 || (work >= -limit && (whole || work <= limit)) {
                            break;
                        }
                        if work > 0.0 {
                            low = (share, work);
                        } else {
                            high = Some((share, Some(work)));
                        }
                    } else {
                        high = Some((share, None));
                    }
                }
                Err(Failure::Diverged(_)) => high = Some((share, None)),
                Err(Failure::Fatal(e)) => return Err(e),
            }
            let Some((end, there)) = high else {
                break;
            };
            let part = there.map_or(0.5, |work| low.1 / (low.1 - work));
            share = low.0 + part.clamp(0.1, 0.9) * (end - low.0);
        }
        Ok(found)
    }
}

/// `share` of the way `dx` from `x`.
fn moved(x: &[f64], dx: &[f64], share: f64) -> Vec<f64> {
    x.iter().zip(dx).map(|(x, d)| x + share * d).collect()
}

fn unbounded(relative: f64) -> bool {
    !relative.is_finite() || relative > 1e10
}

fn grew() -> Outcome {
    Outcome::Failed("the out-of-balance forces grew without bound".to_string())
}

fn singular() -> String {
    "the stiffness became singular: the structure may have collapsed, or a material yielded through"
        .to_string()
}

/// Whether a stiffness whose last correction took the residual from `before`
/// to `after` reaches `goal` with [`REUSES`] more at that rate.
fn serves(before: f64, after: f64, goal: f64) -> bool {
    before > 0.0 && after * (after / before).powi(REUSES as i32) <= goal
}

/// The share of a correction that may be left where the residual is `relative`
/// and was `before` an iteration ago: a tenth of what the correction will leave
/// anyway, the square of what the last one left (Eisenstat and Walker's second
/// choice).
fn roughness(relative: f64, before: Option<f64>) -> f64 {
    let left = match before {
        Some(before) if before > 0.0 => (relative / before).min(1.0),
        _ => 1.0,
    };
    0.1 * left * left
}

/// The tolerance of the same correction by its residual alone, no further than
/// to a tenth of the `goal`.
fn exactness(relative: f64, before: Option<f64>, goal: f64) -> f64 {
    roughness(relative, before)
        .max(0.1 * goal / relative)
        .clamp(CORRECTION, LOOSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_correction_is_as_exact_as_its_iteration_can_use() {
        // The forces hardly fall, or there was nothing to fall from.
        assert_eq!(exactness(0.85, Some(0.95), 1e-6), LOOSE);
        assert_eq!(exactness(0.95, Some(0.0), 1e-6), LOOSE);
        assert_eq!(exactness(0.95, None, 1e-6), LOOSE);
        // Newton's last iterations: 1e-2, 1e-4, then the tolerance.
        let next = exactness(1e-4, Some(1e-2), 1e-9);
        assert!((next - 1e-5).abs() < 1e-12, "{next}");
        // No further than the tolerance needs.
        assert_eq!(exactness(1e-5, Some(1e-2), 1e-6), LOOSE);
        // A tenth of a correction may be left at most, also when they grew.
        assert_eq!(roughness(0.95, Some(0.9)), 0.1);
    }

    #[test]
    fn a_stiffness_serves_while_the_forces_fall_fast() {
        // 1e-2, then 1e-4, 1e-6 and 1e-8.
        assert!(serves(1.0, 1e-2, 1e-6));
        // A half each time takes twenty more.
        assert!(!serves(0.2, 0.1, 1e-6));
        // It grew, and there was nothing to fall from.
        assert!(!serves(0.1, 0.2, 1e-6));
        assert!(!serves(0.0, 0.0, 1e-6));
    }
}
