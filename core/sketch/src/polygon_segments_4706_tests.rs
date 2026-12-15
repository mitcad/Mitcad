// SPDX-License-Identifier: MIT
//! Control polygon segments (mitcad#4706, GitHub mitcad/Mitcad#1584): the
//! segment ids read and written, which control lists still have a segment,
//! the checks against the sketch and the kinds' references.

use super::polygon_segments::{SegmentRef, SegmentTo, check_segment, lost_segments};
use super::{ConstraintKind, DimensionKind, Entity, EntityIndex, EntityKind, Ref};
use crate::ids::EntityUid;

fn u(n: u32) -> EntityUid {
    EntityUid(n)
}

fn segment(curve: u32, a: u32, b: u32) -> SegmentRef {
    SegmentRef {
        curve: u(curve),
        a: u(a),
        b: u(b),
    }
}

#[test]
fn a_segment_is_written_as_its_spline_and_two_points() {
    let s = segment(7, 3, 4);
    assert_eq!(s.to_string(), "c7:p3-p4");
    assert_eq!("c7:p3-p4".parse::<SegmentRef>().unwrap(), s);
    assert_eq!(
        serde_json::to_value(s).unwrap(),
        serde_json::json!("c7:p3-p4")
    );
    for bad in ["c7", "c7:p3", "c7:p3:p4", "p7:p3-p4", "c7:c3-p4", "c7:p3-"] {
        assert!(bad.parse::<SegmentRef>().is_err(), "{bad}");
    }
    assert_eq!("c5".parse::<SegmentTo>().unwrap(), SegmentTo::Curve(u(5)));
    assert_eq!(
        "c7:p4-p5".parse::<SegmentTo>().unwrap(),
        SegmentTo::Segment(segment(7, 4, 5))
    );
    assert_eq!(SegmentTo::Segment(s).to_string(), "c7:p3-p4");
}

#[test]
fn a_segment_is_there_while_its_points_are_consecutive() {
    let control = [u(1), u(2), u(3), u(4)];
    assert!(segment(9, 2, 3).is_in(&control));
    assert!(!segment(9, 3, 2).is_in(&control), "against the order");
    assert!(!segment(9, 1, 3).is_in(&control), "not next to each other");
    // A point between them (Insert Point) removes it; others stay.
    let inserted = [u(1), u(2), u(5), u(3), u(4)];
    let lost = lost_segments([segment(9, 2, 3), segment(9, 3, 4)], |c| {
        (c == u(9)).then_some(&inserted[..])
    });
    assert_eq!(lost, vec![segment(9, 2, 3)]);
    // A spline that is gone loses all of them.
    assert_eq!(
        lost_segments([segment(9, 3, 4)], |_| None),
        vec![segment(9, 3, 4)]
    );
}

#[test]
fn a_segment_is_checked_against_its_spline_in_words() {
    let point = |id: u32, at: [f64; 2]| Entity::new(u(id), EntityKind::Point { at });
    let entities = vec![
        point(1, [0.0, 0.0]),
        point(2, [10.0, 10.0]),
        point(3, [20.0, 10.0]),
        point(4, [30.0, 0.0]),
        Entity::new(
            u(9),
            EntityKind::Spline {
                degree: 3,
                control: vec![u(1), u(2), u(3), u(4)],
                weights: Vec::new(),
                knots: Vec::new(),
            },
        ),
        Entity::new(
            u(10),
            EntityKind::Line {
                start: u(1),
                end: u(4),
                centerline: false,
            },
        ),
    ];
    let index = EntityIndex::new(&entities);
    assert!(check_segment(&index, "k1", segment(9, 2, 3)).is_ok());
    let e = check_segment(&index, "k1", segment(9, 3, 2)).unwrap_err();
    assert!(e.contains("against the control points' order"), "{e}");
    let e = check_segment(&index, "k1", segment(9, 1, 3)).unwrap_err();
    assert!(e.contains("not consecutive control points"), "{e}");
    let e = check_segment(&index, "k1", segment(10, 1, 4)).unwrap_err();
    // Says what is wanted, without the found curve's kind as a value
    // (mitcad#4840: a type name in a template stays English everywhere).
    assert!(e.contains("c10 is not a spline by control points"), "{e}");
    assert!(!e.contains("is a line"), "{e}");
    let e = check_segment(&index, "k1", segment(11, 1, 2)).unwrap_err();
    assert!(e.contains("does not exist"), "{e}");
}

#[test]
fn segment_kinds_name_the_spline_and_both_points() {
    let s = segment(9, 2, 3);
    let kind = ConstraintKind::SegmentParallel {
        segment: s,
        to: SegmentTo::Curve(u(10)),
    };
    assert_eq!(
        kind.refs(),
        vec![
            Ref::Curve(u(9)),
            Ref::Point(u(2)),
            Ref::Point(u(3)),
            Ref::Curve(u(10))
        ]
    );
    assert_eq!(kind.segments(), vec![s]);
    assert_eq!(kind.type_name(), "segment_parallel");
    let written = serde_json::to_value(&kind).unwrap();
    assert_eq!(
        written,
        serde_json::json!({"type": "segment_parallel", "segment": "c9:p2-p3", "to": "c10"})
    );
    assert_eq!(
        serde_json::from_value::<ConstraintKind>(written).unwrap(),
        kind
    );
    let angle = DimensionKind::SegmentAngle {
        segment: s,
        to: SegmentTo::Segment(segment(9, 3, 4)),
        reverse: false,
    };
    assert_eq!(angle.segments(), vec![s, segment(9, 3, 4)]);
    assert!(angle.is_angular());
    assert_eq!(angle.type_name(), "segment_angle");
    let length = DimensionKind::SegmentLength { segment: s };
    assert_eq!(length.type_name(), "segment_length");
    assert!(!length.is_angular());
}
