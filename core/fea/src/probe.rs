// SPDX-License-Identifier: MIT
//! Probes: the element a point lies in and the results there, interpolated
//! with the element's shape functions (mitcad#1335, section 14: a click
//! shows the value at the point).
//!
//! The point's natural coordinates in an element are found by Newton's
//! method on the element's (possibly curved) map. A point on a curved face
//! may lie a little outside the faceted mesh; the element it is least
//! outside of is taken when that is within a twentieth of the element.

use mitcad_vec3::{self as v3, Vec3};

use crate::analysis::StaticResult;
use crate::element::{self, inverse3, natural_derivatives};
use crate::mesh::Mesh;
use crate::tensor::SymTensor;

/// How far outside an element (in its volume coordinates) a point may lie
/// and still be taken as in it.
const OUTSIDE: f64 = 0.05;

/// Where a point lies in the mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Location {
    /// The element.
    pub element: usize,
    /// The point's natural coordinates in it.
    pub natural: [f64; 3],
}

/// The element `point` lies in, or `None` when it lies in none.
pub fn locate(mesh: &Mesh, point: Vec3) -> Option<Location> {
    let mut best: Option<(f64, Location)> = None;
    for index in 0..mesh.elements.len() {
        let points = mesh.element_points(index);
        let (low, high) = bounds(&points);
        let margin = OUTSIDE * v3::distance(low, high);
        if (0..3).any(|k| point[k] < low[k] - margin || point[k] > high[k] + margin) {
            continue;
        }
        let Some(natural) = natural_of(&points, point) else {
            continue;
        };
        let inside = volume_coordinates(natural)
            .into_iter()
            .fold(f64::INFINITY, f64::min);
        if best.as_ref().is_none_or(|(score, _)| inside > *score) {
            best = Some((
                inside,
                Location {
                    element: index,
                    natural,
                },
            ));
        }
        if inside >= 0.0 {
            break;
        }
    }
    best.filter(|(inside, _)| *inside >= -OUTSIDE)
        .map(|(_, location)| location)
}

fn bounds(points: &[Vec3; 10]) -> (Vec3, Vec3) {
    let mut low = points[0];
    let mut high = points[0];
    for p in points {
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    (low, high)
}

fn volume_coordinates(xi: [f64; 3]) -> [f64; 4] {
    [1.0 - xi[0] - xi[1] - xi[2], xi[0], xi[1], xi[2]]
}

/// The natural coordinates of `point` in the element, by Newton's method.
fn natural_of(points: &[Vec3; 10], point: Vec3) -> Option<[f64; 3]> {
    let size = v3::distance(points[0], points[1]).max(v3::distance(points[0], points[3]));
    let mut xi = [0.25; 3];
    for _ in 0..30 {
        let n = element::shape(xi);
        let mut x = [0.0; 3];
        for (p, value) in points.iter().zip(n) {
            x = v3::add_scaled(x, *p, value);
        }
        let rest = v3::sub(point, x);
        if v3::norm(rest) <= 1e-12 * size.max(1.0) {
            return Some(xi);
        }
        // m[j][k] = ∂x_j / ∂ξ_k; solve m · dξ = rest.
        let derivatives = natural_derivatives(xi);
        let mut m = [[0.0; 3]; 3];
        for (p, d) in points.iter().zip(&derivatives) {
            for j in 0..3 {
                for k in 0..3 {
                    m[j][k] += p[j] * d[k];
                }
            }
        }
        let (inverse, _) = inverse3(m)?;
        let step = inverse.map(|row| v3::dot(row, rest));
        for k in 0..3 {
            xi[k] += step[k];
        }
        if v3::norm(step) < 1e-13 {
            return Some(xi);
        }
    }
    None
}

/// The results of one load case at a located point: the displacement and
/// the stress and strain of the element's own field (not averaged).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProbeValues {
    /// The displacement.
    pub displacement: Vec3,
    /// The stress.
    pub stress: SymTensor,
    /// The strain.
    pub strain: SymTensor,
}

/// The values of `result` at `location`.
pub fn values_at(mesh: &Mesh, result: &StaticResult, location: Location) -> ProbeValues {
    let n = element::shape(location.natural);
    let element = &mesh.elements[location.element];
    let mut displacement = [0.0; 3];
    let mut stress = SymTensor::default();
    let mut strain = SymTensor::default();
    for (local, weight) in n.iter().enumerate() {
        displacement = v3::add_scaled(
            displacement,
            result.displacement[element.nodes[local]],
            *weight,
        );
        stress.add_scaled(&result.stress[location.element][local], *weight);
        strain.add_scaled(&result.strain[location.element][local], *weight);
    }
    ProbeValues {
        displacement,
        stress,
        strain,
    }
}

/// `values` (one per node: a safety factor, say, that is no component of the
/// element's own field) at `location`, by the shape functions and within
/// the element's own nodes' values, as the colors between them are; none
/// where one of them is not known.
pub fn node_value_at(mesh: &Mesh, values: &[f64], location: Location) -> Option<f64> {
    let nodes = &mesh.elements.get(location.element)?.nodes;
    let (mut low, mut high, mut sum) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
    for (node, weight) in nodes.iter().zip(element::shape(location.natural)) {
        let value = *values.get(*node)?;
        if !value.is_finite() {
            return None;
        }
        (low, high) = (low.min(value), high.max(value));
        sum += weight * value;
    }
    Some(sum.clamp(low, high))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{TET10_EDGES, Tet10};

    #[test]
    fn a_nodal_value_is_read_between_the_nodes() {
        let corners: [Vec3; 4] = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let mut nodes = corners.to_vec();
        for [a, b] in TET10_EDGES {
            nodes.push([0, 1, 2].map(|k| 0.5 * (corners[a][k] + corners[b][k])));
        }
        let mesh = Mesh {
            nodes,
            elements: vec![Tet10 {
                nodes: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                body: 0,
            }],
            ..Mesh::default()
        };
        // Linear in x and y: 1 + x + 2 y at (0.2, 0.3, 0.1).
        let mut values: Vec<f64> = mesh.nodes.iter().map(|p| 1.0 + p[0] + 2.0 * p[1]).collect();
        let location = locate(&mesh, [0.2, 0.3, 0.1]).unwrap();
        assert!((node_value_at(&mesh, &values, location).unwrap() - 1.8).abs() < 1e-12);
        values[3] = f64::NAN;
        assert_eq!(node_value_at(&mesh, &values, location), None);
    }
}
