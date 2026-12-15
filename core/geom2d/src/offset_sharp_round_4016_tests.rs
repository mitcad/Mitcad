// SPDX-License-Identifier: MIT
//! Derived offsets with sharp outer corners where the offsets on either
//! side of an outer corner do not cross (mitcad#4016): a line's offset
//! passing a small arc's offset circle keeps its round corner arc, while
//! the other outer corners run on to where the offsets cross, as an
//! imported offset of lines and arcs has them.

use std::f64::consts::{FRAC_1_SQRT_2, PI, SQRT_2};

use crate::geometry::{Curve2, P2, dist};
use crate::offset::{Join, Made, compute_derived};

/// A line along +x from (0, 0) to (10, 0), then a small arc about (11, -1)
/// (radius √2, counter-clockwise from (10, 0) to (10, -2): the chain turns
/// sharply right into it), then a line straight down from (10, -2) to
/// (10, -8) (the chain turns right again). Offset 1 to the left, both
/// corners are outer ones; the arc's offset (radius √2 - 1 about its
/// centre) never reaches the line's (y = 1), but runs on round its circle
/// to the second line's (x = 11) at (11, -√2).
fn chain() -> Vec<(Curve2, bool)> {
    vec![
        (
            Curve2::Line {
                a: [0.0, 0.0],
                b: [10.0, 0.0],
            },
            true,
        ),
        (
            Curve2::Arc {
                center: [11.0, -1.0],
                radius: SQRT_2,
                start: 0.75 * PI,
                end: 1.25 * PI,
            },
            true,
        ),
        (
            Curve2::Line {
                a: [10.0, -2.0],
                b: [10.0, -8.0],
            },
            true,
        ),
    ]
}

fn name(i: usize) -> String {
    format!("c{i}")
}

fn near(a: P2, b: P2) -> bool {
    dist(a, b) < 1e-9
}

#[test]
fn a_sharp_outer_corner_whose_offsets_do_not_cross_stays_round() {
    let computed = compute_derived(&chain(), -1.0, false, None, true, &name).unwrap();
    assert_eq!(computed.joins, vec![Join::Round, Join::Trim]);
    assert_eq!(computed.made.len(), 3);
    // The first line's offset ends where the source line does.
    let Made::Line(a, b) = &computed.made[0] else {
        panic!("the line's offset is a line: {:?}", computed.made[0]);
    };
    assert!(near(*a, [0.0, 1.0]) && near(*b, [10.0, 1.0]), "{a:?} {b:?}");
    // The round corner about the first corner, of the distance, joins it
    // to the arc's offset.
    assert_eq!(computed.corners.len(), 1, "{:?}", computed.corners);
    let (join, corner) = &computed.corners[0];
    assert_eq!(*join, 0);
    let Made::Arc { center, start, end } = corner else {
        panic!("the round corner is an arc: {corner:?}");
    };
    assert!(near(*center, [10.0, 0.0]), "{center:?}");
    let arc_start = [10.0 + FRAC_1_SQRT_2, -FRAC_1_SQRT_2];
    assert!(
        (near(*start, [10.0, 1.0]) && near(*end, arc_start))
            || (near(*end, [10.0, 1.0]) && near(*start, arc_start)),
        "{start:?} {end:?}"
    );
    // The arc's offset and the second line's run on to where they cross.
    let Made::Line(a, b) = &computed.made[2] else {
        panic!("the line's offset is a line: {:?}", computed.made[2]);
    };
    assert!(
        near(*a, [11.0, -SQRT_2]) && near(*b, [11.0, -8.0]),
        "{a:?} {b:?}"
    );
    assert!(
        near(computed.ends[1].1, [11.0, -SQRT_2]),
        "{:?}",
        computed.ends
    );
}

#[test]
fn without_sharp_both_outer_corners_are_round() {
    let computed = compute_derived(&chain(), -1.0, false, None, false, &name).unwrap();
    assert_eq!(computed.joins, vec![Join::Round, Join::Round]);
    assert_eq!(computed.corners.len(), 2);
}
