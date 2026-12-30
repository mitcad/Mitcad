// SPDX-License-Identifier: MIT
//! Wingtips between two curves: the sections span from the one to the other,
//! and curves that make none are refused.

use mitcad_sketch::airfoil::{AirfoilProfile, TrailingEdge};
use mitcad_vec3::{Vec3, distance, sub, unit};
use mitcad_wing::{EndProfile, GuidePoint, GuidedSpec, Piece, Role, TipSpec, Wing, WingSpec};

use super::support::{cap, closes, enclosed, ends, four_digit_area, patch, prism, wing};

/// Places along `curve`, from 0 to 1.
fn guide(curve: &dyn Fn(f64) -> Vec3) -> Vec<GuidePoint> {
    const STEP: f64 = 1e-5;
    (0..=128)
        .map(|i| {
            let t = f64::from(i) / 128.0;
            GuidePoint {
                at: curve(t),
                direction: unit(sub(curve(t + STEP), curve(t - STEP))).unwrap(),
            }
        })
        .collect()
}

fn straight(from: Vec3, to: Vec3) -> Vec<GuidePoint> {
    guide(&|t| [0, 1, 2].map(|k| from[k] + t * (to[k] - from[k])))
}

fn guided(leading: Vec<GuidePoint>, trailing: Vec<GuidePoint>) -> GuidedSpec {
    GuidedSpec {
        leading,
        trailing,
        end: None,
    }
}

fn made(spec: GuidedSpec) -> Wing {
    wing(prism(), TipSpec::Guided(Box::new(spec)))
}

fn refused(spec: GuidedSpec) -> String {
    Wing::new(&WingSpec {
        tip: TipSpec::Guided(Box::new(spec)),
        ..prism()
    })
    .unwrap_err()
}

/// The prism's last section.
const NOSE: Vec3 = [-25.0, 0.0, 100.0];
const TAIL: Vec3 = [75.0, 0.0, 100.0];

/// Two quarters of ellipses that meet: every section's chord is that of an
/// ellipse, so the volume is two thirds of the prism's as long.
#[test]
fn curves_that_meet_close_the_tip() {
    let round = |across: f64| {
        guide(&|t: f64| {
            let (sin, cos) = (t * std::f64::consts::FRAC_PI_2).sin_cos();
            [50.0 + across * cos, 0.0, 100.0 + 40.0 * sin]
        })
    };
    let wing = made(guided(round(-75.0), round(25.0)));
    assert!((wing.overall_half_span() - 140.0).abs() < 1e-9);
    let shell = wing.shell(Piece::Tip).unwrap();
    closes(&shell);
    closes(&wing.shell(Piece::Whole).unwrap());
    let volume = four_digit_area(0.12) * 1e4 * 40.0 * 2.0 / 3.0;
    assert!(
        (shell.volume / volume - 1.0).abs() < 2e-4,
        "{}",
        shell.volume
    );
    let face = patch(&shell, Role::TipUpper);
    let [_, last] = ends(&face.v_knots);
    assert!(distance(face.eval(0.5, last)[0], [50.0, 0.0, 140.0]) < 1e-6);
    // The leading edge is the curve.
    for i in 0..=20 {
        let [x, _, z] = face.eval(0.0, last * f64::from(i) / 20.0)[0];
        let off = ((x - 50.0) / 75.0).hypot((z - 100.0) / 40.0) - 1.0;
        assert!(off.abs() < 2e-5, "{off}");
    }
}

/// The curves' ends give the end's chord, height and incidence, and the end
/// has a profile of its own.
#[test]
fn curves_that_end_apart_have_a_section_there() {
    let (lead, trail) = ([5.0, 8.0, 140.0], [65.0, 5.0, 140.0]);
    let wing = made(GuidedSpec {
        end: Some(EndProfile {
            profile: AirfoilProfile::from_designation("0006").unwrap(),
            trailing_edge: TrailingEdge::Standard,
        }),
        ..guided(straight(NOSE, lead), straight(TAIL, trail))
    });
    let shell = wing.shell(Piece::Tip).unwrap();
    closes(&shell);
    closes(&wing.shell(Piece::Whole).unwrap());
    assert!((cap(&shell, Role::Tip).origin[2] - 140.0).abs() < 1e-9);
    let [upper, lower] = [Role::TipUpper, Role::TipLower].map(|role| patch(&shell, role));
    let [_, last] = ends(&upper.v_knots);
    assert!(distance(upper.eval(0.0, last)[0], lead) < 1e-6);
    let [a, b] = [upper, lower].map(|side| side.eval(1.0, last)[0]);
    let middle = [0, 1, 2].map(|k| 0.5 * (a[k] + b[k]));
    assert!(distance(middle, trail) < 1e-6);
    for inside in enclosed(&shell, [[0.0; 3], [100.0, 40.0, 130.0]]) {
        assert!((inside / shell.volume - 1.0).abs() < 0.01, "{inside}");
    }
}

#[test]
fn curves_that_make_no_tip_are_refused() {
    let crossing = guided(
        straight(NOSE, [70.0, 0.0, 140.0]),
        straight(TAIL, [50.0, 0.0, 140.0]),
    );
    assert!(refused(crossing).contains("curves cross"));
    let beside = guided(
        straight([-24.0, 0.0, 100.0], [0.0, 0.0, 140.0]),
        straight(TAIL, [50.0, 0.0, 140.0]),
    );
    assert!(refused(beside).contains("must start at the leading edge"));
    let uneven = guided(
        straight(NOSE, [0.0, 0.0, 140.0]),
        straight(TAIL, [50.0, 0.0, 130.0]),
    );
    assert!(refused(uneven).contains("same distance"));
    let back = guided(
        straight(NOSE, [0.0, 0.0, 140.0]),
        guide(&|t| [75.0 - 20.0 * t, 0.0, 100.0 + 60.0 * t - 40.0 * t * t]),
    );
    assert!(refused(back).contains("must run outwards"));
    let point = [50.0, 0.0, 140.0];
    let pointed = GuidedSpec {
        end: Some(EndProfile {
            profile: AirfoilProfile::from_designation("0006").unwrap(),
            trailing_edge: TrailingEdge::Standard,
        }),
        ..guided(straight(NOSE, point), straight(TAIL, point))
    };
    assert!(refused(pointed).contains("no place for an end profile"));
}
