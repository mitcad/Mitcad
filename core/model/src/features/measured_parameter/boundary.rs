// SPDX-License-Identifier: MIT
//! The boundary of a set of faces of one body (mitcad#5629: a Measured
//! Parameter of Measure's Boundary length, Outer and Inner of several
//! faces), worked out as Measure's rows work it out
//! (`app/commands/MeasureSets.cpp`, `faceSetBoundary`): the edges that
//! bound exactly one face of the set (an edge two faces of the set share,
//! a bend's tangent line and a seam are left out), joined into loops where
//! they share a vertex; the outer loop is the longest of the loops on the
//! faces' outer wires (the longest of all where none is), the others are
//! the holes' loops.

use std::collections::{BTreeMap, BTreeSet};

use crate::kernel::FaceSetEdge;

/// The boundary of a set of faces.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct FaceSetBoundary {
    /// The edges that bound exactly one face of the set, by their index in
    /// the edges given, in that order.
    pub edges: Vec<usize>,
    /// Those edges joined into loops where they share a vertex, each loop
    /// in the order of the edges given, the loops in the order their first
    /// edges come.
    pub loops: Vec<Vec<usize>>,
    pub loop_lengths: Vec<f64>,
    /// The outer loop (an index of `loops`); None without loops.
    pub outer: Option<usize>,
    pub total: f64,
    /// The outer loop's length, and the other loops' (the holes') added
    /// together.
    pub outer_length: f64,
    pub inner_length: f64,
}

/// The vertices' groups (union-find), each vertex by its index.
#[derive(Default)]
struct VertexGroups {
    parent: BTreeMap<usize, usize>,
}

impl VertexGroups {
    fn root(&mut self, vertex: usize) -> usize {
        let mut top = vertex;
        loop {
            let up = *self.parent.entry(top).or_insert(top);
            if up == top {
                break;
            }
            top = up;
        }
        // Shortened for the next look-up.
        let mut at = vertex;
        while at != top {
            let next = self.parent[&at];
            self.parent.insert(at, top);
            at = next;
        }
        top
    }

    fn join(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.root(a), self.root(b));
        if ra != rb {
            self.parent.insert(ra.max(rb), ra.min(rb));
        }
    }
}

/// What a boundary edge's loop is known by: its vertices' group, or the
/// edge itself for an edge without vertices (a loop of its own).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum LoopKey {
    Group(usize),
    Lone(usize),
}

/// The boundary of the faces `faces` (indices of a body's faces) among the
/// body's `edges`; each face once, however often it is given.
pub(crate) fn face_set_boundary(edges: &[FaceSetEdge], faces: &[usize]) -> FaceSetBoundary {
    let picked: BTreeSet<usize> = faces.iter().copied().collect();
    let in_set = |face: Option<usize>| face.is_some_and(|f| picked.contains(&f));
    let mut boundary = FaceSetBoundary::default();
    let mut groups = VertexGroups::default();
    for (i, edge) in edges.iter().enumerate() {
        // Exactly one of its sides in the set: an edge two faces of the set
        // share and a seam of a face of the set (the face on both sides)
        // are inside it.
        let sides = usize::from(in_set(edge.faces[0])) + usize::from(in_set(edge.faces[1]));
        if sides != 1 {
            continue;
        }
        boundary.edges.push(i);
        if let [Some(a), Some(b)] = edge.vertices {
            groups.join(a, b);
        }
    }
    let mut loop_of: BTreeMap<LoopKey, usize> = BTreeMap::new();
    for &index in &boundary.edges {
        let edge = &edges[index];
        let key = match edge.vertices[0].or(edge.vertices[1]) {
            Some(vertex) => LoopKey::Group(groups.root(vertex)),
            None => LoopKey::Lone(index),
        };
        let at = *loop_of.entry(key).or_insert_with(|| {
            boundary.loops.push(Vec::new());
            boundary.loop_lengths.push(0.0);
            boundary.loops.len() - 1
        });
        boundary.loops[at].push(index);
        boundary.loop_lengths[at] += edge.length;
        boundary.total += edge.length;
    }
    // The outer loop: the longest on the faces' outer wires (a hole's loop
    // lies on a face's inner wire), else the longest.
    let on_outer_wire = |members: &[usize]| members.iter().any(|&i| edges[i].outer_wire);
    let mut outer: Option<usize> = None;
    for outer_only in [true, false] {
        for (l, members) in boundary.loops.iter().enumerate() {
            if outer_only && !on_outer_wire(members) {
                continue;
            }
            if outer.is_none_or(|o| boundary.loop_lengths[l] > boundary.loop_lengths[o]) {
                outer = Some(l);
            }
        }
        if outer.is_some() {
            break;
        }
    }
    boundary.outer = outer;
    if let Some(o) = outer {
        boundary.outer_length = boundary.loop_lengths[o];
        boundary.inner_length = boundary.total - boundary.outer_length;
    }
    boundary
}

#[cfg(test)]
#[path = "boundary_tests.rs"]
mod tests;
