// SPDX-License-Identifier: MIT
//! The pressure at points around the box from the pressure and the speed on
//! its surface: `p(x) = ∫ (p ∂G/∂n_y − G q) dS`.

use rayon::prelude::*;

use super::elements::Elements;
use super::kernel::kernels;
use super::mirror::{Image, Part};
use super::near::{NEAR, near};
use super::{RadiationProblem, SurfaceSolution, Symmetry};
use crate::Complex;
use crate::control::Control;
use crate::error::{AcousticsError, setup};
use crate::threads::pool;
use crate::vector::{Vector, add, dot, scale, sub};

/// Gauss points of a triangle for the far ones, exact to the second degree.
const FAR: [[f64; 3]; 3] = [
    [2.0 / 3.0, 1.0 / 6.0, 1.0 / 6.0],
    [1.0 / 6.0, 2.0 / 3.0, 1.0 / 6.0],
    [1.0 / 6.0, 1.0 / 6.0, 2.0 / 3.0],
];

/// The sum over the elements and their images at one point, for several
/// sources: each a pressure `p` and a slope `q` on the elements.
pub(super) fn at_point(
    elements: &Elements,
    images: &[Image],
    odd: usize,
    k: f64,
    sources: &[(&[Complex], &[Complex])],
    x: Vector,
) -> Vec<Complex> {
    // Any direction: only the two kernels without the point's are taken.
    let nx = [0.0, 0.0, 1.0];
    let mut sums = vec![Complex::new(0.0, 0.0); sources.len()];
    for image in images {
        let sign = image.sign(odd);
        for element in 0..elements.len() {
            let y = image.place(elements.centres[element]);
            let ny = image.direction(elements.normals[element]);
            let apart = sub(x, y);
            let limit = NEAR * elements.sizes[element];
            let [g, slope] = if dot(apart, apart) < limit * limit {
                let corners = image.corners(&elements.corners[element]);
                let [g, slope, ..] = near(x, nx, &corners, ny, k);
                [g, slope]
            } else {
                let corners = elements.corners[element];
                let mut sum = [Complex::new(0.0, 0.0); 2];
                for [a, b, c] in FAR {
                    let inner = add(
                        add(scale(corners[0], a), scale(corners[1], b)),
                        scale(corners[2], c),
                    );
                    let [g, slope, ..] = kernels(sub(x, image.place(inner)), nx, ny, k);
                    sum = [sum[0] + g, sum[1] + slope];
                }
                sum.map(|v| v * (elements.areas[element] / 3.0))
            };
            for (sum, (p, q)) in sums.iter_mut().zip(sources) {
                *sum += (slope * p[element] - g * q[element]) * sign;
            }
        }
    }
    sums
}

/// The pressure at any points around the box, by source and then by point,
/// from a solution whose surface was kept: for a picture in a section or a
/// probe. Inside the box it is nothing.
pub fn field(
    problem: &RadiationProblem,
    solution: &SurfaceSolution,
    frequency: f64,
    points: &[Vector],
    control: &Control,
) -> Result<Vec<Vec<Complex>>, AcousticsError> {
    solution.surface.check()?;
    let count = solution.surface.triangles.len();
    let fits = |all: &[Vec<Complex>]| all.iter().all(|one| one.len() == count);
    if !fits(&solution.pressure)
        || !fits(&solution.speed)
        || solution.pressure.len() != solution.speed.len()
    {
        return setup("the radiation's surface does not fit its pressures");
    }
    if !(frequency > 0.0 && frequency.is_finite()) {
        return setup("a frequency must be over zero");
    }
    let part = Part::new(&solution.surface, &problem.floors, &Symmetry::None)?;
    // A kept surface has no faces on the floor, so its elements are its
    // triangles.
    if part.elements.len() != count {
        return setup("the radiation's surface does not fit its pressures");
    }
    let k = problem.air.wave_number(frequency);
    let slope = Complex::new(
        0.0,
        -std::f64::consts::TAU * frequency * problem.air.density,
    );
    let slopes: Vec<Vec<Complex>> = solution
        .speed
        .iter()
        .map(|one| one.iter().map(|v| v * slope).collect())
        .collect();
    let sources: Vec<(&[Complex], &[Complex])> = solution
        .pressure
        .iter()
        .zip(&slopes)
        .map(|(p, q)| (p.as_slice(), q.as_slice()))
        .collect();
    let brake = control.brake();
    let by_point: Vec<Vec<Complex>> = pool(control.threads())?.install(|| {
        points
            .par_iter()
            .map(|x| {
                if brake.pressed() {
                    return vec![Complex::new(0.0, 0.0); sources.len()];
                }
                at_point(&part.elements, &part.images, 0, k, &sources, *x)
            })
            .collect()
    });
    control.check()?;
    Ok((0..sources.len())
        .map(|source| by_point.iter().map(|all| all[source]).collect())
        .collect())
}
