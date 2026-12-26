// SPDX-License-Identifier: MIT
//! What the bodies meet in an impact: the hard floor, the ball, each other,
//! and the faces they are bonded at.
//!
//! - **Floor:** a node that would pass it in the step is given the speed that
//!   lands it on it (Hughes, Taylor, Sackman, Curnier and Kanoknukulchai,
//!   1976); friction takes at most its coefficient times that change from
//!   the speed along the floor.
//! - **Ball:** hard, smooth and turning freely; a node inside it is pushed
//!   out along its radius, and the ball back.
//! - **Bodies:** each surface node against the other bodies' triangles, both
//!   ways, pushed out in proportion to how deep it is, with friction by a
//!   regularised return map (Wriggers, "Computational Contact Mechanics",
//!   2006, section 5.2). The stiffness follows from the masses and the step
//!   so that contact never shortens the step.
//! - **Bonded faces:** the finer side's nodes move with the other side's
//!   triangles and give them their mass and forces.
//!
//! Two edges that cross without a node inside the other body are not seen,
//! nor does a body meet itself.

use mitcad_vec3::{self as v3, Vec3};

use super::linear::{Facet, Linear, quarters};
use crate::contacts::{
    Contact, ContactKind, Grid, bounds_of, closest_on_triangle, contact_sides, mean_size,
    parameters_on,
};
use crate::error::FeaError;
use crate::mesh::Mesh;

/// The share of the longest stable stiffness contact between bodies takes
/// of a node's mass over the step squared: with a step nine tenths of the
/// longest, the vibrations stay stable.
const BODY_STIFFNESS: f64 = 0.3;
/// The same of the ball.
const BALL_STIFFNESS: f64 = 0.15;
/// The part of a contact's normal stiffness that holds along the faces.
const TANGENT_STIFFNESS: f64 = 0.5;
/// How far outside a triangle's sides, as a share of it, a node still counts
/// as over it.
const OVER: f64 = 0.02;

/// The floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    /// Its normal, toward the bodies. It lies where the bodies first touch
    /// it.
    pub normal: Vec3,
    /// The coefficient of friction.
    pub friction: f64,
}

/// A hard ball that flies into the bodies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    /// Its mass.
    pub mass: f64,
    pub radius: f64,
    /// The place its center flies towards.
    pub at: Vec3,
    /// Its velocity.
    pub velocity: Vec3,
}

/// The ball as it moves.
#[derive(Clone, Copy, Debug)]
pub(super) struct FlyingBall {
    pub mass: f64,
    pub radius: f64,
    pub centre: Vec3,
    pub velocity: Vec3,
    /// What pushes it.
    pub force: Vec3,
}

impl FlyingBall {
    /// `ball` where it first touches the nodes at `places` on its way.
    pub fn of(ball: &Ball, places: &[Vec3]) -> Result<Self, FeaError> {
        let positive = |x: f64| x.is_finite() && x > 0.0;
        if !positive(ball.mass) || !positive(ball.radius) {
            return Err(FeaError::Setup(
                "the ball needs a mass and a diameter above 0".to_owned(),
            ));
        }
        let along = v3::unit(ball.velocity)
            .ok_or_else(|| FeaError::Setup("the ball does not move".to_owned()))?;
        let square = ball.radius * ball.radius;
        let mut back = f64::NEG_INFINITY;
        for place in places {
            let q = v3::sub(*place, ball.at);
            let ahead = v3::dot(q, along);
            let aside = v3::dot(q, q) - ahead * ahead;
            if aside < square {
                back = back.max((square - aside).sqrt() - ahead);
            }
        }
        if !back.is_finite() {
            return Err(FeaError::Setup(
                "the ball flies past the bodies, or between the mesh's nodes: point it at a body, or make the elements smaller where it hits"
                    .to_owned(),
            ));
        }
        Ok(Self {
            mass: ball.mass,
            radius: ball.radius,
            centre: v3::add_scaled(ball.at, along, -back),
            velocity: ball.velocity,
            force: [0.0; 3],
        })
    }

    /// Pushes the nodes inside the ball out of it, into `force`, and the
    /// ball back; `masses` are the nodes' (0: not pushed). Whether any was.
    pub fn push(
        &mut self,
        places: &[Vec3],
        masses: &[f64],
        step: f64,
        force: &mut [Vec3],
        hits: &mut Vec<(usize, Vec3)>,
    ) -> bool {
        self.force = [0.0; 3];
        hits.clear();
        let mut pushed = 0.0;
        for (node, place) in places.iter().enumerate() {
            let q = v3::sub(*place, self.centre);
            let square = v3::dot(q, q);
            if square >= self.radius * self.radius || masses[node] <= 0.0 {
                continue;
            }
            let distance = square.sqrt();
            if distance <= 0.0 {
                continue;
            }
            hits.push((node, v3::scale(q, (self.radius - distance) / distance)));
            pushed += masses[node];
        }
        if hits.is_empty() || step <= 0.0 {
            return false;
        }
        // A light ball on heavier nodes must stay stable too.
        let share = (self.mass / pushed).min(1.0);
        for (node, depth) in hits.iter() {
            let stiffness = BALL_STIFFNESS * share * masses[*node] / (step * step);
            let push = v3::scale(*depth, stiffness);
            force[*node] = v3::add(force[*node], push);
            self.force = v3::sub(self.force, push);
        }
        true
    }
}

/// A node that moves with a triangle of another body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Tie {
    pub node: u32,
    pub to: [u32; 3],
    pub weights: [f64; 3],
}

/// What a node does in the bonded contacts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Free,
    Tied,
    Carrying,
}

/// The ties of the bonded contacts and the pairs of bodies they join.
/// `held` nodes are not tied: their support holds them.
pub(super) fn ties(
    mesh: &Mesh,
    linear: &Linear,
    contacts: &[Contact],
    held: impl Fn(usize) -> bool,
) -> Result<(Vec<Tie>, Vec<[usize; 2]>), FeaError> {
    let mut out = Vec::new();
    let mut joined = Vec::new();
    let mut roles = vec![Role::Free; linear.nodes.len()];
    for contact in contacts.iter().filter(|c| c.kind.is_bonded()) {
        let (_, [fine, coarse], reach) = contact_sides(mesh, contact)?;
        let triangles: Vec<[usize; 3]> = coarse
            .iter()
            .flat_map(|face| quarters(mesh.face_nodes(face)))
            .collect();
        let points = |t: &[usize; 3]| t.map(|n| linear.nodes[n]);
        let size = mean_size(triangles.iter().map(points));
        let grid = Grid::new(
            triangles.iter().map(|t| bounds_of(&points(t), reach)),
            size.max(reach),
        );
        let mut nodes: Vec<usize> = fine.iter().flat_map(|f| mesh.face_nodes(f)).collect();
        nodes.sort_unstable();
        nodes.dedup();
        let before = out.len();
        for node in nodes {
            if roles[node] != Role::Free || held(node) {
                continue;
            }
            let p = linear.nodes[node];
            let mut best: Option<(f64, [usize; 3], [f64; 3])> = None;
            for &index in grid.near(p) {
                let t = triangles[index];
                if t.iter().any(|n| *n == node || roles[*n] == Role::Tied) {
                    continue;
                }
                let corners = points(&t);
                let q = closest_on_triangle(p, &corners);
                let distance = v3::distance(p, q);
                if distance > reach || best.as_ref().is_some_and(|(d, ..)| distance >= *d) {
                    continue;
                }
                if let Some((a, b)) = parameters_on(&corners, q) {
                    best = Some((distance, t, [1.0 - a - b, a, b]));
                }
            }
            if let Some((_, to, weights)) = best {
                roles[node] = Role::Tied;
                for n in to {
                    roles[n] = Role::Carrying;
                }
                out.push(Tie {
                    node: node as u32,
                    to: to.map(|n| n as u32),
                    weights,
                });
            }
        }
        if out.len() == before {
            return Err(FeaError::Setup(format!(
                "contact {}: its sides are farther apart than its tolerance, so nothing is bonded",
                contact.name
            )));
        }
        let body = |faces: &[crate::mesh::BoundaryFace]| {
            faces.first().map(|f| mesh.elements[f.element].body)
        };
        if let (Some(a), Some(b)) = (body(&fine), body(&coarse)) {
            joined.push([a, b]);
        }
    }
    Ok((out, joined))
}

/// A surface node under a triangle of another body.
#[derive(Clone, Copy)]
struct Hit {
    /// Its place in the list of surface nodes.
    index: usize,
    nodes: [usize; 3],
    weights: [f64; 3],
    normal: Vec3,
    depth: f64,
    friction: f64,
}

/// What the bodies' contact did in a step.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Touch {
    /// The work friction took.
    pub friction: f64,
    /// Whether any bodies touched.
    pub touched: bool,
}

/// The bodies against each other.
pub(super) struct Bodies {
    facets: Vec<Facet>,
    /// How deep under each triangle a node may be to have come through it,
    /// and not from the other side of its body: half its tetrahedron.
    depth: Vec<f64>,
    /// The surface's nodes with their bodies.
    nodes: Vec<(usize, usize)>,
    /// The coefficient of friction of each pair of bodies; none: they do
    /// not meet.
    friction: Vec<Option<f64>>,
    count: usize,
    /// The triangles near each surface node, good until the bodies have
    /// moved by `margin`.
    near: Vec<Vec<u32>>,
    margin: f64,
    travelled: f64,
    /// Each surface node's depth at the start, which is the meshes' and not
    /// the impact's, as far as it still is in there.
    overlap: Vec<f64>,
    /// The friction force on each surface node.
    drag: Vec<Vec3>,
    /// The stiffness asked of each node, by node.
    demand: Vec<f64>,
}

impl Bodies {
    /// The bodies' surfaces, none when no two bodies can meet. The pairs
    /// without a contact of their own meet with `friction`; a bonded pair
    /// does not meet.
    #[allow(clippy::too_many_arguments)]
    pub fn of(
        mesh: &Mesh,
        linear: &Linear,
        facets: Vec<Facet>,
        contacts: &[Contact],
        joined: &[[usize; 2]],
        bodies: usize,
        friction: f64,
        tied: &[bool],
    ) -> Option<Self> {
        let mut pairs = vec![Some(friction); bodies * bodies];
        for body in 0..bodies {
            pairs[body * bodies + body] = None;
        }
        let body_of = |tags: &[u32]| {
            mesh.faces_tagged(tags)
                .next()
                .map(|f| mesh.elements[f.element].body)
        };
        for contact in contacts {
            let own = match contact.kind {
                ContactKind::Bonded => continue,
                // It opens and does not slide.
                ContactKind::Separating => f64::INFINITY,
                ContactKind::Frictionless => 0.0,
                ContactKind::Friction { coefficient } => coefficient,
            };
            if let (Some(a), Some(b)) = (body_of(&contact.sides[0]), body_of(&contact.sides[1]))
                && a != b
            {
                pairs[a * bodies + b] = Some(own);
                pairs[b * bodies + a] = Some(own);
            }
        }
        for [a, b] in joined {
            pairs[a * bodies + b] = None;
            pairs[b * bodies + a] = None;
        }
        if pairs.iter().all(Option::is_none) {
            return None;
        }
        let points = |f: &Facet| f.nodes.map(|n| linear.nodes[n as usize]);
        let depth = facets
            .iter()
            .map(|f| {
                let [a, b, c] = points(f);
                let twice = v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a)));
                // Its height: six volumes over twice the triangle's area.
                0.5 * linear.six_volumes(f.tet as usize, &linear.nodes) / twice
            })
            .collect();
        let mut nodes: Vec<(usize, usize)> = facets
            .iter()
            .flat_map(|f| f.nodes.map(|n| (n as usize, f.body as usize)))
            .filter(|(n, _)| !tied[*n])
            .collect();
        nodes.sort_unstable();
        nodes.dedup();
        let size = mean_size(facets.iter().map(points));
        let count = nodes.len();
        let mut out = Self {
            facets,
            depth,
            nodes,
            friction: pairs,
            count: bodies,
            near: vec![Vec::new(); count],
            margin: 0.5 * size,
            travelled: f64::INFINITY,
            overlap: vec![0.0; count],
            drag: vec![[0.0; 3]; count],
            demand: vec![0.0; linear.nodes.len()],
        };
        out.search(&linear.nodes);
        for index in 0..count {
            if let Some(hit) = out.under(index, &linear.nodes, &|_| false) {
                out.overlap[index] = hit.depth;
            }
        }
        Some(out)
    }

    /// Finds the triangles near each surface node.
    fn search(&mut self, places: &[Vec3]) {
        let boxes =
            self.facets.iter().zip(&self.depth).map(|(f, depth)| {
                bounds_of(&f.nodes.map(|n| places[n as usize]), self.margin + depth)
            });
        let grid = Grid::new(boxes, 2.0 * self.margin.max(f64::MIN_POSITIVE));
        for ((node, body), near) in self.nodes.iter().zip(&mut self.near) {
            near.clear();
            near.extend(
                grid.near(places[*node])
                    .filter(|f| {
                        let other = self.facets[**f].body as usize;
                        self.friction[body * self.count + other].is_some()
                    })
                    .map(|f| *f as u32),
            );
            // Listed by cell; the order must not hang on it.
            near.sort_unstable();
        }
        self.travelled = 0.0;
    }

    /// The triangle that surface node `index` is least deep under.
    fn under(&self, index: usize, places: &[Vec3], gone: &dyn Fn(u32) -> bool) -> Option<Hit> {
        let (node, body) = self.nodes[index];
        let p = places[node];
        let mut best: Option<Hit> = None;
        for &f in &self.near[index] {
            let facet = &self.facets[f as usize];
            if gone(facet.tet) {
                continue;
            }
            let nodes = facet.nodes.map(|n| n as usize);
            let [a, b, c] = nodes.map(|n| places[n]);
            let (ab, ac, ap) = (v3::sub(b, a), v3::sub(c, a), v3::sub(p, a));
            let area = v3::cross(ab, ac);
            let square = v3::dot(area, area);
            if square <= 0.0 {
                continue;
            }
            let normal = v3::scale(area, 1.0 / square.sqrt());
            let depth = -v3::dot(ap, normal);
            if depth <= 0.0
                || depth > self.depth[f as usize]
                || best.is_some_and(|hit| depth >= hit.depth)
            {
                continue;
            }
            let second = v3::dot(v3::cross(ap, ac), area) / square;
            let third = v3::dot(v3::cross(ab, ap), area) / square;
            let weights = [1.0 - second - third, second, third];
            if weights.iter().any(|w| *w < -OVER) {
                continue;
            }
            let inside = weights.map(|w| w.max(0.0));
            let sum: f64 = inside.iter().sum();
            best = Some(Hit {
                index,
                nodes,
                weights: inside.map(|w| w / sum),
                normal,
                depth,
                friction: self.friction[body * self.count + facet.body as usize].unwrap_or(0.0),
            });
        }
        best
    }

    /// Pushes the bodies apart where they are in each other, into `force`.
    /// `moved` is how far the nodes came in the last step, `step` the next
    /// one's length; `gone` tells the tetrahedra that broke.
    pub fn push(
        &mut self,
        places: &[Vec3],
        moved: &[Vec3],
        masses: &[f64],
        step: f64,
        gone: &dyn Fn(u32) -> bool,
        force: &mut [Vec3],
    ) -> Touch {
        let farthest = moved.iter().map(|u| v3::dot(*u, *u)).fold(0.0, f64::max);
        // Two bodies may come towards each other.
        self.travelled += 2.0 * farthest.sqrt();
        if self.travelled > self.margin {
            self.search(places);
        }
        let mut hits = Vec::new();
        for index in 0..self.nodes.len() {
            let hit = if self.near[index].is_empty() {
                None
            } else {
                self.under(index, places, gone)
            };
            let depth = hit.map_or(0.0, |h| h.depth);
            let overlap = self.overlap[index].min(depth);
            self.overlap[index] = overlap;
            match hit {
                Some(hit) if depth > overlap => hits.push(Hit {
                    depth: depth - overlap,
                    ..hit
                }),
                _ => self.drag[index] = [0.0; 3],
            }
        }
        let mut touch = Touch {
            friction: 0.0,
            touched: !hits.is_empty(),
        };
        if hits.is_empty() || step <= 0.0 {
            return touch;
        }
        // Each body's nodes on the other's triangles take half the
        // stiffness. A triangle under many nodes is asked for more than its
        // own nodes' masses allow: those nodes give way together.
        let unit = 0.5 * BODY_STIFFNESS / (step * step);
        for hit in &hits {
            let own = unit * masses[self.nodes[hit.index].0];
            for (n, w) in hit.nodes.iter().zip(hit.weights) {
                self.demand[*n] += w * own;
            }
        }
        for hit in &hits {
            let node = self.nodes[hit.index].0;
            let share = hit
                .nodes
                .iter()
                .filter(|n| self.demand[**n] > 0.0)
                .map(|n| unit * masses[*n] / self.demand[*n])
                .fold(1.0, f64::min);
            let stiffness = share * unit * masses[node];
            let normal = stiffness * hit.depth;
            let mut push = v3::scale(hit.normal, normal);
            if hit.friction > 0.0 && stiffness > 0.0 {
                let mut slip = moved[node];
                for (n, w) in hit.nodes.iter().zip(hit.weights) {
                    slip = v3::add_scaled(slip, moved[*n], -w);
                }
                let along = |v: Vec3| v3::add_scaled(v, hit.normal, -v3::dot(v, hit.normal));
                let tangent = TANGENT_STIFFNESS * stiffness;
                let mut drag = v3::add_scaled(along(self.drag[hit.index]), along(slip), -tangent);
                let (size, most) = (v3::norm(drag), hit.friction * normal);
                if size > most {
                    drag = v3::scale(drag, most / size);
                    touch.friction += most * (size - most) / tangent;
                }
                self.drag[hit.index] = drag;
                push = v3::add(push, drag);
            }
            force[node] = v3::add(force[node], push);
            for (n, w) in hit.nodes.iter().zip(hit.weights) {
                force[*n] = v3::add_scaled(force[*n], push, -w);
            }
        }
        for hit in &hits {
            for n in hit.nodes {
                self.demand[n] = 0.0;
            }
        }
        touch
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ball_starts_where_it_first_touches() {
        let ball = Ball {
            mass: 1.0,
            radius: 5.0,
            at: [0.0, 0.0, 0.0],
            velocity: [0.0, 0.0, -100.0],
        };
        let flying =
            FlyingBall::of(&ball, &[[0.0; 3], [3.0, 0.0, 2.0], [40.0, 0.0, 9.0]]).expect("it hits");
        // The node 3 aside and 2 up is touched first: 2 + 4 above.
        assert!(v3::distance(flying.centre, [0.0, 0.0, 6.0]) < 1e-12);
        assert!(FlyingBall::of(&ball, &[[9.0, 0.0, 0.0]]).is_err());
    }

    #[test]
    fn a_ball_and_a_node_push_each_other_alike() {
        let ball = Ball {
            mass: 1.0,
            radius: 5.0,
            at: [0.0; 3],
            velocity: [0.0, 0.0, -100.0],
        };
        let mut flying = FlyingBall::of(&ball, &[[0.0; 3]]).expect("it hits");
        flying.centre = [0.0, 0.0, 4.0];
        let mut force = [[0.0; 3]; 1];
        let touched = flying.push(&[[0.0; 3]], &[0.1], 1e-3, &mut force, &mut Vec::new());
        assert!(touched);
        let wanted = BALL_STIFFNESS * 0.1 / 1e-6;
        assert!((force[0][2] + wanted).abs() < 1e-9 * wanted);
        assert!((flying.force[2] - wanted).abs() < 1e-9 * wanted);
    }
}
