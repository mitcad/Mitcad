// SPDX-License-Identifier: MIT
//! A face laid flat as a part's outline (mitcad#4131): its exterior and
//! holes, turned to run with the material on their left, its B-spline
//! edges kept as B-splines, its size the development's.

use std::f64::consts::{PI, TAU};

use mitcad_model::sheet::{BoundedCurve2, ParamSpan, SheetFaceDevelopment};
use mitcad_model_commands::sheet::developed_face::developed_face_regions;

use super::*;

fn edge(geometry: SegmentGeometry) -> BoundedCurve2 {
    BoundedCurve2 {
        geometry,
        range: ParamSpan {
            first: 0.0,
            last: 1.0,
        },
    }
}

fn line(a: [f64; 2], b: [f64; 2]) -> BoundedCurve2 {
    edge(SegmentGeometry::Line { start: a, end: b })
}

fn cylinder(faces: Vec<Vec<BoundedCurve2>>) -> SheetFaceDevelopment {
    SheetFaceDevelopment {
        oblique: None,
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radial_start: [1.0, 0.0, 0.0],
        angular_direction: [0.0, 1.0, 0.0],
        neutral_radius: 20.0,
        half_angle: 0.0,
        turn: TAU,
        closed: true,
        inner_is_front: false,
        faces,
    }
}

#[test]
fn a_full_wrap_with_a_hole_is_one_exterior_and_one_hole_at_its_size() {
    let w = TAU * 20.0;
    let face = vec![
        // Written against the way the outline runs: turned on the way.
        line([0.0, 0.0], [w, 0.0]),
        line([w, 50.0], [w, 0.0]),
        line([w, 50.0], [0.0, 50.0]),
        line([0.0, 0.0], [0.0, 50.0]),
        edge(SegmentGeometry::Circle {
            center: [w / 2.0, 25.0],
            radius: 5.0,
            start: 0.0,
        }),
    ];
    let regions = developed_face_regions(&cylinder(vec![face]), false).expect("regions");
    let view = developed_part_view("F1:side0", &regions).expect("outline");
    assert_eq!(view.face, "F1:side0");
    assert_eq!((view.outline.outer(), view.outline.inner()), (1, 1));
    let (lo, hi) = view.outline.bounds().expect("bounds");
    assert!((lo[0]).abs() < 1e-9 && (lo[1]).abs() < 1e-9, "{lo:?}");
    assert!(
        (hi[0] - w).abs() < 1e-9 && (hi[1] - 50.0).abs() < 1e-9,
        "{hi:?}"
    );
    // The exterior counter-clockwise, its pieces end to end; the hole
    // clockwise, a whole circle.
    let outer = &view.outline.loops[0];
    assert!(outer.outer && outer.signed_area() > 0.0);
    assert!((outer.signed_area() - w * 50.0).abs() < 1e-6);
    for pair in outer.pieces.windows(2) {
        let (a, b) = (pair[0].end(), pair[1].start());
        assert!((a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    }
    let hole = &view.outline.loops[1];
    assert!(!hole.outer && hole.signed_area() < 0.0);
    // (Its area as its points in 2 degree steps give it.)
    assert!((hole.signed_area().abs() - PI * 25.0).abs() < 0.05);
}

#[test]
fn a_developed_b_spline_edge_is_written_as_the_b_spline() {
    // A strip whose upper edge an oblique cut left: a cubic B-spline.
    let top = SegmentGeometry::BSpline {
        degree: 3,
        poles: vec![[10.0, 10.0], [7.0, 12.0], [3.0, 12.0], [0.0, 10.0]],
        weights: Vec::new(),
        knots: vec![0.0, 1.0],
        multiplicities: vec![4, 4],
        periodic: false,
    };
    let face = vec![
        line([0.0, 0.0], [10.0, 0.0]),
        line([10.0, 0.0], [10.0, 10.0]),
        edge(top),
        line([0.0, 10.0], [0.0, 0.0]),
    ];
    let mut strip = cylinder(vec![face]);
    strip.closed = false;
    let regions = developed_face_regions(&strip, false).expect("regions");
    let view = developed_part_view("F1:side0", &regions).expect("outline");
    assert_eq!(view.outline.loops.len(), 1);
    let pieces = &view.outline.loops[0].pieces;
    assert_eq!(pieces.len(), 4);
    assert_eq!(
        pieces
            .iter()
            .filter(|p| matches!(p, Piece::Spline { .. }))
            .count(),
        1
    );
    let (_, hi) = view.outline.bounds().expect("bounds");
    // The curve's highest point: 10 + 2 * 3/4 at its middle.
    assert!((hi[1] - 11.5).abs() < 1e-2, "{hi:?}");
}

#[test]
fn a_periodic_spline_edge_is_refused_in_words() {
    let periodic = edge(SegmentGeometry::BSpline {
        degree: 1,
        poles: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
        weights: Vec::new(),
        knots: vec![0.0, 1.0, 2.0, 3.0],
        multiplicities: vec![1, 1, 1, 1],
        periodic: true,
    });
    let regions = vec![mitcad_model::sheet::MaterialRegion {
        loops: vec![mitcad_model::sheet::MaterialLoop {
            edges: vec![mitcad_model::sheet::MaterialEdge {
                piece: mitcad_model::sheet::CurvePieceRef {
                    curve: mitcad_model::sheet::SheetCurveId::Generated {
                        feature: mitcad_model::ids::FeatureUid(0),
                        slot: 0,
                    },
                    piece: 0,
                },
                curve: periodic,
            }],
        }],
    }];
    let error = developed_part_view("F1:side0", &regions).expect_err("refused");
    assert!(error.contains("cannot write"), "{error}");
}
