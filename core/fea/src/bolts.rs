// SPDX-License-Identifier: MIT
//! Bolt preload (mitcad#1335 section 10, phase 4, mitcad#3278): a bolt
//! body with a pretension section across its shank, or a bolt connector
//! between two holes without a modelled bolt. The analysis
//! ([`crate::contact_analysis`]) applies them in two steps: the preload,
//! then the external loads with the bolts locked.
//!
//! **Pretension section** ([`BoltKind::Body`]): the plane through
//! `section.origin` normal to `section.direction` cuts the bolt body's
//! elements into those whose centroid lies on the positive side (the
//! upper part) and the rest (the lower part). Every node both parts share
//! is doubled: the lower elements take the copy. The two parts are joined
//! again by `u_upper = u_copy − δ d` (d the section's unit normal), one
//! unknown δ per bolt, the shortening across the section: with δ = 0 the
//! body is as before, with δ > 0 its two parts overlap by δ along the
//! shank, so that it pulls what it clamps together. The section is made of
//! element faces near the plane (a mesh does not follow the plane); any
//! surface across the shank carries the whole bolt force, so the force is
//! exact. The bolt force is the generalised force on δ: a force preload
//! prescribes it (δ found), a shortening prescribes δ (the force found),
//! and a locked bolt keeps the δ of the preload.
//!
//! **Bolt connector** ([`BoltKind::Connector`]): an axial bar between the
//! two ends' faces (the faces under the head and the nut, or the holes'
//! walls), each end's motion the area-weighted mean of its faces' nodes and
//! the bar's force spread over the faces as a uniform traction (a
//! distributing coupling: the same weights). The axis runs from the first
//! end's centroid to the second's, the bar's stiffness is `E A / L` with L
//! their distance. A force preload pulls the ends together with the force
//! (no stiffness in the preload step); locked, the bar keeps the length it
//! reached and acts with its stiffness from there. A shortening shortens
//! the bar's free length by the value in both steps.
//!
//! An end picked as a **hole's wall** stands for the head or the nut over
//! that hole: it acts on the ring of the part's flat face around the
//! hole's outer end that a head covers ([`HEAD`] times the bolt's
//! diameter across), so that L is the whole thickness clamped (Chambers,
//! "Preloaded joint analysis methodology for space flight systems", NASA
//! TM-106943, eq. 31) and the parts are pressed under the head only. A
//! hole that opens there into a countersink takes the head on the
//! countersink, one that comes out on a round or slanted face on that face
//! under the head. A hole that does not come out there (a blind one) takes
//! the force on its wall, as a thread cut in it does. One that opens onto
//! faces too steep to press on is refused.
//!
//! With temperatures (thermal stress) the bar grows by `α (T − T_ref) L`,
//! T the mean of its two ends (the same report's eq. 10): a joint of one
//! material warmed evenly keeps its preload.

use std::collections::HashSet;

use mitcad_vec3::{self as v3, Vec3};

use crate::contacts::{closest_on_triangle, triangle_area, triangle_normal};
use crate::element;
use crate::error::FeaError;
use crate::face_part::{self, LoadArea};
use crate::linalg::symmetric_eigen;
use crate::mesh::Mesh;
use crate::setup::Axis;

/// How far across a head or a nut presses, in bolt diameters: a cap
/// screw's head (ISO 4762) and nearly a hexagon's bearing face with its
/// chamfer (ISO 4014).
pub const HEAD: f64 = 1.5;

/// The same in the hole's diameters, for a bolt given by its stressed
/// diameter: ISO 4014's bearing faces over ISO 273's medium clearance
/// holes, 1.23 to 1.33 from M5 to M20.
const HEAD_OVER_HOLE: f64 = 1.28;

/// How far across a countersunk head presses, in bolt diameters (DIN 7991
/// up to M12), and in the hole's: over ISO 273's medium holes, 1.78 to 1.82
/// from M5 to M12.
const COUNTERSUNK: f64 = 2.0;
const COUNTERSUNK_OVER_HOLE: f64 = 1.78;

/// How far from its axis a head or a nut of a bolt of `diameter` presses
/// over a hole of the radius `hole`.
pub fn head_radius(diameter: f64, hole: f64) -> f64 {
    (HEAD * diameter / 2.0).max(HEAD_OVER_HOLE * hole)
}

/// What a bolt is.
#[derive(Clone, Debug, PartialEq)]
pub enum BoltKind {
    /// A modelled bolt body (its index into the problem's bodies) with
    /// its pretension section: a plane through `section.origin` normal to
    /// `section.direction` (along the shank), crossing the shank only.
    Body {
        /// The bolt's body.
        body: usize,
        /// The pretension section.
        section: Axis,
    },
    /// A bolt connector between two sets of faces (a hole's two ends) with
    /// no modelled bolt: an axial bar of `area` and `youngs_modulus`.
    Connector {
        /// The face tags of each end.
        ends: [Vec<u32>; 2],
        /// The bolt's stressed cross-section's area.
        area: f64,
        /// The bolt's Young's modulus.
        youngs_modulus: f64,
        /// The bolt's coefficient of thermal expansion per degree; needed
        /// with temperatures only.
        expansion: Option<f64>,
    },
}

/// How a bolt is preloaded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preload {
    /// The bolt's tension after the preload step.
    Force(f64),
    /// The shortening across the section (a connector: of its free
    /// length).
    Shortening(f64),
}

/// A bolt.
#[derive(Clone, Debug, PartialEq)]
pub struct Bolt {
    /// Its name, for messages and results.
    pub name: String,
    /// The body and section, or the connector.
    pub kind: BoltKind,
    /// The preload.
    pub preload: Preload,
}

impl Bolt {
    /// Why the bolt's values are not usable, if they are not.
    pub(crate) fn check(&self, bodies: usize) -> Result<(), FeaError> {
        let name = &self.name;
        let bad = |what: &str| Err(FeaError::Setup(format!("bolt {name}: {what}")));
        match self.preload {
            Preload::Force(force) if !force.is_finite() => return bad("its force is not finite"),
            Preload::Shortening(value) if !value.is_finite() => {
                return bad("its shortening is not finite");
            }
            _ => {}
        }
        match &self.kind {
            BoltKind::Body { body, section } => {
                if *body >= bodies {
                    return bad("its body is not in the analysis");
                }
                let finite = section
                    .origin
                    .iter()
                    .chain(&section.direction)
                    .all(|v| v.is_finite());
                if !finite || v3::unit(section.direction).is_none() {
                    return bad("its section needs a finite point and a direction");
                }
            }
            BoltKind::Connector {
                ends,
                area,
                youngs_modulus,
                expansion,
            } => {
                if ends.iter().any(Vec::is_empty) {
                    return bad("it needs faces at both ends");
                }
                if !(area.is_finite() && *area > 0.0) {
                    return bad("its cross-section's area must be positive");
                }
                if !(youngs_modulus.is_finite() && *youngs_modulus > 0.0) {
                    return bad("its Young's modulus must be positive");
                }
                if expansion.is_some_and(|a| !a.is_finite()) {
                    return bad("its coefficient of thermal expansion is not finite");
                }
            }
        }
        Ok(())
    }
}

/// A bolt body's pretension section cut into the mesh: the section's unit
/// normal and the node pairs it joins (the upper part's node, the lower
/// part's copy).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cut {
    pub(crate) axis: Vec3,
    pub(crate) pairs: Vec<(usize, usize)>,
}

/// Cuts every bolt body's pretension section into `mesh` (copies of the
/// nodes the two parts share, taken by the lower part's elements and edge
/// segments). Per bolt: its cut, `None` for a connector. Refused in words
/// when a section does not cross its body.
pub(crate) fn cut_sections(mesh: &mut Mesh, bolts: &[Bolt]) -> Result<Vec<Option<Cut>>, FeaError> {
    let mut cuts = Vec::with_capacity(bolts.len());
    for bolt in bolts {
        let BoltKind::Body { body, section } = &bolt.kind else {
            cuts.push(None);
            continue;
        };
        let name = &bolt.name;
        let axis = v3::unit(section.direction)
            .ok_or_else(|| FeaError::Setup(format!("bolt {name}: its section has no direction")))?;
        let above = |p: Vec3| v3::dot(v3::sub(p, section.origin), axis) > 0.0;
        let mut upper_nodes: HashSet<usize> = HashSet::new();
        let mut lower_nodes: HashSet<usize> = HashSet::new();
        let mut lower_elements = Vec::new();
        for (index, element) in mesh.elements.iter().enumerate() {
            if element.body != *body {
                continue;
            }
            let centroid = centroid_of(&mesh.element_points(index));
            if above(centroid) {
                upper_nodes.extend(element.nodes);
            } else {
                lower_nodes.extend(element.nodes);
                lower_elements.push(index);
            }
        }
        let mut shared: Vec<usize> = upper_nodes.intersection(&lower_nodes).copied().collect();
        shared.sort_unstable();
        if upper_nodes.is_empty() || lower_nodes.is_empty() || shared.is_empty() {
            return Err(FeaError::Setup(format!(
                "bolt {name}: its pretension section does not cross its body"
            )));
        }
        let mut copy_of = std::collections::HashMap::with_capacity(shared.len());
        let mut pairs = Vec::with_capacity(shared.len());
        for &node in &shared {
            let copy = mesh.nodes.len();
            mesh.nodes.push(mesh.nodes[node]);
            copy_of.insert(node, copy);
            pairs.push((node, copy));
        }
        for index in lower_elements {
            for node in mesh.elements[index].nodes.iter_mut() {
                if let Some(copy) = copy_of.get(node) {
                    *node = *copy;
                }
            }
        }
        for edge in &mut mesh.edges {
            if !edge.nodes.iter().any(|n| copy_of.contains_key(n)) {
                continue;
            }
            if !above(mesh.nodes[edge.nodes[1]]) {
                for node in edge.nodes.iter_mut() {
                    if let Some(copy) = copy_of.get(node) {
                        *node = *copy;
                    }
                }
            }
        }
        cuts.push(Some(Cut { axis, pairs }));
    }
    Ok(cuts)
}

/// A bolt connector's end: its nodes with their shares of the end's area
/// (summing to 1) and the end's centroid.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct End {
    pub(crate) nodes: Vec<(usize, f64)>,
    pub(crate) centroid: Vec3,
}

impl End {
    /// The end of the nodes' `shares` of a surface of the size `total`.
    fn of(mesh: &Mesh, shares: impl IntoIterator<Item = (usize, f64)>, total: f64) -> Self {
        let nodes: Vec<(usize, f64)> = shares
            .into_iter()
            .filter(|(_, share)| share.abs() > 1e-15 * total)
            .map(|(node, share)| (node, share / total))
            .collect();
        // A place on a face is its nodes' places by their shape functions.
        let centroid = nodes.iter().fold([0.0; 3], |sum, (node, share)| {
            v3::add_scaled(sum, mesh.nodes[*node], *share)
        });
        Self { nodes, centroid }
    }
}

/// A bolt connector ready for the analysis: its ends, the unit axis from
/// the first end to the second, the bar's length between them and its
/// stiffness.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Connector {
    pub(crate) ends: [End; 2],
    pub(crate) axis: Vec3,
    pub(crate) length: f64,
    pub(crate) stiffness: f64,
}

impl Connector {
    /// The bar's coupling: each node's share of the elongation along each
    /// global component (`e = Σ c · u`).
    pub(crate) fn coupling(&self) -> Vec<(usize, Vec3)> {
        let mut out = Vec::new();
        for (side, end) in self.ends.iter().enumerate() {
            let sign = if side == 0 { -1.0 } else { 1.0 };
            for &(node, share) in &end.nodes {
                out.push((node, v3::scale(self.axis, sign * share)));
            }
        }
        out
    }

    /// How much the bar grows at the nodes' `temperature` from
    /// `reference`: `α ΔT L`, ΔT the mean of its two ends'.
    pub(crate) fn growth(&self, expansion: f64, temperature: &[f64], reference: f64) -> f64 {
        let mean = |end: &End| -> f64 {
            end.nodes
                .iter()
                .map(|(node, share)| share * temperature[*node])
                .sum()
        };
        let [first, second] = &self.ends;
        expansion * ((mean(first) + mean(second)) / 2.0 - reference) * self.length
    }
}

/// A round hole: a point of its axis, the axis' unit direction (either
/// way) and its radius.
struct Hole {
    point: Vec3,
    axis: Vec3,
    radius: f64,
}

/// The hole whose wall the faces tagged `tags` are, whole or in part;
/// none for flat faces, a shaft's outside or more than one hole.
fn hole_of(mesh: &Mesh, tags: &[u32]) -> Option<Hole> {
    let points: Vec<element::SurfacePoint> = mesh
        .faces_tagged(tags)
        .flat_map(|face| {
            let x = mesh.face_nodes(face).map(|n| mesh.nodes[n]);
            element::surface_points(&x).collect::<Vec<_>>()
        })
        .collect();
    let total: f64 = points.iter().map(|p| p.area).sum();
    if total <= 0.0 {
        return None;
    }
    // The normals of a round wall all lie across its axis, and turn.
    let mut spread = [0.0; 9];
    for p in &points {
        for i in 0..3 {
            for j in 0..3 {
                spread[3 * i + j] += p.area / total * p.normal[i] * p.normal[j];
            }
        }
    }
    let (values, vectors) = symmetric_eigen(&spread, 3);
    if values[0] > 1e-3 || values[1] < 0.02 {
        return None;
    }
    let axis = v3::unit([vectors[0][0], vectors[0][1], vectors[0][2]])?;
    // The place nearest every normal's line, across the axis: Σ (I − a aᵀ −
    // n nᵀ) (x − p) = 0.
    let origin = points[0].point;
    let across = |v: Vec3| v3::add_scaled(v, axis, -v3::dot(v, axis));
    let mut matrix = [0.0; 9];
    let mut right = [0.0; 3];
    for p in &points {
        let r = across(v3::sub(p.point, origin));
        let n = across(p.normal);
        right = v3::add_scaled(right, v3::add_scaled(r, n, -v3::dot(n, r)), p.area / total);
        for i in 0..3 {
            for j in 0..3 {
                let unit = if i == j { 1.0 } else { 0.0 };
                matrix[3 * i + j] += p.area / total * (unit - n[i] * n[j]);
            }
        }
    }
    let (values, vectors) = symmetric_eigen(&matrix, 3);
    let mut place = [0.0; 3];
    for (value, v) in values.iter().zip(&vectors) {
        let v = [v[0], v[1], v[2]];
        if *value <= 1e-9 {
            return None;
        }
        place = v3::add_scaled(place, v, v3::dot(v, right) / value);
    }
    let point = v3::add(origin, across(place));
    let from = |p: &element::SurfacePoint| across(v3::sub(p.point, point));
    let radius: f64 = points
        .iter()
        .map(|p| p.area / total * v3::norm(from(p)))
        .sum();
    // One round wall, its material outside.
    let round = points.iter().all(|p| {
        let r = from(p);
        (v3::norm(r) - radius).abs() <= 0.1 * radius && v3::dot(r, p.normal) < 0.0
    });
    (radius > 0.0 && round).then_some(Hole {
        point,
        axis,
        radius,
    })
}

/// The end a head (or a nut) makes over the `hole` whose wall is tagged
/// `tags`, at its end the way `out` goes: the ring it presses on the flat
/// face there, else the face the hole opens onto ([`on_opening`]). None
/// where the hole does not come out, as a blind one.
fn under_head(
    mesh: &Mesh,
    name: &str,
    tags: &[u32],
    hole: &Hole,
    out: Vec3,
    diameter: f64,
) -> Result<Option<End>, FeaError> {
    let along = |p: Vec3| v3::dot(v3::sub(p, hole.point), out);
    let mut bodies: Vec<usize> = Vec::new();
    let mut end = f64::NEG_INFINITY;
    for face in mesh.faces_tagged(tags) {
        bodies.push(mesh.elements[face.element].body);
        for node in mesh.face_nodes(face) {
            end = end.max(along(mesh.nodes[node]));
        }
    }
    bodies.sort_unstable();
    bodies.dedup();
    let head = head_radius(diameter, hole.radius);
    let near = 1e-3 * hole.radius;
    // The flat faces across the axis under the head, at the wall's end or a
    // chamfer beyond it; the nearest of them.
    let mut found: Vec<(u32, f64)> = Vec::new();
    for face in &mesh.faces {
        if !bodies.contains(&mesh.elements[face.element].body) {
            continue;
        }
        let nodes = mesh.face_nodes(face);
        let corners = [nodes[0], nodes[1], nodes[2]].map(|n| mesh.nodes[n]);
        if triangle_normal(&corners).is_none_or(|normal| v3::dot(normal, out) < 0.999) {
            continue;
        }
        let level = corners.iter().map(|p| along(*p)).sum::<f64>() / 3.0;
        if level < end - near || level > end + hole.radius / 2.0 {
            continue;
        }
        let middle = v3::add_scaled(hole.point, out, level);
        if v3::distance(closest_on_triangle(middle, &corners), middle) < head {
            found.push((face.face, level));
        }
    }
    if let Some(level) = found.iter().map(|(_, level)| *level).reduce(f64::min) {
        let mut under: Vec<u32> = found
            .iter()
            .filter(|(_, at)| *at <= level + near)
            .map(|(tag, _)| *tag)
            .collect();
        under.sort_unstable();
        under.dedup();
        let pressed = ring(mesh, &under, hole, out, level, head, 2.0 * near);
        if pressed.is_some() {
            return Ok(pressed);
        }
    }
    on_opening(mesh, name, tags, hole, out, diameter, end)
}

/// The end a head makes on the faces the `hole`'s wall opens onto at its
/// end `end` along `out`: a countersink under a countersunk head, else a
/// round or slanted face under a common one. None for a hole that is closed
/// there; refused where those faces are too steep to carry a head.
fn on_opening(
    mesh: &Mesh,
    name: &str,
    tags: &[u32],
    hole: &Hole,
    out: Vec3,
    diameter: f64,
    end: f64,
) -> Result<Option<End>, FeaError> {
    let from = |p: Vec3| v3::sub(p, hole.point);
    let mouth: HashSet<usize> = mesh
        .faces_tagged(tags)
        .flat_map(|face| mesh.face_nodes(face))
        .filter(|node| v3::dot(from(mesh.nodes[*node]), out) > end - hole.radius)
        .collect();
    let mut opening: Vec<u32> = Vec::new();
    // The size of what narrows toward the hole, and of all of it.
    let (mut narrowing, mut all) = (0.0, 0.0);
    for face in &mesh.faces {
        let nodes = mesh.face_nodes(face);
        if tags.contains(&face.face) || !nodes.iter().any(|node| mouth.contains(node)) {
            continue;
        }
        let corners = [nodes[0], nodes[1], nodes[2]].map(|n| mesh.nodes[n]);
        let Some(normal) = triangle_normal(&corners).filter(|n| v3::dot(*n, out) > 0.05) else {
            continue;
        };
        let middle = from(corners.iter().fold([0.0; 3], |sum, p| {
            v3::add_scaled(sum, *p, 1.0 / corners.len() as f64)
        }));
        let away = v3::unit(v3::add_scaled(middle, out, -v3::dot(middle, out)));
        let size = triangle_area(&corners);
        all += size;
        if away.is_some_and(|away| v3::dot(away, normal) < -0.3) {
            narrowing += size;
        }
        opening.push(face.face);
    }
    if opening.is_empty() {
        return Ok(None);
    }
    opening.sort_unstable();
    opening.dedup();
    let head = if narrowing > 0.9 * all {
        (COUNTERSUNK * diameter / 2.0).max(COUNTERSUNK_OVER_HOLE * hole.radius)
    } else {
        head_radius(diameter, hole.radius)
    };
    match ring(mesh, &opening, hole, out, end, head, 2.0 * head) {
        Some(pressed) => Ok(Some(pressed)),
        None => Err(FeaError::Setup(format!(
            "bolt {name}: its hole does not open onto a face that a head can press on; pick the face under the head or the nut instead of the hole's wall"
        ))),
    }
}

/// The end of the faces tagged `under` inside the circle of the radius
/// `head` round the hole's axis, at most `deep` above or below `level`.
/// None for a sliver beside a hole that is not under a head.
fn ring(
    mesh: &Mesh,
    under: &[u32],
    hole: &Hole,
    out: Vec3,
    level: f64,
    head: f64,
    deep: f64,
) -> Option<End> {
    let across = if out[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let x = v3::unit(v3::cross(out, across))?;
    let y = v3::cross(out, x);
    let corners = 96;
    let circle: Vec<[f64; 2]> = (0..corners)
        .map(|i| {
            let (sin, cos) = (std::f64::consts::TAU * i as f64 / corners as f64).sin_cos();
            [head * cos, head * sin]
        })
        .collect();
    let area = LoadArea::new(
        v3::add_scaled(hole.point, out, level),
        x,
        y,
        &[circle],
        deep,
    )?;
    let (shares, size) = face_part::shares(mesh, under, &area);
    let ring = std::f64::consts::PI * (head * head - hole.radius * hole.radius);
    (size > 0.1 * ring).then(|| End::of(mesh, shares.into_iter().enumerate(), size))
}

/// A connector's ends from their faces: refused in words when an end
/// selects nothing or both ends lie at one place.
pub(crate) fn connector(
    mesh: &Mesh,
    name: &str,
    ends: &[Vec<u32>; 2],
    area: f64,
    youngs_modulus: f64,
) -> Result<Connector, FeaError> {
    let mut made = Vec::with_capacity(2);
    for tags in ends {
        let mut shares: std::collections::BTreeMap<usize, f64> = Default::default();
        let mut total = 0.0;
        for face in mesh.faces_tagged(tags) {
            let nodes = mesh.face_nodes(face);
            let x = nodes.map(|n| mesh.nodes[n]);
            for point in element::surface_points(&x) {
                total += point.area;
                for (node, n) in nodes.iter().zip(point.shape) {
                    *shares.entry(*node).or_insert(0.0) += point.area * n;
                }
            }
        }
        if total <= 0.0 {
            return Err(FeaError::Setup(format!(
                "bolt {name}: an end selects nothing in the mesh"
            )));
        }
        made.push(End::of(mesh, shares, total));
    }
    // A hole's wall stands for the head or the nut over that hole, on the
    // side away from the other end. One wall for both ends (one hole cut
    // through every part has one name) is the whole hole, a head at the one
    // end of it and a nut at the other.
    let diameter = (4.0 * area / std::f64::consts::PI).sqrt();
    let between = v3::unit_above(v3::sub(made[0].centroid, made[1].centroid), 1e-6 * diameter);
    let mut heads: [Option<End>; 2] = [None, None];
    for (side, sign) in [(0, 1.0), (1, -1.0)] {
        let Some(hole) = hole_of(mesh, &ends[side]) else {
            continue;
        };
        let along = sign * between.map_or(1.0, |away| v3::dot(away, hole.axis));
        if along.abs() < 0.1 {
            continue;
        }
        let out = v3::scale(hole.axis, along.signum());
        heads[side] = under_head(mesh, name, &ends[side], &hole, out, diameter)?;
    }
    if between.is_some() || heads.iter().all(Option::is_some) {
        for (end, head) in made.iter_mut().zip(heads) {
            if let Some(head) = head {
                *end = head;
            }
        }
    }
    let second = made.pop().expect("two ends");
    let first = made.pop().expect("two ends");
    let span = v3::sub(second.centroid, first.centroid);
    let length = v3::norm(span);
    let size = mesh_size(mesh);
    let axis = v3::unit(span)
        .filter(|_| length > 1e-9 * size.max(1.0))
        .ok_or_else(|| FeaError::Setup(format!("bolt {name}: its two ends lie at one place")))?;
    Ok(Connector {
        ends: [first, second],
        axis,
        length,
        stiffness: youngs_modulus * area / length,
    })
}

/// The bodies a bolt connector joins (each end's faces' bodies).
pub(crate) fn connector_bodies(mesh: &Mesh, ends: &[Vec<u32>; 2]) -> Vec<[usize; 2]> {
    let bodies = |tags: &[u32]| {
        let mut list: Vec<usize> = mesh
            .faces_tagged(tags)
            .map(|face| mesh.elements[face.element].body)
            .collect();
        list.sort_unstable();
        list.dedup();
        list
    };
    let (a, b) = (bodies(&ends[0]), bodies(&ends[1]));
    let mut pairs = Vec::new();
    for x in &a {
        for y in &b {
            if x != y {
                pairs.push([*x.min(y), *x.max(y)]);
            }
        }
    }
    pairs
}

fn centroid_of(points: &[Vec3; 10]) -> Vec3 {
    let mut sum = [0.0; 3];
    for p in &points[..4] {
        sum = v3::add(sum, *p);
    }
    v3::scale(sum, 0.25)
}

/// The mesh's bounding box diagonal.
pub(crate) fn mesh_size(mesh: &Mesh) -> f64 {
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.nodes {
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    if mesh.nodes.is_empty() {
        return 0.0;
    }
    v3::distance(low, high)
}
