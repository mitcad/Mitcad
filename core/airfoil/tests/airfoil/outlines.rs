// SPDX-License-Identifier: MIT
//! Outlines read off loops, and thin airfoil theory on them.

use std::f64::consts::PI;

use mitcad_airfoil::Outline;
use mitcad_airfoil::estimate::estimate;

/// The section laid into a plane: turned by `angle`, `chord` long, its
/// leading edge at `at`, `blunt` thick at the trailing edge.
fn laid(outline: &Outline, angle: f64, chord: f64, at: [f64; 2], blunt: f64) -> Vec<[f64; 2]> {
    let (s, c) = angle.sin_cos();
    let points = outline.points();
    let leading = points.len() / 2;
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let side = if i <= leading { 0.5 } else { -0.5 };
            let (x, y) = (chord * p[0], chord * (p[1] + side * blunt * p[0]));
            [at[0] + x * c - y * s, at[1] + x * s + y * c]
        })
        .collect()
}

#[test]
fn chord_angle_and_shape_come_back_from_a_loop() {
    for (camber, thickness, blunt) in [(0.0, 0.12, 0.0), (0.04, 0.10, 0.0), (0.03, 0.12, 0.01)] {
        let outline = Outline::naca4(camber, 0.4, thickness);
        for degrees in [-20.0f64, 5.0, 40.0, 130.0] {
            let points = laid(&outline, degrees.to_radians(), 23.0, [4.0, -7.0], blunt);
            let (read, place) = Outline::from_loop(&points, false).expect("a section");
            assert!(place.certain);
            assert!((place.chord / 23.0 - 1.0).abs() < 2e-3, "{place:?}");
            let d = [0, 1].map(|k| place.trailing[k] - place.leading[k]);
            let turn = (d[1].atan2(d[0]) - degrees.to_radians()).to_degrees();
            assert!(turn.abs() < 0.1, "{camber} {degrees}: off by {turn}°");
            assert!((read.thickness() - thickness - 0.3 * blunt).abs() < 3e-3);
            assert!((read.camber() - camber).abs() < 1e-3, "{}", read.camber());
            let off = (read.zero_lift() - outline.zero_lift()).to_degrees();
            assert!(off.abs() < 0.1, "zero lift off by {off}°");
        }
    }
}

#[test]
fn a_reversed_section_and_one_alike_at_both_ends() {
    let outline = Outline::naca4(0.0, 0.4, 0.12);
    let points = laid(&outline, 0.0, 10.0, [0.0, 0.0], 0.0);
    let (_, place) = Outline::from_loop(&points, true).expect("a section");
    assert!(
        place.leading[0] > 9.9 && place.trailing[0] < 0.1,
        "{place:?}"
    );
    let ellipse: Vec<[f64; 2]> = (0..80)
        .map(|i| {
            let (s, c) = (f64::from(i) * PI / 40.0).sin_cos();
            [5.0 * c, 0.5 * s]
        })
        .collect();
    let (_, place) = Outline::from_loop(&ellipse, false).expect("a section");
    assert!(!place.certain && place.even && place.round_leads.is_none());
    assert!(Outline::from_loop(&ellipse[..5], false).is_err());
}

/// Abbott and von Doenhoff (1959), thin airfoil theory for the four-digit
/// camber lines: the angle without lift of the 24 line −2.08°, of the 44
/// line −4.15°; the moments −0.053 and −0.106.
#[test]
fn thin_airfoil_theory_is_met() {
    for (camber, angle, moment) in [
        (0.0, 0.0, 0.0),
        (0.02, -2.08, -0.053),
        (0.04, -4.15, -0.106),
    ] {
        let outline = Outline::naca4(camber, 0.4, 0.12);
        assert!((outline.thickness() - 0.12).abs() < 1e-3);
        let zero = outline.zero_lift().to_degrees();
        assert!((zero - angle).abs() < 0.05, "{camber}: {zero}");
        let about = outline.moment();
        assert!((about - moment).abs() < 0.003, "{camber}: {about}");
    }
}

/// A blade's section with the blunt trailing edge a print or a mould needs,
/// flat or half round: its nose leads though it is the thinner end (from an
/// edge of 3.5 % of the chord on a 6 % thick section, 4.5 % on 8 %, 5.75 % on
/// 10 %). The camber keeps its sign by it. (NACA four-digit sections, which
/// are thickest at 30 % of the chord, thickened evenly toward the edge.)
#[test]
fn a_blunt_trailing_edge_does_not_lead() {
    for (thickness, edge) in [
        (0.06, 0.03),
        (0.06, 0.05),
        (0.08, 0.03),
        (0.08, 0.05),
        (0.10, 0.05),
        (0.10, 0.07),
        (0.12, 0.05),
        (0.12, 0.07),
    ] {
        for (camber, round) in [(0.0, false), (0.04, false), (0.04, true)] {
            let outline = Outline::naca4(camber, 0.4, thickness);
            let mut points = laid(&outline, 0.0, 20.0, [0.0, 0.0], edge);
            if round {
                // From below round to the top, inside the chord.
                let radius = 10.0 * edge;
                let middle = 20.0 - radius;
                points.retain(|p| p[0] < middle);
                points.extend((0..=16).map(|i| {
                    let (s, c) = (PI * (f64::from(i) / 16.0 - 0.5)).sin_cos();
                    [middle + radius * c, radius * s]
                }));
            }
            let what = format!("{thickness} {edge} {camber} {round}");
            let (read, place) = Outline::from_loop(&points, false).expect("a section");
            assert!(place.leading[0] < 1.0, "{what}: {place:?}");
            assert!(place.trailing[0] > 19.0, "{what}: {place:?}");
            assert!((read.camber() - camber).abs() < 5e-3, "{what}");
            assert!(place.blunt, "{what}");
            // Nearly a wedge: right, but not to be trusted without a look.
            assert_eq!(place.certain, edge < 0.65 * thickness, "{what}");
            let (_, back) = Outline::from_loop(&points, true).expect("a section");
            assert!(back.leading[0] > 19.0, "{what}: {back:?}");
        }
    }
    let sharp = laid(&Outline::naca4(0.04, 0.4, 0.08), 0.0, 20.0, [0.0; 2], 0.0);
    assert!(
        !Outline::from_loop(&sharp, false)
            .expect("a section")
            .1
            .blunt
    );
}

/// A plate with a round nose, bent along a parabola and cut off square to it,
/// as a fan's blade is: its trailing edge is the cut's middle and not the
/// corner that reaches farthest. On a small fan's blade, a tenth of the chord
/// thick, the corner turned the angle without lift from −8° to +10°. (Thin
/// airfoil theory: twice the camber, in radians, from the chord.)
#[test]
fn a_bent_plate_ends_in_the_middle_of_its_square_cut() {
    for (camber, thickness) in [
        (0.0, 0.2),
        (0.07, 0.0625),
        (0.07, 0.1),
        (0.07, 0.125),
        (0.07, 0.2),
    ] {
        let side = |i: i32, sign: f64| {
            let x = (f64::from(i) / 60.0).powi(2);
            let nose = (1.0 - (x / (2.25 * thickness)).sqrt()).max(0.0);
            let half = 0.5 * sign * thickness * (1.0 - nose.powi(3));
            let (s, c) = (4.0 * camber * (1.0 - 2.0 * x)).atan().sin_cos();
            let y = 4.0 * camber * x * (1.0 - x);
            [8.0 * (x - half * s), 8.0 * (y + half * c)]
        };
        let points: Vec<[f64; 2]> = (0..=60)
            .rev()
            .map(|i| side(i, 1.0))
            .chain((1..=60).map(|i| side(i, -1.0)))
            .collect();
        // Its square end is the thicker one and would lead.
        let (read, place) = Outline::from_loop(&points, true).expect("a section");
        let what = format!("{camber} {thickness}: {place:?}");
        assert_eq!(place.round_leads, Some(true), "{what}");
        let off = [place.trailing[0] - 8.0, place.trailing[1]];
        assert!(off[0].hypot(off[1]) < 0.08, "{what}");
        let d = [0, 1].map(|k| place.trailing[k] - place.leading[k]);
        let zero = (read.zero_lift() + d[1].atan2(d[0])).to_degrees();
        let wanted = (-2.0 * camber).to_degrees();
        assert!((zero - wanted).abs() < 1.5, "{what}: {zero}°");
        estimate(&read, 5.0).expect("the lift on both sides of 0");
    }
}
