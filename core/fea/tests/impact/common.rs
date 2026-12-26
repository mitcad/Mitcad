// SPDX-License-Identifier: MIT
//! What the impact tests share: materials, a problem of bodies, two meshes
//! in one, supports, and what the results' moments say of a body's motion.
//! Millimetres, newtons, megapascals, seconds and tonnes.

#![allow(dead_code)]

use mitcad_fea::impact::ImpactSolution;
use mitcad_fea::{
    BodySetup, Control, ImpactProblem, ImpactSettings, Material, Mesh, Selection, Support,
    SupportKind, solve_impact,
};

pub const E: f64 = 200_000.0;
pub const RHO: f64 = 7.85e-9;

pub fn material(youngs: f64, poisson: f64, density: f64) -> Material {
    Material {
        name: "Test material".to_owned(),
        youngs_modulus: Some(youngs),
        poisson_ratio: Some(poisson),
        density: Some(density),
        yield_strength: None,
    }
}

/// `bodies` bodies of one material in `mesh`, solved to `end` (none: found
/// by itself).
pub fn problem(mesh: Mesh, bodies: usize, material: Material, end: Option<f64>) -> ImpactProblem {
    ImpactProblem {
        mesh,
        bodies: (0..bodies)
            .map(|index| BodySetup {
                name: format!("Body {}", index + 1),
                material: 0,
            })
            .collect(),
        materials: vec![material],
        settings: ImpactSettings {
            end,
            ..ImpactSettings::default()
        },
        ..ImpactProblem::default()
    }
}

pub fn solve(problem: &ImpactProblem) -> ImpactSolution {
    solve_impact(problem, &Control::none()).expect("solves")
}

/// Two one-body meshes in one: the second is body 1, its face tags 100 on.
pub fn both(first: Mesh, second: Mesh) -> Mesh {
    let mut out = first;
    let (nodes, elements) = (out.nodes.len(), out.elements.len());
    out.nodes.extend(second.nodes);
    out.elements
        .extend(second.elements.into_iter().map(|mut e| {
            e.nodes = e.nodes.map(|n| n + nodes);
            e.body = 1;
            e
        }));
    out.faces.extend(second.faces.into_iter().map(|mut f| {
        f.element += elements;
        f.face += 100;
        f
    }));
    out.edges.clear();
    out.vertices.clear();
    out
}

/// `mesh` moved along X.
pub fn shifted(mut mesh: Mesh, x: f64) -> Mesh {
    for node in &mut mesh.nodes {
        node[0] += x;
    }
    mesh
}

/// Faces that may slide but not leave their plane: a symmetry plane.
pub fn plane(name: &str, face: u32) -> Support {
    Support {
        name: name.to_owned(),
        selection: Selection::faces(&[face]),
        kind: SupportKind::Frictionless,
    }
}

/// The mean displacement of a body's nodes at the kept moment `frame`: near
/// enough its center's for an even mesh.
pub fn drift(solved: &ImpactSolution, body: usize, frame: usize) -> [f64; 3] {
    let bodies = solved.mesh.node_bodies();
    let mut sum = [0.0; 3];
    let mut count = 0.0;
    for (node, u) in solved.impact.frames[frame].displacement.iter().enumerate() {
        if bodies[node] == body {
            for k in 0..3 {
                sum[k] += f64::from(u[k]);
            }
            count += 1.0;
        }
    }
    sum.map(|x| x / count)
}

/// A body's mean speed over the last `frames` kept moments.
pub fn last_speed(solved: &ImpactSolution, body: usize, frames: usize) -> [f64; 3] {
    let last = solved.impact.frames.len() - 1;
    let from = last - frames;
    let time = solved.impact.frames[last].time - solved.impact.frames[from].time;
    let (a, b) = (drift(solved, body, from), drift(solved, body, last));
    [0, 1, 2].map(|k| (b[k] - a[k]) / time)
}

/// The mean of `values` at the times from `from` to `to`.
pub fn mean_between(times: &[f64], values: &[f64], from: f64, to: f64) -> f64 {
    let chosen: Vec<f64> = times
        .iter()
        .zip(values)
        .filter(|(t, _)| (from..=to).contains(*t))
        .map(|(_, v)| *v)
        .collect();
    assert!(!chosen.is_empty(), "no point from {from} to {to}");
    chosen.iter().sum::<f64>() / chosen.len() as f64
}

/// The last time a value is above `limit`.
pub fn last_above(times: &[f64], values: &[f64], limit: f64) -> f64 {
    times
        .iter()
        .zip(values)
        .rfind(|(_, v)| **v > limit)
        .map(|(t, _)| *t)
        .expect("a value above the limit")
}

#[track_caller]
pub fn close(what: &str, found: f64, wanted: f64, share: f64) {
    assert!(
        (found - wanted).abs() <= share * wanted.abs(),
        "{what}: {found} is not within {} % of {wanted}",
        100.0 * share
    );
}
