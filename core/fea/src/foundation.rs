// SPDX-License-Identifier: MIT
//! Elastic supports (mitcad#6151): faces that rest on something that gives.
//!
//! A stiffness spread evenly over the faces (Winkler's foundation) adds
//! `∫ Nᵀ k N dA` to the stiffness matrix, integrated with the boundary
//! triangles' own shape functions: `k n nᵀ` along the faces' normal, `k I`
//! in every direction. Each boundary triangle is a side of one element, so
//! its matrix is added to that element's before the assembly
//! ([`Springs::add_to`]); every analysis that assembles elements carries it
//! alike, through bonded contacts and the nodes' own axes too. The support
//! holds its body in the rigid-motion check in the directions it has
//! stiffness, and its reaction is the springs' force on the body, `−K u`.

use std::collections::{BTreeMap, HashMap};

use mitcad_vec3::{self as v3, Vec3};

use crate::analysis::Reaction;
use crate::element;
use crate::error::FeaError;
use crate::mesh::{Mesh, TET10_FACES};
use crate::setup::{Support, SupportKind};

/// The spring of one boundary triangle: its nodes' places in its element
/// and its stiffness on their displacements.
#[derive(Clone, Debug)]
struct FaceSpring {
    /// The support (an index into the problem's supports).
    support: usize,
    /// The triangle's six nodes among its element's ten.
    local: [usize; 6],
    k: Box<[[f64; 18]; 18]>,
}

/// Every elastic support of a problem on its mesh.
#[derive(Clone, Debug, Default)]
pub struct Springs {
    /// The springs on each element's faces.
    elements: BTreeMap<usize, Vec<FaceSpring>>,
    /// The directions the springs hold each node in.
    directions: HashMap<usize, Vec<Vec3>>,
}

impl Springs {
    /// Whether there is any.
    pub fn any(&self) -> bool {
        !self.elements.is_empty()
    }

    /// Adds the elastic support `support` (number `index`): its faces with
    /// their normals at the nodes.
    pub(crate) fn add(
        &mut self,
        mesh: &Mesh,
        index: usize,
        support: &Support,
        normals: &[(usize, Vec3)],
    ) -> Result<(), FeaError> {
        let SupportKind::Elastic {
            stiffness,
            per_area,
            every_direction,
        } = support.kind
        else {
            return Ok(());
        };
        let name = &support.name;
        if !(stiffness.is_finite() && stiffness > 0.0) {
            return Err(FeaError::Setup(format!(
                "support {name}: its stiffness must be positive"
            )));
        }
        let faces = || mesh.faces_tagged(&support.selection.faces);
        let area: f64 = faces()
            .map(|face| {
                let x = mesh.face_nodes(face).map(|node| mesh.nodes[node]);
                element::surface_points(&x).map(|p| p.area).sum::<f64>()
            })
            .sum();
        if area <= 0.0 {
            return Err(FeaError::Setup(format!(
                "support {name} selects nothing in the mesh"
            )));
        }
        let modulus = if per_area {
            stiffness
        } else {
            stiffness / area
        };
        for face in faces() {
            let x = mesh.face_nodes(face).map(|node| mesh.nodes[node]);
            let mut k = Box::new([[0.0; 18]; 18]);
            for point in element::surface_points(&x) {
                let n = point.normal;
                for a in 0..6 {
                    for b in 0..6 {
                        let share = modulus * point.area * point.shape[a] * point.shape[b];
                        for i in 0..3 {
                            if every_direction {
                                k[3 * a + i][3 * b + i] += share;
                                continue;
                            }
                            for j in 0..3 {
                                k[3 * a + i][3 * b + j] += share * n[i] * n[j];
                            }
                        }
                    }
                }
            }
            self.elements
                .entry(face.element)
                .or_default()
                .push(FaceSpring {
                    support: index,
                    local: TET10_FACES[face.local],
                    k,
                });
        }
        for (node, normal) in normals {
            let held = self.directions.entry(*node).or_default();
            if every_direction {
                held.extend([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
            } else {
                held.push(*normal);
            }
        }
        Ok(())
    }

    /// The directions the springs hold `node` in.
    pub(crate) fn directions(&self, node: usize) -> &[Vec3] {
        self.directions.get(&node).map_or(&[], Vec::as_slice)
    }

    /// Adds the springs on element `index`'s faces to its stiffness.
    pub(crate) fn add_to(&self, index: usize, k: &mut [[f64; 30]; 30]) {
        for spring in self.elements.get(&index).into_iter().flatten() {
            for (a, &la) in spring.local.iter().enumerate() {
                for (b, &lb) in spring.local.iter().enumerate() {
                    for i in 0..3 {
                        for j in 0..3 {
                            k[3 * la + i][3 * lb + j] += spring.k[3 * a + i][3 * b + j];
                        }
                    }
                }
            }
        }
    }

    /// The springs' force on element `index`'s ten nodes against its
    /// nodes' displacements `u`, with the sign of the element's own
    /// internal force (`K u`).
    pub(crate) fn element_force(&self, index: usize, u: &[Vec3; 10]) -> [Vec3; 10] {
        let mut force = [[0.0; 3]; 10];
        for spring in self.elements.get(&index).into_iter().flatten() {
            for (a, f) in spring.force(&spring.local.map(|l| u[l])) {
                force[a] = v3::add(force[a], f);
            }
        }
        force
    }

    /// Adds the springs' reactions (their force on the body, its moment
    /// about the origin with the nodes at `place`) to the supports'.
    pub(crate) fn add_reactions(
        &self,
        mesh: &Mesh,
        u: &[Vec3],
        place: impl Fn(usize) -> Vec3,
        reactions: &mut [Reaction],
    ) {
        for (index, springs) in &self.elements {
            let nodes = mesh.elements[*index].nodes;
            for spring in springs {
                let Some(reaction) = reactions.get_mut(spring.support) else {
                    continue;
                };
                for (a, f) in spring.force(&spring.local.map(|l| u[nodes[l]])) {
                    let force = v3::scale(f, -1.0);
                    reaction.force = v3::add(reaction.force, force);
                    reaction.moment = v3::add(reaction.moment, v3::cross(place(nodes[a]), force));
                }
            }
        }
    }
}

impl FaceSpring {
    /// `K u` at the triangle's nodes: each node's place in the element and
    /// its force.
    fn force(&self, u: &[Vec3; 6]) -> [(usize, Vec3); 6] {
        std::array::from_fn(|a| {
            let force = std::array::from_fn(|i| {
                (0..18)
                    .map(|c| self.k[3 * a + i][c] * u[c / 3][c % 3])
                    .sum()
            });
            (self.local[a], force)
        })
    }
}
