// SPDX-License-Identifier: MIT
//! The part of a face that is outside a joint: where a bonded contact
//! covers a face no air passes it, so a convection or a radiation acts on
//! the rest of it only, on both sides of the contact.
//!
//! The covered part is the contact's segments ([`surface_pairs`], the ones
//! the ties and the conductances use). A face's points outside are its own
//! integration points with the covered segments' taken off (a negative
//! area): on flat faces both rules are exact for products of the shape
//! functions, so what is left is the integral over the uncovered part,
//! wherever the contact's edge crosses the triangle.

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};

use crate::contacts::{Contact, surface_pairs, triangle_area, triangle_normal};
use crate::element;
use crate::error::FeaError;
use crate::mesh::Mesh;

/// Covered but for this share of its area, a face is covered: what is left
/// is the segments' rounding.
const ROUNDING: f64 = 1e-6;

/// A face's integration points: the shape functions of its six nodes and
/// the area each stands for.
pub(crate) type FacePoints = Vec<([f64; 6], f64)>;

/// What the bonded contacts cover of each boundary face.
#[derive(Default)]
pub(crate) struct Outside {
    /// By the face's nodes: the covered segments' points on it.
    covered: HashMap<[usize; 6], FacePoints>,
}

impl Outside {
    /// The faces the bonded ones of `contacts` cover, on both sides.
    /// Refused in words when a side selects nothing in the mesh.
    pub(crate) fn of(mesh: &Mesh, contacts: &[Contact]) -> Result<Self, FeaError> {
        let mut covered: HashMap<[usize; 6], FacePoints> = HashMap::new();
        // Two contacts naming the same faces cover them once.
        let mut first: HashMap<[[usize; 6]; 2], usize> = HashMap::new();
        for (index, contact) in contacts.iter().enumerate() {
            if !contact.kind.is_bonded() {
                continue;
            }
            for pair in surface_pairs(mesh, contact)? {
                let mut faces = [pair.slave, pair.master];
                faces.sort_unstable();
                if *first.entry(faces).or_insert(index) != index {
                    continue;
                }
                covered
                    .entry(pair.slave)
                    .or_default()
                    .push((pair.slave_weights, pair.area));
                // The segments lie in the slave triangle's plane.
                let tilt = match (
                    triangle_normal(&corners(mesh, &pair.slave)),
                    triangle_normal(&corners(mesh, &pair.master)),
                ) {
                    (Some(a), Some(b)) => v3::dot(a, b).abs(),
                    _ => 1.0,
                };
                covered
                    .entry(pair.master)
                    .or_default()
                    .push((pair.master_weights, pair.area / tilt));
            }
        }
        Ok(Self { covered })
    }

    /// The integration points of the face with `nodes` outside the
    /// contacts; none when they cover it.
    pub(crate) fn points(&self, mesh: &Mesh, nodes: &[usize; 6]) -> FacePoints {
        let x = nodes.map(|node| mesh.nodes[node]);
        let mut points: FacePoints = element::surface_points(&x)
            .map(|point| (point.shape, point.area))
            .collect();
        let Some(covered) = self.covered.get(nodes) else {
            return points;
        };
        let flat = triangle_area(&corners(mesh, nodes));
        let inside: f64 = covered.iter().map(|(_, area)| area).sum();
        if inside >= (1.0 - ROUNDING) * flat {
            return Vec::new();
        }
        // The segments are on the flat triangle of the face's corners; a
        // curved face has a little more area.
        let whole: f64 = points.iter().map(|(_, area)| area).sum();
        let curved = whole / flat;
        points.extend(covered.iter().map(|(shape, area)| (*shape, -curved * area)));
        points
    }

    /// The area of the face with `nodes` outside the contacts.
    pub(crate) fn area(&self, mesh: &Mesh, nodes: &[usize; 6]) -> f64 {
        self.points(mesh, nodes).iter().map(|(_, area)| area).sum()
    }
}

/// The corners of a face's triangle.
fn corners(mesh: &Mesh, nodes: &[usize; 6]) -> [Vec3; 3] {
    [nodes[0], nodes[1], nodes[2]].map(|node| mesh.nodes[node])
}
