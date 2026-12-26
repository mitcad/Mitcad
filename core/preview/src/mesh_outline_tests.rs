// SPDX-License-Identifier: MIT
//! Tests of a mesh's outline (mitcad#6849, `mesh_outline.rs`).

use std::collections::BTreeSet;
use std::f64::consts::{PI, TAU};

use crate::mesh_outline::mesh_outline;
use crate::shading::CREASE_DEGREES;
use mitcad_vec3::{Vec3, dot};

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

/// The box's twelve edges.
const BOX_EDGES: [(u32, u32); 12] = [
    (0, 1),
    (0, 3),
    (0, 4),
    (1, 2),
    (1, 5),
    (2, 3),
    (2, 6),
    (3, 7),
    (4, 5),
    (4, 7),
    (5, 6),
    (6, 7),
];

fn outline(nodes: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vec<u32>> {
    mesh_outline(nodes, triangles, CREASE_DEGREES)
}

/// The segments of the lines, each once whichever way it runs.
fn segments(lines: &[Vec<u32>]) -> BTreeSet<(u32, u32)> {
    let all: Vec<(u32, u32)> = lines
        .iter()
        .flat_map(|line| line.windows(2))
        .map(|w| (w[0].min(w[1]), w[0].max(w[1])))
        .collect();
    let each: BTreeSet<(u32, u32)> = all.iter().copied().collect();
    assert_eq!(all.len(), each.len(), "a segment twice in {lines:?}");
    each
}

/// A ball of radius 5 about the origin: `rings` rings of 24 nodes between
/// its poles.
fn ball(rings: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let around = 24;
    let mut nodes = vec![[0.0, 0.0, -5.0], [0.0, 0.0, 5.0]];
    for r in 1..=rings {
        let up = PI * f64::from(r) / f64::from(rings + 1) - PI / 2.0;
        for i in 0..around {
            let turn = TAU * f64::from(i) / f64::from(around);
            nodes.push([
                5.0 * up.cos() * turn.cos(),
                5.0 * up.cos() * turn.sin(),
                5.0 * up.sin(),
            ]);
        }
    }
    let at = |ring: u32, i: u32| 2 + ring * around + i % around;
    let mut triangles = Vec::new();
    for i in 0..around {
        triangles.push([0, at(0, i + 1), at(0, i)]);
        triangles.push([1, at(rings - 1, i), at(rings - 1, i + 1)]);
        for r in 0..rings - 1 {
            triangles.push([at(r, i), at(r, i + 1), at(r + 1, i + 1)]);
            triangles.push([at(r, i), at(r + 1, i + 1), at(r + 1, i)]);
        }
    }
    (nodes, triangles)
}

#[test]
fn a_box_is_outlined_by_its_edges_without_its_diagonals() {
    let (nodes, triangles) = shared_box();
    let lines = outline(&nodes, &triangles);
    assert_eq!(segments(&lines), BTreeSet::from(BOX_EDGES));
    // Three edges meet at each corner: a line each.
    assert_eq!(lines.len(), 12);
}

#[test]
fn corners_repeated_per_triangle_are_one_node() {
    // As STL files give them, one of the zeros a negative one.
    let (nodes, triangles) = shared_box();
    let mut repeated: Vec<Vec3> = triangles
        .iter()
        .flatten()
        .map(|&i| nodes[i as usize])
        .collect();
    let zero = repeated.iter().rposition(|p| p[0] == 0.0).unwrap();
    repeated[zero][0] = -0.0;
    let own: Vec<[u32; 3]> = (0..12).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]).collect();
    let lines = outline(&repeated, &own);
    assert_eq!(lines.len(), 12);
    let places: BTreeSet<(u32, u32)> = lines
        .iter()
        .map(|line| {
            let [a, b] = [line[0], line[1]].map(|i| {
                let place = repeated[i as usize];
                nodes.iter().position(|&p| p == place).unwrap() as u32
            });
            (a.min(b), a.max(b))
        })
        .collect();
    assert_eq!(places, BTreeSet::from(BOX_EDGES));
}

#[test]
fn a_triangle_wound_the_other_way_makes_no_edge() {
    let (nodes, mut triangles) = shared_box();
    triangles[3].swap(1, 2);
    assert_eq!(
        segments(&outline(&nodes, &triangles)),
        BTreeSet::from(BOX_EDGES)
    );
}

#[test]
fn an_open_mesh_is_outlined_by_its_border() {
    // The box's top alone: one closed line round it.
    let (nodes, triangles) = shared_box();
    let lines = outline(&nodes, &triangles[2..4]);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].len(), 5);
    assert_eq!(lines[0].first(), lines[0].last());
    assert_eq!(
        segments(&lines),
        BTreeSet::from([(4, 5), (5, 6), (6, 7), (4, 7)])
    );
}

#[test]
fn a_sliver_on_a_flat_face_makes_no_edge_and_one_on_an_edge_hides_none() {
    // The top's edge 5-6 split at its middle for the top alone: a triangle
    // without area lies between it and the wall.
    let (mut nodes, mut triangles) = shared_box();
    nodes.push([10.0, 10.0, 3.0]);
    triangles[2] = [4, 5, 8];
    triangles.push([4, 8, 6]);
    triangles.push([5, 6, 8]);
    let mut expected = BTreeSet::from(BOX_EDGES);
    expected.remove(&(5, 6));
    let mut split = expected.clone();
    split.extend([(5, 8), (6, 8)]);
    assert_eq!(segments(&outline(&nodes, &triangles)), split);
    // The top's diagonal split at its middle for one side of it.
    let (mut nodes, mut triangles) = shared_box();
    nodes.push([5.0, 10.0, 3.0]);
    triangles[2] = [4, 5, 8];
    triangles.push([5, 6, 8]);
    triangles.push([4, 8, 6]);
    assert_eq!(
        segments(&outline(&nodes, &triangles)),
        BTreeSet::from(BOX_EDGES)
    );
}

#[test]
fn a_smooth_closed_mesh_is_outlined_about_its_three_axes() {
    let (nodes, triangles) = ball(12);
    let lines = outline(&nodes, &triangles);
    let shown: BTreeSet<u32> = lines.iter().flatten().copied().collect();
    // A ring about each axis: nodes on every side of the ball and far fewer
    // than all of it.
    assert!(shown.len() * 2 < nodes.len(), "{} nodes", shown.len());
    let directions: [Vec3; 6] = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    for direction in directions {
        assert!(
            shown
                .iter()
                .any(|&i| dot(nodes[i as usize], direction) > 4.5),
            "none towards {direction:?}"
        );
    }
    // Every line of it closes on itself or meets others.
    let mut ends = std::collections::BTreeMap::new();
    for (a, b) in segments(&lines) {
        *ends.entry(a).or_insert(0) += 1;
        *ends.entry(b).or_insert(0) += 1;
    }
    assert!(ends.values().all(|&n| n >= 2), "{ends:?}");
}

#[test]
fn what_is_no_triangle_is_left_out() {
    let (mut nodes, mut triangles) = shared_box();
    nodes.push([f64::NAN, 0.0, 0.0]);
    triangles.extend([[0, 1, 99], [0, 1, 8], [0, 0, 1]]);
    assert_eq!(
        segments(&outline(&nodes, &triangles)),
        BTreeSet::from(BOX_EDGES)
    );
    assert!(outline(&nodes, &[]).is_empty());
    assert!(outline(&[], &[[0, 1, 2]]).is_empty());
}
