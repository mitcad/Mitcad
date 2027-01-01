// SPDX-License-Identifier: MIT
//! Quadratic tetrahedra of air: their shape functions, the matrices
//! `∫ ∇N·∇N` and `∫ N N`, and integrals over the faces on the surface.

use std::collections::{BTreeMap, BTreeSet};

use super::{AirFace, AirMesh, TET_FACES};
use crate::error::{AcousticsError, setup};
use crate::vector::{Vector, add, cross, dot, scale};

/// The middles' corners, in the order of nodes 4 to 9.
const EDGES: [[usize; 2]; 6] = [[0, 1], [1, 2], [0, 2], [0, 3], [1, 3], [2, 3]];

/// Called at a face's Gauss points: the face's nodes, how much each counts
/// there, the place, and the normal out of the air times the area it stands
/// for.
type FaceVisit<'a> = dyn FnMut(&[u32; 6], &[f64; 6], Vector, Vector) + 'a;

/// Gauss points of a tetrahedron, exact to the fifth degree: barycentric
/// coordinates and weights of sum 1 (Walkington, "Quadrature on simplices
/// of arbitrary dimension", 2000).
fn points() -> Vec<([f64; 4], f64)> {
    let mut points = Vec::with_capacity(14);
    for (a, weight) in [
        (0.310_885_919_263_300_6, 0.112_687_925_718_015_85),
        (0.092_735_250_310_891_23, 0.073_493_043_116_361_95),
    ] {
        for place in 0..4 {
            let mut at = [a; 4];
            at[place] = 1.0 - 3.0 * a;
            points.push((at, weight));
        }
    }
    let (a, weight) = (0.045_503_704_125_649_65, 0.042_546_020_777_081_466);
    for [one, other] in EDGES {
        let mut at = [0.5 - a; 4];
        (at[one], at[other]) = (a, a);
        points.push((at, weight));
    }
    points
}

/// Gauss points of a triangle, exact to the fifth degree (Radon 1948): the
/// weights have a sum of 1.
pub(crate) const TRIANGLE: [([f64; 3], f64); 7] = {
    const A: f64 = 0.101_286_507_323_456_33;
    const B: f64 = 0.470_142_064_105_115_05;
    const WA: f64 = 0.125_939_180_544_827_17;
    const WB: f64 = 0.132_394_152_788_506_16;
    const THIRD: f64 = 1.0 / 3.0;
    [
        ([THIRD, THIRD, THIRD], 0.225),
        ([1.0 - 2.0 * A, A, A], WA),
        ([A, 1.0 - 2.0 * A, A], WA),
        ([A, A, 1.0 - 2.0 * A], WA),
        ([1.0 - 2.0 * B, B, B], WB),
        ([B, 1.0 - 2.0 * B, B], WB),
        ([B, B, 1.0 - 2.0 * B], WB),
    ]
};

fn shapes(l: [f64; 4]) -> [f64; 10] {
    let mut n = [0.0; 10];
    for corner in 0..4 {
        n[corner] = l[corner] * (2.0 * l[corner] - 1.0);
    }
    for (edge, [a, b]) in EDGES.into_iter().enumerate() {
        n[4 + edge] = 4.0 * l[a] * l[b];
    }
    n
}

/// The gradients of the shape functions at a point of an element, and six
/// times the volume it stands for there.
fn gradients(corners: &[Vector; 10], l: [f64; 4]) -> ([Vector; 10], f64) {
    // By each barycentric coordinate, then by the three free ones.
    let mut by = [[0.0; 4]; 10];
    for corner in 0..4 {
        by[corner][corner] = 4.0 * l[corner] - 1.0;
    }
    for (edge, [a, b]) in EDGES.into_iter().enumerate() {
        by[4 + edge][a] = 4.0 * l[b];
        by[4 + edge][b] = 4.0 * l[a];
    }
    let free = by.map(|one| [one[1] - one[0], one[2] - one[0], one[3] - one[0]]);
    let mut sides = [[0.0; 3]; 3];
    for (node, slopes) in free.iter().enumerate() {
        for axis in 0..3 {
            sides[axis] = add(sides[axis], scale(corners[node], slopes[axis]));
        }
    }
    let normals = [
        cross(sides[1], sides[2]),
        cross(sides[2], sides[0]),
        cross(sides[0], sides[1]),
    ];
    let volume = dot(sides[0], normals[0]);
    let inverse = normals.map(|n| scale(n, 1.0 / volume));
    let gradients = free.map(|slopes| {
        (0..3).fold([0.0; 3], |sum, axis| {
            add(sum, scale(inverse[axis], slopes[axis]))
        })
    });
    (gradients, volume)
}

/// The two matrices of the air, with one pattern, by rows.
pub(super) struct Matrices {
    pub(super) start: Vec<usize>,
    pub(super) columns: Vec<u32>,
    /// `∫ ∇N·∇N`.
    pub(super) stiffness: Vec<f64>,
    /// `∫ N N`.
    pub(super) mass: Vec<f64>,
}

impl Matrices {
    /// `values x`, of the matrix with such values.
    pub(super) fn times(&self, values: &[f64], x: &[f64]) -> Vec<f64> {
        (0..x.len())
            .map(|row| {
                let range = self.start[row]..self.start[row + 1];
                let columns = &self.columns[range.clone()];
                let entries = columns.iter().zip(&values[range]);
                entries.map(|(column, v)| v * x[*column as usize]).sum()
            })
            .collect()
    }

    /// Adds an element's two matrices to values of this pattern.
    fn scatter(&self, nodes: &[u32; 10], (k, m): &Pair, stiffness: &mut [f64], mass: &mut [f64]) {
        for (i, row) in nodes.iter().enumerate() {
            let begin = self.start[*row as usize];
            let line = &self.columns[begin..self.start[*row as usize + 1]];
            for (j, column) in nodes.iter().enumerate() {
                let place = begin + line.partition_point(|c| c < column);
                stiffness[place] += k[i][j];
                mass[place] += m[i][j];
            }
        }
    }

    pub(super) fn mass_times(&self, x: &[f64]) -> Vec<f64> {
        self.times(&self.mass, x)
    }

    pub(super) fn stiffness_times(&self, x: &[f64]) -> Vec<f64> {
        self.times(&self.stiffness, x)
    }
}

/// An element's two matrices.
type Pair = ([[f64; 10]; 10], [[f64; 10]; 10]);

/// The chambers of the air.
pub(super) struct Rooms {
    /// By element: its chamber's place.
    pub(super) of: Vec<usize>,
    /// By chamber: the name the mesh has for it, ascending.
    pub(super) names: Vec<u32>,
    /// m³.
    pub(super) volumes: Vec<f64>,
}

/// The opening between two chambers: the equations of the first one's
/// elements, summed over the nodes that both have. For a pressure `p` that
/// swings at the wave number `k` they give what goes through it,
/// `∮ ∂p/∂n dS = (stiffness − k² mass) · p`.
pub(super) struct Joint {
    /// The chambers' places, the lower one first.
    pub(super) between: [usize; 2],
    pub(super) stiffness: Vec<f64>,
    pub(super) mass: Vec<f64>,
}

impl AirMesh {
    fn corners_of(&self, tet: usize) -> [Vector; 10] {
        self.tets[tet].map(|node| self.nodes[node as usize])
    }

    /// Whether it can be used: every index in range, every element the
    /// right way round, every node in one.
    pub(super) fn check(&self) -> Result<(), AcousticsError> {
        if self.tets.is_empty() {
            return setup("the box has no air in it");
        }
        if self.regions.len() != self.tets.len() {
            return setup("the air's mesh has an element without a region");
        }
        if !self.chambers.is_empty() && self.chambers.len() != self.tets.len() {
            return setup("the air's mesh has an element without a chamber");
        }
        let mut used = vec![false; self.nodes.len()];
        for node in self.tets.iter().flatten() {
            match used.get_mut(*node as usize) {
                Some(used) => *used = true,
                None => {
                    return setup("the air's mesh has an element with a node that is not there");
                }
            }
        }
        if used.contains(&false) {
            return setup("the air's mesh has a node that no element uses");
        }
        let there = |face: &AirFace| (face.tet as usize) < self.tets.len() && face.side < 4;
        if !self.faces.iter().all(there) {
            return setup("the air's mesh has a face of an element that is not there");
        }
        Ok(())
    }

    /// The separate bodies of air: the body of each element, and the volume
    /// of each body.
    pub(super) fn bodies(&self) -> (Vec<usize>, Vec<f64>) {
        let mut parent: Vec<u32> = (0..self.nodes.len() as u32).collect();
        fn root(parent: &mut [u32], mut node: u32) -> u32 {
            while parent[node as usize] != node {
                let above = parent[parent[node as usize] as usize];
                parent[node as usize] = above;
                node = above;
            }
            node
        }
        for tet in &self.tets {
            let first = root(&mut parent, tet[0]);
            for node in &tet[1..] {
                let other = root(&mut parent, *node);
                parent[other as usize] = first;
            }
        }
        let mut names: Vec<u32> = Vec::new();
        let mut volumes: Vec<f64> = Vec::new();
        let mut of = Vec::with_capacity(self.tets.len());
        for (index, tet) in self.tets.iter().enumerate() {
            let name = root(&mut parent, tet[0]);
            let body = match names.iter().position(|one| *one == name) {
                Some(body) => body,
                None => {
                    names.push(name);
                    volumes.push(0.0);
                    names.len() - 1
                }
            };
            of.push(body);
            let corners = self.corners_of(index);
            for (l, weight) in points() {
                volumes[body] += weight * gradients(&corners, l).1 / 6.0;
            }
        }
        (of, volumes)
    }

    /// The volume of an element, m³.
    fn volume_of(&self, tet: usize, points: &[([f64; 4], f64)]) -> f64 {
        let corners = self.corners_of(tet);
        let part = |(l, weight): &([f64; 4], f64)| weight * gradients(&corners, *l).1 / 6.0;
        points.iter().map(part).sum()
    }

    /// The chambers: those the mesh names, else its separate bodies.
    pub(super) fn rooms(&self) -> Rooms {
        if self.chambers.is_empty() {
            let (of, volumes) = self.bodies();
            return Rooms {
                of,
                names: (0..volumes.len() as u32).collect(),
                volumes,
            };
        }
        let mut names = self.chambers.clone();
        names.sort_unstable();
        names.dedup();
        let place = |name: &u32| names.partition_point(|one| one < name);
        let of: Vec<usize> = self.chambers.iter().map(place).collect();
        let mut volumes = vec![0.0; names.len()];
        let points = points();
        for (tet, room) in of.iter().enumerate() {
            volumes[*room] += self.volume_of(tet, &points);
        }
        Rooms { of, names, volumes }
    }

    /// `∫ N dV` over each chamber, at the mesh's nodes.
    pub(super) fn over_rooms(&self, rooms: &Rooms) -> Vec<Vec<f64>> {
        let mut loads = vec![vec![0.0; self.nodes.len()]; rooms.volumes.len()];
        let points = points();
        for (tet, room) in rooms.of.iter().enumerate() {
            let corners = self.corners_of(tet);
            for (l, weight) in &points {
                let share = weight * gradients(&corners, *l).1 / 6.0;
                for (node, n) in self.tets[tet].iter().zip(shapes(*l)) {
                    loads[*room][*node as usize] += share * n;
                }
            }
        }
        loads
    }

    /// The openings between two chambers whose air is one.
    pub(super) fn joints(&self, rooms: &Rooms) -> Result<Vec<Joint>, AcousticsError> {
        let mut first = vec![usize::MAX; self.nodes.len()];
        let mut shared: BTreeMap<[usize; 2], BTreeSet<u32>> = BTreeMap::new();
        for (tet, room) in rooms.of.iter().enumerate() {
            for node in &self.tets[tet] {
                let own = &mut first[*node as usize];
                if *own == usize::MAX {
                    *own = *room;
                } else if *own != *room {
                    let between = [(*own).min(*room), (*own).max(*room)];
                    shared.entry(between).or_default().insert(*node);
                }
            }
        }
        let points = points();
        let mut joints = Vec::with_capacity(shared.len());
        for (between, nodes) in shared {
            let mut stiffness = vec![0.0; self.nodes.len()];
            let mut mass = vec![0.0; self.nodes.len()];
            for (tet, of) in self.tets.iter().enumerate() {
                if rooms.of[tet] != between[0] || !of.iter().any(|node| nodes.contains(node)) {
                    continue;
                }
                let (k, m) = self.element(tet, &points)?;
                for (i, row) in of.iter().enumerate() {
                    if !nodes.contains(row) {
                        continue;
                    }
                    for (j, column) in of.iter().enumerate() {
                        stiffness[*column as usize] += k[i][j];
                        mass[*column as usize] += m[i][j];
                    }
                }
            }
            joints.push(Joint {
                between,
                stiffness,
                mass,
            });
        }
        Ok(joints)
    }

    fn element(&self, tet: usize, points: &[([f64; 4], f64)]) -> Result<Pair, AcousticsError> {
        let corners = self.corners_of(tet);
        let mut stiffness = [[0.0; 10]; 10];
        let mut mass = [[0.0; 10]; 10];
        for (l, weight) in points {
            let n = shapes(*l);
            let (g, volume) = gradients(&corners, *l);
            if volume.is_nan() || volume <= 0.0 {
                return setup("the air's mesh has an element turned inside out");
            }
            let share = weight * volume / 6.0;
            for i in 0..10 {
                for j in 0..=i {
                    stiffness[i][j] += share * dot(g[i], g[j]);
                    mass[i][j] += share * n[i] * n[j];
                }
            }
        }
        for i in 0..10 {
            for j in 0..i {
                stiffness[j][i] = stiffness[i][j];
                mass[j][i] = mass[i][j];
            }
        }
        Ok((stiffness, mass))
    }

    /// The matrices of all the air.
    pub(super) fn matrices(&self) -> Result<Matrices, AcousticsError> {
        let nodes = self.nodes.len();
        // The elements of each node, then the nodes of those.
        let mut first = vec![0usize; nodes + 1];
        for node in self.tets.iter().flatten() {
            first[*node as usize + 1] += 1;
        }
        for node in 0..nodes {
            first[node + 1] += first[node];
        }
        let mut next = first.clone();
        let mut around = vec![0u32; first[nodes]];
        for (tet, of) in self.tets.iter().enumerate() {
            for node in of {
                around[next[*node as usize]] = tet as u32;
                next[*node as usize] += 1;
            }
        }
        let mut start = Vec::with_capacity(nodes + 1);
        let mut columns: Vec<u32> = Vec::new();
        let mut seen = vec![u32::MAX; nodes];
        start.push(0);
        for node in 0..nodes {
            let begin = columns.len();
            for tet in &around[first[node]..first[node + 1]] {
                for other in &self.tets[*tet as usize] {
                    if seen[*other as usize] != node as u32 {
                        seen[*other as usize] = node as u32;
                        columns.push(*other);
                    }
                }
            }
            columns[begin..].sort_unstable();
            start.push(columns.len());
        }
        let mut stiffness = vec![0.0; columns.len()];
        let mut mass = vec![0.0; columns.len()];
        let mut matrices = Matrices {
            start,
            columns,
            stiffness: Vec::new(),
            mass: Vec::new(),
        };
        let points = points();
        for (tet, of) in self.tets.iter().enumerate() {
            let pair = self.element(tet, &points)?;
            matrices.scatter(of, &pair, &mut stiffness, &mut mass);
        }
        (matrices.stiffness, matrices.mass) = (stiffness, mass);
        Ok(matrices)
    }

    /// The values of the matrices of a region's elements alone, `∫ ∇N·∇N`
    /// and `∫ N N`, in the pattern of the whole air's.
    pub(super) fn region_values(
        &self,
        region: u32,
        whole: &Matrices,
    ) -> Result<(Vec<f64>, Vec<f64>), AcousticsError> {
        let mut stiffness = vec![0.0; whole.columns.len()];
        let mut mass = vec![0.0; whole.columns.len()];
        let points = points();
        for (tet, of) in self.tets.iter().enumerate() {
            if self.regions[tet] == region {
                let pair = self.element(tet, &points)?;
                whole.scatter(of, &pair, &mut stiffness, &mut mass);
            }
        }
        Ok((stiffness, mass))
    }

    /// Calls `visit` at the Gauss points of a face.
    pub(super) fn over_face(&self, face: &AirFace, visit: &mut FaceVisit<'_>) {
        let tet = &self.tets[face.tet as usize];
        let nodes = TET_FACES[face.side as usize].map(|local| tet[local]);
        let places = nodes.map(|node| self.nodes[node as usize]);
        for ([a, b, c], weight) in TRIANGLE {
            let n = [
                a * (2.0 * a - 1.0),
                b * (2.0 * b - 1.0),
                c * (2.0 * c - 1.0),
                4.0 * a * b,
                4.0 * b * c,
                4.0 * c * a,
            ];
            let from = 4.0 * a - 1.0;
            let along_b = [-from, 4.0 * b - 1.0, 0.0, 4.0 * (a - b), 4.0 * c, -4.0 * c];
            let along_c = [-from, 0.0, 4.0 * c - 1.0, -4.0 * b, 4.0 * b, 4.0 * (a - c)];
            let whole = |shares: &[f64; 6]| {
                (0..6).fold([0.0; 3], |sum, k| add(sum, scale(places[k], shares[k])))
            };
            let normal = cross(whole(&along_b), whole(&along_c));
            visit(&nodes, &n, whole(&n), scale(normal, 0.5 * weight));
        }
    }
}
