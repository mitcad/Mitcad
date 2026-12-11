// SPDX-License-Identifier: MIT
//! Faces laid flat for Export Face as DXF (mitcad#4131): developments as
//! the kernel gives them become regions with their holes, turned over
//! where that shows the face from outside.

use std::f64::consts::{PI, TAU};

use super::*;
use crate::sheet::{BoundedCurve2, ParamSpan};

const R: f64 = 20.0;
const H: f64 = 50.0;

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

fn arc(center: [f64; 2], radius: f64, from: f64, to: f64) -> BoundedCurve2 {
    edge(SegmentGeometry::Arc {
        center,
        radius,
        start_angle: from,
        end_angle: to,
    })
}

fn development(faces: Vec<Vec<BoundedCurve2>>, cone: bool) -> SheetFaceDevelopment {
    SheetFaceDevelopment {
        oblique: None,
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radial_start: [1.0, 0.0, 0.0],
        angular_direction: [0.0, 1.0, 0.0],
        neutral_radius: if cone { 0.0 } else { R },
        half_angle: if cone { 0.6f64.asin() } else { 0.0 },
        turn: TAU,
        closed: true,
        inner_is_front: false,
        faces,
    }
}

fn rectangle(width: f64, height: f64) -> Vec<BoundedCurve2> {
    vec![
        line([0.0, 0.0], [width, 0.0]),
        line([width, 0.0], [width, height]),
        line([width, height], [0.0, height]),
        line([0.0, height], [0.0, 0.0]),
    ]
}

/// The ends of every edge of the regions.
fn ends(regions: &[MaterialRegion]) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for edge in regions.iter().flat_map(|r| &r.loops).flat_map(|l| &l.edges) {
        match &edge.curve.geometry {
            SegmentGeometry::Line { start, end } => out.extend([*start, *end]),
            SegmentGeometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                for a in [start_angle, end_angle] {
                    out.push([center[0] + radius * a.cos(), center[1] + radius * a.sin()]);
                }
            }
            other => panic!("an edge of another kind: {other:?}"),
        }
    }
    out
}

fn span(points: &[[f64; 2]], axis: usize) -> (f64, f64) {
    points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[axis]), hi.max(p[axis]))
        })
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9
}

#[test]
fn a_cylinder_strip_lies_flat_as_its_rectangle_seen_from_outside() {
    let width = R * PI / 2.0;
    let mut strip = development(vec![rectangle(width, H)], false);
    strip.closed = false;
    strip.turn = PI / 2.0;
    let regions = developed_face_regions(&strip, false).expect("laid flat");
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].loops.len(), 1);
    assert_eq!(regions[0].loops[0].edges.len(), 4);
    let points = ends(&regions);
    let (x0, x1) = span(&points, 0);
    let (y0, y1) = span(&points, 1);
    assert!(near(x0, 0.0) && near(x1, width), "{x0} {x1}");
    assert!(near(y0, 0.0) && near(y1, H), "{y0} {y1}");
    // An inner face (a bore) is seen from the axis: turned over; and once
    // more by a mirrored occurrence.
    strip.inner_is_front = true;
    let (x0, x1) = span(&ends(&developed_face_regions(&strip, false).unwrap()), 0);
    assert!(near(x0, -width) && near(x1, 0.0), "{x0} {x1}");
    let (x0, x1) = span(&ends(&developed_face_regions(&strip, true).unwrap()), 0);
    assert!(near(x0, 0.0) && near(x1, width), "{x0} {x1}");
}

#[test]
fn a_full_wrap_opens_at_its_seam_with_a_hole_across_it_as_two_notches() {
    // 2 pi R wide; a hole of radius 5 at height 25 across the seam leaves
    // half of it at each side, in the outline itself.
    let w = TAU * R;
    let wrap = vec![
        line([0.0, 0.0], [w, 0.0]),
        line([w, 0.0], [w, 20.0]),
        arc([w, 25.0], 5.0, PI / 2.0, 3.0 * PI / 2.0),
        line([w, 30.0], [w, H]),
        line([w, H], [0.0, H]),
        line([0.0, H], [0.0, 30.0]),
        arc([0.0, 25.0], 5.0, -PI / 2.0, PI / 2.0),
        line([0.0, 20.0], [0.0, 0.0]),
    ];
    let regions =
        developed_face_regions(&development(vec![wrap], false), false).expect("laid flat");
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].loops.len(), 1, "the notches are in the outline");
    assert_eq!(regions[0].loops[0].edges.len(), 8);
    let (x0, x1) = span(&ends(&regions), 0);
    assert!(near(x0, 0.0) && near(x1, w), "{x0} {x1}");
    // A hole clear of the seam stays a hole of the region.
    let mut holed = rectangle(w, H);
    holed.push(edge(SegmentGeometry::Circle {
        center: [w / 2.0, 25.0],
        radius: 5.0,
        start: 0.0,
    }));
    let regions = developed_face_regions(&development(vec![holed], false), false).unwrap();
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].loops.len(), 2);
}

#[test]
fn a_seam_inside_a_face_is_no_cut() {
    // Half a turn across the seam at x = 10: the wire runs up the seam and
    // back down it, two lines in one place, which the outline leaves out.
    let mut strip = development(
        vec![vec![
            line([0.0, 0.0], [10.0, 0.0]),
            line([10.0, 0.0], [10.0, H]),
            line([10.0, H], [10.0, 0.0]),
            line([10.0, 0.0], [30.0, 0.0]),
            line([30.0, 0.0], [30.0, H]),
            line([30.0, H], [10.0, H]),
            line([10.0, H], [0.0, H]),
            line([0.0, H], [0.0, 0.0]),
        ]],
        false,
    );
    strip.closed = false;
    let regions = developed_face_regions(&strip, false).expect("laid flat");
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].loops.len(), 1);
    assert_eq!(regions[0].loops[0].edges.len(), 6);
    assert!(
        !ends(&regions)
            .iter()
            .any(|p| near(p[0], 10.0) && near(p[1], H / 2.0))
    );
    for edge in &regions[0].loops[0].edges {
        if let SegmentGeometry::Line { start, end } = edge.curve.geometry {
            assert!(
                !(near(start[0], 10.0) && near(end[0], 10.0)),
                "{start:?} {end:?}"
            );
        }
    }
}

#[test]
fn a_cone_frustum_lies_flat_as_its_sector_seen_from_outside() {
    // Radii 30 and 60, half angle asin 0.6: arcs of radius 50 and 100 about
    // the apex over 1.2 pi, as long as the circles (60 pi and 120 pi).
    let phi = 1.2 * PI;
    let (c, s) = (phi.cos(), phi.sin());
    let sector = vec![
        line([50.0, 0.0], [100.0, 0.0]),
        arc([0.0, 0.0], 100.0, 0.0, phi),
        line([100.0 * c, 100.0 * s], [50.0 * c, 50.0 * s]),
        arc([0.0, 0.0], 50.0, 0.0, phi),
    ];
    let regions =
        developed_face_regions(&development(vec![sector], true), false).expect("laid flat");
    assert_eq!(regions.len(), 1);
    let mut arcs = Vec::new();
    for edge in &regions[0].loops[0].edges {
        match &edge.curve.geometry {
            SegmentGeometry::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                assert!(near(center[0], 0.0) && near(center[1], 0.0));
                arcs.push(radius * (end_angle - start_angle).rem_euclid(TAU));
            }
            SegmentGeometry::Line { start, end } => {
                let length = ((end[0] - start[0]).powi(2) + (end[1] - start[1]).powi(2)).sqrt();
                assert!(near(length, 50.0), "{length}");
            }
            other => panic!("{other:?}"),
        }
    }
    arcs.sort_by(f64::total_cmp);
    assert!(
        near(arcs[0], 60.0 * PI) && near(arcs[1], 120.0 * PI),
        "{arcs:?}"
    );
    // Seen from outside an outer face, the angle runs clockwise: the chart
    // is turned over, the generator at angle 0 now along -x.
    let points = ends(&regions);
    assert!(points.iter().any(|p| near(p[0], -100.0) && near(p[1], 0.0)));
    assert!(!points.iter().any(|p| near(p[0], 100.0) && near(p[1], 0.0)));
}

#[test]
fn turned_over_curves_run_where_their_mirror_images_do() {
    let at = |g: &SegmentGeometry, t: f64| -> [f64; 2] {
        match g {
            SegmentGeometry::Arc { center, radius, .. } => {
                [center[0] + radius * t.cos(), center[1] + radius * t.sin()]
            }
            SegmentGeometry::EllipseArc {
                center,
                major_radius,
                minor_radius,
                rotation,
                ..
            } => {
                let (x, y) = (major_radius * t.cos(), minor_radius * t.sin());
                [
                    center[0] + x * rotation.cos() - y * rotation.sin(),
                    center[1] + x * rotation.sin() + y * rotation.cos(),
                ]
            }
            other => panic!("{other:?}"),
        }
    };
    let range = |g: &SegmentGeometry| match g {
        SegmentGeometry::Arc {
            start_angle,
            end_angle,
            ..
        }
        | SegmentGeometry::EllipseArc {
            start_angle,
            end_angle,
            ..
        } => (*start_angle, *end_angle),
        other => panic!("{other:?}"),
    };
    let curves = [
        SegmentGeometry::Arc {
            center: [3.0, 4.0],
            radius: 2.0,
            start_angle: 0.2,
            end_angle: 1.4,
        },
        SegmentGeometry::EllipseArc {
            center: [3.0, 4.0],
            major_radius: 5.0,
            minor_radius: 2.0,
            rotation: 0.3,
            start_angle: 0.2,
            end_angle: 1.4,
        },
    ];
    for g in &curves {
        let t = turned_over(g);
        let (a, b) = range(g);
        let (ta, tb) = range(&t);
        // The start of one is the end of the other, mirrored.
        let p = at(g, a);
        let q = at(&t, tb);
        assert!(near(-p[0], q[0]) && near(p[1], q[1]), "{p:?} {q:?}");
        let p = at(g, b);
        let q = at(&t, ta);
        assert!(near(-p[0], q[0]) && near(p[1], q[1]), "{p:?} {q:?}");
    }
}
