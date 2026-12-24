// SPDX-License-Identifier: MIT
//! The surface sized to the field before the volume (mitcad#5585): a long
//! bar's few long triangles become triangles of the field's size on the
//! same faces with the same volume; on a coarse cylinder, flips change only
//! the plane ends and the planar strips, so the faceted side and the volume
//! stay as they were, and on a fine one the side stays within the
//! triangulation's tolerance; a thin
//! plate's constrained Delaunay tetrahedralisation then needs few points
//! beyond the surface's, where the kernel's two triangles a side needed
//! points at the plate's thickness along their diagonals. A thin cylinder's
//! needles are remeshed away on its exact surface (mitcad#5558).

use crate::support;

use fieldcraft_mesh::surface::{BoundarySurface, SurfaceOptions};
use mitcad_tetmesh::diagnosis::size_report;
use mitcad_tetmesh::surface::SurfaceMesh;
use mitcad_tetmesh::surface_sizing::{SPLIT, SizedSurface, size_surface};
use mitcad_tetmesh::{MeshSizes, SurfaceTolerance};
use mitcad_vec3::{self as v3, Vec3};
use support::{box_surface, solid_cylinder};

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

/// Facets of a coarse cylinder turn by 22.5°: a flip across them would
/// move the side by far more than the tolerance allows, so only the plane
/// ends and the planar strips are flipped and the volume stays.
#[test]
fn a_coarse_cylinders_side_keeps_its_facets() {
    let given = boundary(&solid_cylinder(10.0, 30.0, 16, 1));
    let size = |_: [f64; 3]| 3.0;
    let sized = size_surface(&given, &size, &tolerance(3.0)).expect("a sized surface");
    assert_eq!(sized.report.stopped, None);
    assert!(sized.report.flips > 0, "{:?}", sized.report);
    let longest = longest_edge(&sized);
    assert!(longest <= SPLIT * 3.0 + 1e-9, "{longest}");
    let before = volume(given.points(), given.triangles());
    let after = volume(&sized.points, &sized.triangles);
    assert!((after - before).abs() < 1e-9 * before, "{before} {after}");
    let before = areas(given.points(), given.triangles(), given.tri_face());
    let after = areas(&sized.points, &sized.triangles, &sized.tri_face);
    for (a, b) in before.iter().zip(&after) {
        assert!((a - b).abs() < 1e-9 * a, "{before:?} {after:?}");
    }
}

/// A fine cylinder's side is a strip of needles 30 mm long and 1 mm wide.
/// Split to 3 mm, the strips' points lie on the facet lines, and that
/// triangulation is already Delaunay across them: a check of this case
/// counted no flips with the tolerance or without it, and the needles
/// stay. Splits and flips alone do not take them away; the remeshing on
/// the exact surface does
/// (`a_thin_cylinders_needles_are_remeshed_on_its_exact_surface`), and a
/// flip across a facet within the tolerance is tested in the module
/// itself. Here the tolerance (half of 0.2 mm) flips no less and leaves no
/// more needles than none, the side moves by at most that, and the surface
/// stays valid.
#[test]
fn a_fine_cylinders_side_stays_within_the_tolerance() {
    let given = boundary(&solid_cylinder(10.0, 30.0, 64, 1));
    let size = |_: [f64; 3]| 3.0;
    let loose = SurfaceTolerance {
        deviation: 0.2,
        angle: std::f64::consts::PI / 8.0,
    };
    let exact = SurfaceTolerance {
        deviation: 0.0,
        ..loose
    };
    let flipped = size_surface(&given, &size, &loose).expect("a sized surface");
    let planar = size_surface(&given, &size, &exact).expect("a sized surface");
    assert!(flipped.report.given_needles > 0, "{:?}", flipped.report);
    assert!(
        flipped.report.flips >= planar.report.flips,
        "{:?} {:?}",
        flipped.report,
        planar.report
    );
    assert!(flipped.report.needles <= planar.report.needles);
    let area: f64 = areas(given.points(), given.triangles(), given.tri_face())
        .iter()
        .sum();
    let before = volume(given.points(), given.triangles());
    let after = volume(&flipped.points, &flipped.triangles);
    assert!(
        (after - before).abs() <= loose.deviation / 2.0 * area,
        "{before} {after}"
    );
    BoundarySurface::new(
        &flipped.points,
        &flipped.triangles,
        &flipped.tri_face,
        &SurfaceOptions::default(),
    )
    .expect("the flipped surface is valid");
}

#[test]
fn a_thin_plates_tetrahedralisation_needs_few_points_beyond_its_surface() {
    let sizes = MeshSizes {
        max_size: Some(4.0),
        ..MeshSizes::default()
    };
    let report = size_report(&box_surface([40.0, 40.0, 2.0]), &sizes).expect("a report");
    assert_eq!(report.sizing.given_points, 8);
    assert_eq!(report.points, report.sizing.points);
    assert!(report.points > 8, "{:?}", report.sizing);
    assert!(
        report.constrained_points <= 2 * report.points,
        "{} points tetrahedralised from {} on the surface",
        report.constrained_points,
        report.points
    );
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
