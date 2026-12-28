// SPDX-License-Identifier: MIT
//! Supports as constraints on the nodes' displacements.
//!
//! Every support becomes, per node, conditions `d · u = value` with a unit
//! direction `d` (a fixed node: X, Y, Z; a frictionless face: its normal;
//! a pin: the radial, tangential and axial directions). A node's
//! directions are made orthonormal (Gram–Schmidt; a direction within
//! about 3° of the span of the earlier ones adds nothing) and completed to
//! a basis; the node's degrees of freedom are its displacement in that
//! basis, the first `fixed` of them prescribed. The system is assembled in
//! these node bases and the prescribed ones eliminated, so a support in
//! any direction is exact (no penalty).
//!
//! An elastic support prescribes nothing: its springs ([`Springs`]) go
//! into the stiffness matrix (mitcad#6151).

use std::collections::BTreeMap;

use mitcad_vec3::{self as v3, Vec3};

use crate::element::tri6_shape;
use crate::error::FeaError;
use crate::foundation::Springs;
use crate::linalg::symmetric_eigen;
use crate::mesh::Mesh;
use crate::quadric::exact_normals;
use crate::setup::{Support, SupportKind};

/// Below this length a direction left after removing the earlier ones'
/// parts is dependent on them (sin 3°).
const INDEPENDENT: f64 = 0.05;

/// The natural coordinates (s, t) of a tri6's six nodes.
const TRI6_NODES: [[f64; 2]; 6] = [
    [0.0, 0.0],
    [1.0, 0.0],
    [0.0, 1.0],
    [0.5, 0.0],
    [0.5, 0.5],
    [0.0, 0.5],
];

/// A node's basis and prescribed components.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeBasis {
    /// The basis' unit axes; the node's displacement is
    /// `Σ u_i axes[i]`.
    pub axes: [Vec3; 3],
    /// Whether the axes are X, Y, Z.
    pub global: bool,
    /// How many of the first components are prescribed (0 to 3).
    pub fixed: usize,
    /// The prescribed values of the first `fixed` components.
    pub values: [f64; 3],
}

impl NodeBasis {
    const FREE: NodeBasis = NodeBasis {
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        global: true,
        fixed: 0,
        values: [0.0; 3],
    };

    /// A global vector in this basis.
    pub fn to_local(&self, global: Vec3) -> Vec3 {
        if self.global {
            return global;
        }
        self.axes.map(|axis| v3::dot(axis, global))
    }

    /// A vector of this basis in global coordinates.
    pub fn to_global(&self, local: Vec3) -> Vec3 {
        if self.global {
            return local;
        }
        let mut global = [0.0; 3];
        for (axis, value) in self.axes.iter().zip(local) {
            global = v3::add_scaled(global, *axis, value);
        }
        global
    }
}

/// The constraints of every node.
#[derive(Clone, Debug)]
pub struct Constraints {
    /// Each node's basis.
    pub bases: Vec<NodeBasis>,
    /// Each node's constraint directions with the support they come from.
    pub directions: Vec<Vec<(Vec3, usize)>>,
    /// The elastic supports' springs (mitcad#6151).
    pub springs: Springs,
}

impl Constraints {
    /// The constraints of `supports` on `mesh`.
    pub fn build(mesh: &Mesh, supports: &[Support]) -> Result<Self, FeaError> {
        let n = mesh.nodes.len();
        let mut conditions: Vec<Vec<(Vec3, f64, usize)>> = vec![Vec::new(); n];
        let mut springs = Springs::default();
        for (index, support) in supports.iter().enumerate() {
            let name = &support.name;
            let nodes = support.selection.nodes(mesh);
            if nodes.is_empty() {
                return Err(FeaError::Setup(format!(
                    "support {name} selects nothing in the mesh"
                )));
            }
            let other_entities =
                !support.selection.edges.is_empty() || !support.selection.vertices.is_empty();
            match &support.kind {
                SupportKind::Fixed => {
                    for node in nodes {
                        for axis in NodeBasis::FREE.axes {
                            conditions[node].push((axis, 0.0, index));
                        }
                    }
                }
                SupportKind::Displacement { axes, values } => {
                    let axes = orthonormal_frame(axes).ok_or_else(|| {
                        FeaError::Setup(format!("the axes of support {name} are not orthonormal"))
                    })?;
                    for node in nodes {
                        for (axis, value) in axes.iter().zip(values) {
                            if let Some(value) = value {
                                conditions[node].push((*axis, *value, index));
                            }
                        }
                    }
                }
                SupportKind::Frictionless => {
                    if other_entities {
                        return Err(FeaError::Setup(format!(
                            "frictionless support {name} takes faces only"
                        )));
                    }
                    for (node, normal) in face_normals(mesh, &support.selection.faces) {
                        conditions[node].push((normal, 0.0, index));
                    }
                }
                SupportKind::Sliding { directions } => {
                    if other_entities {
                        return Err(FeaError::Setup(format!(
                            "frictionless support {name} takes faces only"
                        )));
                    }
                    for &(node, direction) in directions {
                        conditions[node].push((direction, 0.0, index));
                    }
                }
                SupportKind::Elastic { .. } => {
                    if other_entities {
                        return Err(FeaError::Setup(format!(
                            "elastic support {name} takes faces only"
                        )));
                    }
                    let normals = face_normals(mesh, &support.selection.faces);
                    springs.add(mesh, index, support, &normals)?;
                }
                SupportKind::Pin {
                    axis,
                    radial,
                    tangential,
                    axial,
                } => {
                    if other_entities {
                        return Err(FeaError::Setup(format!(
                            "pin support {name} takes faces only"
                        )));
                    }
                    let direction = v3::unit(axis.direction).ok_or_else(|| {
                        FeaError::Setup(format!("the axis of pin support {name} has no direction"))
                    })?;
                    for node in nodes {
                        let offset = v3::sub(mesh.nodes[node], axis.origin);
                        let outward =
                            v3::add_scaled(offset, direction, -v3::dot(offset, direction));
                        let Some(outward) = v3::unit(outward) else {
                            return Err(FeaError::Setup(format!(
                                "pin support {name}: node {node} lies on the axis"
                            )));
                        };
                        let around = v3::cross(direction, outward);
                        for (held, d) in [
                            (*radial, outward),
                            (*tangential, around),
                            (*axial, direction),
                        ] {
                            if held {
                                conditions[node].push((d, 0.0, index));
                            }
                        }
                    }
                }
            }
        }
        let mut bases = Vec::with_capacity(n);
        let mut directions = Vec::with_capacity(n);
        for (node, list) in conditions.iter().enumerate() {
            bases.push(node_basis(node, list, supports)?);
            directions.push(list.iter().map(|(d, _, support)| (*d, *support)).collect());
        }
        Ok(Self {
            bases,
            directions,
            springs,
        })
    }

    /// The equation number of each node's components (`None`: prescribed)
    /// and the number of equations.
    pub fn equations(&self) -> (Vec<[Option<usize>; 3]>, usize) {
        let mut next = 0;
        let numbers = self
            .bases
            .iter()
            .map(|basis| {
                let mut numbers = [None; 3];
                for (component, number) in numbers.iter_mut().enumerate() {
                    if component >= basis.fixed {
                        *number = Some(next);
                        next += 1;
                    }
                }
                numbers
            })
            .collect();
        (numbers, next)
    }
}

/// The axes made orthonormal, or `None` when they are not close to it.
fn orthonormal_frame(axes: &[Vec3; 3]) -> Option<[Vec3; 3]> {
    let x = v3::unit(axes[0])?;
    let y = v3::unit(v3::add_scaled(axes[1], x, -v3::dot(axes[1], x)))?;
    let z = v3::cross(x, y);
    let given_z = v3::unit(axes[2])?;
    (v3::dot(z, given_z) > 0.999 && v3::dot(v3::unit(axes[1])?, x).abs() < 1e-3)
        .then_some([x, y, z])
}

/// The unit normal of the faces at each of their nodes, one per face: the
/// surface's own where the face is a cylinder, a cone or a sphere
/// ([`crate::quadric`]), so that a round part in a frictionless bore is not
/// held against turning; else the mean of the normals of the node's boundary
/// triangles on the face.
fn face_normals(mesh: &Mesh, tags: &[u32]) -> Vec<(usize, Vec3)> {
    // By face and node: the sum, and whether an element has a corner there.
    let mut sums: BTreeMap<u32, BTreeMap<usize, (Vec3, bool)>> = BTreeMap::new();
    for face in mesh.faces_tagged(tags) {
        let nodes = mesh.face_nodes(face);
        let x = nodes.map(|node| mesh.nodes[node]);
        for (local, [s, t]) in TRI6_NODES.iter().enumerate() {
            let (_, d) = tri6_shape(*s, *t);
            let mut along_s = [0.0; 3];
            let mut along_t = [0.0; 3];
            for k in 0..6 {
                along_s = v3::add_scaled(along_s, x[k], d[k][0]);
                along_t = v3::add_scaled(along_t, x[k], d[k][1]);
            }
            if let Some(normal) = v3::unit(v3::cross(along_s, along_t)) {
                let of_face = sums.entry(face.face).or_default();
                let (sum, corner) = of_face.entry(nodes[local]).or_insert(([0.0; 3], false));
                *sum = v3::add(*sum, normal);
                *corner |= local < 3;
            }
        }
    }
    let mut found = Vec::new();
    for of_face in sums.into_values() {
        let (mut nodes, mut corners, mut normals) = (Vec::new(), Vec::new(), Vec::new());
        for (node, (sum, corner)) in of_face {
            if let Some(normal) = v3::unit(sum) {
                nodes.push(node);
                corners.push(corner);
                normals.push(normal);
            }
        }
        let points: Vec<Vec3> = nodes.iter().map(|node| mesh.nodes[*node]).collect();
        let normals = exact_normals(&points, &corners, &normals).unwrap_or(normals);
        found.extend(nodes.into_iter().zip(normals));
    }
    found
}

/// The orthonormal axes the conditions' directions span, and the components
/// along them that meet every condition best.
fn best_components(conditions: &[(Vec3, f64, usize)]) -> (Vec<Vec3>, Vec<f64>) {
    let mut axes: Vec<Vec3> = Vec::with_capacity(3);
    for (d, _, _) in conditions {
        let mut rest = *d;
        for axis in &axes {
            rest = v3::add_scaled(rest, *axis, -v3::dot(rest, *axis));
        }
        let length = v3::norm(rest);
        if length > INDEPENDENT && axes.len() < 3 {
            axes.push(v3::scale(rest, 1.0 / length));
        }
    }
    let rank = axes.len();
    // The components c along the axes that meet every condition best:
    // (MᵀM) c = Mᵀ v with M[k][i] = d_k · axis_i.
    let mut normal = vec![0.0; rank * rank];
    let mut right = vec![0.0; rank];
    for (d, value, _) in conditions {
        let row: Vec<f64> = axes.iter().map(|axis| v3::dot(*d, *axis)).collect();
        for i in 0..rank {
            right[i] += row[i] * value;
            for j in 0..rank {
                normal[i * rank + j] += row[i] * row[j];
            }
        }
    }
    let (eigenvalues, eigenvectors) = symmetric_eigen(&normal, rank);
    let largest = eigenvalues.last().copied().unwrap_or(0.0);
    let mut components = vec![0.0; rank];
    for (value, vector) in eigenvalues.iter().zip(&eigenvectors) {
        if *value > 1e-12 * largest {
            let along: f64 = vector.iter().zip(&right).map(|(a, b)| a * b).sum();
            for (c, v) in components.iter_mut().zip(vector) {
                *c += along / value * v;
            }
        }
    }
    (axes, components)
}

/// Whether the components along the axes give every condition its value.
fn meets_all(conditions: &[(Vec3, f64, usize)], axes: &[Vec3], components: &[f64]) -> bool {
    let scale = conditions
        .iter()
        .map(|(_, value, _)| value.abs())
        .fold(0.0, f64::max);
    !conditions.iter().any(|(d, value, _)| {
        let reached: f64 = axes
            .iter()
            .zip(components)
            .map(|(axis, c)| v3::dot(*d, *axis) * c)
            .sum();
        (reached - value).abs() > 1e-3 * scale + 1e-12
    })
}

/// The supports (by index, in the study's order) that conflict at a node
/// whose conditions cannot all be met: no more than it takes, so that
/// without any one of them the rest agree. Two as a rule; one that
/// contradicts itself, or three whose directions only conflict together.
fn conflicting_supports(conditions: &[(Vec3, f64, usize)]) -> Vec<usize> {
    let mut found: Vec<usize> = conditions.iter().map(|(_, _, support)| *support).collect();
    found.sort_unstable();
    found.dedup();
    // The last ones first: of several conflicts the earliest supports' stays.
    for at in (0..found.len()).rev() {
        let without: Vec<(Vec3, f64, usize)> = conditions
            .iter()
            .filter(|(_, _, support)| *support != found[at] && found.contains(support))
            .copied()
            .collect();
        if without.is_empty() {
            continue;
        }
        let (axes, components) = best_components(&without);
        if !meets_all(&without, &axes, &components) {
            found.remove(at);
        }
    }
    found
}

/// A node's basis from its conditions.
fn node_basis(
    node: usize,
    conditions: &[(Vec3, f64, usize)],
    supports: &[Support],
) -> Result<NodeBasis, FeaError> {
    if conditions.is_empty() {
        return Ok(NodeBasis::FREE);
    }
    let (mut axes, components) = best_components(conditions);
    let rank = axes.len();
    if !meets_all(conditions, &axes, &components) {
        let names: Vec<&str> = conflicting_supports(conditions)
            .into_iter()
            .map(|support| supports[support].name.as_str())
            .collect();
        return Err(FeaError::Setup(match names.split_last() {
            Some((other, rest)) if !rest.is_empty() => {
                let first = rest.join(", ");
                format!(
                    "supports {first} and {other} prescribe conflicting displacements at node {node}"
                )
            }
            _ => {
                let first = names.concat();
                format!("support {first} prescribes conflicting displacements at node {node}")
            }
        }));
    }
    let mut values = [0.0; 3];
    match rank {
        3 => {
            // Fully prescribed: keep the global axes.
            let mut global = [0.0; 3];
            for (axis, c) in axes.iter().zip(&components) {
                global = v3::add_scaled(global, *axis, *c);
            }
            return Ok(NodeBasis {
                values: global,
                fixed: 3,
                ..NodeBasis::FREE
            });
        }
        2 => axes.push(v3::cross(axes[0], axes[1])),
        _ => {
            let first = axes[0];
            let pick = (0..3)
                .min_by(|a, b| first[*a].abs().total_cmp(&first[*b].abs()))
                .unwrap_or(0);
            let mut e = [0.0; 3];
            e[pick] = 1.0;
            let second =
                v3::unit(v3::add_scaled(e, first, -v3::dot(e, first))).unwrap_or([0.0, 1.0, 0.0]);
            axes.push(second);
            axes.push(v3::cross(first, second));
        }
    }
    values[..rank].copy_from_slice(&components);
    Ok(NodeBasis {
        axes: [axes[0], axes[1], axes[2]],
        global: false,
        fixed: rank,
        values,
    })
}
