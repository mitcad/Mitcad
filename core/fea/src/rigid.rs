// SPDX-License-Identifier: MIT
//! The pre-check against rigid-body motion (mitcad#1335, section 7.3): for
//! each body, the rigid motions (three translations, three rotations about
//! its centre) its supports do not hold, named in words.
//!
//! A rigid motion `u(x) = t + θ × (x − c)` meets a condition `d · u = 0`
//! when `d · t + θ · ((x − c) × d) = 0`; the motions that meet every
//! condition of the body are the null space of the 6×6 matrix `Σ g gᵀ`
//! with `g = (d, (x − c) × d / L)` (L, the body's size, makes rotations
//! and translations comparable).

use mitcad_vec3::{self as v3, Vec3};

use crate::constraints::Constraints;
use crate::error::FeaError;
use crate::linalg::symmetric_eigen;
use crate::mesh::Mesh;

/// Checks every body; the first one that can move is reported.
pub fn check(
    mesh: &Mesh,
    constraints: &Constraints,
    body_names: &[String],
) -> Result<(), FeaError> {
    check_joined(mesh, constraints, body_names, &[])
}

/// Per body of `count`: the first body of the rigid whole it is in, through
/// the pairs of bodies `joined`.
pub(crate) fn first_joined(count: usize, joined: &[[usize; 2]]) -> Vec<usize> {
    fn root(group: &mut [usize], mut body: usize) -> usize {
        while group[body] != body {
            group[body] = group[group[body]];
            body = group[body];
        }
        body
    }
    let mut group: Vec<usize> = (0..count).collect();
    for &[a, b] in joined {
        if a < count && b < count {
            let (ra, rb) = (root(&mut group, a), root(&mut group, b));
            group[ra.max(rb)] = ra.min(rb);
        }
    }
    (0..count).map(|body| root(&mut group, body)).collect()
}

/// Checks every group of bodies that bonded contacts join (`joined`: pairs
/// of bodies), each group as one rigid whole: a body held only through
/// its contact with a held body is held. The first group that can move is
/// reported by its first body's name, with the bodies bonded to it.
pub fn check_joined(
    mesh: &Mesh,
    constraints: &Constraints,
    body_names: &[String],
    joined: &[[usize; 2]],
) -> Result<(), FeaError> {
    let count = body_names.len();
    let roots = first_joined(count, joined);
    for (body, nodes) in wholes(mesh, &roots) {
        let motions = free_motions(mesh, constraints, &nodes);
        if !motions.is_empty() {
            let others: Vec<&str> = (0..count)
                .filter(|&other| other != body && roots[other] == body)
                .map(|other| body_names[other].as_str())
                .collect();
            let name = &body_names[body];
            let body = if others.is_empty() {
                name.clone()
            } else {
                format!("{name} (bonded to {})", join_words(&others))
            };
            return Err(FeaError::Unconstrained { body, motions });
        }
    }
    Ok(())
}

/// How many rigid motions the supports leave free, over every group of
/// `count` bodies that bonded contacts join (as [`check_joined`]): the
/// number of a modal analysis' modes of 0 Hz.
pub(crate) fn free_count(
    mesh: &Mesh,
    constraints: &Constraints,
    count: usize,
    joined: &[[usize; 2]],
) -> usize {
    wholes(mesh, &first_joined(count, joined))
        .iter()
        .map(|(_, nodes)| free_motions(mesh, constraints, nodes).len())
        .sum()
}

/// The nodes of every group of bodies, by its first body (`roots`:
/// [`first_joined`]); a group without a node is left out.
fn wholes(mesh: &Mesh, roots: &[usize]) -> Vec<(usize, Vec<usize>)> {
    let node_bodies = mesh.node_bodies();
    (0..roots.len())
        .filter(|&body| roots[body] == body)
        .map(|body| {
            let nodes: Vec<usize> = (0..mesh.nodes.len())
                .filter(|&node| roots[node_bodies[node]] == body)
                .collect();
            (body, nodes)
        })
        .filter(|(_, nodes)| !nodes.is_empty())
        .collect()
}

/// `a`, `a and b`, `a, b and c`.
fn join_words(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_string(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

/// The share of the conditions' trace below which a motion meets them all.
const FREE: f64 = 1e-10;

/// The free rigid motions of the body made of `nodes`, in words.
fn free_motions(mesh: &Mesh, constraints: &Constraints, nodes: &[usize]) -> Vec<String> {
    motions_left(&conditions(mesh, constraints, nodes), FREE)
}

/// Whether the supports leave the body made of `nodes` free to turn, about
/// whatever axis (mitcad#7034).
pub(crate) fn can_turn(mesh: &Mesh, constraints: &Constraints, nodes: &[usize]) -> bool {
    let g = conditions(mesh, constraints, nodes);
    let trace: f64 = (0..6).map(|i| g[i * 6 + i]).sum();
    let (values, vectors) = symmetric_eigen(&g, 6);
    values.iter().zip(&vectors).any(|(value, motion)| {
        *value <= FREE * trace && v3::norm([motion[3], motion[4], motion[5]]) > 1e-6
    })
}

/// The matrix `Σ g gᵀ` of the conditions on the body made of `nodes`.
fn conditions(mesh: &Mesh, constraints: &Constraints, nodes: &[usize]) -> [f64; 36] {
    let mut centre = [0.0; 3];
    for &node in nodes {
        centre = v3::add(centre, mesh.nodes[node]);
    }
    let centre = v3::scale(centre, 1.0 / nodes.len() as f64);
    let size = nodes
        .iter()
        .map(|&node| v3::distance(mesh.nodes[node], centre))
        .fold(0.0, f64::max)
        .max(f64::MIN_POSITIVE);
    let mut g = [0.0; 36];
    for &node in nodes {
        let basis = &constraints.bases[node];
        let r = v3::sub(mesh.nodes[node], centre);
        // The directions held, and those an elastic support's springs give
        // stiffness in (mitcad#6151).
        let held = basis.axes.iter().take(basis.fixed);
        for d in held.chain(constraints.springs.directions(node)) {
            let turn = v3::scale(v3::cross(r, *d), 1.0 / size);
            let row = [d[0], d[1], d[2], turn[0], turn[1], turn[2]];
            for i in 0..6 {
                for j in 0..6 {
                    g[i * 6 + j] += row[i] * row[j];
                }
            }
        }
    }
    g
}

/// The rigid motions that meet every condition summed in the 6×6 matrix `g`
/// (`Σ g gᵀ` above), in words: those it gives less than `share` of its
/// trace.
pub(crate) fn motions_left(g: &[f64; 36], share: f64) -> Vec<String> {
    let trace: f64 = (0..6).map(|i| g[i * 6 + i]).sum();
    let tolerance = share * trace;
    let (values, vectors) = symmetric_eigen(g, 6);
    let null: Vec<&Vec<f64>> = values
        .iter()
        .zip(&vectors)
        .filter(|(value, _)| **value <= tolerance)
        .map(|(_, vector)| vector)
        .collect();
    if null.is_empty() {
        return Vec::new();
    }
    // The axis motions first, by name; then what else the null space holds.
    let mut words = Vec::new();
    let mut named: Vec<[f64; 6]> = Vec::new();
    for k in 0..6 {
        if g[k * 6 + k] <= tolerance {
            let mut unit = [0.0; 6];
            unit[k] = 1.0;
            named.push(unit);
            let axis = ["X", "Y", "Z"][k % 3];
            words.push(if k < 3 {
                format!("move along {axis}")
            } else {
                format!("rotate about {axis}")
            });
        }
    }
    let mut basis = named;
    for vector in null {
        if basis.len() >= 6 {
            break;
        }
        let mut rest = [0.0; 6];
        rest.copy_from_slice(vector);
        for b in &basis {
            let along: f64 = rest.iter().zip(b).map(|(a, b)| a * b).sum();
            for (r, b) in rest.iter_mut().zip(b) {
                *r -= along * b;
            }
        }
        let length = rest.iter().map(|x| x * x).sum::<f64>().sqrt();
        if length < 1e-6 {
            continue;
        }
        let rest = rest.map(|x| x / length);
        words.push(describe(&rest));
        basis.push(rest);
    }
    words
}

/// A combined rigid motion in words.
fn describe(motion: &[f64; 6]) -> String {
    let translation: Vec3 = [motion[0], motion[1], motion[2]];
    let rotation: Vec3 = [motion[3], motion[4], motion[5]];
    if v3::norm(rotation) < 1e-6 {
        format!("move along {}", direction_words(translation))
    } else {
        format!("rotate about an axis along {}", direction_words(rotation))
    }
}

fn direction_words(direction: Vec3) -> String {
    let Some(unit) = v3::unit(direction) else {
        return "(0, 0, 0)".to_string();
    };
    for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
        if unit[k].abs() > 0.9999 {
            return (*name).to_string();
        }
    }
    format!("({:.3}, {:.3}, {:.3})", unit[0], unit[1], unit[2])
}
