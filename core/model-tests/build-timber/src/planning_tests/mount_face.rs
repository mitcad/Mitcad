// SPDX-License-Identifier: MIT
//! Mount holes over the holes of a face (`mount_face.rs`).

use std::f64::consts::PI;

use mitcad_model_build::internal::{Spots, poses};

fn gap(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn spots(spots: &[[f64; 2]]) -> Spots {
    let mid = |i: usize| {
        let all = || spots.iter().map(|s| s[i]);
        (all().fold(f64::INFINITY, f64::min) + all().fold(f64::NEG_INFINITY, f64::max)) / 2.0
    };
    Spots {
        spots: spots.to_vec(),
        middle: [mid(0), mid(1)],
    }
}

#[test]
fn a_square_pattern_fits_a_square_pattern_four_ways() {
    let square = [[0.0, 0.0], [30.0, 0.0], [30.0, 30.0], [0.0, 30.0]];
    let holes = square.map(|p| [p[0] + 100.0, p[1] + 40.0]);
    let found = poses(&spots(&square), &holes, 0.0);
    assert_eq!(found.len(), 4);
    for pose in &found {
        assert!(gap(pose.at, [115.0, 55.0]) < 1e-9, "{:?}", pose.at);
        assert_eq!(pose.under.len(), 4);
    }
}

#[test]
fn holes_off_by_more_than_the_tolerance_are_no_match() {
    let two = spots(&[[0.0, 0.0], [30.0, 0.0]]);
    assert_eq!(
        poses(&two, &[[5.0, 5.0], [35.0, 5.0], [90.0, 5.0]], 0.0).len(),
        2
    );
    assert!(poses(&two, &[[5.0, 5.0], [35.1, 5.0]], 0.0).is_empty());
    // One hole: over every hole, turned as the component is.
    let one = spots(&[[4.0, 0.0]]);
    let found = poses(&one, &[[5.0, 5.0], [35.0, 5.0]], PI / 2.0);
    assert_eq!(found.len(), 2);
    assert!(gap(found[0].at, [5.0, 5.0]) < 1e-9);
}
