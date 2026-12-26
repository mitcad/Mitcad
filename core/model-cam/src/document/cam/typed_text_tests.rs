// SPDX-License-Identifier: MIT
//! Where a V-Carve's typed text runs (mitcad#5836): along a line read left
//! to right, over the top of an arc (read from its other end) and under
//! the bottom of one, round a whole circle from its top, and never along
//! an edge that is not level or of two kinds.

#[allow(unused_imports)]
use crate::ops::*;

use super::*;

fn seg(a: [f64; 3], b: [f64; 3], bulge: f64) -> Seg {
    Seg { a, b, bulge }
}

#[test]
fn a_line_drawn_right_to_left_is_read_left_to_right() {
    let anchor = path_anchor(&[seg([10.0, 5.0, 2.0], [0.0, 5.0, 2.0], 0.0)]).unwrap();
    assert_eq!(
        anchor,
        Anchor::Path {
            curve: Curve2::Line {
                a: [0.0, 5.0],
                b: [10.0, 5.0]
            },
            z: 2.0,
            flip: false
        }
    );
}

#[test]
fn an_arc_over_the_top_is_read_from_its_other_end() {
    // A half circle of radius 10 about the origin, counter-clockwise from
    // (10, 0) over (0, 10) to (-10, 0): bulge tan(π/4) = 1.
    let Anchor::Path { curve, flip, z } =
        path_anchor(&[seg([10.0, 0.0, 0.0], [-10.0, 0.0, 0.0], 1.0)]).unwrap()
    else {
        panic!("not a path");
    };
    assert!(flip);
    assert_eq!(z, 0.0);
    let Curve2::Arc {
        center,
        radius,
        start,
        end,
    } = curve
    else {
        panic!("not an arc: {curve:?}");
    };
    assert!(
        center[0].abs() < 1e-9 && center[1].abs() < 1e-9,
        "{center:?}"
    );
    assert!((radius - 10.0).abs() < 1e-9);
    assert!(
        start.abs() < 1e-9 && (end - PI).abs() < 1e-9,
        "{start} {end}"
    );
    // The same half circle drawn clockwise is the same path.
    let reversed = path_anchor(&[seg([-10.0, 0.0, 0.0], [10.0, 0.0, 0.0], -1.0)]).unwrap();
    let Anchor::Path {
        curve: Curve2::Arc { start, end, .. },
        flip: true,
        ..
    } = reversed
    else {
        panic!("{reversed:?}");
    };
    assert!(
        start.abs() < 1e-9 && (end - PI).abs() < 1e-9,
        "{start} {end}"
    );
}

#[test]
fn an_arc_under_the_bottom_is_read_as_drawn() {
    let anchor = path_anchor(&[seg([-10.0, 0.0, 0.0], [10.0, 0.0, 0.0], 1.0)]).unwrap();
    assert!(
        matches!(anchor, Anchor::Path { flip: false, .. }),
        "{anchor:?}"
    );
}

#[test]
fn a_whole_circle_is_read_over_its_top() {
    let halves = [
        seg([10.0, 0.0, 1.0], [-10.0, 0.0, 1.0], 1.0),
        seg([-10.0, 0.0, 1.0], [10.0, 0.0, 1.0], 1.0),
    ];
    let anchor = path_anchor(&halves).unwrap();
    assert!(
        matches!(
            anchor,
            Anchor::Path {
                curve: Curve2::Circle { .. },
                flip: true,
                ..
            }
        ),
        "{anchor:?}"
    );
}

#[test]
fn an_edge_not_level_or_of_lines_and_arcs_is_refused_in_words() {
    let sloped = path_anchor(&[seg([0.0, 0.0, 0.0], [10.0, 0.0, 1.0], 0.0)]).unwrap_err();
    assert_eq!(sloped, NOT_LEVEL);
    let mixed = path_anchor(&[
        seg([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], 0.0),
        seg([10.0, 0.0, 0.0], [20.0, 0.0, 0.0], 0.5),
    ])
    .unwrap_err();
    assert_eq!(mixed, NO_PATH);
}

#[test]
fn a_path_becomes_fixed_construction_entities_ending_in_its_curve() {
    let arc = Curve2::Arc {
        center: [0.0, 0.0],
        radius: 5.0,
        start: 0.0,
        end: PI,
    };
    let entities = path_entities(&arc).unwrap();
    assert_eq!(entities.len(), 4);
    assert!(entities.iter().all(|e| e.construction && e.fixed));
    assert!(matches!(entities[3].kind, EntityKind::Arc { .. }));
    assert_eq!(entities[3].id, EntityUid(4));
}
