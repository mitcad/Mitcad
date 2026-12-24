// SPDX-License-Identifier: MIT
//! Needles round a short edge inside a body, on a cylinder and on a line
//! between two planes; every number is the case's own.

use super::super::arcs;
use super::super::tests::straight_mesh;
use super::super::{Care, measures, valid};
use super::*;
use crate::chords::tests::tet10;
use crate::surface::FaceSurface;
use crate::volume::MeshControl;

fn collapsed(mesh: &mut VolumeMesh, surfaces: &[FaceSurface], quiet: &mut Quiet) -> usize {
    let control = MeshControl::new();
    let run = Run {
        surfaces,
        reference: None,
        control: &control,
        care: Care::Usual,
    };
    collapse(mesh, &run, quiet)
}

fn volume(mesh: &VolumeMesh) -> f64 {
    mesh.elements
        .iter()
        .map(|e| super::super::signed(&corners4(e).map(|n| mesh.nodes[n])) / 6.0)
        .sum()
}

/// Two nodes 0.1 apart in the middle of a ring of five, 5 above 6, a node
/// above them and one below: five needles of 0.219 round the short edge
/// between ten elements of 0.772.
fn inside() -> VolumeMesh {
    let mut nodes: Vec<Vec3> = (0..5_i32)
        .map(|i| {
            let a = 0.4 * std::f64::consts::PI * f64::from(i);
            [a.cos(), a.sin(), 0.0]
        })
        .collect();
    nodes.extend([0.05, -0.05, 1.0, -1.0].map(|z| [0.0, 0.0, z]));
    let ring = [[0, 1], [1, 2], [2, 3], [3, 4], [4, 0]];
    let tets: Vec<[usize; 4]> = [[5, 6], [5, 7], [6, 8]]
        .iter()
        .flat_map(|&[u, v]| ring.map(|[a, b]| [a, b, u, v]))
        .collect();
    straight_mesh(nodes, &tets)
}

/// The needles go with their edge, the ten others fill their place round
/// one node, near the middle (0.804 there).
#[test]
fn needles_inside_go_with_their_short_edge() {
    let mut mesh = inside();
    let before = measures(&mesh);
    assert_eq!((before.count, before.poor), (15, 5));
    assert!((before.low.ratio - 0.2191).abs() < 1e-3, "{before:?}");
    let filled = volume(&mesh);
    let mut quiet = Quiet::default();
    assert_eq!(collapsed(&mut mesh, &[], &mut quiet), 1);
    let after = measures(&mesh);
    assert_eq!((after.count, after.poor), (10, 0));
    assert!(after.low.ratio > 0.772, "{after:?}");
    assert!(after.no_worse_than(&before), "{after:?}");
    assert!((volume(&mesh) - filled).abs() < 1e-9);
    // One of the two is in no element any more, and every mid node lies at
    // its edge's middle.
    let held = |n: usize| mesh.elements.iter().filter(|e| e.contains(&n)).count();
    assert_eq!((held(5).min(held(6)), held(5).max(held(6))), (0, 10));
    for element in &mesh.elements {
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let at = middle(mesh.nodes[element[*i]], mesh.nodes[element[*j]]);
            assert!(v3::distance(mesh.nodes[element[4 + k]], at) < 1e-12);
        }
    }
    assert_eq!(collapsed(&mut mesh, &[], &mut quiet), 0);
}

/// Two nodes, 0 and 1, 0.2 apart on a cylinder of radius 10 in the middle of
/// six others on it, all joined to node 8 inside: two needles of 0.113
/// among eight elements. `face` gives the triangles on the cylinder their
/// face.
fn on_a_cylinder(face: &dyn Fn([usize; 3]) -> u32) -> (VolumeMesh, Vec<FaceSurface>) {
    let on = |s: f64, z: f64| {
        let (sin, cos) = (s / 10.0).sin_cos();
        [10.0 * cos, 10.0 * sin, z]
    };
    let corners = [
        on(-0.1, 0.0),
        on(0.1, 0.0),
        on(0.0, 3.0),
        on(-2.6, 1.5),
        on(-2.6, -1.5),
        on(0.0, -3.0),
        on(2.6, -1.5),
        on(2.6, 1.5),
        [6.0, 0.0, 0.0],
    ];
    let elements = [
        [0, 1, 2, 8],
        [0, 1, 5, 8],
        [0, 2, 3, 8],
        [0, 3, 4, 8],
        [0, 4, 5, 8],
        [1, 5, 6, 8],
        [1, 6, 7, 8],
        [1, 7, 2, 8],
    ];
    let mut mesh = tet10(&corners, &elements, &|c| (!c.contains(&8)).then(|| face(c)));
    // The edges at 0 and 1 are straight.
    mesh.straightened = 9;
    let cylinder = FaceSurface::Cylinder {
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radius: 10.0,
    };
    (mesh, vec![cylinder; 3])
}

/// The needles on a cylinder go: one node on it is left, near the middle
/// between the two (the elements round it 0.791 there), its edges curved
/// with the face.
#[test]
fn needles_on_a_curved_face_go_along_it() {
    let (mut mesh, surfaces) = on_a_cylinder(&|_| 0);
    let before = measures(&mesh);
    assert_eq!((before.count, before.poor), (8, 2));
    assert!((before.low.ratio - 0.1133).abs() < 1e-3, "{before:?}");
    assert_eq!(collapsed(&mut mesh, &surfaces, &mut Quiet::default()), 1);
    let after = measures(&mesh);
    assert_eq!((after.count, after.poor), (6, 0));
    assert!(after.low.ratio > 0.78, "{after:?}");
    assert!((0..6).all(|e| valid(&mesh, e)));
    assert_eq!(mesh.boundary.len(), 6);
    assert_eq!(mesh.straightened, 0);
    for b in &mesh.boundary {
        assert_eq!(b.face, 0);
        let element = &mesh.elements[b.element];
        let corners = side(element, b.local);
        assert!(!corners.contains(&8), "{corners:?}");
        for (k, [i, j]) in TET10_EDGES.iter().enumerate() {
            let ends = [element[*i], element[*j]];
            if ends.contains(&8) || !(ends.contains(&0) || ends.contains(&1)) {
                continue;
            }
            for n in [ends[0], ends[1], element[4 + k]] {
                let p = mesh.nodes[n];
                assert!((p[0].hypot(p[1]) - 10.0).abs() < 1e-9, "{p:?}");
            }
        }
    }
}

/// A tooth of 0.0299 on a small cylinder (0.2 mm, the element 0.14 by
/// 0.12): node 3 in no other element, the one under it 0.996. None of its
/// edges is shorter than a third of the longest. Its node goes, and the
/// element under it has the face's triangle.
#[test]
fn a_tooth_goes_with_its_node() {
    let on = |s: f64, z: f64| {
        let (sin, cos) = (s / 0.2).sin_cos();
        [0.2 * cos, 0.2 * sin, z]
    };
    let corners = [
        on(-0.07, 0.0),
        on(0.07, 0.0),
        on(0.0, 0.12),
        on(0.0, 0.04),
        [0.08, 0.0, 0.04],
    ];
    let mut mesh = tet10(&corners, &[[0, 1, 2, 3], [0, 1, 2, 4]], &|c| match (
        c.contains(&3),
        c.contains(&4),
    ) {
        (true, _) => Some(0),
        (_, true) => Some(1),
        _ => None,
    });
    let surfaces = [
        FaceSurface::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 0.2,
        },
        FaceSurface::Other,
    ];
    let before = measures(&mesh);
    assert!((before.low.ratio - 0.0299).abs() < 1e-3, "{before:?}");
    assert!((0..2).all(|e| short_edges(&mesh, e).is_empty()));
    assert_eq!(collapsed(&mut mesh, &surfaces, &mut Quiet::default()), 1);
    let after = measures(&mesh);
    assert_eq!((after.count, after.poor), (1, 0));
    assert!((after.low.ratio - 0.996).abs() < 1e-3, "{after:?}");
    let mut sides: Vec<([usize; 3], u32)> = mesh
        .boundary
        .iter()
        .map(|b| (side(&mesh.elements[b.element], b.local), b.face))
        .collect();
    sides.sort_unstable();
    assert_eq!(
        sides,
        [
            ([0, 1, 2], 0),
            ([0, 1, 4], 1),
            ([0, 2, 4], 1),
            ([1, 2, 4], 1)
        ]
    );
}

/// The same on an edge: the rim of a cylinder of 1 mm, node 0 between its
/// neighbours 1 and 2 on it, 12° either way, and 3 on the cylinder: 168°
/// between the end's triangle and the side's (0.0312). It goes onto one of
/// its neighbours, and the edge between them is the rim's then, curved.
#[test]
fn a_tooth_on_the_edge_between_two_faces_goes_along_it() {
    let on = |degrees: f64, z: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        [cos, sin, z]
    };
    let corners = [
        on(0.0, 0.0),
        on(-12.0, 0.0),
        on(12.0, 0.0),
        on(0.0, -0.3),
        [0.6, 0.0, 0.0],
    ];
    // The end is face 0, the side face 1, the rest of another body's.
    let face = |c: [usize; 3]| {
        let has = |n: usize| c.contains(&n);
        match (has(0), has(3), has(4)) {
            (_, false, _) => Some(0),
            (true, true, false) => Some(1),
            (false, true, true) => Some(2),
            _ => None,
        }
    };
    let mut mesh = tet10(&corners, &[[0, 1, 2, 3], [1, 2, 3, 4]], &face);
    let surfaces = [
        FaceSurface::Plane {
            point: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
        },
        FaceSurface::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 1.0,
        },
        FaceSurface::Other,
    ];
    let before = measures(&mesh);
    assert!((before.low.ratio - 0.0312).abs() < 1e-3, "{before:?}");
    assert!((0..2).all(|e| short_edges(&mesh, e).is_empty()));
    assert_eq!(collapsed(&mut mesh, &surfaces, &mut Quiet::default()), 1);
    let after = measures(&mesh);
    assert_eq!((after.count, after.poor), (1, 0));
    assert!((after.low.ratio - 0.9168).abs() < 1e-3, "{after:?}");
    assert!(valid(&mesh, 0));
    let mut sides: Vec<([usize; 3], u32)> = mesh
        .boundary
        .iter()
        .map(|b| (side(&mesh.elements[b.element], b.local), b.face))
        .collect();
    sides.sort_unstable();
    assert_eq!(
        sides,
        [
            ([1, 2, 3], 1),
            ([1, 2, 4], 0),
            ([1, 3, 4], 2),
            ([2, 3, 4], 2)
        ]
    );
    // The rim's mid node, at 0°.
    let rim = mesh.elements[0][4..]
        .iter()
        .any(|&n| v3::distance(mesh.nodes[n], corners[0]) < 1e-9);
    assert!(rim, "{:?}", mesh.nodes);
}

/// The tip of 2.24° between two halves of a sphere (`arcs::tests::tip`): the
/// first node on one curve, 1, lies half way to the other's, and the
/// triangle of the tip, 1 and 3 has an angle of 169° there (0.0022). It goes
/// along its curve, which only the arc through its neighbours gives, onto
/// one of them: 0.080 is left, as good as the tip allows with the next node
/// where it is.
#[test]
fn the_middle_node_of_a_flat_triangle_goes() {
    let beside = [0.3f64.sin() * 0.3624, -0.2754, 0.3f64.cos()];
    let (mut mesh, surfaces) = arcs::tests::tip(0.38, beside, [0.25, -0.02, 1.2]);
    let before = measures(&mesh);
    assert_eq!((before.count, before.poor), (4, 2));
    assert!((before.low.ratio - 0.0022).abs() < 5e-4, "{before:?}");
    assert!(short_edges(&mesh, 0).is_empty());
    assert_eq!(flat_nodes(&mesh, 0), [(0, 1), (1, 3), (1, 5)]);
    assert!(flat_nodes(&mesh, 2).is_empty());
    assert_eq!(collapsed(&mut mesh, &surfaces, &mut Quiet::default()), 1);
    let after = measures(&mesh);
    assert_eq!((after.count, after.poor), (2, 1));
    assert!((after.low.ratio - 0.080).abs() < 2e-3, "{after:?}");
    assert!((0..2).all(|e| valid(&mesh, e)));
    assert!(mesh.elements.iter().all(|e| !e[..4].contains(&1)));
    assert_eq!(mesh.boundary.len(), 6);
}

/// Three sides make a tooth, its node the one they share; two do not.
#[test]
fn a_tooth_has_three_sides_on_the_boundary() {
    let sides = [([1, 2, 7], 4), ([1, 3, 7], 4), ([2, 3, 7], 5)];
    assert_eq!(tooth(&sides), [(1, 7), (2, 7), (3, 7)]);
    assert!(tooth(&sides[..2]).is_empty());
}

/// The same needles as a narrow face of their own between two others: each
/// end of the short edge lies on the edge to another neighbour, and neither
/// may leave it.
#[test]
fn a_node_stays_on_every_face_it_lies_on() {
    let (mut mesh, surfaces) = on_a_cylinder(&|c| match (c.contains(&0), c.contains(&1)) {
        (true, true) => 0,
        (true, false) => 1,
        _ => 2,
    });
    let before = mesh.clone();
    assert_eq!(collapsed(&mut mesh, &surfaces, &mut Quiet::default()), 0);
    assert_eq!(mesh, before);
}

/// Three elements along the line where the planes y = 0 and z = 0 meet, a
/// short piece of it, 0.1 of 2, in the middle one (0.192): it goes, the
/// node left still on the line. At its ends the line's own nodes stay.
#[test]
fn a_needle_between_two_planes_goes_along_their_line() {
    let corners = [
        [-1.0, 0.0, 0.0],
        [0.0; 3],
        [0.1, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.05, 1.0, 0.0],
        [0.05, 0.0, 1.0],
    ];
    let elements = [[0, 1, 4, 5], [1, 2, 4, 5], [2, 3, 4, 5]];
    let mut mesh = tet10(
        &corners,
        &elements,
        &|c| match (c.contains(&4), c.contains(&5)) {
            (true, false) => Some(0),
            (false, true) => Some(1),
            _ => None,
        },
    );
    let plane = |normal: Vec3| FaceSurface::Plane {
        point: [0.0; 3],
        normal,
    };
    let surfaces = [plane([0.0, 0.0, -1.0]), plane([0.0, -1.0, 0.0])];
    assert!((measures(&mesh).low.ratio - 0.1924).abs() < 1e-3);
    assert_eq!(collapsed(&mut mesh, &surfaces, &mut Quiet::default()), 1);
    let after = measures(&mesh);
    assert_eq!((after.count, after.poor), (2, 0));
    assert!(after.low.ratio > 0.69, "{after:?}");
    assert!((volume(&mesh) - 1.0 / 3.0).abs() < 1e-9);
    assert_eq!(mesh.boundary.len(), 4);
    for corner in [0, 3] {
        assert!(mesh.elements.iter().any(|e| e[..4].contains(&corner)));
    }
    for n in [1, 2] {
        assert_eq!(mesh.nodes[n][1..], [0.0, 0.0]);
    }
}

/// The needles' edge may go; one whose ends both have elements at another
/// edge, which would then lie on each other, may not.
#[test]
fn an_edge_whose_ends_share_more_than_its_ring_stays() {
    let elements =
        |mesh: &VolumeMesh| -> Vec<[usize; 4]> { mesh.elements.iter().map(corners4).collect() };
    assert!(joins(&elements(&inside()), 5, 6));
    // The edge from 2 to 3 lies opposite 0 and opposite 1.
    let apart = [[0, 1, 5, 6], [0, 2, 3, 4], [1, 2, 3, 7]];
    assert!(!joins(&apart, 0, 1));
    // So does the boundary's edge to 2, with no triangle between.
    let rim = [
        [0, 1, 5, 6],
        [0, 2, 4, OUTSIDE],
        [1, 2, 7, OUTSIDE],
        [0, 1, 5, OUTSIDE],
        [0, 1, 6, OUTSIDE],
    ];
    assert!(!joins(&rim, 0, 1));
}
