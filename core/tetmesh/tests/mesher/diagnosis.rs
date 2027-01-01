// SPDX-License-Identifier: MIT
//! The mesher's diagnosis (mitcad#5585) on bodies whose surfaces the tests
//! build: a box's size field asks for nothing below the largest size and
//! its element count is the box's volume over regular tetrahedra of that
//! size; a stepped frame's and a thin plate's numbers are near their
//! counts; a tube's bore curvature is named as the source and face asking
//! for smaller elements; a meshing run says (mitcad#5558) where
//! the tetrahedralisation added points on the surface's edges, the worst
//! quality stage by stage and the worst elements with where they lie.

use crate::support;

use std::f64::consts::PI;

use mitcad_tetmesh::diagnosis::{
    MADE_PER_REGULAR, NAMED_FACES, PER_CUBE, PER_TRIANGLE, PER_WALL_TRIANGLE, REGULAR_PER_SQUARE,
    SOURCE_EXACT, WORST_ELEMENTS, elements_of_size, run_report, size_report,
};
use mitcad_tetmesh::{MeshControl, MeshSizes, mesh_body};
use support::{box_surface, quarter_tube, stepped_frame};

fn sizes(max: f64) -> MeshSizes {
    MeshSizes {
        max_size: Some(max),
        ..MeshSizes::default()
    }
}

#[test]
fn a_box_asks_for_nothing_below_the_largest_size() {
    let report = size_report(&box_surface([10.0, 10.0, 10.0]), &sizes(2.0)).expect("a report");
    assert_eq!(report.largest, 2.0);
    assert!((report.volume - 1000.0).abs() < 1e-9, "{}", report.volume);
    let expected = 1000.0 * PER_CUBE / 8.0;
    assert!(
        (report.uniform.elements - expected).abs() < 1e-6 * expected,
        "{:?}",
        report.uniform
    );
    assert!(!report.uniform.capped);
    assert!(
        (report.field.elements - expected).abs() < 1e-6 * expected,
        "{:?}",
        report.field
    );
    assert!(
        report.sources.iter().all(|s| s.samples == 0),
        "{:?}",
        report.sources
    );
    assert_eq!(report.smallest, None);
    assert!(report.driving.is_empty(), "{:?}", report.driving);
    assert!(report.constrained_tets > 0);
    // Five elements thick: no wall's count over the volume's (mitcad#7092),
    // only the triangles its 600 mm² have over the regular ones of 2 mm
    // (mitcad#7760).
    let over = report.triangles as f64 - REGULAR_PER_SQUARE * 600.0 / 4.0;
    assert!(over > 0.0, "{} triangles", report.triangles);
    let counted = MADE_PER_REGULAR * report.field.elements + PER_TRIANGLE * over;
    assert!(
        (report.expected.elements - counted).abs() < 0.01 * counted,
        "{:?}",
        report.expected
    );
}

/// A frame with walls about half as thick as its elements and a ledge half as
/// wide as the walls on either side (mitcad#7232): along the ledges the
/// mesher makes elements of about twice their width, which no size asks for.
/// Counted by its walls alone the frame got half of its elements.
#[test]
fn a_stepped_frames_elements_are_near_its_estimate() {
    let frame = stepped_frame(40.0, 30.0);
    assert_eq!(frame.surfaces.len(), 20);
    let volume = frame.volume.expect("a volume");
    assert!((volume - 5360.0).abs() < 1e-9, "{volume}");
    let report = size_report(&frame, &sizes(3.9)).expect("a report");
    // No size below the largest is asked for.
    assert!(
        report.sources.iter().all(|s| s.samples == 0),
        "{:?}",
        report.sources
    );
    // The ledges, 1 mm wide, make some of about twice that.
    let smallest = report.smallest.expect("the ledges' size");
    assert!((1.9..2.5).contains(&smallest), "{smallest}");
    let expected = report.expected.elements;
    let by_walls = PER_WALL_TRIANGLE * report.triangles as f64;
    assert!(expected > 1.2 * by_walls, "{expected} {by_walls}");
    let body = mesh_body(&frame, &sizes(3.9), &MeshControl::new()).expect("meshes");
    let made = body.info.elements as f64;
    assert!(
        (expected / made - 1.0).abs() < 0.25,
        "{expected} elements estimated, {made} made, {} triangles",
        report.triangles
    );
}

/// The number known at once from a body's volume and area (mitcad#7099): a
/// thick body's is its volume's, a thin plate's follows its area and is near
/// what its sized surface is counted to have.
#[test]
fn a_thin_plates_first_number_is_near_its_count() {
    let block = box_surface([10.0, 10.0, 10.0]);
    let by_volume = MADE_PER_REGULAR * PER_CUBE * 1000.0 / 8.0;
    let first = elements_of_size(&block, 2.0);
    assert!((first - by_volume).abs() < 1e-6 * by_volume, "{first}");

    let plate = box_surface([120.0, 80.0, 2.0]);
    assert!((plate.triangulation.area() - 20_000.0).abs() < 1e-6);
    let first = elements_of_size(&plate, 5.0);
    let by_volume = MADE_PER_REGULAR * PER_CUBE * 19_200.0 / 125.0;
    assert!(first > 2.0 * by_volume, "{first} {by_volume}");
    let counted = size_report(&plate, &sizes(5.0)).expect("a report").expected;
    assert!(
        (first / counted.elements - 1.0).abs() < 0.25,
        "{first} at first, {counted:?}"
    );
}

#[test]
fn a_tubes_bore_is_refined_by_its_curvature() {
    let report =
        size_report(&quarter_tube(10.0, 20.0, 5.0, [2, 6, 1]), &sizes(4.5)).expect("a report");
    let exact = report
        .sources
        .iter()
        .find(|s| s.name == SOURCE_EXACT)
        .expect("the exact surfaces' source");
    assert!(exact.samples > 0, "{exact:?}");
    // An element spans 22.5° of the bore's 10 mm radius.
    let arc = PI / 8.0 * 10.0;
    let smallest = exact.smallest.expect("a smallest size");
    assert!((smallest - arc).abs() < 1e-9, "{smallest}");
    assert!(report.smallest.is_some_and(|size| size <= smallest));
    let bore = report
        .driving
        .iter()
        .find(|f| f.face == 0)
        .expect("the bore among the faces asking for smaller elements");
    assert_eq!(bore.kind, "cylinder");
    assert_eq!(bore.radius, Some(10.0));
    assert_eq!(bore.source, SOURCE_EXACT);
    assert!((bore.smallest - arc).abs() < 1e-9);
    // The outside's 20 mm radius asks for more than the largest size.
    assert!(
        report.driving.iter().all(|f| f.face != 1),
        "{:?}",
        report.driving
    );
}

/// mitcad#5558: a run says where the tetrahedralisation added points on
/// the surface's edges (each counted once, inside a face or between two),
/// the worst quality stage by stage and the worst elements of the mesh
/// with where they lie.
#[test]
fn a_meshing_run_names_its_steiner_points_quality_stages_and_worst_elements() {
    let surface = quarter_tube(10.0, 20.0, 5.0, [2, 6, 1]);
    let report = run_report(&surface, &sizes(4.5), Some(600.0));
    assert!(report.meshed, "{}", report.outcome);
    let faces = surface.surfaces.len();

    let steiner = report.steiner.as_ref().expect("the Steiner points");
    assert_eq!(
        steiner.inside + steiner.between,
        steiner.total,
        "{steiner:?}"
    );
    assert!(steiner.faces.len() <= NAMED_FACES, "{steiner:?}");
    for pair in steiner.faces.windows(2) {
        assert!(pair[0].inside + pair[0].border >= pair[1].inside + pair[1].border);
    }
    for f in &steiner.faces {
        assert!((f.face as usize) < faces, "{f:?}");
        assert!(f.inside + f.border > 0, "{f:?}");
        assert!(
            f.inside <= steiner.inside && f.border <= steiner.between,
            "{f:?}"
        );
    }

    let counts = report.counts.as_ref().expect("the mesh's counts");
    let quality = report.quality.as_ref().expect("the quality by stage");
    assert!(quality.constrained.is_finite(), "{quality:?}");
    assert_eq!(quality.improvement.len(), counts.improvement_passes);
    let meshed = quality.meshed.expect("the mesh's worst quality");
    assert!(meshed > 0.0 && meshed <= 1.0, "{quality:?}");
    let ratio = quality
        .meshed_radius_ratio
        .expect("the mesh's worst radius ratio");

    assert_eq!(counts.worst.len(), WORST_ELEMENTS.min(counts.elements));
    let first = counts.worst.first().expect("a worst element");
    assert!(
        (first.radius_ratio - ratio).abs() < 1e-12,
        "{first:?} {ratio}"
    );
    for pair in counts.worst.windows(2) {
        assert!(
            pair[0].radius_ratio <= pair[1].radius_ratio,
            "{:?}",
            counts.worst
        );
    }
    for w in &counts.worst {
        assert!(w.quality >= meshed - 1e-12, "{w:?}");
        assert!(w.min_dihedral <= w.max_dihedral, "{w:?}");
        assert!(w.edge_ratio > 0.0 && w.edge_ratio <= 1.0, "{w:?}");
        assert!(w.size_ratio.is_some_and(|r| r > 0.0), "{w:?}");
        assert!(w.boundary_faces <= 4 && w.boundary_corners <= 4, "{w:?}");
        assert!(w.boundary_faces == 0 || w.boundary_corners >= 3, "{w:?}");
        assert!(w.faces.iter().all(|(f, _)| (*f as usize) < faces), "{w:?}");
        assert!(
            w.faces
                .iter()
                .all(|(_, kind)| *kind == "cylinder" || *kind == "plane"),
            "{w:?}"
        );
    }
}
