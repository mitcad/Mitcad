// SPDX-License-Identifier: MIT
//! The boundary of a set of faces (mitcad#5629), on the cases Measure's
//! own rows are tested on (`app/tests/measure_sets.cpp`), so that a
//! Measured Parameter keeps the values the rows show.

use std::f64::consts::PI;

use super::*;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// An index as the app's tests write it: -1 for none.
fn index(i: i32) -> Option<usize> {
    usize::try_from(i).ok()
}

fn edge(faces: [i32; 2], vertices: [i32; 2], length: f64, outer_wire: bool) -> FaceSetEdge {
    FaceSetEdge {
        faces: [index(faces[0]), index(faces[1])],
        vertices: [index(vertices[0]), index(vertices[1])],
        length,
        outer_wire,
    }
}

/// The top skin: faces 0 (a flange, 15 long), 1 (a bend, 6 along it) and
/// 2 (the base, 30 long, with a hole of radius 2), each 60 wide, side by
/// side; the faces 10 to 16 around them. Vertices 0 to 3 along the
/// bottom, 4 to 7 along the top, 8 on the hole.
fn top_skin() -> Vec<FaceSetEdge> {
    vec![
        edge([0, 10], [0, 1], 15.0, true),      // 0: the flange's bottom
        edge([1, 11], [1, 2], 6.0, true),       // 1: the bend's bottom
        edge([2, 12], [2, 3], 30.0, true),      // 2: the base's bottom
        edge([0, 13], [4, 5], 15.0, true),      // 3: the flange's top
        edge([1, 13], [5, 6], 6.0, true),       // 4: the bend's top
        edge([2, 13], [6, 7], 30.0, true),      // 5: the base's top
        edge([0, 14], [0, 4], 60.0, true),      // 6: the flange's end
        edge([0, 1], [1, 5], 60.0, true),       // 7: a tangent line
        edge([1, 2], [2, 6], 60.0, true),       // 8: a tangent line
        edge([2, 15], [3, 7], 60.0, true),      // 9: the base's end
        edge([2, 16], [8, 8], 4.0 * PI, false), // 10: the hole
    ]
}

#[test]
fn a_skin_with_two_tangent_lines_and_a_hole() {
    let edges = top_skin();
    let boundary = face_set_boundary(&edges, &[0, 1, 2]);
    assert_eq!(boundary.edges, vec![0, 1, 2, 3, 4, 5, 6, 9, 10]);
    assert_eq!(boundary.loops.len(), 2);
    assert!(near(boundary.total, 222.0 + 4.0 * PI), "{boundary:?}");
    assert_eq!(boundary.outer, Some(0));
    assert!(near(boundary.outer_length, 222.0), "{boundary:?}");
    assert!(near(boundary.inner_length, 4.0 * PI), "{boundary:?}");
    // Faces given twice count once.
    let twice = face_set_boundary(&edges, &[2, 0, 1, 0]);
    assert_eq!(twice, boundary);
}

#[test]
fn one_face_and_none() {
    let edges = top_skin();
    // The bend alone: its two tangent lines are its boundary.
    let bend = face_set_boundary(&edges, &[1]);
    assert_eq!(bend.edges, vec![1, 4, 7, 8]);
    assert_eq!(bend.loops.len(), 1);
    assert!(near(bend.total, 132.0) && near(bend.outer_length, 132.0));
    assert!(near(bend.inner_length, 0.0));
    // No face of the set: no boundary.
    let none = face_set_boundary(&edges, &[20]);
    assert!(none.edges.is_empty() && none.loops.is_empty() && none.outer.is_none());
    assert!(near(none.total, 0.0));
}

#[test]
fn a_seam_is_left_out_and_a_free_edge_bounds() {
    // A cylinder's side (face 0) with its seam, a top rim of one face only
    // (a free edge) and a bottom rim against face 1.
    let edges = vec![
        edge([0, 0], [0, 1], 10.0, true),
        edge([0, -1], [1, 1], 2.0 * PI * 5.0, true),
        edge([0, 1], [0, 0], 2.0 * PI * 5.0, true),
    ];
    let side = face_set_boundary(&edges, &[0]);
    assert_eq!(side.edges, vec![1, 2]);
    // The two rims meet only through the seam, which is left out: two
    // loops.
    assert_eq!(side.loops.len(), 2);
    assert!(near(side.total, 20.0 * PI));
}

#[test]
fn without_outer_wires_the_longest_loop_is_outer() {
    let edges = vec![
        edge([0, 1], [0, 0], 3.0, false),
        edge([0, 2], [1, 1], 7.0, false),
    ];
    let boundary = face_set_boundary(&edges, &[0]);
    assert_eq!(boundary.outer, Some(1));
    assert!(near(boundary.outer_length, 7.0) && near(boundary.inner_length, 3.0));
}
