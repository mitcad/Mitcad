// SPDX-License-Identifier: MIT
//! A shape's step made to keep its displacement (mitcad#6645), for the
//! lightest shape.
//!
//! A stress is a matter of its place, so a surface may grow by it place by
//! place ([`super::growth`]). How far a loaded face moves is a matter of the
//! whole shape: a straight bar and one bent by a twentieth of its thickness
//! have nearly the same stresses, but the pull moves the bent one's end
//! sideways too. So the step that the stresses ask for gets the least more
//! with which the loaded faces keep their limit:
//!
//! - **How far they move** is measured on the body itself, as a vector per
//!   load case. **How it changes** with each voxel's value comes from the
//!   voxels: three adjoint solves per load case, one along each axis
//!   ([`super::lightest_shape`]).
//! - **By the vector, not its length:** sideways movement adds to the length
//!   by its square, so a step by the length's own slope would bend the bar
//!   the other way.
//! - **The least more** ([`least_more`]) is the smallest sum of squares, each
//!   weighed by how much its place may change, with which every load case's
//!   vector, taken as linear, is no longer than its limit: a convex problem.
//!   Its dual has three unknowns per load case and is solved by Newton's method
//!   (S. Boyd and L. Vandenberghe, "Convex Optimization", Cambridge University
//!   Press, 2004, chapters 5 and 9), one load case after the other.
//!
//! The stresses' steps take material away wherever little is used, these give
//! it back where it helps the most: what stays has the same use everywhere, as
//! the least material for a stiffness has (W. Prager and J. E. Taylor,
//! "Problems of optimal structural design", J. Appl. Mech. 35, 1968).

use mitcad_vec3::{self as v3, Vec3};

/// A load case's movement: that of its loaded node that moves the farthest,
/// and by how much each of its parts changes with each variable, both over the
/// limit.
pub struct Movement {
    pub now: Vec3,
    pub slopes: [Vec<f64>; 3],
}

/// The most sweeps over the load cases and Newton steps of each, and how near
/// to its limit a movement is brought.
const SWEEPS: usize = 20;
const NEWTON_STEPS: usize = 40;
const NEAR_ENOUGH: f64 = 1e-3;

/// The dual's value at some multipliers, with the step that belongs to them.
struct Dual {
    value: f64,
    step: Vec<f64>,
    /// Whether each variable's step is between its bounds.
    free: Vec<bool>,
    /// The movements after the step.
    after: Vec<Vec3>,
}

/// The step nearest to `asked`, nowhere under it nor over `most`, after which
/// no movement is longer than 1. `weight` is how much each variable may change
/// (0: not at all). Where the bounds do not allow that, the movements come as
/// near as they do.
pub fn least_more(asked: &[f64], most: &[f64], weight: &[f64], movements: &[Movement]) -> Vec<f64> {
    let dual = |multipliers: &[Vec3]| -> Dual {
        let mut dual = Dual {
            value: 0.0,
            step: asked.to_vec(),
            free: vec![false; asked.len()],
            after: movements.iter().map(|m| m.now).collect(),
        };
        for (i, step) in dual.step.iter_mut().enumerate() {
            if weight[i] <= 0.0 || most[i] <= asked[i] {
                continue;
            }
            let pull: f64 = movements
                .iter()
                .zip(multipliers)
                .map(|(m, by)| (0..3).map(|d| by[d] * m.slopes[d][i]).sum::<f64>())
                .sum();
            let more = -weight[i] * pull;
            if more > 0.0 {
                dual.free[i] = asked[i] + more < most[i];
                let more = more.min(most[i] - asked[i]);
                *step += more;
                dual.value += more * more / (2.0 * weight[i]);
            }
        }
        for ((after, m), by) in dual.after.iter_mut().zip(movements).zip(multipliers) {
            for (d, after) in after.iter_mut().enumerate() {
                *after += m.slopes[d]
                    .iter()
                    .zip(&dual.step)
                    .map(|(slope, step)| slope * step)
                    .sum::<f64>();
            }
            dual.value += v3::dot(*by, *after) - v3::norm(*by);
        }
        dual
    };
    let mut multipliers = vec![[0.0; 3]; movements.len()];
    for _ in 0..SWEEPS {
        let before = multipliers.clone();
        for (case, movement) in movements.iter().enumerate() {
            let mut without = multipliers.clone();
            without[case] = [0.0; 3];
            let at = dual(&without).after[case];
            if v3::norm(at) <= 1.0 {
                // The others keep it.
                multipliers = without;
                continue;
            }
            if multipliers[case] == [0.0; 3] {
                let sum: f64 = (0..weight.len())
                    .map(|i| {
                        let slope: f64 = movement.slopes.iter().map(|s| s[i] * s[i]).sum();
                        weight[i] * slope
                    })
                    .sum();
                if sum <= 0.0 {
                    // Nothing that may change moves it.
                    continue;
                }
                multipliers[case] = v3::scale(at, 1e-3 / sum);
            }
            climb(&dual, &mut multipliers, case, movement, weight);
        }
        let size = |all: &[Vec3]| all.iter().map(|m| v3::norm(*m)).fold(0.0, f64::max);
        let change = multipliers
            .iter()
            .zip(&before)
            .map(|(now, before)| v3::distance(*now, *before))
            .fold(0.0, f64::max);
        if change <= NEAR_ENOUGH * size(&multipliers) {
            break;
        }
    }
    dual(&multipliers).step
}

/// Raises the dual by the multipliers of one load case, by Newton's method.
fn climb(
    dual: &dyn Fn(&[Vec3]) -> Dual,
    multipliers: &mut [Vec3],
    case: usize,
    movement: &Movement,
    weight: &[f64],
) {
    for _ in 0..NEWTON_STEPS {
        let at = dual(multipliers);
        let by = multipliers[case];
        let size = v3::norm(by);
        let along = v3::scale(by, 1.0 / size);
        let slope = v3::sub(at.after[case], along);
        if v3::norm(slope) < NEAR_ENOUGH {
            return;
        }
        // All that may change has, and it still moves too far.
        if v3::dot(slope, along) > 0.0 && !at.free.contains(&true) {
            return;
        }
        // The dual's second derivatives with their signs turned.
        let mut curve = [[0.0; 3]; 3];
        for (i, _) in at.free.iter().enumerate().filter(|(_, free)| **free) {
            for (r, row) in curve.iter_mut().enumerate() {
                for (c, slot) in row.iter_mut().enumerate() {
                    *slot += weight[i] * movement.slopes[r][i] * movement.slopes[c][i];
                }
            }
        }
        for (r, row) in curve.iter_mut().enumerate() {
            for (slot, part) in row.iter_mut().zip(along) {
                *slot -= along[r] * part / size;
            }
            row[r] += 1.0 / size;
        }
        // Never quite flat along the multiplier.
        let least = 1e-9 * (curve[0][0] + curve[1][1] + curve[2][2]);
        for (d, row) in curve.iter_mut().enumerate() {
            row[d] += least;
        }
        let Some(step) = solved(&curve, slope) else {
            return;
        };
        let mut share = 1.0;
        loop {
            let mut next = multipliers.to_vec();
            next[case] = v3::add_scaled(by, step, share);
            if v3::norm(next[case]) > 0.0 && dual(&next).value > at.value {
                multipliers[case] = next[case];
                break;
            }
            share *= 0.5;
            if share < 1e-4 {
                return;
            }
        }
    }
}

/// `x` of `a x = b`, `a` symmetric; none when it is singular.
fn solved(a: &[Vec3; 3], b: Vec3) -> Option<Vec3> {
    let columns = [
        v3::cross(a[1], a[2]),
        v3::cross(a[2], a[0]),
        v3::cross(a[0], a[1]),
    ];
    let determinant = v3::dot(a[0], columns[0]);
    let x: Vec3 =
        std::array::from_fn(|d| (0..3).map(|r| columns[r][d] * b[r]).sum::<f64>() / determinant);
    x.iter().all(|v| v.is_finite()).then_some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(step: &[f64], movement: &Movement) -> Vec3 {
        std::array::from_fn(|d| {
            let change: f64 = movement.slopes[d]
                .iter()
                .zip(step)
                .map(|(s, x)| s * x)
                .sum();
            movement.now[d] + change
        })
    }

    #[test]
    fn a_shape_that_moves_too_far_gets_the_least_more() {
        // Four alike and one that does twice as much: the least sum of squares
        // gives by the slope, 0.1 over 4 · 0.5² + 1² in all.
        let slopes = vec![-0.5, -0.5, -0.5, -0.5, -1.0];
        let movements = [Movement {
            now: [1.1, 0.0, 0.0],
            slopes: [slopes.clone(), vec![0.0; 5], vec![0.0; 5]],
        }];
        let step = least_more(&[0.0; 5], &[0.2; 5], &[1.0; 5], &movements);
        for (step, slope) in step.iter().zip(&slopes) {
            assert!((step + 0.05 * slope).abs() < 1e-4, "{step} for {slope}");
        }
        // What may not change stays, and no step goes over its most.
        let step = least_more(
            &[0.0; 5],
            &[0.2, 0.2, 0.2, 0.2, 0.02],
            &[1.0, 1.0, 1.0, 0.0, 1.0],
            &movements,
        );
        assert_eq!(step[3], 0.0);
        assert!((step[4] - 0.02).abs() < 1e-12, "{step:?}");
        assert!((step[0] - 0.16 / 3.0).abs() < 1e-3, "{step:?}");
        // One that keeps its limit gets what was asked for.
        let asked = [-0.03; 5];
        let kept = [Movement {
            now: [0.8, 0.0, 0.0],
            slopes: [slopes, vec![0.0; 5], vec![0.0; 5]],
        }];
        assert_eq!(least_more(&asked, &[0.2; 5], &[1.0; 5], &kept), asked);
        assert_eq!(least_more(&asked, &[0.2; 5], &[1.0; 5], &[]), asked);
    }

    #[test]
    fn a_bent_bar_is_made_straight_and_not_bent_the_other_way() {
        // Pulled along X: its two sides both shorten it, and against each
        // other they move its end sideways, eight times as much.
        let movements = [Movement {
            now: [1.02, 0.4, 0.0],
            slopes: [vec![-0.5, -0.5], vec![-4.0, 4.0], vec![0.0; 2]],
        }];
        let step = least_more(&[-0.03; 2], &[0.2; 2], &[1.0; 2], &movements);
        let after = after(&step, &movements[0]);
        assert!((v3::norm(after) - 1.0).abs() < 2e-3, "{after:?}");
        assert!((-0.01..0.2).contains(&after[1]), "{after:?}");
        assert!(step[0] > step[1] && step[1] >= -0.03, "{step:?}");
    }

    #[test]
    fn every_load_case_keeps_its_limit() {
        let zero = || vec![0.0; 3];
        let movements = [
            Movement {
                now: [0.0, 1.1, 0.0],
                slopes: [zero(), vec![-1.0, 0.0, -0.4], zero()],
            },
            Movement {
                now: [0.0, 0.0, -1.2],
                slopes: [zero(), zero(), vec![0.0, 1.0, 0.4]],
            },
        ];
        let step = least_more(&[0.0; 3], &[0.3; 3], &[1.0; 3], &movements);
        for movement in &movements {
            let left = v3::norm(after(&step, movement));
            assert!((left - 1.0).abs() < 2e-3, "{left}");
        }
        // Out of reach: all there is.
        let far = [Movement {
            now: [5.0, 0.0, 0.0],
            slopes: [vec![-1.0; 3], zero(), zero()],
        }];
        let step = least_more(&[0.0; 3], &[0.3; 3], &[1.0; 3], &far);
        assert!(step.iter().all(|s| (s - 0.3).abs() < 1e-9), "{step:?}");
    }
}
