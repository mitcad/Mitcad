// SPDX-License-Identifier: MIT
//! The manufacturing constraints and the regions on a cantilever: an
//! extrusion direction (the same densities along it), a milling direction
//! (densities that only grow along the tool), an overhang (every printed
//! voxel supported from below), an obstacle kept empty and a face kept
//! full; and what the supports hold on the voxels.

use mitcad_fea::topology::{Direction, Milling, Role, TopologyResult, optimise, voxel_model};
use mitcad_fea::{Control, SupportKind, TopologySettings};

use crate::common::{
    EDGE_Z_RIGHT_BOTTOM, box_problem, density_at, edge_force, face_force, on_faces,
};

/// A cantilever 30 × 10 × 4 held at x = 0, loaded down along its far lower
/// edge, optimised with `settings` (voxels of 1, a third of the volume).
fn cantilever(settings: TopologySettings, obstacles: &[Vec<[[f64; 3]; 3]>]) -> TopologyResult {
    let mut problem = box_problem([30.0, 10.0, 4.0], [15, 5, 2]);
    problem.supports = vec![on_faces("Wall", &[0], SupportKind::Fixed)];
    problem.loads = vec![edge_force("Load", &[EDGE_Z_RIGHT_BOTTOM], [0.0, -1.0, 0.0])];
    let settings = TopologySettings {
        volume_fraction: 0.35,
        voxel_size: Some(1.0),
        preserve_offset: Some(0.0),
        max_iterations: 120,
        ..settings
    };
    optimise(&problem, &settings, obstacles, &Control::none(), None).expect("optimises")
}

/// A box's closed surface, facing out.
fn box_surface(low: [f64; 3], high: [f64; 3]) -> Vec<[[f64; 3]; 3]> {
    let p = |a: usize| {
        let bits = [a & 1, (a >> 1) & 1, (a >> 2) & 1];
        [0, 1, 2].map(|d| if bits[d] == 1 { high[d] } else { low[d] })
    };
    [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ]
    .iter()
    .flat_map(|q| [[p(q[0]), p(q[1]), p(q[2])], [p(q[0]), p(q[2]), p(q[3])]])
    .collect()
}

#[test]
fn an_extruded_design_is_the_same_along_its_direction() {
    let result = cantilever(
        TopologySettings {
            extrusion: Some(Direction::axis(2, true)),
            ..TopologySettings::default()
        },
        &[],
    );
    for j in 0..10 {
        for i in 0..30 {
            let column: Vec<f64> = (0..4).map(|k| density_at(&result, [i, j, k])).collect();
            for value in &column[1..] {
                assert!(
                    (value - column[0]).abs() < 1e-12,
                    "column {i} {j}: {column:?}"
                );
            }
        }
    }
}

#[test]
fn a_milled_design_only_grows_along_the_tool() {
    // The tool comes down from the top (along −Y).
    let result = cantilever(
        TopologySettings {
            milling: Some(Milling {
                direction: Direction::axis(1, false),
                two_sided: false,
            }),
            ..TopologySettings::default()
        },
        &[],
    );
    for k in 0..4 {
        for i in 0..30 {
            for j in 0..9 {
                let (below, above) = (
                    density_at(&result, [i, j, k]),
                    density_at(&result, [i, j + 1, k]),
                );
                assert!(
                    below >= above - 1e-12,
                    "column {i} {k} at {j}: {below} under {above}"
                );
            }
        }
    }
}

#[test]
fn a_printed_design_has_no_unsupported_voxel() {
    // Built upwards along Y from the bottom face, overhangs at least 45°.
    let result = cantilever(
        TopologySettings {
            overhang: Some((Direction::axis(1, true), std::f64::consts::FRAC_PI_4)),
            ..TopologySettings::default()
        },
        &[],
    );
    for j in 1..10 {
        for k in 0..4 {
            for i in 0..30 {
                let cell = result.grid.cell_index([i, j, k]);
                if result.roles[cell] != Role::Design || result.density[cell] <= 0.6 {
                    continue;
                }
                let mut most: f64 = density_at(&result, [i, j - 1, k]);
                for (di, dk) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (p, q) = (i as i32 + di, k as i32 + dk);
                    if (0..30).contains(&p) && (0..4).contains(&q) {
                        most = most.max(density_at(&result, [p as usize, j - 1, q as usize]));
                    }
                }
                assert!(most > 0.5, "voxel {i} {j} {k} hangs over {most}");
            }
        }
    }
}

#[test]
fn a_design_milled_from_both_sides_has_no_closed_void() {
    // Tools from the top and the bottom (along Y both ways, mitcad#4810):
    // along every column the density rises and then falls, so each void
    // opens to the top or the bottom.
    let result = cantilever(
        TopologySettings {
            milling: Some(Milling {
                direction: Direction::axis(1, false),
                two_sided: true,
            }),
            ..TopologySettings::default()
        },
        &[],
    );
    for k in 0..4 {
        for i in 0..30 {
            let column: Vec<f64> = (0..10).map(|j| density_at(&result, [i, j, k])).collect();
            for j in 1..9 {
                let below = column[..j].iter().copied().fold(0.0, f64::max);
                let above = column[j + 1..].iter().copied().fold(0.0, f64::max);
                assert!(
                    column[j] >= below.min(above) - 1e-12,
                    "column {i} {k}: {column:?}"
                );
            }
        }
    }
    let last = result.history.last().unwrap();
    assert!(
        (last.volume_fraction - 0.35).abs() < 0.01,
        "{}",
        last.volume_fraction
    );
}

#[test]
fn an_obstacle_stays_empty_and_a_marked_face_full() {
    let obstacle = box_surface([10.0, 3.0, -1.0], [20.0, 7.0, 5.0]);
    let result = cantilever(
        TopologySettings {
            // The top face kept.
            preserve_faces: vec![3],
            ..TopologySettings::default()
        },
        &[obstacle],
    );
    for k in 0..4 {
        for j in 0..10 {
            for i in 0..30 {
                let cell = result.grid.cell_index([i, j, k]);
                let centre = result.grid.cell_centre([i, j, k]);
                if (10.0..20.0).contains(&centre[0]) && (3.0..7.0).contains(&centre[1]) {
                    assert_eq!(result.roles[cell], Role::Void, "voxel {i} {j} {k}");
                    assert_eq!(result.density[cell], 0.0);
                }
                if j == 9 {
                    assert_eq!(result.roles[cell], Role::Solid, "voxel {i} {j} {k}");
                    assert_eq!(result.density[cell], 1.0);
                }
            }
        }
    }
}

/// Three faces that meet, each held along its normal, on a mesh coarser than
/// the voxels: every voxel node is held across the faces it lies on and in no
/// other direction, also beside the edges, where the mesh's nearest node is
/// held by two of them (mitcad#6068).
#[test]
fn sliding_faces_that_meet_hold_only_their_own_direction() {
    let mut problem = box_problem([10.0; 3], [2; 3]);
    problem.supports = vec![
        on_faces("X", &[0], SupportKind::Frictionless),
        on_faces("Y", &[2], SupportKind::Frictionless),
        on_faces("Z", &[4], SupportKind::Frictionless),
    ];
    problem.loads = vec![face_force("Pull", &[1], [1.0, 0.0, 0.0])];
    let settings = TopologySettings {
        voxel_size: Some(1.0),
        ..TopologySettings::default()
    };
    let model = voxel_model(&problem, &settings, &[]).expect("a voxel model");
    let grid = model.plan.grid;
    assert_eq!(grid.cells, [10; 3]);
    let supports = &model.supports;
    let on_a_face = 11usize.pow(3) - 10usize.pow(3);
    assert_eq!(supports.nodes.len(), on_a_face);
    for (&node, free) in supports.nodes.iter().zip(&supports.free) {
        let ijk = grid.node_coords(node);
        for (r, row) in free.iter().enumerate() {
            for (c, value) in row.iter().enumerate() {
                let expected = if r == c && ijk[r] != 0 { 1.0 } else { 0.0 };
                assert!((value - expected).abs() < 1e-12, "node {ijk:?}: {free:?}");
            }
        }
    }
}
