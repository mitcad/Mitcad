// SPDX-License-Identifier: MIT
//! Convert Mesh's Faceted solid (mitcad#1082): small synthetic meshes made
//! boundaries of planar faces, and the feature on the mock kernel (a new
//! solid body, the mesh body hidden in the same undo step with its Show
//! When condition kept, a failing conversion refused). The OCCT kernel's solid is checked by
//! `cli.mesh_convert_faceted` (`tools/cli/tests/mesh_convert_faceted.json`).

use serde_json::json;

use super::{DEFAULT_ANGLE, MAX_TRIANGLES, faceted_solid};
use crate::exchange::{BaseInput, ImportBody, TriangleMesh};
use crate::features::FeatureDef;
use crate::ids::{BodyUid, FeatureUid};
use crate::test_support::{block, def};
use crate::testing::{MockKernel, MockShape};
use crate::{Document, FeatureStatus};

/// The 12 triangles of the box from `min` to `max`, counter-clockwise seen
/// from outside, sharing its 8 corners.
fn cuboid(min: [f64; 3], max: [f64; 3]) -> TriangleMesh {
    let corner = |i: usize| -> [f64; 3] {
        std::array::from_fn(|axis| {
            if (i >> axis) & 1 == 1 {
                max[axis]
            } else {
                min[axis]
            }
        })
    };
    let quads: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    TriangleMesh {
        vertices: (0..8).map(corner).collect(),
        triangles: quads
            .iter()
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .collect(),
    }
}

/// The mesh with every triangle's corners its own vertices (a triangle
/// soup, as an STL file stores it), each corner of an odd triangle moved
/// by `shift`.
fn soup(mesh: &TriangleMesh, shift: [f64; 3]) -> TriangleMesh {
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for (t, tri) in mesh.triangles.iter().enumerate() {
        let first = vertices.len() as u32;
        for &v in tri {
            let p = mesh.vertices[v as usize];
            vertices.push(if t % 2 == 1 {
                [p[0] + shift[0], p[1] + shift[1], p[2] + shift[2]]
            } else {
                p
            });
        }
        triangles.push([first, first + 1, first + 2]);
    }
    TriangleMesh {
        vertices,
        triangles,
    }
}

/// A block 30 x 20 x 10 with a square hole 10 x 10 through it from the
/// bottom to the top: each cap four quads between the outline and the
/// hole, four outer walls and four walls of the hole (32 triangles).
fn block_with_hole() -> TriangleMesh {
    let outline = [[0.0, 0.0], [30.0, 0.0], [30.0, 20.0], [0.0, 20.0]];
    let hole = [[10.0, 5.0], [20.0, 5.0], [20.0, 15.0], [10.0, 15.0]];
    // Bottom: outline 0..4, hole 4..8; top: the same plus 8.
    let mut vertices = Vec::new();
    for z in [0.0, 10.0] {
        for p in outline.iter().chain(hole.iter()) {
            vertices.push([p[0], p[1], z]);
        }
    }
    let top = 8;
    let mut triangles = Vec::new();
    for k in 0..4u32 {
        let (o0, o1) = (k, (k + 1) % 4);
        let (i0, i1) = (4 + k, 4 + (k + 1) % 4);
        // Caps: counter-clockwise from above on top, turned over below.
        triangles.push([o0 + top, o1 + top, i1 + top]);
        triangles.push([o0 + top, i1 + top, i0 + top]);
        triangles.push([o0, i1, o1]);
        triangles.push([o0, i0, i1]);
        // The outer wall along o0 -> o1 and the hole's along i1 -> i0.
        triangles.push([o0, o1, o1 + top]);
        triangles.push([o0, o1 + top, o0 + top]);
        triangles.push([i1, i0, i0 + top]);
        triangles.push([i1, i0 + top, i1 + top]);
    }
    TriangleMesh {
        vertices,
        triangles,
    }
}

/// A cube of 12 triangles is a solid of 6 planar faces, 12 edges and 8
/// vertices: the diagonals of its sides are inside faces.
#[test]
fn a_cube_of_12_triangles_becomes_6_faces() {
    let cube = cuboid([0.0; 3], [10.0; 3]);
    assert_eq!(cube.triangles.len(), 12);
    let faceted = faceted_solid(&cube, 0.01, DEFAULT_ANGLE).unwrap();
    let b = &faceted.boundary;
    assert_eq!(b.faces.len(), 6);
    assert_eq!(b.surfaces.len(), 6);
    assert_eq!(b.edges.len(), 12);
    assert_eq!(b.vertices.len(), 8);
    assert_eq!(b.shells, vec![(0..6).collect::<Vec<_>>()]);
    assert_eq!(faceted.shells, 1);
    assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
    assert!((faceted.area - 600.0).abs() < 1e-9, "{}", faceted.area);
    b.check().unwrap();
    for face in &b.faces {
        assert_eq!(face.loops.len(), 1);
        assert_eq!(face.loops[0].len(), 4, "{face:?}");
    }
    // Every edge is used twice, once each way.
    let mut uses = vec![(0, 0); b.edges.len()];
    for (e, forward) in b.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
        if *forward {
            uses[*e].0 += 1;
        } else {
            uses[*e].1 += 1;
        }
    }
    assert!(uses.iter().all(|u| *u == (1, 1)), "{uses:?}");
}

/// Triangles that face inwards, or some of them the wrong way, are turned:
/// the volume comes out positive and the same.
#[test]
fn triangles_are_oriented_consistently_and_outwards() {
    let mut cube = cuboid([0.0; 3], [10.0; 3]);
    for tri in &mut cube.triangles {
        tri.swap(1, 2);
    }
    cube.triangles[3].swap(0, 1);
    let faceted = faceted_solid(&cube, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.boundary.faces.len(), 6);
    assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
}

/// A block with a through hole is one solid with the block's volume less
/// the hole's (to 1e-6 relative): its top and bottom are one face each
/// with two loops, the outline (larger) first.
#[test]
fn a_block_with_a_through_hole_is_one_solid() {
    let faceted = faceted_solid(&block_with_hole(), 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.shells, 1);
    let expected = 30.0 * 20.0 * 10.0 - 10.0 * 10.0 * 10.0;
    assert!(
        (faceted.volume - expected).abs() <= 1e-6 * expected,
        "{}",
        faceted.volume
    );
    let b = &faceted.boundary;
    b.check().unwrap();
    assert_eq!(b.faces.len(), 10);
    let holed: Vec<_> = b.faces.iter().filter(|f| f.loops.len() == 2).collect();
    assert_eq!(holed.len(), 2, "{:?}", b.faces);
    for face in holed {
        assert_eq!(face.loops[0].len(), 4);
        assert_eq!(face.loops[1].len(), 4);
        // The outline's edges are 30 and 20 long, the hole's 10.
        let longest = |l: &[(usize, bool)]| {
            l.iter()
                .map(|(e, _)| b.edges[*e].range[1])
                .fold(0.0, f64::max)
        };
        assert!((longest(&face.loops[0]) - 30.0).abs() < 1e-9);
        assert!((longest(&face.loops[1]) - 10.0).abs() < 1e-9);
    }
}

/// The meshes joined into one (their vertices apart, as an STL file of
/// several bodies has them).
fn joined(meshes: &[TriangleMesh]) -> TriangleMesh {
    let mut all = TriangleMesh::default();
    for mesh in meshes {
        let offset = all.vertices.len() as u32;
        all.vertices.extend(mesh.vertices.iter().copied());
        all.triangles
            .extend(mesh.triangles.iter().map(|t| t.map(|v| v + offset)));
    }
    all
}

/// A mesh with one triangle removed is refused as open, its open edges
/// counted (mitcad#3085: the message says the mesh is open); two cubes
/// that touch along an edge as not manifold, with that edge counted.
#[test]
fn open_and_non_manifold_meshes_are_refused_with_the_count() {
    let mut cube = cuboid([0.0; 3], [10.0; 3]);
    cube.triangles.remove(5);
    let error = faceted_solid(&cube, 0.01, DEFAULT_ANGLE).unwrap_err();
    assert!(error.contains("the mesh is open (it has holes)"), "{error}");
    assert!(error.contains("edges of one triangle only: 3"), "{error}");
    assert!(!error.contains("manifold"), "{error}");

    let touching = joined(&[
        cuboid([0.0; 3], [10.0; 3]),
        cuboid([10.0, 10.0, 0.0], [20.0, 20.0, 10.0]),
    ]);
    let error = faceted_solid(&touching, 0.01, DEFAULT_ANGLE).unwrap_err();
    assert!(error.contains("the mesh is not manifold"), "{error}");
    assert!(
        error.contains("edges of more than two triangles: 1"),
        "{error}"
    );
    assert!(!error.contains("open"), "{error}");
}

/// A triangle written twice, the same way round or the other, is one
/// triangle (mitcad#3085): the cube converts as it is, the copies counted.
/// So does a whole cube written twice over a coarse weld.
#[test]
fn duplicate_triangles_are_left_out() {
    let mut cube = cuboid([0.0; 3], [10.0; 3]);
    let same = cube.triangles[0];
    let turned = [
        cube.triangles[7][0],
        cube.triangles[7][2],
        cube.triangles[7][1],
    ];
    cube.triangles.push(same);
    cube.triangles.push(turned);
    let faceted = faceted_solid(&cube, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.duplicates, 2);
    assert_eq!(faceted.walls, 0);
    assert_eq!(faceted.boundary.faces.len(), 6);
    assert_eq!(faceted.shells, 1);
    assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
    faceted.boundary.check().unwrap();

    let twice = joined(&[cuboid([0.0; 3], [10.0; 3]), cuboid([0.0; 3], [10.0; 3])]);
    let faceted = faceted_solid(&soup(&twice, [0.0; 3]), 0.1, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.duplicates, 12);
    assert_eq!(faceted.boundary.faces.len(), 6);
    assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
}

/// Two cubes side by side whose shared side is in the mesh twice, once
/// each way round (two bodies touching, written to one file): the doubled
/// side is a wall of no thickness and leaves, and the two are one solid of
/// both volumes (mitcad#3085).
#[test]
fn a_wall_of_no_thickness_between_two_parts_is_left_out() {
    let pair = joined(&[
        cuboid([0.0; 3], [10.0; 3]),
        cuboid([10.0, 0.0, 0.0], [20.0, 10.0, 10.0]),
    ]);
    let faceted = faceted_solid(&pair, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.duplicates, 2, "the shared side's two triangles");
    assert_eq!(faceted.walls, 2);
    assert_eq!(faceted.shells, 1);
    assert!((faceted.volume - 2000.0).abs() < 1e-9, "{}", faceted.volume);
    // The two cubes' bottoms, tops, fronts and backs merge: a box.
    assert_eq!(faceted.boundary.faces.len(), 6);
    faceted.boundary.check().unwrap();
}

/// A corner on its triangle's opposite edge (a sliver of no area that
/// closes a T-junction): the sliver leaves and its neighbour across that
/// edge is split at the corner; the cube keeps its 6 faces, 12 edges and 8
/// corners (mitcad#3085).
#[test]
fn slivers_leave_and_their_neighbours_are_split() {
    let mut cube = cuboid([0.0; 3], [10.0; 3]);
    // The top's edge from corner 4 to corner 5 split at its middle on the
    // top only; the side below keeps the whole edge.
    let middle = cube.vertices.len() as u32;
    cube.vertices.push([5.0, 0.0, 10.0]);
    assert_eq!(cube.triangles[2], [4, 5, 7]);
    cube.triangles[2] = [4, middle, 7];
    cube.triangles.push([middle, 5, 7]);
    cube.triangles.push([middle, 4, 5]);
    let faceted = faceted_solid(&cube, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.slivers, 1);
    assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
    let b = &faceted.boundary;
    b.check().unwrap();
    assert_eq!(b.faces.len(), 6);
    assert_eq!(b.edges.len(), 12);
    assert_eq!(b.vertices.len(), 8);
    assert!((faceted.area - 600.0).abs() < 1e-9, "{}", faceted.area);
}

/// Vertices 0.005 mm apart are welded at 0.01 mm: a triangle soup of the
/// cube whose odd triangles are 0.005 off becomes the cube; at 0.001 mm
/// they stay apart and every edge is open.
#[test]
fn vertices_within_the_tolerance_are_welded() {
    let cube = soup(&cuboid([0.0; 3], [10.0; 3]), [0.005, 0.0, 0.0]);
    assert_eq!(cube.vertices.len(), 36);
    let faceted = faceted_solid(&cube, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.boundary.vertices.len(), 8);
    assert_eq!(faceted.welded, 28);
    assert_eq!(faceted.boundary.faces.len(), 6);
    assert!((faceted.volume - 1000.0).abs() < 1.0, "{}", faceted.volume);

    let error = faceted_solid(&cube, 0.001, DEFAULT_ANGLE).unwrap_err();
    assert!(error.contains("the mesh is open"), "{error}");
}

/// The cube from 0 to 10 whose top is triangulated over its four corners
/// (vertices 4 to 7) and `cluster`'s points on it (vertices 8 on), as
/// `top` lists, every edge on two triangles.
fn cube_with_cluster(cluster: &[[f64; 2]], top: &[[u32; 3]]) -> TriangleMesh {
    let mut mesh = cuboid([0.0; 3], [10.0; 3]);
    mesh.triangles.retain(|t| !t.iter().all(|&v| v >= 4));
    assert_eq!(mesh.triangles.len(), 10);
    mesh.vertices
        .extend(cluster.iter().map(|p| [p[0], p[1], 10.0]));
    mesh.triangles.extend_from_slice(top);
    mesh
}

/// Close corners of a fine tessellation (mitcad#3339): on the cube's top
/// two corners 0.0071 mm apart that no edge joins, both on edges to the
/// corner at (10, 0, 10). Welding every vertex within 0.01 mm into the
/// nearest one kept before it joins the two and puts that edge on four
/// triangles: the mesh, closed as it is, would be refused as not
/// manifold. It keeps its topology instead: no edge is short enough to
/// collapse, nothing is welded, and the cube converts with 6 faces.
#[test]
fn a_closed_mesh_keeps_its_topology_where_close_corners_are_not_joined() {
    let cube = cube_with_cluster(
        &[[5.001, 4.996], [5.002, 5.003], [4.994, 5.01]],
        &[
            [4, 5, 8],
            [5, 7, 9],
            [5, 6, 8],
            [8, 6, 4],
            [6, 5, 10],
            [7, 6, 10],
            [9, 7, 10],
            [10, 5, 9],
        ],
    );
    let faceted = faceted_solid(&cube, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.welded, 0);
    assert_eq!(faceted.duplicates, 0);
    assert_eq!(faceted.walls, 0);
    assert_eq!(faceted.shells, 1);
    assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
    assert!((faceted.area - 600.0).abs() < 1e-9, "{}", faceted.area);
    let b = &faceted.boundary;
    b.check().unwrap();
    assert_eq!(b.faces.len(), 6);
    assert_eq!(b.edges.len(), 12);
    assert_eq!(b.vertices.len(), 8);
}

/// The cube with seven corners within 0.025 mm of each other on its top,
/// four of the edges between them to collapse at 0.01 mm.
fn cube_with_short_edges() -> TriangleMesh {
    let cluster = [
        [5.008, 5.009],
        [4.995, 4.988],
        [4.994, 4.995],
        [4.999, 5.001],
        [5.0, 5.012],
        [5.004, 4.988],
        [4.993, 5.006],
    ];
    let top = [
        [5, 7, 8],
        [4, 9, 10],
        [7, 6, 12],
        [8, 7, 12],
        [11, 8, 12],
        [4, 5, 13],
        [9, 4, 13],
        [11, 5, 8],
        [5, 11, 13],
        [9, 12, 10],
        [11, 9, 13],
        [6, 4, 14],
        [12, 4, 10],
        [12, 6, 14],
        [12, 9, 11],
        [4, 12, 14],
    ];
    cube_with_cluster(&cluster, &top)
}

/// A cluster of seven corners within 0.025 mm of each other on the cube's
/// top (mitcad#3339): the nearest-vertex weld at 0.01 mm leaves an edge on
/// more than two triangles. The closed mesh keeps its topology: four of
/// its edges no longer than 0.01 mm collapse (each vertex moves at most
/// that far), the others stay, and the cube converts with 6 faces and its
/// volume. With a triangle of the bottom gone the mesh is open, and is
/// refused as before with the weld's counts.
#[test]
fn short_edges_of_a_closed_mesh_collapse_and_an_open_one_is_refused() {
    let cube = cube_with_short_edges();
    let faceted = faceted_solid(&cube, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.welded, 4);
    assert_eq!(faceted.duplicates, 0);
    assert_eq!(faceted.walls, 0);
    assert_eq!(faceted.shells, 1);
    assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
    let b = &faceted.boundary;
    b.check().unwrap();
    assert_eq!(b.faces.len(), 6);
    assert_eq!(b.edges.len(), 12);
    assert_eq!(b.vertices.len(), 8);

    // Open: the bottom's first triangle out.
    let mut open = cube.clone();
    assert_eq!(open.triangles[0], [0, 2, 3]);
    open.triangles.remove(0);
    let error = faceted_solid(&open, 0.01, DEFAULT_ANGLE).unwrap_err();
    assert!(error.contains("the mesh is open (it has holes)"), "{error}");
    assert!(error.contains("edges of one triangle only: 3"), "{error}");
}

/// Neighbouring triangles merge within the angle and stay apart beyond it;
/// a corner off the first triangle's plane by more than the tolerance
/// keeps them apart too.
#[test]
fn neighbours_merge_within_the_angle_and_the_tolerance() {
    // The cube's top corner at x = y = 10 (vertex 7) raised 0.05 mm: the
    // two triangles of the top (both have it) lie 0.405 degrees apart and
    // the far corner of either 0.05 mm off the other's plane; the sides
    // through it stay planar.
    let mut cube = cuboid([0.0; 3], [10.0; 3]);
    cube.vertices[7][2] += 0.05;
    let merged = faceted_solid(&cube, 0.1, DEFAULT_ANGLE).unwrap();
    assert_eq!(merged.boundary.faces.len(), 6);
    let apart = faceted_solid(&cube, 0.1, 0.1_f64.to_radians()).unwrap();
    assert_eq!(apart.boundary.faces.len(), 7, "the top split");
    let tight = faceted_solid(&cube, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(tight.boundary.faces.len(), 7, "the top split");
    tight.boundary.check().unwrap();
}

/// The signed volume of a boundary's shell: its planar faces' outer loops
/// (each a convex polygon here) as fans.
fn shell_volume(b: &crate::boundary::BoundaryBody, shell: usize) -> f64 {
    let mut volume = 0.0;
    for &f in &b.shells[shell] {
        let corners: Vec<[f64; 3]> = b.faces[f].loops[0]
            .iter()
            .map(|&(e, forward)| {
                let edge = &b.edges[e];
                b.vertices[edge.vertices[usize::from(!forward)]]
            })
            .collect();
        for k in 1..corners.len() - 1 {
            let [a, p, q] = [corners[0], corners[k], corners[k + 1]];
            volume += (a[0] * (p[1] * q[2] - p[2] * q[1]) - a[1] * (p[0] * q[2] - p[2] * q[0])
                + a[2] * (p[0] * q[1] - p[1] * q[0]))
                / 6.0;
        }
    }
    volume
}

/// Two cubes apart are two shells (two solids). A cube inside another is
/// a cavity of it (mitcad#3085), whichever way its triangles faced: one
/// solid of the outer cube less the inner one, the inner shell's faces
/// facing into the cavity; a cube inside that cavity is a solid again.
#[test]
fn shells_apart_convert_and_nested_shells_are_cavities() {
    let two = joined(&[
        cuboid([0.0; 3], [10.0; 3]),
        cuboid([20.0, 0.0, 0.0], [30.0, 10.0, 10.0]),
    ]);
    let faceted = faceted_solid(&two, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.shells, 2);
    assert_eq!(faceted.cavities, 0);
    assert_eq!(faceted.boundary.shells.len(), 2);
    assert!(faceted.boundary.cavities.is_empty());
    assert!((faceted.volume - 2000.0).abs() < 1e-9);

    let mut inward = cuboid([2.0; 3], [8.0; 3]);
    for tri in &mut inward.triangles {
        tri.swap(1, 2);
    }
    for inner in [cuboid([2.0; 3], [8.0; 3]), inward] {
        let nested = joined(&[cuboid([0.0; 3], [10.0; 3]), inner]);
        let faceted = faceted_solid(&nested, 0.01, DEFAULT_ANGLE).unwrap();
        assert_eq!(faceted.shells, 2);
        assert_eq!(faceted.cavities, 1);
        let b = &faceted.boundary;
        b.check().unwrap();
        assert_eq!(b.cavities, vec![[1, 0]]);
        assert_eq!(b.faces.len(), 12);
        assert!((faceted.volume - 784.0).abs() < 1e-9, "{}", faceted.volume);
        assert!((shell_volume(b, 0) - 1000.0).abs() < 1e-9);
        assert!(
            (shell_volume(b, 1) + 216.0).abs() < 1e-9,
            "faces into the cavity"
        );
    }

    // An island in the cavity: a solid of its own.
    let island = joined(&[
        cuboid([0.0; 3], [10.0; 3]),
        cuboid([2.0; 3], [8.0; 3]),
        cuboid([4.0; 3], [6.0; 3]),
    ]);
    let faceted = faceted_solid(&island, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.shells, 3);
    assert_eq!(faceted.boundary.cavities, vec![[1, 0]]);
    assert!((faceted.volume - 792.0).abs() < 1e-9, "{}", faceted.volume);
    assert!((shell_volume(&faceted.boundary, 2) - 8.0).abs() < 1e-9);

    // A cavity list the boundary cannot have is refused by its check.
    let mut wrong = faceted.boundary.clone();
    wrong.cavities = vec![[1, 1]];
    assert!(wrong.check().is_err());
    wrong.cavities = vec![[1, 0], [0, 2]];
    assert!(wrong.check().is_err());
}

/// Shells that cross each other (a corner of one inside the other, the
/// rest outside) are refused in words.
#[test]
fn crossing_shells_are_refused() {
    let crossing = joined(&[cuboid([0.0; 3], [10.0; 3]), cuboid([5.0; 3], [15.0; 3])]);
    let error = faceted_solid(&crossing, 0.01, DEFAULT_ANGLE).unwrap_err();
    assert!(
        error.contains("shells of the mesh cross each other"),
        "{error}"
    );
}

/// A mesh over the triangle limit is refused with its count before
/// anything else is done.
#[test]
fn a_mesh_over_the_limit_is_refused_with_its_count() {
    let mesh = TriangleMesh {
        vertices: vec![[0.0; 3]; 3],
        triangles: vec![[0, 1, 2]; MAX_TRIANGLES + 1],
    };
    let error = faceted_solid(&mesh, 0.01, DEFAULT_ANGLE).unwrap_err();
    assert!(
        error.contains(&format!("{} triangles", MAX_TRIANGLES + 1)),
        "{error}"
    );
    assert!(
        error.contains(&format!("at most {MAX_TRIANGLES}")),
        "{error}"
    );
}

/// A Convert Mesh feature's definition as it is written, its values as
/// numbers (a parameter id is not written by itself).
fn written(doc: &Document<MockKernel>, uid: FeatureUid) -> serde_json::Value {
    let FeatureDef::MeshConvert(convert) = &doc.feature(uid).unwrap().def else {
        panic!("{uid} is no mesh_convert");
    };
    let values = convert.map_params(&mut |_, _| Ok::<f64, ()>(0.0)).unwrap();
    serde_json::to_value(&values).unwrap()
}

/// Block (F2.b0) and a mesh body (F3.b0 from the base feature "scan"; the
/// mock kernel's mesh of it is its box, 10 mm each way: 12 triangles).
fn block_and_mesh() -> (Document<MockKernel>, BodyUid) {
    let mut b = block();
    let imported = b
        .doc
        .add_base_feature(BaseInput {
            name: Some("scan".to_owned()),
            ..BaseInput::new(vec![ImportBody {
                name: Some("Scan".to_owned()),
                color: None,
                shape: MockShape::imported("mesh", 1),
                face_colors: Vec::new(),
            }])
        })
        .unwrap();
    let mesh = imported.bodies[0].uid;
    assert_eq!(mesh.to_string(), "F3.b0");
    (b.doc, mesh)
}

/// Faceted solid makes a new solid body of the mesh body's 12 triangles: 6
/// faces named after the feature; the mesh body stays, hidden in the same
/// undo step, and comes back shown with Undo.
#[test]
fn faceted_solid_adds_a_solid_body_and_hides_the_mesh() {
    let (mut doc, mesh) = block_and_mesh();
    let before = doc.body_shape(mesh).unwrap().clone();
    let uid = doc
        .add_feature(
            &def(
                json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.01,
                        "mode": "faceted", "angle": "0.5 deg"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(uid.to_string(), "F4");
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    assert_eq!(doc.feature(uid).unwrap().name, "ConvertMesh1");
    let solid = BodyUid::new(uid, 0);
    let shape = doc.body_shape(solid).unwrap();
    let names: Vec<String> = shape.faces.iter().map(ToString::to_string).collect();
    assert_eq!(names.len(), 6, "{names:?}");
    assert!(names.contains(&"F4:import(0)".to_owned()), "{names:?}");
    assert!(names.contains(&"F4:import(5)".to_owned()), "{names:?}");
    // The kernel's boundary body, adopted under the feature's face names.
    assert!(
        shape.history.starts_with("import(F4:0..6,boundary"),
        "{}",
        shape.history
    );
    assert!(doc.kernel().count("boundary_body") >= 1);
    // The mesh body is as it was, and hidden.
    assert_eq!(doc.body_shape(mesh), Some(&before));
    assert!(!doc.body_attributes(mesh).visible);
    assert!(doc.body_attributes(solid).visible);
    // The definition keeps its mode and angle.
    let saved = written(&doc, uid);
    assert_eq!(saved["mode"], "faceted", "{saved}");
    assert!(saved.get("angle").is_some(), "{saved}");

    // One undo step: the feature and the hiding go together.
    assert_eq!(doc.undo().as_deref(), Some("Add ConvertMesh1"));
    assert!(doc.feature(uid).is_none());
    assert!(doc.body_attributes(mesh).visible);
}

/// A mesh body shown by a condition (mitcad#809) keeps it through the
/// conversion (mitcad#1157): hidden while the conversion replaces it,
/// whatever the condition gives, with a warning saying why; deleting the
/// feature lets the body follow the condition again.
#[test]
fn faceted_solid_keeps_the_mesh_bodys_show_when_condition() {
    let (mut doc, mesh) = block_and_mesh();
    doc.add_parameter_expression("Variant", "'Full'", None, "")
        .unwrap();
    doc.bind_body_visible(mesh, "Variant == 'Full'").unwrap();
    let condition = doc.body_attributes(mesh).visible_when.clone();
    assert!(condition.is_some());
    assert!(doc.body_attributes(mesh).visible);

    let uid = doc
        .add_feature(
            &def(
                json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.01,
                        "mode": "faceted"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    // Hidden, the condition unchanged.
    assert!(!doc.body_attributes(mesh).visible);
    assert_eq!(doc.body_attributes(mesh).visible_when, condition);
    let warnings = doc.state().body_binding_warnings(mesh);
    assert_eq!(
        warnings,
        ["show when: not followed while ConvertMesh1 replaces this mesh body"],
    );
    // The condition does not show it while the conversion is there.
    doc.set_parameter_expression("Variant", "'Bare'", None)
        .unwrap();
    assert!(!doc.body_attributes(mesh).visible);
    doc.set_parameter_expression("Variant", "'Full'", None)
        .unwrap();
    assert!(!doc.body_attributes(mesh).visible);
    assert_eq!(doc.body_attributes(mesh).visible_when, condition);

    // Deleting the feature: the body follows its condition again.
    doc.delete_feature(uid, false).unwrap();
    assert_eq!(doc.body_attributes(mesh).visible_when, condition);
    assert!(doc.body_attributes(mesh).visible);
    assert!(doc.state().body_binding_warnings(mesh).is_empty());
    doc.set_parameter_expression("Variant", "'Bare'", None)
        .unwrap();
    assert!(!doc.body_attributes(mesh).visible);
    doc.set_parameter_expression("Variant", "'Full'", None)
        .unwrap();
    assert!(doc.body_attributes(mesh).visible);
    assert_eq!(doc.body_attributes(mesh).visible_when, condition);
}

/// Without an angle the default 0.5 degrees is used; without a mode the
/// conversion is the analytic one (definitions saved before mitcad#1082).
#[test]
fn faceted_solid_defaults_and_the_analytic_mode_stay() {
    let (mut doc, mesh) = block_and_mesh();
    let uid = doc
        .add_feature(
            &def(
                json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.01,
                        "mode": "faceted"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    assert!(doc.body_shape(BodyUid::new(uid, 0)).is_some());
    doc.undo();
    let uid = doc
        .add_feature(
            &def(json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.05})),
            None,
        )
        .unwrap()
        .uid;
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    // In place, no new body, nothing hidden.
    assert!(doc.body_shape(BodyUid::new(uid, 0)).is_none());
    assert!(doc.body_attributes(mesh).visible);
    let saved = written(&doc, uid);
    assert!(saved.get("mode").is_none(), "{saved}");
}

/// A faceted conversion that fails is refused with the reason: nothing is
/// added and the body stays shown. Angles out of range and an angle
/// without the faceted mode are refused too.
#[test]
fn a_failing_faceted_solid_is_refused_and_changes_nothing() {
    let (mut doc, _) = block_and_mesh();
    let features = doc.features().count();
    let error = doc
        .add_feature(
            &def(
                json!({"type": "mesh_convert", "body": "F2.b0", "tolerance": 0.01,
                        "mode": "faceted"}),
            ),
            None,
        )
        .unwrap_err()
        .to_string();
    // A person reads no body uid; agents do (mitcad#1612).
    let read = crate::notice::FeatureError::from_text(&error);
    assert!(
        read.message
            .starts_with("ConvertMesh1: a body (from Extrude1) is not a mesh body"),
        "{error}"
    );
    assert!(
        read.agent_text()
            .contains("ConvertMesh1: body F2.b0 (from Extrude1) is not a mesh body"),
        "{error}"
    );
    assert_eq!(doc.features().count(), features);
    assert!(doc.body_attributes(BodyUid::new(FeatureUid(2), 0)).visible);
    assert!(
        doc.features()
            .all(|f| !matches!(doc.status(f.uid), Some(FeatureStatus::Failed(_))))
    );
    for angle in ["0 deg", "31 deg"] {
        let error = doc
            .add_feature(
                &def(
                    json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.01,
                            "mode": "faceted", "angle": angle}),
                ),
                None,
            )
            .unwrap_err()
            .to_string();
        assert!(error.contains("angle"), "{error}");
    }
    let error = doc
        .add_feature(
            &def(
                json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.01,
                        "angle": "1 deg"}),
            ),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("Faceted solid"), "{error}");
}

/// A faceted solid the geometry kernel's checker finds invalid is refused
/// with what it found in words, the most telling first, no names or ids
/// (mitcad#3085); one it finds valid is added.
#[test]
fn an_invalid_faceted_solid_is_refused_saying_why() {
    let (mut doc, _) = block_and_mesh();
    doc.kernel().validity_problems.replace(Some(vec![
        "face self_intersecting_wire".to_owned(),
        "edge free_edge".to_owned(),
        "shell not_closed".to_owned(),
    ]));
    let features = doc.features().count();
    let error = doc
        .add_feature(
            &def(
                json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.1,
                        "mode": "faceted"}),
            ),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(
            "the faceted solid is not valid (it is open: an edge is on one face only, a \
             face's boundary crosses itself); no geometry was converted"
        ),
        "{error}"
    );
    assert_eq!(doc.features().count(), features);

    // A new design: the document evaluates on kernels forked from its own,
    // which take the problems as they were when forked.
    let (mut doc, _) = block_and_mesh();
    doc.kernel().validity_problems.replace(Some(Vec::new()));
    let uid = doc
        .add_feature(
            &def(
                json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.1,
                        "mode": "faceted"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
}

/// The checker's problems in words: each phrase once, in its order; a
/// wire that is not closed is a broken loop, not an open solid; a problem
/// no phrase says is said as a fault the checker does not name.
#[test]
fn validity_problems_are_said_in_words() {
    use super::validity::problems_in_words;
    let words = |keys: &[&str]| {
        problems_in_words(&keys.iter().map(|k| (*k).to_owned()).collect::<Vec<_>>())
    };
    assert_eq!(
        words(&["wire not_closed"]),
        "a face's boundary loop is broken"
    );
    assert_eq!(
        words(&[
            "edge invalid_curve_on_surface",
            "edge invalid_same_parameter_flag"
        ]),
        "an edge does not lie on its faces within the geometry kernel's tolerance"
    );
    assert_eq!(
        words(&["solid invalid_imbrication_of_shells", "face something_new"]),
        "a cavity does not lie inside its solid, the geometry kernel's checker found a fault \
         it does not name"
    );
    for text in [
        words(&["shape check_fail"]),
        words(&["vertex invalid_point_on_curve", "face bad_orientation"]),
    ] {
        assert!(!text.contains('_'), "{text}");
    }
}

/// Planar faces that do not build a closed solid are refused saying why in
/// words (mitcad#3166): what the geometry kernel's checker finds in what
/// was built, then what its builder could not build, each once; the
/// builder's note, which numbers faces and edges, is the agents' detail
/// only. Nothing is added.
#[test]
fn faces_that_do_not_close_are_refused_in_words() {
    let (mut doc, _) = block_and_mesh();
    doc.kernel().boundary_left_out.replace(Some((
        3,
        vec![
            "face 12: none of its loops could be built".to_owned(),
            "edge 40: OCCT: BRep_API: command not done".to_owned(),
            "edge 41: OCCT: BRep_API: command not done".to_owned(),
            "taken in 0.1 s, built in 0.2 s, healed in 0.3 s".to_owned(),
        ],
    )));
    doc.kernel()
        .validity_problems
        .replace(Some(vec!["edge free_edge".to_owned()]));
    let features = doc.features().count();
    let error = doc
        .add_feature(
            &def(
                json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.1,
                        "mode": "faceted"}),
            ),
            None,
        )
        .unwrap_err()
        .to_string();
    let read = crate::notice::FeatureError::from_text(&error);
    assert_eq!(
        read.message,
        "ConvertMesh1: the 6 planar faces of the mesh do not build a closed solid (3 left out; \
         it is open: an edge is on one face only; no boundary loop of a face could be built; an \
         edge could not be built); no geometry was converted",
        "{error}"
    );
    for id in ["12", "40", "41", "OCCT", "BRep_API", "taken in"] {
        assert!(!read.message.contains(id), "{id}: {}", read.message);
    }
    // Agents read the builder's first note.
    assert!(
        read.agent_text().contains(
            "no geometry was converted (the geometry kernel's first note: face 12: none of \
             its loops could be built)"
        ),
        "{error}"
    );
    assert_eq!(doc.features().count(), features);

    // Without notes or problems in words: what was left out only, no note.
    let (mut doc, _) = block_and_mesh();
    doc.kernel()
        .boundary_left_out
        .replace(Some((1, vec!["check: face 3 free_edge".to_owned()])));
    let error = doc
        .add_feature(
            &def(
                json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.1,
                        "mode": "faceted"}),
            ),
            None,
        )
        .unwrap_err()
        .to_string();
    let read = crate::notice::FeatureError::from_text(&error);
    assert_eq!(
        read.message,
        "ConvertMesh1: the 6 planar faces of the mesh do not build a closed solid (1 left out); \
         no geometry was converted",
        "{error}"
    );
    assert!(
        read.agent_text().contains("check: face 3 free_edge"),
        "{error}"
    );
}

/// The builder's notes in words: each phrase once, the most telling first,
/// no numbers; notes about no part left out say nothing.
#[test]
fn builder_notes_are_said_in_words() {
    use super::validity::notes_in_words;
    let words =
        |notes: &[&str]| notes_in_words(&notes.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>());
    assert_eq!(
        words(&[
            "surface 7: OCCT failure",
            "curve 3: OCCT failure",
            "face 2 has edges that could not be built",
            "face 9: point loop not at a cone apex or a pole",
            "surface 8: OCCT failure",
        ]),
        [
            "a face could not be built",
            "a face lost edges that could not be built",
            "the line of an edge could not be built",
            "the plane of a face could not be built",
        ]
    );
    assert!(
        words(&[
            "kept 6 faces healed (not: 0 split or removed)",
            "healed as a whole: no solid with the faces shared",
            "stored approximation of surface 4: no stored surface",
            "check: shell not_closed",
            "faces 2",
        ])
        .is_empty()
    );
}

/// Four corners near one line make a sliver either way round (mitcad#3476):
/// the sliver is not split, since that would make another, and the two
/// triangles stay as they are. Splitting them back and forth once
/// took the whole budget on one such pair of a printed part's mesh (three
/// times its triangle count), so that no other sliver of it left.
#[test]
fn four_corners_near_one_line_are_not_split_back_and_forth() {
    // a, b and c (0.004 mm off a-b), x beyond b (0.004 mm off the other
    // side): a-b-c a sliver at 0.01 mm, split it becomes c-a-x and b-c-x,
    // both slivers too (b only 0.0007 mm off c-x), and b-c-x split again is
    // a-b-c again.
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.3, 0.004, 0.0],
        [1.5, -0.004, 0.0],
    ];
    let mut triangles = [[0, 1, 2], [1, 0, 3]];
    let removed =
        super::faceted::remove_slivers(&points, &mut triangles, 0.01, DEFAULT_ANGLE.cos());
    assert_eq!(removed, 0);
    assert_eq!(triangles, [[0, 1, 2], [1, 0, 3]]);
}

/// A straight edge along a run of mesh edges that would cross another edge
/// of its face is found (mitcad#3476, where it made faces' boundaries cross
/// themselves at a weld of 0.1 mm): a face of z = 0 whose front runs from
/// (0, 0) through (5, -0.08) to (10, 0), its middle within 0.1 mm of the
/// straight line between its ends, and a slot from the back reaching down
/// to y = -0.01 between x = 4.9 and 5.1, beyond that line. Straight, the
/// front crosses both sides of the slot; as its two mesh edges it crosses
/// nothing.
#[test]
fn a_straight_edge_that_would_cross_its_face_is_found() {
    use super::faceted::{crossing_pieces, half_key};
    let points = [
        [0.0, 0.0, 0.0],
        [5.0, -0.08, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [5.1, 10.0, 0.0],
        [5.1, -0.01, 0.0],
        [4.9, -0.01, 0.0],
        [4.9, 10.0, 0.0],
        [0.0, 10.0, 0.0],
    ];
    // The face's loop of mesh edges, counter-clockwise.
    let loop_edges: Vec<(u32, u32)> = (0..9).map(|k| (k, (k + 1) % 9)).collect();
    // The front one run of two mesh edges, every other edge a run of its own.
    let mut runs: Vec<(Vec<u32>, bool)> = vec![(vec![0, 1, 2], false)];
    runs.extend((2..9).map(|k| (vec![k, (k + 1) % 9], false)));
    let mut along = std::collections::HashMap::new();
    for (r, (run, _)) in runs.iter().enumerate() {
        for k in 0..run.len() - 1 {
            along.insert(half_key(run[k], run[k + 1]), (r, k));
            along.insert(half_key(run[k + 1], run[k]), (r, k));
        }
    }
    let face_loops = vec![vec![(0..9).collect::<Vec<usize>>()]];
    let planes = [[[0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]];
    let mut pieces: Vec<Vec<(usize, usize)>> = vec![vec![(0, 1)]; runs.len()];
    pieces[0] = vec![(0, 2)];
    let crossing = crossing_pieces(&points, &runs, &pieces, &along, &face_loops, &planes, |h| {
        loop_edges[h]
    });
    assert_eq!(crossing.into_iter().collect::<Vec<_>>(), [(0, 0)]);
    pieces[0] = vec![(0, 1), (1, 2)];
    let crossing = crossing_pieces(&points, &runs, &pieces, &along, &face_loops, &planes, |h| {
        loop_edges[h]
    });
    assert!(crossing.is_empty(), "{crossing:?}");
}

/// A sliver's two sides made straight edges on one line (mitcad#3476, where
/// the kernel found such a face's boundary crossing itself and its solid
/// invalid): a face of one triangle a-c-b, c 0.00001 mm off a-b, whose
/// sides a-c and c-b are one run (to another face) and b-a another. Made
/// one straight edge, the run would leave a loop of two edges between the
/// same two corners; it is found and goes back to its two mesh edges.
#[test]
fn a_loop_left_with_two_edges_is_found() {
    use super::faceted::{crossing_pieces, half_key};
    let points = [[0.0, 0.0, 0.0], [1.0, 0.00001, 0.0], [2.0, 0.0, 0.0]];
    // The face's loop: a (0) to c (1) to b (2), and back to a.
    let loop_edges: Vec<(u32, u32)> = vec![(0, 1), (1, 2), (2, 0)];
    let runs: Vec<(Vec<u32>, bool)> = vec![(vec![0, 1, 2], false), (vec![2, 0], false)];
    let mut along = std::collections::HashMap::new();
    for (r, (run, _)) in runs.iter().enumerate() {
        for k in 0..run.len() - 1 {
            along.insert(half_key(run[k], run[k + 1]), (r, k));
            along.insert(half_key(run[k + 1], run[k]), (r, k));
        }
    }
    let face_loops = vec![vec![vec![0, 1, 2]]];
    let planes = [[[0.0, 0.0, -1.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]];
    let straight = vec![vec![(0, 2)], vec![(0, 1)]];
    let found = crossing_pieces(
        &points,
        &runs,
        &straight,
        &along,
        &face_loops,
        &planes,
        |h| loop_edges[h],
    );
    assert_eq!(found.into_iter().collect::<Vec<_>>(), [(0, 0)]);
    let apart = vec![vec![(0, 1), (1, 2)], vec![(0, 1)]];
    let found = crossing_pieces(&points, &runs, &apart, &along, &face_loops, &planes, |h| {
        loop_edges[h]
    });
    assert!(found.is_empty(), "{found:?}");
}

/// A face's plane lies midway between its corners (mitcad#3476): a 40 by
/// 10 mm block whose top steps up 0.008 mm over a 1 mm ramp (0.46 degrees)
/// is one top face at a weld of 0.01 mm. The triangles' mean normal through
/// the largest triangle's corner left both ends of the top 0.006 mm off its
/// plane; the plane midway leaves every corner within 0.004 mm of it.
#[test]
fn a_face_s_plane_lies_midway_between_its_corners() {
    let mesh = TriangleMesh {
        vertices: vec![
            // The bottom.
            [0.0, 0.0, 0.0],
            [40.0, 0.0, 0.0],
            [40.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            // The top's front (y = 0), low up to x = 9, high from x = 10.
            [0.0, 0.0, 1.0],
            [9.0, 0.0, 1.0],
            [10.0, 0.0, 1.008],
            [40.0, 0.0, 1.008],
            // Its back (y = 10).
            [0.0, 10.0, 1.0],
            [9.0, 10.0, 1.0],
            [10.0, 10.0, 1.008],
            [40.0, 10.0, 1.008],
        ],
        triangles: vec![
            // The bottom.
            [0, 2, 1],
            [0, 3, 2],
            // The top: the low strip, the ramp, the high strip.
            [4, 5, 9],
            [4, 9, 8],
            [5, 6, 10],
            [5, 10, 9],
            [6, 7, 11],
            [6, 11, 10],
            // The front and the back, fans of their bottom corners.
            [0, 1, 7],
            [0, 7, 6],
            [0, 6, 5],
            [0, 5, 4],
            [3, 8, 9],
            [3, 9, 10],
            [3, 10, 11],
            [3, 11, 2],
            // The ends.
            [0, 4, 8],
            [0, 8, 3],
            [1, 2, 11],
            [1, 11, 7],
        ],
    };
    let faceted = faceted_solid(&mesh, 0.01, DEFAULT_ANGLE).unwrap();
    let b = &faceted.boundary;
    b.check().unwrap();
    assert_eq!(b.faces.len(), 6);
    let mut tops = 0;
    for face in &b.faces {
        let crate::boundary::BoundarySurface::Plane { origin, normal, .. } =
            &b.surfaces[face.surface]
        else {
            panic!("a face that is not planar");
        };
        if normal[2] < 0.99 {
            continue;
        }
        tops += 1;
        for &(e, _) in face.loops.iter().flatten() {
            for v in b.edges[e].vertices {
                let p = b.vertices[v];
                let off: f64 = (0..3).map(|i| (p[i] - origin[i]) * normal[i]).sum();
                assert!(off.abs() <= 0.0045, "a corner {off} mm off the top's plane");
            }
        }
    }
    assert_eq!(tops, 1, "the top is one face");
}

/// Every face of a boundary as the geometry kernel's checker takes it
/// (mitcad#3845): in the face's plane no two of its edges cross or touch
/// other than at a corner they share, its first loop goes round
/// counter-clockwise seen from outside and every other loop clockwise.
fn assert_faces_unfolded(b: &crate::boundary::BoundaryBody) {
    use super::faceted::segments_cross;
    for (f, face) in b.faces.iter().enumerate() {
        let crate::boundary::BoundarySurface::Plane {
            origin,
            normal: n,
            u_dir: u,
        } = &b.surfaces[face.surface]
        else {
            panic!("face {f} is not planar");
        };
        let v = [
            n[1] * u[2] - n[2] * u[1],
            n[2] * u[0] - n[0] * u[2],
            n[0] * u[1] - n[1] * u[0],
        ];
        let flat = |corner: usize| -> [f64; 2] {
            let p = b.vertices[corner];
            let d = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
            [
                d[0] * u[0] + d[1] * u[1] + d[2] * u[2],
                d[0] * v[0] + d[1] * v[1] + d[2] * v[2],
            ]
        };
        let mut segments: Vec<[usize; 2]> = Vec::new();
        for (l, coedges) in face.loops.iter().enumerate() {
            let mut twice = 0.0;
            for &(e, forward) in coedges {
                let [s, t] = b.edges[e].vertices;
                let (s, t) = if forward { (s, t) } else { (t, s) };
                let (p, q) = (flat(s), flat(t));
                twice += p[0] * q[1] - q[0] * p[1];
                segments.push([s, t]);
            }
            if l == 0 {
                assert!(twice > 0.0, "face {f}: its outer loop goes round clockwise");
            } else {
                assert!(
                    twice < 0.0,
                    "face {f}: its loop {l} goes round counter-clockwise"
                );
            }
        }
        for (i, s) in segments.iter().enumerate() {
            for t in &segments[i + 1..] {
                if s.iter().any(|c| t.contains(c)) {
                    continue;
                }
                assert!(
                    !segments_cross([flat(s[0]), flat(s[1])], [flat(t[0]), flat(t[1])]),
                    "face {f}: edges {s:?} and {t:?} cross"
                );
            }
        }
    }
}

/// The cube from 0 to 10 whose top is triangulated around a triangle a-b-c
/// in its middle (vertices 8 to 10): a at (2, 5) and b at (8, 5), c at x
/// = 5 `off` mm below the line between them. Above it (`off` negative),
/// every triangle of the top faces up; below it, the triangle a-b-c faces
/// down, turned over against its three neighbours, which cover it in the
/// top's plane: as rounded coordinates (a 3MF file's six decimals, an STL
/// file's single precision) or a weld turn a sliver over.
fn cube_with_turned_triangle(off: f64) -> TriangleMesh {
    cube_with_cluster(
        &[[2.0, 5.0], [8.0, 5.0], [5.0, 5.0 - off]],
        &[
            [4, 5, 9],
            [4, 9, 8],
            [8, 9, 10],
            [4, 8, 6],
            [8, 10, 6],
            [10, 7, 6],
            [10, 9, 7],
            [9, 5, 7],
        ],
    )
}

/// A sliver turned over by a rounding of its corner (mitcad#3845: c
/// 0.000001 mm beyond a-b, as a mesh's coordinates rounded to six decimals
/// leave one) is left out at 0.01 mm like any other sliver: its neighbour
/// across a-b is split at c, and the top is one face again.
#[test]
fn a_sliver_turned_over_by_rounding_leaves() {
    let faceted = faceted_solid(&cube_with_turned_triangle(0.000001), 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.slivers, 1);
    assert_eq!(faceted.unfolded, 0);
    assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
    let b = &faceted.boundary;
    b.check().unwrap();
    assert_eq!(b.faces.len(), 6);
    assert_eq!(b.edges.len(), 12);
    assert_eq!(b.vertices.len(), 8);
    assert_faces_unfolded(b);
}

/// A triangle turned over against the top around it that the sliver step
/// leaves (mitcad#3845; here 0.002 mm across at a weld of 0.001 mm): it is
/// a face of its own, and the top, whose triangles around it covered it
/// twice in the top's plane, went round it with a second loop
/// counter-clockwise like its outer one, which the geometry kernel finds
/// invalid. The three triangles on that loop become faces of their own,
/// and the rest of the top one face per part joined across edges (three):
/// a boundary of 12 faces, each of whose loops is as the kernel takes
/// them, with the cube's volume. Not turned over, the same triangle is in
/// the top, one face.
#[test]
fn a_face_folded_over_a_turned_triangle_is_unfolded() {
    let faceted = faceted_solid(&cube_with_turned_triangle(0.002), 0.001, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.slivers, 0);
    assert_eq!(faceted.welded, 0);
    assert_eq!(faceted.unfolded, 3);
    assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
    let b = &faceted.boundary;
    b.check().unwrap();
    assert_eq!(b.faces.len(), 12);
    assert_eq!(b.shells.len(), 1);
    assert_faces_unfolded(b);

    let flat = faceted_solid(&cube_with_turned_triangle(-0.002), 0.001, DEFAULT_ANGLE).unwrap();
    assert_eq!(flat.unfolded, 0);
    assert!((flat.volume - 1000.0).abs() < 1e-9, "{}", flat.volume);
    flat.boundary.check().unwrap();
    assert_eq!(flat.boundary.faces.len(), 6);
    assert_faces_unfolded(&flat.boundary);
}

/// The folded face's triangles are found from its loops (mitcad#3845): the
/// top of the turned triangle's cube as one face of the seven triangles
/// around the turned one, its outer loop and the loop round the turned
/// triangle, both counter-clockwise: the three triangles on the inner loop.
/// The top of the flat cube, one loop, has none.
#[test]
fn a_folded_face_s_triangles_are_found_from_its_loops() {
    use super::faceted::folded_triangles;
    let cube = cube_with_turned_triangle(0.002);
    // The top's triangles are 10 to 17 (a-b-c is 12); every edge's twin.
    let points = &cube.vertices;
    let triangles = &cube.triangles;
    let mut half = std::collections::HashMap::new();
    for (t, tri) in triangles.iter().enumerate() {
        for k in 0..3 {
            half.insert((tri[k], tri[(k + 1) % 3]), t * 3 + k);
        }
    }
    let across = |h: usize| {
        let tri = triangles[h / 3];
        half[&(tri[(h % 3 + 1) % 3], tri[h % 3])]
    };
    let top: Vec<usize> = (10..18).filter(|&t| t != 12).collect();
    // Its boundary half-edges in loops.
    let in_top = |h: usize| top.contains(&(h / 3));
    let mut rings: Vec<Vec<usize>> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for &t in &top {
        for k in 0..3 {
            let h = t * 3 + k;
            if in_top(across(h)) || !seen.insert(h) {
                continue;
            }
            let mut ring = vec![h];
            let mut c = h;
            loop {
                // Around the end of c to the next half-edge on the boundary.
                let mut next = (c / 3) * 3 + (c % 3 + 1) % 3;
                while in_top(across(next)) {
                    let twin = across(next);
                    next = (twin / 3) * 3 + (twin % 3 + 1) % 3;
                }
                if next == h {
                    break;
                }
                seen.insert(next);
                ring.push(next);
                c = next;
            }
            rings.push(ring);
        }
    }
    assert_eq!(rings.len(), 2);
    let plane = [[0.0, 0.0, 1.0], [0.0, 0.0, 10.0], [1.0, 0.0, 0.0]];
    let found = folded_triangles(points, triangles, &rings, plane);
    // The triangles across a-b, a-c and c-b.
    assert_eq!(found, [11, 14, 16]);

    let flat = cube_with_turned_triangle(-0.002);
    let outer: Vec<usize> = rings
        .iter()
        .find(|r| r.len() == 4)
        .expect("the top's outer loop")
        .clone();
    assert!(folded_triangles(&flat.vertices, &flat.triangles, &[outer], plane).is_empty());
}

/// A straight edge that would turn its loop the other way round is found
/// (mitcad#3845, a narrow face): a face of z = 0 whose loop runs from a (0,
/// 0) through (1, -0.004) to b (2, 0), then to c (1, -0.002) and back to a,
/// counter-clockwise, all within 0.01 mm of the lines between a, b and c.
/// With a to b one straight edge the loop a-b-c goes round clockwise; as
/// its mesh edges it does not.
#[test]
fn a_straight_edge_that_would_turn_its_loop_round_is_found() {
    use super::faceted::{crossing_pieces, half_key};
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, -0.004, 0.0],
        [2.0, 0.0, 0.0],
        [1.0, -0.002, 0.0],
    ];
    let loop_edges: Vec<(u32, u32)> = vec![(0, 1), (1, 2), (2, 3), (3, 0)];
    let runs: Vec<(Vec<u32>, bool)> = vec![
        (vec![0, 1, 2], false),
        (vec![2, 3], false),
        (vec![3, 0], false),
    ];
    let mut along = std::collections::HashMap::new();
    for (r, (run, _)) in runs.iter().enumerate() {
        for k in 0..run.len() - 1 {
            along.insert(half_key(run[k], run[k + 1]), (r, k));
            along.insert(half_key(run[k + 1], run[k]), (r, k));
        }
    }
    let face_loops = vec![vec![vec![0, 1, 2, 3]]];
    let planes = [[[0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]];
    let straight = vec![vec![(0, 2)], vec![(0, 1)], vec![(0, 1)]];
    let found = crossing_pieces(
        &points,
        &runs,
        &straight,
        &along,
        &face_loops,
        &planes,
        |h| loop_edges[h],
    );
    assert_eq!(found.into_iter().collect::<Vec<_>>(), [(0, 0)]);
    let apart = vec![vec![(0, 1), (1, 2)], vec![(0, 1)], vec![(0, 1)]];
    let found = crossing_pieces(&points, &runs, &apart, &along, &face_loops, &planes, |h| {
        loop_edges[h]
    });
    assert!(found.is_empty(), "{found:?}");

    // The same with the runs the other way round, as they are on one of
    // their two faces: the loop's turn follows the loop, not the runs.
    let runs: Vec<(Vec<u32>, bool)> = vec![
        (vec![2, 1, 0], false),
        (vec![3, 2], false),
        (vec![0, 3], false),
    ];
    let mut along = std::collections::HashMap::new();
    for (r, (run, _)) in runs.iter().enumerate() {
        for k in 0..run.len() - 1 {
            along.insert(half_key(run[k], run[k + 1]), (r, k));
            along.insert(half_key(run[k + 1], run[k]), (r, k));
        }
    }
    let found = crossing_pieces(
        &points,
        &runs,
        &straight,
        &along,
        &face_loops,
        &planes,
        |h| loop_edges[h],
    );
    assert_eq!(found.into_iter().collect::<Vec<_>>(), [(0, 0)]);
    let found = crossing_pieces(&points, &runs, &apart, &along, &face_loops, &planes, |h| {
        loop_edges[h]
    });
    assert!(found.is_empty(), "{found:?}");
}

/// Straight edges of an ordinary face keep its loop's turn whichever way
/// their runs go: a square whose two sides are runs of two mesh edges each,
/// one along the loop and one against it, keeps both straight.
#[test]
fn straight_edges_against_their_run_keep_the_loop_s_turn() {
    use super::faceted::{crossing_pieces, half_key};
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 2.0, 0.0],
        [1.0, 2.0, 0.0],
        [0.0, 2.0, 0.0],
    ];
    let loop_edges: Vec<(u32, u32)> = vec![(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0)];
    let runs: Vec<(Vec<u32>, bool)> = vec![
        (vec![0, 1, 2], false),
        (vec![2, 3], false),
        (vec![5, 4, 3], false),
        (vec![5, 0], false),
    ];
    let mut along = std::collections::HashMap::new();
    for (r, (run, _)) in runs.iter().enumerate() {
        for k in 0..run.len() - 1 {
            along.insert(half_key(run[k], run[k + 1]), (r, k));
            along.insert(half_key(run[k + 1], run[k]), (r, k));
        }
    }
    let face_loops = vec![vec![(0..6).collect::<Vec<usize>>()]];
    let planes = [[[0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]];
    let pieces = vec![vec![(0, 2)], vec![(0, 1)], vec![(0, 2)], vec![(0, 1)]];
    let found = crossing_pieces(&points, &runs, &pieces, &along, &face_loops, &planes, |h| {
        loop_edges[h]
    });
    assert!(found.is_empty(), "{found:?}");
}

// Repair Mesh, then Convert Mesh (mitcad#4291).

/// Repair Mesh's options of the tests below: a fine weld, every hole filled.
const REPAIR: crate::mesh_tools::repair::RepairOptions = crate::mesh_tools::repair::RepairOptions {
    tolerance: 0.001,
    max_hole: Some(1000.0),
};

/// Edges of one triangle and of more than two once vertices at one point
/// are one (as Faceted solid and a second Repair Mesh weld them).
fn open_and_crowded_when_welded(mesh: &TriangleMesh) -> (usize, usize) {
    let stats = crate::mesh_tools::mesh_stats(&crate::mesh_tools::joined(mesh));
    (stats.open_edges, stats.non_manifold_edges)
}

/// Two cubes that touch along an edge: Repair Mesh keeps the first cube's
/// two triangles on the edge, separates the corners at its ends and fills
/// the hole the second cube's two left. The fill makes no triangle on the
/// edge, not even between the separated copies of its corners, so that
/// the repaired mesh converts to a solid of both cubes, and so does the
/// mesh repaired a second time (before, the fill lay on the edge: Faceted
/// solid found it on four triangles and refused the mesh as not manifold,
/// and a second Repair Mesh had to take two of them out again).
#[test]
fn cubes_touching_along_an_edge_repaired_once_or_twice_convert() {
    use crate::mesh_tools::repair::repair;
    let mut second = cuboid([10.0, 10.0, 0.0], [20.0, 20.0, 10.0]);
    // Its first triangle at a corner away from the first cube (the shells'
    // nesting test starts from a shell's first corner).
    second.triangles.rotate_left(10);
    let touching = joined(&[cuboid([0.0; 3], [10.0; 3]), second]);

    let (once, report) = repair(&touching, &REPAIR).unwrap();
    assert_eq!(report.non_manifold, 2, "{report:?}");
    assert_eq!(report.split, 2, "{report:?}");
    assert_eq!(report.holes_filled, 1, "{report:?}");
    assert_eq!(report.holes_left, 0, "{report:?}");
    assert_eq!(report.unorientable, 0, "{report:?}");
    assert_eq!(report.one_sided, 0, "{report:?}");
    assert_eq!(open_and_crowded_when_welded(&once), (0, 0));
    let faceted = faceted_solid(&once, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.shells, 2);
    assert_eq!(faceted.cavities, 0);
    // The first cube and the second less what its filled corner took.
    assert!(
        faceted.volume > 1800.0 && faceted.volume < 2000.0,
        "{}",
        faceted.volume
    );

    let (twice, again) = repair(&once, &REPAIR).unwrap();
    assert_eq!(again.non_manifold, 0, "{again:?}");
    assert_eq!(again.unorientable, 0, "{again:?}");
    assert_eq!(again.one_sided, 0, "{again:?}");
    assert_eq!(again.holes_filled, 0, "{again:?}");
    assert_eq!(open_and_crowded_when_welded(&twice), (0, 0));
    let converted = faceted_solid(&twice, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(converted.shells, 2);
    assert!(
        (converted.volume - faceted.volume).abs() < 1e-6,
        "{} {}",
        converted.volume,
        faceted.volume
    );
}

/// A closed tube of square section round a ring of 12 segments whose last
/// segment joins the first section mirrored (a Klein bottle): every edge is
/// on two triangles, but the surface has one side only.
fn one_sided_tube() -> TriangleMesh {
    let (sections, ring, half) = (12usize, 30.0, 5.0);
    let square = [[-half, -half], [half, -half], [half, half], [-half, half]];
    let mut vertices = Vec::new();
    for i in 0..sections {
        let angle = 2.0 * std::f64::consts::PI * i as f64 / sections as f64;
        for [radial, z] in square {
            vertices.push([
                (ring + radial) * angle.cos(),
                (ring + radial) * angle.sin(),
                z,
            ]);
        }
    }
    // Corner k of section i; past the last, the first section mirrored.
    let corner = |i: usize, k: usize| -> u32 {
        let k = k % 4;
        if i < sections {
            (4 * i + k) as u32
        } else {
            (3 - k) as u32
        }
    };
    let mut triangles = Vec::new();
    for i in 0..sections {
        for k in 0..4 {
            let (a, b) = (corner(i, k), corner(i, k + 1));
            let (c, d) = (corner(i + 1, k + 1), corner(i + 1, k));
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
    }
    TriangleMesh {
        vertices,
        triangles,
    }
}

/// A one-sided surface: Convert Mesh refuses it saying across how many
/// edges it turns over and that Repair Mesh mends it; Repair Mesh takes out
/// the triangles along that line, orients the rest and fills the holes, so
/// that the mesh is closed, every edge on two triangles agreeing on a side
/// and every closed shell facing out, with no warning left.
#[test]
fn a_one_sided_surface_is_refused_in_words_and_repair_mesh_gives_it_two_sides() {
    use crate::mesh_tools::repair::{orient, repair};
    let tube = one_sided_tube();
    assert_eq!(open_and_crowded_when_welded(&tube), (0, 0));
    let error = faceted_solid(&tube, 0.01, DEFAULT_ANGLE).unwrap_err();
    assert!(
        error.starts_with("the mesh cannot be oriented: across "),
        "{error}"
    );
    assert!(error.contains("(a surface with one side only)"), "{error}");
    assert!(
        error.contains("Repair Mesh removes the triangles"),
        "{error}"
    );

    let (fixed, report) = repair(&tube, &REPAIR).unwrap();
    assert!(report.one_sided > 0, "{report:?}");
    assert!(report.one_sided < tube.triangles.len() / 2, "{report:?}");
    assert_eq!(report.unorientable, 0, "{report:?}");
    assert!(report.holes_filled > 0, "{report:?}");
    assert_eq!(report.holes_left, 0, "{report:?}");
    let stats = crate::mesh_tools::mesh_stats(&fixed);
    assert_eq!((stats.open_edges, stats.non_manifold_edges), (0, 0));
    let (flips, unorientable, seam) = orient(&fixed);
    assert!(flips.iter().all(|f| !f));
    assert_eq!(unorientable, 0);
    assert!(seam.is_empty());
    let line = report
        .describe()
        .into_iter()
        .find(|l| l.contains("turned over onto its other side"))
        .unwrap();
    assert!(line.starts_with("Removed "), "{line}");
}

/// The feature on the mock kernel: Repair Mesh of a one-sided mesh body
/// says in its information how many triangles it took out and has no
/// warning; Convert Mesh of the mesh body as it is fails saying why.
#[test]
fn repair_mesh_mends_a_one_sided_mesh_body_and_convert_mesh_says_why_it_cannot() {
    let (mut doc, mesh) = block_and_mesh();
    let history = doc.body_shape(mesh).unwrap().history.clone();
    doc.kernel()
        .shape_meshes
        .borrow_mut()
        .insert(history, one_sided_tube());
    let repaired = doc
        .add_feature(
            &def(
                json!({"type": "mesh_repair", "body": "F3.b0", "tolerance": 0.001,
                        "max_hole": 1000}),
            ),
            None,
        )
        .unwrap()
        .uid;
    assert!(
        matches!(doc.status(repaired), Some(FeatureStatus::Ok)),
        "{:?}",
        doc.status(repaired)
    );
    assert!(
        doc.warnings(repaired).is_empty(),
        "{:?}",
        doc.warnings(repaired)
    );
    assert!(
        doc.infos(repaired).iter().any(|l| l.starts_with("Removed ")
            && l.ends_with("where the surface turned over onto its other side")),
        "{:?}",
        doc.infos(repaired)
    );

    let error = doc
        .add_feature(
            &def(
                json!({"type": "mesh_convert", "body": "F3.b0", "tolerance": 0.01,
                        "mode": "faceted"}),
            ),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("the mesh cannot be oriented"), "{error}");
    assert!(error.contains("Repair Mesh"), "{error}");
}

// Repair Mesh's fill, welded again at its tolerance (mitcad#5980).

/// A small tetrahedron of edges 0.012 to 0.022 with two of its faces
/// missing (a hole of four edges whose two diagonals are edges of the
/// mesh), touching at two corners a long tetrahedron with one face missing
/// (a hole about 8.6 across); each corner of the small one lies more than
/// 0.01 from the others, the hole's centre within 0.0064 of two of them.
fn small_hole_beside_a_large_one() -> TriangleMesh {
    let (a, b, c, d) = (0, 1, 2, 3);
    let (e, f) = (4, 5);
    TriangleMesh {
        vertices: vec![
            [0.0, 0.0, 0.0],
            [0.006, 0.011, 0.004],
            [0.012, 0.0, 0.0],
            [0.006, -0.011, 0.004],
            [0.006, 0.0, -5.0],
            [0.006, 5.0, 2.0],
        ],
        // The small tetrahedron's faces along b-d, and the long one's but
        // c-e-f, all facing out.
        triangles: vec![[a, d, b], [b, d, c], [a, e, c], [a, c, f], [a, f, e]],
    }
}

/// The crowded edges of a Repair Mesh result (mitcad#5980): no free ear
/// closes the small hole, so the fill made a fan to its centre, which lay
/// within the weld tolerance of two corners; Convert Mesh's weld at the
/// same tolerance joined it to one of them, and the fan from there lay on
/// the diagonal the mesh already had: an edge of four triangles, refused as
/// open and not manifold. Now no centre is made within the tolerance of a
/// vertex; with no fan from a corner free the hole is left open and said,
/// and Faceted solid finds the mesh open only, with the edges Repair Mesh
/// said it left. The large hole left open is said with its width, and a
/// Largest Hole of that fills it; at a finer weld both holes are filled.
#[test]
fn repair_mesh_makes_no_fan_centre_that_its_own_weld_would_join_to_a_corner() {
    use crate::mesh_tools::repair::{RepairOptions, repair};
    let mesh = small_hole_beside_a_large_one();
    let options = RepairOptions {
        tolerance: 0.01,
        max_hole: Some(1.0),
    };
    let (fixed, report) = repair(&mesh, &options).unwrap();
    assert_eq!(report.welded, 0, "{report:?}");
    assert_eq!(report.non_manifold, 0, "{report:?}");
    // The corners where the two touch, separated again after the fill.
    assert_eq!(report.split, 2, "{report:?}");
    assert_eq!(report.flipped, 0, "{report:?}");
    assert_eq!(report.holes_filled, 0, "{report:?}");
    assert_eq!(report.holes_too_small, 1, "{report:?}");
    assert_eq!(report.holes_left, 1, "{report:?}");
    assert!(
        (report.widest_left - 74.000_036_f64.sqrt()).abs() < 1e-9,
        "{report:?}"
    );
    assert_eq!(report.unclosed_edges, 0, "{report:?}");
    assert_eq!(report.open_edges, 7, "{report:?}");
    assert_eq!(fixed.triangles.len(), mesh.triangles.len());
    let lines = report.describe();
    for line in [
        "1 hole too small to fill at the weld tolerance was left open",
        "1 hole larger than the size to fill was left open",
        "The widest hole left open is 8.603 mm across: a Largest Hole of at least that fills it",
        "Edges of one triangle only left in the mesh: 7",
    ] {
        assert!(lines.iter().any(|l| l == line), "{line}: {lines:?}");
    }
    let error = faceted_solid(&fixed, options.tolerance, DEFAULT_ANGLE).unwrap_err();
    assert!(
        error.starts_with(
            "the mesh is open (it has holes) after welding within 0.01 mm: edges of one \
             triangle only: 7;"
        ),
        "{error}"
    );
    assert!(!error.contains("more than two triangles"), "{error}");
    assert!(
        error.ends_with("Repair Mesh with Fill Holes closes holes up to its Largest Hole across"),
        "{error}"
    );

    // A Largest Hole of the width said fills the large hole; the small one
    // stays open at this weld, and is all Faceted solid finds open.
    let wider = RepairOptions {
        max_hole: Some(8.603),
        ..options
    };
    let (fixed, report) = repair(&mesh, &wider).unwrap();
    assert_eq!(report.holes_filled, 1, "{report:?}");
    assert_eq!(report.holes_left, 0, "{report:?}");
    assert_eq!(report.holes_too_small, 1, "{report:?}");
    assert_eq!(report.open_edges, 4, "{report:?}");
    let error = faceted_solid(&fixed, wider.tolerance, DEFAULT_ANGLE).unwrap_err();
    assert!(error.contains("edges of one triangle only: 4;"), "{error}");
    assert!(!error.contains("more than two triangles"), "{error}");

    // At a weld finer than the small hole, its fan's centre is made: both
    // holes are filled, every edge on two triangles.
    let (fine, report) = repair(&mesh, &REPAIR).unwrap();
    assert_eq!(report.holes_filled, 2, "{report:?}");
    assert_eq!(report.holes_too_small, 0, "{report:?}");
    assert_eq!(report.open_edges, 0, "{report:?}");
    assert_eq!(fine.vertices.len(), mesh.vertices.len() + 2 + 1);
    assert_eq!(open_and_crowded_when_welded(&fine), (0, 0));
}

/// A triangle standing alone beside a closed box, touching it at a corner
/// (mitcad#5980): Repair Mesh removes it rather than fill its rim. The
/// fill was the same triangle the other way round, two triangles on three
/// points, which Faceted solid's weld leaves as the one triangle with its
/// three edges open, while Repair Mesh had counted none open. The repaired
/// box converts.
#[test]
fn repair_mesh_removes_a_triangle_standing_alone_rather_than_fill_its_rim() {
    use crate::mesh_tools::repair::repair;
    let lone = TriangleMesh {
        vertices: vec![[10.0, 10.0, 10.0], [15.0, 10.0, 12.0], [10.0, 15.0, 12.0]],
        triangles: vec![[0, 1, 2]],
    };
    let mesh = joined(&[cuboid([0.0; 3], [10.0; 3]), lone]);
    let (fixed, report) = repair(&mesh, &REPAIR).unwrap();
    assert_eq!(report.lone, 1, "{report:?}");
    assert_eq!(report.holes_filled, 0, "{report:?}");
    assert_eq!(report.holes_left, 0, "{report:?}");
    assert_eq!(report.open_edges, 0, "{report:?}");
    assert_eq!(fixed.triangles.len(), 12);
    assert_eq!(fixed.vertices.len(), 8);
    let lines = report.describe();
    assert!(
        lines
            .iter()
            .any(|l| l
                == "Removed 1 triangle standing alone (none of its edges on another triangle)"),
        "{lines:?}"
    );
    assert_eq!(open_and_crowded_when_welded(&fixed), (0, 0));
    let faceted = faceted_solid(&fixed, 0.001, DEFAULT_ANGLE);
    assert!(faceted.is_ok(), "{:?}", faceted.err());
}

// Repair Mesh on walls thinner than its weld (mitcad#6190).

/// A mesh closed as it is that the nearest-vertex weld would make not
/// manifold (as the walls thinner than the weld of a reported design):
/// Repair Mesh keeps its topology, as Faceted solid does. It tore the mesh
/// open before (triangles taken out at the edge of more than two, the holes
/// that left filled or, larger than Largest Hole, left open). Now only the
/// four short edges collapse, no hole is made and the cube converts.
#[test]
fn repair_mesh_keeps_a_closed_mesh_closed_where_its_weld_would_tear_it() {
    use crate::mesh_tools::repair::{RepairOptions, repair};
    for max_hole in [None, Some(10.0)] {
        let options = RepairOptions {
            tolerance: 0.01,
            max_hole,
        };
        let cube = cube_with_short_edges();
        let (fixed, report) = repair(&cube, &options).unwrap();
        assert_eq!(report.welded, 4, "{report:?}");
        assert_eq!(report.degenerate, 8, "{report:?}");
        assert_eq!(report.duplicate, 0, "{report:?}");
        assert_eq!(report.non_manifold, 0, "{report:?}");
        assert_eq!(report.holes_filled, 0, "{report:?}");
        assert_eq!(report.flat, 0, "{report:?}");
        assert_eq!(report.open_edges, 0, "{report:?}");
        assert_eq!(fixed.vertices.len(), cube.vertices.len() - 4);
        assert_eq!(fixed.triangles.len(), cube.triangles.len() - 8);
        assert_eq!(open_and_crowded_when_welded(&fixed), (0, 0));
        let faceted = faceted_solid(&fixed, 0.01, DEFAULT_ANGLE).unwrap();
        assert_eq!(faceted.shells, 1);
        assert_eq!(faceted.boundary.faces.len(), 6);
        assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
    }
}

/// A foil 5 x 5 and 0.002 thick from `x` on, its top's diagonal across the
/// bottom's: welded at 0.01 mm its sides go and two layers of two triangles
/// are left, a closed piece of four triangles without volume (as the weld
/// pinched twelve off a reported design).
fn foil(x: f64) -> TriangleMesh {
    let mut foil = cuboid([x, 0.0, 0.0], [x + 5.0, 5.0, 0.002]);
    assert_eq!(foil.triangles[2..4], [[4, 5, 7], [4, 7, 6]]);
    foil.triangles[2] = [4, 5, 6];
    foil.triangles[3] = [5, 7, 6];
    foil
}

/// Pieces the weld pressed flat beside a cube: Convert Mesh's refusal says
/// how many pieces have no volume and names Repair Mesh, which removes them
/// and says how many, and the cube converts. A mesh of nothing else is left
/// as it is by Repair Mesh, and refused as a whole.
#[test]
fn repair_mesh_removes_flat_pieces_without_volume_and_convert_mesh_counts_them() {
    use crate::mesh_tools::repair::{RepairOptions, repair};
    let options = RepairOptions {
        tolerance: 0.01,
        max_hole: Some(10.0),
    };
    let cube = cuboid([0.0; 3], [10.0; 3]);
    for (mesh, count, refusal, line) in [
        (
            joined(&[cube.clone(), foil(20.0)]),
            1,
            "1 piece of the mesh encloses no volume",
            "Removed 1 flat piece with nothing inside",
        ),
        (
            joined(&[cube.clone(), foil(20.0), foil(30.0)]),
            2,
            "2 pieces of the mesh enclose no volume",
            "Removed 2 flat pieces with nothing inside",
        ),
    ] {
        let error = faceted_solid(&mesh, 0.01, DEFAULT_ANGLE).unwrap_err();
        assert!(error.starts_with(refusal), "{error}");
        assert!(error.contains("Repair Mesh removes such"), "{error}");
        let (fixed, report) = repair(&mesh, &options).unwrap();
        assert_eq!(report.flat, count, "{report:?}");
        assert_eq!(report.holes_filled, 0, "{report:?}");
        assert_eq!(report.open_edges, 0, "{report:?}");
        assert_eq!((fixed.vertices.len(), fixed.triangles.len()), (8, 12));
        let lines = report.describe();
        assert!(lines.iter().any(|l| l == line), "{lines:?}");
        let faceted = faceted_solid(&fixed, 0.01, DEFAULT_ANGLE).unwrap();
        assert_eq!(faceted.shells, 1);
        assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
    }

    let (alone, report) = repair(&foil(0.0), &options).unwrap();
    assert_eq!(report.flat, 0, "{report:?}");
    assert_eq!(alone.triangles.len(), 4);
    let error = faceted_solid(&alone, 0.01, DEFAULT_ANGLE).unwrap_err();
    assert!(
        error.starts_with("the mesh encloses no volume: each of its pieces"),
        "{error}"
    );
}

/// A flat open piece beside a cube: the fill of its rim lies in its own
/// plane, two layers of triangles without volume. Repair Mesh removes the
/// piece and says so, and the cube converts. With Fill Holes off the piece
/// stays open and is kept.
#[test]
fn repair_mesh_removes_a_flat_open_piece_its_fill_would_close_without_volume() {
    use crate::mesh_tools::repair::{RepairOptions, repair};
    let sheet = TriangleMesh {
        vertices: vec![
            [20.0, 0.0, 0.0],
            [25.0, 0.0, 0.0],
            [25.0, 5.0, 0.0],
            [20.0, 5.0, 0.0],
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    };
    let mesh = joined(&[cuboid([0.0; 3], [10.0; 3]), sheet]);
    let (fixed, report) = repair(&mesh, &REPAIR).unwrap();
    assert_eq!(report.lone, 0, "{report:?}");
    assert_eq!(report.holes_filled, 1, "{report:?}");
    assert_eq!(report.flat, 1, "{report:?}");
    assert_eq!(report.open_edges, 0, "{report:?}");
    assert_eq!((fixed.vertices.len(), fixed.triangles.len()), (8, 12));
    assert!(faceted_solid(&fixed, 0.001, DEFAULT_ANGLE).is_ok());

    let unfilled = RepairOptions {
        max_hole: None,
        ..REPAIR
    };
    let (kept, report) = repair(&mesh, &unfilled).unwrap();
    assert_eq!(report.flat, 0, "{report:?}");
    assert_eq!(kept.triangles.len(), 14);
}

/// A needle turned over against its neighbour (mitcad#6190; as on a printed
/// part's wall: a-b-c 0.00001 mm wide, c 0.016 mm from b): splitting the
/// neighbour a-b-x at c makes a sliver 0.0011 mm wide, which the sliver step
/// refuses, but the needle would be a face whose sides the geometry kernel
/// cannot tell apart. It leaves, since the sliver is wider than the kernel's
/// tolerance. Facing its neighbour's way, the needle joins the neighbour's
/// face and stays.
#[test]
fn a_needle_turned_over_leaves_though_its_split_is_a_sliver() {
    let split = |c: f64| {
        let points = [
            [0.0, 0.0, 0.0],
            [6.0, 0.0, 0.0],
            [5.984, c, 0.0],
            [6.3, -0.022, 0.0],
        ];
        let mut triangles = [[0, 1, 2], [1, 0, 3]];
        let removed =
            super::faceted::remove_slivers(&points, &mut triangles, 0.01, DEFAULT_ANGLE.cos());
        (removed, triangles)
    };
    assert_eq!(split(-0.00001), (1, [[0, 3, 2], [3, 1, 2]]));
    assert_eq!(split(0.00001), (0, [[0, 1, 2], [1, 0, 3]]));
}

/// A needle whose corner c also lies on the next edge (mitcad#6190): a, c
/// and x are on one line, so that splitting the neighbour a-b-x at c would
/// make a triangle without area. The triangle beyond a-x is split at c too,
/// and all three triangles left face up, wider than the kernel's tolerance.
#[test]
fn a_needle_s_corner_is_handed_on_to_the_triangle_beyond() {
    // a, b, c, x and the far corner beyond a-x.
    let points = [
        [0.0, 0.0, 0.0],
        [3.372, 0.002, 0.0],
        [0.028, 0.0, 0.0],
        [3.856, 0.0, 0.0],
        [-0.298, -0.02, 0.0],
    ];
    let mut triangles = [[0, 1, 2], [1, 0, 3], [0, 4, 3]];
    let removed =
        super::faceted::remove_slivers(&points, &mut triangles, 0.01, DEFAULT_ANGLE.cos());
    assert_eq!(removed, 1);
    assert_eq!(triangles, [[3, 1, 2], [0, 4, 2], [4, 3, 2]]);
}

/// The needle on a cube's top (mitcad#6190), its corner 0.016 mm from
/// another: the top is one face again, and the cube keeps its volume.
#[test]
fn a_cube_with_a_needle_turned_over_converts_with_six_faces() {
    let cube = cube_with_cluster(
        &[[2.0, 5.0], [8.0, 5.0], [7.984, 4.99999]],
        &[
            [4, 5, 9],
            [4, 9, 8],
            [8, 9, 10],
            [4, 8, 6],
            [8, 10, 6],
            [10, 7, 6],
            [10, 9, 7],
            [9, 5, 7],
        ],
    );
    let faceted = faceted_solid(&cube, 0.01, DEFAULT_ANGLE).unwrap();
    assert_eq!(faceted.welded, 0);
    assert_eq!(faceted.unfolded, 0);
    assert!((faceted.volume - 1000.0).abs() < 1e-9, "{}", faceted.volume);
    let b = &faceted.boundary;
    b.check().unwrap();
    assert_eq!(b.faces.len(), 6);
    assert_eq!(b.edges.len(), 12);
    assert_faces_unfolded(b);
}

/// The solids' faces are numbered solid by solid, each solid's cavities
/// after its own shell (mitcad#6190: the measures in a refusal's detail were
/// those of other faces where the mesh has several shells).
#[test]
fn the_solids_faces_are_in_the_order_of_their_shells() {
    let body = crate::boundary::BoundaryBody {
        shells: vec![vec![4, 1], vec![2], vec![0, 3]],
        cavities: vec![[1, 2]],
        ..Default::default()
    };
    assert_eq!(body.solid_faces(), [4, 1, 0, 3, 2]);
}
