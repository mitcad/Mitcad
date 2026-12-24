// SPDX-License-Identifier: MIT
//! The voxel analysis under every optimisation, against the tet10
//! analysis: a solid bar 20 × 4 × 4 held at one end and bent by a force on
//! the other, its compliance on voxels of 1 mm and 0.5 mm against a fine
//! tet10 mesh's. The voxels' error falls as they shrink (the convergence
//! test of section 15's criterion 5): the trilinear brick's extra
//! stiffness in bending shrinks with the square of the voxel's share of
//! the depth.
//!
//! (A bar pulled along its length was the first idea for an exact optimum
//! to compare with; it does not suit SIMP: in a uniform pulled bar every
//! voxel's sensitivity is the same, so nothing tells the optimisation
//! where the fibres should go and it keeps grey material.)

use mitcad_fea::loads::nodal_forces;
use mitcad_fea::topology::{body_volumes, compliance_of, voxel_model};
use mitcad_fea::{Control, SolverSettings, SupportKind, TopologySettings, solve_static};

use crate::common::{box_problem, face_force, on_faces};

const SIZE: [f64; 3] = [20.0, 4.0, 4.0];

fn bent_bar() -> mitcad_fea::StaticProblem {
    let mut problem = box_problem(SIZE, [40, 8, 8]);
    problem.supports = vec![on_faces("Wall", &[0], SupportKind::Fixed)];
    problem.loads = vec![face_force("Tip", &[1], [0.0, -10.0, 0.0])];
    problem
}

/// The bar's compliance on voxels of side `h`, every voxel solid.
fn voxel_compliance(problem: &mitcad_fea::StaticProblem, h: f64) -> f64 {
    let settings = TopologySettings {
        voxel_size: Some(h),
        preserve_offset: Some(0.0),
        ..TopologySettings::default()
    };
    let model = voxel_model(problem, &settings, &[]).expect("a voxel model");
    assert_eq!(
        model.plan.grid.cells,
        SIZE.map(|s| (s / h).round() as usize)
    );
    let solid = vec![1.0; model.plan.grid.cell_count()];
    compliance_of(&model, &solid, 1e-10, &Control::none()).expect("solves")
}

#[test]
fn the_voxel_analysis_converges_to_the_tet10_one() {
    let problem = bent_bar();
    // The tet10 reference: the loads' work.
    let solution =
        solve_static(&problem, &SolverSettings::default(), &Control::none()).expect("solves");
    let density = |_: usize| Ok(1.0);
    let forces = nodal_forces(&problem.mesh, &problem.loads[0], &density).expect("forces");
    let reference: f64 = forces
        .iter()
        .zip(&solution.cases[0].displacement)
        .map(|(f, u)| f[0] * u[0] + f[1] * u[1] + f[2] * u[2])
        .sum();
    assert!(reference > 0.0);
    let coarse = (voxel_compliance(&problem, 1.0) - reference) / reference;
    let fine = (voxel_compliance(&problem, 0.5) - reference) / reference;
    assert!(
        fine.abs() < coarse.abs(),
        "errors {coarse} (1 mm) and {fine} (0.5 mm)"
    );
    assert!(fine.abs() < 0.05, "error {fine} on 0.5 mm voxels");
}

/// The bar on a tet10 mesh much coarser than the voxels (mitcad#3281): its
/// wall holds every voxel node on it and its tip force is spread over the
/// tip, so that its voxels solve as the finely meshed bar's do. (Carried
/// from the coarse mesh's nodes alone, the wall was held at nine points
/// and the force put on five, and the voxels came out far more
/// compliant than the same shape solved as a body.)
#[test]
fn a_coarse_mesh_holds_and_loads_its_faces_on_every_voxel() {
    let mut coarse = box_problem(SIZE, [2, 1, 1]);
    coarse.supports = bent_bar().supports;
    coarse.loads = bent_bar().loads;
    let settings = TopologySettings {
        voxel_size: Some(0.5),
        preserve_offset: Some(0.0),
        ..TopologySettings::default()
    };
    let model = voxel_model(&coarse, &settings, &[]).expect("a voxel model");
    let grid = model.plan.grid;
    // Every node of the wall at x = 0, and none elsewhere.
    let wall = (0..grid.node_count())
        .filter(|&n| grid.node_coords(n)[0] == 0)
        .count();
    assert_eq!(wall, 9 * 9);
    assert_eq!(model.supports.nodes.len(), wall);
    assert!(
        model
            .supports
            .nodes
            .iter()
            .all(|&n| grid.node_coords(n)[0] == 0)
    );
    // The force, all of it, on every node of the tip (a load below a
    // relative 1e-12 of the largest is round-off, not a load).
    let f = &model.forces[0];
    let largest = f.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let loaded = (0..grid.node_count())
        .filter(|&n| f[3 * n + 1].abs() > 1e-12 * largest)
        .collect::<Vec<_>>();
    let off_tip: Vec<String> = loaded
        .iter()
        .filter(|&&n| grid.node_coords(n)[0] != grid.cells[0])
        .take(12)
        .map(|&n| format!("{:?} {:e}", grid.node_coords(n), f[3 * n + 1]))
        .collect();
    assert_eq!(
        loaded.len(),
        9 * 9,
        "loaded nodes off the tip (x of the tip {}): {off_tip:?}",
        grid.cells[0]
    );
    assert!(
        loaded
            .iter()
            .all(|&n| grid.node_coords(n)[0] == grid.cells[0])
    );
    let total: f64 = (0..grid.node_count()).map(|n| f[3 * n + 1]).sum();
    assert!((total + 10.0).abs() < 1e-9, "total {total}");
    // The same compliance as the finely meshed bar's voxels.
    let solid = vec![1.0; grid.cell_count()];
    let compliance = compliance_of(&model, &solid, 1e-10, &Control::none()).expect("solves");
    let fine = voxel_compliance(&bent_bar(), 0.5);
    assert!(
        (compliance - fine).abs() < 0.02 * fine,
        "coarse mesh {compliance}, fine mesh {fine}"
    );
}

/// The voxels across the thickness of a 100 × 60 × 5 mm plate, their side,
/// and the volumes of the plate and of its voxels.
fn plate_on_voxels(size: Option<f64>, symmetry: Vec<(usize, f64)>) -> (usize, f64, f64, f64) {
    let mut problem = box_problem([100.0, 60.0, 5.0], [10, 6, 1]);
    problem.supports = vec![on_faces("Wall", &[0], SupportKind::Fixed)];
    problem.loads = vec![face_force("Tip", &[1], [0.0, 0.0, -10.0])];
    let settings = TopologySettings {
        voxel_size: size,
        symmetry,
        ..TopologySettings::default()
    };
    let model = voxel_model(&problem, &settings, &[]).expect("a voxel model");
    let grid = model.plan.grid;
    let (body, voxels) = body_volumes(&problem, &grid);
    (grid.cells[2], grid.size, body, voxels)
}

/// The plate is 5 mm thick and 100 · 60 · 5 = 30 000 mm³, on voxels of the
/// automatic size too (5.56 mm and 33 600 mm³ when the size was not made to
/// divide its thickness), with a symmetry plane in its middle and without.
#[test]
fn a_plate_keeps_its_thickness_on_voxels_of_the_automatic_size() {
    for symmetry in [Vec::new(), vec![(2, 2.5)]] {
        let (across, size, body, voxels) = plate_on_voxels(None, symmetry);
        assert!(
            (across as f64 * size - 5.0).abs() < 1e-9,
            "{across} voxels of {size} mm"
        );
        assert!((body - 30_000.0).abs() < 1e-6, "{body}");
        assert!((voxels - 30_000.0).abs() < 1e-6, "{voxels}");
    }
}

/// A given size is kept: three voxels of 2 mm make the plate 6 mm thick,
/// 100 · 60 · 6 = 36 000 mm³, which the volumes tell.
#[test]
fn a_given_voxel_size_tells_how_much_thicker_a_plate_becomes() {
    let (_, size, body, voxels) = plate_on_voxels(Some(2.0), Vec::new());
    assert_eq!(size, 2.0);
    assert!((body - 30_000.0).abs() < 1e-6, "{body}");
    assert!((voxels - 36_000.0).abs() < 1e-6, "{voxels}");
}
