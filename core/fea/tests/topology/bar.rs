// SPDX-License-Identifier: MIT
//! The voxels under every optimisation: a solid bar 20 × 4 × 4 held at one
//! end and bent by a force on the other keeps its supports, its load and its
//! compliance whatever tet10 mesh it was given on, and a plate keeps its
//! thickness.
//!
//! (A bar pulled along its length was the first idea for an exact optimum
//! to compare with; it does not suit SIMP: in a uniform pulled bar every
//! voxel's sensitivity is the same, so nothing tells the optimisation
//! where the fibres should go and it keeps grey material.)
use std::collections::HashMap;

use mitcad_fea::mesh::{BoundaryFace, TET10_FACES};
use mitcad_fea::topology::{
    Role, RoundedWall, VoxelGrid, body_volumes, compliance_of, filled_faces, rounded_wall,
    voxel_model,
};
use mitcad_fea::{Control, SupportKind, TopologySettings};

use crate::common::{box_problem, box_surface, face_force, on_faces};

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
fn plate_on_voxels(symmetry: Vec<(usize, f64)>) -> (usize, f64, f64, f64) {
    let mut problem = box_problem([100.0, 60.0, 5.0], [10, 6, 1]);
    problem.supports = vec![on_faces("Wall", &[0], SupportKind::Fixed)];
    problem.loads = vec![face_force("Tip", &[1], [0.0, 0.0, -10.0])];
    let settings = TopologySettings {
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
        let (across, size, body, voxels) = plate_on_voxels(symmetry);
        assert!(
            (across as f64 * size - 5.0).abs() < 1e-9,
            "{across} voxels of {size} mm"
        );
        assert!((body - 30_000.0).abs() < 1e-6, "{body}");
        assert!((voxels - 30_000.0).abs() < 1e-6, "{voxels}");
    }
}

/// Plates of 5 and 3 mm on voxels of 2 mm are 6 and 2 mm thick there: 1.73
/// and 0.30 times as stiff in bending (by the cube), in the same volume
/// (mitcad#6634). The one further off is told; two plates of 5 and 7 mm lying
/// on each other are one of 12 mm, and as thick on the voxels.
#[test]
fn a_wall_the_voxels_round_is_told_when_the_volume_hides_it() {
    let grid = VoxelGrid {
        origin: [0.0, 0.0, -0.5],
        size: 2.0,
        cells: [20, 10, 7],
    };
    let mut problem = box_problem([40.0, 20.0, 12.0], [10, 5, 12]);
    let height = |problem: &mitcad_fea::StaticProblem, element: usize| {
        let mesh = &problem.mesh;
        let nodes = mesh.elements[element].nodes;
        nodes[..4].iter().map(|&n| mesh.nodes[n][2]).sum::<f64>() / 4.0
    };
    let gap: Vec<bool> = (0..problem.mesh.elements.len())
        .map(|e| (5.0..9.0).contains(&height(&problem, e)))
        .collect();
    let mut whole = problem.clone();
    let mut in_gap = gap.iter();
    problem
        .mesh
        .elements
        .retain(|_| in_gap.next() == Some(&false));
    let (body, voxels) = body_volumes(&problem, &grid);
    assert!((body - 6400.0).abs() < 1e-6 && (voxels - 6400.0).abs() < 1e-6);
    let wall = rounded_wall(&problem, &grid).expect("a wall");
    assert!((wall.thickness - 5.0).abs() < 1e-9, "{wall:?}");
    assert_eq!(wall.on_voxels, 6.0);
    // The same block in two bodies, whole.
    let upper: Vec<bool> = (0..whole.mesh.elements.len())
        .map(|e| height(&whole, e) > 5.0)
        .collect();
    for (element, upper) in whole.mesh.elements.iter_mut().zip(upper) {
        element.body = usize::from(upper);
    }
    whole.bodies.push(whole.bodies[0].clone());
    assert_eq!(rounded_wall(&whole, &grid), None::<RoundedWall>);
}

/// A 6 × 6 × 2 mm plate with a square hole through it from `low` to `high`
/// along X and Y, whose walls are the face 9.
fn plate_with_a_hole(low: f64, high: f64) -> mitcad_fea::StaticProblem {
    let mut problem = box_problem([6.0, 6.0, 2.0], [15, 15, 2]);
    problem.supports = vec![on_faces("Wall", &[0], SupportKind::Fixed)];
    problem.loads = vec![face_force("Tip", &[1], [0.0, -10.0, 0.0])];
    let mesh = &mut problem.mesh;
    let stays: Vec<bool> = (0..mesh.elements.len())
        .map(|e| {
            let corners = mesh.elements[e].nodes;
            (0..2).any(|d| {
                let at = corners[..4].iter().map(|&n| mesh.nodes[n][d]).sum::<f64>() / 4.0;
                at < low || at > high
            })
        })
        .collect();
    let mut index = 0;
    let moved: Vec<usize> = stays
        .iter()
        .map(|stays| {
            index += usize::from(*stays);
            index.saturating_sub(1)
        })
        .collect();
    mesh.faces.retain(|face| stays[face.element]);
    for face in &mut mesh.faces {
        face.element = moved[face.element];
    }
    let mut stays = stays.into_iter();
    mesh.elements.retain(|_| stays.next() == Some(true));
    mesh.edges.clear();
    mesh.vertices.clear();
    // Without the nodes that were only the hole's.
    let old = std::mem::take(&mut mesh.nodes);
    let mut renumbered: HashMap<usize, usize> = HashMap::new();
    for node in mesh.elements.iter_mut().flat_map(|e| &mut e.nodes) {
        *node = *renumbered.entry(*node).or_insert_with(|| {
            mesh.nodes.push(old[*node]);
            mesh.nodes.len() - 1
        });
    }
    // What only one element has and no face names: the hole's walls.
    let mut sides: HashMap<[usize; 3], Vec<(usize, usize)>> = HashMap::new();
    for (element, own) in mesh.elements.iter().enumerate() {
        for (local, face) in TET10_FACES.iter().enumerate() {
            let mut key = [face[0], face[1], face[2]].map(|n| own.nodes[n]);
            key.sort_unstable();
            sides.entry(key).or_default().push((element, local));
        }
    }
    for of in sides.into_values() {
        if let [(element, local)] = of[..]
            && !mesh
                .faces
                .iter()
                .any(|f| f.element == element && f.local == local)
        {
            mesh.faces.push(BoundaryFace {
                element,
                local,
                face: 9,
            });
        }
    }
    problem
}

/// A hole of 0.4 mm between the centres of voxels of 1 mm is filled on them,
/// one of 1.2 mm round a centre is not; an obstacle of 0.4 mm there empties
/// every voxel it passes through (mitcad#6634).
#[test]
fn what_is_thinner_than_a_voxel_is_told_or_kept_empty() {
    let settings = TopologySettings {
        voxel_size: Some(1.0),
        preserve_offset: Some(0.0),
        ..TopologySettings::default()
    };
    let thin = plate_with_a_hole(4.0, 4.4);
    let empty = |model: &mitcad_fea::topology::VoxelModel| {
        let of = |role: &&Role| **role == Role::Void;
        model.roles.iter().filter(of).count()
    };
    let model = voxel_model(&thin, &settings, &[]).expect("a voxel model");
    let outside = model.plan.grid.cell_count() - 6 * 6 * 2;
    assert_eq!(
        (empty(&model) - outside, filled_faces(&thin, &model)),
        (0, 1)
    );
    let rod = box_surface([4.0, 4.0, -1.0], [4.4, 4.4, 3.0]);
    let model = voxel_model(&thin, &settings, &[rod]).expect("a voxel model");
    assert_eq!(
        (empty(&model) - outside, filled_faces(&thin, &model)),
        (2, 0)
    );
    let wide = plate_with_a_hole(3.2, 4.4);
    let model = voxel_model(&wide, &settings, &[]).expect("a voxel model");
    assert_eq!(
        (empty(&model) - outside, filled_faces(&wide, &model)),
        (2, 0)
    );
}
