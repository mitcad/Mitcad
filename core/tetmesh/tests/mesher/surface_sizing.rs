// SPDX-License-Identifier: MIT
//! The surface sized to the field before the volume (mitcad#5585): a long
//! bar's few long triangles become triangles of the field's size on the
//! same faces with the same volume, and a thin cylinder's needles are
//! remeshed away on its exact surface (mitcad#5558); its constrained
//! Delaunay tetrahedralisation then needs few points beyond the surface's.

use crate::support;

use fieldcraft_mesh::surface::{BoundarySurface, SurfaceOptions};
use mitcad_tetmesh::diagnosis::size_report;
use mitcad_tetmesh::surface::SurfaceMesh;
use mitcad_tetmesh::surface_sizing::{SPLIT, SizedSurface, size_surface};
use mitcad_tetmesh::{MeshSizes, SurfaceTolerance};
use mitcad_vec3::{self as v3, Vec3};
use support::{box_surface, rounded_tube, solid_cylinder};

fn boundary(surface: &SurfaceMesh) -> BoundarySurface {
    let t = &surface.triangulation;
    BoundarySurface::new(
        &t.points,
        &t.triangles,
        &t.faces,
        &SurfaceOptions::default(),
    )
    .expect("a valid surface")
}

fn corners(points: &[Vec3], t: [u32; 3]) -> [Vec3; 3] {
    t.map(|v| points[v as usize])
}

/// The volume a closed, outward triangulation encloses.
fn volume(points: &[Vec3], triangles: &[[u32; 3]]) -> f64 {
    triangles
        .iter()
        .map(|&t| {
            let [a, b, c] = corners(points, t);
            v3::dot(a, v3::cross(b, c)) / 6.0
        })
        .sum()
}

/// Each face's area.
fn areas(points: &[Vec3], triangles: &[[u32; 3]], faces: &[u32]) -> Vec<f64> {
    let n = faces.iter().max().map_or(0, |&f| f as usize + 1);
    let mut out = vec![0.0; n];
    for (&t, &f) in triangles.iter().zip(faces) {
        let [a, b, c] = corners(points, t);
        out[f as usize] += v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a))) / 2.0;
    }
    out
}

fn longest_edge(sized: &SizedSurface) -> f64 {
    sized
        .triangles
        .iter()
        .flat_map(|&t| {
            let x = corners(&sized.points, t);
            (0..3).map(move |k| v3::distance(x[k], x[(k + 1) % 3]))
        })
        .fold(0.0, f64::max)
}

/// The triangulation's tolerance at a largest size `h` (sizes.rs:
/// a hundredth of it, 22.5°).
fn tolerance(h: f64) -> SurfaceTolerance {
    SurfaceTolerance {
        deviation: h / 100.0,
        angle: std::f64::consts::PI / 8.0,
    }
}

#[test]
fn a_long_bars_faces_are_split_to_the_size_and_keep_their_shape() {
    let given = boundary(&box_surface([60.0, 6.0, 6.0]));
    let size = |_: [f64; 3]| 2.0;
    let sized = size_surface(&given, &size, &tolerance(2.0)).expect("a sized surface");
    assert_eq!(sized.report.stopped, None);
    assert_eq!(sized.report.given_points, 8);
    assert!(sized.report.splits > 0 && sized.report.points > 8);
    assert_eq!(sized.points.len(), sized.report.points);
    assert_eq!(sized.triangles.len(), sized.report.triangles);
    let longest = longest_edge(&sized);
    assert!(longest <= SPLIT * 2.0 + 1e-9, "{longest}");
    // The same volume and the same faces.
    let v = volume(&sized.points, &sized.triangles);
    assert!((v - 60.0 * 6.0 * 6.0).abs() < 1e-9 * v, "{v}");
    let before = areas(given.points(), given.triangles(), given.tri_face());
    let after = areas(&sized.points, &sized.triangles, &sized.tri_face);
    assert_eq!(before.len(), after.len());
    for (a, b) in before.iter().zip(&after) {
        assert!((a - b).abs() < 1e-9 * a, "{before:?} {after:?}");
    }
    // Still a closed surface the volume mesher takes.
    BoundarySurface::new(
        &sized.points,
        &sized.triangles,
        &sized.tri_face,
        &SurfaceOptions::default(),
    )
    .expect("the sized surface is valid");
}

/// Halving the long needles of a rounding makes about two of each, not three
/// (mitcad#7364). A round bar of 4.5 mm radius and 440 mm has 20 strips along
/// it; at 10 mm their length is halved six times, which asks for 64 pairs of
/// triangles on each, 2 560 in all. By a model of the splits and flips they
/// were 29 160, and are 3 840 now.
#[test]
fn a_roundings_needles_do_not_multiply_as_they_are_split() {
    let given = boundary(&solid_cylinder(4.5, 440.0, 20, 1));
    let tolerance = SurfaceTolerance {
        deviation: 5.0,
        angle: std::f64::consts::PI / 10.0,
    };
    let sized = size_surface(&given, &|_: [f64; 3]| 10.0, &tolerance).expect("a sized surface");
    assert_eq!(sized.report.stopped, None);
    let longest = longest_edge(&sized);
    assert!(longest <= SPLIT * 10.0 + 1e-9, "{longest}");
    assert!(sized.triangles.len() < 2 * 2_560, "{:?}", sized.report);
    BoundarySurface::new(
        &sized.points,
        &sized.triangles,
        &sized.tri_face,
        &SurfaceOptions::default(),
    )
    .expect("the sized surface is valid");
}

/// The two sides of a thin tube's roundings keep apart when its elements are
/// larger than the roundings (mitcad#7364). Flips and collapses each small
/// against the last facets made one facet of a whole rounding, 4.5 mm outside
/// and 1.5 mm inside the wall of 1.5 mm; those two lie in one plane, the
/// remeshed surface crossed itself, and the surface sized by splits and flips
/// alone did too. The slanted end makes the strips along the tube of different
/// lengths, as a joint does.
#[test]
fn a_thin_tubes_roundings_keep_their_wall() {
    let sizes = MeshSizes {
        max_size: Some(500.0),
        curvature: 5.0,
        growth: 2.0,
        ..MeshSizes::default()
    };
    for slope in [0.33, 0.0] {
        let tube = rounded_tube(440.0, slope, 5);
        tube.check().expect("a closed tube");
        let report = size_report(&tube, &sizes).expect("a report");
        let sizing = &report.sizing;
        assert!(!sizing.unrelaxed, "{slope}: {sizing:?}");
        assert_eq!(sizing.stopped, None, "{slope}");
        assert_eq!(report.refused, None, "{slope}: {sizing:?}");
        assert!(
            20 * sizing.needles < sizing.triangles,
            "{slope}: {sizing:?}"
        );
    }
}

#[test]
fn a_thin_cylinders_needles_are_remeshed_on_its_exact_surface() {
    // The kernel's long strips along the side of a 2.5 mm cylinder: needles
    // that splits and flips alone only multiplied (mitcad#5558).
    let sizes = MeshSizes {
        max_size: Some(1.5),
        ..MeshSizes::default()
    };
    let report = size_report(&solid_cylinder(2.5, 40.0, 24, 1), &sizes).expect("a report");
    let sizing = &report.sizing;
    assert!(sizing.given_needles > 0, "{sizing:?}");
    assert!(!sizing.unrelaxed, "{sizing:?}");
    assert!(sizing.collapses > 0 && sizing.moves > 0, "{sizing:?}");
    assert_eq!(sizing.needles, 0, "{sizing:?}");
    assert!(
        report.constrained_points <= report.points + report.points / 10,
        "{} points tetrahedralised from {} on the surface",
        report.constrained_points,
        report.points
    );
}
