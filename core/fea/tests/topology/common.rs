// SPDX-License-Identifier: MIT
//! What the topology tests share: the material, the problem of one box,
//! supports and loads by tag, the design's densities by voxel.

#![allow(dead_code)]

use mitcad_fea::topology::{Role, TopologyResult};
use mitcad_fea::{
    BodySetup, Load, LoadKind, Material, Selection, StaticProblem, Support, SupportKind, Target,
};

use crate::support::block;

/// The SIMP papers' material: Young's modulus 1, Poisson's ratio 0.3.
pub fn unit_material() -> Material {
    Material {
        name: "Unit".to_string(),
        youngs_modulus: Some(1.0),
        poisson_ratio: Some(0.3),
        density: None,
        yield_strength: None,
    }
}

/// A box from the origin to `size`, `n` tet10 cells, as the design space.
pub fn box_problem(size: [f64; 3], n: [usize; 3]) -> StaticProblem {
    StaticProblem {
        mesh: block(size, n),
        bodies: vec![BodySetup {
            name: "Space".to_string(),
            material: 0,
        }],
        materials: vec![unit_material()],
        ..StaticProblem::default()
    }
}

pub fn on_faces(name: &str, faces: &[u32], kind: SupportKind) -> Support {
    Support {
        name: name.to_string(),
        selection: Selection::faces(faces),
        kind,
    }
}

pub fn on_edges(name: &str, edges: &[u32], kind: SupportKind) -> Support {
    Support {
        name: name.to_string(),
        selection: Selection {
            edges: edges.to_vec(),
            ..Selection::default()
        },
        kind,
    }
}

/// The global axes.
pub const GLOBAL: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A support holding Y only.
pub fn roller_y() -> SupportKind {
    SupportKind::Displacement {
        axes: GLOBAL,
        values: [None, Some(0.0), None],
    }
}

pub fn edge_force(name: &str, edges: &[u32], force: [f64; 3]) -> Load {
    Load {
        name: name.to_string(),
        kind: LoadKind::Force {
            target: Target::Edges(edges.to_vec()),
            force,
        },
    }
}

pub fn face_force(name: &str, faces: &[u32], force: [f64; 3]) -> Load {
    Load {
        name: name.to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(faces.to_vec()),
            force,
        },
    }
}

/// The density of the voxel at `[i, j, k]`.
pub fn density_at(result: &TopologyResult, ijk: [usize; 3]) -> f64 {
    result.density[result.grid.cell_index(ijk)]
}

/// The share of the design voxels with a density between 0.1 and 0.9.
pub fn grey_share(result: &TopologyResult) -> f64 {
    let design: Vec<f64> = result
        .density
        .iter()
        .zip(&result.roles)
        .filter(|(_, role)| **role == Role::Design)
        .map(|(d, _)| *d)
        .collect();
    design.iter().filter(|d| **d > 0.1 && **d < 0.9).count() as f64 / design.len() as f64
}

/// Edge tags of the structured box (`support/mod.rs`): along Z at
/// (x = 0, y = top), at (x = end, y = 0), at (x = end, y = top).
pub const EDGE_Z_LEFT_TOP: u32 = 20;
pub const EDGE_Z_RIGHT_BOTTOM: u32 = 19;
pub const EDGE_Z_RIGHT_TOP: u32 = 21;
