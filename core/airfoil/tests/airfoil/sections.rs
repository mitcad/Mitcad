// SPDX-License-Identifier: MIT
//! Sections with a control surface, from a table, and as shape values
//! (mitcad#6073).

use mitcad_airfoil::table::{Row, polar};
use mitcad_airfoil::{Outline, Section, SectionData, Source, flap, kulfan::Shape, outline::place};

/// Thin airfoil theory's effect of a flap of a quarter of the chord.
#[test]
fn a_quarter_chord_flap_is_worth_what_theory_says() {
    assert!((flap::effect(0.75) - 0.609).abs() < 0.001);
    // The whole section turned, and nothing turned.
    assert!((flap::effect(0.0) - 1.0).abs() < 1e-12 && flap::effect(1.0).abs() < 1e-12);
}

/// Abbott and Greenberg, NACA Report 661 (1938), table I: the NACA 23012
/// with a plain flap of a fifth of the chord at a Reynolds number of 8.4
/// million. Deflection, change of the angle without lift, of the highest
/// lift, and the moment, degrees. At −10° the highest lift is 1.38 (its ratio
/// to the lowest drag of 0.0070 is printed as 197) beside 1.74 at rest.
#[test]
fn a_plain_flap_does_what_was_measured() {
    // A section of the same camber and thickness; only changes are held.
    let section = Section::from_outline(
        Source::Estimate,
        &Outline::naca4(0.02, 0.4, 0.12),
        60.0,
        Some(0.8),
        false,
    )
    .expect("section data");
    let reynolds = 8.0e6;
    let read = |alpha: f64, turned: f64| section.at(alpha, reynolds, turned);
    let zero = |turned: f64| {
        let (mut low, mut high) = (section.stall(reynolds, turned).0, 0.3);
        for _ in 0..60 {
            let middle = 0.5 * (low + high);
            if read(middle, turned).cl < 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        low.to_degrees()
    };
    let highest = |turned: f64| read(section.stall(reynolds, turned).1, turned).cl;
    for (degrees, angle, lift, moment) in [
        (10.0_f64, -4.8, 0.18, -0.082),
        (20.0, -9.3, 0.37, -0.142),
        (30.0, -11.1, 0.45, -0.182),
        (45.0, -14.4, 0.55, -0.242),
        (60.0, -16.7, 0.62, -0.272),
        (-10.0, 5.0, -0.36, 0.088),
        (-20.0, 9.2, -0.72, 0.168),
    ] {
        let turned = degrees.to_radians();
        let found = [
            zero(turned) - zero(0.0),
            highest(turned) - highest(0.0),
            read(0.0, turned).cm - read(0.0, 0.0).cm,
        ];
        println!("{degrees}: {found:.3?} / {angle} {lift} {moment}");
        assert!((found[0] - angle).abs() < 0.5, "{degrees}: {}", found[0]);
        assert!((found[1] - lift).abs() < 0.10, "{degrees}: {}", found[1]);
        assert!((found[2] - moment).abs() < 0.035, "{degrees}: {}", found[2]);
        // Without lift there, and not only at the end of the search.
        let rest = read(zero(turned).to_radians(), turned).cl;
        assert!(rest.abs() < 1e-6, "{degrees}: {rest}");
    }
    // What a flap turned far away leaves of the highest lift, on the upper
    // side and (the inverted airfoil's rows) on the lower one.
    let lowest = |turned: f64| read(section.stall(reynolds, turned).0, turned).cl;
    let away = 45.0_f64.to_radians();
    for (left, measured) in [
        (highest(-away) / highest(0.0), 0.90 / 1.74),
        (lowest(away) / lowest(0.0), 0.70 / 1.26),
    ] {
        assert!((left - measured).abs() < 0.06, "{left} of {measured}");
    }
}

/// With the control surface turned the curve goes from the flow from behind
/// on one side to the other without a jump, and the stall is where `stall` says.
#[test]
fn a_turned_flap_leaves_no_jump() {
    let section = Section::from_outline(
        Source::Estimate,
        &Outline::naca4(0.02, 0.4, 0.12),
        8.0,
        Some(0.7),
        true,
    )
    .expect("section data");
    for degrees in [-25.0_f64, -5.0, 0.0, 12.0, 25.0] {
        let turned = degrees.to_radians();
        let step = 0.002;
        let mut before = section.at(-3.1, 2.0e5, turned);
        for i in 1..=3100 {
            let alpha = -3.1 + step * f64::from(i);
            let now = section.at(alpha, 2.0e5, turned);
            assert!((now.cl - before.cl).abs() < 0.05, "{degrees}° at {alpha}");
            assert!((now.cd - before.cd).abs() < 0.05, "{degrees}° at {alpha}");
            before = now;
        }
        let (low, high) = section.stall(2.0e5, turned);
        assert!(!section.at(high - 1e-3, 2.0e5, turned).stalled);
        assert!(section.at(high + 1e-3, 2.0e5, turned).stalled);
        assert!(!section.at(low + 1e-3, 2.0e5, turned).stalled);
        assert!(section.at(low - 1e-3, 2.0e5, turned).stalled);
    }
}

/// A rough surface adds drag where the smooth one's layer begins laminar,
/// and leaves the lift.
#[test]
fn a_rough_surface_adds_drag() {
    let outline = Outline::naca4(0.02, 0.4, 0.12);
    let of = |rough| {
        Section::from_outline(Source::Estimate, &outline, 8.0, None, rough).expect("section data")
    };
    let (smooth, rough) = (of(false), of(true));
    let at = |s: &Section, re: f64| s.at(0.05, re, 0.0);
    let more = at(&rough, 4.0e5).cd - at(&smooth, 4.0e5).cd;
    assert!((0.002..0.010).contains(&more), "{more}");
    assert_eq!(at(&rough, 4.0e5).cl, at(&smooth, 4.0e5).cl);
}

/// A table goes in as it is printed, with rows past the stalls and in any
/// order; between its rows it is read as given.
#[test]
fn a_table_is_read_back() {
    let rows: Vec<Row> = [
        (14.0, 1.05, 0.060),
        (-8.0, -0.55, 0.030),
        (-10.0, -0.50, 0.050),
        (-4.0, -0.20, 0.012),
        (0.0, 0.25, 0.010),
        (4.0, 0.68, 0.011),
        (8.0, 1.05, 0.016),
        (11.0, 1.20, 0.028),
    ]
    .iter()
    .map(|&(degrees, cl, cd)| Row {
        degrees,
        cl,
        cd,
        cm: -0.05,
    })
    .collect();
    let polar = polar(&[(200_000.0, rows)], 8.0).expect("a polar");
    let read = polar.at(6.0_f64.to_radians(), 200_000.0);
    assert!((read.cl - 0.865).abs() < 1e-9 && (read.cd - 0.0135).abs() < 1e-9);
    let (low, high) = SectionData::stall(&polar, 200_000.0, 0.0);
    assert!((low.to_degrees() + 8.0).abs() < 1e-9 && (high.to_degrees() - 11.0).abs() < 1e-9);
    assert!(polar.trusts(200_000.0) && !polar.trusts(100_000.0));
    let empty = mitcad_airfoil::table::polar(&[(200_000.0, Vec::new())], 8.0);
    assert_eq!(
        empty.expect_err("a refusal"),
        "at a Reynolds number of 200000: the section data has no points"
    );
}

/// NACA sections as shape values and back within 0.05 % of the chord.
#[test]
fn sections_go_to_shape_values_and_back() {
    for (camber, at, thickness) in [(0.0, 0.4, 0.12), (0.02, 0.4, 0.12), (0.04, 0.4, 0.15)] {
        let outline = Outline::naca4(camber, at, thickness);
        let shape = Shape::of(&outline).expect("shape values");
        for i in 0..mitcad_airfoil::outline::PLACES {
            let (upper, lower) = (shape.side(place(i), true), shape.side(place(i), false));
            assert!((upper - outline.upper()[i]).abs() < 5e-4, "{camber} {i}");
            assert!((lower - outline.lower()[i]).abs() < 5e-4, "{camber} {i}");
        }
    }
}

/// A rear that is a thin strip behind a blunt end: the nearest shape values
/// would have the sides cross at the trailing edge (−0.15 % of the chord),
/// so they are the nearest ones with a closed edge.
#[test]
fn sides_that_would_cross_get_a_closed_edge() {
    let half = |x: f64| {
        if x > 0.97 {
            return 1e-5;
        }
        0.6 * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
            - 0.1036 * x.powi(4))
    };
    let count = 400;
    let at = |i: usize| 0.5 * (1.0 - (std::f64::consts::PI * i as f64 / count as f64).cos());
    let above = (0..=count).rev().map(|i| [at(i), half(at(i))]);
    let below = (1..=count).map(|i| [at(i), -half(at(i))]);
    let points: Vec<[f64; 2]> = above.chain(below).collect();
    let (outline, _) = Outline::from_loop(&points, false).expect("a section");
    let shape = Shape::of(&outline).expect("shape values");
    assert_eq!(shape.trailing, 0.0);
    for i in 0..mitcad_airfoil::outline::PLACES {
        for (upper, side) in [(true, outline.upper()), (false, outline.lower())] {
            let off = shape.side(place(i), upper) - side[i];
            assert!(off.abs() < 4e-3, "{i}: {off}");
        }
    }
}
