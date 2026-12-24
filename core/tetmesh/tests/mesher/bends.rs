// SPDX-License-Identifier: MIT
//! A thin wall bent round a small radius (mitcad#5951): the sheet metal
//! body of the mesher's comparison whose mesh held 0.37 % more than the
//! body, by one of its bends.

use crate::support;

use mitcad_tetmesh::{MeshControl, MeshSizes, mesh_body};
use support::bent_sheet;

#[test]
fn a_thin_sheets_bend_keeps_its_shape_at_a_large_element_size() {
    // The comparison's wall, bend and element size, short flanges.
    let surface = bent_sheet(1.905, 6.35, 8.0, 12.0, 4);
    assert_eq!(surface.check(), Ok(()));
    let sizes = MeshSizes {
        max_size: Some(30.0),
        ..MeshSizes::default()
    };
    let body = mesh_body(&surface, &sizes, &MeshControl::new()).expect("meshes");
    body.mesh.validate(1).expect("a valid mesh");
    let info = &body.info;
    assert!(info.missing_faces.is_empty(), "{info:?}");
    // One straight edge across the bend lies 1.86 mm off its inner side and
    // 2.42 mm off its outer one; an edge left straight that spans the most
    // the mesher leaves (two and a half elements' arcs) 0.98 mm.
    assert!(info.node_distance < 1.0, "{info:?}");
    // Edges across the whole inner side would add up to 22 % of this body's
    // volume; those kept straight at the thin wall's own size at most 1 %.
    let difference = info.volume_difference().expect("the body's volume");
    assert!(difference.abs() < 0.01, "{difference}: {info:?}");
}

/// Four elements per 90° on a fillet of 1 mm inside a corner of a body
/// 340 mm across, 20 mm wide (mitcad#sim-mend-mesh): equal triangles of
/// π/8 mm on its π/2 · 1 · 20 mm² are 470, those of three per 90° 264. The
/// size field's grid read 0.7 mm there, two per 90° and about 130.
#[test]
fn a_small_fillet_of_a_large_body_gets_its_elements() {
    let surface = bent_sheet(60.0, 1.0, 180.0, 20.0, 6);
    assert_eq!(surface.check(), Ok(()));
    let diagonal = surface.triangulation.diagonal();
    assert!((diagonal - 341.4).abs() < 0.1, "{diagonal}");
    let body = mesh_body(&surface, &MeshSizes::default(), &MeshControl::new()).expect("meshes");
    body.mesh.validate(1).expect("a valid mesh");
    let on_fillet = body.mesh.faces.iter().filter(|f| f.face == 1).count();
    assert!(
        on_fillet > 300,
        "{on_fillet} triangles on the fillet: {:?}",
        body.info
    );
    // Fine there only: the body in elements of 0.4 mm would be millions.
    assert!(body.info.elements < 60_000, "{:?}", body.info);
}
