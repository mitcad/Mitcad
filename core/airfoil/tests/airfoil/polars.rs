// SPDX-License-Identifier: MIT
//! The coefficients over every angle of attack.

use std::f64::consts::PI;

use mitcad_airfoil::polar::{Curve, Point, Polar};
use mitcad_airfoil::{Outline, estimate};

#[test]
fn every_angle_is_covered_without_a_jump() {
    for (camber, thickness) in [(0.0, 0.12), (0.05, 0.08), (0.02, 0.2)] {
        let section = Outline::naca4(camber, 0.4, thickness);
        let polar = estimate::estimate(&section, 8.0).expect("data");
        for reynolds in [5e3, 6e4, 3e5, 4e6, 5e7] {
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
            // The ends of the turn meet, and across the flow it is a plate.
            assert!((read(-7200).cl - read(7200).cl).abs() < 1e-9);
            let across = read(3600);
            assert!(across.cl.abs() < 1e-2 && across.cd > 1.2 && across.stalled);
        }
    }
}

#[test]
fn a_symmetric_section_reads_the_same_upside_down() {
    let polar = estimate::estimate(&Outline::naca4(0.0, 0.4, 0.12), 10.0).expect("data");
    for i in 0..180 {
        let angle = f64::from(i).to_radians();
        let (up, down) = (polar.at(angle, 2e5), polar.at(-angle, 2e5));
        assert!((up.cl + down.cl).abs() < 1e-6 && (up.cd - down.cd).abs() < 1e-6);
        assert!((up.cm + down.cm).abs() < 1e-6);
    }
}

#[test]
fn compressed_air_lifts_more_until_stall() {
    let polar = estimate::estimate(&Outline::naca4(0.0, 0.4, 0.12), 10.0).expect("data");
    let small = polar.at(0.05, 1e6);
    let ratio = small.at_mach(0.6).cl / small.cl;
    assert!((ratio - 1.25).abs() < 5e-3, "{ratio}");
    let stalled = polar.at(0.5, 1e6);
    assert_eq!(stalled.at_mach(0.6).cl, stalled.cl);
}

#[test]
fn data_that_cannot_be_used_is_refused_in_words() {
    let point = |alpha: f64, cl: f64, cd: f64| Point {
        alpha,
        cl,
        cd,
        cm: 0.0,
    };
    let refused = |points: &[Point]| Curve::from_points(points, 10.0).unwrap_err();
    assert!(refused(&[]).contains("no points"));
    let falling = [0.2, 0.1, -0.1, -0.2].map(|a| point(a, 6.0 * a, 0.01));
    assert!(refused(&falling).contains("rising angles"));
    let no_drag = [-0.2, -0.1, 0.1, 0.2].map(|a| point(a, 6.0 * a, 0.0));
    assert!(refused(&no_drag).contains("drag above 0"));
    let one_sided = [0.1, 0.2, 0.3, 0.4].map(|a| point(a, 6.0 * a, 0.01));
    assert!(refused(&one_sided).contains("both sides"));
    assert!(Polar::new(Vec::new(), (0.0, 1.0)).is_err());
    let brick = Outline::naca4(0.0, 0.4, 0.7);
    let why = estimate::estimate(&brick, 10.0).unwrap_err();
    assert!(why.contains("not an airfoil"), "{why}");
}
