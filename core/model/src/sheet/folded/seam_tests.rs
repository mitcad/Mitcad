// SPDX-License-Identifier: MIT
//! The corner of a Corner Seam and what each wall keeps to for every seam
//! type, the Extend Corner sweep and the rip's slot (mitcad#3123). The
//! trims, the bodies and the Flat Patterns are covered by the CLI fixtures
//! `sheet_corner_seam` and `sheet_rip`.

use super::*;

const T: f64 = 1.0;

/// The walls of a right-angled box corner, as two Flanges at the edge
/// (t = 1, r = 1) leave them on the edges y = 0 and x = 0 of a base in
/// z in [0, 1]: wall A in y in [-2, -1] along x, wall B in x in [-2, -1]
/// along y, both rising from z = 2. A's front is its inside surface
/// (y = -1), B's its outside one (x = -2), so both parities are tried.
fn walls() -> (Wall, Wall) {
    let a = Wall {
        frame: SketchFrame {
            origin: [0.0, -1.0, 2.0],
            x_axis: [1.0, 0.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        },
        // x × y = (0, -1, 0): the back at y = -2.
        material: [0.0, -1.0, 0.0],
        thickness: T,
        centre: [50.0, -1.5, 17.0],
    };
    let b = Wall {
        frame: SketchFrame {
            origin: [-2.0, 0.0, 2.0],
            x_axis: [0.0, 1.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        },
        // x × y = (1, 0, 0): the back at x = -1.
        material: [1.0, 0.0, 0.0],
        thickness: T,
        centre: [-1.5, 40.0, 17.0],
    };
    (a, b)
}

fn close(a: V3, b: V3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-12)
}

/// The x (wall A) or y (wall B) at which a wall's chart is cut, both
/// surfaces kept on the half's side.
fn cut_at(wall: &Wall, half: &Half) -> f64 {
    let parity = if dot(wall.material, wall.frame.normal()) > 0.0 {
        MaterialParity::Positive
    } else {
        MaterialParity::Negative
    };
    let cut = cut_of(wall, parity, half).expect("the wall crosses the plane");
    // The line is across the wall: normal along the chart's x.
    assert!(cut.normal[1].abs() < 1e-12, "{cut:?}");
    assert!((cut.normal[0] - 1.0).abs() < 1e-12, "{cut:?}");
    cut.offset + dot(wall.frame.origin, wall.frame.x_axis)
}

#[test]
fn the_corner_line_is_where_the_outside_surfaces_meet() {
    let (a, b) = walls();
    let c = corner([&a, &b]).unwrap();
    assert!(
        (c.point[0] + 2.0).abs() < 1e-12 && (c.point[1] + 2.0).abs() < 1e-12,
        "{c:?}"
    );
    assert!(
        close(c.along, [0.0, 0.0, 1.0]) || close(c.along, [0.0, 0.0, -1.0]),
        "{c:?}"
    );
    assert!(close(c.inward[0], [1.0, 0.0, 0.0]), "{c:?}");
    assert!(close(c.inward[1], [0.0, 1.0, 0.0]), "{c:?}");
    // Outside to inside: A from y = -2 to -1, B from x = -2 to -1.
    assert!(close(c.toward[0], [0.0, 1.0, 0.0]), "{c:?}");
    assert!(close(c.toward[1], [1.0, 0.0, 0.0]), "{c:?}");
    assert!((c.outer[0][1] + 2.0).abs() < 1e-12 && (c.inner[0][1] + 1.0).abs() < 1e-12);
    assert!((c.outer[1][0] + 2.0).abs() < 1e-12 && (c.inner[1][0] + 1.0).abs() < 1e-12);
}

#[test]
fn every_seam_type_ends_the_walls_where_it_says() {
    let (a, b) = walls();
    let c = corner([&a, &b]).unwrap();
    let g = 1.0;
    let ends = |seam| {
        let h = halves(&c, seam, g).unwrap();
        (cut_at(&a, &h[0]), cut_at(&b, &h[1]))
    };
    // Symmetric: each wall the gap short of the other's inside surface
    // (x = -1, y = -1).
    let (x, y) = ends(SheetSeamType::Symmetric);
    assert!(
        (x - 0.0).abs() < 1e-12 && (y - 0.0).abs() < 1e-12,
        "{x} {y}"
    );
    // Overlap: A runs to B's outside surface x = -2; B ends the gap short
    // of A's inside surface y = -1.
    let (x, y) = ends(SheetSeamType::Overlap);
    assert!(
        (x + 2.0).abs() < 1e-12 && (y - 0.0).abs() < 1e-12,
        "{x} {y}"
    );
    let (x, y) = ends(SheetSeamType::ReverseOverlap);
    assert!(
        (x - 0.0).abs() < 1e-12 && (y + 2.0).abs() < 1e-12,
        "{x} {y}"
    );
    // Miter: the bisecting plane x = y, half the gap off it; the inside
    // surface reaches further, so each wall ends at -1 + g / sqrt 2 and
    // the walls' nearest corners are the gap apart.
    let (x, y) = ends(SheetSeamType::Miter);
    let expected = -1.0 + g / 2.0_f64.sqrt();
    assert!(
        (x - expected).abs() < 1e-12 && (y - expected).abs() < 1e-12,
        "{x} {y}"
    );
    let nearest = ((x + 1.0).powi(2) + (y + 1.0).powi(2)).sqrt();
    assert!((nearest - g).abs() < 1e-12, "{nearest}");
}

#[test]
fn walls_that_cannot_make_a_seam_are_refused() {
    let (a, b) = walls();
    let c = corner([&a, &b]).unwrap();
    for seam in [SheetSeamType::Overlap, SheetSeamType::ReverseOverlap] {
        let said = halves(&c, seam, 0.0).unwrap_err();
        assert!(said.contains("gap above 0"), "{said}");
    }
    // A gap of 0 leaves symmetric and mitred walls meeting along a line.
    assert!(halves(&c, SheetSeamType::Symmetric, 0.0).is_ok());
    assert!(halves(&c, SheetSeamType::Miter, 0.0).is_ok());
    let mut parallel = b;
    parallel.frame = a.frame;
    parallel.material = a.material;
    parallel.centre = [50.0, -1.5, 60.0];
    let said = corner([&a, &parallel]).unwrap_err();
    assert!(said.contains("parallel"), "{said}");
}

#[test]
fn extend_corner_sweeps_the_end_towards_the_corner() {
    // A's end at x = 5 (chart x), from its root z = 2 (chart y 0) up 30.
    let quad = swept([5.0, 30.0], [5.0, 0.0], [-1.0, 0.0], 12.0);
    let area: f64 = (0..4)
        .map(|i| {
            let (p, q) = (quad[i], quad[(i + 1) % 4]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum::<f64>()
        / 2.0;
    assert!((area - 360.0).abs() < 1e-9, "{quad:?}");
    assert!(quad.iter().any(|p| (p[0] + 7.0).abs() < 1e-12), "{quad:?}");
}

#[test]
fn faces_between_the_same_two_surfaces_are_ripped_together() {
    // Two lids in z in [11, 12], one with its front on top and its back
    // below, the other the other way round.
    let top = SketchFrame {
        origin: [0.0, 0.0, 12.0],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 1.0, 0.0],
    };
    let bottom = SketchFrame {
        origin: [0.0, 10.0, 11.0],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, -1.0, 0.0],
    };
    // top's normal is +z, its back below: Negative; bottom's is -z, its
    // back above: Negative too.
    assert!(same_slab(
        (&top, MaterialParity::Negative),
        (&bottom, MaterialParity::Negative),
        T
    ));
    // A panel a thickness higher is not.
    let higher = SketchFrame {
        origin: [0.0, 0.0, 13.0],
        ..top
    };
    assert!(!same_slab(
        (&top, MaterialParity::Negative),
        (&higher, MaterialParity::Negative),
        T
    ));
    // Nor is a wall standing on it.
    let wall = SketchFrame {
        origin: [0.0, 0.0, 12.0],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 0.0, 1.0],
    };
    assert!(!same_slab(
        (&top, MaterialParity::Negative),
        (&wall, MaterialParity::Positive),
        T
    ));
}

#[test]
fn a_rip_slot_and_what_runs_into_it() {
    let s = slot([0.0, 5.0], [100.0, 5.0], 1.0).unwrap();
    assert_eq!(s[0], [0.0, 4.5]);
    assert_eq!(s[2], [100.0, 5.5]);
    assert!(slot([1.0, 1.0], [1.0, 1.0], 1.0).is_none());
    // A seam across the slot runs into it; one along its side, or beyond
    // its ends, does not.
    assert!(crosses(
        [0.0, 5.0],
        [100.0, 5.0],
        0.5,
        [50.0, 0.0],
        [50.0, 10.0]
    ));
    assert!(!crosses(
        [0.0, 5.0],
        [100.0, 5.0],
        0.5,
        [0.0, 5.5],
        [100.0, 5.5]
    ));
    assert!(!crosses(
        [0.0, 5.0],
        [100.0, 5.0],
        0.5,
        [0.0, 0.0],
        [100.0, 0.0]
    ));
    assert!(!crosses(
        [0.0, 5.0],
        [100.0, 5.0],
        0.5,
        [120.0, 0.0],
        [120.0, 10.0]
    ));
    // Along the slot's middle.
    assert!(crosses(
        [0.0, 5.0],
        [100.0, 5.0],
        0.5,
        [-10.0, 5.0],
        [10.0, 5.0]
    ));
}

/// Twice the signed area of a polygon (positive: counter-clockwise).
fn twice_area(points: &[[f64; 2]]) -> f64 {
    (0..points.len())
        .map(|i| {
            let (p, q) = (points[i], points[(i + 1) % points.len()]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum()
}

#[test]
fn a_convex_polygon_is_clipped_to_a_half_plane() {
    let square = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]];
    // Keep x <= 1: a 1 x 4 strip, still counter-clockwise.
    let strip = clipped(&square, [1.0, 0.0], 1.0);
    assert_eq!(strip.len(), 4, "{strip:?}");
    assert!((twice_area(&strip) - 8.0).abs() < 1e-12, "{strip:?}");
    assert!(strip.iter().all(|p| p[0] <= 1.0 + 1e-12), "{strip:?}");
    // A line through a corner keeps the triangle, with no point twice.
    let triangle = clipped(&square, [1.0, 1.0], 4.0);
    assert_eq!(triangle.len(), 3, "{triangle:?}");
    assert!((twice_area(&triangle) - 16.0).abs() < 1e-12, "{triangle:?}");
    // Nothing past the polygon is cut; all of it past the line goes.
    assert_eq!(clipped(&square, [1.0, 0.0], 10.0).len(), 4);
    assert!(clipped(&square, [1.0, 0.0], -1.0).is_empty());
}

/// A wall's seam cut that reaches its bend (mitcad#3378): wall B's chart
/// with y along its edge (0 to 80) and z up (2 to 32), its seam to the
/// bend along z = 2. The cut takes away y < 0.5 on the wall and across the
/// developed bend, as far as its far tangent line z = 2 - BA.
#[test]
fn a_seam_cut_runs_across_a_bend_to_its_far_tangent_line() {
    let feature: crate::ids::FeatureUid = "F7".parse().unwrap();
    let wall = polygon(
        feature,
        0,
        &[[0.0, 2.0], [80.0, 2.0], [80.0, 32.0], [0.0, 32.0]],
    )
    .unwrap();
    let cut = ChartCut {
        normal: [1.0, 0.0],
        offset: 0.5,
    };
    let bounds = ([0.0, 2.0], [80.0, 32.0]);
    let width = 0.72 * std::f64::consts::PI;
    let far = 2.0 - width;
    for seam in [
        ([0.0, 2.0], [80.0, 2.0], width),
        ([80.0, 2.0], [0.0, 2.0], width),
    ] {
        let tool = across_bends(
            cut_corners(cut, bounds),
            std::slice::from_ref(&wall),
            &[seam],
        )
        .unwrap();
        assert_eq!(tool.len(), 4, "{tool:?}");
        assert!(twice_area(&tool) > 0.0, "{tool:?}");
        assert!(
            tool.iter()
                .all(|p| p[0] <= 0.5 + 1e-9 && p[1] >= far - 1e-9),
            "{tool:?}"
        );
        assert_eq!(
            tool.iter().filter(|p| (p[0] - 0.5).abs() < 1e-9).count(),
            2,
            "{tool:?}"
        );
        assert_eq!(
            tool.iter().filter(|p| (p[1] - far).abs() < 1e-9).count(),
            2,
            "{tool:?}"
        );
    }
    // The corners are those of the cut's own region.
    let corners = cut_corners(cut, bounds);
    assert!(twice_area(&corners) > 0.0, "{corners:?}");
    assert!(corners.iter().all(|p| p[0] <= 0.5 + 1e-9), "{corners:?}");
    // A seam with no wall beside it is refused.
    assert!(
        across_bends(
            cut_corners(cut, bounds),
            std::slice::from_ref(&wall),
            &[([0.0, 50.0], [80.0, 50.0], width)],
        )
        .is_err()
    );
}
