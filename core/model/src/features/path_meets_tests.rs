// SPDX-License-Identifier: MIT
//! The checks of a path that meets itself or passes close to itself
//! across its pieces (mitcad#5639), on paths of lines, arcs and a helix.

use super::*;
use crate::ids::FeatureUid;

fn line(name: &str, a: V3, b: V3) -> PathCurve {
    PathCurve {
        name: name.to_owned(),
        curve: Curve3::Line { start: a, end: b },
    }
}

/// Every piece checked alike, none from a 3D Equation Curve.
fn plain(path: &[PathCurve]) -> Checked {
    Checked::new(path, &vec![None; path.len()])
}

/// A U of two 40 mm legs `gap` apart along X, from the origin.
fn u_path(gap: f64) -> Vec<PathCurve> {
    vec![
        line("c1", [0.0, 0.0, 0.0], [40.0, 0.0, 0.0]),
        line("c2", [40.0, 0.0, 0.0], [40.0, gap, 0.0]),
        line("c3", [40.0, gap, 0.0], [0.0, gap, 0.0]),
    ]
}

#[test]
fn a_chain_that_crosses_itself_meets_where_it_crosses() {
    // Along X, up, and back down across the first line at (26.667, 0).
    let path = vec![
        line("c1", [0.0, 0.0, 0.0], [40.0, 0.0, 0.0]),
        line("c2", [40.0, 0.0, 0.0], [40.0, 20.0, 0.0]),
        line("c3", [40.0, 20.0, 0.0], [20.0, -10.0, 0.0]),
    ];
    let meeting = crossing(&path, &plain(&path)).expect("it crosses itself");
    assert_eq!(meeting.pieces, [0, 2]);
    assert!(
        distance(meeting.at, [80.0 / 3.0, 0.0, 0.0]) < 1e-9,
        "{meeting:?}"
    );
}

#[test]
fn a_closed_loop_meets_itself_only_at_its_joints() {
    let square = vec![
        line("c1", [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
        line("c2", [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
        line("c3", [10.0, 10.0, 0.0], [0.0, 10.0, 0.0]),
        line("c4", [0.0, 10.0, 0.0], [0.0, 0.0, 0.0]),
    ];
    assert_eq!(crossing(&square, &plain(&square)), None);
    // A loop of lines and a curve through one of their corners touches
    // itself there: a half circle from (0, 0) through (10, 10) to (20, 0)
    // closed by lines through (10, 10).
    let arc = PathCurve {
        name: "c5".to_owned(),
        curve: Curve3::Conic {
            center: [10.0, 0.0, 0.0],
            normal: [0.0, 0.0, -1.0],
            x_axis: [-1.0, 0.0, 0.0],
            major: 10.0,
            minor: 10.0,
            start: 0.0,
            end: std::f64::consts::PI,
            closed: false,
        },
    };
    let touching = vec![
        arc,
        line("c6", [20.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
        line("c7", [10.0, 10.0, 0.0], [0.0, 0.0, 0.0]),
    ];
    let meeting = crossing(&touching, &plain(&touching)).expect("it touches itself");
    assert!(
        distance(meeting.at, [10.0, 10.0, 0.0]) <= PATH_TOLERANCE,
        "{meeting:?}"
    );
    assert_eq!(meeting.pieces[0], 0, "{meeting:?}");
}

#[test]
fn legs_closer_than_the_width_pass_near_and_further_ones_do_not() {
    let path = u_path(10.0);
    let passing = near_pass(&path, &plain(&path), 12.0, None).expect("a near pass");
    assert!((passing.near.gap - 10.0).abs() < 1e-9, "{passing:?}");
    assert_eq!(passing.pieces, [0, 2]);
    assert_eq!(near_pass(&path, &plain(&path), 8.0, None), None);
    // Nothing meets.
    assert_eq!(crossing(&path, &plain(&path)), None);
}

#[test]
fn a_bend_however_tight_is_no_near_pass() {
    // An L whose legs are shorter than the width.
    let l = vec![
        line("c1", [0.0, 0.0, 0.0], [40.0, 0.0, 0.0]),
        line("c2", [40.0, 0.0, 0.0], [40.0, 30.0, 0.0]),
    ];
    assert_eq!(near_pass(&l, &plain(&l), 100.0, None), None);
    // A half circle of 10 mm radius under a 30 mm wide profile.
    let arc = vec![PathCurve {
        name: "c1".to_owned(),
        curve: Curve3::Conic {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 10.0,
            minor: 10.0,
            start: 0.0,
            end: std::f64::consts::PI,
            closed: false,
        },
    }];
    assert_eq!(near_pass(&arc, &plain(&arc), 30.0, None), None);
}

#[test]
fn legs_drawing_together_to_a_sharp_corner_or_round_a_tight_turn_pass_no_nearer() {
    // A closed triangle with a 45° corner at each end of its base: its
    // legs come within 4 mm of each other only nearer the corner than
    // they run apart.
    let triangle = vec![
        line("c1", [50.0, 0.0, 0.0], [60.0, 0.0, 0.0]),
        line("c2", [60.0, 0.0, 0.0], [55.0, 5.0, 0.0]),
        line("c3", [55.0, 5.0, 0.0], [50.0, 0.0, 0.0]),
    ];
    assert_eq!(near_pass(&triangle, &plain(&triangle), 4.0, None), None);
    // A line up, a tangent blend turning back down beside it within 2 mm
    // and on to a line along X: a tight turn, not the path coming back.
    let s = 200f64.sqrt() / 3.0;
    let hairpin = vec![
        line("c1", [-10.0, 0.0, 0.0], [-10.0, 10.0, 0.0]),
        PathCurve {
            name: "c2".to_owned(),
            curve: Curve3::BSpline {
                degree: 3,
                poles: vec![
                    [-10.0, 10.0, 0.0],
                    [-10.0, 10.0 + s, 0.0],
                    [-s, 0.0, 0.0],
                    [0.0; 3],
                ],
                weights: Vec::new(),
                knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            },
        },
        line("c3", [0.0; 3], [20.0, 0.0, 0.0]),
    ];
    for width in [2.0, 4.0] {
        assert_eq!(near_pass(&hairpin, &plain(&hairpin), width, None), None);
    }
    // A long thin closed loop: its long sides pass near each other.
    let thin = vec![
        line("c1", [0.0; 3], [40.0, 0.0, 0.0]),
        line("c2", [40.0, 0.0, 0.0], [40.0, 3.0, 0.0]),
        line("c3", [40.0, 3.0, 0.0], [0.0, 3.0, 0.0]),
        line("c4", [0.0, 3.0, 0.0], [0.0; 3]),
    ];
    let passing = near_pass(&thin, &plain(&thin), 4.0, None).expect("a near pass");
    assert!((passing.near.gap - 3.0).abs() < 1e-9, "{passing:?}");
    assert_eq!(passing.pieces, [0, 2]);
}

#[test]
fn only_the_swept_part_counts() {
    let path = u_path(10.0);
    // The first leg alone, and the first leg with the bottom.
    for to in [40.0, 50.0] {
        let part = SweptPart {
            from: 0.0,
            to,
            around: false,
        };
        assert_eq!(near_pass(&path, &plain(&path), 12.0, Some(part)), None);
    }
    let whole = SweptPart {
        from: 0.0,
        to: 90.0,
        around: false,
    };
    assert!(near_pass(&path, &plain(&path), 12.0, Some(whole)).is_some());
}

#[test]
fn a_helix_and_an_equation_curve_are_not_checked_against_themselves() {
    // Two turns 1 mm apart.
    let helix = vec![PathCurve {
        name: "curve1".to_owned(),
        curve: Curve3::Helix {
            center: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            radius: 5.0,
            pitch: 1.0,
            start: 0.0,
            end: 4.0 * std::f64::consts::PI,
        },
    }];
    assert_eq!(near_pass(&helix, &plain(&helix), 3.0, None), None);
    // A crossing piece made from a 3D Equation Curve: the curve's own
    // check, not this one.
    let path = vec![
        line("c1", [0.0, 0.0, 0.0], [40.0, 0.0, 0.0]),
        line("c2", [40.0, 0.0, 0.0], [40.0, 20.0, 0.0]),
        line("c3", [40.0, 20.0, 0.0], [20.0, -10.0, 0.0]),
    ];
    let source = EquationSource {
        feature: FeatureUid(1),
        tolerance: 0.01,
    };
    // Its pieces against each other are still checked.
    let checked = Checked::new(&path, &[Some(source), Some(source), Some(source)]);
    assert!(crossing(&path, &checked).is_some());
    let one = vec![PathCurve {
        name: "curve1".to_owned(),
        curve: Curve3::Line {
            start: [0.0; 3],
            end: [10.0, 0.0, 0.0],
        },
    }];
    assert_eq!(crossing(&one, &Checked::new(&one, &[Some(source)])), None);
}
