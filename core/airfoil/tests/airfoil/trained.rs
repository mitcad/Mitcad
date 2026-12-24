// SPDX-License-Identifier: MIT
//! The trained section model (mitcad#6077): stored answers, its curves over
//! every angle, what it does not know.

use std::f64::consts::PI;

use mitcad_airfoil::kulfan::{SIDE, Shape};
use mitcad_airfoil::trained::{SOUND, answer, confidence, polar};
use mitcad_airfoil::{Outline, SectionData};

/// Shape values as [`Shape`] keeps them: upper, lower, nose, trailing edge.
const SHAPES: [[f64; 18]; 5] = [
    // The one the model's own published tests ask for.
    [
        0.2, 0.25, 0.2, 0.27, 0.2, 0.25, 0.2, 0.2, -0.1, -0.05, -0.1, 0.0, 0.05, 0.05, 0.1, 0.1,
        0.15, 0.002,
    ],
    // NACA 0009, closed.
    [
        0.129729, 0.114267, 0.130708, 0.097069, 0.12454, 0.096776, 0.111497, 0.107317, -0.129729,
        -0.114267, -0.130708, -0.097069, -0.12454, -0.096776, -0.111497, -0.107317, 0.0, 1.9e-05,
    ],
    // NACA 4410 with an open edge of 0.6 %.
    [
        0.144366, 0.169445, 0.285328, 0.206999, 0.237599, 0.243665, 0.242525, 0.255102, -0.143921,
        -0.084482, -0.005133, -0.00871, -0.039157, 0.028606, -0.005246, 0.016619, 0.177983,
        0.006021,
    ],
    // NACA 4421.
    [
        0.302924, 0.309105, 0.445082, 0.32564, 0.389815, 0.361947, 0.378799, 0.386268, -0.302479,
        -0.224142, -0.164887, -0.127351, -0.191373, -0.089676, -0.141521, -0.114547, 0.177983,
        4.4e-05,
    ],
    // A cusped rear, 3 % camber.
    [
        0.174232, 0.186005, 0.246779, 0.175972, 0.222191, 0.158371, 0.161054, 0.117303, -0.171716,
        -0.118653, -0.085912, -0.036784, -0.023042, 0.03748, 0.065162, 0.121818, 0.090504, 2.5e-05,
    ],
];
/// Shape, angle (degrees), Reynolds number; confidence, lift, drag, moment.
/// From a separate evaluation of the released numbers, which gives the
/// answers its authors published for two other sizes of the model within
/// 1e-12.
const CASES: [(usize, f64, f64, [f64; 4]); 20] = [
    (
        0,
        5.0,
        1000000.0,
        [0.947967463, 1.097450433, 0.009120831, -0.109689358],
    ),
    (
        0,
        -3.0,
        50000.0,
        [0.951810281, -0.096029202, 0.034674095, -0.078765481],
    ),
    (
        0,
        16.0,
        200000.0,
        [0.978520880, 1.569211331, 0.081821671, -0.068456638],
    ),
    (
        0,
        60.0,
        300000.0,
        [0.000000000, 1.576084295, 0.446218086, -0.344638544],
    ),
    (
        1,
        0.0,
        40000.0,
        [0.986146781, 0.000000000, 0.018625032, 0.000000000],
    ),
    (
        1,
        2.0,
        60000.0,
        [0.976093432, 0.106256577, 0.017393556, 0.012012184],
    ),
    (
        1,
        -7.5,
        150000.0,
        [0.966752795, -0.789432414, 0.028874754, -0.010445200],
    ),
    (
        1,
        12.0,
        4000000.0,
        [0.973599622, 1.273629577, 0.014126680, 0.009713929],
    ),
    (
        2,
        0.0,
        80000.0,
        [0.971254647, 0.374184577, 0.021888740, -0.103147683],
    ),
    (
        2,
        4.0,
        120000.0,
        [0.989087962, 0.915712942, 0.015922294, -0.107124417],
    ),
    (
        2,
        9.0,
        200000.0,
        [0.985581708, 1.293987651, 0.023796933, -0.075603499],
    ),
    (
        2,
        -12.0,
        1000000.0,
        [0.401078183, -0.712052585, 0.053840780, -0.060629728],
    ),
    (
        3,
        1.0,
        100000.0,
        [0.921986901, 0.383358813, 0.025152145, -0.062869315],
    ),
    (
        3,
        10.0,
        3000000.0,
        [0.905077364, 1.375976315, 0.011826097, -0.061747814],
    ),
    (
        3,
        18.0,
        4000000.0,
        [0.891075697, 1.667853678, 0.049033957, -0.017479720],
    ),
    (
        3,
        -90.0,
        1000000.0,
        [0.000000000, 0.261295053, 0.017264917, -0.053799383],
    ),
    (
        4,
        3.0,
        60000.0,
        [0.848904933, 0.693017525, 0.027654925, -0.100174253],
    ),
    (
        4,
        7.0,
        250000.0,
        [0.877407980, 1.143144232, 0.014227654, -0.080601891],
    ),
    (
        4,
        -20.0,
        200000.0,
        [0.501475949, -0.748976968, 0.239227360, 0.066650024],
    ),
    (
        4,
        150.0,
        500000.0,
        [0.000000000, -0.706996097, 0.129953716, 0.217590049],
    ),
];

#[test]
fn the_answers_are_the_original_ones() {
    for (k, degrees, reynolds, wanted) in CASES {
        let values = &SHAPES[k];
        let mut shape = Shape {
            nose: values[2 * SIDE],
            trailing: values[2 * SIDE + 1],
            ..Shape::default()
        };
        shape.upper.copy_from_slice(&values[..SIDE]);
        shape.lower.copy_from_slice(&values[SIDE..2 * SIDE]);
        let found = answer(&shape, degrees.to_radians(), reynolds);
        let found = [found.confidence, found.cl, found.cd, found.cm];
        for (a, b) in found.iter().zip(&wanted) {
            assert!(
                (a - b).abs() < 1e-5,
                "{k} at {degrees}°: {found:?} {wanted:?}"
            );
        }
    }
}

/// Lift, drag and moment go on without a jump from one stall to the other
/// and around the whole turn.
#[test]
fn every_angle_is_covered_without_a_jump() {
    for (camber, thickness) in [(0.0, 0.09), (0.04, 0.12)] {
        let polar = polar(&Outline::naca4(camber, 0.4, thickness), 8.0).expect("data");
        for reynolds in [1e4, 4e4, 1.3e5, 1e6, 2e7] {
            // A fortieth of a degree a step.
            let read = |i: i32| polar.at(f64::from(i) * PI / 7200.0, reynolds);
            for i in -7200..7200 {
                let (a, b) = (read(i), read(i + 1));
                let at = f64::from(i) / 40.0;
                assert!((a.cl - b.cl).abs() < 0.02, "lift jumps at {at}°");
                assert!((a.cd - b.cd).abs() < 0.02, "drag jumps at {at}°");
                assert!((a.cm - b.cm).abs() < 0.02, "moment jumps at {at}°");
                assert!(a.cd > 0.0 && a.cl.abs() < 2.2 && a.cd < 2.2);
            }
            assert!((read(-7200).cl - read(7200).cl).abs() < 1e-9);
        }
    }
}

/// Highest lift, lowest drag, positive stall and the attached slope of the
/// NACA 4412 and 0012, from a separate calculation of the same curves.
#[test]
fn the_curves_are_the_ones_computed_apart() {
    for (camber, reynolds, highest, lowest, stall, slope) in [
        (0.04, 1.3e5, 1.314, 0.01401, 9.27, 6.217),
        (0.04, 1.0e6, 1.542, 0.00596, 14.5, 6.217),
        (0.0, 2.0e5, 1.079, 0.01011, 11.5, 5.971),
        (0.0, 6.0e6, 1.675, 0.00505, 18.58, 5.971),
    ] {
        let polar = polar(&Outline::naca4(camber, 0.4, 0.12), 8.0).expect("data");
        let (_, end) = SectionData::stall(&polar, reynolds, 0.0);
        let most = polar.at(end, reynolds).cl;
        let least = (-400..400)
            .map(|i| polar.at(0.0005 * f64::from(i), reynolds).cd)
            .fold(f64::INFINITY, f64::min);
        println!(
            "{camber} {reynolds}: {most:.3} {least:.5} {:.2}",
            end.to_degrees()
        );
        assert!((most - highest).abs() < 0.005, "{most}");
        assert!((least - lowest).abs() < 0.0002, "{least}");
        assert!((end.to_degrees() - stall).abs() < 0.05, "{end}");
        for (_, curve) in polar.curves() {
            assert!((curve.slope() - slope).abs() < 0.005, "{}", curve.slope());
        }
        assert!(polar.trusts(6.0e4) && polar.trusts(9.0e6));
        assert!(!polar.trusts(5.0e4) && !polar.trusts(2.0e7));
    }
}

#[test]
fn a_symmetric_section_reads_the_same_upside_down() {
    let polar = polar(&Outline::naca4(0.0, 0.4, 0.12), 10.0).expect("data");
    for i in 0..180 {
        let angle = f64::from(i).to_radians();
        let (up, down) = (polar.at(angle, 2e5), polar.at(-angle, 2e5));
        assert!((up.cl + down.cl).abs() < 1e-6 && (up.cd - down.cd).abs() < 1e-6);
        assert!((up.cm + down.cm).abs() < 1e-6);
    }
}

/// It knows closed sections from thin to thick, and not one bent by a fifth
/// of its chord; what is no airfoil is refused as by the estimate.
#[test]
fn it_says_what_it_does_not_know() {
    for (camber, thickness) in [(0.0, 0.03), (0.04, 0.10), (0.06, 0.09), (0.0, 0.40)] {
        let known = confidence(&Outline::naca4(camber, 0.4, thickness)).expect("a confidence");
        assert!(known > SOUND + 0.2, "{camber} {thickness}: {known}");
    }
    let bent = Outline::naca4(0.2, 0.4, 0.1);
    let known = confidence(&bent).expect("a confidence");
    assert!(known < SOUND, "{known}");
    let why = polar(&Outline::naca4(0.0, 0.4, 0.7), 10.0).unwrap_err();
    assert!(why.contains("not an airfoil"), "{why}");
}
