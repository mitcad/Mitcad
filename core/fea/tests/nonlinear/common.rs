// SPDX-License-Identifier: MIT
//! What the nonlinear tests share: the material, the problem of one body,
//! supports and loads by face tag, a node by its place.

#![allow(dead_code)]

use mitcad_fea::{
    BodySetup, Load, LoadKind, Material, Mesh, Selection, SolverChoice, SolverSettings,
    StaticProblem, Support, SupportKind,
};

pub const E: f64 = 200_000.0;
pub const NU: f64 = 0.3;
pub const YIELD: f64 = 250.0;
pub const GLOBAL: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub fn steel() -> Material {
    Material {
        name: "Steel".to_string(),
        youngs_modulus: Some(E),
        poisson_ratio: Some(NU),
        density: Some(7.85e-9),
        yield_strength: Some(YIELD),
    }
}

pub fn problem(mesh: Mesh, name: &str) -> StaticProblem {
    StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: name.to_string(),
            material: 0,
        }],
        materials: vec![steel()],
        ..StaticProblem::default()
    }
}

pub fn support(name: &str, faces: &[u32], kind: SupportKind) -> Support {
    Support {
        name: name.to_string(),
        selection: Selection::faces(faces),
        kind,
    }
}

pub fn load(name: &str, kind: LoadKind) -> Load {
    Load {
        name: name.to_string(),
        kind,
    }
}

pub fn direct() -> SolverSettings {
    SolverSettings {
        choice: SolverChoice::Direct,
        ..SolverSettings::default()
    }
}

/// The node nearest `point`.
pub fn node_at(mesh: &Mesh, point: [f64; 3]) -> usize {
    let distance = |p: &[f64; 3]| (0..3).map(|k| (p[k] - point[k]).powi(2)).sum::<f64>();
    (0..mesh.nodes.len())
        .min_by(|a, b| distance(&mesh.nodes[*a]).total_cmp(&distance(&mesh.nodes[*b])))
        .expect("a mesh with nodes")
}

pub fn close(actual: f64, expected: f64, relative: f64) -> bool {
    (actual - expected).abs() <= relative * expected.abs().max(f64::MIN_POSITIVE)
}
