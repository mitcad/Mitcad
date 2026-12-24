// SPDX-License-Identifier: MIT
//! The body's edges and vertices in its mesh, from the faces of the
//! boundary triangles: a boundary edge between triangles of two faces lies
//! on an edge of the body between them, and a node where three or more
//! faces meet is a vertex of the body (the volume mesher keeps such corners
//! where they are). The segments between the same two faces are cut into
//! chains at the vertices, one chain per edge of the body; the caller
//! names them (two edges between the same faces by where they are).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::curved::boundary_edges;
use crate::volume::VolumeMesh;

/// The segments of one edge of the body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EdgeChain {
    /// The faces on either side, lower first.
    pub faces: [u32; 2],
    /// End node, mid node, end node.
    pub segments: Vec<[usize; 3]>,
}

/// A node where three or more faces meet.
#[derive(Clone, Debug, PartialEq)]
pub struct Corner {
    pub node: usize,
    /// Sorted.
    pub faces: Vec<u32>,
}

/// The chains and corners of a mesh.
pub fn find(mesh: &VolumeMesh) -> (Vec<EdgeChain>, Vec<Corner>) {
    let mut node_faces: HashMap<usize, BTreeSet<u32>> = HashMap::new();
    let mut by_pair: BTreeMap<(u32, u32), Vec<[usize; 3]>> = BTreeMap::new();
    let mut edges: Vec<((usize, usize), crate::curved::BoundaryEdge)> =
        boundary_edges(mesh).into_iter().collect();
    edges.sort_by_key(|(key, _)| *key);
    for ((a, b), edge) in edges {
        for &f in &edge.faces {
            node_faces.entry(a).or_default().insert(f);
            node_faces.entry(b).or_default().insert(f);
        }
        if let [f, g] = edge.faces[..]
            && f != g
        {
            by_pair
                .entry((f.min(g), f.max(g)))
                .or_default()
                .push([a, edge.mid, b]);
        }
    }
    let mut corners: Vec<Corner> = node_faces
        .iter()
        .filter(|(_, faces)| faces.len() >= 3)
        .map(|(&node, faces)| Corner {
            node,
            faces: faces.iter().copied().collect(),
        })
        .collect();
    corners.sort_by_key(|c| c.node);
    let is_corner = |node: usize| node_faces.get(&node).is_some_and(|f| f.len() >= 3);
    let mut chains = Vec::new();
    for ((f, g), segments) in by_pair {
        // Segments joined at a node that is no corner and that just these
        // two segments of the pair share.
        let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, s) in segments.iter().enumerate() {
            at.entry(s[0]).or_default().push(i);
            at.entry(s[2]).or_default().push(i);
        }
        let mut parent: Vec<usize> = (0..segments.len()).collect();
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        let mut joints: Vec<(&usize, &Vec<usize>)> = at.iter().collect();
        joints.sort_by_key(|(node, _)| **node);
        for (&node, list) in joints {
            if let [i, j] = list[..]
                && !is_corner(node)
            {
                let (ri, rj) = (root(&mut parent, i), root(&mut parent, j));
                parent[ri.max(rj)] = ri.min(rj);
            }
        }
        let mut groups: BTreeMap<usize, Vec<[usize; 3]>> = BTreeMap::new();
        for (i, s) in segments.iter().enumerate() {
            let r = root(&mut parent, i);
            groups.entry(r).or_default().push(*s);
        }
        for segments in groups.into_values() {
            chains.push(EdgeChain {
                faces: [f, g],
                segments,
            });
        }
    }
    (chains, corners)
}
