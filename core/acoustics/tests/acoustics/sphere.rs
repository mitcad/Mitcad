// SPDX-License-Identifier: MIT
//! Radiation against the sphere's exact sound (D1): one that pulsates, and
//! a piston in one by its series (Morse and Ingard, "Theoretical
//! Acoustics", 7.2), also at the frequencies of the air that would fill it,
//! where an equation without Burton and Miller's second one fails.

use std::f64::consts::{PI, TAU};

use mitcad_acoustics::radiation::{Directions, directivity_index, estimate, power};
use mitcad_acoustics::{
    Air, Complex, Control, Motion, RadiationProblem, RadiationResults, RadiationSettings, Surface,
    Symmetry, decibels, solve_radiation,
};

use crate::meshes::{capped_sphere, sphere};

const J: Complex = Complex::new(0.0, 1.0);

/// The first three false resonances of the pressure's own equation, as the
/// zeros of the spherical Bessel functions: j₀ at π, j₁ at 4.4934, j₀ at 2π.
pub const FALSE: [f64; 3] = [PI, 4.493_409_457_909_064, TAU];

/// The frequency whose waves are `ka` over a radius of 1 m.
pub fn at(ka: f64) -> f64 {
    ka * 343.0 / TAU
}

pub fn problem(
    surface: Surface,
    sources: Vec<Motion>,
    waves: &[f64],
    points: Vec<[f64; 3]>,
) -> RadiationProblem {
    RadiationProblem {
        air: Air::default(),
        surfaces: vec![surface],
        sources,
        frequencies: waves.iter().map(|ka| at(*ka)).collect(),
        floors: Vec::new(),
        symmetry: Symmetry::Find,
        points,
    }
}

pub fn solve(problem: &RadiationProblem, settings: &RadiationSettings) -> RadiationResults {
    let results = solve_radiation(
        problem,
        settings,
        &Control::none(),
        RadiationResults::default(),
        &mut |_| {},
    )
    .expect("a radiation");
    assert!(results.complete);
    results
}

#[test]
fn a_pulsating_sphere_sounds_as_its_formula() {
    // p(r) = jωρ v a² e^{−jk(r−a)} / (r (1 + jka)), a = 1 m, v = 1 m/s.
    let waves = [1.0, FALSE[0], FALSE[1], FALSE[2]];
    let (near, far) = (1.5, 10.0);
    let points = vec![
        [0.0, 0.0, far],
        [0.6 * far, 0.0, 0.8 * far],
        [0.0, near, 0.0],
    ];
    let surface = sphere(1.0, 4, &|_| 0);
    let problem = problem(
        surface,
        vec![Motion::Mouth { groups: vec![0] }],
        &waves,
        points,
    );
    let settings = RadiationSettings::default();
    let ahead = estimate(&problem, &settings, &Control::none()).expect("an estimate");
    // A quarter of its 5120 triangles, some of them cut by the planes.
    assert_eq!(ahead.symmetries, 2);
    assert!((1_280..1_600).contains(&ahead.frequencies[0].elements));
    assert!(ahead.seconds > 0.0 && ahead.seconds.is_finite());
    let results = solve(&problem, &settings);
    for (one, ka) in results.solved.iter().zip(waves) {
        let k = ka;
        let push = J * (TAU * one.frequency * 1.204);
        let wanted = |r: f64| push * Complex::from_polar(1.0 / r, -k * (r - 1.0)) / (J * k + 1.0);
        for (point, r) in [far, far, near].into_iter().enumerate() {
            let ratio = one.pressure[0][point] / wanted(r);
            let apart = decibels(ratio.norm());
            assert!(apart.abs() < 0.2, "ka {ka}, point {point}: {apart} dB");
            assert!(ratio.arg().abs() < 0.05, "ka {ka}: {} rad", ratio.arg());
        }
        // The power 4πa² ρc (ka)² / (1 + (ka)²).
        let watts = power(one, &[Complex::new(1.0, 0.0)]);
        let wanted = 4.0 * PI * 1.204 * 343.0 * k * k / (1.0 + k * k);
        let apart = 10.0 * (watts / wanted).log10();
        assert!(apart.abs() < 0.2, "ka {ka}: {apart} dB of power");
        // Alike to every side.
        let index = directivity_index(&problem.air, one.pressure[0][0], far, watts);
        assert!(index.abs() < 0.2, "ka {ka}: {index} dB");
        assert_eq!(one.elements, ahead.frequencies[0].elements);
    }
}

/// `h_n⁽²⁾` of the orders 0 to `most`, by the recurrence upwards, which is
/// steady for them.
fn hankel(most: usize, z: f64) -> Vec<Complex> {
    let first = J * Complex::from_polar(1.0 / z, -z);
    let mut all = vec![first, first * Complex::new(1.0 / z, 1.0)];
    for n in 1..most {
        let next = all[n] * ((2 * n + 1) as f64 / z) - all[n - 1];
        all.push(next);
    }
    all
}

/// The Legendre polynomials of the orders 0 to `most` at `x`.
fn legendre(most: usize, x: f64) -> Vec<f64> {
    let mut all = vec![1.0, x];
    for n in 1..most {
        let m = n as f64;
        all.push(((2.0 * m + 1.0) * x * all[n] - m * all[n - 1]) / (m + 1.0));
    }
    all
}

/// The pressure `r` from the middle of a sphere of radius 1 m at such a
/// cosine from the axis: its cap `half` (rad) wide goes along the axis at
/// 1 m/s, so its surface out at the cosine of each place's own angle.
pub fn piston(ka: f64, half: f64, r: f64, cosine: f64) -> Complex {
    const ORDERS: usize = 40;
    // The speed's share of each order, (2n + 1)/2 ∫ x P_n(x) dx over the
    // cap, by Simpson's rule.
    let steps = 2_000;
    let low = half.cos();
    let step = (1.0 - low) / steps as f64;
    let mut shares = vec![0.0; ORDERS + 1];
    for at in 0..=steps {
        let x = low + step * at as f64;
        let weight = match at {
            0 => 1.0,
            _ if at == steps => 1.0,
            _ if at % 2 == 1 => 4.0,
            _ => 2.0,
        } * step
            / 3.0;
        for (n, value) in legendre(ORDERS, x).iter().enumerate() {
            shares[n] += 0.5 * (2 * n + 1) as f64 * weight * x * value;
        }
    }
    let (on, out) = (hankel(ORDERS + 1, ka), hankel(ORDERS + 1, ka * r));
    let along = legendre(ORDERS, cosine);
    let push = -J * (1.204 * 343.0);
    (0..=ORDERS)
        .map(|n| {
            // h_n' = n/z h_n − h_{n+1}.
            let slope = on[n] * (n as f64 / ka) - on[n + 1];
            push * shares[n] * along[n] * out[n] / slope
        })
        .sum()
}

#[test]
fn a_piston_in_a_sphere_sounds_as_its_series() {
    let half = 35f64.to_radians();
    let waves = [0.5, 2.0, FALSE[0], FALSE[1], FALSE[2]];
    let around =
        Directions::new([0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 10.0).expect("directions");
    let angles: Vec<f64> = (0..=12).map(|step| 15.0 * f64::from(step)).collect();
    let cap = Motion::Piston {
        groups: vec![1],
        direction: [0.0, 0.0, 1.0],
    };
    let surface = capped_sphere(half, 0.06);
    let problem = problem(surface, vec![cap], &waves, around.horizontal(&angles));
    let results = solve(&problem, &RadiationSettings::default());
    for (one, ka) in results.solved.iter().zip(waves) {
        let axis = piston(ka, half, 10.0, 1.0);
        for (point, angle) in angles.iter().enumerate() {
            let wanted = piston(ka, half, 10.0, angle.to_radians().cos());
            let found = one.pressure[0][point];
            // Deep in its shadow, where waves around all sides cancel, what
            // counts is how far the pressure is off beside the axis.
            let apart = decibels((found / wanted).norm());
            assert!(
                apart.abs() < 0.2
                    || (wanted.norm() < 0.15 * axis.norm()
                        && (found - wanted).norm() < 0.01 * axis.norm()),
                "ka {ka:.3}, {angle}°: {apart} dB"
            );
        }
    }
}
