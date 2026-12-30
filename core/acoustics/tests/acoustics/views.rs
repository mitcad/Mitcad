// SPDX-License-Identifier: MIT
//! What is asked of a radiation's results (D3, D4), and a measured curve in
//! the model's place (A4).

use std::f64::consts::{FRAC_PI_2, TAU};

use mitcad_acoustics::radiation::{
    Directions, baffled, box_effect, coverage, panel_shares, together,
};
use mitcad_acoustics::{
    Air, Complex, Curve, FrequencyResult, RadiationSettings, Surface, decibels, frequencies,
};

use crate::meshes::{capped_sphere, near};
use crate::radiation::cap;
use crate::sphere::{problem, solve};

const ONE: Complex = Complex::new(1.0, 0.0);

/// A flat round piston of radius `a` in the plane z = 0.
fn disc(a: f64) -> Surface {
    let (rings, spokes) = (12u32, 72u32);
    let mut surface = Surface {
        nodes: vec![[0.0; 3]],
        ..Surface::default()
    };
    for ring in 1..=rings {
        for spoke in 0..spokes {
            let (r, turn) = (
                a * f64::from(ring) / f64::from(rings),
                TAU * f64::from(spoke) / f64::from(spokes),
            );
            surface.nodes.push([r * turn.cos(), r * turn.sin(), 0.0]);
            let next = (spoke + 1) % spokes;
            let node = |ring: u32, spoke: u32| 1 + (ring - 1) * spokes + spoke;
            if ring == 1 {
                surface.triangles.push([0, node(1, spoke), node(1, next)]);
            } else {
                let (a, b) = (node(ring - 1, spoke), node(ring - 1, next));
                let (c, d) = (node(ring, next), node(ring, spoke));
                surface.triangles.extend([[a, d, c], [a, c, b]]);
            }
        }
    }
    surface.groups = vec![1; surface.triangles.len()];
    surface
}

#[test]
fn a_piston_in_a_baffle_has_its_formula() {
    // On the axis: p = ρ c v (e^{−jkz} − e^{−jk√(z² + a²)}) (Rayleigh).
    let (a, air) = (0.08, Air::default());
    for frequency in [200.0, 2_000.0, 6_000.0] {
        let k = TAU * frequency / 343.0;
        let points = [[0.0, 0.0, 0.5], [0.0, 0.0, 2.0]];
        let found = baffled(&air, &disc(a), &cap(), frequency, 0, &points);
        for (found, [.., z]) in found.iter().zip(points) {
            let wave = |r: f64| Complex::from_polar(1.0, -k * r);
            let wanted = (wave(z) - wave(z.hypot(a))) * (1.204 * 343.0);
            let apart = decibels((found / wanted).norm());
            assert!(apart.abs() < 0.05, "{frequency} Hz, {z} m: {apart} dB");
        }
    }
}

#[test]
fn a_box_halves_the_bass_of_a_baffle() {
    // In the bass a source sounds into the whole space instead of half of
    // it: −6 dB. In front of a cone wider than the waves the box counts for
    // little.
    let surface = capped_sphere(0.6, 0.16);
    let points = vec![[0.0, 0.0, 200.0]];
    let problem = problem(surface.clone(), vec![cap()], &[0.02, 8.0], points.clone());
    let results = solve(&problem, &RadiationSettings::default());
    let effects: Vec<f64> = results
        .solved
        .iter()
        .map(|one| {
            let baffle = baffled(&problem.air, &surface, &cap(), one.frequency, 0, &points);
            decibels(box_effect(&one.pressure[0], &baffle)[0].norm())
        })
        .collect();
    assert!((effects[0] + 6.02).abs() < 0.15, "{effects:?}");
    assert!(effects[1] > -2.5, "{effects:?}");
}

#[test]
fn directions_are_the_loudspeakers_own() {
    // Its front along −y and z up: the right, as one looks out, is −x.
    let around =
        Directions::new([1.0, 2.0, 3.0], [0.0, -2.0, 0.0], [0.0, 0.1, 5.0], 2.0).expect("good");
    let close = |p: [f64; 3], q: [f64; 3]| p.iter().zip(q).all(|(a, b)| (a - b).abs() < 1e-12);
    assert!(close(around.axis(), [1.0, 0.0, 3.0]));
    assert!(close(around.at(90.0, 0.0), [-1.0, 2.0, 3.0]));
    assert!(close(around.at(0.0, 90.0), [1.0, 2.0, 5.0]));
    assert!(close(around.horizontal(&[180.0])[0], [1.0, 4.0, 3.0]));
    let half = 2.0 / 2f64.sqrt();
    assert!(close(
        around.vertical(&[-45.0])[0],
        [1.0, 2.0 - half, 3.0 - half]
    ));
    assert!(Directions::new([0.0; 3], [0.0, 0.0, 1.0], [0.0, 0.0, 2.0], 1.0).is_err());
    let circle = Directions::circle(10.0);
    assert_eq!(
        (circle.len(), circle[0], circle[18], circle[36]),
        (37, -180.0, 0.0, 180.0)
    );
}

#[test]
fn the_width_within_6_db() {
    let angles = [-90.0, -60.0, -30.0, 0.0, 30.0, 60.0, 90.0];
    let levels = [70.0, 80.0, 88.0, 90.0, 89.0, 86.0, 85.0];
    let [left, right] = coverage(&angles, &levels);
    // 6.02 dB down between 88 and 80 dB.
    let limit = 90.0 - decibels(2.0);
    let wanted = -30.0 - 30.0 * (88.0 - limit) / 8.0;
    assert!(near(left.expect("a side"), wanted, 1e-9), "{left:?}");
    assert_eq!(right, None);
}

#[test]
fn the_panels_are_heard_under_the_driver() {
    let result = FrequencyResult {
        frequency: 200.0,
        pressure: vec![vec![ONE], vec![ONE * 0.1], vec![ONE * -0.09]],
        load: vec![
            vec![ONE * 4.0, ONE * 0.0, ONE * 0.0],
            vec![ONE * 0.0, ONE * 0.04, ONE * 0.0],
            vec![ONE * 0.0, ONE * 0.0, ONE * 0.01],
        ],
        ..FrequencyResult::default()
    };
    let speeds = [ONE * 2.0, ONE, ONE];
    let heard = panel_shares(&result, &speeds, &[0], &[1, 2], Some(0));
    assert!(near(heard.panels[0], 20.0 * 0.05f64.log10(), 1e-9));
    // They cancel each other but for a tenth.
    assert!(near(heard.all, 20.0 * 0.005f64.log10(), 1e-9));
    assert!(near(together(&result, &speeds)[0].re, 2.01, 1e-12));
    // To every side: 0.04 W and 0.01 W beside 16 W.
    let around = panel_shares(&result, &speeds, &[0], &[1, 2], None);
    assert!(near(
        around.panels[0],
        10.0 * (0.04f64 / 16.0).log10(),
        1e-9
    ));
    assert!(near(around.all, 10.0 * (0.05f64 / 16.0).log10(), 1e-9));
}

#[test]
fn a_measured_curve_goes_on_from_the_model() {
    // Measured: the model's own sound 3 dB louder, with the way of 1 m to
    // the microphone in its phase, turned by a quarter. From 8 kHz on that way
    // is more than half a turn from one frequency to the next.
    let range = frequencies(100.0, 10_000.0, 24);
    let model: Vec<Complex> = range
        .iter()
        .map(|f| Complex::from_polar(0.1, -0.4 * (f / 1_000.0).ln()))
        .collect();
    let measured: Vec<Complex> = range
        .iter()
        .zip(&model)
        .map(|(f, p)| p * Complex::from_polar(10f64.powf(0.15), FRAC_PI_2 - TAU * f / 343.0))
        .collect();
    let curve = Curve::of_pressures(&range[..range.len() - 5], &measured[..range.len() - 5]);
    for from in [1_000.0, 8_000.0] {
        let found = curve
            .pressures_above(from, &range, &model)
            .expect("a splice");
        for (at, frequency) in range.iter().enumerate() {
            let Some(found) = found[at] else {
                // None is known above the measured curve's end.
                assert!(at >= range.len() - 5);
                continue;
            };
            let louder = decibels((found / model[at]).norm());
            if *frequency <= from {
                assert_eq!(found, model[at]);
            } else if *frequency >= 1.26 * from {
                assert!((louder - 3.0).abs() < 0.02, "{frequency} Hz: {louder} dB");
            } else {
                assert!((-1e-9..3.02).contains(&louder));
            }
            assert!((found / model[at]).arg().abs() < 0.02, "{frequency} Hz");
        }
    }
    // A curve that begins higher cannot be used from there.
    assert!(curve.pressures_above(50.0, &range, &model).is_err());
    // An impedance is taken with its phase as it is.
    let ohms = Curve::new(vec![100.0, 20_000.0], vec![8.0, 8.0], vec![30.0, 30.0]).expect("good");
    let found = ohms
        .impedances_above(1_000.0, &[500.0, 2_000.0], &[ONE * 6.0, ONE * 6.0])
        .expect("a splice");
    assert_eq!(found[0], Some(ONE * 6.0));
    let wanted = Complex::from_polar(8.0, 30f64.to_radians());
    assert!(found[1].is_some_and(|z| (z - wanted).norm() < 1e-9));
}
