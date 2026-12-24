// SPDX-License-Identifier: MIT
//! Triangulations cut into loops.

use mitcad_airfoil::cut::{cut, refine, weld};
use mitcad_vec3::{self as v3, Vec3};

/// A closed box from `low` to `high`, its corners given once per face as a
/// kernel's triangulation has them.
fn block(low: Vec3, high: Vec3) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let corner = |i: usize| [0, 1, 2].map(|k| if (i >> k) & 1 == 0 { low[k] } else { high[k] });
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let (mut points, mut triangles) = (Vec::new(), Vec::new());
    for face in faces {
        let first = points.len() as u32;
        points.extend(face.map(corner));
        triangles.push([first, first + 1, first + 2]);
        triangles.push([first, first + 2, first + 3]);
    }
    (points, triangles)
}

#[test]
fn a_plane_cuts_a_box_into_one_rectangle() {
    let (points, triangles) = block([0.0; 3], [4.0, 3.0, 2.0]);
    let (points, triangles) = weld(&points, &triangles, 1e-6);
    assert_eq!(points.len(), 8);
    let found = cut(&points, &triangles, &|p| p[2] - 0.5);
    assert_eq!((found.closed.len(), found.open.len()), (1, 0));
    let list = &found.closed[0];
    let length: f64 = (0..list.len())
        .map(|i| v3::distance(list[i], list[(i + 1) % list.len()]))
        .sum();
    assert!((length - 14.0).abs() < 1e-9, "{length}");
}

#[test]
fn a_cut_through_corners_and_an_open_shell() {
    let (points, triangles) = block([0.0; 3], [1.0; 3]);
    let (points, mut triangles) = weld(&points, &triangles, 1e-6);
    // Exactly through the bottom's corners: beside the box.
    assert!(cut(&points, &triangles, &|p| p[2]).closed.is_empty());
    // One side taken away: the loop has an open end.
    triangles.truncate(10);
    let found = cut(&points, &triangles, &|p| p[2] - 0.5);
    assert_eq!((found.closed.len(), found.open.len()), (0, 1));
}

#[test]
fn a_cylinder_cuts_a_bar_whose_edges_pass_through_it() {
    // A bar beside the axis: its long edges start and end outside the
    // cylinder and pass through it, so only a finer triangulation meets it.
    let (points, triangles) = block([-10.0, 0.5, -0.2], [10.0, 0.9, 0.2]);
    let (mut points, triangles) = weld(&points, &triangles, 1e-6);
    let level = |p: Vec3| p[0].hypot(p[1]) - 2.0;
    let area = |points: &[Vec3], triangles: &[[u32; 3]]| -> f64 {
        triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| points[i as usize]);
                0.5 * v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a)))
            })
            .sum()
    };
    let before = area(&points, &triangles);
    assert!(cut(&points, &triangles, &level).closed.is_empty());
    let triangles = refine(&mut points, triangles, 1.0);
    assert!((area(&points, &triangles) - before).abs() < 1e-9);
    let found = cut(&points, &triangles, &level);
    assert_eq!((found.closed.len(), found.open.len()), (2, 0));
    for p in found.closed.iter().flatten() {
        assert!(level(*p).abs() < 1e-9);
    }
}
