// SPDX-License-Identifier: MIT
//! Contacts between bodies (mitcad#1335, section 7.4): finding the faces of
//! different bodies that touch, and bonding them.
//!
//! **Detection** ([`detect`]) works on triangulated faces (the mesh's
//! boundary or a body's tessellation): a face of one body touches a face
//! of another where sample points of its triangles lie within the
//! tolerance of the other's triangles, straight across (the offset along
//! the other's normal, not beside its border) and with the normals facing
//! each other. Each touching pair comes with the area found touching.
//!
//! **Bonded contacts** ([`ContactKind::Bonded`]) tie the non-matching
//! meshes of two bodies by a mortar tie ([`crate::mortar`], mitcad#3330):
//! the finer side (the slave side: its boundary triangles smaller on
//! average) equals the other (master) side within the tolerance in an
//! integral sense, `∫ ψ_j (u_s − u_m) dΓ = 0` with a dual basis `ψ`, so
//! that every slave node's displacement is a sparse combination of the
//! master nodes'. The constraints are eliminated (the slave nodes' degrees
//! of freedom are expressed by the master nodes'), not added by Lagrange
//! multipliers or a penalty: elimination keeps the system symmetric
//! positive definite (the direct and the iterative solver work unchanged,
//! which multipliers would break), holds the constraints exactly (a
//! penalty does not, and its large factor spoils the iterative solver's
//! conditioning), and makes the system smaller. Where the meshes match the
//! bodies act as one; where they do not, a uniform stress passes the
//! interface exactly (the patch test), which the node-to-surface tie that
//! came before did not. A slave node a support holds in every direction is
//! not tied (the support decides it); one held in some directions follows
//! its master in the others. A master node that is itself tied elsewhere
//! is replaced by what it is tied to.
//!
//! [`tie_points`] gives each slave node's master triangle, weights, gap and
//! normal. The contacts that open, close and slide (phase 4, mitcad#3278:
//! [`ContactKind::Separating`], [`ContactKind::Frictionless`],
//! [`ContactKind::Friction`]) are not ties: [`tie`] leaves them to
//! [`crate::contact_analysis`], which pairs the slave side's integration
//! points with the master side by the same projection.
//!
//! **Heat** (mitcad#3332): a heat conduction ties a perfect contact's
//! temperatures the same way ([`tie_held`], the held nodes those of fixed
//! temperatures); a contact with a conductance `h` passes `h (T_s − T_m)`
//! per area instead, integrated over the mortar segments (each slave
//! triangle clipped by the master triangles, [`surface_pairs`]), exact on
//! flat faces whether the meshes match or not; only bonded contacts carry
//! heat.

use std::collections::{BTreeMap, HashMap, HashSet};

use mitcad_vec3::{self as v3, Vec3};

use crate::constraints::Constraints;
use crate::element::tri6_shape;
use crate::error::FeaError;
use crate::mesh::{BoundaryFace, Mesh};
use crate::mortar::mortar_ties;

/// How a contact joins its two sides.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ContactKind {
    /// The sides move together (tied, no separation, no sliding).
    #[default]
    Bonded,
    /// The sides may open; while they touch they do not slide (phase 4,
    /// mitcad#3278, [`crate::contact_analysis`]).
    Separating,
    /// The sides may open, and slide freely while they touch.
    Frictionless,
    /// The sides may open; while they touch they stick until the
    /// tangential traction reaches `coefficient` times the contact
    /// pressure (Coulomb), then slide.
    Friction {
        /// The coefficient of friction (not negative).
        coefficient: f64,
    },
}

impl ContactKind {
    /// Whether the sides are tied (else the contact is nonlinear: it opens
    /// and closes, and slides or sticks).
    pub fn is_bonded(self) -> bool {
        matches!(self, Self::Bonded)
    }
}

/// A contact between two sets of faces, by their tags.
#[derive(Clone, Debug, PartialEq)]
pub struct Contact {
    /// Its name, for messages.
    pub name: String,
    /// How the sides are joined.
    pub kind: ContactKind,
    /// The face tags of each side.
    pub sides: [Vec<u32>; 2],
    /// Nodes of one side within this distance of the other are joined
    /// (the caller's length unit; 0 joins only nodes on the other side).
    pub tolerance: f64,
    /// The heat the contact passes per area and degree of difference
    /// between its sides in a heat conduction (mitcad#3332; the thermal
    /// units of [`crate::thermal`]); none: perfect contact, the sides at
    /// one temperature. The static and eigen analyses do not read it.
    pub conductance: Option<f64>,
}

/// A triangulated face for [`detect`]: its body, its tag and its
/// triangles, each counter-clockwise seen from outside the body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContactSurface {
    /// The body (any number that tells bodies apart).
    pub body: usize,
    /// The face's tag.
    pub face: u32,
    /// The triangles.
    pub triangles: Vec<[Vec3; 3]>,
}

/// Two faces found touching.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetectedContact {
    /// The two surfaces (indices into [`detect`]'s input), the lower
    /// first.
    pub surfaces: [usize; 2],
    /// The area found touching (the larger of the two sides' estimates).
    pub area: f64,
}

/// The sample points of a triangle, in barycentric coordinates: its
/// centroid and the centroids of its three corner thirds. All lie inside
/// it, so a triangle meeting another only along an edge has none on it.
const SAMPLES: [[f64; 3]; 4] = [
    [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
    [2.0 / 3.0, 1.0 / 6.0, 1.0 / 6.0],
    [1.0 / 6.0, 2.0 / 3.0, 1.0 / 6.0],
    [1.0 / 6.0, 1.0 / 6.0, 2.0 / 3.0],
];

/// Normals facing each other: their angle is above about 135°.
pub(crate) const FACING: f64 = -0.7;

/// The faces of different bodies that touch within `tolerance`, each pair
/// once, in the order of their surfaces.
pub fn detect(surfaces: &[ContactSurface], tolerance: f64) -> Vec<DetectedContact> {
    let tolerance = tolerance.max(0.0);
    let mut triangles: Vec<(usize, [Vec3; 3], Vec3)> = Vec::new();
    for (index, surface) in surfaces.iter().enumerate() {
        for triangle in &surface.triangles {
            if let Some(normal) = triangle_normal(triangle) {
                triangles.push((index, *triangle, normal));
            }
        }
    }
    if triangles.is_empty() {
        return Vec::new();
    }
    let size = mean_size(triangles.iter().map(|(_, t, _)| *t));
    // Coincident faces of separate tessellations are a rounding apart.
    let reach = tolerance + 1e-9 * size.max(1.0);
    let grid = Grid::new(
        triangles.iter().map(|(_, t, _)| bounds_of(t, reach)),
        size.max(reach),
    );
    let mut touching: HashMap<(usize, usize), f64> = HashMap::new();
    let mut hit = HashSet::new();
    for (a, triangle, normal) in &triangles {
        let body = surfaces[*a].body;
        let share = triangle_area(triangle) / SAMPLES.len() as f64;
        for weights in SAMPLES {
            let p = barycentric(triangle, weights);
            hit.clear();
            for &other in grid.near(p) {
                let (b, candidate, other_normal) = &triangles[other];
                if surfaces[*b].body == body
                    || hit.contains(b)
                    || v3::dot(*normal, *other_normal) > FACING
                {
                    continue;
                }
                let q = closest_on_triangle(p, candidate);
                let offset = v3::sub(p, q);
                let across = v3::dot(offset, *other_normal);
                let beside = v3::norm(v3::add_scaled(offset, *other_normal, -across));
                if v3::norm(offset) <= reach && beside <= 0.1 * tolerance + 1e-9 * size.max(1.0) {
                    hit.insert(*b);
                    *touching.entry((*a, *b)).or_insert(0.0) += share;
                }
            }
        }
    }
    let mut pairs: BTreeMap<(usize, usize), f64> = BTreeMap::new();
    for ((a, b), area) in touching {
        let key = (a.min(b), a.max(b));
        let entry = pairs.entry(key).or_insert(0.0);
        *entry = entry.max(area);
    }
    pairs
        .into_iter()
        .map(|((a, b), area)| DetectedContact {
            surfaces: [a, b],
            area,
        })
        .collect()
}

/// The mesh's boundary faces as triangulated surfaces for [`detect`]: one
/// per face tag and body, its triangles the six-node triangles' corners.
pub fn mesh_surfaces(mesh: &Mesh) -> Vec<ContactSurface> {
    let mut by_face: BTreeMap<(usize, u32), Vec<[Vec3; 3]>> = BTreeMap::new();
    for face in &mesh.faces {
        let body = mesh.elements[face.element].body;
        let nodes = mesh.face_nodes(face);
        by_face
            .entry((body, face.face))
            .or_default()
            .push([nodes[0], nodes[1], nodes[2]].map(|n| mesh.nodes[n]));
    }
    by_face
        .into_iter()
        .map(|((body, face), triangles)| ContactSurface {
            body,
            face,
            triangles,
        })
        .collect()
}

/// A slave node's place on the master side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TiePoint {
    /// The slave node.
    pub node: usize,
    /// The master triangle's six nodes (corners, then mid nodes).
    pub master: [usize; 6],
    /// The master nodes' shape functions at the projection (sum 1).
    pub weights: [f64; 6],
    /// The distance along the master's outward normal from the master
    /// surface to the node (negative: the node lies inside the master
    /// body).
    pub gap: f64,
    /// The master surface's outward unit normal at the projection.
    pub normal: Vec3,
}

/// A contact's sides in the mesh: the slave side's index (the finer side,
/// its boundary triangles smaller on average), the slave and the master
/// side's boundary triangles and how far the master side may lie from the
/// slave side. Refused in words when a side selects nothing in the mesh.
pub(crate) fn contact_sides(
    mesh: &Mesh,
    contact: &Contact,
) -> Result<(usize, [Vec<BoundaryFace>; 2], f64), FeaError> {
    let name = &contact.name;
    let sides = contact
        .sides
        .clone()
        .map(|tags| mesh.faces_tagged(&tags).copied().collect::<Vec<_>>());
    if sides.iter().any(Vec::is_empty) {
        return Err(FeaError::Setup(format!(
            "contact {name}: a side selects nothing in the mesh"
        )));
    }
    let mean_area = |faces: &[BoundaryFace]| {
        faces
            .iter()
            .map(|face| {
                let n = mesh.face_nodes(face);
                triangle_area(&[n[0], n[1], n[2]].map(|i| mesh.nodes[i]))
            })
            .sum::<f64>()
            / faces.len() as f64
    };
    let slave = usize::from(mean_area(&sides[1]) < mean_area(&sides[0]));
    let size = mean_size(sides[1 - slave].iter().map(|face| {
        let n = mesh.face_nodes(face);
        [n[0], n[1], n[2]].map(|i| mesh.nodes[i])
    }));
    let tolerance = contact.tolerance.max(0.0);
    // The six-node triangles' curved sides lie a little off their corners'
    // flat triangles, and coincident faces meshed apart differ by the
    // meshes' deviation from the true surface.
    let reach = tolerance + 0.02 * size;
    let [a, b] = sides;
    let ordered = if slave == 0 { [a, b] } else { [b, a] };
    Ok((slave, ordered, reach))
}

/// A contact's slave side (0 or 1 of [`Contact::sides`]) and the places of
/// its nodes within the tolerance on the master side. Refused in words
/// when a side selects nothing in the mesh.
pub fn tie_points(mesh: &Mesh, contact: &Contact) -> Result<(usize, Vec<TiePoint>), FeaError> {
    let sides = Sides::of(mesh, contact)?;
    let mut slave_nodes: Vec<usize> = sides
        .slave_faces
        .iter()
        .flat_map(|face| mesh.face_nodes(face))
        .collect();
    slave_nodes.sort_unstable();
    slave_nodes.dedup();
    let mut points = Vec::new();
    for node in slave_nodes {
        if let Some(point) = sides.nearest(mesh, mesh.nodes[node], Some(node)) {
            points.push(TiePoint { node, ..point });
        }
    }
    Ok((sides.slave, points))
}

/// A contact's two sides: which is the slave, its faces, and the master
/// side's six-node triangles in a grid for projecting onto them.
struct Sides {
    slave: usize,
    slave_faces: Vec<BoundaryFace>,
    master: Vec<[usize; 6]>,
    grid: Grid,
    reach: f64,
}

impl Sides {
    /// The sides of `contact`; refused in words when a side selects
    /// nothing in the mesh.
    fn of(mesh: &Mesh, contact: &Contact) -> Result<Self, FeaError> {
        let (slave, [slave_faces, master_faces], reach) = contact_sides(mesh, contact)?;
        let master: Vec<[usize; 6]> = master_faces
            .iter()
            .map(|face| mesh.face_nodes(face))
            .collect();
        let size = mean_size(
            master
                .iter()
                .map(|n| [n[0], n[1], n[2]].map(|i| mesh.nodes[i])),
        );
        let grid = Grid::new(
            master.iter().map(|nodes| {
                let points = nodes.map(|i| mesh.nodes[i]);
                bounds_of(&points, reach)
            }),
            size.max(reach),
        );
        Ok(Self {
            slave,
            slave_faces,
            master,
            grid,
            reach,
        })
    }

    /// The nearest place to `p` on the master side within the reach, as a
    /// tie point of node `skip` (a master triangle holding it is passed
    /// over; without a node the point's `node` is 0).
    fn nearest(&self, mesh: &Mesh, p: Vec3, skip: Option<usize>) -> Option<TiePoint> {
        let mut best: Option<(f64, TiePoint)> = None;
        for &triangle in self.grid.near(p) {
            let nodes = self.master[triangle];
            if skip.is_some_and(|node| nodes.contains(&node)) {
                continue;
            }
            let x = nodes.map(|i| mesh.nodes[i]);
            let Some((weights, q, normal)) = project_tri6(p, &x) else {
                continue;
            };
            let distance = v3::distance(p, q);
            if distance <= self.reach && best.as_ref().is_none_or(|(d, _)| distance < *d) {
                best = Some((
                    distance,
                    TiePoint {
                        node: skip.unwrap_or(0),
                        master: nodes,
                        weights,
                        gap: v3::dot(v3::sub(p, q), normal),
                        normal,
                    },
                ));
            }
        }
        best.map(|(_, point)| point)
    }
}

/// An integration point of a contact's interface (mitcad#3332): a piece of
/// a slave triangle overlapped by a master triangle, with both sides'
/// nodes and shape functions there; a conductance contact passes
/// `h (T_s − T_m) area` at it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfacePair {
    /// The slave face's six nodes.
    pub slave: [usize; 6],
    /// Their shape functions at the point.
    pub slave_weights: [f64; 6],
    /// The master triangle's six nodes.
    pub master: [usize; 6],
    /// Their shape functions at the point.
    pub master_weights: [f64; 6],
    /// The area the point stands for.
    pub area: f64,
}

/// The integration points of a contact's interface: each slave triangle
/// clipped by the master triangles within the reach (the mortar tie's
/// segments, [`crate::mortar::segment_points`]), so that both sides' shape
/// functions are integrated exactly on flat faces, whether the meshes
/// match or not. Refused in words when a side selects nothing in the mesh.
pub fn surface_pairs(mesh: &Mesh, contact: &Contact) -> Result<Vec<SurfacePair>, FeaError> {
    let (_, [slave, master], reach) = contact_sides(mesh, contact)?;
    Ok(crate::mortar::segment_points(mesh, &slave, &master, reach))
}

/// The bonded contacts' ties: per node, the independent nodes (and
/// weights) its displacement is made of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ties {
    /// Per node: `None` when it is its own; else the independent nodes
    /// and their weights.
    pub parts: Vec<Option<Vec<(usize, f64)>>>,
    /// Per bonded contact, in their order: the slave nodes it tied.
    pub tied: Vec<usize>,
    /// Pairs of bodies a contact joins.
    pub joined: Vec<[usize; 2]>,
}

impl Ties {
    /// No ties among `nodes` nodes.
    pub fn none(nodes: usize) -> Self {
        Self {
            parts: vec![None; nodes],
            tied: Vec::new(),
            joined: Vec::new(),
        }
    }

    /// Whether the node follows others.
    pub fn is_tied(&self, node: usize) -> bool {
        self.parts.get(node).is_some_and(Option::is_some)
    }

    /// Whether any node is tied.
    pub fn any(&self) -> bool {
        self.parts.iter().any(Option::is_some)
    }

    /// The independent nodes and weights the node's displacement is made
    /// of: itself with weight 1 when it is not tied.
    pub fn expand(&self, node: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        let tied = self.parts.get(node).and_then(Option::as_deref);
        let own = tied.is_none().then_some((node, 1.0));
        own.into_iter().chain(tied.into_iter().flatten().copied())
    }
}

/// The mortar ties of the bonded `contacts` on `mesh` ([`mortar_ties`]):
/// every slave node whose faces the master side covers. A slave node a support
/// holds in every direction stays its own (one held in some directions is
/// tied, and follows its masters in the others); a contact that ties no
/// node is refused in words (its faces do not touch within its tolerance).
pub fn tie(mesh: &Mesh, contacts: &[Contact], constraints: &Constraints) -> Result<Ties, FeaError> {
    tie_held(mesh, contacts, |node| {
        constraints
            .bases
            .get(node)
            .is_some_and(|basis| basis.fixed >= 3)
    })
}

/// The ties of the bonded `contacts` on `mesh`, a slave node `held` says
/// is decided otherwise staying its own: [`tie`]'s, with the static
/// analysis' supports or a heat conduction's fixed temperatures
/// (mitcad#3332) deciding what is held.
pub fn tie_held(
    mesh: &Mesh,
    contacts: &[Contact],
    held: impl Fn(usize) -> bool,
) -> Result<Ties, FeaError> {
    let n = mesh.nodes.len();
    let mut direct: Vec<Option<Vec<(usize, f64)>>> = vec![None; n];
    let mut tied = Vec::with_capacity(contacts.len());
    let node_bodies = mesh.node_bodies();
    let mut joined: Vec<[usize; 2]> = Vec::new();
    // Only the bonded contacts are ties; the others are solved by
    // `crate::contact_analysis`.
    for contact in contacts.iter().filter(|c| c.kind.is_bonded()) {
        let (_, [slave, master], reach) = contact_sides(mesh, contact)?;
        let stays = |node: usize| direct[node].is_some() || held(node);
        let ties = mortar_ties(mesh, &slave, &master, reach, &stays);
        let found = !ties.is_empty();
        let master_body = master.first().map(|face| mesh.elements[face.element].body);
        let mut count = 0;
        for (node, parts) in ties {
            if let Some(other) = master_body {
                let body = node_bodies[node];
                let pair = [body.min(other), body.max(other)];
                if pair[0] != pair[1] && !joined.contains(&pair) {
                    joined.push(pair);
                }
            }
            direct[node] = Some(parts);
            count += 1;
        }
        if !found {
            return Err(FeaError::Setup(format!(
                "the faces of contact {} do not touch within its tolerance",
                contact.name
            )));
        }
        tied.push(count);
    }
    // A master node tied elsewhere is replaced by its own parts, until only
    // independent nodes are left; a node whose parts lead back to itself
    // stays its own.
    let mut parts: Vec<Option<Vec<(usize, f64)>>> = vec![None; n];
    for node in 0..n {
        if direct[node].is_none() {
            continue;
        }
        parts[node] = resolve(node, &direct, 0);
    }
    Ok(Ties {
        parts,
        tied,
        joined,
    })
}

/// The independent parts of a tied node, `None` when they lead back to it
/// or go deeper than a few links.
fn resolve(
    node: usize,
    direct: &[Option<Vec<(usize, f64)>>],
    depth: usize,
) -> Option<Vec<(usize, f64)>> {
    if depth > 8 {
        return None;
    }
    let mut sums: BTreeMap<usize, f64> = BTreeMap::new();
    for &(master, weight) in direct[node].as_ref()? {
        if direct[master].is_some() {
            let deeper = resolve(master, direct, depth + 1)?;
            for (other, w) in deeper {
                if other == node {
                    return None;
                }
                *sums.entry(other).or_insert(0.0) += weight * w;
            }
        } else {
            *sums.entry(master).or_insert(0.0) += weight;
        }
    }
    Some(sums.into_iter().filter(|(_, w)| w.abs() > 1e-12).collect())
}

/// The closest point to `p` on the six-node triangle `x` (Gauss–Newton on
/// its parameters from the flat triangle's closest point, kept inside the
/// triangle): the shape functions there, the point and the outward unit
/// normal.
pub(crate) fn project_tri6(p: Vec3, x: &[Vec3; 6]) -> Option<([f64; 6], Vec3, Vec3)> {
    let corners = [x[0], x[1], x[2]];
    let flat = closest_on_triangle(p, &corners);
    let (mut s, mut t) = parameters_on(&corners, flat)?;
    let eval = |s: f64, t: f64| {
        let (n, d) = tri6_shape(s, t);
        let mut point = [0.0; 3];
        let mut along_s = [0.0; 3];
        let mut along_t = [0.0; 3];
        for k in 0..6 {
            point = v3::add_scaled(point, x[k], n[k]);
            along_s = v3::add_scaled(along_s, x[k], d[k][0]);
            along_t = v3::add_scaled(along_t, x[k], d[k][1]);
        }
        (n, point, along_s, along_t)
    };
    for _ in 0..6 {
        let (_, q, a, b) = eval(s, t);
        let r = v3::sub(p, q);
        let (aa, ab, bb) = (v3::dot(a, a), v3::dot(a, b), v3::dot(b, b));
        let det = aa * bb - ab * ab;
        if det <= 0.0 {
            break;
        }
        let (ra, rb) = (v3::dot(r, a), v3::dot(r, b));
        let ds = (bb * ra - ab * rb) / det;
        let dt = (aa * rb - ab * ra) / det;
        let (ns, nt) = clamp_to_triangle(s + ds, t + dt);
        let moved = (ns - s).abs() + (nt - t).abs();
        s = ns;
        t = nt;
        if moved < 1e-12 {
            break;
        }
    }
    let (n, q, a, b) = eval(s, t);
    let normal = v3::unit(v3::cross(a, b))?;
    Some((n, q, normal))
}

/// (s, t) inside the triangle: the nearest point of the reference
/// triangle in parameter space.
fn clamp_to_triangle(s: f64, t: f64) -> (f64, f64) {
    let (mut s, mut t) = (s.max(0.0), t.max(0.0));
    let sum = s + t;
    if sum > 1.0 {
        s /= sum;
        t /= sum;
    }
    (s, t)
}

/// The parameters (s, t) of a point of the flat triangle.
pub(crate) fn parameters_on(corners: &[Vec3; 3], q: Vec3) -> Option<(f64, f64)> {
    let a = v3::sub(corners[1], corners[0]);
    let b = v3::sub(corners[2], corners[0]);
    let r = v3::sub(q, corners[0]);
    let (aa, ab, bb) = (v3::dot(a, a), v3::dot(a, b), v3::dot(b, b));
    let det = aa * bb - ab * ab;
    if det <= 0.0 {
        return None;
    }
    let (ra, rb) = (v3::dot(r, a), v3::dot(r, b));
    Some(clamp_to_triangle(
        (bb * ra - ab * rb) / det,
        (aa * rb - ab * ra) / det,
    ))
}

/// The closest point to `p` on a flat triangle (by the Voronoi regions of
/// its corners, edges and inside).
pub fn closest_on_triangle(p: Vec3, t: &[Vec3; 3]) -> Vec3 {
    let [a, b, c] = *t;
    let ab = v3::sub(b, a);
    let ac = v3::sub(c, a);
    let ap = v3::sub(p, a);
    let d1 = v3::dot(ab, ap);
    let d2 = v3::dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = v3::sub(p, b);
    let d3 = v3::dot(ab, bp);
    let d4 = v3::dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return v3::add_scaled(a, ab, d1 / (d1 - d3));
    }
    let cp = v3::sub(p, c);
    let d5 = v3::dot(ab, cp);
    let d6 = v3::dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return v3::add_scaled(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return v3::add_scaled(b, v3::sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denominator = 1.0 / (va + vb + vc);
    let v = vb * denominator;
    let w = vc * denominator;
    v3::add(v3::add_scaled(a, ab, v), v3::scale(ac, w))
}

pub(crate) fn triangle_normal(t: &[Vec3; 3]) -> Option<Vec3> {
    v3::unit(v3::cross(v3::sub(t[1], t[0]), v3::sub(t[2], t[0])))
}

pub(crate) fn triangle_area(t: &[Vec3; 3]) -> f64 {
    0.5 * v3::norm(v3::cross(v3::sub(t[1], t[0]), v3::sub(t[2], t[0])))
}

fn barycentric(t: &[Vec3; 3], w: [f64; 3]) -> Vec3 {
    let mut p = v3::scale(t[0], w[0]);
    p = v3::add_scaled(p, t[1], w[1]);
    v3::add_scaled(p, t[2], w[2])
}

/// The mean longest side of the triangles (0 for none).
pub(crate) fn mean_size(triangles: impl Iterator<Item = [Vec3; 3]>) -> f64 {
    let (mut sum, mut count) = (0.0, 0usize);
    for t in triangles {
        sum += v3::distance(t[0], t[1])
            .max(v3::distance(t[1], t[2]))
            .max(v3::distance(t[2], t[0]));
        count += 1;
    }
    if count == 0 { 0.0 } else { sum / count as f64 }
}

pub(crate) fn bounds_of(points: &[Vec3], reach: f64) -> (Vec3, Vec3) {
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    for p in points {
        for k in 0..3 {
            low[k] = low[k].min(p[k] - reach);
            high[k] = high[k].max(p[k] + reach);
        }
    }
    (low, high)
}

/// A uniform grid of boxes: each box listed in every cell it covers.
pub(crate) struct Grid {
    cell: f64,
    cells: HashMap<[i64; 3], Vec<usize>>,
}

/// A box covering more cells than this is listed in one cell per this
/// many along its longest side's cells (a coarse grid for huge
/// triangles would cost more than it saves).
const MAX_CELLS_PER_BOX: i64 = 1 << 18;

impl Grid {
    pub(crate) fn new(boxes: impl Iterator<Item = (Vec3, Vec3)>, cell: f64) -> Self {
        let cell = if cell.is_finite() && cell > 0.0 {
            cell
        } else {
            1.0
        };
        let mut cells: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
        for (index, (low, high)) in boxes.enumerate() {
            let a = Self::key_of(low, cell);
            let b = Self::key_of(high, cell);
            let count = (b[0] - a[0] + 1) * (b[1] - a[1] + 1) * (b[2] - a[2] + 1);
            if count > MAX_CELLS_PER_BOX {
                // Too large to list cell by cell: kept apart and checked
                // for every query.
                cells.entry([i64::MIN; 3]).or_default().push(index);
                continue;
            }
            for i in a[0]..=b[0] {
                for j in a[1]..=b[1] {
                    for k in a[2]..=b[2] {
                        cells.entry([i, j, k]).or_default().push(index);
                    }
                }
            }
        }
        Self { cell, cells }
    }

    fn key_of(p: Vec3, cell: f64) -> [i64; 3] {
        p.map(|x| (x / cell).floor().clamp(-1e15, 1e15) as i64)
    }

    /// The boxes that may meet the box from `low` to `high`, each once,
    /// ascending, into `out`.
    pub(crate) fn in_box(&self, low: Vec3, high: Vec3, out: &mut Vec<usize>) {
        out.clear();
        let a = Self::key_of(low, self.cell);
        let b = Self::key_of(high, self.cell);
        let count = (b[0] - a[0] + 1) * (b[1] - a[1] + 1) * (b[2] - a[2] + 1);
        if count > MAX_CELLS_PER_BOX {
            // A query box this large: every box.
            out.extend(self.cells.values().flatten().copied());
        } else {
            for i in a[0]..=b[0] {
                for j in a[1]..=b[1] {
                    for k in a[2]..=b[2] {
                        if let Some(list) = self.cells.get(&[i, j, k]) {
                            out.extend_from_slice(list);
                        }
                    }
                }
            }
            if let Some(list) = self.cells.get(&[i64::MIN; 3]) {
                out.extend_from_slice(list);
            }
        }
        out.sort_unstable();
        out.dedup();
    }

    /// The boxes that may hold `p`.
    pub(crate) fn near(&self, p: Vec3) -> impl Iterator<Item = &usize> + '_ {
        let key = Self::key_of(p, self.cell);
        self.cells
            .get(&key)
            .into_iter()
            .chain(self.cells.get(&[i64::MIN; 3]))
            .flatten()
    }
}
