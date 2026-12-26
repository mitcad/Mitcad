// SPDX-License-Identifier: MIT
//! Display normals of a triangle mesh that keep its sharp edges
//! (mitcad#2795).
//!
//! A mesh read from a file (STL, OBJ, the meshes of imported models) shares
//! each node between all the triangles around it. Shaded with one normal
//! per node, the average of those triangles' normals, every hard edge is
//! rounded off: the normals of a flat top tilt towards the walls at its
//! rim, and long thin triangles from rim to rim show false ripples and
//! streaks across a flat face. A triangle without area adds a direction of
//! its own on top.
//!
//! [`crease_shading`] gives each node one copy per smooth group of the
//! triangles around it instead. Two triangles that share an edge at the
//! node are in one group when their normals part by less than the crease
//! angle ([`CREASE_DEGREES`]): a curved surface stays smooth, a hard edge
//! stays sharp and a flat face is shaded flat. A copy's normal is the
//! average of its group's normals weighted by the triangles' angles at the
//! node, so that how a flat face is cut into triangles does not tilt it.
//! Triangles without area (all three nodes on a line) are left out: they
//! cover nothing and their direction is noise.
//!
//! Only what is drawn changes: the mesh itself (its nodes, triangles and
//! their connections) stays as the file has it.

use mitcad_vec3::{Vec3, add, cross, dot, norm, scale, sub, unit};

/// The angle between two triangles' normals, in degrees, from which the
/// edge between them is drawn sharp. Below it the surface is shaded
/// smoothly across the edge: a curve cut into ten or more pieces per turn
/// (36° or less) stays round, a right-angled or a 45° edge stays sharp.
pub const CREASE_DEGREES: f64 = 40.0;

/// A triangle is taken as without area when its height is below this
/// fraction of its longest side. Meshes read from files store their nodes
/// in single precision (STL), so a triangle whose nodes lie on a line gets
/// a height of about 1e-7 of its length from the rounding, and a direction
/// that is noise.
const FLAT_RATIO: f64 = 1e-6;

/// More groups than this at one node are not compared with each other for
/// [`crease_shading`]'s second step (a fan of hundreds of slivers), so that
/// the work stays linear.
const MAX_GROUPS_COMPARED: usize = 64;

/// The mesh as it is to be drawn: its nodes copied once per smooth group.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CreaseShading {
    /// For each vertex drawn, the node of the mesh it is a copy of.
    pub sources: Vec<u32>,
    /// Each vertex's unit normal.
    pub normals: Vec<Vec3>,
    /// The mesh's triangles with area, in its order and with its winding,
    /// on the vertices drawn.
    pub triangles: Vec<[u32; 3]>,
}

/// The display vertices, normals and triangles of a mesh with the nodes
/// `nodes` and the triangles `triangles` (indices into `nodes`, from 0),
/// smooth below `crease_degrees` between neighboring triangles (see the
/// module's text). A triangle with an index out of range is left out like
/// one without area. Nodes no triangle with area uses are not drawn.
pub fn crease_shading(
    nodes: &[Vec3],
    triangles: &[[u32; 3]],
    crease_degrees: f64,
) -> CreaseShading {
    let smooth = crease_degrees.to_radians().cos();
    let normals: Vec<Option<Vec3>> = triangles
        .iter()
        .map(|t| triangle_normal(nodes, t))
        .collect();

    // The corners (triangle * 3 + corner) at each node, node by node.
    let mut start = vec![0usize; nodes.len() + 1];
    for (t, triangle) in triangles.iter().enumerate() {
        if normals[t].is_some() {
            for &node in triangle {
                start[node as usize + 1] += 1;
            }
        }
    }
    for i in 0..nodes.len() {
        start[i + 1] += start[i];
    }
    let mut corners = vec![0usize; start[nodes.len()]];
    let mut next = start.clone();
    for (t, triangle) in triangles.iter().enumerate() {
        if normals[t].is_some() {
            for (k, &node) in triangle.iter().enumerate() {
                corners[next[node as usize]] = t * 3 + k;
                next[node as usize] += 1;
            }
        }
    }

    let mut shading = CreaseShading::default();
    // The vertex drawn at each corner.
    let mut corner_vertex = vec![u32::MAX; triangles.len() * 3];
    let mut groups = Groups::default();
    let mut others: Vec<(u32, usize)> = Vec::new();
    let mut weighted: Vec<Vec3> = Vec::new();
    let mut slot: Vec<u32> = Vec::new();
    let mut roots: Vec<usize> = Vec::new();
    for node in 0..nodes.len() {
        let fan = &corners[start[node]..start[node + 1]];
        if fan.is_empty() {
            continue;
        }
        groups.reset(fan.len());
        // The triangles of the fan that share an edge at the node (the same
        // node at its other end), joined where the edge is smooth.
        others.clear();
        for (i, &corner) in fan.iter().enumerate() {
            let triangle = &triangles[corner / 3];
            let k = corner % 3;
            others.push((triangle[(k + 1) % 3], i));
            others.push((triangle[(k + 2) % 3], i));
        }
        others.sort_unstable();
        let mut run = 0;
        while run < others.len() {
            let mut end = run + 1;
            while end < others.len() && others[end].0 == others[run].0 {
                end += 1;
            }
            let edge = &others[run..end];
            for (a, &(_, i)) in edge.iter().enumerate() {
                for &(_, j) in &edge[a + 1..] {
                    if dot(fan_normal(&normals, fan, i), fan_normal(&normals, fan, j)) >= smooth {
                        groups.join(i, j);
                    }
                }
            }
            run = end;
        }
        // The groups' normals: their triangles' normals weighted by the
        // angles at the node.
        weighted.clear();
        weighted.extend(fan.iter().enumerate().map(|(i, &corner)| {
            scale(
                fan_normal(&normals, fan, i),
                corner_angle(nodes, &triangles[corner / 3], corner % 3),
            )
        }));
        // Each root's place in `sums`, later its vertex.
        slot.clear();
        slot.resize(fan.len(), u32::MAX);
        let mut sums: Vec<(usize, Vec3)> = Vec::new();
        for (i, &weighted) in weighted.iter().enumerate() {
            let root = groups.find(i);
            match slot[root] {
                u32::MAX => {
                    slot[root] = sums.len() as u32;
                    sums.push((root, weighted));
                }
                at => {
                    let sum = &mut sums[at as usize].1;
                    *sum = add(*sum, weighted);
                }
            }
        }
        // Groups that face the same way are one: a sliver without area
        // between two triangles of a flat or a gently curved face parts
        // their fans at the node.
        if sums.len() > 1 && sums.len() <= MAX_GROUPS_COMPARED {
            let directions: Vec<(usize, Vec3)> = sums
                .iter()
                .filter_map(|&(root, sum)| unit(sum).map(|d| (root, d)))
                .collect();
            for (a, &(first, da)) in directions.iter().enumerate() {
                for &(second, db) in &directions[a + 1..] {
                    if dot(da, db) >= smooth {
                        groups.join(first, second);
                    }
                }
            }
        }
        // One vertex per group, in the order of the fan.
        slot.fill(u32::MAX);
        let first_vertex = shading.sources.len();
        for (i, &corner) in fan.iter().enumerate() {
            let root = groups.find(i);
            if slot[root] == u32::MAX {
                slot[root] = shading.sources.len() as u32;
                shading.sources.push(node as u32);
                shading.normals.push([0.0; 3]);
                roots.push(root);
            }
            let vertex = slot[root];
            let sum = &mut shading.normals[vertex as usize];
            *sum = add(*sum, weighted[i]);
            corner_vertex[corner] = vertex;
        }
        // The sums to unit normals; a group whose normals cancel out (a
        // fold back onto itself) takes the normal of its root, its first
        // triangle (the root is the group's smallest index).
        for (vertex, &root) in roots.iter().enumerate() {
            let normal = &mut shading.normals[first_vertex + vertex];
            *normal = unit(*normal).unwrap_or_else(|| fan_normal(&normals, fan, root));
        }
        roots.clear();
    }
    for (t, normal) in normals.iter().enumerate() {
        if normal.is_some() {
            shading.triangles.push([
                corner_vertex[t * 3],
                corner_vertex[t * 3 + 1],
                corner_vertex[t * 3 + 2],
            ]);
        }
    }
    shading
}

/// A mesh of several faces as it is to be drawn (mitcad#2852): each face's
/// nodes copied once per smooth group of the face's own triangles.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FacesShading {
    /// For each vertex drawn, the node of the mesh it is a copy of.
    pub sources: Vec<u32>,
    /// Each vertex's unit normal.
    pub normals: Vec<Vec3>,
    /// The mesh's triangles with area, face by face in its order and with
    /// its winding, on the vertices drawn.
    pub triangles: Vec<[u32; 3]>,
    /// Each face's number of triangles drawn, in the mesh's order of the
    /// faces (one more face when the counts left triangles over).
    pub face_triangles: Vec<u32>,
}

/// [`crease_shading`] of a mesh of faces, face by face (mitcad#2852): the
/// faces are `face_triangles` triangles each, in order (what the counts
/// leave over is one more face). Each face is shaded on its own: a node
/// two faces share is drawn once for each, a crease never smooths across
/// a face's border. The headless pictures of mesh bodies
/// (`model_render`) shade them as the application's view does.
pub fn crease_shading_by_face(
    nodes: &[Vec3],
    triangles: &[[u32; 3]],
    face_triangles: &[u32],
    crease_degrees: f64,
) -> FacesShading {
    let mut ranges = Vec::with_capacity(face_triangles.len() + 1);
    let mut start = 0usize;
    for &count in face_triangles {
        let end = (start + count as usize).min(triangles.len());
        ranges.push(start..end);
        start = end;
    }
    if start < triangles.len() {
        ranges.push(start..triangles.len());
    }
    let mut shading = FacesShading::default();
    // Each node's index in the face's own nodes (u32::MAX: not in it), and
    // the face's nodes, so that each face's work is its own size.
    let mut local = vec![u32::MAX; nodes.len()];
    let mut face_nodes: Vec<u32> = Vec::new();
    let mut points: Vec<Vec3> = Vec::new();
    let mut face_corners: Vec<[u32; 3]> = Vec::new();
    for range in ranges {
        face_nodes.clear();
        points.clear();
        face_corners.clear();
        for triangle in &triangles[range] {
            face_corners.push(triangle.map(|node| match local.get(node as usize) {
                // Out of range: past the face's nodes, left out.
                None => u32::MAX,
                Some(&u32::MAX) => {
                    local[node as usize] = face_nodes.len() as u32;
                    face_nodes.push(node);
                    points.push(nodes[node as usize]);
                    local[node as usize]
                }
                Some(&at) => at,
            }));
        }
        let face = crease_shading(&points, &face_corners, crease_degrees);
        let first = shading.sources.len() as u32;
        shading
            .sources
            .extend(face.sources.iter().map(|&s| face_nodes[s as usize]));
        shading.normals.extend(face.normals);
        shading
            .triangles
            .extend(face.triangles.iter().map(|t| t.map(|v| first + v)));
        shading.face_triangles.push(face.triangles.len() as u32);
        for &node in &face_nodes {
            local[node as usize] = u32::MAX;
        }
    }
    shading
}

/// The unit normal of a triangle (by its winding), `None` without area or
/// with an index out of range.
pub(crate) fn triangle_normal(nodes: &[Vec3], triangle: &[u32; 3]) -> Option<Vec3> {
    let [a, b, c] = triangle.map(|i| nodes.get(i as usize).copied());
    let (a, b, c) = (a?, b?, c?);
    let n = cross(sub(b, a), sub(c, a));
    let area = norm(n);
    let longest = [sub(b, a), sub(c, b), sub(a, c)]
        .iter()
        .map(|e| dot(*e, *e))
        .fold(0.0, f64::max);
    // |n| is the longest side times the height over it.
    if !(area.is_finite() && longest.is_finite() && area > FLAT_RATIO * longest) {
        return None;
    }
    unit(n)
}

/// The normal of the fan's `i`th triangle (one with area).
fn fan_normal(normals: &[Option<Vec3>], fan: &[usize], i: usize) -> Vec3 {
    normals[fan[i] / 3].unwrap_or([0.0, 0.0, 1.0])
}

/// The triangle's angle at its corner `k`, in radians.
fn corner_angle(nodes: &[Vec3], triangle: &[u32; 3], k: usize) -> f64 {
    let at = nodes[triangle[k] as usize];
    let u = sub(nodes[triangle[(k + 1) % 3] as usize], at);
    let v = sub(nodes[triangle[(k + 2) % 3] as usize], at);
    norm(cross(u, v)).atan2(dot(u, v))
}

/// Union-find over the triangles of one fan.
#[derive(Default)]
struct Groups {
    parent: Vec<usize>,
}

impl Groups {
    fn reset(&mut self, size: usize) {
        self.parent.clear();
        self.parent.extend(0..size);
    }

    fn find(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            // The smaller index stays the root: the fan's order decides.
            self.parent[a.max(b)] = a.min(b);
        }
    }
}
