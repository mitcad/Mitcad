// SPDX-License-Identifier: MIT
//! What the phase 6 tests share: a steel, members split into elements,
//! node supports.

#![allow(dead_code)]

use mitcad_fea::{
    BeamElement, Control, Material, Member, SectionProperties, SectionShape, SolverSettings,
    StructuralProblem, StructuralSolution, StructuralSupport, section_properties, solve_structure,
};

pub const E: f64 = 210_000.0;
pub const NU: f64 = 0.3;

pub fn steel() -> Material {
    Material {
        name: "Steel".to_owned(),
        youngs_modulus: Some(E),
        poisson_ratio: Some(NU),
        density: Some(7.85e-9),
        yield_strength: Some(250.0),
    }
}

pub fn material(nu: f64) -> Material {
    Material {
        poisson_ratio: Some(nu),
        ..steel()
    }
}

pub fn shear_modulus(nu: f64) -> f64 {
    E / (2.0 * (1.0 + nu))
}

pub fn rectangle(width: f64, height: f64) -> SectionProperties {
    section_properties(
        &SectionShape::rectangle(width, height),
        None,
        &Control::none(),
    )
    .expect("the section's properties")
}

pub fn relative(value: f64, expected: f64) -> f64 {
    (value - expected).abs() / expected.abs()
}

/// Adds a member from node `a` to a new or existing node at `b`, split
/// into `pieces` elements; returns the nodes along it.
pub fn add_member(
    problem: &mut StructuralProblem,
    name: &str,
    a: usize,
    b: [f64; 3],
    pieces: usize,
    section: usize,
    section_y: [f64; 3],
) -> Vec<usize> {
    let member = problem.members.len();
    problem.members.push(Member {
        name: name.to_owned(),
        material: 0,
        section,
        section_y,
    });
    let start = problem.nodes[a];
    let end = node_at(problem, b);
    let mut nodes = vec![a];
    for k in 1..pieces {
        let t = k as f64 / pieces as f64;
        problem.nodes.push([
            start[0] + t * (b[0] - start[0]),
            start[1] + t * (b[1] - start[1]),
            start[2] + t * (b[2] - start[2]),
        ]);
        nodes.push(problem.nodes.len() - 1);
    }
    nodes.push(end);
    for pair in nodes.windows(2) {
        problem.beams.push(BeamElement {
            nodes: [pair[0], pair[1]],
            member,
            pinned: [false; 2],
        });
    }
    nodes
}

/// The node at `p`, made when there is none.
pub fn node_at(problem: &mut StructuralProblem, p: [f64; 3]) -> usize {
    if let Some(i) = problem
        .nodes
        .iter()
        .position(|q| (q[0] - p[0]).abs() + (q[1] - p[1]).abs() + (q[2] - p[2]).abs() < 1e-9)
    {
        return i;
    }
    problem.nodes.push(p);
    problem.nodes.len() - 1
}

pub fn fixed(name: &str, nodes: Vec<usize>) -> StructuralSupport {
    StructuralSupport::Nodes {
        name: name.to_owned(),
        nodes,
        values: [Some(0.0); 6],
    }
}

pub fn held(name: &str, nodes: Vec<usize>, which: [bool; 6]) -> StructuralSupport {
    StructuralSupport::Nodes {
        name: name.to_owned(),
        nodes,
        values: which.map(|held| held.then_some(0.0)),
    }
}

pub fn solve(problem: &StructuralProblem) -> StructuralSolution {
    solve_structure(problem, &SolverSettings::default(), &Control::none()).expect("solves")
}
