// SPDX-License-Identifier: MIT
//! A face on the inner sheet of a torus that crosses itself (mitcad#5949):
//! the domed head of the comparison's screw, whose nodes the volume mesher
//! moved toward the outer sheet.

use std::f64::consts::FRAC_PI_2;

use crate::support;

use mitcad_tetmesh::{FaceSurface, MeshControl, MeshSizes, mesh_body};
use support::block_surface;

/// The head's torus, and its height at `r` from the axis.
const MAJOR: f64 = 8.25;
const MINOR: f64 = 54.873_718_663_856;

fn head(r: f64) -> f64 {
    (MINOR * MINOR - (r + MAJOR) * (r + MAJOR)).sqrt()
}

#[test]
fn a_domed_head_keeps_its_shape_on_its_torus_inner_sheet() {
    // A quarter of the head from 2 to 10 mm round its axis, down to a plane
    // 4.75 mm under its rim.
    let (inner, outer, base) = (2.0, 10.0, 47.0);
    let map = |p: [f64; 3]| {
        let r = inner + p[0] * (outer - inner);
        let (s, c) = (p[1] * FRAC_PI_2).sin_cos();
        [r * c, r * s, base + p[2] * (head(r) - base)]
    };
    let axis = [0.0, 0.0, 1.0];
    let cylinder = |radius| FaceSurface::Cylinder {
        origin: [0.0; 3],
        axis,
        radius,
    };
    let plane = |point, normal| FaceSurface::Plane { point, normal };
    // The height over the base times the way round, integrated: with
    // s = r + MAJOR, (s - MAJOR) sqrt(MINOR² - s²).
    let whole = |r: f64| {
        let (s, h) = (r + MAJOR, head(r));
        -h * h * h / 3.0
            - MAJOR / 2.0 * (s * h + MINOR * MINOR * (s / MINOR).asin())
            - base * r * r / 2.0
    };
    let surface = block_surface(
        &map,
        [4, 6, 2],
        vec![
            cylinder(inner),
            cylinder(outer),
            plane([0.0; 3], [0.0, -1.0, 0.0]),
            plane([0.0; 3], [-1.0, 0.0, 0.0]),
            plane([0.0, 0.0, base], [0.0, 0.0, -1.0]),
            FaceSurface::Torus {
                center: [0.0; 3],
                axis: [0.0, 0.0, -1.0],
                major: MAJOR,
                minor: MINOR,
            },
        ],
        Some(FRAC_PI_2 * (whole(outer) - whole(inner))),
    );
    assert_eq!(surface.check(), Ok(()));
    let sizes = MeshSizes {
        max_size: Some(2.5),
        ..MeshSizes::default()
    };
    let body = mesh_body(&surface, &sizes, &MeshControl::new()).expect("meshes");
    body.mesh.validate(1).expect("a valid mesh");
    let info = &body.info;
    assert!(info.missing_faces.is_empty(), "{info:?}");
    // The outer sheet is 0.60 mm off the head at 2 mm from the axis and
    // 1.22 mm at 4 mm. An edge of the element size kept straight on the head
    // is 0.014 mm off it, one of one and a half elements' arcs on the hole
    // 0.09 mm.
    assert!(info.node_distance < 0.1, "{info:?}");
    let difference = info.volume_difference().expect("the body's volume");
    assert!(difference.abs() < 2e-3, "{difference}: {info:?}");
}
