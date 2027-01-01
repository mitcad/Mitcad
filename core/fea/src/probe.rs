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
use crate::surface::Averaging;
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
    let mut best = Best::default();
    for index in 0..mesh.elements.len() {
        let points = mesh.element_points(index);
        best.offer(index, &points, reach(&points), point);
        if best.inside() {
            break;
        }
    }
    best.location()
}

/// [`locate`] for many places in one pass over the mesh (mitcad#8145: a
/// path's). A place with a body is looked for in that one alone: on an edge
/// between two bodies each has values of its own.
pub fn locate_each(mesh: &Mesh, places: &[(Vec3, Option<usize>)]) -> Vec<Option<Location>> {
    // The places by their first coordinate, so that each element meets only
    // those beside it.
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by(|a, b| places[*a].0[0].total_cmp(&places[*b].0[0]));
    let mut best = vec![Best::default(); places.len()];
    for (index, element) in mesh.elements.iter().enumerate() {
        let points = mesh.element_points(index);
        let (low, high) = reach(&points);
        let first = order.partition_point(|i| places[*i].0[0] < low[0]);
        for i in &order[first..] {
            let (point, body) = places[*i];
            if point[0] > high[0] {
                break;
            }
            if body.is_none_or(|body| body == element.body) && !best[*i].inside() {
                best[*i].offer(index, &points, (low, high), point);
            }
        }
    }
    best.into_iter().map(Best::location).collect()
}

/// The element a point is the least outside of so far.
#[derive(Clone, Copy, Default)]
struct Best(Option<(f64, Location)>);

impl Best {
    /// Takes the element `index` when the point is less outside of it than of
    /// the one before.
    fn offer(&mut self, index: usize, points: &[Vec3; 10], (low, high): (Vec3, Vec3), point: Vec3) {
        if (0..3).any(|k| point[k] < low[k] || point[k] > high[k]) {
            return;
        }
        let Some(natural) = natural_of(points, point) else {
            return;
        };
        let inside = volume_coordinates(natural)
            .into_iter()
            .fold(f64::INFINITY, f64::min);
        if self.0.is_none_or(|(score, _)| inside > score) {
            self.0 = Some((
                inside,
                Location {
                    element: index,
                    natural,
                },
            ));
        }
    }

    /// Whether the point lies in the element: no other is looked for.
    fn inside(&self) -> bool {
        self.0.is_some_and(|(inside, _)| inside >= 0.0)
    }

    fn location(self) -> Option<Location> {
        self.0
            .filter(|(inside, _)| *inside >= -OUTSIDE)
            .map(|(_, location)| location)
    }
}

/// The box a point of the element lies in, with what it may lie outside.
fn reach(points: &[Vec3; 10]) -> (Vec3, Vec3) {
    let mut low = points[0];
    let mut high = points[0];
    for p in points {
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    let margin = OUTSIDE * v3::distance(low, high);
    (low.map(|v| v - margin), high.map(|v| v + margin))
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

/// The results of one load case at a located point: the displacement, and the
/// stress and strain between the averages at the element's nodes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProbeValues {
    /// The displacement.
    pub displacement: Vec3,
    /// The stress.
    pub stress: SymTensor,
    /// The strain.
    pub strain: SymTensor,
}

/// At the ten nodes of `element`, the sums over all the elements at each and
/// how many those are; `own(element, local)` is an element's own value at its
/// node.
fn node_sums<const N: usize>(
    mesh: &Mesh,
    element: usize,
    own: impl Fn(usize, usize) -> [f64; N],
) -> ([[f64; N]; 10], [usize; 10]) {
    let nodes = &mesh.elements[element].nodes;
    let low = nodes.iter().copied().min().unwrap_or(0);
    let high = nodes.iter().copied().max().unwrap_or(0);
    let mut sums = [[0.0; N]; 10];
    let mut counts = [0usize; 10];
    for (index, element) in mesh.elements.iter().enumerate() {
        for (local, node) in element.nodes.iter().enumerate() {
            if *node < low || *node > high {
                continue;
            }
            let Some(at) = nodes.iter().position(|n| n == node) else {
                continue;
            };
            for (sum, value) in sums[at].iter_mut().zip(own(index, local)) {
                *sum += value;
            }
            counts[at] += 1;
        }
    }
    (sums, counts)
}

/// The values at the ten nodes of the element `location` is in, each averaged
/// over all the elements at the node as the shown colors are
/// ([`StaticResult::nodal_stress`]), interpolated to `location`. The
/// element's own field was up to 12 % off the color under the point, and the
/// farther from the exact value (Zienkiewicz and Zhu 1987).
/// `own(element, local)` is an element's own value at its node.
pub(crate) fn averaged_at<const N: usize>(
    mesh: &Mesh,
    location: Location,
    own: impl Fn(usize, usize) -> [f64; N],
) -> [f64; N] {
    let (sums, counts) = node_sums(mesh, location.element, own);
    let mut out = [0.0; N];
    for ((sum, count), weight) in sums
        .iter()
        .zip(counts)
        .zip(element::shape(location.natural))
    {
        for (out, sum) in out.iter_mut().zip(sum) {
            *out += weight * sum / count.max(1) as f64;
        }
    }
    out
}

/// The displacement at `location`.
pub fn displacement_at(mesh: &Mesh, displacement: &[Vec3], location: Location) -> Vec3 {
    let nodes = &mesh.elements[location.element].nodes;
    nodes
        .iter()
        .zip(element::shape(location.natural))
        .fold([0.0; 3], |sum, (node, weight)| {
            v3::add_scaled(sum, displacement[*node], weight)
        })
}

/// The values of `result` at `location`.
pub fn values_at(mesh: &Mesh, result: &StaticResult, location: Location) -> ProbeValues {
    let read = |own: &[[SymTensor; 10]]| {
        SymTensor(averaged_at(mesh, location, |element, local| {
            own[element][local].0
        }))
    };
    ProbeValues {
        displacement: displacement_at(mesh, &result.displacement, location),
        stress: read(&result.stress),
        strain: read(&result.strain),
    }
}

/// [`values_at`], or with [`Averaging::Unaveraged`] what the element of
/// `location` alone has there (mitcad#8205).
pub fn read_at(
    mesh: &Mesh,
    result: &StaticResult,
    location: Location,
    averaging: Averaging,
) -> ProbeValues {
    if averaging == Averaging::Averaged {
        return values_at(mesh, result, location);
    }
    let read = |own: &[SymTensor; 10]| {
        let mut out = [0.0; 6];
        for (tensor, weight) in own.iter().zip(element::shape(location.natural)) {
            for (out, value) in out.iter_mut().zip(tensor.0) {
                *out += weight * value;
            }
        }
        SymTensor(out)
    };
    ProbeValues {
        displacement: displacement_at(mesh, &result.displacement, location),
        stress: read(&result.stress[location.element]),
        strain: read(&result.strain[location.element]),
    }
}

/// The values of `result` at the ten nodes of `element` (mitcad#8205: the
/// reading under the pointer), as the colors have them on its side.
pub fn values_at_nodes(
    mesh: &Mesh,
    result: &StaticResult,
    element: usize,
    averaging: Averaging,
) -> [ProbeValues; 10] {
    let at_nodes = |own: &[[SymTensor; 10]]| -> [SymTensor; 10] {
        if averaging == Averaging::Unaveraged {
            return own[element];
        }
        let (sums, counts) = node_sums(mesh, element, |index, local| own[index][local].0);
        std::array::from_fn(|k| SymTensor(sums[k].map(|sum| sum / counts[k].max(1) as f64)))
    };
    let (stress, strain) = (at_nodes(&result.stress), at_nodes(&result.strain));
    std::array::from_fn(|k| ProbeValues {
        displacement: result.displacement[mesh.elements[element].nodes[k]],
        stress: stress[k],
        strain: strain[k],
    })
}

/// The averages at the mesh's nodes that [`values_at`] reads between, made once
/// for the many places of a path (mitcad#8145).
pub struct NodeAverages<'a> {
    mesh: &'a Mesh,
    displacement: &'a [Vec3],
    stress: Vec<SymTensor>,
    strain: Vec<SymTensor>,
}

impl<'a> NodeAverages<'a> {
    pub fn of(mesh: &'a Mesh, result: &'a StaticResult) -> Self {
        Self {
            mesh,
            displacement: &result.displacement,
            stress: result.nodal_stress(mesh),
            strain: result.nodal_strain(mesh),
        }
    }

    /// What [`values_at`] gives there.
    pub fn values_at(&self, location: Location) -> ProbeValues {
        let read = |nodal: &[SymTensor]| {
            SymTensor(between_nodes(self.mesh, location, |node| nodal[node].0))
        };
        ProbeValues {
            displacement: displacement_at(self.mesh, self.displacement, location),
            stress: read(&self.stress),
            strain: read(&self.strain),
        }
    }
}

/// The values `of` gives at the nodes of the element `location` is in, mixed
/// by its shape functions.
pub fn between_nodes<const N: usize>(
    mesh: &Mesh,
    location: Location,
    of: impl Fn(usize) -> [f64; N],
) -> [f64; N] {
    let mut out = [0.0; N];
    let nodes = &mesh.elements[location.element].nodes;
    for (node, weight) in nodes.iter().zip(element::shape(location.natural)) {
        for (out, value) in out.iter_mut().zip(of(*node)) {
            *out += weight * value;
        }
    }
    out
}

/// `values` (one per node: a safety factor, say, that is no component of a
/// tensor) at `location`, by the shape functions and within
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

    /// Two elements on one face, one of 100 MPa throughout and one of 200: at
    /// the face's nodes the averages are 150, as the colors there, and the
    /// value on the face is that from whichever element it is read. Unaveraged
    /// each side has its own, in the colors, a probe and a section's cut, from
    /// the same kept results; back again it is 150.
    #[test]
    fn a_probe_reads_the_averages_the_colors_show() {
        use crate::cut::{CutPlane, section_field};
        use crate::store::{StoredResults, decode, encode};
        use crate::surface::{NodeValues, Quantity, Values, node_field, values_of};

        let mut nodes: Vec<Vec3> = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
        ];
        let mut mid = |a: usize, b: usize| {
            let place = [0, 1, 2].map(|k| 0.5 * (nodes[a][k] + nodes[b][k]));
            if let Some(found) = nodes.iter().position(|p| *p == place) {
                return found;
            }
            nodes.push(place);
            nodes.len() - 1
        };
        let elements = [[0, 1, 2, 3], [0, 2, 1, 4]].map(|corners: [usize; 4]| {
            let mut all = [0; 10];
            all[..4].copy_from_slice(&corners);
            for (at, [a, b]) in all[4..].iter_mut().zip(TET10_EDGES) {
                *at = mid(corners[a], corners[b]);
            }
            Tet10 {
                nodes: all,
                body: 0,
            }
        });
        let mesh = Mesh {
            nodes,
            elements: elements.to_vec(),
            ..Mesh::default()
        };
        let pull = |s: f64| SymTensor([s, 0.0, 0.0, 0.0, 0.0, 0.0]);
        let displacement: Vec<Vec3> = mesh.nodes.iter().map(|p| [0.01 * p[0], 0.0, 0.0]).collect();
        let result = StaticResult {
            load_case: "Pull".to_owned(),
            displacement,
            strain: vec![[pull(0.001); 10], [pull(0.003); 10]],
            stress: vec![[pull(100.0); 10], [pull(200.0); 10]],
            reactions: Vec::new(),
            iterations: 0,
            applied: Default::default(),
        };
        // As a results file keeps them.
        let kept = encode(&StoredResults {
            key: "solved once".to_owned(),
            mesh,
            bodies: vec!["Bar".to_owned()],
            mesh_info: String::new(),
            solution: crate::analysis::StaticSolution {
                cases: vec![result],
                method: crate::solver::Method::Direct,
                dofs: 0,
                memory: 0,
                device: "CPU".to_owned(),
                gpu_full: None,
            },
            eigen: None,
            thermal: None,
            nonlinear: None,
            contact: None,
            structural: None,
            topology: None,
            printed: None,
            vibration: None,
            impact: None,
        });
        let stored = decode(&kept).unwrap();
        let (mesh, result) = (&stored.mesh, &stored.solution.cases[0]);
        for (element, natural) in [(0, [0.2, 0.3, 0.0]), (1, [0.3, 0.2, 0.0])] {
            let read = values_at(mesh, result, Location { element, natural });
            assert!((read.stress.0[0] - 150.0).abs() < 1e-9, "{read:?}");
        }
        // At the first element's own corner its own value.
        let tip = Location {
            element: 0,
            natural: [0.0, 0.0, 1.0],
        };
        assert!((values_at(mesh, result, tip).stress.0[0] - 100.0).abs() < 1e-9);

        // The node at the origin is the first of both elements.
        let strained = Quantity::StrainComponent(0);
        let across = CutPlane::new([0.25, 0.0, 0.0], [1.0, 0.0, 0.0]).unwrap();
        for (averaging, stress, strain) in [
            (Averaging::Averaged, [150.0, 150.0], [0.002, 0.002]),
            (Averaging::Unaveraged, [100.0, 200.0], [0.001, 0.003]),
            (Averaging::Averaged, [150.0, 150.0], [0.002, 0.002]),
        ] {
            let colors = values_of(mesh, result, Quantity::VonMises, averaging);
            let field = node_field(mesh, &colors, None, 0.0);
            let cut = section_field(&field, mesh, &mesh.nodes, &colors, &across);
            let strains = values_of(mesh, result, strained, averaging);
            for element in 0..2 {
                let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
                let own = values_at_nodes(mesh, result, element, averaging)[0];
                assert!(near(own.stress.von_mises(), stress[element]), "{own:?}");
                assert!(near(own.strain.0[0], strain[element]), "{own:?}");
                assert_eq!(own.displacement, result.displacement[0]);
                let on_face = Location {
                    element,
                    natural: [0.25, 0.25, 0.0],
                };
                let probe = read_at(mesh, result, on_face, averaging);
                assert!(near(probe.stress.0[0], stress[element]), "{probe:?}");
                assert!(near(
                    Values::from(&strains).at(mesh, element, 0),
                    strain[element]
                ));
                // What is drawn of the element's side at that node, and where a
                // section crosses the shared face.
                for (drawn, shared) in [(&field, [0.0, 0.0, 0.0]), (&cut.field, [0.25, 0.0, 0.0])] {
                    assert_eq!(drawn.owners.len(), drawn.triangles.len());
                    let seen: Vec<f64> = drawn
                        .triangles
                        .iter()
                        .zip(&drawn.owners)
                        .filter(|(_, owner)| **owner == element as i64)
                        .flat_map(|(triangle, _)| triangle.map(|v| v as usize))
                        .filter(|v| v3::distance(drawn.points[*v], shared) < 1e-12)
                        .map(|v| drawn.values[v])
                        .collect();
                    assert!(!seen.is_empty());
                    assert!(seen.iter().all(|v| near(*v, stress[element])), "{seen:?}");
                }
            }
            assert_eq!(
                values_of(mesh, result, Quantity::Displacement, averaging),
                NodeValues::Nodes(result.displacement.iter().map(|u| v3::norm(*u)).collect())
            );
        }
        // Read only: the file's key and content are as they were.
        assert_eq!(encode(&stored), kept);
    }

    /// Two bodies that touch at x = 1, each with nodes of its own: a place on
    /// the face between them is read in the body it is asked for, one without a
    /// body where [`locate`] finds it, and none is found outside.
    #[test]
    fn places_between_two_bodies_are_found_in_their_own() {
        let mut mesh = Mesh::default();
        for body in 0..2 {
            // The face x = 1 and a corner to either side of it.
            let far = if body == 0 { 0.0 } else { 2.0 };
            let corners: [Vec3; 4] = if body == 0 {
                [
                    [far, 0.0, 0.0],
                    [1.0, 0.0, 0.0],
                    [1.0, 1.0, 0.0],
                    [1.0, 0.0, 1.0],
                ]
            } else {
                [
                    [far, 0.0, 0.0],
                    [1.0, 1.0, 0.0],
                    [1.0, 0.0, 0.0],
                    [1.0, 0.0, 1.0],
                ]
            };
            let first = mesh.nodes.len();
            mesh.nodes.extend(corners);
            for [a, b] in TET10_EDGES {
                let middle = [0, 1, 2].map(|k| 0.5 * (corners[a][k] + corners[b][k]));
                mesh.nodes.push(middle);
            }
            mesh.elements.push(Tet10 {
                nodes: std::array::from_fn(|k| first + k),
                body,
            });
        }
        let between = [1.0, 0.2, 0.2];
        let places = [
            (between, Some(1)),
            ([5.0, 0.0, 0.0], None),
            (between, Some(0)),
            (between, None),
            ([0.8, 0.1, 0.1], Some(1)),
        ];
        let found = locate_each(&mesh, &places);
        let elements: Vec<Option<usize>> = found.iter().map(|at| at.map(|at| at.element)).collect();
        assert_eq!(elements[..3], [Some(1), None, Some(0)]);
        assert_eq!(elements[4], None);
        assert_eq!(found[3], locate(&mesh, between));
    }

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
