// SPDX-License-Identifier: MIT
//! Known filters against their formulas, the sum of two ways, a fit and
//! its rounded values (E1 to E3).

use std::f64::consts::{PI, TAU};

use mitcad_acoustics::crossover::{
    Band, BandShape, Family, FitProblem, Network, Part, PartKind, Pass, Place, Rounding, Row,
    Series, Stage, SumInput, Target, Tuned, Value, Way, coil_resistance, fit, nearest, round_parts,
    spare_resistors, sum, transfer, way, wind_coils,
};
use mitcad_acoustics::{Complex, decibels, frequencies, level};

use crate::meshes::near;

const ONE: Complex = Complex::new(1.0, 0.0);
const J: Complex = Complex::new(0.0, 1.0);

/// Every filter there is.
const ALL: [(Family, usize); 10] = [
    (Family::Butterworth, 1),
    (Family::Butterworth, 2),
    (Family::Butterworth, 3),
    (Family::Butterworth, 4),
    (Family::LinkwitzRiley, 2),
    (Family::LinkwitzRiley, 4),
    (Family::Bessel, 1),
    (Family::Bessel, 2),
    (Family::Bessel, 3),
    (Family::Bessel, 4),
];

#[test]
fn the_families_have_their_formulas() {
    for x in [0.2, 0.5, 1.0, 1.7, 4.0] {
        for order in 1..=4 {
            // |H|² = 1 / (1 + x^2n), and the high-pass its mirror image.
            let size = transfer(Family::Butterworth, order, x, Pass::Low).norm();
            let wanted = (1.0 + f64::powi(x, 2 * order as i32)).sqrt().recip();
            assert!(near(size, wanted, 1e-12), "order {order} at {x}");
            let high = transfer(Family::Butterworth, order, 1.0 / x, Pass::High).norm();
            assert!(near(high, wanted, 1e-12));
        }
        // Linkwitz and Riley's two ways add to a level of 1, the second
        // order's with one of them turned round, each being two Butterworth
        // filters of half its order in a row.
        for (order, turned) in [(2, -1.0), (4, 1.0)] {
            let low = transfer(Family::LinkwitzRiley, order, x, Pass::Low);
            let high = transfer(Family::LinkwitzRiley, order, x, Pass::High);
            assert!(near((low + high * turned).norm(), 1.0, 1e-12));
            let half = transfer(Family::Butterworth, order / 2, x, Pass::Low);
            assert!((low - half * half).norm() < 1e-12);
        }
    }
    // A Bessel filter is 3 dB down at its frequency, and its delay the
    // same far up its band.
    for order in 1..=4 {
        let down = transfer(Family::Bessel, order, 1.0, Pass::Low).norm();
        assert!(near(down, 0.5f64.sqrt(), 1e-9), "order {order}: {down}");
    }
    for order in [3, 4] {
        let phase = |x: f64| transfer(Family::Bessel, order, x, Pass::Low).arg();
        let delay = |x: f64| (phase(x - 1e-4) - phase(x + 1e-4)) / 2e-4;
        assert!(near(delay(0.5), delay(0.01), 0.005), "order {order}");
    }
}

#[test]
fn a_passive_ladder_is_its_filter() {
    let load = 6.0;
    let frequency = 2_500.0;
    for (family, order) in ALL {
        let rows = [
            Row::LowPass {
                family,
                order,
                frequency,
                load,
            },
            Row::HighPass {
                family,
                order,
                frequency,
                load,
            },
        ];
        for (row, pass) in rows.into_iter().zip([Pass::Low, Pass::High]) {
            let stages = row.stages().expect("a filter");
            assert_eq!(stages.len(), order);
            for f in [300.0, 1_250.0, 2_500.0, 6_000.0] {
                let found = way(&stages, Complex::from(load), f).transfer;
                let wanted = transfer(family, order, f / frequency, pass);
                assert!(
                    (found - wanted).norm() < 1e-9,
                    "{family:?} {order} {pass:?} at {f} Hz: {found} for {wanted}"
                );
            }
        }
    }
    // The third order Butterworth ladder of the textbooks from a source
    // without resistance: 3/2, 4/3, 1/2.
    let stages = Row::LowPass {
        family: Family::Butterworth,
        order: 3,
        frequency: 1.0 / TAU,
        load: 1.0,
    }
    .stages()
    .expect("a filter");
    for (stage, wanted) in stages.iter().zip([1.5, 4.0 / 3.0, 0.5]) {
        let (Stage::Series(Network::Part(part)) | Stage::Shunt(Network::Part(part))) = stage else {
            panic!("{stage:?}");
        };
        assert!(near(part.value, wanted, 1e-12), "{part:?}");
    }
    let third = Row::LowPass {
        family: Family::LinkwitzRiley,
        order: 3,
        frequency,
        load,
    };
    assert!(third.stages().is_err());
}

#[test]
fn the_corrections_do_what_they_say() {
    // Across the coil Re + jωLe the impedance is Re at every frequency.
    let (re, le) = (5.6, 0.4e-3);
    let correction = Row::ImpedanceCorrection {
        resistance: re,
        inductance: le,
    };
    let stages = correction.stages().expect("a correction");
    for f in [100.0, 1_000.0, 10_000.0] {
        let found = way(&stages, Complex::new(re, TAU * f * le), f);
        assert!((found.impedance - re).norm() < 1e-9);
        assert!((found.transfer - 1.0).norm() < 1e-12);
    }
    // The same against a resonance, Re + Re Qms/Qes / (1 + j Qms (x − 1/x)).
    let (fs, qms, qes) = (800.0, 3.0, 1.2);
    let stages = Row::ResonanceCorrection {
        frequency: fs,
        resistance: re,
        qms,
        qes,
    }
    .stages()
    .expect("a correction");
    for f in [200.0, 700.0, 800.0, 3_000.0] {
        let x = f / fs;
        let driver = re * qms / qes / (J * qms * (x - 1.0 / x) + 1.0) + re;
        let found = way(&stages, driver, f).impedance;
        assert!((found - re).norm() < 1e-9, "{f} Hz: {found}");
    }
    // A level reduction keeps the load.
    let stages = Row::Level {
        reduction: 6.0,
        load: 8.0,
    }
    .stages()
    .expect("resistors");
    let found = way(&stages, Complex::from(8.0), 1_000.0);
    assert!(near(decibels(found.transfer.norm()), -6.0, 1e-9));
    assert!((found.impedance - 8.0).norm() < 1e-9);
    // A passive notch is the equalizer band of its depth and quality.
    let stages = Row::Notch {
        frequency: 3_000.0,
        depth: 5.0,
        quality: 2.0,
        load: 8.0,
    }
    .stages()
    .expect("a notch");
    let band = Band {
        shape: BandShape::Peak,
        frequency: 3_000.0,
        gain: -5.0,
        quality: 2.0,
    };
    for f in [500.0, 2_500.0, 3_000.0, 4_000.0] {
        let found = way(&stages, Complex::from(8.0), f).transfer;
        assert!((found - band.transfer(f)).norm() < 1e-9, "{f} Hz");
    }
    assert!(near(decibels(band.transfer(3_000.0).norm()), -5.0, 1e-9));
    // Shelves: the gain on their side, nothing on the other.
    for (shape, low, high) in [
        (BandShape::LowShelf, 4.0, 0.0),
        (BandShape::HighShelf, 0.0, 4.0),
    ] {
        let band = Band {
            shape,
            frequency: 1_000.0,
            gain: 4.0,
            quality: 0.7,
        };
        assert!((decibels(band.transfer(1.0).norm()) - low).abs() < 1e-3);
        assert!((decibels(band.transfer(1e6).norm()) - high).abs() < 1e-3);
        assert!((decibels(band.transfer(1_000.0).norm()) - 2.0).abs() < 1e-9);
    }
}

/// The coil of a resonance correction is a part of its resistance: with the
/// wire's taken off the resistor the source sees Re at every frequency, as
/// with a coil without any. Of too thin a wire it cannot be made.
#[test]
fn a_resonance_correction_counts_its_coils_wire() {
    let (re, fs, qms, qes) = (5.6, 45.0, 4.0, 0.42);
    let stages = Row::ResonanceCorrection {
        frequency: fs,
        resistance: re,
        qms,
        qes,
    }
    .stages()
    .expect("a correction");
    let mut wound = stages.clone();
    wind_coils(&mut wound, 1e-3);
    let seen = |stages: &[Stage], f: f64| {
        let x = f / fs;
        let driver = re * qms / qes / (J * qms * (x - 1.0 / x) + 1.0) + re;
        way(stages, driver, f).impedance
    };
    // 8.3 mH of 1 mm wire have 1.7 Ω.
    assert!((seen(&wound, fs) - re).norm() > 0.1);
    spare_resistors(&mut wound).expect("a thick enough wire");
    for f in [20.0, 45.0, 90.0, 1_000.0] {
        let found = seen(&wound, f);
        assert!((found - re).norm() < 1e-9, "{f} Hz: {found}");
    }
    let mut thin = stages;
    wind_coils(&mut thin, 0.1e-3);
    assert!(spare_resistors(&mut thin).is_err());
}

#[test]
fn coils_have_the_resistance_of_their_wire() {
    // 1 mH of 1 mm wire as Brooks' coil: a mean radius of 19.7 mm and 173
    // turns, so 21.4 m of copper, 0.47 Ω.
    let found = coil_resistance(1e-3, 1e-3);
    assert!(near(found, 0.469, 0.01), "{found}");
    let mut stages = Row::LowPass {
        family: Family::Butterworth,
        order: 2,
        frequency: 1_000.0,
        load: 8.0,
    }
    .stages()
    .expect("a filter");
    wind_coils(&mut stages, 1e-3);
    let Stage::Series(Network::Part(coil)) = &stages[0] else {
        panic!("{stages:?}");
    };
    assert_eq!(coil.kind, PartKind::Inductor);
    assert!(near(
        coil.resistance,
        coil_resistance(coil.value, 1e-3),
        1e-12
    ));
    // It takes that much of the level below the filter's frequency.
    let found = way(&stages, Complex::from(8.0), 1.0).transfer.norm();
    assert!(near(found, 8.0 / (8.0 + coil.resistance), 1e-4));
}

#[test]
fn two_ways_add_with_their_phase() {
    let range = frequencies(100.0, 20_000.0, 12);
    let flat = |delay: f64| -> Vec<Complex> {
        let turn = |f: &f64| Complex::from_polar(0.02, -TAU * f * delay);
        range.iter().map(turn).collect()
    };
    let filter = |pass: Pass| {
        let (family, order, frequency) = (Family::LinkwitzRiley, 4, 2_000.0);
        match pass {
            Pass::Low => Row::ActiveLowPass {
                family,
                order,
                frequency,
            },
            Pass::High => Row::ActiveHighPass {
                family,
                order,
                frequency,
            },
        }
        .stages()
        .expect("a filter")
    };
    // The first point as far from both, at the second the tweeter is 85.75
    // mm nearer: half a wave at 2 kHz.
    let nearer = 0.08575 / 343.0;
    let mut input = SumInput {
        frequencies: range.clone(),
        ways: vec![
            Way {
                stages: filter(Pass::Low),
                impedance: vec![Complex::from(8.0); range.len()],
                pressure: vec![flat(0.0), flat(nearer)],
                amplifier: 0,
            },
            Way {
                stages: filter(Pass::High),
                impedance: vec![Complex::from(6.0); range.len()],
                pressure: vec![flat(0.0), flat(0.0)],
                amplifier: 0,
            },
        ],
        volts: 2.83,
    };
    let found = sum(&input).expect("a sum");
    for p in &found.pressure[0] {
        assert!((level(*p) - level(ONE * 0.02 * 2.83)).abs() < 1e-9);
    }
    // Both hang on one amplifier side by side.
    assert!(near(found.lowest[0].impedance, 48.0 / 14.0, 1e-9));
    // At 2 kHz the two are alike and cancel at the second point.
    let mut at_2k = input.clone();
    at_2k.frequencies = vec![2_000.0];
    for way in &mut at_2k.ways {
        way.impedance.truncate(1);
    }
    at_2k.ways[0].pressure = vec![vec![ONE], vec![Complex::from_polar(1.0, -PI)]];
    at_2k.ways[1].pressure = vec![vec![ONE], vec![ONE]];
    let there = sum(&at_2k).expect("a sum");
    assert!(there.pressure[1][0].norm() < 1e-9);
    // A delay of the tweeter brings it back.
    input.ways[1].stages.push(Stage::Delay(nearer));
    let found = sum(&input).expect("a sum");
    for p in &found.pressure[1] {
        assert!((level(*p) - level(ONE * 0.02 * 2.83)).abs() < 1e-9);
    }
    // Each on its own amplifier.
    input.ways[1].amplifier = 1;
    let found = sum(&input).expect("a sum");
    assert!(near(found.lowest[0].impedance, 8.0, 1e-9));
    assert!(near(found.lowest[1].impedance, 6.0, 1e-9));
    input.ways[1].impedance.pop();
    assert!(sum(&input).is_err());
}

/// Two drivers without a fault of their own of 8 Ω, a passive second order
/// filter for each with its parts so many times too large.
fn off(times: [f64; 4]) -> FitProblem {
    let range = frequencies(200.0, 20_000.0, 24);
    let speed = TAU * 2_000.0;
    // Linkwitz and Riley: L = 2R/ω, C = 1/(2Rω).
    let (l, c) = (2.0 * 8.0 / speed, 1.0 / (2.0 * 8.0 * speed));
    let series = |part: Part| Stage::Series(Network::Part(part));
    let shunt = |part: Part| Stage::Shunt(Network::Part(part));
    let stages = [
        vec![
            series(Part::inductor(l * times[0], 0.0)),
            shunt(Part::capacitor(c * times[1])),
        ],
        vec![
            series(Part::capacitor(c * times[2])),
            shunt(Part::inductor(l * times[3], 0.0)),
            Stage::Inverted,
        ],
    ];
    let ways = stages.map(|stages| Way {
        stages,
        impedance: vec![Complex::from(8.0); range.len()],
        pressure: vec![vec![ONE * 0.02; range.len()]],
        amplifier: 0,
    });
    let tuned = [(0, 0, l), (0, 1, c), (1, 0, c), (1, 1, l)].map(|(way, stage, value)| Tuned {
        place: Place {
            way,
            stage,
            value: Value::Part(0),
        },
        low: value / 4.0,
        high: value * 4.0,
    });
    FitProblem {
        input: SumInput {
            frequencies: range,
            ways: ways.into(),
            volts: 2.83,
        },
        tuned: tuned.into(),
        target: Target::default(),
        from: 300.0,
        to: 15_000.0,
        weights: Vec::new(),
        least_impedance: None,
    }
}

#[test]
fn a_fit_reaches_a_flat_target_and_its_sold_values_stay_near() {
    let problem = off([0.6, 1.5, 0.7, 1.7]);
    let fitted = fit(&problem).expect("a fit");
    assert!(fitted.before > 0.8, "{}", fitted.before);
    assert!(fitted.error < 0.05 && fitted.largest < 0.1, "{fitted:?}");
    for (value, tuned) in fitted.values.iter().zip(&problem.tuned) {
        assert!((tuned.low..=tuned.high).contains(value));
    }
    let sold = round_parts(&problem, &fitted, Rounding::default()).expect("sold values");
    assert!(sold.error < 0.3, "{}", sold.error);
    for value in &sold.values {
        assert!(near(nearest(Series::E12, *value), *value, 1e-12), "{value}");
    }
    // What the rounded parts give is what the sum says.
    let mut input = problem.input.clone();
    for (way, stages) in input.ways.iter_mut().zip(&sold.ways) {
        way.stages.clone_from(stages);
    }
    let result = sum(&input).expect("a sum");
    let most = problem
        .input
        .frequencies
        .iter()
        .zip(&result.pressure[0])
        .filter(|(f, _)| (300.0..=15_000.0).contains(*f))
        .map(|(_, p)| (level(*p) - sold.level).abs())
        .fold(0.0, f64::max);
    assert!((most - sold.largest).abs() < 1e-9);
}

#[test]
fn a_fit_keeps_to_its_limits_and_to_what_is_held() {
    // One coil may not reach its value; one part is not named.
    let mut problem = off([0.6, 1.5, 0.7, 1.7]);
    let held = problem.tuned.pop();
    problem.tuned[0].high = 2.2 * problem.tuned[0].low;
    let fitted = fit(&problem).expect("a fit");
    assert!(fitted.values[0] <= problem.tuned[0].high * (1.0 + 1e-12));
    assert!(fitted.error < fitted.before);
    assert_eq!(fitted.ways[1][1], problem.input.ways[1].stages[1]);
    // A value that is not there, or without limits.
    let mut wrong = off([1.0; 4]);
    wrong.tuned[0].place.stage = 9;
    assert!(fit(&wrong).is_err());
    let mut wrong = off([1.0; 4]);
    wrong
        .tuned
        .extend(held.map(|one| Tuned { low: 0.0, ..one }));
    assert!(fit(&wrong).is_err());
}

#[test]
fn a_target_falls_as_asked() {
    // One way with a gain and a shelf to a level of its own: −3 dB for
    // each octave is out of reach, the gain alone is not.
    let mut problem = off([1.0; 4]);
    problem.input.ways.truncate(1);
    problem.input.ways[0].stages = vec![Stage::Gain(0.0)];
    problem.tuned = vec![Tuned {
        place: Place {
            way: 0,
            stage: 0,
            value: Value::Gain,
        },
        low: -20.0,
        high: 20.0,
    }];
    let plain = level(ONE * 0.02 * 2.83);
    problem.target.level = Some(plain - 7.0);
    let fitted = fit(&problem).expect("a fit");
    assert!((fitted.values[0] + 7.0).abs() < 1e-3, "{fitted:?}");
    problem.target.slope = -3.0;
    let shape = |f: f64| problem.target.shape(f, 500.0, 2_000.0);
    assert!((shape(1_000.0)).abs() < 1e-12);
    assert!((shape(4_000.0) + 6.0).abs() < 1e-12);
    // The gain meets a falling target in its middle.
    let fitted = fit(&problem).expect("a fit");
    assert!(fitted.error > 1.0 && fitted.largest > fitted.error);
}

#[test]
fn the_values_sold_are_the_series() {
    for (series, value, wanted) in [
        (Series::E12, 5.0e-6, 4.7e-6),
        (Series::E12, 9.3, 10.0),
        (Series::E24, 9.5, 9.1),
        (Series::E24, 0.97e-3, 1.0e-3),
        (Series::E24, 31.0, 30.0),
    ] {
        assert!(near(nearest(series, value), wanted, 1e-12), "{value}");
    }
    assert!(near(Series::E12.step(8.2, 1), 10.0, 1e-12));
    assert!(near(Series::E12.step(1.0, -1), 0.82, 1e-12));
}
