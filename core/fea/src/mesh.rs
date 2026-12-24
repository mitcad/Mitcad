// SPDX-License-Identifier: MIT
//! The analysis mesh: nodes, quadratic tetrahedra (tet10) and the boundary
//! entities that loads and supports select.
//!
//! The mesher (`core/tetmesh`, mitcad#1335 section 7.1) gives every
//! boundary triangle the tag of the body's face it lies on, every boundary
//! edge segment the tag of its edge and every corner node the tag of its
//! vertex; the study maps topological names to these tags. Tests build the
//! same data by hand.

use mitcad_vec3::Vec3;

use crate::element;
use crate::error::FeaError;

/// The corners of each edge of a tet10, in the order of its mid-edge nodes
/// 4 to 9.
pub const TET10_EDGES: [[usize; 2]; 6] = [[0, 1], [1, 2], [0, 2], [0, 3], [1, 3], [2, 3]];

/// The faces of a tet10 as local node indices: three corners ordered so
/// that the normal `(p1 - p0) × (p2 - p0)` points out of a positively
/// oriented element, then the mid-edge nodes of the edges (c0, c1),
/// (c1, c2), (c2, c0). Face `i` is the one opposite corner `i`.
pub const TET10_FACES: [[usize; 6]; 4] = [
    [1, 2, 3, 5, 9, 8],
    [0, 3, 2, 7, 9, 6],
    [0, 1, 3, 4, 8, 7],
    [0, 2, 1, 6, 5, 4],
];

/// A quadratic tetrahedron: corners 0 to 3, positively oriented
/// (`(p1 - p0) × (p2 - p0) · (p3 - p0) > 0`), then the mid-edge nodes in
/// the order of [`TET10_EDGES`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tet10 {
    /// Node indices.
    pub nodes: [usize; 10],
    /// The body the element belongs to (an index into the study's bodies).
    pub body: usize,
}

/// A boundary triangle: an element's face lying on a face of its body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundaryFace {
    /// The element.
    pub element: usize,
    /// Which of its faces ([`TET10_FACES`]).
    pub local: usize,
    /// The tag of the body's face.
    pub face: u32,
}

/// A segment of a body's edge: its end nodes and its mid node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundaryEdge {
    /// End, mid, end.
    pub nodes: [usize; 3],
    /// The tag of the body's edge.
    pub edge: u32,
}

/// A node on a vertex of a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaggedVertex {
    /// The node.
    pub node: usize,
    /// The tag of the body's vertex.
    pub vertex: u32,
}

/// A tet10 mesh of one or more bodies. Bodies do not share nodes (each is
/// meshed on its own; contacts join them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    /// Node positions.
    pub nodes: Vec<Vec3>,
    /// Elements.
    pub elements: Vec<Tet10>,
    /// Tagged boundary triangles.
    pub faces: Vec<BoundaryFace>,
    /// Tagged boundary edge segments.
    pub edges: Vec<BoundaryEdge>,
    /// Tagged vertex nodes.
    pub vertices: Vec<TaggedVertex>,
}

impl Mesh {
    /// The six nodes of a boundary triangle, corners first.
    pub fn face_nodes(&self, face: &BoundaryFace) -> [usize; 6] {
        let element = &self.elements[face.element];
        TET10_FACES[face.local].map(|local| element.nodes[local])
    }

    /// The boundary triangles whose face tag is in `tags`.
    pub fn faces_tagged<'a>(
        &'a self,
        tags: &'a [u32],
    ) -> impl Iterator<Item = &'a BoundaryFace> + 'a {
        self.faces
            .iter()
            .filter(move |face| tags.contains(&face.face))
    }

    /// The edge segments whose edge tag is in `tags`.
    pub fn edges_tagged<'a>(
        &'a self,
        tags: &'a [u32],
    ) -> impl Iterator<Item = &'a BoundaryEdge> + 'a {
        self.edges
            .iter()
            .filter(move |edge| tags.contains(&edge.edge))
    }

    /// The nodes whose vertex tag is in `tags`.
    pub fn vertices_tagged<'a>(&'a self, tags: &'a [u32]) -> impl Iterator<Item = usize> + 'a {
        self.vertices
            .iter()
            .filter(move |vertex| tags.contains(&vertex.vertex))
            .map(|vertex| vertex.node)
    }

    /// The element's node positions.
    pub fn element_points(&self, element: usize) -> [Vec3; 10] {
        self.elements[element].nodes.map(|node| self.nodes[node])
    }

    /// Checks the mesh for an analysis of `bodies` bodies: every index in
    /// range, every node used by an element, no node shared by two bodies,
    /// every element's Jacobian positive at its integration points and
    /// nodes.
    pub fn validate(&self, bodies: usize) -> Result<(), FeaError> {
        let node_count = self.nodes.len();
        let mut owner: Vec<Option<usize>> = vec![None; node_count];
        for (index, element) in self.elements.iter().enumerate() {
            if element.body >= bodies {
                return Err(FeaError::InvalidMesh(format!(
                    "element {index} names body {} of {bodies}",
                    element.body
                )));
            }
            for &node in &element.nodes {
                if node >= node_count {
                    return Err(FeaError::InvalidMesh(format!(
                        "element {index} names node {node} of {node_count}"
                    )));
                }
                match owner[node] {
                    Some(body) if body != element.body => {
                        return Err(FeaError::InvalidMesh(format!(
                            "node {node} belongs to bodies {body} and {}",
                            element.body
                        )));
                    }
                    _ => owner[node] = Some(element.body),
                }
            }
            let points = self.element_points(index);
            if !element::jacobian_positive(&points) {
                return Err(FeaError::InvalidMesh(format!(
                    "element {index} is inverted or flat"
                )));
            }
        }
        if let Some(node) = owner.iter().position(Option::is_none) {
            return Err(FeaError::InvalidMesh(format!(
                "node {node} belongs to no element"
            )));
        }
        for face in &self.faces {
            if face.element >= self.elements.len() || face.local >= 4 {
                return Err(FeaError::InvalidMesh(format!(
                    "a boundary triangle of face {} names element {} side {}",
                    face.face, face.element, face.local
                )));
            }
        }
        for edge in &self.edges {
            if edge.nodes.iter().any(|&node| node >= node_count) {
                return Err(FeaError::InvalidMesh(format!(
                    "a segment of edge {} names a node out of range",
                    edge.edge
                )));
            }
        }
        for vertex in &self.vertices {
            if vertex.node >= node_count {
                return Err(FeaError::InvalidMesh(format!(
                    "vertex {} names node {} of {node_count}",
                    vertex.vertex, vertex.node
                )));
            }
        }
        Ok(())
    }

    /// The body of each node (after [`Mesh::validate`]).
    pub fn node_bodies(&self) -> Vec<usize> {
        let mut bodies = vec![0; self.nodes.len()];
        for element in &self.elements {
            for &node in &element.nodes {
                bodies[node] = element.body;
            }
        }
        bodies
    }
}
