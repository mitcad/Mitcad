// SPDX-License-Identifier: MIT
//! The mesher's diagnosis (mitcad#5585) on bodies whose surfaces the tests
//! build: a box's size field asks for nothing below the largest size and
//! its element count is the box's volume over regular tetrahedra of that
//! size; a thin plate asks for nothing smaller across its faces (no
//! thin-wall sizing), only round its short edges (mitcad#5948);
//! a tube's bore curvature is named as the source and face asking for
//! smaller elements; a meshing run says
//! its stages, counts and sizes against the field, and (mitcad#5558) where
//! the tetrahedralisation added points on the surface's edges, the worst
//! quality stage by stage and the worst elements with where they lie.

use crate::support;

use std::f64::consts::PI;

use mitcad_tetmesh::MeshSizes;
use mitcad_tetmesh::diagnosis::{
    NAMED_FACES, PER_CUBE, SOURCE_EDGES, SOURCE_EXACT, SOURCE_WALLS, WORST_ELEMENTS, run_report,
    size_report,
};
use support::{box_surface, quarter_tube};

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
    assert!(report.driving.is_empty(), "{:?}", report.driving);
    assert!(report.constrained_tets > 0);
}

/// No thin-wall sizing (mitcad#5585): a plate four times thinner than the
/// largest size asks for nothing smaller across its faces, and its surface
/// is not sized to the thickness. A diagnosis run of the reference bodies
/// showed thin-wall sizing (at three times a wall's thickness) asking five
/// to seven times the elements of thin plates without meshing any body
/// that did not mesh without it. Its four edges across the thickness,
/// shorter than the size, ask for their own length round them, as the
/// reference mesher sizes along every edge (mitcad#5948).
#[test]
fn a_thin_plate_is_refined_round_its_short_edges_only() {
    let report = size_report(&box_surface([20.0, 20.0, 1.0]), &sizes(4.0)).expect("a report");
    assert_eq!(report.walls, 0.0);
    let walls = report
        .sources
        .iter()
        .find(|s| s.name == SOURCE_WALLS)
        .expect("the thin walls' source");
    assert_eq!(walls.samples, 0, "{walls:?}");
    let edges = report
        .sources
        .iter()
        .find(|s| s.name == SOURCE_EDGES)
        .expect("the short edges' source");
    assert_eq!(edges.samples, 4, "{edges:?}");
    let smallest = edges.smallest.expect("a size");
    assert!((smallest - 1.0).abs() < 1e-9, "{edges:?}");
    assert!(
        report
            .sources
            .iter()
            .all(|s| s.name == SOURCE_EDGES || s.samples == 0),
        "{:?}",
        report.sources
    );
    assert!(report.driving.is_empty(), "{:?}", report.driving);
    let (field, uniform) = (report.field.elements, report.uniform.elements);
    assert!(field > uniform, "{field} {uniform}");
    // 20 mm sides at 4 mm (edges up to 4/3 of it): a few dozen points a
    // face, not one per millimetre of thickness.
    assert!(report.points < 500, "{:?}", report.sizing);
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

#[test]
fn a_meshing_run_says_its_stages_counts_and_sizes() {
    let report = run_report(&box_surface([20.0, 10.0, 5.0]), &sizes(2.5), Some(600.0));
    assert!(report.meshed, "{}", report.outcome);
    assert_eq!(report.outcome, "meshed");
    assert!(report.constrained_tets.is_some_and(|t| t > 0));
    let counts = report.counts.as_ref().expect("the mesh's counts");
    assert!(counts.elements > 0);
    assert_eq!(counts.ratios.all.iter().sum::<usize>(), counts.elements);
    assert!(!counts.rounds.is_empty());
    let total: f64 = report.phases.iter().map(|p| p.seconds).sum();
    assert!(total <= report.seconds + 1e-6, "{:?}", report.phases);
    assert!(report.seconds > 0.0);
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
