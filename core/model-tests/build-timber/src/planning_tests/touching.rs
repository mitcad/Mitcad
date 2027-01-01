// SPDX-License-Identifier: MIT
//! The profiles that touch a side (`touching.rs`).

use mitcad_model::internal::build::V3;
use mitcad_model_build::internal::{along_side, footprint};

/// The corners of a box.
fn body(min: V3, max: V3) -> Vec<V3> {
    mitcad_model::kernel::BoundingBox { min, max }
        .corners()
        .collect()
}

fn near(found: Option<(f64, f64)>, expected: (f64, f64)) -> bool {
    found.is_some_and(|(a, b)| (a - expected.0).abs() < 1e-9 && (b - expected.1).abs() < 1e-9)
}

#[test]
fn only_what_touches_the_side_across_the_part_leaves_a_footprint() {
    let across = (-15.0, 15.0);
    // Its end on the side, and one that reaches into it (a miter).
    let end = body([0.0, -15.0, 0.0], [30.0, 15.0, 400.0]);
    assert!(near(footprint(&end, across, 1000.0), (0.0, 30.0)));
    let into = body([970.0, -15.0, -30.0], [1000.0, 15.0, 400.0]);
    assert!(near(footprint(&into, across, 1000.0), (970.0, 1000.0)));
    // Off the side, however little a person sees of it; beside it, flush
    // with its plane; past its end; on the other slot.
    for (min, max) in [
        ([0.0, -15.0, 0.1], [30.0, 15.0, 400.0]),
        ([0.0, -15.0, -30.0], [30.0, 15.0, 0.0]),
        ([-30.0, -15.0, -30.0], [0.0, 15.0, 400.0]),
        ([1000.0, -15.0, -30.0], [1030.0, 15.0, 400.0]),
        ([0.0, 15.0, 0.0], [30.0, 45.0, 400.0]),
    ] {
        assert_eq!(footprint(&body(min, max), across, 1000.0), None, "{min:?}");
    }
    // Partly in the part's way across: as far along as it is there.
    let partly = body([100.0, 10.0, 0.0], [130.0, 60.0, 400.0]);
    assert!(near(footprint(&partly, across, 1000.0), (100.0, 130.0)));
}

#[test]
fn a_leaning_profile_meets_the_side_farther_along_as_it_moves_off() {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    // Square to the side only a move along it counts.
    assert_eq!(along_side([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), 1.0);
    assert_eq!(along_side([0.0, 0.0, 1.0], [0.0, 0.0, 1.0]), 0.0);
    // At 45 degrees towards end B a move off the side takes the foot as
    // far back; one along its own axis leaves the foot where it is.
    assert_eq!(along_side([0.0, 0.0, 1.0], [s, 0.0, s]), -1.0);
    assert_eq!(along_side([s, 0.0, s], [s, 0.0, s]), 0.0);
}
