// SPDX-License-Identifier: MIT
//! The benchmark of the SIMP papers (mitcad#1335 section 16, phase 7;
//! mitcad#3281, mitcad#4810).
//!
//! **The MBB beam against its published compliance** (Andreassen, Clausen,
//! Schevenels, Lazarov and Sigmund, "Efficient topology optimization in MATLAB
//! using 88 lines of code", 2011, figure 3): half of the beam, volume fraction
//! 0.5, penalty 3, Young's modulus 1 (the void 10⁻⁹ of it), Poisson's ratio
//! 0.3, the density filter with a radius of 0.04 times the width, the
//! optimality criteria method with a move limit of 0.2, done when no variable
//! changes by more than 0.01; a unit load down at the top of the symmetry line,
//! which slides, and a roller at the bottom of the far end. The paper's
//! density-filtered design has the compliance 233.71 on 60 × 20 elements
//! (radius 2.4). Its elements are bilinear squares in plane stress; the voxel
//! model here is the same discretisation: one layer of voxels held across it on
//! both faces (every node's Z), which makes the trilinear brick the bilinear
//! square in plane strain, with the material that turns plane strain into the
//! paper's plane stress (`E′ = E (1 + 2ν) / (1 + ν)²`, `ν′ = ν / (1 + ν)`), the
//! load and the roller split between the layer's two faces. Our method with the
//! projection off is the paper's density filter variant, so its compliance is
//! held to the published one within 1 % (criterion 5 of mitcad#1335 section 15
//! for a displacement-like value), with the same shape: a top chord over the
//! load, a bottom chord to the roller, holes between them.
//!
//! The paper's Heaviside variant (its figure 8, 189.14 on 60 × 20) uses
//! Guest's exponential projection with β up to 512 and a smaller filter;
//! our projection is Wang, Lazarov and Sigmund's `tanh` form with β up to
//! 16, so that variant's value is not ours to compare.

use mitcad_fea::topology::multigrid::NodeSupports;
use mitcad_fea::topology::{Role, TopologyStatus, VoxelModel, grid};
use mitcad_fea::{Control, TopologySettings, topology};

use crate::common::density_at;

/// The MBB beam of `nelx` × `nely` elements as the 88-line code
/// discretises it (see the module).
fn mbb_beam(nelx: usize, nely: usize) -> VoxelModel {
    let plan = grid::plan([0.0; 3], [nelx as f64, nely as f64, 1.0], 1.0, &[]).unwrap();
    let grid = plan.grid;
    assert_eq!(grid.origin, [0.0; 3]);
    assert_eq!(grid.cells[2], 1);
    let mut roles = vec![Role::Void; grid.cell_count()];
    for j in 0..nely {
        for i in 0..nelx {
            roles[grid.cell_index([i, j, 0])] = Role::Design;
        }
    }
    let dims = grid.node_dims();
    let mut supports = NodeSupports::new(grid.node_count());
    for k in 0..dims[2] {
        for j in 0..dims[1] {
            for i in 0..dims[0] {
                // Every node held across the layer; the symmetry line in
                // X; the roller in Y.
                let mut held = vec![[0.0, 0.0, 1.0]];
                if i == 0 {
                    held.push([1.0, 0.0, 0.0]);
                }
                if i == nelx && j == 0 {
                    held.push([0.0, 1.0, 0.0]);
                }
                supports.hold(grid.node_index([i, j, k]), &held);
            }
        }
    }
    // The unit load at the top of the symmetry line, half on each face.
    let mut force = vec![0.0; 3 * grid.node_count()];
    for k in 0..2 {
        force[3 * grid.node_index([0, nely, k]) + 1] = -0.5;
    }
    let (e, nu) = (1.0, 0.3);
    VoxelModel {
        plan,
        roles,
        forces: vec![force],
        supports,
        youngs: e * (1.0 + 2.0 * nu) / ((1.0 + nu) * (1.0 + nu)),
        poisson: nu / (1.0 + nu),
        yield_strength: None,
    }
}

/// The 88-line code's density filter variant on the MBB beam of `nelx` ×
/// `nely` elements: the design and its compliance.
fn published_variant(nelx: usize, nely: usize) -> topology::TopologyResult {
    let model = mbb_beam(nelx, nely);
    let settings = TopologySettings {
        volume_fraction: 0.5,
        filter_radius: Some(0.04 * nelx as f64),
        projection: false,
        tolerance: 0.01,
        max_iterations: 1000,
        solver_tolerance: 1e-8,
        ..TopologySettings::default()
    };
    let result =
        topology::optimise_model(&model, &settings, &Control::none(), None).expect("optimises");
    let last = result.history.last().unwrap();
    eprintln!(
        "MBB beam {nelx} × {nely}, density filter: {:?} after {} iterations; compliance {:.4}, volume {:.4}, change {:.4}",
        result.status,
        result.history.len(),
        last.compliance,
        last.volume_fraction,
        last.change
    );
    result
}

/// The mean density of row `row` over the columns `columns`.
fn row_mean(result: &topology::TopologyResult, row: usize, columns: std::ops::Range<usize>) -> f64 {
    let count = columns.len() as f64;
    columns
        .map(|i| density_at(result, [i, row, 0]))
        .sum::<f64>()
        / count
}

#[test]
fn mbb_beam_has_the_published_compliance() {
    let (nelx, nely, published) = (60, 20, 233.71);
    let result = published_variant(nelx, nely);
    assert_ne!(result.status, TopologyStatus::Stopped);
    let last = result.history.last().unwrap();
    assert!(
        (last.volume_fraction - 0.5).abs() < 0.002,
        "volume fraction {}",
        last.volume_fraction
    );
    let compliance = result.compliance();
    let error = compliance / published - 1.0;
    assert!(
        error.abs() < 0.01,
        "{nelx} × {nely}: compliance {compliance}, published {published} ({:+.2} %)",
        100.0 * error
    );
    // The paper's shape: a top chord over the load's half, a bottom
    // chord over the roller's, holes between them.
    let top = row_mean(&result, nely - 1, 0..nelx / 2);
    let bottom = row_mean(&result, 0, nelx / 2..nelx);
    assert!(top > 0.6 && bottom > 0.6, "chords {top} {bottom}");
    let void = result
        .density
        .iter()
        .zip(&result.roles)
        .filter(|(d, r)| **r == Role::Design && **d < 0.1)
        .count();
    assert!(
        void as f64 > 0.25 * (nelx * nely) as f64,
        "{void} void voxels"
    );
}
