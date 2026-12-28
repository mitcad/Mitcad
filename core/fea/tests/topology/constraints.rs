// SPDX-License-Identifier: MIT
//! The manufacturing constraints and the regions on a cantilever: milled
//! from both sides (no closed void), an obstacle kept empty and a face kept
//! full; and what the supports hold on the voxels. Extrusion, milling from
//! one side and the overhang are tested on their densities alone
//! (`src/topology/tests.rs`).

use mitcad_fea::topology::{Direction, Milling, Role, TopologyResult, optimise, voxel_model};
use mitcad_fea::{Control, SupportKind, TopologySettings};

use crate::common::{
    EDGE_Z_RIGHT_BOTTOM, box_problem, box_surface, density_at, edge_force, face_force, on_faces,
};

/// The iterations of a test whose constraint holds in every design of the
/// optimisation, not only in the last: enough for the design to take a shape.
const FEW: usize = 10;

/// A cantilever 30 × 10 × 4 held at x = 0, loaded down along its far lower
/// edge, optimised for `max_iterations` with `settings` (voxels of 1, a
/// third of the volume).
fn cantilever(
    max_iterations: usize,
    settings: TopologySettings,
    obstacles: &[Vec<[[f64; 3]; 3]>],
) -> TopologyResult {
    let mut problem = box_problem([30.0, 10.0, 4.0], [15, 5, 2]);
    problem.supports = vec![on_faces("Wall", &[0], SupportKind::Fixed)];
    problem.loads = vec![edge_force("Load", &[EDGE_Z_RIGHT_BOTTOM], [0.0, -1.0, 0.0])];
    let settings = TopologySettings {
        volume_fraction: 0.35,
        voxel_size: Some(1.0),
        preserve_offset: Some(0.0),
        max_iterations,
        ..settings
    };
    optimise(&problem, &settings, obstacles, &Control::none(), None).expect("optimises")
}

/// The design is no longer the even one it started from, which keeps every
/// constraint by itself.
fn assert_shaped(result: &TopologyResult) {
    let design = || {
        let voxels = result.density.iter().zip(&result.roles);
        voxels
            .filter(|(_, role)| **role == Role::Design)
            .map(|(&density, _)| density)
    };
    let least = design().fold(f64::INFINITY, f64::min);
    let most = design().fold(f64::NEG_INFINITY, f64::max);
    assert!(most - least > 0.3, "densities from {least} to {most}");
}

/// Over 45 degrees only the voxel straight below holds one up: asked 60, held
/// 90, so along the build direction the densities never grow.
#[test]
fn a_design_printed_steeper_than_45_degrees_stands_on_itself() {
    use mitcad_fea::topology::held_overhang;
    let build = Direction::axis(1, true);
    let asked = 60f64.to_radians();
    assert!((held_overhang(build, asked) - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    let result = cantilever(
        120,
        TopologySettings {
            overhang: Some((build, asked)),
            ..TopologySettings::default()
        },
        &[],
    );
    let mut solid = 0;
    for j in 1..10 {
        for k in 0..4 {
            for i in 0..30 {
                let (below, here) = (
                    density_at(&result, [i, j - 1, k]),
                    density_at(&result, [i, j, k]),
                );
                // The rounded minimum of Langelaar's filter (ε 1e-4) lets a
                // voxel past its support by half of √ε at the most.
                assert!(
                    here <= below + 0.005 + 1e-9,
                    "voxel {i} {j} {k}: {here} over {below}"
                );
                solid += usize::from(here > 0.6);
            }
        }
    }
    assert!(solid > 0, "nothing stands on the lowest layer");
}

/// Two load cases that pull opposite ways, the second twice as hard: the work
/// is summed over the cases, so it is 1² + 2² = 5 times the first's and the
/// design is the first's own. Taken together in one case the loads would be a
/// single one the other way.
#[test]
fn load_cases_are_summed_by_their_work_not_their_forces() {
    use mitcad_fea::LoadCase;
    let run = |cases: Vec<LoadCase>| {
        let mut problem = box_problem([16.0, 8.0, 2.0], [8, 4, 1]);
        problem.supports = vec![on_faces("Wall", &[0], SupportKind::Fixed)];
        problem.loads = vec![edge_force("Load", &[EDGE_Z_RIGHT_BOTTOM], [0.0, -1.0, 0.0])];
        problem.load_cases = cases;
        let settings = TopologySettings {
            volume_fraction: 0.4,
            voxel_size: Some(1.0),
            max_iterations: 15,
            ..TopologySettings::default()
        };
        optimise(&problem, &settings, &[], &Control::none(), None).expect("optimises")
    };
    let case = |name: &str, factor: f64| LoadCase {
        name: name.to_string(),
        loads: vec![(0, factor)],
    };
    let one = run(vec![case("Down", 1.0)]);
    let both = run(vec![case("Down", 1.0), case("Up", -2.0)]);
    assert_eq!(one.history.len(), both.history.len());
    for (a, b) in one.history.iter().zip(&both.history) {
        assert!(
            (b.compliance / a.compliance - 5.0).abs() < 1e-3,
            "{} for five times {}",
            b.compliance,
            a.compliance
        );
    }
    for (cell, (a, b)) in one.density.iter().zip(&both.density).enumerate() {
        assert!((a - b).abs() < 1e-2, "voxel {cell}: {b} for {a}");
    }
}

#[test]
fn a_design_milled_from_both_sides_has_no_closed_void() {
    // Tools from the top and the bottom (along Y both ways, mitcad#4810):
    // along every column the density rises and then falls, so each void
    // opens to the top or the bottom.
    let result = cantilever(
        FEW,
        TopologySettings {
            milling: Some(Milling {
                direction: Direction::axis(1, false),
                two_sided: true,
            }),
            ..TopologySettings::default()
        },
        &[],
    );
    assert_shaped(&result);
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
        3,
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
