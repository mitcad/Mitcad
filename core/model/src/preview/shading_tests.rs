// SPDX-License-Identifier: MIT
//! Mesh bodies in the headless pictures shaded with their sharp edges kept
//! (mitcad#2852, `crease_shaded`).

use super::crease_shaded;
use crate::exchange::FaceMeshes;
use mitcad_vec3::{Vec3, cross, sub, unit};

fn close(a: Vec3, b: Vec3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

/// A box of 10 x 20 x 3 as a mesh body's one face has it: the eight
/// corners shared by all the triangles around them, each with the average
/// of their normals (as the kernel gives a face without a surface), and
/// texture coordinates per corner.
fn mesh_box() -> FaceMeshes {
    let vertices = vec![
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
    // The averaged normals: each corner's points out along the diagonal.
    let normals = vertices
        .iter()
        .map(|&[x, y, z]| {
            let s = 1.0 / 3f64.sqrt();
            [
                if x > 0.0 { s } else { -s },
                if y > 0.0 { s } else { -s },
                if z > 0.0 { s } else { -s },
            ]
        })
        .collect();
    let uvs = vertices
        .iter()
        .map(|&[x, y, _]| [x / 10.0, y / 20.0])
        .collect();
    FaceMeshes {
        vertices,
        normals,
        face_triangles: vec![triangles.len() as u32],
        triangles,
        uvs,
    }
}

fn facet(mesh: &FaceMeshes, t: [u32; 3]) -> Vec3 {
    let [a, b, c] = t.map(|i| mesh.vertices[i as usize]);
    unit(cross(sub(b, a), sub(c, a))).unwrap()
}

#[test]
fn a_mesh_body_is_drawn_with_its_hard_edges_and_flat_faces() {
    let source = mesh_box();
    let drawn = crease_shaded(source.clone());
    assert_eq!(drawn.face_triangles, vec![12]);
    assert_eq!(drawn.triangles.len(), 12);
    // Each corner drawn once per side meeting there.
    assert_eq!(drawn.vertices.len(), 24);
    assert_eq!(drawn.normals.len(), 24);
    assert_eq!(drawn.uvs.len(), 24);
    for (t, (shaded, original)) in drawn.triangles.iter().zip(&source.triangles).enumerate() {
        // Its vertices where the file's nodes are, with the side's own
        // normal (none tilted towards the neighboring sides) and the
        // node's texture coordinates.
        let side = facet(&source, *original);
        assert_eq!(facet(&drawn, *shaded), side, "triangle {t}");
        for (&v, &node) in shaded.iter().zip(original) {
            assert_eq!(drawn.vertices[v as usize], source.vertices[node as usize]);
            assert!(
                close(drawn.normals[v as usize], side),
                "triangle {t}: {:?}",
                drawn.normals[v as usize]
            );
            assert_eq!(drawn.uvs[v as usize], source.uvs[node as usize]);
        }
    }
}

#[test]
fn a_mesh_body_leaves_out_its_triangles_without_area() {
    let mut source = mesh_box();
    // Three nodes on the bottom's front edge: no area.
    source.vertices.push([5.0, 0.0, 0.0]);
    source.normals.push([0.0, 0.0, -1.0]);
    source.uvs.push([0.5, 0.0]);
    source.triangles.push([0, 8, 1]);
    source.face_triangles = vec![13];
    let drawn = crease_shaded(source);
    assert_eq!(drawn.face_triangles, vec![12]);
    assert_eq!(drawn.triangles.len(), 12);
    assert!(!drawn.vertices.contains(&[5.0, 0.0, 0.0]));
}

#[test]
fn a_mesh_body_without_texture_coordinates_gets_none() {
    let mut source = mesh_box();
    source.uvs.clear();
    let drawn = crease_shaded(source);
    assert!(drawn.uvs.is_empty());
    assert_eq!(drawn.vertices.len(), 24);
}
