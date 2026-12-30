// SPDX-License-Identifier: MIT
//! Cases of minutes: they run with `MITCAD_ACOUSTICS_LONG` set and print
//! what they find.

use std::time::Instant;

use mitcad_acoustics::radiation::{Directions, power};
use mitcad_acoustics::{
    Compute, Control, Method, Motion, RadiationProblem, RadiationResults, RadiationSettings,
    Symmetry, Vector, solve_radiation,
};

use crate::meshes::box_surface;
use crate::radiation::{apart, by};
use crate::sphere::solve;

/// A box of 200 × 300 × 400 mm with a cone of 100 × 100 mm on its front and
/// a small one, off its middle, over it.
fn loudspeaker(frequencies: Vec<f64>, points: Vec<Vector>) -> RadiationProblem {
    let group = |p: Vector| {
        let front = p[1] < -0.149;
        if front && p[0].abs() < 0.05 && (p[2] + 0.05).abs() < 0.05 {
            1
        } else {
            2 * u32::from(front && (p[0] - 0.02).abs() < 0.015 && (p[2] - 0.12).abs() < 0.015)
        }
    };
    let cone = |group: u32| Motion::Piston {
        groups: vec![group],
        direction: [0.0, -1.0, 0.0],
    };
    RadiationProblem {
        air: mitcad_acoustics::Air::default(),
        surfaces: vec![box_surface([0.2, 0.3, 0.4], 0.005, &group)],
        sources: vec![cone(1), cone(2)],
        frequencies,
        floors: Vec::new(),
        symmetry: Symmetry::Find,
        points,
    }
}

fn asked() -> bool {
    let asked = std::env::var_os("MITCAD_ACOUSTICS_LONG").is_some();
    if !asked {
        eprintln!("skipped: MITCAD_ACOUSTICS_LONG is not set");
    }
    asked
}

#[test]
fn a_box_to_5_khz_both_ways() {
    if !asked() {
        return;
    }
    let around = Directions::new([0.0; 3], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], 3.0).expect("good");
    let points = around.horizontal(&Directions::circle(15.0));
    let problem = loudspeaker(vec![1_000.0, 5_000.0], points);
    let direct = solve(&problem, &by(Method::Direct, Compute::Cpu));
    let iterative = solve(&problem, &by(Method::Iterative, Compute::Auto));
    for (a, b) in direct.solved.iter().zip(&iterative.solved) {
        let off = apart(a, b);
        eprintln!(
            "{:.0} Hz, {} elements: {off:.4} dB, {} steps on {}",
            a.frequency, a.elements, b.iterations, b.device
        );
        assert!(off < 0.05);
    }
}

#[test]
fn a_box_to_20_khz() {
    if !asked() {
        return;
    }
    // The power through the box's surface is that through a sphere around
    // it, as energy has it: the sphere's points stand alike (a spiral).
    let count = 20_000;
    let distance = 3.0;
    let points: Vec<Vector> = (0..count)
        .map(|at| {
            let z = 1.0 - (2.0 * f64::from(at) + 1.0) / f64::from(count);
            let turn = f64::from(at) * std::f64::consts::PI * (3.0 - 5f64.sqrt());
            let wide = (1.0 - z * z).sqrt();
            [turn.cos() * wide, turn.sin() * wide, z].map(|v| distance * v)
        })
        .collect();
    let problem = loudspeaker(vec![10_000.0, 20_000.0], points);
    let started = Instant::now();
    let tell = |now: mitcad_acoustics::Progress| {
        eprintln!(
            "{:.0} % after {:.0} s",
            100.0 * now.fraction,
            started.elapsed().as_secs_f64()
        );
    };
    let results = solve_radiation(
        &problem,
        &RadiationSettings::default(),
        &Control::none().with_progress(&tell),
        RadiationResults::default(),
        &mut |_| {},
    )
    .expect("a radiation");
    for one in &results.solved {
        for source in 0..2 {
            let mut speeds = [mitcad_acoustics::Complex::new(0.0, 0.0); 2];
            speeds[source].re = 1.0;
            let mean = one.pressure[source]
                .iter()
                .map(|p| p.norm_sqr())
                .sum::<f64>()
                / f64::from(count);
            let through = mean * 4.0 * std::f64::consts::PI * distance * distance / (1.204 * 343.0);
            let off = 10.0 * (power(one, &speeds) / through).log10();
            eprintln!(
                "{:.0} Hz, {} elements, {:?}, {} steps on {}: {off:.3} dB of power",
                one.frequency, one.elements, one.method, one.iterations, one.device
            );
            assert!(off.abs() < 0.2, "{} Hz: {off} dB", one.frequency);
        }
    }
}
