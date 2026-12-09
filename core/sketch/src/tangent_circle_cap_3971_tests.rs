// SPDX-License-Identifier: MIT
//! The side of the line a full circle's inside tangent distance has its
//! cap on (mitcad#3971): written as `cap` only when there is one, read
//! back, absent in a dimension stored before it, and turned over with a
//! line that is to run the other way.

use serde_json::json;

use crate::cleanup::reverse_angle_ray;
use crate::ids::EntityUid;
use crate::{DimensionKind, LineSide, TangentSide};

fn kind(cap: Option<LineSide>) -> DimensionKind {
    DimensionKind::TangentDistance {
        circle: EntityUid(3),
        line: EntityUid(1),
        side: TangentSide::Inside,
        cap,
    }
}

#[test]
fn the_cap_side_is_written_only_when_there_is_one() {
    let with = json!({"type": "tangent_distance", "circle": "c3", "line": "c1",
                      "side": "inside", "cap": "left"});
    let read: DimensionKind = serde_json::from_value(with.clone()).unwrap();
    assert_eq!(read, kind(Some(LineSide::Left)));
    assert_eq!(serde_json::to_value(&read).unwrap(), with);
    // Stored before: no cap, written back as it was.
    let before = json!({"type": "tangent_distance", "circle": "c3", "line": "c1",
                        "side": "inside"});
    let read: DimensionKind = serde_json::from_value(before.clone()).unwrap();
    assert_eq!(read, kind(None));
    assert_eq!(serde_json::to_value(&read).unwrap(), before);
}

#[test]
fn the_side_of_a_point_and_the_other_side() {
    let (a, b) = ([0.0, 0.0], [10.0, 0.0]);
    assert_eq!(LineSide::of([5.0, 1.0], a, b), Some(LineSide::Left));
    assert_eq!(LineSide::of([5.0, -1.0], a, b), Some(LineSide::Right));
    assert_eq!(LineSide::of([5.0, 0.0], a, b), None);
    assert_eq!(LineSide::Left.other(), LineSide::Right);
    assert_eq!(LineSide::Right.other(), LineSide::Left);
}

#[test]
fn a_line_that_runs_the_other_way_turns_the_cap_side_over() {
    let mut k = kind(Some(LineSide::Left));
    reverse_angle_ray(&mut k, EntityUid(1));
    assert_eq!(k, kind(Some(LineSide::Right)));
    // Another line, or none written: as it was.
    reverse_angle_ray(&mut k, EntityUid(7));
    assert_eq!(k, kind(Some(LineSide::Right)));
    let mut none = kind(None);
    reverse_angle_ray(&mut none, EntityUid(1));
    assert_eq!(none, kind(None));
}
