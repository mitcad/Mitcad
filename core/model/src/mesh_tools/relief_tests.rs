// SPDX-License-Identifier: MIT
//! Tests of the relief (mitcad#6169) on meshes made here.

use super::*;
use crate::mesh_tools::check::{crossings, openings};

/// A box of 12 triangles, two a side: -Z, +Z, -Y, +Y, -X, +X.
fn cuboid(size: [f64; 3]) -> (TriangleMesh, Vec<u32>) {
    let quads: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let vertices = (0..8usize)
        .map(|i| std::array::from_fn(|axis| ((i >> axis) & 1) as f64 * size[axis]))
        .collect();
    let triangles = quads
        .iter()
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .collect();
    let mesh = TriangleMesh {
        vertices,
        triangles,
    };
    (mesh, (0..12).map(|t| t / 2).collect())
}

/// A cylinder on Z: the wall face 0 (two triangles a side), the bottom
/// face 1, the top face 2.
fn cylinder(radius: f64, height: f64, sides: u32) -> (TriangleMesh, Vec<u32>) {
    let mut vertices = vec![[0.0; 3], [0.0, 0.0, height]];
    for z in [0.0, height] {
        for k in 0..sides {
            let a = std::f64::consts::TAU * f64::from(k) / f64::from(sides);
            vertices.push([radius * a.cos(), radius * a.sin(), z]);
        }
    }
    let low = |k: u32| 2 + k % sides;
    let high = |k: u32| 2 + sides + k % sides;
    let (mut triangles, mut of) = (Vec::new(), Vec::new());
    for k in 0..sides {
        triangles.push([low(k), low(k + 1), high(k + 1)]);
        triangles.push([low(k), high(k + 1), high(k)]);
        triangles.push([0, low(k + 1), low(k)]);
        triangles.push([1, high(k), high(k + 1)]);
        of.extend([0, 0, 1, 2]);
    }
    (
        TriangleMesh {
            vertices,
            triangles,
        },
        of,
    )
}

fn plane<'a>(normal: Point, along: Point, height: impl Fn(Point) -> f64 + 'a) -> ReliefFace<'a> {
    ReliefFace {
        surface: ReliefSurface::Plane { normal, along },
        height: Box::new(height),
    }
}

fn wall<'a>(radius: f64, height: impl Fn(Point) -> f64 + 'a) -> ReliefFace<'a> {
    ReliefFace {
        surface: ReliefSurface::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius,
            hollow: false,
        },
        height: Box::new(height),
    }
}

const SIDES: [(Point, Point); 6] = [
    ([0.0, 0.0, -1.0], [1.0, 0.0, 0.0]),
    ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
    ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
    ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
    ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
];

fn sound(mesh: &TriangleMesh) {
    let open = openings(mesh);
    assert!(open.closed(), "{open:?}");
    let crossed = crossings(mesh);
    assert_eq!(crossed.pairs, 0, "{:?}", crossed.places);
}

fn volume(mesh: &TriangleMesh) -> f64 {
    crate::mesh_tools::volume(mesh)
}

fn has(mesh: &TriangleMesh, p: Point) -> bool {
    mesh.vertices.contains(&p)
}

/// The grid of a 100 × 100 mm face at 0.4 mm: 250 × 250 squares, two
/// triangles each; the other faces have only what their edges need.
#[test]
fn a_hundred_millimetre_face_makes_125000_triangles() {
    let (mesh, of) = cuboid([100.0, 100.0, 5.0]);
    let faces = BTreeMap::from([(1, plane(SIDES[1].0, SIDES[1].1, |_| 0.0))]);
    let (out, out_of) = relief(&mesh, &of, &faces, 0.4, 1.0, &|| false).unwrap();
    assert_eq!(out.triangles.len(), out_of.len());
    assert_eq!(out_of.iter().filter(|f| **f == 1).count(), 125_000);
    // Four edges of 250 pieces on the side faces, the bottom as it was.
    assert_eq!(out_of.iter().filter(|f| **f == 0).count(), 2);
    assert_eq!(out_of.iter().filter(|f| **f > 1).count(), 4 * (2 + 249));
    let open = openings(&out);
    assert!(open.closed(), "{open:?}");
    assert!((volume(&out) - 50_000.0).abs() < 1e-6);
}

/// One face with relief: its inside rises by the height, its edges and
/// every point of the other faces stay to the last digit.
#[test]
fn one_face_rises_and_its_edges_stay() {
    let (mesh, of) = cuboid([10.0, 8.0, 5.0]);
    let half = |p: Point| if p[0] > 5.0 { 0.7 } else { 0.0 };
    let faces = BTreeMap::from([(1, plane(SIDES[1].0, SIDES[1].1, half))]);
    let (out, out_of) = relief(&mesh, &of, &faces, 0.5, 0.7, &|| false).unwrap();
    sound(&out);
    for p in &mesh.vertices {
        assert!(has(&out, *p), "{p:?} is gone");
    }
    let mut smooth = HashSet::new();
    for (t, f) in out.triangles.iter().zip(&out_of) {
        if *f != 1 {
            smooth.extend(t.iter().copied());
        }
    }
    for &v in &smooth {
        let p = out.vertices[v as usize];
        assert!(
            (0..3).any(|i| p[i] == 0.0 || p[i] == [10.0, 8.0, 5.0][i]) && p[2] <= 5.0,
            "{p:?} left its face"
        );
    }
    for (v, p) in out.vertices.iter().enumerate() {
        if smooth.contains(&(v as u32)) {
            continue;
        }
        let expected = if p[0] > 5.0 { 5.7 } else { 5.0 };
        assert!((p[2] - expected).abs() < 1e-12, "{p:?}");
    }
    assert!(volume(&out) > 400.0);
}

/// Relief on every side of a box: the corners stay sharp, the box grows by
/// the height all round.
#[test]
fn a_box_with_relief_all_round_grows_evenly() {
    let (mesh, of) = cuboid([10.0, 8.0, 5.0]);
    let faces: BTreeMap<u32, ReliefFace<'_>> = SIDES
        .iter()
        .enumerate()
        .map(|(i, (n, a))| (i as u32, plane(*n, *a, |_| 0.25)))
        .collect();
    let (out, _) = relief(&mesh, &of, &faces, 0.5, 0.25, &|| false).unwrap();
    sound(&out);
    assert!((volume(&out) - 10.5 * 8.5 * 5.5).abs() < 1e-3);
}

/// Uneven relief round a cylinder is closed over the place where the turn
/// begins, and the ends stay flat.
#[test]
fn a_full_cylinder_closes_round_its_axis() {
    let (mesh, of) = cylinder(6.0, 12.0, 48);
    let waves = |p: Point| 0.25 + 0.25 * (8.0 * p[1].atan2(p[0])).cos();
    let faces = BTreeMap::from([(0, wall(6.0, waves))]);
    let (out, out_of) = relief(&mesh, &of, &faces, 0.4, 0.5, &|| false).unwrap();
    sound(&out);
    let mut highest = 0.0f64;
    for (t, f) in out.triangles.iter().zip(&out_of) {
        for &v in t {
            let p = out.vertices[v as usize];
            let r = p[0].hypot(p[1]);
            assert!(r < 6.5 + 1e-9);
            highest = highest.max(r);
            if *f != 0 {
                assert!((p[2] == 0.0 || p[2] == 12.0) && r <= 6.0 + 1e-12);
            }
        }
    }
    assert!(highest > 6.49, "{highest}");
}

/// Two walls of an inside corner, both with relief: neither runs into the
/// other.
#[test]
fn an_inside_corner_does_not_cross() {
    // An L standing on Z: outline counter-clockwise.
    let l = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 4.0],
        [4.0, 4.0],
        [4.0, 10.0],
        [0.0, 10.0],
    ];
    let mut vertices = Vec::new();
    for z in [0.0, 6.0] {
        vertices.extend(l.iter().map(|p| [p[0], p[1], z]));
    }
    let mut triangles = Vec::new();
    let mut of = Vec::new();
    let mut faces: BTreeMap<u32, ReliefFace<'_>> = BTreeMap::new();
    for k in 0..6u32 {
        let n = (k + 1) % 6;
        triangles.extend([[k, n, n + 6], [k, n + 6, k + 6]]);
        of.extend([k, k]);
        let (a, b) = (l[k as usize], l[n as usize]);
        let along = unit([b[0] - a[0], b[1] - a[1], 0.0]).unwrap();
        faces.insert(k, plane([along[1], -along[0], 0.0], along, |_| 1.0));
    }
    for [a, b, c] in [[0u32, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 5]] {
        triangles.extend([[a, c, b], [a + 6, b + 6, c + 6]]);
        of.extend([6, 7]);
    }
    let mesh = TriangleMesh {
        vertices,
        triangles,
    };
    sound(&mesh);
    let (out, _) = relief(&mesh, &of, &faces, 0.4, 1.0, &|| false).unwrap();
    sound(&out);
    // The far ends of the two walls have the whole height.
    let highest = out
        .vertices
        .iter()
        .filter(|p| p[0] > 7.0 && p[0] < 9.0 && p[1] > 3.0)
        .map(|p| dot(sub(*p, [0.0, 4.0, 0.0]), [0.0, 1.0, 0.0]))
        .fold(0.0, f64::max);
    assert!((highest - 1.0).abs() < 1e-9, "{highest}");
}

/// Too fine a detail and a stop are said instead of made; without faces the
/// mesh is as it was.
#[test]
fn too_many_triangles_and_a_stop_are_said() {
    let (mesh, of) = cuboid([1000.0, 1000.0, 5.0]);
    let faces = BTreeMap::from([(1, plane(SIDES[1].0, SIDES[1].1, |_| 1.0))]);
    assert_eq!(
        relief(&mesh, &of, &faces, 0.1, 1.0, &|| false),
        Err(ReliefError::TooMany(MOST_TRIANGLES))
    );
    assert_eq!(
        relief(&mesh, &of, &faces, 50.0, 1.0, &|| true),
        Err(ReliefError::Stopped)
    );
    let (same, same_of) = relief(&mesh, &of, &BTreeMap::new(), 0.4, 1.0, &|| false).unwrap();
    assert_eq!((same, same_of), (mesh, of));
}
