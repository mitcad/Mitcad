// SPDX-License-Identifier: MIT
//! Unit tests of the topology optimisation's parts (mitcad#3281): the
//! voxel element, the multigrid solver against a direct solve, the
//! densities' sensitivities against finite differences, the grid's
//! placement and stopping.

use std::sync::atomic::{AtomicBool, Ordering};

use super::design::{Densities, Direction, Milling, Pipeline};
use super::grid::{self, Role, VoxelGrid};
use super::hex;
use super::local_limits::{self, Judged, Multipliers};
use super::multigrid::{Hierarchy, NodeSupports};
use super::*;
use crate::control::Control;

/// A repeatable sequence in [0, 1).
pub(super) fn sequence(count: usize, seed: f64) -> Vec<f64> {
    (0..count)
        .map(|i| ((i as f64 + seed) * 0.618_033_988_749_895 + seed * 0.3).fract())
        .collect()
}

#[test]
fn voxel_matrix_is_symmetric_and_free_of_rigid_motions() {
    let h = 2.0;
    let k = hex::stiffness(h, 0.3);
    for r in 0..24 {
        assert!(k[r][r] > 0.0);
        for c in 0..24 {
            assert!((k[r][c] - k[c][r]).abs() < 1e-12);
        }
    }
    // Translations and rotations do no work.
    let points: Vec<[f64; 3]> = (0..8)
        .map(|a| hex::corner(a).map(|c| c as f64 * h))
        .collect();
    let motions: [fn([f64; 3]) -> [f64; 3]; 6] = [
        |_| [1.0, 0.0, 0.0],
        |_| [0.0, 1.0, 0.0],
        |_| [0.0, 0.0, 1.0],
        |p| [-p[1], p[0], 0.0],
        |p| [0.0, -p[2], p[1]],
        |p| [p[2], 0.0, -p[0]],
    ];
    for motion in &motions {
        let mut u = [0.0; 24];
        for (a, p) in points.iter().enumerate() {
            u[3 * a..3 * a + 3].copy_from_slice(&motion(*p));
        }
        for row in &k {
            let force: f64 = row.iter().zip(&u).map(|(a, b)| a * b).sum();
            assert!(force.abs() < 1e-10, "a rigid motion makes force {force}");
        }
    }
    // A uniform stretch εxx = e: the energy of the volume, E εxx² ... with
    // the Poisson effect held, (λ + 2μ) e² h³.
    let e = 1e-3;
    let mut u = [0.0; 24];
    for (a, p) in points.iter().enumerate() {
        u[3 * a] = e * p[0];
    }
    let nu: f64 = 0.3;
    let lambda = nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
    let mu = 1.0 / (2.0 * (1.0 + nu));
    let expected = (lambda + 2.0 * mu) * e * e * h.powi(3);
    assert!((hex::energy(&k, &u) - expected).abs() < 1e-12 * expected.max(1.0) + 1e-15);
}

/// The projected system assembled dense, for the direct solve.
fn dense_system(
    grid: &VoxelGrid,
    k0: &hex::HexMatrix,
    modulus: &[f64],
    supports: &NodeSupports,
    scale: f64,
) -> (usize, Vec<f64>) {
    let n = 3 * grid.node_count();
    let mut k = vec![0.0; n * n];
    for cell in 0..grid.cell_count() {
        let nodes = grid.cell_nodes(grid.cell_coords(cell));
        for r in 0..24 {
            for c in 0..24 {
                let (row, col) = (3 * nodes[r / 3] + r % 3, 3 * nodes[c / 3] + c % 3);
                k[row * n + col] += modulus[cell] * k0[r][c];
            }
        }
    }
    // P K P + s (I − P).
    let mut p = vec![0.0; n * n];
    for i in 0..n {
        p[i * n + i] = 1.0;
    }
    for (free, &node) in supports.free.iter().zip(&supports.nodes) {
        for r in 0..3 {
            for c in 0..3 {
                p[(3 * node + r) * n + 3 * node + c] = free[r][c];
            }
        }
    }
    let multiply = |a: &[f64], b: &[f64]| {
        let mut out = vec![0.0; n * n];
        for i in 0..n {
            for l in 0..n {
                let a_il = a[i * n + l];
                if a_il == 0.0 {
                    continue;
                }
                for j in 0..n {
                    out[i * n + j] += a_il * b[l * n + j];
                }
            }
        }
        out
    };
    let mut a = multiply(&multiply(&p, &k), &p);
    for i in 0..n {
        for j in 0..n {
            let identity = if i == j { 1.0 } else { 0.0 };
            a[i * n + j] += scale * (identity - p[i * n + j]);
        }
    }
    (n, a)
}

/// Gaussian elimination with partial pivoting.
fn dense_solve(n: usize, mut a: Vec<f64>, mut b: Vec<f64>) -> Vec<f64> {
    for col in 0..n {
        let pivot = (col..n)
            .max_by(|&i, &j| a[i * n + col].abs().total_cmp(&a[j * n + col].abs()))
            .unwrap();
        if pivot != col {
            for j in 0..n {
                a.swap(col * n + j, pivot * n + j);
            }
            b.swap(col, pivot);
        }
        for row in col + 1..n {
            let factor = a[row * n + col] / a[col * n + col];
            if factor == 0.0 {
                continue;
            }
            for j in col..n {
                a[row * n + j] -= factor * a[col * n + j];
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut s = b[i];
        for j in i + 1..n {
            s -= a[i * n + j] * x[j];
        }
        x[i] = s / a[i * n + i];
    }
    x
}

#[test]
fn multigrid_solves_as_the_direct_solver() {
    let grid = VoxelGrid {
        origin: [0.0; 3],
        size: 1.0,
        cells: [8, 4, 2],
    };
    let k0 = hex::stiffness(1.0, 0.3);
    // Moduli from solid to nearly void.
    let modulus: Vec<f64> = sequence(grid.cell_count(), 0.37)
        .iter()
        .map(|v| 1e-3 + v * v * v)
        .collect();
    let mut supports = NodeSupports::new(grid.node_count());
    for k in 0..=2 {
        for j in 0..=4 {
            supports.hold(
                grid.node_index([0, j, k]),
                &[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            );
        }
    }
    // A node held in one oblique direction.
    let s = 0.5f64.sqrt();
    supports.hold(grid.node_index([8, 0, 0]), &[[s, s, 0.0]]);
    let scale = k0[0][0];
    let mut b = vec![0.0; 3 * grid.node_count()];
    for (i, v) in sequence(b.len(), 0.11).iter().enumerate() {
        b[i] = v - 0.5;
    }
    supports.project(&mut b);
    let hierarchy = Hierarchy::new(
        &grid,
        [3, 2, 1],
        &k0,
        &modulus,
        &supports,
        scale,
        &Control::none(),
    )
    .unwrap();
    assert_eq!(hierarchy.depth(), 4);
    let mut x = vec![0.0; b.len()];
    let iterations = hierarchy
        .solve(&b, &mut x, 1e-10, 500, &Control::none())
        .unwrap();
    assert!(iterations < 200, "{iterations} iterations");
    let (n, a) = dense_system(&grid, &k0, &modulus, &supports, scale);
    let direct = dense_solve(n, a, b.clone());
    let norm: f64 = direct.iter().map(|v| v * v).sum::<f64>().sqrt();
    let error: f64 = x
        .iter()
        .zip(&direct)
        .map(|(a, b)| (a - b) * (a - b))
        .sum::<f64>()
        .sqrt();
    assert!(error <= 1e-7 * norm, "error {error} of {norm}");
    // The held direction stays at zero.
    let node = grid.node_index([8, 0, 0]);
    assert!((s * x[3 * node] + s * x[3 * node + 1]).abs() < 1e-9 * norm);
    // A warm start from the solution takes no iteration.
    let again = hierarchy
        .solve(&b, &mut x, 1e-8, 500, &Control::none())
        .unwrap();
    assert_eq!(again, 0);
}

/// A pipeline over a box of design voxels with one void and one preserved
/// voxel.
fn pipeline_with(
    mirrors: &[(usize, usize)],
    extrusion: Option<Direction>,
    milling: Option<Milling>,
    overhang: Option<(Direction, f64)>,
) -> Pipeline {
    let grid = VoxelGrid {
        origin: [0.0; 3],
        size: 1.0,
        cells: [6, 5, 4],
    };
    let mut roles = vec![Role::Design; grid.cell_count()];
    roles[grid.cell_index([5, 4, 3])] = Role::Void;
    roles[grid.cell_index([2, 0, 0])] = Role::Solid;
    Pipeline::new(grid, roles, mirrors, extrusion, milling, overhang, 1.6, 1)
}

/// The sensitivities of `Σ w ρ` against central differences.
fn check_sensitivities(pipeline: &Pipeline, beta: f64) {
    check_slopes(pipeline, &|x| pipeline.forward(x, beta), &|at, weights| {
        pipeline.backward(at, weights)
    });
}

/// The slopes `backward` of `Σ w ρ`, `ρ` being `forward`'s physical densities,
/// against central differences.
fn check_slopes(
    pipeline: &Pipeline,
    forward: &dyn Fn(&[f64]) -> Densities,
    backward: &dyn Fn(&Densities, &[f64]) -> Vec<f64>,
) {
    let n = pipeline.variables();
    let x: Vec<f64> = sequence(n, 0.21).iter().map(|v| 0.1 + 0.8 * v).collect();
    let weights = sequence(pipeline.roles().len(), 0.73);
    let objective = |x: &[f64]| -> f64 {
        forward(x)
            .physical
            .iter()
            .zip(&weights)
            .map(|(a, b)| a * b)
            .sum()
    };
    let gradient = backward(&forward(&x), &weights);
    let step = 1e-6;
    for i in 0..n {
        let mut up = x.clone();
        up[i] += step;
        let mut down = x.clone();
        down[i] -= step;
        let numeric = (objective(&up) - objective(&down)) / (2.0 * step);
        assert!(
            (numeric - gradient[i]).abs() <= 1e-5 * (1.0 + numeric.abs()),
            "variable {i}: {} against {numeric}",
            gradient[i]
        );
    }
}

#[test]
fn filter_and_projection_sensitivities_match_differences() {
    check_sensitivities(&pipeline_with(&[], None, None, None), 0.0);
    check_sensitivities(&pipeline_with(&[], None, None, None), 4.0);
}

/// How full the voxels of the body cut at a level are (mitcad#6645).
#[test]
fn the_filled_voxels_sensitivities_match_differences() {
    let down = Milling {
        direction: Direction::axis(2, false),
        two_sided: false,
    };
    for pipeline in [
        pipeline_with(&[], None, None, None),
        pipeline_with(&[(0, 3)], None, Some(down), None),
    ] {
        for level in [0.3, 0.5] {
            check_slopes(&pipeline, &|x| pipeline.filled(x, level), &|at, weights| {
                pipeline.backward_filled(at, level, weights)
            });
        }
        // Half full where the filtered density is the level, as the body's
        // surface lies there.
        let x = vec![0.3; pipeline.variables()];
        let filled = pipeline.filled(&x, 0.3).physical;
        let cut = pipeline.at_level(&x, 0.3);
        // Away from the preserved voxel.
        let far = 5 + 6 * (2 + 5 * 2);
        assert!((filled[far] - 0.5).abs() < 1e-9 && (cut[far] - 0.5).abs() < 1e-9);
    }
}

#[test]
fn symmetry_and_extrusion_sensitivities_match_differences() {
    let symmetric = pipeline_with(&[(0, 3)], None, None, None);
    assert!(symmetric.variables() < 6 * 5 * 4 - 2);
    check_sensitivities(&symmetric, 2.0);
    let extruded = pipeline_with(&[], Some(Direction::axis(2, true)), None, None);
    // A column per (x, y), the preserved and void voxels' columns too.
    assert_eq!(extruded.variables(), 6 * 5);
    check_sensitivities(&extruded, 2.0);
    // Along a direction off the axes (mitcad#4810).
    let oblique = pipeline_with(&[], Direction::new([0.5, 0.0, 1.0]), None, None);
    assert!(oblique.variables() < 6 * 5 * 4 / 2);
    check_sensitivities(&oblique, 2.0);
}

#[test]
fn milling_and_overhang_sensitivities_match_differences() {
    let up = Direction::axis(2, true);
    let down = Milling {
        direction: Direction::axis(2, false),
        two_sided: false,
    };
    check_sensitivities(&pipeline_with(&[], None, Some(down), None), 2.0);
    let angle = std::f64::consts::FRAC_PI_4;
    check_sensitivities(&pipeline_with(&[], None, None, Some((up, angle))), 2.0);
    check_sensitivities(
        &pipeline_with(&[(0, 3)], None, Some(down), Some((up, angle))),
        4.0,
    );
    // Two-sided and oblique milling, an oblique build direction
    // (mitcad#4810).
    let both = Milling {
        direction: Direction::axis(1, true),
        two_sided: true,
    };
    check_sensitivities(&pipeline_with(&[], None, Some(both), None), 2.0);
    let slanted = Milling {
        direction: Direction::new([0.4, -0.3, -1.0]).unwrap(),
        two_sided: false,
    };
    check_sensitivities(&pipeline_with(&[], None, Some(slanted), None), 2.0);
    let tilted = Direction::new([0.5, 0.2, 1.0]).unwrap();
    check_sensitivities(&pipeline_with(&[], None, None, Some((tilted, angle))), 2.0);
}

#[test]
fn milled_densities_grow_along_the_tool_and_printed_ones_are_supported() {
    let down = Milling {
        direction: Direction::axis(2, false),
        two_sided: false,
    };
    let pipeline = pipeline_with(&[], None, Some(down), None);
    let x = sequence(pipeline.variables(), 0.5);
    let physical = pipeline.forward(&x, 8.0).physical;
    let grid = VoxelGrid {
        origin: [0.0; 3],
        size: 1.0,
        cells: [6, 5, 4],
    };
    // The tool comes from the top: going down, no density falls.
    for j in 0..5 {
        for i in 0..6 {
            for k in (0..3).rev() {
                let above = grid.cell_index([i, j, k + 1]);
                let here = grid.cell_index([i, j, k]);
                if pipeline.roles()[above] == Role::Void || pipeline.roles()[here] != Role::Design {
                    continue;
                }
                assert!(physical[here] >= physical[above] - 1e-12);
            }
        }
    }
    // Printed upwards: a voxel is no denser than the most of its supports
    // (a little above, as the maximum is smooth).
    let up = Direction::axis(2, true);
    let printed = pipeline_with(&[], None, None, Some((up, std::f64::consts::FRAC_PI_4)));
    let physical = printed.forward(&x, 8.0).physical;
    for k in 1..4 {
        for j in 0..5 {
            for i in 0..6 {
                let here = grid.cell_index([i, j, k]);
                if printed.roles()[here] != Role::Design {
                    continue;
                }
                let mut most: f64 = physical[grid.cell_index([i, j, k - 1])];
                for (di, dj) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let (p, q) = (i as i32 + di, j as i32 + dj);
                    if (0..6).contains(&p) && (0..5).contains(&q) {
                        most = most.max(physical[grid.cell_index([p as usize, q as usize, k - 1])]);
                    }
                }
                assert!(physical[here] <= most + 0.05, "voxel {i} {j} {k}");
            }
        }
    }
}

/// A grid of design voxels only, for the directions' tests.
fn open_pipeline(
    cells: [usize; 3],
    extrusion: Option<Direction>,
    milling: Option<Milling>,
) -> (VoxelGrid, Pipeline) {
    let grid = VoxelGrid {
        origin: [0.0; 3],
        size: 1.0,
        cells,
    };
    let roles = vec![Role::Design; grid.cell_count()];
    (
        grid,
        Pipeline::new(grid, roles, &[], extrusion, milling, None, 1.6, 1),
    )
}

#[test]
fn an_oblique_extrusion_keeps_the_densities_along_its_lines() {
    // Along (1, 0, 2): one voxel across X for every two up Z.
    let direction = Direction::new([1.0, 0.0, 2.0]).unwrap();
    let (grid, pipeline) = open_pipeline([10, 4, 8], Some(direction), None);
    let x = sequence(pipeline.variables(), 0.37);
    let physical = pipeline.forward(&x, 4.0).physical;
    // The voxel two up and one across carries the same density, where
    // both lie away from the design space's sides (whose filter sees fewer
    // neighbours).
    let mut compared = 0;
    for k in 0..6 {
        for j in 0..4 {
            for i in 2..7 {
                if k % 2 != 0 {
                    continue;
                }
                let here = grid.cell_index([i, j, k]);
                let along = grid.cell_index([i + 1, j, k + 2]);
                assert_eq!(pipeline.variable_of(here), pipeline.variable_of(along));
                if (3..6).contains(&i) {
                    assert!(
                        (physical[here] - physical[along]).abs() < 1e-12,
                        "voxel {i} {j} {k}: {} and {}",
                        physical[here],
                        physical[along]
                    );
                    compared += 1;
                }
            }
        }
    }
    assert!(compared > 0);
    // Neighbours across the direction are different variables.
    assert_ne!(
        pipeline.variable_of(grid.cell_index([3, 1, 0])),
        pipeline.variable_of(grid.cell_index([4, 1, 0]))
    );
}

#[test]
fn a_two_sided_milled_design_opens_to_one_end_or_the_other() {
    let both = Milling {
        direction: Direction::axis(1, true),
        two_sided: true,
    };
    let (grid, pipeline) = open_pipeline([4, 7, 3], None, Some(both));
    let x = sequence(pipeline.variables(), 0.81);
    let physical = pipeline.forward(&x, 8.0).physical;
    // Along every column of Y the density rises and then falls: no void
    // lies between two denser voxels.
    for k in 0..3 {
        for i in 0..4 {
            let column: Vec<f64> = (0..7)
                .map(|j| physical[grid.cell_index([i, j, k])])
                .collect();
            for j in 1..6 {
                let before = column[..j].iter().copied().fold(0.0, f64::max);
                let after = column[j + 1..].iter().copied().fold(0.0, f64::max);
                assert!(
                    column[j] >= before.min(after) - 1e-12,
                    "column {i} {k}: {column:?}"
                );
            }
        }
    }
    // One-sided from below it only grows.
    let up = Milling {
        direction: Direction::axis(1, true),
        two_sided: false,
    };
    let (_, one) = open_pipeline([4, 7, 3], None, Some(up));
    let single = one.forward(&x, 8.0).physical;
    for k in 0..3 {
        for i in 0..4 {
            for j in 1..7 {
                assert!(
                    single[grid.cell_index([i, j, k])]
                        >= single[grid.cell_index([i, j - 1, k])] - 1e-12
                );
            }
        }
    }
}

#[test]
fn an_oblique_tool_grows_the_density_along_its_lines() {
    // A tool coming down at 45° in X and Z.
    let slanted = Milling {
        direction: Direction::new([1.0, 0.0, -1.0]).unwrap(),
        two_sided: false,
    };
    let (grid, pipeline) = open_pipeline([8, 2, 6], None, Some(slanted));
    let x = sequence(pipeline.variables(), 0.13);
    let physical = pipeline.forward(&x, 8.0).physical;
    // From each voxel one step along the tool (one across X, one down Z)
    // the density does not fall.
    for k in 1..6 {
        for j in 0..2 {
            for i in 0..7 {
                let here = physical[grid.cell_index([i, j, k])];
                let next = physical[grid.cell_index([i + 1, j, k - 1])];
                assert!(
                    next >= here - 1e-12,
                    "voxel {i} {j} {k}: {here} then {next}"
                );
            }
        }
    }
}

/// The angles that supports one layer below can hold, by the geometry of
/// cubes: 90° straight below, 45° one voxel aside, atan(1/√2) = 35.264° on
/// the diagonal; built along (1, 0, 1), the voxels below and back across are
/// both at 45°.
#[test]
fn the_overhang_really_held_is_the_flattest_supports() {
    let held = |build: Direction, asked: f64| {
        super::design::held_overhang(build, asked.to_radians()).to_degrees()
    };
    let up = Direction::axis(2, true);
    for (asked, right) in [
        (30.0, 35.264),
        (36.0, 45.0),
        (45.0, 45.0),
        (46.0, 90.0),
        (80.0, 90.0),
    ] {
        assert!((held(up, asked) - right).abs() < 1e-3, "{asked}°");
        assert!((held(Direction::axis(0, false), asked) - right).abs() < 1e-3);
    }
    let tilted = Direction::new([1.0, 0.0, 1.0]).unwrap();
    assert!((held(tilted, 45.0) - 45.0).abs() < 1e-3);
}

#[test]
fn a_tilted_build_rests_on_the_lowest_voxels_and_supports_the_rest() {
    let grid = VoxelGrid {
        origin: [0.0; 3],
        size: 1.0,
        cells: [6, 3, 6],
    };
    let roles = vec![Role::Design; grid.cell_count()];
    // Built along (1, 0, 1): at 45°, the cone holds the voxel below along
    // the main axis and the one back across it.
    let tilted = Direction::new([1.0, 0.0, 1.0]).unwrap();
    let angle = std::f64::consts::FRAC_PI_4;
    let pipeline = Pipeline::new(grid, roles, &[], None, None, Some((tilted, angle)), 1.1, 1);
    let n = pipeline.variables();
    // Solid everywhere: everything is supported and stays solid.
    let solid = pipeline.forward(&vec![1.0; n], 8.0).physical;
    assert!(solid.iter().all(|v| *v > 0.95), "{solid:?}");
    // Solid only in the voxels far from the plate (the upper corner):
    // nothing holds them, they fall to void.
    let x: Vec<f64> = (0..grid.cell_count())
        .map(|cell| {
            let [i, _, k] = grid.cell_coords(cell);
            if i + k >= 8 { 1.0 } else { 0.0 }
        })
        .collect();
    let mut by_variable = vec![0.0; n];
    for (cell, value) in x.iter().enumerate() {
        by_variable[pipeline.variable_of(cell).unwrap()] = *value;
    }
    let hanging = pipeline.forward(&by_variable, 8.0).physical;
    assert!(
        hanging[grid.cell_index([5, 1, 5])] < 0.1,
        "{}",
        hanging[grid.cell_index([5, 1, 5])]
    );
    // The corner at the plate rests on it.
    let mut at_plate = vec![0.0; n];
    at_plate[pipeline.variable_of(grid.cell_index([0, 1, 0])).unwrap()] = 1.0;
    let resting = pipeline.forward(&at_plate, 8.0).physical;
    assert!(resting[grid.cell_index([0, 1, 0])] > 0.5);
}

#[test]
fn the_grid_lies_symmetric_about_its_symmetry_plane_and_halves() {
    let plan = grid::plan([0.0, 0.0, 0.0], [60.0, 20.0, 4.0], 1.0, &[(2, 2.0)]).unwrap();
    assert_eq!(plan.mirror[2], Some(2));
    assert!((plan.grid.origin[2] - 0.0).abs() < 1e-12);
    for d in 0..3 {
        assert_eq!(plan.grid.cells[d] % (1 << plan.halvings[d]), 0);
        assert!(plan.grid.cells[d] as f64 <= [60.0, 20.0, 4.0][d] * 1.125 + 1e-9);
    }
    // Off-centre: as many voxels on each side of the plane.
    let plan = grid::plan([0.0, 0.0, 0.0], [10.0, 10.0, 10.0], 1.0, &[(0, 3.0)]).unwrap();
    assert_eq!(plan.mirror[0], Some(7));
    assert!((plan.grid.origin[0] + 4.0).abs() < 1e-12);
    // A plane outside the box is refused.
    assert!(grid::plan([0.0; 3], [1.0; 3], 0.1, &[(1, 2.0)]).is_err());
}

/// A small cantilever as a voxel model: held at x = 0, pulled down at the
/// far end's lower edge.
fn small_cantilever() -> VoxelModel {
    let plan = grid::plan([0.0; 3], [12.0, 4.0, 2.0], 1.0, &[]).unwrap();
    let grid = plan.grid;
    let mut roles = vec![Role::Void; grid.cell_count()];
    for k in 0..2 {
        for j in 0..4 {
            for i in 0..12 {
                roles[grid.cell_index([i, j, k])] = Role::Design;
            }
        }
    }
    let mut supports = NodeSupports::new(grid.node_count());
    for k in 0..=2 {
        for j in 0..=4 {
            supports.hold(
                grid.node_index([0, j, k]),
                &[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            );
        }
    }
    let mut force = vec![0.0; 3 * grid.node_count()];
    for k in 0..=2 {
        force[3 * grid.node_index([12, 0, k]) + 1] = -1.0;
    }
    VoxelModel {
        plan,
        roles,
        forces: vec![force],
        supports,
        youngs: 1.0,
        poisson: 0.3,
        yield_strength: None,
    }
}

#[test]
fn stopping_keeps_the_last_design_analysed() {
    let model = small_cantilever();
    let settings = TopologySettings {
        volume_fraction: 0.4,
        ..TopologySettings::default()
    };
    let flag = AtomicBool::new(false);
    let control = Control::none().with_cancel(&flag);
    let seen = std::sync::Mutex::new(Vec::new());
    let observer = |snapshot: &TopologySnapshot| {
        seen.lock().unwrap().push(snapshot.history.len());
        if snapshot.history.len() == 3 {
            flag.store(true, Ordering::Relaxed);
        }
    };
    let result = optimise_model(&model, &settings, &control, Some(&observer)).unwrap();
    assert_eq!(result.status, TopologyStatus::Stopped);
    assert_eq!(result.history.len(), 3);
    assert_eq!(*seen.lock().unwrap(), vec![1, 2, 3]);
    assert_eq!(result.density.len(), model.plan.grid.cell_count());
    // The compliance falls from the uniform start.
    assert!(result.history[2].compliance < result.history[0].compliance);
    // Cancelled before the first design: no result.
    let flag = AtomicBool::new(true);
    let control = Control::none().with_cancel(&flag);
    assert_eq!(
        optimise_model(&model, &settings, &control, None),
        Err(FeaError::Cancelled)
    );
}

#[test]
fn the_optimisation_keeps_its_volume_and_converges() {
    let model = small_cantilever();
    let settings = TopologySettings {
        volume_fraction: 0.5,
        max_iterations: 400,
        ..TopologySettings::default()
    };
    let result = optimise_model(&model, &settings, &Control::none(), None).unwrap();
    let last = result.history.last().unwrap();
    eprintln!(
        "small cantilever: {:?} after {} iterations; compliance {:.6e}, volume {:.4}, change {:.4}, beta {}",
        result.status,
        result.history.len(),
        last.compliance,
        last.volume_fraction,
        last.change,
        last.beta
    );
    assert_eq!(result.status, TopologyStatus::Converged);
    assert_eq!(result.update, UpdateMethod::OptimalityCriteria);
    let last = result.history.last().unwrap();
    assert!(
        (last.volume_fraction - 0.5).abs() < 0.01,
        "{}",
        last.volume_fraction
    );
    assert_eq!(last.beta, 16.0);
    // Mostly solid or void.
    let design: Vec<f64> = result
        .density
        .iter()
        .zip(&result.roles)
        .filter(|(_, r)| **r == Role::Design)
        .map(|(d, _)| *d)
        .collect();
    // On 12 × 4 × 2 voxels with a filter of 1.5 voxels every member is one
    // or two voxels across, so its edge voxels stay grey (20 of 96 in the
    // bundle's check); the MBB beam's 1 200 voxels show the result solid
    // or void (under a tenth grey).
    let grey = design.iter().filter(|d| **d > 0.1 && **d < 0.9).count();
    assert!(
        grey * 4 < design.len(),
        "{grey} grey voxels of {}",
        design.len()
    );
    assert!(last.compliance < result.history[0].compliance);
}

#[test]
fn material_that_does_not_reach_the_supports_is_left_out_of_the_load_path() {
    let grid = VoxelGrid {
        origin: [0.0; 3],
        size: 1.0,
        cells: [6, 1, 1],
    };
    let result = TopologyResult {
        grid,
        roles: vec![Role::Design; 6],
        // A bar from the support to voxel 2, a gap at 3, an island at 4-5.
        density: vec![1.0, 0.9, 0.8, 0.2, 1.0, 0.7],
        history: Vec::new(),
        status: TopologyStatus::Converged,
        update: UpdateMethod::OptimalityCriteria,
        penalty: PENALTY,
        design_volume: 6.0,
        target: 0.5,
        verification: None,
        anchors: vec![0],
        stress_limit: None,
        lightest: None,
    };
    assert_eq!(result.load_path(0.5), vec![1.0, 0.9, 0.8, 0.2, 0.0, 0.0]);
    // A lower threshold bridges the gap.
    assert_eq!(result.load_path(0.1), result.density);
}

#[test]
fn the_final_move_limit_halves_until_the_design_must_settle() {
    assert_eq!(final_move(0), 0.05);
    assert_eq!(final_move(9), 0.05);
    assert_eq!(final_move(10), 0.025);
    // Below the default tolerance after thirty iterations: no variable
    // can change by as much as it.
    assert!(final_move(30) < TopologySettings::default().tolerance);
    assert_eq!(final_move(1000), 1e-3);
}

#[test]
fn a_settled_compliance_ends_the_optimisation() {
    let step = |compliance: f64, volume_fraction: f64| TopologyIteration {
        compliance,
        volume_fraction,
        change: 0.2,
        beta: 16.0,
        solver_iterations: 3,
        stress: 0.0,
    };
    // Ten iterations within a thousandth, the volume on its target.
    let flat: Vec<TopologyIteration> = (0..12)
        .map(|i| step(100.0 + 0.005 * (i % 3) as f64, 0.5))
        .collect();
    assert!(settled(&flat, 12));
    // Not yet ten at this β.
    assert!(!settled(&flat, 9));
    // Still falling.
    let falling: Vec<TopologyIteration> = (0..12).map(|i| step(100.0 - i as f64, 0.5)).collect();
    assert!(!settled(&falling, 12));
    // The volume still moving.
    let moving: Vec<TopologyIteration> = (0..12)
        .map(|i| step(100.0, 0.5 + 0.001 * i as f64))
        .collect();
    assert!(!settled(&moving, 12));
}

#[test]
fn settings_out_of_range_are_refused_in_words() {
    let refused = |settings: TopologySettings| check_settings(&settings).unwrap_err().to_string();
    assert!(
        refused(TopologySettings {
            volume_fraction: 1.2,
            ..TopologySettings::default()
        })
        .contains("volume fraction")
    );
    assert!(
        refused(TopologySettings {
            symmetry: vec![(0, 1.0), (0, 2.0)],
            ..TopologySettings::default()
        })
        .contains("two symmetry planes")
    );
    assert!(
        refused(TopologySettings {
            overhang: Some((Direction::axis(2, true), 2.0)),
            ..TopologySettings::default()
        })
        .contains("overhang angle")
    );
    assert!(
        refused(TopologySettings {
            min_safety_factor: Some(0.0),
            ..TopologySettings::default()
        })
        .contains("safety factor")
    );
    // Directions are unit vectors; a zero one is none.
    assert!(Direction::new([0.0; 3]).is_none());
    assert_eq!(
        Direction::new([0.0, 0.0, -3.0]),
        Some(Direction::axis(2, false))
    );
    assert_eq!(
        Direction::new([0.0, 2.0, 0.0]).unwrap().along_axis(),
        Some(1)
    );
    assert_eq!(Direction::new([1.0, 1.0, 0.0]).unwrap().along_axis(), None);
}

/// The small cantilever's material with a yield strength, the voxels at
/// the wall and under the load kept (as a study keeps the voxels at its
/// supports and loads: their stress at the held and loaded points is not
/// the design's).
pub(super) fn yielding_cantilever(strength: f64) -> VoxelModel {
    let mut model = VoxelModel {
        yield_strength: Some(strength),
        ..small_cantilever()
    };
    let grid = model.plan.grid;
    for k in 0..2 {
        for j in 0..4 {
            model.roles[grid.cell_index([0, j, k])] = Role::Solid;
        }
        model.roles[grid.cell_index([11, 0, k])] = Role::Solid;
    }
    model
}

/// `of` the yielding cantilever's analysis with the physical densities
/// `physical` and its displacements.
fn analysed<R>(
    model: &VoxelModel,
    physical: &[f64],
    of: impl FnOnce(&stress::Analysis, Vec<f64>) -> R,
) -> R {
    let grid = model.plan.grid;
    let k0 = hex::stiffness(grid.size, model.poisson);
    let matrices = stress::corner_stress_matrices(grid.size, model.poisson);
    let kept = stress::kept_nodes(&grid, &model.roles);
    let (e0, e_min) = (model.youngs, VOID_MODULUS * model.youngs);
    let modulus: Vec<f64> = physical
        .iter()
        .zip(&model.roles)
        .map(|(&rho, role)| match role {
            Role::Void => e_min,
            _ => e_min + rho.powf(PENALTY) * (e0 - e_min),
        })
        .collect();
    let hierarchy = Hierarchy::new(
        &grid,
        model.plan.halvings,
        &k0,
        &modulus,
        &model.supports,
        e0 * k0[0][0],
        &Control::none(),
    )
    .unwrap();
    let mut u = vec![0.0; 3 * grid.node_count()];
    let mut b = model.forces[0].clone();
    model.supports.project(&mut b);
    hierarchy
        .solve(&b, &mut u, 1e-12, 2000, &Control::none())
        .unwrap();
    let analysis = stress::Analysis {
        points: stress::Points {
            grid: &grid,
            roles: &model.roles,
            kept: &kept,
            stress: &matrices,
            youngs: e0,
            threads: 1,
        },
        k0: &k0,
        void_youngs: e_min,
        penalty: PENALTY,
        hierarchy: &hierarchy,
        supports: &model.supports,
        tolerance: 1e-12,
    };
    of(&analysis, u)
}

/// Densities between 0.3 and 0.9 in the design, the kept voxels full.
fn grey(model: &VoxelModel) -> Vec<f64> {
    sequence(model.plan.grid.cell_count(), 0.41)
        .iter()
        .zip(&model.roles)
        .map(|(v, role)| match role {
            Role::Design => 0.3 + 0.6 * v,
            Role::Solid => 1.0,
            Role::Void => 0.0,
        })
        .collect()
}

/// `exact` are the derivatives of `value` at `base`, looked at in some of
/// the design's voxels.
fn slopes_match(model: &VoxelModel, base: &[f64], exact: &[f64], value: &dyn Fn(&[f64]) -> f64) {
    let whole = value(base).abs();
    let step = 1e-6;
    for cell in [0, 5, 13, 30, 47, 70, 95] {
        if model.roles[cell] != Role::Design {
            continue;
        }
        let mut up = base.to_vec();
        up[cell] += step;
        let mut down = base.to_vec();
        down[cell] -= step;
        let numeric = (value(&up) - value(&down)) / (2.0 * step);
        let exact = exact[cell];
        assert!(
            (numeric - exact).abs() <= 1e-4 * (numeric.abs() + 1e-3 * whole),
            "voxel {cell}: {exact} against {numeric}"
        );
    }
}

#[test]
fn the_stress_measures_sensitivities_match_differences() {
    let model = yielding_cantilever(1.0);
    let evaluate = |physical: &[f64]| {
        analysed(&model, physical, |analysis, u| {
            let mut adjoints = vec![vec![0.0; u.len()]];
            stress::measure(analysis, physical, &[u], &mut adjoints, &Control::none()).unwrap()
        })
    };
    let base = grey(&model);
    let measured = evaluate(&base);
    assert!(measured.norm >= measured.max && measured.max > 0.0);
    slopes_match(&model, &base, &measured.d_physical, &|physical| {
        evaluate(physical).norm
    });
}

/// Some voxels over their limit and some under it, without and with
/// multipliers (mitcad#6645).
#[test]
fn the_local_limits_sensitivities_match_differences() {
    let model = yielding_cantilever(1.0);
    let grid = model.plan.grid;
    let kept = stress::kept_nodes(&grid, &model.roles);
    let beside = local_limits::beside_kept(&grid, &model.roles, &kept);
    assert!(beside.contains(&true) && beside.contains(&false));
    let centre = stress::centre_stress_matrix(grid.size, model.poisson);
    let base = grey(&model);
    let evaluate = |physical: &[f64], allowed: f64, multipliers: &Multipliers| {
        analysed(&model, physical, |analysis, u| {
            let judged = Judged {
                beside: &beside,
                centre: &centre,
                allowed,
            };
            let mut adjoints = vec![vec![0.0; u.len()]];
            local_limits::measure(
                analysis,
                &judged,
                multipliers,
                physical,
                &[u],
                &mut adjoints,
                &Control::none(),
            )
            .unwrap()
        })
    };
    let mut multipliers = Multipliers::new(1, grid.cell_count());
    // Half of the largest stress there is.
    let allowed = 0.5 * evaluate(&base, 1.0, &multipliers).used;
    for _ in 0..2 {
        let measured = evaluate(&base, allowed, &multipliers);
        assert!((measured.used - 2.0).abs() < 1e-9, "{}", measured.used);
        assert!(measured.value > 0.0);
        slopes_match(&model, &base, &measured.d_physical, &|physical| {
            evaluate(physical, allowed, &multipliers).value
        });
        multipliers.learn(&measured.limits);
    }
}

#[test]
fn a_level_moves_the_surface_evenly() {
    let pipeline = pipeline_with(&[], None, None, None);
    let x = sequence(pipeline.variables(), 0.41);
    let filtered = pipeline.forward(&x, 0.0).filtered;
    let mut before: Option<Vec<f64>> = None;
    for level in [0.7, 0.5, 0.3] {
        let physical = pipeline.at_level(&x, level);
        for (cell, (rho, value)) in physical.iter().zip(&filtered).enumerate() {
            if pipeline.roles()[cell] != Role::Design {
                continue;
            }
            assert!((0.0..=1.0).contains(rho));
            assert_eq!(*rho > 0.5, *value > level, "{rho} {value}");
        }
        // Nothing lost when the level is lower.
        if let Some(before) = &before {
            assert!(before.iter().zip(&physical).all(|(a, b)| b >= a));
        }
        before = Some(physical);
    }
}

#[test]
fn a_minimum_safety_factor_holds_the_stress_during_the_optimisation() {
    // The design without the constraint, its largest stress.
    let settings = TopologySettings {
        volume_fraction: 0.5,
        max_iterations: 150,
        ..TopologySettings::default()
    };
    let free =
        optimise_model(&yielding_cantilever(1.0), &settings, &Control::none(), None).unwrap();
    assert_eq!(free.update, UpdateMethod::OptimalityCriteria);
    assert_eq!(free.stress_limit, None);
    let free_stress = free.history.last().unwrap().stress;
    assert!(free_stress > 0.0);
    // Held at 90 % of that: a yield strength of 1 and its safety factor.
    let limit = 0.9 * free_stress;
    let constrained = TopologySettings {
        min_safety_factor: Some(1.0 / limit),
        ..settings.clone()
    };
    let result = optimise_model(
        &yielding_cantilever(1.0),
        &constrained,
        &Control::none(),
        None,
    )
    .unwrap();
    let last = result.history.last().unwrap();
    eprintln!(
        "stress-constrained cantilever: {:?} after {} iterations; stress {:.4e} (limit {limit:.4e}, free {free_stress:.4e}), compliance {:.4e} (free {:.4e}), volume {:.4}",
        result.status,
        result.history.len(),
        last.stress,
        last.compliance,
        free.compliance(),
        last.volume_fraction
    );
    assert_eq!(result.update, UpdateMethod::Mma);
    assert!((result.stress_limit.unwrap() - limit).abs() < 1e-12 * limit);
    // The stress is held near the limit (the P-norm's scale is adaptive),
    // below the free design's, with no more than the target volume.
    assert!(
        last.stress < 0.97 * free_stress,
        "{} against {free_stress}",
        last.stress
    );
    assert!(
        last.stress < 1.08 * limit,
        "{} against {limit}",
        last.stress
    );
    assert!(
        last.volume_fraction < 0.5 + 0.01,
        "{}",
        last.volume_fraction
    );
    // Without a yield strength the constraint is refused in words.
    let refused = optimise_model(&small_cantilever(), &constrained, &Control::none(), None);
    assert_eq!(
        refused,
        Err(FeaError::Setup(
            "a minimum safety factor needs the material's yield strength".to_owned()
        ))
    );
}

/// The filter goes over the voxels a line at a time (mitcad#6549): each
/// design voxel's density is the weighted mean of its neighbours' over the
/// design space, and the same to the bit with several threads.
#[test]
fn filtered_densities_are_the_weighted_means_of_their_neighbours() {
    let grid_of = |cells: [usize; 3]| VoxelGrid {
        origin: [0.0; 3],
        size: 0.5,
        cells,
    };
    let roles_of = |grid: &VoxelGrid| -> Vec<Role> {
        sequence(grid.cell_count(), 0.6)
            .iter()
            .map(|&v| {
                if v < 0.2 {
                    Role::Void
                } else if v < 0.3 {
                    Role::Solid
                } else {
                    Role::Design
                }
            })
            .collect()
    };
    let radius = 1.3;
    let grid = grid_of([7, 5, 3]);
    let roles = roles_of(&grid);
    let pipeline = Pipeline::new(grid, roles.clone(), &[], None, None, None, radius, 1);
    let x = sequence(pipeline.variables(), 0.15);
    let filtered = pipeline.forward(&x, 0.0).filtered;
    let value = |cell: usize| match roles[cell] {
        Role::Void => 0.0,
        Role::Solid => 1.0,
        Role::Design => x[pipeline.variable_of(cell).unwrap()],
    };
    for cell in 0..grid.cell_count() {
        if roles[cell] != Role::Design {
            assert_eq!(filtered[cell], value(cell), "voxel {cell}");
            continue;
        }
        let centre = grid.cell_centre(grid.cell_coords(cell));
        let (mut sum, mut weights) = (0.0, 0.0);
        for other in 0..grid.cell_count() {
            let at = grid.cell_centre(grid.cell_coords(other));
            let weight = radius - mitcad_vec3::distance(centre, at);
            if weight > 0.0 && roles[other] != Role::Void {
                sum += weight * value(other);
                weights += weight;
            }
        }
        assert!(
            (filtered[cell] - sum / weights).abs() < 1e-12,
            "voxel {cell}: {} and {}",
            filtered[cell],
            sum / weights
        );
    }
    // Enough voxels for more than one thread.
    let grid = grid_of([40, 20, 20]);
    let [one, many] = [1, 8].map(|threads| {
        let roles = roles_of(&grid);
        let pipeline = Pipeline::new(grid, roles, &[], None, None, None, radius, threads);
        let x = sequence(pipeline.variables(), 0.15);
        let densities = pipeline.forward(&x, 2.0);
        let back = pipeline.backward(&densities, &densities.filtered);
        (densities.physical, back)
    });
    assert!(one == many, "the threads change the filter");
}

/// With the filter alone the volume of any design follows from another's
/// and its sensitivities, preserved and void voxels among them, which is
/// what the optimality criteria's bisection takes instead of filtering each
/// candidate (mitcad#6549); not with the projection, milling or overhang.
#[test]
fn the_filter_alone_makes_the_volume_linear() {
    let up = Direction::axis(2, true);
    let milling = Milling {
        direction: up,
        two_sided: false,
    };
    let pipeline = pipeline_with(&[], None, None, None);
    assert!(pipeline.is_linear(0.0) && !pipeline.is_linear(1.0));
    assert!(!pipeline_with(&[], None, Some(milling), None).is_linear(0.0));
    let overhang = Some((up, std::f64::consts::FRAC_PI_4));
    assert!(!pipeline_with(&[], None, None, overhang).is_linear(0.0));
    let volume = |x: &[f64]| -> f64 { pipeline.forward(x, 0.0).physical.iter().sum() };
    let one: Vec<f64> = pipeline
        .roles()
        .iter()
        .map(|role| if *role == Role::Design { 1.0 } else { 0.0 })
        .collect();
    let x = sequence(pipeline.variables(), 0.2);
    let slopes = pipeline.backward(&pipeline.forward(&x, 0.0), &one);
    let other = sequence(pipeline.variables(), 0.8);
    let moved = other.iter().zip(&x).zip(&slopes);
    let expected = volume(&x) + moved.map(|((new, old), v)| v * (new - old)).sum::<f64>();
    let direct = volume(&other);
    assert!((direct - expected).abs() < 1e-11, "{direct} and {expected}");
}
