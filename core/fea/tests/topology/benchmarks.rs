// SPDX-License-Identifier: MIT
//! The benchmarks of the SIMP papers (mitcad#1335 section 16, phase 7;
//! mitcad#3281, mitcad#4810).
//!
//! **The MBB beam against its published compliances** (Andreassen,
//! Clausen, Schevenels, Lazarov and Sigmund, "Efficient topology
//! optimization in MATLAB using 88 lines of code", 2011, figure 3): half
//! of the beam, volume fraction 0.5, penalty 3, Young's modulus 1 (the void
//! 10⁻⁹ of it), Poisson's ratio 0.3, the density filter with a radius of
//! 0.04 times the width, the optimality criteria method with a move limit
//! of 0.2, done when no variable changes by more than 0.01; a unit load
//! down at the top of the symmetry line, which slides, and a roller at the
//! bottom of the far end. The paper's density-filtered designs have the
//! compliances 233.71 on 60 × 20 elements (radius 2.4), 235.73 on 150 × 50
//! (radius 6) and 238.31 on 300 × 100: rising a little as the mesh is
//! refined, the same topology finer. Its elements are bilinear squares in
//! plane stress; the voxel model here is the same discretisation: one
//! layer of voxels held across it on both faces (every node's Z), which
//! makes the trilinear brick the bilinear square in plane strain, with the
//! material that turns plane strain into the paper's plane stress
//! (`E′ = E (1 + 2ν) / (1 + ν)²`, `ν′ = ν / (1 + ν)`), the load and the
//! roller split between the layer's two faces. Our method with the
//! projection off is the paper's density filter variant, so its
//! compliance is held to the published one within 1 % (criterion 5 of
//! mitcad#1335 section 15 for a displacement-like value) on both meshes,
//! rising from the coarse one to the finer as the paper's does, with the
//! same shape: a top chord over the load, a bottom chord to the roller,
//! holes between them.
//!
//! The paper's Heaviside variant (its figure 8, 189.14 on 60 × 20) uses
//! Guest's exponential projection with β up to 512 and a smaller filter;
//! our projection is Wang, Lazarov and Sigmund's `tanh` form with β up to
//! 16, so that variant's value is not ours to compare: the default method
//! on the MBB beam made of a meshed slab (its back face sliding, near plane
//! stress) is held to the range of the paper's designs and their chords.
//!
//! **The cantilever** of the 3D code (Liu and Tovar, "An efficient 3D
//! topology optimization code written in Matlab", 2014: 60 × 20 × 4
//! elements, volume fraction 0.3, held at one end, a unit line load along
//! the lower edge of the other): that paper shows the design, not its
//! compliance, so the test checks its symmetry, the couple at the wall and
//! that it beats a beam of more volume.

use mitcad_fea::topology::multigrid::NodeSupports;
use mitcad_fea::topology::{Role, TopologyStatus, VoxelModel, grid, optimise, voxel_model};
use mitcad_fea::{Control, SupportKind, TopologySettings, topology};

use crate::common::{
    EDGE_Z_LEFT_TOP, EDGE_Z_RIGHT_BOTTOM, box_problem, density_at, edge_force, grey_share,
    on_edges, on_faces, roller_y,
};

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
fn mbb_beam_has_the_published_compliance_and_converges_with_the_mesh() {
    const PUBLISHED: [(usize, usize, f64); 2] = [(60, 20, 233.71), (150, 50, 235.73)];
    let mut compliances = Vec::new();
    for (nelx, nely, published) in PUBLISHED {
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
        compliances.push(compliance);
    }
    // Refined, the compliance rises a little, as the paper's does (233.71
    // to 235.73): the same design resolved more finely.
    assert!(
        compliances[1] > compliances[0] && compliances[1] < 1.03 * compliances[0],
        "{compliances:?}"
    );
}

#[test]
fn mbb_beam_with_the_projection_lies_in_the_papers_range() {
    let mut problem = box_problem([60.0, 20.0, 1.0], [60, 20, 1]);
    problem.supports = vec![
        // The symmetry line and the slab's back face slide.
        on_faces("Symmetry", &[0], SupportKind::Frictionless),
        on_faces("Back", &[4], SupportKind::Frictionless),
        on_edges("Roller", &[EDGE_Z_RIGHT_BOTTOM], roller_y()),
    ];
    problem.loads = vec![edge_force("Load", &[EDGE_Z_LEFT_TOP], [0.0, -1.0, 0.0])];
    let settings = TopologySettings {
        volume_fraction: 0.5,
        voxel_size: Some(1.0),
        filter_radius: Some(1.5),
        preserve_offset: Some(0.0),
        max_iterations: 400,
        ..TopologySettings::default()
    };
    let result = optimise(&problem, &settings, &[], &Control::none(), None).expect("optimises");
    assert_eq!(result.grid.cells[1], 20);
    let last = result.history.last().unwrap();
    assert!(
        (last.volume_fraction - 0.5).abs() < 0.005,
        "volume fraction {}",
        last.volume_fraction
    );
    assert!(grey_share(&result) < 0.1, "grey {}", grey_share(&result));
    let compliance = result.compliance();
    assert!(
        (180.0..260.0).contains(&compliance),
        "compliance {compliance} outside the papers' range"
    );
    // The chords: the top row over the load's half, the bottom row over
    // the roller's.
    let mean = |row: usize, columns: std::ops::Range<usize>| {
        let count = columns.len() as f64;
        columns
            .map(|i| density_at(&result, [i, row, 0]))
            .sum::<f64>()
            / count
    };
    assert!(mean(19, 0..30) > 0.7, "top chord {}", mean(19, 0..30));
    assert!(mean(0, 30..60) > 0.7, "bottom chord {}", mean(0, 30..60));
    // Holes between them: a good part of the design is void.
    let void = result
        .density
        .iter()
        .zip(&result.roles)
        .filter(|(d, r)| **r == Role::Design && **d < 0.1)
        .count();
    assert!(void as f64 > 0.35 * (60 * 20) as f64, "{void} void voxels");
    // Compliance fell from the uniform start to the end.
    assert!(compliance < 0.5 * result.history[0].compliance);
}

#[test]
fn cantilever_is_symmetric_and_beats_a_beam_of_more_volume() {
    let mut problem = box_problem([60.0, 20.0, 4.0], [30, 10, 2]);
    problem.supports = vec![on_faces("Wall", &[0], SupportKind::Fixed)];
    problem.loads = vec![edge_force("Load", &[EDGE_Z_RIGHT_BOTTOM], [0.0, -1.0, 0.0])];
    let settings = TopologySettings {
        volume_fraction: 0.3,
        voxel_size: Some(1.0),
        filter_radius: Some(1.5),
        preserve_offset: Some(0.0),
        symmetry: vec![(2, 2.0)],
        max_iterations: 300,
        ..TopologySettings::default()
    };
    let model = voxel_model(&problem, &settings, &[]).expect("a voxel model");
    assert_eq!(model.plan.mirror[2], Some(2));
    let result =
        topology::optimise_model(&model, &settings, &Control::none(), None).expect("optimises");
    assert_ne!(result.status, TopologyStatus::Stopped);
    // Mirror images across the plane z = 2.
    for k in 0..2 {
        for j in 0..20 {
            for i in 0..60 {
                let (a, b) = (
                    density_at(&result, [i, j, k]),
                    density_at(&result, [i, j, 3 - k]),
                );
                assert!((a - b).abs() < 1e-12, "voxel {i} {j} {k}: {a} and {b}");
            }
        }
    }
    let last = result.history.last().unwrap();
    assert!((last.volume_fraction - 0.3).abs() < 0.005);
    // A beam six voxels deep along the bottom, from the wall to the load,
    // with the preserved voxels: more volume than the result.
    let grid = result.grid;
    let beam: Vec<f64> = (0..grid.cell_count())
        .map(|cell| {
            let [_, j, _] = grid.cell_coords(cell);
            match model.roles[cell] {
                Role::Void => 0.0,
                Role::Solid => 1.0,
                Role::Design => {
                    if j < 6 {
                        1.0
                    } else {
                        0.0
                    }
                }
            }
        })
        .collect();
    let beam_volume: f64 = beam.iter().sum::<f64>() / (60.0 * 20.0 * 4.0);
    assert!(beam_volume >= last.volume_fraction);
    let beam_compliance =
        topology::compliance_of(&model, &beam, 1e-8, &Control::none()).expect("solves");
    assert!(
        result.compliance() < 0.5 * beam_compliance,
        "{} against the beam's {beam_compliance}",
        result.compliance()
    );
    // The optimised design analysed again as it is gives its compliance.
    let again =
        topology::compliance_of(&model, &result.density, 1e-8, &Control::none()).expect("solves");
    assert!((again - result.compliance()).abs() < 1e-4 * again);
    // Material at the wall's top and bottom: the couple that holds the
    // load.
    let mean = |row: usize| {
        (0..10)
            .map(|i| density_at(&result, [i, row, 0]))
            .sum::<f64>()
            / 10.0
    };
    assert!(mean(19) > 0.6 && mean(0) > 0.6, "{} {}", mean(19), mean(0));
}
