// SPDX-License-Identifier: MIT
//! A point on a control polygon segment, at its middle, and a segment on
//! one line with a line or another segment (mitcad#6573, GitHub
//! mitcad/Mitcad#1920): the kinds read and written, what they refer to,
//! and which references name one item twice.

use super::polygon_segments::{SegmentRef, SegmentTo};
use super::{ConstraintKind, DimensionKind, Ref};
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

fn collinear(a: SegmentRef, b: SegmentRef) -> ConstraintKind {
    ConstraintKind::SegmentCollinear {
        segment: a,
        to: SegmentTo::Segment(b),
    }
}

#[test]
fn the_kinds_are_written_with_their_point_and_segment() {
    let s = segment(9, 2, 3);
    let on_segment = vec![
        Ref::Point(u(12)),
        Ref::Curve(u(9)),
        Ref::Point(u(2)),
        Ref::Point(u(3)),
    ];
    let cases = [
        (
            ConstraintKind::SegmentCoincident {
                point: Ref::Point(u(12)),
                segment: s,
            },
            serde_json::json!({"type": "segment_coincident", "point": "p12", "segment": "c9:p2-p3"}),
            on_segment.clone(),
        ),
        (
            ConstraintKind::SegmentMidpoint {
                point: u(12),
                segment: s,
            },
            serde_json::json!({"type": "segment_midpoint", "point": "p12", "segment": "c9:p2-p3"}),
            on_segment,
        ),
        (
            ConstraintKind::SegmentCollinear {
                segment: s,
                to: SegmentTo::Curve(u(10)),
            },
            serde_json::json!({"type": "segment_collinear", "segment": "c9:p2-p3", "to": "c10"}),
            vec![
                Ref::Curve(u(9)),
                Ref::Point(u(2)),
                Ref::Point(u(3)),
                Ref::Curve(u(10)),
            ],
        ),
    ];
    for (kind, written, refs) in cases {
        assert_eq!(serde_json::to_value(&kind).unwrap(), written);
        assert_eq!(
            serde_json::from_value::<ConstraintKind>(written).unwrap(),
            kind
        );
        assert_eq!(kind.refs(), refs);
        assert_eq!(kind.segments(), vec![s]);
        assert!(!kind.names_twice());
    }
}

#[test]
fn a_midpoint_of_a_line_goes_on_a_segment() {
    let written =
        serde_json::json!({"type": "segment_coincident", "point": "c4:mid", "segment": "c9:p2-p3"});
    let kind: ConstraintKind = serde_json::from_value(written).unwrap();
    assert!(kind.names_mid());
}

#[test]
fn two_segments_of_one_spline_are_not_one_item_twice() {
    // Next to each other they share the control point between them.
    assert!(!collinear(segment(9, 1, 2), segment(9, 2, 3)).names_twice());
    assert!(!collinear(segment(9, 1, 2), segment(9, 3, 4)).names_twice());
    assert!(collinear(segment(9, 1, 2), segment(9, 1, 2)).names_twice());
    let angle = DimensionKind::SegmentAngle {
        segment: segment(9, 1, 2),
        to: SegmentTo::Segment(segment(9, 2, 3)),
        reverse: false,
    };
    assert!(!angle.names_twice());
    // A point that is one of the segment's own control points.
    let own = ConstraintKind::SegmentMidpoint {
        point: u(2),
        segment: segment(9, 2, 3),
    };
    assert!(own.names_twice());
    // Without segments, any item twice, as before.
    assert!(ConstraintKind::coincident(u(4), Ref::Point(u(4))).names_twice());
    assert!(!ConstraintKind::coincident(u(4), Ref::Point(u(5))).names_twice());
}
