// SPDX-License-Identifier: MIT
//! What the contact tests share: materials, problems of named bodies,
//! supports, contacts and the direct solver.

use mitcad_fea::{
    BodySetup, Contact, ContactKind, Material, Mesh, Selection, SolverChoice, SolverSettings,
    StaticProblem, Support, SupportKind,
};

pub const STEEL_E: f64 = 210_000.0;

pub fn material(name: &str, youngs_modulus: f64, poisson_ratio: f64) -> Material {
    Material {
        name: name.to_string(),
        youngs_modulus: Some(youngs_modulus),
        poisson_ratio: Some(poisson_ratio),
        density: None,
        yield_strength: None,
    }
}

/// A problem of the mesh's bodies, each with its material (by index).
pub fn problem(mesh: Mesh, bodies: &[(&str, usize)], materials: Vec<Material>) -> StaticProblem {
    StaticProblem {
        mesh,
        bodies: bodies
            .iter()
            .map(|(name, material)| BodySetup {
                name: name.to_string(),
                material: *material,
            })
            .collect(),
        materials,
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

/// Global axes with the given components prescribed.
pub fn displacement(values: [Option<f64>; 3]) -> SupportKind {
    SupportKind::Displacement {
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        values,
    }
}

pub fn contact(name: &str, kind: ContactKind, a: &[u32], b: &[u32], tolerance: f64) -> Contact {
    Contact {
        name: name.to_string(),
        kind,
        sides: [a.to_vec(), b.to_vec()],
        tolerance,
        conductance: None,
    }
}

pub fn direct() -> SolverSettings {
    SolverSettings {
        choice: SolverChoice::Direct,
        ..SolverSettings::default()
    }
}

/// The relative difference of a value from its target.
pub fn relative(value: f64, target: f64) -> f64 {
    (value - target).abs() / target.abs()
}
