// SPDX-License-Identifier: MIT
//! Tests of the display normals that keep a mesh's sharp edges
//! (mitcad#2795, `shading.rs`).

use crate::shading::{CREASE_DEGREES, CreaseShading, crease_shading, crease_shading_by_face};
use mitcad_vec3::{Vec3, dot};

fn close(a: Vec3, b: Vec3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

/// The vertices drawn for the node, with their normals.
fn copies(shading: &CreaseShading, node: u32) -> Vec<Vec3> {
    shading
        .sources
        .iter()
        .zip(&shading.normals)
        .filter(|(s, _)| **s == node)
        .map(|(_, n)| *n)
        .collect()
}

/// A box of 10 x 20 x 3 with shared nodes, its triangles wound outwards.
fn shared_box() -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let nodes = vec![
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 20.0, 0.0],
        [0.0, 20.0, 0.0],
        [0.0, 0.0, 3.0],
        [10.0, 0.0, 3.0],
        [10.0, 20.0, 3.0],
        [0.0, 20.0, 3.0],
    ];
    let triangles = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    (nodes, triangles)
}

/// A closed cylinder of radius 5 and height 4 cut into `segments` around:
/// the rim nodes shared by the caps and the wall, as a mesh file has them.
fn shared_cylinder(segments: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut nodes = Vec::new();
    for level in [0.0, 4.0] {
        for i in 0..segments {
            let angle = std::f64::consts::TAU * f64::from(i) / f64::from(segments);
            nodes.push([5.0 * angle.cos(), 5.0 * angle.sin(), level]);
        }
    }
    let bottom_centre = nodes.len() as u32;
    nodes.push([0.0, 0.0, 0.0]);
    let top_centre = nodes.len() as u32;
    nodes.push([0.0, 0.0, 4.0]);
    let mut triangles = Vec::new();
    for i in 0..segments {
        let j = (i + 1) % segments;
        triangles.push([i, j, segments + j]);
        triangles.push([i, segments + j, segments + i]);
        triangles.push([bottom_centre, j, i]);
        triangles.push([top_centre, segments + i, segments + j]);
    }
    (nodes, triangles)
}

#[test]
fn a_box_keeps_its_right_angled_edges_and_flat_faces() {
    let (nodes, triangles) = shared_box();
    let shading = crease_shading(&nodes, &triangles, CREASE_DEGREES);
    assert_eq!(shading.triangles.len(), 12);
    // Each corner node drawn once per face meeting there.
    assert_eq!(shading.sources.len(), 24);
    for node in 0..8 {
        let normals = copies(&shading, node);
        assert_eq!(normals.len(), 3, "node {node}");
        // Each normal is a face's own, along an axis: no averaging across
        // the edges.
        for n in &normals {
            assert_eq!(
                n.iter().filter(|c| c.abs() > 1e-12).count(),
                1,
                "node {node}: {n:?}"
            );
        }
    }
    // The top's triangles all point up at every corner.
    for triangle in &shading.triangles[2..4] {
        for &vertex in triangle {
            assert!(close(shading.normals[vertex as usize], [0.0, 0.0, 1.0]));
        }
    }
    // The triangles are the mesh's, on copies of their own nodes.
    for (drawn, original) in shading.triangles.iter().zip(&triangles) {
        for (vertex, node) in drawn.iter().zip(original) {
            assert_eq!(shading.sources[*vertex as usize], *node);
        }
    }
}

#[test]
fn a_curved_wall_is_smooth_and_its_rims_sharp() {
    let segments = 32;
    let (nodes, triangles) = shared_cylinder(segments);
    let shading = crease_shading(&nodes, &triangles, CREASE_DEGREES);
    assert_eq!(shading.triangles.len(), triangles.len());
    for node in 0..2 * segments {
        let normals = copies(&shading, node);
        // One copy for the wall, one for the cap.
        assert_eq!(normals.len(), 2, "node {node}");
        let p = nodes[node as usize];
        let radial = [p[0] / 5.0, p[1] / 5.0, 0.0];
        let cap = if p[2] > 0.0 {
            [0.0, 0.0, 1.0]
        } else {
            [0.0, 0.0, -1.0]
        };
        assert!(
            normals.iter().any(|n| close(*n, radial)),
            "node {node}: {normals:?}"
        );
        assert!(
            normals.iter().any(|n| close(*n, cap)),
            "node {node}: {normals:?}"
        );
    }
}

#[test]
fn a_coarse_curve_stays_round_and_a_coarser_one_is_faceted() {
    // Ten pieces per turn (36° between them): one wall normal per node.
    let (nodes, triangles) = shared_cylinder(10);
    let shading = crease_shading(&nodes, &triangles, CREASE_DEGREES);
    assert_eq!(copies(&shading, 0).len(), 2);
    // Eight pieces (45°): each wall piece is flat, two wall normals per node.
    let (nodes, triangles) = shared_cylinder(8);
    let shading = crease_shading(&nodes, &triangles, CREASE_DEGREES);
    assert_eq!(copies(&shading, 0).len(), 3);
}

#[test]
fn triangles_without_area_are_left_out_and_do_not_part_a_flat_face() {
    // A flat face at node 0 whose two triangles meet only through a
    // sliver whose three nodes lie on a line (a T-junction's filler).
    let nodes = vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
    ];
    let triangles = vec![[0, 1, 3], [0, 2, 1], [0, 4, 2]];
    let shading = crease_shading(&nodes, &triangles, CREASE_DEGREES);
    assert_eq!(shading.triangles.len(), 2);
    assert_eq!(copies(&shading, 0).len(), 1);
    for n in &shading.normals {
        assert!(close(*n, [0.0, 0.0, 1.0]), "{n:?}");
    }
}

#[test]
fn a_sliver_from_single_precision_rounding_is_left_out() {
    // Nodes on a line but one, off it by single precision's rounding.
    let nodes = vec![
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [20.0, 1e-7, 0.0],
        [0.0, 10.0, 0.0],
    ];
    let shading = crease_shading(&nodes, &[[0, 1, 2], [0, 1, 3]], CREASE_DEGREES);
    assert_eq!(shading.triangles.len(), 1);
    assert!(copies(&shading, 2).is_empty());
}

#[test]
fn bad_indices_and_shared_edges_of_three_triangles_do_not_fail() {
    // Three walls on one edge (as where a mesh's parts touch), and a
    // triangle naming a node that is not there.
    let nodes = vec![
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [-1.0, -1.0, 0.0],
    ];
    let triangles = vec![[0, 1, 2], [0, 3, 1], [0, 1, 4], [0, 1, 9]];
    let shading = crease_shading(&nodes, &triangles, CREASE_DEGREES);
    assert_eq!(shading.triangles.len(), 3);
    for n in &shading.normals {
        assert!((dot(*n, *n) - 1.0).abs() < 1e-12);
    }
    assert!(crease_shading(&[], &[], CREASE_DEGREES).sources.is_empty());
}

#[test]
fn a_flat_face_is_not_tilted_by_how_it_is_cut() {
    // A top with a fan of long thin triangles to its rim and a wall below
    // the rim: the top's normals stay straight up at every node.
    let mut nodes = vec![[0.0, 0.0, 1.0]];
    for i in 0..=20 {
        nodes.push([10.0, f64::from(i) * 0.05, 1.0]);
    }
    let rim = nodes.len() as u32;
    nodes.push([10.0, 0.0, 0.0]);
    nodes.push([10.0, 1.0, 0.0]);
    let mut triangles: Vec<[u32; 3]> = (1..21).map(|i| [0, i, i + 1]).collect();
    triangles.push([1, rim, rim + 1]);
    triangles.push([1, rim + 1, 21]);
    let shading = crease_shading(&nodes, &triangles, CREASE_DEGREES);
    for triangle in &shading.triangles[..20] {
        for &vertex in triangle {
            assert!(close(shading.normals[vertex as usize], [0.0, 0.0, 1.0]));
        }
    }
}

// Face by face, for the headless pictures of mesh bodies (mitcad#2852).

#[test]
fn faces_are_shaded_each_on_its_own_with_their_sharp_edges_kept() {
    // The box as two faces: its bottom and top (four triangles), then its
    // four walls (eight), sharing the corner nodes.
    let (nodes, triangles) = shared_box();
    let shading = crease_shading_by_face(&nodes, &triangles, &[4, 8], CREASE_DEGREES);
    assert_eq!(shading.face_triangles, vec![4, 8]);
    assert_eq!(shading.triangles.len(), 12);
    // Every corner drawn once for the cap and twice for the walls.
    assert_eq!(shading.sources.len(), 24);
    // Each triangle's vertices carry its own flat normal, along an axis.
    for (drawn, original) in shading.triangles.iter().zip(&triangles) {
        let [a, b, c] = original.map(|i| nodes[i as usize]);
        let facet = mitcad_vec3::unit(mitcad_vec3::cross(
            mitcad_vec3::sub(b, a),
            mitcad_vec3::sub(c, a),
        ))
        .unwrap();
        for (vertex, node) in drawn.iter().zip(original) {
            assert_eq!(shading.sources[*vertex as usize], *node);
            assert!(
                close(shading.normals[*vertex as usize], facet),
                "{:?} against {facet:?}",
                shading.normals[*vertex as usize]
            );
        }
    }
    // The faces' vertices are their own: none of the first face's is used
    // by the second.
    let first: Vec<u32> = shading.triangles[..4].iter().flatten().copied().collect();
    assert!(
        shading.triangles[4..]
            .iter()
            .flatten()
            .all(|v| !first.contains(v))
    );
}

#[test]
fn faces_leave_out_triangles_without_area_and_keep_their_count() {
    // A curved wall of 32 pieces as one face, its caps as a second face,
    // and a third face with only a triangle without area.
    let (mut nodes, triangles) = shared_cylinder(32);
    let (wall, caps): (Vec<[u32; 3]>, Vec<[u32; 3]>) = triangles
        .chunks(4)
        .map(|c| ([c[0], c[1]], [c[2], c[3]]))
        .fold((Vec::new(), Vec::new()), |(mut w, mut k), (a, b)| {
            w.extend(a);
            k.extend(b);
            (w, k)
        });
    let first = nodes.len() as u32;
    nodes.extend([[10.0, 0.0, 0.0], [11.0, 0.0, 0.0], [12.0, 0.0, 0.0]]);
    let mut all = wall.clone();
    all.extend(&caps);
    all.push([first, first + 1, first + 2]);
    let shading = crease_shading_by_face(
        &nodes,
        &all,
        &[wall.len() as u32, caps.len() as u32, 1],
        CREASE_DEGREES,
    );
    assert_eq!(
        shading.face_triangles,
        vec![wall.len() as u32, caps.len() as u32, 0]
    );
    // The wall is smooth: each of its nodes once, its normal radial.
    let wall_vertices: Vec<u32> = shading.triangles[..wall.len()]
        .iter()
        .flatten()
        .copied()
        .collect();
    for &v in &wall_vertices {
        let p = nodes[shading.sources[v as usize] as usize];
        assert!(close(
            shading.normals[v as usize],
            [p[0] / 5.0, p[1] / 5.0, 0.0]
        ));
    }
    let mut distinct = wall_vertices;
    distinct.sort_unstable();
    distinct.dedup();
    assert_eq!(distinct.len(), 64);
    // The sliver's nodes are not drawn.
    assert!(shading.sources.iter().all(|&s| s < first));
}

#[test]
fn faces_without_counts_are_one_face_and_bad_indices_are_left_out() {
    let (nodes, mut triangles) = shared_box();
    triangles.push([0, 1, 99]);
    let shading = crease_shading_by_face(&nodes, &triangles, &[], CREASE_DEGREES);
    assert_eq!(shading.face_triangles, vec![12]);
    assert_eq!(shading.sources.len(), 24);
    // As crease_shading of the whole mesh.
    let whole = crease_shading(&nodes, &triangles, CREASE_DEGREES);
    assert_eq!(shading.normals.len(), whole.normals.len());
}
