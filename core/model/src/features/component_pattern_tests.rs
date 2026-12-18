// SPDX-License-Identifier: MIT
//! The placement of a mirrored copy of a component (mitcad#5446): reflected
//! in the own plane through the centre of its contents that they are
//! symmetric about, the copy is their exact mirror image vertex for vertex
//! on any mirror plane; reflected in the plane at right angles to the
//! mirror plane (the rule for contents symmetric about none of their
//! planes) it is turned.

use super::{across_axis, mirrored_placement};
use crate::transform::Transform;
use std::f64::consts::FRAC_PI_2;

/// An L-shaped plate 5 mm thick, well off the component's origin: x
/// 10..20, y 14..22, z 0..5, symmetric about its own Z mid-plane (z = 2.5)
/// only, not about any plane across X or Y.
fn plate() -> Vec<[f64; 3]> {
    let outline = [
        [10.0, 14.0],
        [20.0, 14.0],
        [20.0, 16.0],
        [12.0, 16.0],
        [12.0, 22.0],
        [10.0, 22.0],
    ];
    [0.0, 5.0]
        .iter()
        .flat_map(|z| outline.iter().map(move |p| [p[0], p[1], *z]))
        .collect()
}

/// The centre of the plate's box.
const CENTRE: [f64; 3] = [15.0, 18.0, 2.5];

/// Whether the two point sets are the same, point for point within 1e-9.
fn same_points(a: &[[f64; 3]], b: &[[f64; 3]]) -> bool {
    let near = |p: &[f64; 3], q: &[f64; 3]| (0..3).all(|k| (p[k] - q[k]).abs() <= 1e-9);
    a.len() == b.len()
        && a.iter().all(|p| b.iter().any(|q| near(p, q)))
        && b.iter().all(|q| a.iter().any(|p| near(p, q)))
}

/// The placements of the source tried: at the origin, moved and turned a
/// quarter about Z, and turned a quarter about X (its own Z along the
/// parent's −Y).
fn originals() -> Vec<Transform> {
    vec![
        Transform::IDENTITY,
        Transform::translation([30.0, -5.0, 2.0])
            .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).expect("an axis")),
        Transform::translation([-7.0, 3.0, 11.0])
            .after(&Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], FRAC_PI_2).expect("an axis")),
    ]
}

/// The mirror planes tried: the origin's XY, YZ and XZ, and a sloping
/// plane off the origin.
fn planes() -> Vec<(&'static str, [f64; 3], [f64; 3])> {
    let s = 1.0 / 3f64.sqrt();
    vec![
        ("xy", [0.0; 3], [0.0, 0.0, 1.0]),
        ("yz", [0.0; 3], [1.0, 0.0, 0.0]),
        ("xz", [0.0; 3], [0.0, 1.0, 0.0]),
        ("sloping", [4.0, -2.0, 6.0], [s, s, s]),
    ]
}

#[test]
fn a_copy_reflected_in_the_plane_of_symmetry_is_the_exact_mirror_image() {
    let vertices = plate();
    for original in originals() {
        for (name, origin, normal) in planes() {
            let reflection = Transform::mirror(origin, normal).expect("a normal");
            let image: Vec<[f64; 3]> = vertices
                .iter()
                .map(|v| reflection.apply_point(original.apply_point(*v)))
                .collect();
            let copy = mirrored_placement(&reflection, &original, CENTRE, 2);
            assert!(copy.is_rigid(), "{name}: {copy:?}");
            let placed: Vec<[f64; 3]> = vertices.iter().map(|v| copy.apply_point(*v)).collect();
            assert!(
                same_points(&placed, &image),
                "{name} at {original:?}: {placed:?} != {image:?}"
            );
        }
    }
}

#[test]
fn a_copy_reflected_at_right_angles_to_the_mirror_plane_is_turned() {
    // The rule for contents symmetric about none of their planes, on the
    // plate (symmetric about Z only) at the origin: in XY reflected across
    // its X, in YZ across its Y, in XZ across its X, each a half turn of
    // the mirror image, not the image.
    let vertices = plate();
    for (name, origin, normal, axis) in [
        ("xy", [0.0; 3], [0.0, 0.0, 1.0], 0),
        ("yz", [0.0; 3], [1.0, 0.0, 0.0], 1),
        ("xz", [0.0; 3], [0.0, 1.0, 0.0], 0),
    ] {
        assert_eq!(across_axis(&Transform::IDENTITY, normal), axis, "{name}");
        let reflection = Transform::mirror(origin, normal).expect("a normal");
        let copy = mirrored_placement(&reflection, &Transform::IDENTITY, CENTRE, axis);
        assert!(copy.is_rigid(), "{name}: {copy:?}");
        let placed: Vec<[f64; 3]> = vertices.iter().map(|v| copy.apply_point(*v)).collect();
        let image: Vec<[f64; 3]> = vertices
            .iter()
            .map(|v| reflection.apply_point(*v))
            .collect();
        assert!(!same_points(&placed, &image), "{name}: {placed:?}");
    }
    // The source turned a quarter about X: its own Z along the parent's
    // −Y, so in XZ its own Z is across the plane and X still lies in it.
    let turned = originals()[2];
    assert_eq!(across_axis(&turned, [0.0, 1.0, 0.0]), 0);
    assert_eq!(across_axis(&turned, [0.0, 0.0, 1.0]), 0);
    assert_eq!(across_axis(&turned, [1.0, 0.0, 0.0]), 1);
}
