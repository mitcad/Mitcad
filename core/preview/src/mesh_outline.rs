// SPDX-License-Identifier: MIT
//! The lines that show a triangle mesh without filling it (mitcad#6849).
//!
//! A mesh body's face has no edges, only triangles, so what is to be
//! outlined has to be found in them. [`mesh_outline`] takes the sides of
//! the triangles where
//!
//! - the mesh ends (a side of one triangle: an open mesh's border, a hole's
//!   rim) or more than two triangles meet;
//! - the surface turns by the crease angle or more, where the view shades
//!   the mesh sharp too ([`crate::shading`]).
//!
//! A closed mesh that is smooth all over (a ball, a rounded casting) has
//! neither. It is outlined where its surface turns away from each of its
//! three axes, on the triangles' sides: three rings about a ball.
//!
//! Nodes at the same place are one, as files that repeat each triangle's
//! corners give them.

use std::collections::HashMap;

use mitcad_vec3::{Vec3, dot, scale};

use crate::shading::triangle_normal;

/// The least part of a unit normal along an axis that faces along it: a wall
/// parallel to the axis does not, whatever the rounding of its nodes.
const FACING: f64 = 1e-4;

/// How many triangles without area in a row are passed over to the surface
/// beside them.
const MAX_SLIVERS: usize = 32;

/// One triangle's side: the nodes it joins, the smaller first.
#[derive(Clone, Copy)]
struct Side {
    ends: (u32, u32),
    triangle: u32,
    /// The triangle runs from the smaller node to the larger one.
    forward: bool,
}

/// The outline of the mesh with the nodes `nodes` and the triangles
/// `triangles` (indices into `nodes`, from 0) as lines through its nodes: a
/// closed line ends with the node it starts with. The surface is sharp from
/// `crease_degrees` between neighboring triangles, however they are wound. A
/// triangle with an index out of range, a node that is not finite or two
/// corners at one place is left out. Empty only without triangles to show.
pub fn mesh_outline(nodes: &[Vec3], triangles: &[[u32; 3]], crease_degrees: f64) -> Vec<Vec<u32>> {
    let mesh = Sides::of(nodes, triangles);
    let smooth = crease_degrees.to_radians().cos();
    let mut shown: Vec<(u32, u32)> = Vec::new();
    // The two normals at each side that is not shown as an edge.
    let mut inside: Vec<((u32, u32), Vec3, Vec3)> = Vec::new();
    for sides in mesh.sides.chunk_by(|a, b| a.ends == b.ends) {
        let [one, other] = sides else {
            shown.push(sides[0].ends);
            continue;
        };
        let (Some(a), Some(b)) = (mesh.normal(one.triangle), mesh.normal(other.triangle)) else {
            continue;
        };
        // Two triangles wound alike run along their side opposite ways.
        let b = if one.forward == other.forward {
            scale(b, -1.0)
        } else {
            b
        };
        if dot(a, b) < smooth {
            shown.push(one.ends);
        } else {
            inside.push((one.ends, a, b));
        }
    }
    if shown.is_empty() {
        shown.extend(
            inside
                .iter()
                .filter(|(_, a, b)| (0..3).any(|k| (a[k] > FACING) != (b[k] > FACING)))
                .map(|(ends, _, _)| *ends),
        );
    }
    lines(&shown)
}

/// The sides of a mesh's triangles, those of the same two nodes together.
struct Sides {
    sides: Vec<Side>,
    /// Each triangle's corners as merged nodes, none when it is left out.
    corners: Vec<Option<[u32; 3]>>,
    normals: Vec<Option<Vec3>>,
    nodes: Vec<Vec3>,
}

impl Sides {
    fn of(nodes: &[Vec3], triangles: &[[u32; 3]]) -> Self {
        // Each node as the first one at its place (-0 is 0).
        let mut first: HashMap<[u64; 3], u32> = HashMap::with_capacity(nodes.len());
        let merged: Vec<Option<u32>> = nodes
            .iter()
            .enumerate()
            .map(|(i, p)| {
                p.iter().all(|c| c.is_finite()).then(|| {
                    *first
                        .entry(p.map(|c| (c + 0.0).to_bits()))
                        .or_insert(i as u32)
                })
            })
            .collect();
        let corners: Vec<Option<[u32; 3]>> = triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| merged.get(i as usize).copied().flatten());
                let (a, b, c) = (a?, b?, c?);
                (a != b && b != c && c != a).then_some([a, b, c])
            })
            .collect();
        let normals = corners
            .iter()
            .map(|t| t.as_ref().and_then(|t| triangle_normal(nodes, t)))
            .collect();
        let mut sides: Vec<Side> = Vec::with_capacity(3 * triangles.len());
        for (t, corners) in corners.iter().enumerate() {
            let Some([a, b, c]) = *corners else { continue };
            for (from, to) in [(a, b), (b, c), (c, a)] {
                sides.push(Side {
                    ends: (from.min(to), from.max(to)),
                    triangle: t as u32,
                    forward: from < to,
                });
            }
        }
        sides.sort_unstable_by_key(|side| (side.ends, side.triangle));
        Self {
            sides,
            corners,
            normals,
            nodes: nodes.to_vec(),
        }
    }

    /// The triangle's normal by its winding. One without area lies along its
    /// longest side on the triangle beyond it and takes that one's, so that
    /// the triangles beyond its other sides meet the surface, not noise.
    fn normal(&self, triangle: u32) -> Option<Vec3> {
        let mut at = triangle;
        let mut turned = false;
        for _ in 0..=MAX_SLIVERS {
            if let Some(normal) = self.normals[at as usize] {
                return Some(if turned { scale(normal, -1.0) } else { normal });
            }
            let corners = self.corners[at as usize]?;
            let length = |k: usize| {
                let (p, q) = (
                    self.nodes[corners[k] as usize],
                    self.nodes[corners[(k + 1) % 3] as usize],
                );
                (0..3).map(|i| (q[i] - p[i]).powi(2)).sum::<f64>()
            };
            let k = (0..3).max_by(|&a, &b| length(a).total_cmp(&length(b)))?;
            let (from, to) = (corners[k], corners[(k + 1) % 3]);
            let ends = (from.min(to), from.max(to));
            let start = self.sides.partition_point(|side| side.ends < ends);
            let [one, other, rest @ ..] = &self.sides[start..] else {
                return None;
            };
            if other.ends != ends || rest.first().is_some_and(|side| side.ends == ends) {
                return None;
            }
            turned ^= one.forward == other.forward;
            at = if one.triangle == at {
                other.triangle
            } else {
                one.triangle
            };
        }
        None
    }
}

/// The segments joined end to end into lines, which part where other than
/// two of them meet.
fn lines(segments: &[(u32, u32)]) -> Vec<Vec<u32>> {
    let mut at: Vec<(u32, usize)> = segments
        .iter()
        .enumerate()
        .flat_map(|(i, &(a, b))| [(a, i), (b, i)])
        .collect();
    at.sort_unstable();
    let around = |node: u32| {
        let start = at.partition_point(|&(n, _)| n < node);
        let end = at.partition_point(|&(n, _)| n <= node);
        &at[start..end]
    };
    let mut used = vec![false; segments.len()];
    let mut follow = |mut segment: usize, mut node: u32| {
        let mut line = vec![node];
        while !used[segment] {
            used[segment] = true;
            let (a, b) = segments[segment];
            node = if node == a { b } else { a };
            line.push(node);
            if let [(_, one), (_, other)] = around(node) {
                segment = if *one == segment { *other } else { *one };
            }
        }
        line
    };
    let mut lines = Vec::new();
    // From the ends and the corners first; what is left are closed rings.
    for &(node, segment) in &at {
        if around(node).len() != 2 {
            lines.push(follow(segment, node));
        }
    }
    for (segment, &(from, _)) in segments.iter().enumerate() {
        lines.push(follow(segment, from));
    }
    lines.retain(|line| line.len() > 1);
    lines
}
