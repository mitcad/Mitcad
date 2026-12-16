// SPDX-License-Identifier: MIT
//! Convert Mesh's arcs inside a section's loops (mitcad#5013): a rounded
//! rectangle, a slot, a plate with rounded corners and a slot through it,
//! built here as meshes, keep each round as one arc (one cylindrical side
//! face), named loop by loop; an arc that would reach across another loop is
//! refused; and the feature on the mock kernel. The OCCT kernel's solids are
//! checked by the reported backplate (`cli.f3d_reported_enclosure_meshes`).

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use serde_json::json;

use super::prism::{certify_nesting, fit_loop};
use super::tests::{block_and_mesh, caps, extruded, levels, near, wall};
use super::{SectionArc, SectionLoop, convert_prismatic_mesh, profile_regions};
use crate::exchange::TriangleMesh;
use crate::profile::SegmentGeometry;
use crate::test_support::def;

type P2 = [f64; 2];

/// The corners of `chords` chords on a circle from angle `from` to `to`
/// (radians), both ends included.
fn arc_points(center: P2, radius: f64, from: f64, to: f64, chords: usize) -> Vec<P2> {
    (0..=chords)
        .map(|k| {
            let a = from + (to - from) * k as f64 / chords as f64;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
        })
        .collect()
}

/// A rectangle `width` by `height` about `center` with its corners rounded
/// to `radius`, each round `chords` chords; counter-clockwise from the
/// start of its bottom right round.
fn rounded_rectangle(center: P2, width: f64, height: f64, radius: f64, chords: usize) -> Vec<P2> {
    let (x, y) = (width / 2.0 - radius, height / 2.0 - radius);
    let centers = [[x, -y], [x, y], [-x, y], [-x, -y]];
    (0..4)
        .flat_map(|q| {
            let c = [center[0] + centers[q][0], center[1] + centers[q][1]];
            let from = FRAC_PI_2 * (q as f64 - 1.0);
            arc_points(c, radius, from, from + FRAC_PI_2, chords)
        })
        .collect()
}

/// A slot about `center` along x: two round ends of `radius`, their centres
/// `length` apart, each end `chords` chords; counter-clockwise from the
/// start of its right end.
fn slot(center: P2, length: f64, radius: f64, chords: usize) -> Vec<P2> {
    let right = [center[0] + length / 2.0, center[1]];
    let left = [center[0] - length / 2.0, center[1]];
    let mut points = arc_points(right, radius, -FRAC_PI_2, FRAC_PI_2, chords);
    points.extend(arc_points(left, radius, FRAC_PI_2, 3.0 * FRAC_PI_2, chords));
    points
}

/// A plate of the convex `outer` loop with the convex `inner` loop through
/// it (both counter-clockwise around the origin, which lies inside both),
/// `height` thick. Each cap is the strip between the two loops, zipped by
/// the corners' angles about the origin.
fn plate_with_hole(outer: &[P2], inner: &[P2], height: f64) -> TriangleMesh {
    // Angles from a direction no corner has, each loop from its smallest.
    let base = -3.0;
    let angle = |p: P2| base + (p[1].atan2(p[0]) - base).rem_euclid(TAU);
    let from_smallest = |points: &[P2]| {
        let first = (0..points.len())
            .min_by(|&i, &j| angle(points[i]).total_cmp(&angle(points[j])))
            .unwrap();
        let mut points = points.to_vec();
        points.rotate_left(first);
        points
    };
    let (outer, inner) = (from_smallest(outer), from_smallest(inner));
    let (n, k) = (outer.len(), inner.len());
    let mut section = outer.clone();
    section.extend(inner.iter().copied());
    let m = section.len() as u32;
    let o = |i: usize| (i % n) as u32;
    let h = |j: usize| (n + j % k) as u32;
    let turn = |points: &[P2], i: usize| {
        let wraps = (i / points.len()) as f64;
        angle(points[i % points.len()]) + wraps * TAU
    };
    let mut triangles = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n || j < k {
        if j == k || (i < n && turn(&outer, i + 1) < turn(&inner, j + 1)) {
            caps(&mut triangles, [o(i), o(i + 1), h(j)], m);
            i += 1;
        } else {
            caps(&mut triangles, [o(i), h(j + 1), h(j)], m);
            j += 1;
        }
    }
    for i in 0..n {
        wall(&mut triangles, o(i), o(i + 1), m);
    }
    for j in 0..k {
        wall(&mut triangles, h(j + 1), h(j), m);
    }
    TriangleMesh {
        vertices: levels(&section, height),
        triangles,
    }
}

/// The arcs of a fitted loop of lines and arcs.
fn arcs(section: &SectionLoop) -> Vec<SectionArc> {
    match section {
        SectionLoop::Outline(edges) => edges.iter().filter_map(|e| e.arc).collect(),
        other => panic!("not a loop of lines and arcs: {other:?}"),
    }
}

/// Where an arc segment starts and ends.
fn arc_ends(geometry: &SegmentGeometry) -> (P2, P2) {
    let SegmentGeometry::Arc {
        center,
        radius,
        start_angle,
        end_angle,
    } = *geometry
    else {
        panic!("not an arc: {geometry:?}");
    };
    let at = |a: f64| [center[0] + radius * a.cos(), center[1] + radius * a.sin()];
    (at(start_angle), at(end_angle))
}

fn same(p: P2, q: P2, tolerance: f64) -> bool {
    near(p[0], q[0], tolerance) && near(p[1], q[1], tolerance)
}

/// A rounded rectangle 40 x 20 with corners of radius 4, each 6 chords of
/// 15 degrees (0.034 mm from the arc): within 0.05 mm each corner is one
/// arc between the four straight edges, so the extrusion has 4 planar and
/// 4 cylindrical side faces besides its two caps, named c1..c8
/// counter-clockwise from the lowest corner; within 0.02 mm the corners
/// stay chords.
#[test]
fn a_rounded_rectangle_becomes_four_planes_and_four_cylinders() {
    let mesh = extruded(&rounded_rectangle([20.0, 10.0], 40.0, 20.0, 4.0, 6), 10.0);
    let prism = convert_prismatic_mesh(&mesh, 0.05).unwrap();
    assert_eq!(prism.regions.len(), 1);
    let region = &prism.regions[0];
    assert!(region.holes.is_empty());
    let SectionLoop::Outline(edges) = &region.outer else {
        panic!("{:?}", region.outer)
    };
    assert_eq!(edges.len(), 8, "{edges:?}");
    for (k, edge) in edges.iter().enumerate() {
        assert_eq!(edge.arc.is_some(), k % 2 == 0, "{edges:?}");
    }
    for arc in arcs(&region.outer) {
        assert!(near(arc.radius, 4.0, 1e-9), "{arc:?}");
        assert!(near(arc.sweep, FRAC_PI_2, 1e-9), "{arc:?}");
    }
    let area = 40.0 * 20.0 - (4.0 - PI) * 16.0;
    assert!(
        near(prism.volume(), area * 10.0, 1e-6),
        "{}",
        prism.volume()
    );

    let regions = profile_regions(&prism);
    assert_eq!(
        regions[0].key.to_string(),
        "r{c1[c8,c2],c2[c1,c3],c3[c2,c4],c4[c3,c5],c5[c4,c6],c6[c5,c7],c7[c6,c8],c8[c7,c1]}"
    );
    let segments = &regions[0].loops[0].segments;
    assert_eq!(segments.len(), 8);
    // c1 the bottom left round from (0, 4) to (4, 0), c2 the bottom edge.
    let (start, end) = arc_ends(&segments[0].geometry);
    assert!(same(start, [0.0, 4.0], 1e-9) && same(end, [4.0, 0.0], 1e-9));
    match segments[1].geometry {
        SegmentGeometry::Line { start, end } => {
            assert!(same(start, [4.0, 0.0], 1e-12) && same(end, [36.0, 0.0], 1e-12));
        }
        ref other => panic!("{other:?}"),
    }
    // Every round meets the edges before and after it at their corners.
    for k in [0, 2, 4, 6] {
        let (start, end) = arc_ends(&segments[k].geometry);
        let SegmentGeometry::Line { end: before, .. } = segments[(k + 7) % 8].geometry else {
            panic!("{:?}", segments[(k + 7) % 8]);
        };
        let SegmentGeometry::Line { start: after, .. } = segments[k + 1].geometry else {
            panic!("{:?}", segments[k + 1]);
        };
        assert!(
            same(start, before, 1e-12) && same(end, after, 1e-12),
            "{k}: {start:?} {end:?} {before:?} {after:?}"
        );
    }

    // Within a tolerance below the chords' distance from the arcs the
    // corners stay chords: 4 x 7 corners.
    let prism = convert_prismatic_mesh(&mesh, 0.02).unwrap();
    assert!(
        matches!(&prism.regions[0].outer, SectionLoop::Polygon(p) if p.len() == 28),
        "{:?}",
        prism.regions[0].outer
    );
}

/// A slot (round ends of radius 4, 30 apart, each 12 chords of 15 degrees)
/// keeps its round ends as two half-turn arcs between its two straight
/// edges.
#[test]
fn a_rounded_slot_converts_with_its_arcs() {
    let mesh = extruded(&slot([0.0, 0.0], 30.0, 4.0, 12), 5.0);
    let prism = convert_prismatic_mesh(&mesh, 0.05).unwrap();
    let outer = &prism.regions[0].outer;
    let SectionLoop::Outline(edges) = outer else {
        panic!("{outer:?}")
    };
    assert_eq!(edges.len(), 4, "{edges:?}");
    let arcs = arcs(outer);
    assert_eq!(arcs.len(), 2, "{arcs:?}");
    for arc in &arcs {
        assert!(near(arc.radius, 4.0, 1e-9), "{arc:?}");
        assert!(near(arc.sweep, PI, 1e-9), "{arc:?}");
    }
    let mut centers: Vec<f64> = arcs.iter().map(|a| a.center[0]).collect();
    centers.sort_by(f64::total_cmp);
    assert!(near(centers[0], -15.0, 1e-9) && near(centers[1], 15.0, 1e-9));
    let area = 30.0 * 8.0 + PI * 16.0;
    assert!(near(prism.volume(), area * 5.0, 1e-6), "{}", prism.volume());
    let regions = profile_regions(&prism);
    let kinds: Vec<bool> = regions[0].loops[0]
        .segments
        .iter()
        .map(|s| matches!(s.geometry, SegmentGeometry::Arc { .. }))
        .collect();
    assert_eq!(kinds.iter().filter(|a| **a).count(), 2, "{kinds:?}");
}

/// A plate 60 x 30 with corners of radius 5 (6 chords each) and a slot
/// through it (round ends of radius 4, 20 apart): one region, its outline
/// 4 lines and 4 arcs counter-clockwise (c1..c8), its hole 2 lines and 2
/// arcs clockwise (c9..c12, the arcs turning clockwise).
#[test]
fn a_plate_with_rounded_corners_and_a_slot_through_it() {
    let outer = rounded_rectangle([0.0, 0.0], 60.0, 30.0, 5.0, 6);
    let inner = slot([0.0, 0.0], 20.0, 4.0, 12);
    let mesh = plate_with_hole(&outer, &inner, 4.0);
    let prism = convert_prismatic_mesh(&mesh, 0.05).unwrap();
    assert_eq!(prism.regions.len(), 1);
    let region = &prism.regions[0];
    assert_eq!(arcs(&region.outer).len(), 4);
    assert_eq!(region.holes.len(), 1);
    let hole = arcs(&region.holes[0]);
    assert_eq!(hole.len(), 2, "{hole:?}");
    for arc in &hole {
        assert!(near(arc.radius, 4.0, 1e-9), "{arc:?}");
        assert!(near(arc.sweep, -PI, 1e-9), "{arc:?}");
    }
    let area = 60.0 * 30.0 - (4.0 - PI) * 25.0 - (20.0 * 8.0 + PI * 16.0);
    assert!(near(prism.volume(), area * 4.0, 1e-6), "{}", prism.volume());

    let regions = profile_regions(&prism);
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].loops.len(), 2);
    let hole = &regions[0].loops[1].segments;
    assert_eq!(hole.len(), 4);
    assert_eq!(hole[0].key.to_string(), "c9[c12,c10]");
    // Clockwise from its lowest corner (-10, -4): the left round up to
    // (-10, 4), given counter-clockwise from that end.
    let (start, end) = arc_ends(&hole[0].geometry);
    assert!(
        same(start, [-10.0, 4.0], 1e-9) && same(end, [-10.0, -4.0], 1e-9),
        "{start:?} {end:?}"
    );
}

/// The corners of a D: a half turn of radius `radius` about (0.5, 0) in 7
/// chords, closed by a straight edge at x -0.5; counter-clockwise.
fn d_shape(radius: f64) -> Vec<P2> {
    let mut points = arc_points([0.5, 0.0], radius, -FRAC_PI_2, FRAC_PI_2, 7);
    points.push([-0.5, radius]);
    points.push([-0.5, -radius]);
    points
}

/// An arc fitted to a hole may not reach across the wall next to it: the
/// D's chords stay 0.008 mm inside the square's wall, its arc reaches
/// 0.005 mm past it. A smaller D's arc stays inside.
#[test]
fn an_arc_cannot_reach_across_a_nearby_wall() {
    let outer = vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let inner = d_shape(0.505);
    let fitted = fit_loop(&inner, 0.05, 1e-6);
    assert_eq!(arcs(&fitted).len(), 1, "{fitted:?}");
    let error = certify_nesting(
        &[outer.clone(), inner],
        &[SectionLoop::Polygon(outer.clone()), fitted],
        1e-6,
    )
    .unwrap_err();
    assert!(error.contains("cross"), "{error}");

    let inner = d_shape(0.49);
    let fitted = fit_loop(&inner, 0.05, 1e-6);
    assert_eq!(arcs(&fitted).len(), 1, "{fitted:?}");
    certify_nesting(
        &[outer.clone(), inner],
        &[SectionLoop::Polygon(outer), fitted],
        1e-6,
    )
    .unwrap();

    // Two slots side by side stay apart; a round hole inside a rounded
    // outline stays inside it.
    let a = slot([0.0, 0.0], 10.0, 2.0, 12);
    let b = slot([0.0, 5.0], 10.0, 2.0, 12);
    let fitted = [fit_loop(&a, 0.05, 1e-6), fit_loop(&b, 0.05, 1e-6)];
    assert!(fitted.iter().all(|f| arcs(f).len() == 2), "{fitted:?}");
    certify_nesting(&[a, b], &fitted, 1e-6).unwrap();
    let rounded = rounded_rectangle([0.0, 0.0], 20.0, 20.0, 5.0, 6);
    let round = arc_points([4.0, 4.0], 4.5, 0.0, TAU, 24);
    let round = round[..24].to_vec();
    let fitted = [fit_loop(&rounded, 0.05, 1e-6), fit_loop(&round, 0.05, 1e-6)];
    assert!(
        matches!(fitted[1], SectionLoop::Circle { .. }),
        "{fitted:?}"
    );
    certify_nesting(&[rounded, round], &fitted, 1e-6).unwrap();
}

/// The feature on the mock kernel: the rounded rectangle's mesh body
/// rebuilt in place with one side face per edge of its section, 4 planes
/// and 4 cylinders, and its two caps.
#[test]
fn convert_mesh_makes_one_side_face_per_round() {
    let (mut doc, mesh) = block_and_mesh();
    let history = doc.body_shape(mesh).unwrap().history.clone();
    doc.kernel().shape_meshes.borrow_mut().insert(
        history,
        extruded(&rounded_rectangle([20.0, 10.0], 40.0, 20.0, 4.0, 6), 10.0),
    );
    // (The mock measures a box's volume, not a rounded section's.)
    doc.kernel().measures.set(false);
    let uid = doc
        .add_feature(
            &def(json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.05})),
            None,
        )
        .unwrap()
        .uid;
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    let names: Vec<String> = doc
        .body_shape(mesh)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(names.len(), 10, "{names:?}");
    for name in [
        "F4:side(c1[c8,c2])",
        "F4:side(c2[c1,c3])",
        "F4:side(c8[c7,c1])",
    ] {
        assert!(names.iter().any(|n| n == name), "{name} not in {names:?}");
    }
}
