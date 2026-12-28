// SPDX-License-Identifier: MIT
//! What the topology tests share: the material, the problem of one box,
//! supports and loads by tag, the design's densities by voxel.

#![allow(dead_code)]

use mitcad_fea::topology::TopologyResult;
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

/// The global axes.
pub const GLOBAL: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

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
/// The edge tag of the structured box (`support/mod.rs`) along Z at
/// (x = end, y = 0).
pub const EDGE_Z_RIGHT_BOTTOM: u32 = 19;

/// A box's closed surface, facing out.
pub fn box_surface(low: [f64; 3], high: [f64; 3]) -> Vec<[[f64; 3]; 3]> {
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
