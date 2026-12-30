// SPDX-License-Identifier: MIT
//! The products on the CPU, in single precision and in lanes the compiler
//! turns into vector instructions; the sums go on in double.
//!
//! Single precision is enough: a way between two centroids has seven digits
//! and its phase, up to some 200 rad across a box at 20 kHz, five after the
//! point, while the goal of 0.05 dB between the ways of solving is half a
//! percent. The parts where digits would cancel, the near integrals, are in
//! double (`near`), and so is the residual of a surface with slivers
//! (`iterate`). The sine and the cosine are worked out here from the
//! turn that is left of the phase, the same way as in the GPU's shader,
//! whose own are only held to 2⁻¹¹ (WGSL, "Accuracy of built-in functions").

use rayon::prelude::*;

use super::assemble::{Far, Flat, Side, Sources};
use super::kernel::Waves;
use crate::Complex;
use crate::control::Brake;
use crate::error::AcousticsError;

/// Numbers side by side.
const LANES: usize = 16;

/// Sources summed in single precision before the sum goes on in double.
const RUN: usize = 1024;

/// The rows a thread takes before it looks at the cancel flag.
const ROWS: usize = 16;

/// The sources as arrays of numbers.
struct Lanes {
    x: Vec<f32>,
    y: Vec<f32>,
    z: Vec<f32>,
    nx: Vec<f32>,
    ny: Vec<f32>,
    nz: Vec<f32>,
    weight: Vec<f32>,
}

pub(super) struct Cpu {
    lanes: Lanes,
    count: usize,
    waves: Waves,
}

impl Cpu {
    pub(super) fn new(sources: &Sources<'_>) -> Self {
        Self::of(&Flat::new(sources), sources.waves)
    }

    pub(super) fn of(flat: &Flat, waves: Waves) -> Self {
        // Whole lanes: the rest are sources of no weight.
        let whole = flat.places.len().next_multiple_of(LANES);
        let column = |from: &[[f32; 4]], part: usize| -> Vec<f32> {
            let mut values: Vec<f32> = from.iter().map(|one| one[part]).collect();
            values.resize(whole, 0.0);
            values
        };
        Self {
            lanes: Lanes {
                x: column(&flat.places, 0),
                y: column(&flat.places, 1),
                z: column(&flat.places, 2),
                weight: column(&flat.places, 3),
                nx: column(&flat.normals, 0),
                ny: column(&flat.normals, 1),
                nz: column(&flat.normals, 2),
            },
            count: flat.count,
            waves,
        }
    }

    /// The sum over every source for one row, the sources' values times
    /// their weights in `re` and `im`.
    fn row(&self, side: Side, row: usize, re: &[f32], im: &[f32]) -> Complex {
        let l = &self.lanes;
        let at = [
            l.x[row], l.y[row], l.z[row], l.nx[row], l.ny[row], l.nz[row],
        ];
        let (k, beta) = (self.waves.k as f32, self.waves.beta as f32);
        let mut whole = Complex::new(0.0, 0.0);
        for first in (0..re.len()).step_by(RUN) {
            let end = (first + RUN).min(re.len());
            let mut sums = [[0.0f32; LANES]; 2];
            for from in (first..end).step_by(LANES) {
                let part = from..from + LANES;
                let block = Block {
                    x: lane(&l.x[part.clone()]),
                    y: lane(&l.y[part.clone()]),
                    z: lane(&l.z[part.clone()]),
                    nx: lane(&l.nx[part.clone()]),
                    ny: lane(&l.ny[part.clone()]),
                    nz: lane(&l.nz[part.clone()]),
                    re: lane(&re[part.clone()]),
                    im: lane(&im[part]),
                };
                match side {
                    Side::Pressure => block.add::<true>(&at, k, beta, &mut sums),
                    Side::Speed => block.add::<false>(&at, k, beta, &mut sums),
                }
            }
            let sum = |lane: &[f32; LANES]| lane.iter().map(|v| f64::from(*v)).sum::<f64>();
            whole += Complex::new(sum(&sums[0]), sum(&sums[1]));
        }
        whole
    }
}

fn lane(values: &[f32]) -> [f32; LANES] {
    let mut lane = [0.0; LANES];
    lane.copy_from_slice(values);
    lane
}

struct Block {
    x: [f32; LANES],
    y: [f32; LANES],
    z: [f32; LANES],
    nx: [f32; LANES],
    ny: [f32; LANES],
    nz: [f32; LANES],
    re: [f32; LANES],
    im: [f32; LANES],
}

impl Block {
    #[inline(always)]
    fn add<const PRESSURE: bool>(
        &self,
        at: &[f32; 6],
        k: f32,
        beta: f32,
        sums: &mut [[f32; LANES]; 2],
    ) {
        let turn = k * std::f32::consts::FRAC_1_PI * 0.5;
        for i in 0..LANES {
            let (dx, dy, dz) = (at[0] - self.x[i], at[1] - self.y[i], at[2] - self.z[i]);
            let square = dx * dx + dy * dy + dz * dz;
            // The element itself, and the empty rest of the last lane.
            let there = if square > 0.0 { 1.0f32 } else { 0.0 };
            let inverse = there / (square + (1.0 - there)).sqrt();
            let (sine, cosine) = circle(turn * square * inverse);
            let of_x = (dx * at[3] + dy * at[4] + dz * at[5]) * inverse;
            let (fr, fi) = if PRESSURE {
                let of_y = -(dx * self.nx[i] + dy * self.ny[i] + dz * self.nz[i]) * inverse;
                let facing = at[3] * self.nx[i] + at[4] * self.ny[i] + at[5] * self.nz[i];
                let both = of_x * of_y;
                let square = inverse * inverse;
                let real = (3.0 * square - k * k) * both + square * facing;
                let imaginary = k * inverse * (3.0 * both + facing);
                (beta * imaginary - inverse * of_y, -beta * real - k * of_y)
            } else {
                (1.0 - beta * k * of_x, beta * inverse * of_x)
            };
            // Times e^{−jkr} / 4πr.
            let g = inverse * (0.25 * std::f32::consts::FRAC_1_PI);
            let gr = g * (fr * cosine + fi * sine);
            let gi = g * (fi * cosine - fr * sine);
            sums[0][i] += gr * self.re[i] - gi * self.im[i];
            sums[1][i] += gr * self.im[i] + gi * self.re[i];
        }
    }
}

/// The sine and the cosine of so many turns: from half the angle of what is
/// left of whole turns, by their series, to about 2e-7.
#[inline(always)]
fn circle(turns: f32) -> (f32, f32) {
    // Adding and taking away 1.5 · 2²³ rounds to a whole number.
    const WHOLE: f32 = 12_582_912.0;
    let left = turns - ((turns + WHOLE) - WHOLE);
    let a = left * std::f32::consts::PI;
    let s = a * a;
    let sine = a
        * (1.0
            + s * (-1.0 / 6.0
                + s * (1.0 / 120.0
                    + s * (-1.0 / 5040.0 + s * (1.0 / 362_880.0 - s * (1.0 / 39_916_800.0))))));
    let cosine = 1.0
        + s * (-0.5
            + s * (1.0 / 24.0
                + s * (-1.0 / 720.0
                    + s * (1.0 / 40_320.0
                        + s * (-1.0 / 3_628_800.0 + s * (1.0 / 479_001_600.0))))));
    (2.0 * sine * cosine, 1.0 - 2.0 * sine * sine)
}

impl Far for Cpu {
    fn product(
        &mut self,
        side: Side,
        x: &[Complex],
        brake: Brake<'_>,
    ) -> Result<Vec<Complex>, AcousticsError> {
        let count = self.count;
        let weighed = |part: fn(&Complex) -> f64| -> Vec<f32> {
            let weights = self.lanes.weight.iter().enumerate();
            weights
                .map(|(at, weight)| part(&x[at % count]) as f32 * weight)
                .collect()
        };
        let (re, im) = (weighed(|v| v.re), weighed(|v| v.im));
        let mut y = vec![Complex::new(0.0, 0.0); count];
        let this = &*self;
        y.par_chunks_mut(ROWS).enumerate().for_each(|(part, rows)| {
            if brake.pressed() {
                return;
            }
            for (at, sum) in rows.iter_mut().enumerate() {
                *sum = this.row(side, part * ROWS + at, &re, &im);
            }
        });
        brake.check()?;
        Ok(y)
    }

    fn device(&self) -> String {
        "CPU".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::radiation::kernel::kernels;

    #[test]
    fn the_circle_is_round() {
        for step in 0..4000 {
            let turns = 0.013 * step as f32 - 3.1;
            let (sine, cosine) = circle(turns);
            let angle = f64::from(turns) * std::f64::consts::TAU;
            assert!((f64::from(sine) - angle.sin()).abs() < 1.5e-6, "{turns}");
            assert!((f64::from(cosine) - angle.cos()).abs() < 1.5e-6, "{turns}");
        }
    }

    /// Both sides' products in lanes against the kernels in double.
    #[test]
    fn the_lanes_have_the_kernels() {
        let count = 37;
        let mut flat = Flat {
            places: Vec::new(),
            normals: Vec::new(),
            count,
        };
        for index in 0..count {
            let t = index as f32;
            let normal = [t.sin(), t.cos() * 0.6, t.cos() * 0.8, 0.0];
            let place = [0.2 * (2.1 * t).sin(), 0.01 * t, 0.15 * (0.7 * t).cos()];
            flat.places
                .push([place[0], place[1], place[2], 1e-4 * (1.0 + t)]);
            flat.normals.push(normal);
        }
        let waves = Waves::new(180.0, 0.3);
        let mut cpu = Cpu::of(&flat, waves);
        let x: Vec<Complex> = (0..count)
            .map(|i| Complex::from_polar(1.0, i as f64))
            .collect();
        for side in [Side::Pressure, Side::Speed] {
            let found = cpu.product(side, &x, Brake::default()).expect("a product");
            let three = |v: [f32; 4]| [v[0], v[1], v[2]].map(f64::from);
            for row in 0..count {
                let mut wanted = Complex::new(0.0, 0.0);
                for column in (0..count).filter(|column| *column != row) {
                    let (a, b) = (three(flat.places[row]), three(flat.places[column]));
                    let apart = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
                    let (nx, ny) = (three(flat.normals[row]), three(flat.normals[column]));
                    let sides = waves.sides(kernels(apart, nx, ny, waves.k));
                    let value = match side {
                        Side::Pressure => sides[0],
                        Side::Speed => sides[1],
                    };
                    wanted += value * x[column] * f64::from(flat.places[column][3]);
                }
                assert!(
                    (found[row] - wanted).norm() < 1e-4 * wanted.norm().max(1e-3),
                    "row {row}: {} for {wanted}",
                    found[row]
                );
            }
        }
    }
}
