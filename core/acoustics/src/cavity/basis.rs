// SPDX-License-Identifier: MIT
//! The functions the air's pressure is made of: its standing waves, its
//! still answers to every moving part, and what is still missing of the
//! true answers over the whole range of frequencies.
//!
//! Standing waves of the air alone cannot follow the sound into damping
//! material: its density and with it the pressure's slope jump at the
//! material's face. A tube with wool at its end came out up to four times
//! wrong with them. So the basis is grown by the residuals: the air's own
//! problem is solved within the basis at frequencies over the whole range,
//! for each moving part, and where the elements' equations are not met well
//! enough the correction `P⁻¹ r` joins the basis, `P` the still air's matrix
//! with the material's middle density (a Davidson step; Saad, "Numerical
//! Methods for Large Eigenvalue Problems", 8.4). One to three rounds do, and
//! the residual says so at every use.

use rayon::ThreadPool;
use rayon::prelude::*;

use super::elements::Matrices;
use super::modes::{Solver, product, take_off};
use crate::Complex;
use crate::air::Air;
use crate::control::Control;
use crate::dense::Square;
use crate::error::{AcousticsError, setup};
use crate::material::miki;

/// The size of `P⁻¹ r` beside the answer's, in the norm of `P`, that is good
/// enough. What a moving part feels has the square of it.
const GOOD: f64 = 0.02;

/// The most rounds, and the most functions.
const ROUNDS: usize = 12;
const MOST: usize = 800;

/// The lowest frequency looked at, Hz.
const LOWEST: f64 = 20.0;

/// The frequencies looked at for one moving part, and for all together.
const LOOKS: usize = 40;
const ALL_LOOKS: usize = 400;

/// The damping material of a region: its part of the air's matrices, with
/// their pattern.
pub(super) struct Regional {
    pub(super) flow_resistivity: f64,
    pub(super) stiffness: Vec<f64>,
    pub(super) mass: Vec<f64>,
}

impl Regional {
    /// What its density and its stiffness add to the air's own matrices at
    /// a frequency: factors of its stiffness and its mass matrix, the
    /// second still to be taken times `−k²`.
    pub(super) fn more(flow_resistivity: f64, air: &Air, frequency: f64) -> [Complex; 2] {
        let fluid = miki(air, flow_resistivity, frequency);
        [
            air.density / fluid.density - 1.0,
            air.stiffness() / fluid.stiffness - 1.0,
        ]
    }

    /// Its stiffness matrix's factor in `P`: the middle of the range's.
    pub(super) fn middle(&self, air: &Air, highest: f64) -> f64 {
        let size = |f: f64| (Self::more(self.flow_resistivity, air, f)[0] + 1.0).norm();
        (size(LOWEST.min(highest)) * size(highest)).sqrt() - 1.0
    }
}

/// The air's matrices: whole, and of each damping material's region.
pub(super) struct AirSystem<'a> {
    pub(super) air: Air,
    pub(super) loss: f64,
    pub(super) matrices: &'a Matrices,
    pub(super) regional: &'a [Regional],
}

impl AirSystem<'_> {
    /// The products of a vector with each matrix: `K`, `M`, then those of
    /// each region.
    fn times(&self, x: &[f64]) -> Vec<Vec<f64>> {
        let mut all = vec![
            self.matrices.stiffness_times(x),
            self.matrices.mass_times(x),
        ];
        for region in self.regional {
            all.push(self.matrices.times(&region.stiffness, x));
            all.push(self.matrices.times(&region.mass, x));
        }
        all
    }

    /// The factor of each of these matrices in the air's problem at a
    /// frequency.
    fn shares(&self, frequency: f64) -> Vec<Complex> {
        let square = -self.air.wave_number(frequency).powi(2);
        let mut shares = vec![
            Complex::new(1.0, 0.0),
            Complex::new(1.0, -self.loss) * square,
        ];
        for region in self.regional {
            let [stiffness, mass] = Regional::more(region.flow_resistivity, &self.air, frequency);
            shares.extend([stiffness, mass * square]);
        }
        shares
    }
}

/// What a load's answer misses at a frequency: the load, how much beside
/// the answer, and the correction's real and imaginary part.
type Missing = (usize, f64, [Vec<f64>; 2]);

/// The functions with their products.
pub(super) struct Basis<'a> {
    air: &'a AirSystem<'a>,
    pub(super) functions: Vec<Vec<f64>>,
    /// By function, then by matrix ([`AirSystem::times`]).
    heavy: Vec<Vec<Vec<f64>>>,
    /// By matrix: its products between the functions i ≥ j, by rows.
    products: Vec<Vec<f64>>,
}

impl<'a> Basis<'a> {
    pub(super) fn new(air: &'a AirSystem<'a>) -> Self {
        Self {
            air,
            functions: Vec::new(),
            heavy: Vec::new(),
            products: vec![Vec::new(); 2 + 2 * air.regional.len()],
        }
    }

    /// Adds what a function has that the others have not, scaled to a size
    /// of 1; nothing when that is less than `least` of it.
    pub(super) fn take(&mut self, mut one: Vec<f64>, least: f64) {
        let matrices = self.air.matrices;
        let size = |one: &[f64]| product(one, &matrices.mass_times(one)).max(0.0).sqrt();
        let whole = size(&one);
        for _ in 0..2 {
            for (other, heavy) in self.functions.iter().zip(&self.heavy) {
                let share = product(&one, &heavy[1]);
                take_off(&mut one, other, share);
            }
        }
        let rest = size(&one);
        if rest.is_nan() || rest <= least * whole {
            return;
        }
        one.iter_mut().for_each(|v| *v /= rest);
        let heavy = self.air.times(&one);
        self.functions.push(one);
        for (products, heavy) in self.products.iter_mut().zip(&heavy) {
            products.extend(self.functions.iter().map(|other| product(other, heavy)));
        }
        self.heavy.push(heavy);
    }

    /// The products of one of the matrices between all functions, by rows.
    pub(super) fn whole(&self, matrix: usize) -> Vec<f64> {
        let count = self.functions.len();
        let mut whole = vec![0.0; count * count];
        for i in 0..count {
            for j in 0..=i {
                let value = self.products[matrix][i * (i + 1) / 2 + j];
                whole[i * count + j] = value;
                whole[j * count + i] = value;
            }
        }
        whole
    }

    /// The sum of the matrices' products times their shares.
    fn system(&self, shares: &[Complex]) -> Square {
        let count = self.functions.len();
        let mut system = Square::zeros(count);
        for (products, share) in self.products.iter().zip(shares) {
            let mut entries = products.iter();
            for i in 0..count {
                for (j, value) in entries.by_ref().take(i + 1).enumerate() {
                    system.add(i, j, share * value);
                    if j < i {
                        system.add(j, i, share * value);
                    }
                }
            }
        }
        system
    }

    /// The corrections at a frequency that are larger than [`GOOD`].
    fn missing(&self, loads: &[&Vec<f64>], weight: &Weight<'_>, frequency: f64) -> Vec<Missing> {
        let shares = self.air.shares(frequency);
        // Right at a wave of air without any loss there is no answer.
        let Some(factor) = self.system(&shares).factor() else {
            return Vec::new();
        };
        let norm = self.system(&weight.shares);
        let mut missing = Vec::new();
        for (index, load) in loads.iter().enumerate() {
            let right: Vec<Complex> = self
                .functions
                .iter()
                .map(|one| Complex::from(product(one, load)))
                .collect();
            let answer = factor.solve(&right);
            let mut rest = [(*load).clone(), vec![0.0; load.len()]];
            for (heavy, amount) in self.heavy.iter().zip(&answer) {
                for (heavy, share) in heavy.iter().zip(&shares) {
                    let times = amount * share;
                    take_off(&mut rest[0], heavy, times.re);
                    take_off(&mut rest[1], heavy, times.im);
                }
            }
            let mut correction = rest.clone();
            correction
                .iter_mut()
                .for_each(|part| weight.solver.solve(part));
            let off = product(&correction[0], &rest[0]) + product(&correction[1], &rest[1]);
            let size: f64 = (0..answer.len())
                .map(|row| {
                    let along: Complex =
                        norm.row(row).iter().zip(&answer).map(|(a, b)| a * b).sum();
                    (answer[row].conj() * along).re
                })
                .sum();
            let off = (off.max(0.0) / size.max(f64::MIN_POSITIVE)).sqrt();
            if off > GOOD {
                missing.push((index, off, correction));
            }
        }
        missing
    }

    /// Grows until every load's answer is good over the whole range.
    pub(super) fn grow(
        &mut self,
        loads: &[&Vec<f64>],
        weight: &Weight<'_>,
        highest: f64,
        threads: &ThreadPool,
        control: &Control,
    ) -> Result<(), AcousticsError> {
        if loads.is_empty() {
            return Ok(());
        }
        let looks = (ALL_LOOKS / loads.len()).clamp(8, LOOKS);
        let lowest = LOWEST.min(0.5 * highest);
        let mut frequencies: Vec<f64> = (0..looks / 2)
            .flat_map(|at| {
                let share = at as f64 / (looks / 2 - 1) as f64;
                [
                    lowest * (highest / lowest).powf(share),
                    lowest + (highest - lowest) * share,
                ]
            })
            .collect();
        frequencies.sort_by(f64::total_cmp);
        let brake = control.brake();
        for _ in 0..ROUNDS {
            control.check()?;
            let this = &*self;
            let missing: Vec<Vec<Missing>> = threads.install(|| {
                frequencies
                    .par_iter()
                    .map(|frequency| {
                        if brake.pressed() {
                            return Vec::new();
                        }
                        this.missing(loads, weight, *frequency)
                    })
                    .collect()
            });
            control.check()?;
            if missing.iter().all(Vec::is_empty) {
                return Ok(());
            }
            // For each load the worst place, and the next worst one that is
            // not beside it.
            let mut all: Vec<(usize, Missing)> = Vec::new();
            for (place, some) in missing.into_iter().enumerate() {
                all.extend(some.into_iter().map(|one| (place, one)));
            }
            all.sort_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
            let mut taken: Vec<(usize, usize)> = Vec::new();
            for (place, (load, _, parts)) in all {
                let own = taken.iter().filter(|(one, _)| *one == load);
                let mut beside = own.clone().map(|(_, other)| other.abs_diff(place));
                if own.count() == 2 || beside.any(|apart| apart < looks / 6 + 1) {
                    continue;
                }
                taken.push((load, place));
                for part in parts {
                    self.take(part, 1e-3);
                }
                if self.functions.len() > MOST {
                    return too_much();
                }
            }
        }
        too_much()
    }
}

fn too_much<T>() -> Result<T, AcousticsError> {
    setup(
        "the air inside the box could not be calculated up to its highest frequency: choose a lower one",
    )
}

/// `P`: its factors, and the share of each of the air's matrices in it.
pub(super) struct Weight<'a> {
    pub(super) solver: &'a Solver,
    pub(super) shares: Vec<Complex>,
}
