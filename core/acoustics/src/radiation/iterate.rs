// SPDX-License-Identifier: MIT
//! The iteration: GMRES (Saad and Schultz, 1986) with the products worked
//! out as they are needed, and a preconditioner of the exact integrals
//! within small clusters of elements.
//!
//! Burton and Miller's system is well-conditioned at the frequencies it is
//! solved iteratively for; what is stiff in it is the second derivative
//! between neighbours, which the clusters' own factors take away (block
//! Jacobi). A sphere takes 10 to 16 steps with it from `ka` 0.5 to 12.
//!
//! **Precision:** the products are in single precision. Between two slivers
//! side by side the kernel is some 10⁴ times the whole row, and what cancels
//! there leaves a residual that no step makes smaller: 2·10⁻⁵ of the right
//! side for two of 0.05 mm² whose middles are 0.2 mm apart. The residual is
//! then worked out in double and the steps go on from it (iterative
//! refinement: Higham, "Accuracy and Stability of Numerical Algorithms",
//! chapter 12), since the correction needs only a few digits of its own.

use rayon::prelude::*;

use super::assemble::{Far, Near, Side, Sources};
use crate::Complex;
use crate::control::Brake;
use crate::dense::{Factor, Square};
use crate::error::{AcousticsError, setup};
use crate::vector::Vector;

/// The most elements of a cluster.
const CLUSTER: usize = 64;

/// The steps before the iteration starts again from where it is.
const RESTART: usize = 60;

/// The most steps in all.
const MOST: usize = 600;

/// The clusters with their factors.
pub(super) struct Clusters {
    clusters: Vec<(Vec<u32>, Factor)>,
}

/// The elements halved along their longest side until each part is small.
fn halved(centres: &[Vector]) -> Vec<Vec<u32>> {
    let mut whole = vec![(0..centres.len() as u32).collect::<Vec<u32>>()];
    let mut done = Vec::new();
    while let Some(mut part) = whole.pop() {
        if part.len() <= CLUSTER {
            done.push(part);
            continue;
        }
        let wide = |axis: usize| {
            let along = part.iter().map(|index| centres[*index as usize][axis]);
            let (low, high) = along.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
                (l.min(v), h.max(v))
            });
            high - low
        };
        let axis = (0..3)
            .max_by(|a, b| wide(*a).total_cmp(&wide(*b)))
            .unwrap_or(0);
        let half = part.len() / 2;
        part.select_nth_unstable_by(half, |a, b| {
            centres[*a as usize][axis].total_cmp(&centres[*b as usize][axis])
        });
        let other = part.split_off(half);
        whole.push(part);
        whole.push(other);
    }
    done
}

impl Clusters {
    pub(super) fn new(
        sources: &Sources<'_>,
        near: &Near,
        brake: Brake<'_>,
    ) -> Result<Self, AcousticsError> {
        let parts = halved(&sources.part.elements.centres);
        let clusters: Option<Vec<(Vec<u32>, Factor)>> = parts
            .into_par_iter()
            .map(|mut part| {
                part.sort_unstable();
                let mut square = Square::zeros(part.len());
                for (i, row) in part.iter().enumerate() {
                    for (j, column) in part.iter().enumerate() {
                        for image in &sources.part.images {
                            let [value, _] = sources.far(image, *row as usize, *column as usize);
                            square.add(i, j, value);
                        }
                    }
                    near.row(*row as usize, &mut |column, value| {
                        if let Ok(j) = part.binary_search(&(column as u32)) {
                            square.add(i, j, value);
                        }
                    });
                }
                square.factor().map(|factor| (part, factor))
            })
            .collect();
        brake.check()?;
        match clusters {
            Some(clusters) => Ok(Self { clusters }),
            None => setup("the radiation has no solution on this outer surface"),
        }
    }

    fn solve(&self, x: &[Complex]) -> Vec<Complex> {
        let solved: Vec<Vec<Complex>> = self
            .clusters
            .par_iter()
            .map(|(part, factor)| {
                let own: Vec<Complex> = part.iter().map(|index| x[*index as usize]).collect();
                factor.solve(&own)
            })
            .collect();
        let mut y = vec![Complex::new(0.0, 0.0); x.len()];
        for ((part, _), values) in self.clusters.iter().zip(solved) {
            for (index, value) in part.iter().zip(values) {
                y[*index as usize] = value;
            }
        }
        y
    }
}

/// The whole product of one side: the rest's and the near integrals'.
pub(super) fn whole(
    far: &mut dyn Far,
    near: &Near,
    side: Side,
    x: &[Complex],
    brake: Brake<'_>,
) -> Result<Vec<Complex>, AcousticsError> {
    let mut y = far.product(side, x, brake)?;
    near.add(side, x, &mut y);
    Ok(y)
}

fn size(x: &[Complex]) -> f64 {
    x.iter().map(|v| v.norm_sqr()).sum::<f64>().sqrt()
}

/// `a* · b`.
fn product(a: &[Complex], b: &[Complex]) -> Complex {
    a.iter().zip(b).map(|(a, b)| a.conj() * b).sum()
}

/// `y += factor x`.
fn add(y: &mut [Complex], x: &[Complex], factor: Complex) {
    for (y, x) in y.iter_mut().zip(x) {
        *y += factor * x;
    }
}

/// Solves for the pressure of one right-hand side to a relative residual of
/// `tolerance`: the pressure and the steps it took. `far` has the products
/// of `sources`. The error's frequency is the caller's to fill in.
pub(super) fn solve(
    sources: &Sources<'_>,
    far: &mut dyn Far,
    near: &Near,
    clusters: &Clusters,
    b: &[Complex],
    tolerance: f64,
    brake: Brake<'_>,
) -> Result<(Vec<Complex>, usize), AcousticsError> {
    let none = Complex::new(0.0, 0.0);
    let mut x = vec![none; b.len()];
    let whole_size = size(b);
    if whole_size == 0.0 {
        return Ok((x, 0));
    }
    let goal = tolerance * whole_size;
    let mut rest = b.to_vec();
    let mut steps = 0;
    let mut last = f64::INFINITY;
    let mut in_double = false;
    loop {
        let beta = size(&rest);
        // A residual worked out anew may lie a little over the goal that
        // the iteration's own had reached.
        if beta <= 1.5 * goal {
            return Ok((x, steps));
        }
        let stands = beta > 0.9 * last;
        if beta.is_nan() || steps >= MOST || (stands && in_double) {
            return Err(AcousticsError::NotConverged {
                frequency: 0.0,
                residual: beta / whole_size,
            });
        }
        if stands {
            // As far as single precision goes.
            in_double = true;
            last = f64::INFINITY;
            rest = left_of(b, sources.product(near, &x, brake)?);
            continue;
        }
        last = beta;
        let scaled = |v: &[Complex], size: f64| -> Vec<Complex> {
            v.iter().map(|v| v * (1.0 / size)).collect()
        };
        let mut basis = vec![scaled(&rest, beta)];
        let mut answers: Vec<Vec<Complex>> = Vec::new();
        // The columns of the triangle the rotations leave, the rotations,
        // and the residual turned with them.
        let mut triangle: Vec<Vec<Complex>> = Vec::new();
        let mut turns: Vec<(f64, Complex)> = Vec::new();
        let mut turned = vec![Complex::from(beta)];
        while triangle.len() < RESTART && steps < MOST {
            let at = triangle.len();
            let answer = clusters.solve(&basis[at]);
            let mut next = whole(far, near, Side::Pressure, &answer, brake)?;
            answers.push(answer);
            steps += 1;
            let mut column = vec![none; at + 1];
            for _ in 0..2 {
                for (share, one) in column.iter_mut().zip(&basis) {
                    let along = product(one, &next);
                    add(&mut next, one, -along);
                    *share += along;
                }
            }
            let left = size(&next);
            for (place, (c, s)) in turns.iter().enumerate() {
                let (a, b) = (column[place], column[place + 1]);
                column[place] = a * c + s * b;
                column[place + 1] = b * c - s.conj() * a;
            }
            // The rotation that takes `left` into the diagonal.
            let own = column[at];
            let long = own.norm().hypot(left);
            if long == 0.0 {
                break;
            }
            let (c, s) = if own.norm() == 0.0 {
                (0.0, Complex::new(1.0, 0.0))
            } else {
                (own.norm() / long, own / own.norm() * (left / long))
            };
            column[at] = own * c + s * left;
            turns.push((c, s));
            let now = turned[at];
            turned[at] = now * c;
            turned.push(-s.conj() * now);
            triangle.push(column);
            if turned[at + 1].norm() <= goal || left <= 1e-14 * whole_size {
                break;
            }
            basis.push(scaled(&next, left));
        }
        // Back through the triangle.
        let m = triangle.len();
        let mut shares = turned[..m].to_vec();
        for row in (0..m).rev() {
            let mut sum = shares[row];
            for column in row + 1..m {
                sum -= triangle[column][row] * shares[column];
            }
            shares[row] = sum / triangle[row][row];
        }
        for (answer, share) in answers.iter().zip(&shares) {
            add(&mut x, answer, *share);
        }
        let there = if in_double {
            sources.product(near, &x, brake)?
        } else {
            whole(far, near, Side::Pressure, &x, brake)?
        };
        rest = left_of(b, there);
    }
}

/// `b` less the product.
fn left_of(b: &[Complex], product: Vec<Complex>) -> Vec<Complex> {
    b.iter().zip(&product).map(|(b, a)| b - a).collect()
}
