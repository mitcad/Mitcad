// SPDX-License-Identifier: MIT
//! Contacts that open, close and slide far, in the nonlinear analysis with
//! large displacements (mitcad#6434): a rubber part squeezed between hard
//! ones, sliding with friction and touching itself.
//!
//! The contact's points and their law are the static contact analysis' own
//! ([`crate::contact_analysis`]): one constraint per corner of the slave
//! side, its gap weighed over the slave triangles around it, the normal
//! pressure and the sticking traction by an augmented Lagrangian, Coulomb's
//! limit by a return map. What differs is that **the pairing is made on the
//! bodies as they are now** ([`Touching::pair`]), not kept from the start:
//! in rounds, each solving the step with the pairing and the multipliers of
//! the last one, until a fresh pairing leaves the step in balance (Wriggers,
//! "Computational Contact Mechanics", chapters 9 and 10; Puso and Laursen,
//! Comput. Methods Appl. Mech. Engrg. 193 (2004)). Inside a round the
//! pairing stands still, and so do the friction's limits, taken from the
//! last round's pressures; the gaps follow the surfaces to the second order
//! of what they have moved since ([`crate::moving_gap`]): the equations stay
//! symmetric and are an energy's, whose lowest place the iterations look for.
//! Rounds that swing from side to side are paired part of the way only
//! ([`crate::rounds`]). In the first round of a contact that has not pressed
//! yet there is no pressure to take a limit from: its points stick
//! ([`limit_from`]), and the next round lets go those past theirs.
//!
//! - **Pressures are per undeformed area** of the slave side, as the
//!   elements' stresses are (total Lagrangian; Laursen, "Computational
//!   Contact and Impact Mechanics", chapter 5): between flat faces a round's
//!   forces are then those of an energy exactly. With the deformed areas of
//!   the round's start they would be dead loads of about rubber's shear
//!   modulus, under which a body that keeps its volume gives way by itself.
//!   The results give the pressure per deformed area.
//! - **A corner's surroundings weigh the same** wherever it touches: a place
//!   turned away from the other side, or far from it, loses its weight
//!   little by little ([`faces_it`], [`near_it`]) and not all at once, which
//!   would move the corner's gap from round to round without end.
//! - **The slave side** is the softer one (the finer one of two about as
//!   stiff): the soft surface bends to the hard one.
//! - **A body touching itself:** a contact with the same faces on both
//!   sides. Both sides are slave to each other, so each carries half the
//!   pressure; the results give the whole. A triangle never meets one it
//!   shares a node with, nor one it would reach through more than half of
//!   that one's element (the far side of a thin wall).
//! - **Bodies drawn into each other** (a seal drawn round in a groove lower
//!   than itself): the overlap at the start is let go in proportion to the
//!   load steps, so that it is pressed out over them.

use std::collections::{BTreeMap, HashSet};

use mitcad_vec3::{self as v3, Vec3};

use crate::contact_analysis::{
    ContactCase, ContactStatus, Evaluated, Point, PointState, Sample, contact_values, evaluate,
    plane_modulus,
};
use crate::contacts::{self, Contact, ContactKind, Grid};
use crate::control::{Control, RoundCorner};
use crate::element;
use crate::error::FeaError;
use crate::material::Elastic;
use crate::mesh::{BoundaryFace, Mesh};
use crate::moving_gap::MovingGap;
use crate::setup::StaticProblem;

/// The normal penalty's factor on the softer side's modulus over the slave
/// triangles' size. The multipliers make the result independent of it; a
/// larger one than the static analysis' settles in fewer rounds.
const PENALTY: f64 = 50.0;

/// One side this many times stiffer than the other is the hard one.
const HARDER: f64 = 2.0;

/// A place beside a master triangle's edge by up to this share of its
/// distance still lies over it: neighbouring curved triangles meet at a
/// slight angle.
const BESIDE: f64 = 0.05;

/// The cosines between the two sides' normals (one turned round) at which a
/// place starts to face the other side and does wholly.
const FACES_FROM: f64 = 0.05;
const FACES_WHOLLY: f64 = 0.25;
/// The same where a body touches itself: its own surface bends round to it.
const FACES_ITSELF: [f64; 2] = [0.5, 0.7];

/// How much a place whose normal has the cosine `facing` counts.
fn faces_it(facing: f64, own: bool) -> f64 {
    let [from, wholly] = if own {
        FACES_ITSELF
    } else {
        [FACES_FROM, FACES_WHOLLY]
    };
    ((facing - from) / (wholly - from)).clamp(0.0, 1.0)
}

/// How much a place `across` from the other side counts: wholly to half the
/// reach (and inside it), then less.
fn near_it(across: f64, reach: f64) -> f64 {
    (2.0 * (1.0 - across / reach)).clamp(0.0, 1.0)
}

/// A contact point: its contact, its slave corner and the face it lies on. A
/// corner between a groove's bottom and its wall is held by each in its own
/// direction. Where a body touches itself the face is not told (0).
type Key = (usize, usize, u32);

/// The multipliers and the sliding's start of the contact points.
pub(crate) type Known = BTreeMap<Key, PointState>;

/// The multipliers `share` of the way from `from` to `to`; a point that one of
/// them does not have presses with nothing there.
pub(crate) fn part_way(from: &Known, to: &Known, share: f64) -> Known {
    from.keys()
        .chain(to.keys())
        .map(|key| {
            let [a, b] = [from, to].map(|known| known.get(key).copied().unwrap_or_default());
            let state = PointState {
                lambda_n: a.lambda_n + share * (b.lambda_n - a.lambda_n),
                lambda_t: v3::add_scaled(a.lambda_t, v3::sub(b.lambda_t, a.lambda_t), share),
                ..PointState::default()
            };
            (*key, state)
        })
        .collect()
}

/// The pressure a point of `contact` takes its friction's limit from in a
/// round: its own of the last round, `earlier`; without a bound when nothing
/// of the contact has pressed yet. A limit of 0 there would leave a round part
/// between two plates free to roll until its first pressures are known, and
/// whether a point stuck or slid would hang on the last digit of a sliding
/// of 0 (mitcad#6897).
fn limit_from(known: &Known, contact: usize, earlier: f64) -> f64 {
    let pressed = known
        .range((contact, 0, 0)..=(contact, usize::MAX, u32::MAX))
        .next()
        .is_some();
    if pressed { earlier } else { f64::INFINITY }
}

/// The contacts that open and slide, ready to be paired.
pub(crate) struct Touching<'a> {
    mesh: &'a Mesh,
    contacts: &'a [Contact],
    sides: Vec<Side>,
    /// The overlap each point starts with (positive).
    drawn_into: BTreeMap<Key, f64>,
}

/// A contact's slave and master side.
struct Side {
    contact: usize,
    slave: Vec<BoundaryFace>,
    master: Vec<BoundaryFace>,
    /// The same faces on both sides.
    own: bool,
    /// How far apart or into each other the sides are looked for.
    reach: f64,
    /// The mean size of the slave's triangles.
    size: f64,
    penalty: f64,
}

/// The contact points on the bodies as they were when paired.
pub(crate) struct Pairing {
    pub(crate) points: Vec<Point>,
    samples: Vec<Sample>,
    pub(crate) states: Vec<PointState>,
    keys: Vec<Key>,
    /// Each point's deformed area over its undeformed one, by which its
    /// pressure is less.
    spread: Vec<f64>,
    /// The nodes' displacements it was made at.
    from: Vec<Vec3>,
    moving: Vec<Moving>,
}

/// How the gap of a sample's place follows the surfaces (mitcad#7034).
struct Moving {
    sample: usize,
    /// The areas the place stands for at its slave triangle's corner points.
    weights: [f64; 3],
    gap: MovingGap,
}

/// A part of the contacts' stiffness: `Σ form_ij f_i f_jᵀ` of four linear
/// functions `f` of the displacements, each by the nodes' shares.
pub(crate) struct Stiffness {
    pub(crate) by: [Vec<(usize, Vec3)>; 4],
    pub(crate) form: [[f64; 4]; 4],
}

/// What a slave corner gathers from its integration points.
#[derive(Default)]
struct Gathered {
    area: f64,
    /// The same of the deformed triangles.
    area_now: f64,
    shares: BTreeMap<usize, f64>,
    normal: Vec3,
    gap: f64,
}

/// A place found on the master side.
struct Found {
    /// How much the slave's place counts, 0 to 1.
    counts: f64,
    /// How far it is along the slave's normal.
    away: f64,
    /// How far it is along its own normal.
    across: f64,
    nodes: [usize; 6],
    weights: [f64; 6],
    normal: Vec3,
    at: Vec3,
}

/// The corners' linear functions and the mid nodes' at `at` on the flat
/// triangle, for spreading values to the nodes.
fn spread_at(corners: &[Vec3; 3], at: Vec3) -> [f64; 6] {
    let (s, t) = contacts::parameters_on(corners, at).unwrap_or((1.0 / 3.0, 1.0 / 3.0));
    let l = [1.0 - s - t, s, t];
    [
        l[0],
        l[1],
        l[2],
        4.0 * l[0] * l[1],
        4.0 * l[1] * l[2],
        4.0 * l[2] * l[0],
    ]
}

impl<'a> Touching<'a> {
    /// The contacts of `problem` that are not bonded, their sides chosen
    /// and the overlaps they are drawn with measured. Refused in words: a
    /// side without faces, a friction below 0, a contact with faces of its
    /// own side among the other's that are not all the same.
    pub(crate) fn of(problem: &'a StaticProblem, elastic: &[Elastic]) -> Result<Self, FeaError> {
        let mesh = &problem.mesh;
        let mut sides = Vec::new();
        for (index, contact) in problem.contacts.iter().enumerate() {
            if contact.kind.is_bonded() {
                continue;
            }
            sides.push(Side::of(mesh, index, contact, elastic)?);
        }
        let mut touching = Self {
            mesh,
            contacts: &problem.contacts,
            sides,
            drawn_into: BTreeMap::new(),
        };
        let still = vec![[0.0; 3]; mesh.nodes.len()];
        let first = touching.pair(&still, &still, &Known::new(), 0.0, &Control::none())?;
        touching.drawn_into = first
            .points
            .iter()
            .zip(&first.keys)
            .filter(|(point, _)| point.gap0 < 0.0)
            .map(|(point, key)| (*key, -point.gap0))
            .collect();
        Ok(touching)
    }

    /// The contact points of the bodies displaced by `u`: `before` is the
    /// last step's displacement, from which the sliding counts, `known` its
    /// multipliers (or the last round's), and `drawn` the share of the
    /// overlap the bodies were drawn with that is still let be.
    pub(crate) fn pair(
        &self,
        u: &[Vec3],
        before: &[Vec3],
        known: &Known,
        drawn: f64,
        control: &Control,
    ) -> Result<Pairing, FeaError> {
        let now: Vec<Vec3> = self
            .mesh
            .nodes
            .iter()
            .zip(u)
            .map(|(x, u)| v3::add(*x, *u))
            .collect();
        let mut pairing = Pairing {
            points: Vec::new(),
            samples: Vec::new(),
            states: Vec::new(),
            keys: Vec::new(),
            spread: Vec::new(),
            from: u.to_vec(),
            moving: Vec::new(),
        };
        for side in &self.sides {
            control.check()?;
            self.pair_side(side, &now, u, before, known, drawn, &mut pairing);
        }
        Ok(pairing)
    }

    /// One contact's points added to `pairing`.
    // The bodies' places now and before, and what is known of the points.
    #[allow(clippy::too_many_arguments)]
    fn pair_side(
        &self,
        side: &Side,
        now: &[Vec3],
        u: &[Vec3],
        before: &[Vec3],
        known: &Known,
        drawn: f64,
        pairing: &mut Pairing,
    ) {
        let mesh = self.mesh;
        let master: Vec<[usize; 6]> = side.master.iter().map(|f| mesh.face_nodes(f)).collect();
        let grid = Grid::new(
            master
                .iter()
                .map(|nodes| contacts::bounds_of(&nodes.map(|i| now[i]), side.reach)),
            contacts::mean_size(master.iter().map(|n| [now[n[0]], now[n[1]], now[n[2]]]))
                .max(side.reach),
        );
        let depths: Vec<f64> = if side.own {
            side.master
                .iter()
                .map(|face| self.half_depth(face, now))
                .collect()
        } else {
            Vec::new()
        };
        let mut gathered: BTreeMap<(usize, u32), Gathered> = BTreeMap::new();
        let first_sample = pairing.samples.len();
        // The face each sample lies on.
        let mut lies_on: Vec<u32> = Vec::new();
        for face in &side.slave {
            let nodes = mesh.face_nodes(face);
            let element: HashSet<usize> = if side.own {
                mesh.elements[face.element].nodes.into_iter().collect()
            } else {
                HashSet::new()
            };
            let x = nodes.map(|i| now[i]);
            let meshed = nodes.map(|i| mesh.nodes[i]);
            let places = element::surface_points(&x).zip(element::surface_points(&meshed));
            for (sample, undeformed) in places {
                // The nearest place on each face of the other side.
                let mut best: BTreeMap<u32, Found> = BTreeMap::new();
                for &triangle in grid.near(sample.point) {
                    let master_nodes = master[triangle];
                    if side.own && master_nodes.iter().any(|node| element.contains(node)) {
                        continue;
                    }
                    let Some((weights, at, normal)) =
                        contacts::project_tri6(sample.point, &master_nodes.map(|i| now[i]))
                    else {
                        continue;
                    };
                    let facing = -v3::dot(normal, sample.normal);
                    let counts = faces_it(facing, side.own);
                    if counts <= 0.0 {
                        continue;
                    }
                    let offset = v3::sub(sample.point, at);
                    let across = v3::dot(offset, normal);
                    let beside = v3::norm(v3::add_scaled(offset, normal, -across));
                    let through = depths.get(triangle).copied().unwrap_or(side.reach);
                    if across > side.reach
                        || across < -through
                        || beside > 1e-6 * side.size + BESIDE * across.abs()
                    {
                        continue;
                    }
                    // Along the place's own normal, so that a wall beside it
                    // is not taken for the face it lies on.
                    let away = across.abs() / facing;
                    let on = if side.own {
                        0
                    } else {
                        side.master[triangle].face
                    };
                    if best.get(&on).is_none_or(|b| away < b.away) {
                        let found = Found {
                            counts: counts * near_it(across, side.reach),
                            away,
                            across,
                            nodes: master_nodes,
                            weights,
                            normal,
                            at,
                        };
                        best.insert(on, found);
                    }
                }
                let slave_spread = spread_at(&[meshed[0], meshed[1], meshed[2]], undeformed.point);
                for (on, found) in best {
                    let mut stands_for = [0.0; 3];
                    for a in 0..3 {
                        let share = slave_spread[a] * found.counts;
                        let w = share * undeformed.area;
                        if w <= 0.0 {
                            continue;
                        }
                        stands_for[a] = w;
                        let entry = gathered.entry((nodes[a], on)).or_default();
                        entry.area += w;
                        entry.area_now += share * sample.area;
                        entry.normal = v3::add_scaled(entry.normal, found.normal, w);
                        entry.gap += w * found.across;
                        for k in 0..6 {
                            *entry.shares.entry(nodes[k]).or_insert(0.0) += w * sample.shape[k];
                            *entry.shares.entry(found.nodes[k]).or_insert(0.0) -=
                                w * found.weights[k];
                        }
                    }
                    let corners = [0, 1, 2].map(|k| now[found.nodes[k]]);
                    let master_spread = spread_at(&corners, found.at);
                    let mut both = [0; 12];
                    let mut spread = [0.0; 12];
                    both[..6].copy_from_slice(&nodes);
                    both[6..].copy_from_slice(&found.nodes);
                    spread[..6].copy_from_slice(&slave_spread);
                    spread[6..].copy_from_slice(&master_spread);
                    let gap = MovingGap::of(
                        both,
                        &sample.shape,
                        &found.nodes.map(|i| now[i]),
                        &found.weights,
                        found.normal,
                        found.across,
                    );
                    pairing.moving.extend(gap.map(|gap| Moving {
                        sample: pairing.samples.len(),
                        weights: stands_for,
                        gap,
                    }));
                    lies_on.push(on);
                    pairing.samples.push(Sample {
                        corners: [None; 3],
                        phi: [slave_spread[0], slave_spread[1], slave_spread[2]],
                        area: found.counts * sample.area,
                        nodes: both,
                        spread,
                    });
                }
            }
        }
        let mut number: BTreeMap<(usize, u32), usize> = BTreeMap::new();
        for ((corner, on), sum) in gathered {
            let Some(normal) = v3::unit(sum.normal) else {
                continue;
            };
            let (nodes, coeffs): (Vec<usize>, Vec<f64>) = sum
                .shares
                .into_iter()
                .filter(|(_, c)| c.abs() > 1e-14 * sum.area)
                .map(|(node, c)| (node, c / sum.area))
                .unzip();
            let key = (side.contact, corner, on);
            let let_be = drawn * self.drawn_into.get(&key).copied().unwrap_or(0.0);
            let mut point = Point {
                contact: side.contact,
                corner,
                nodes,
                coeffs,
                normal,
                gap0: 0.0,
                area: sum.area,
                penalty: side.penalty,
            };
            // The point's gap is its value now and what the displacements
            // change of it from here on.
            point.gap0 = sum.gap / sum.area + let_be - v3::dot(normal, point.relative(u));
            // The multiplier and the sticking traction turn with the
            // surface; the sliding counts from the last step's places.
            let earlier = known.get(&key).copied().unwrap_or_default();
            let across = |v: Vec3| v3::add_scaled(v, normal, -v3::dot(v, normal));
            pairing.states.push(PointState {
                lambda_n: earlier.lambda_n,
                lambda_t: across(earlier.lambda_t),
                anchor: across(point.relative(before)),
                limit_of: Some(limit_from(known, side.contact, earlier.lambda_n)),
            });
            pairing.spread.push(sum.area_now / sum.area);
            number.insert((corner, on), pairing.points.len());
            pairing.keys.push(key);
            pairing.points.push(point);
        }
        for (sample, on) in pairing.samples[first_sample..].iter_mut().zip(lies_on) {
            for a in 0..3 {
                sample.corners[a] = number.get(&(sample.nodes[a], on)).copied();
            }
        }
    }

    /// Half the depth of the element behind a face, as drawn or as it is
    /// now, whichever is less.
    fn half_depth(&self, face: &BoundaryFace, now: &[Vec3]) -> f64 {
        let element = &self.mesh.elements[face.element];
        let nodes = self.mesh.face_nodes(face);
        let depth = |places: &[Vec3]| {
            let [a, b, c] = [0, 1, 2].map(|k| places[nodes[k]]);
            let apex = places[element.nodes[face.local]];
            v3::unit(v3::cross(v3::sub(b, a), v3::sub(c, a)))
                .map_or(0.0, |normal| v3::dot(v3::sub(a, apex), normal).max(0.0))
        };
        0.5 * depth(&self.mesh.nodes).min(depth(now))
    }

    /// A pairing's results at the displacements `u` it was made at as a step's
    /// case.
    pub(crate) fn case(
        &self,
        pairing: &Pairing,
        u: &[Vec3],
        step: usize,
        iterations: usize,
    ) -> ContactCase {
        // Per deformed area: the same forces on the areas as they are now.
        let (points, states): (Vec<Point>, Vec<PointState>) = pairing
            .points
            .iter()
            .zip(&pairing.states)
            .zip(&pairing.spread)
            .map(|((point, state), spread)| {
                (
                    Point {
                        area: point.area * spread,
                        penalty: point.penalty / spread,
                        ..point.clone()
                    },
                    PointState {
                        lambda_n: state.lambda_n / spread,
                        lambda_t: v3::scale(state.lambda_t, 1.0 / spread),
                        limit_of: state.limit_of.map(|pressure| pressure / spread),
                        ..*state
                    },
                )
            })
            .unzip();
        let (mut nodes, mut summaries) =
            contact_values(&points, &pairing.samples, &states, u, self.contacts);
        // Where a body touches itself each side carries half the pressure.
        let own: Vec<&Side> = self.sides.iter().filter(|side| side.own).collect();
        for side in own {
            let name = &self.contacts[side.contact].name;
            let Some(summary) = summaries.iter_mut().find(|s| s.contact == *name) else {
                continue;
            };
            summary.max_pressure *= 2.0;
            summary.touching_area *= 0.5;
            summary.sliding_area *= 0.5;
            // The two sides' friction forces are opposite: their sizes.
            summary.friction_force = points
                .iter()
                .zip(&states)
                .filter(|(point, _)| point.contact == side.contact)
                .map(|(point, state)| {
                    let kind = self.contacts[point.contact].kind;
                    point.area * v3::norm(evaluate(point, kind, state, u, 0.0).traction)
                })
                .sum();
            let on_it: HashSet<usize> = side
                .slave
                .iter()
                .flat_map(|face| self.mesh.face_nodes(face))
                .collect();
            for value in nodes.iter_mut().filter(|v| on_it.contains(&v.node)) {
                value.pressure *= 2.0;
            }
        }
        ContactCase {
            load_case: String::new(),
            nodes,
            contacts: summaries,
            bolts: Vec::new(),
            steps: step,
            iterations,
        }
    }
}

impl Side {
    fn of(
        mesh: &Mesh,
        index: usize,
        contact: &Contact,
        elastic: &[Elastic],
    ) -> Result<Self, FeaError> {
        let name = &contact.name;
        if let ContactKind::Friction { coefficient } = contact.kind
            && !(coefficient.is_finite() && coefficient >= 0.0)
        {
            return Err(FeaError::Setup(format!(
                "contact {name}: its coefficient of friction must not be negative"
            )));
        }
        let [a, b] = contact
            .sides
            .clone()
            .map(|tags| mesh.faces_tagged(&tags).copied().collect::<Vec<_>>());
        if a.is_empty() || b.is_empty() {
            return Err(FeaError::Setup(format!(
                "contact {name}: a side selects nothing in the mesh"
            )));
        }
        let tags = |side: usize| contact.sides[side].iter().collect::<HashSet<_>>();
        let own = tags(0) == tags(1);
        if !own && !tags(0).is_disjoint(&tags(1)) {
            return Err(FeaError::Setup(format!(
                "contact {name}: a face is on both sides; for a body that touches itself give both sides the same faces"
            )));
        }
        let size = |faces: &[BoundaryFace]| {
            contacts::mean_size(faces.iter().map(|face| {
                let n = mesh.face_nodes(face);
                [n[0], n[1], n[2]].map(|i| mesh.nodes[i])
            }))
        };
        let modulus = |faces: &[BoundaryFace]| {
            faces
                .iter()
                .map(|face| plane_modulus(elastic[mesh.elements[face.element].body]))
                .fold(f64::INFINITY, f64::min)
        };
        let (soft_a, soft_b) = (modulus(&a), modulus(&b));
        let a_is_slave = if soft_a > HARDER * soft_b {
            false
        } else if soft_b > HARDER * soft_a {
            true
        } else {
            size(&a) <= size(&b)
        };
        let (slave, master) = if a_is_slave { (a, b) } else { (b, a) };
        let (slave_size, master_size) = (size(&slave), size(&master));
        Ok(Self {
            contact: index,
            own,
            // A corner that touches has its surroundings within half of it,
            // on a round part too.
            reach: 2.0
                * (1.5 * slave_size)
                    .max(master_size)
                    .max(contact.tolerance.max(0.0)),
            size: slave_size,
            penalty: PENALTY * soft_a.min(soft_b) / slave_size.max(1e-12),
            slave,
            master,
        })
    }
}

impl Pairing {
    /// The points a place stands for, each with the area it does.
    fn corners_of(&self, moving: &Moving) -> impl Iterator<Item = (usize, f64)> {
        self.samples[moving.sample]
            .corners
            .into_iter()
            .zip(moving.weights)
            .filter_map(|(point, weight)| point.map(|point| (point, weight)))
    }

    /// How a place's gap has changed past the first order at the displacements
    /// `u`, and its derivative by its nodes' displacements.
    fn change(&self, moving: &Moving, u: &[Vec3]) -> (f64, [Vec3; 12]) {
        moving.gap.change(|node| v3::sub(u[node], self.from[node]))
    }

    /// The points' pressures, tractions and gaps at the displacements `u`.
    pub(crate) fn evaluated(&self, contacts: &[Contact], u: &[Vec3]) -> Vec<Evaluated> {
        let mut further = vec![0.0; self.points.len()];
        for moving in &self.moving {
            let (change, _) = self.change(moving, u);
            for (point, weight) in self.corners_of(moving) {
                further[point] += weight * change / self.points[point].area;
            }
        }
        self.points
            .iter()
            .zip(&self.states)
            .zip(further)
            .map(|((point, state), further)| {
                // The law reads the gap's first order from the displacements;
                // the rest of the gap is taken off the multiplier.
                let state = PointState {
                    lambda_n: state.lambda_n - point.penalty * further,
                    ..*state
                };
                let mut e = evaluate(point, contacts[point.contact].kind, &state, u, 0.0);
                e.gap += further;
                e
            })
            .collect()
    }

    /// The force a place's points press it with.
    fn pressed(&self, moving: &Moving, evaluated: &[Evaluated]) -> f64 {
        self.corners_of(moving)
            .map(|(point, weight)| weight * evaluated[point].pressure)
            .sum()
    }

    /// The forces of the contacts on the nodes at the displacements `u`: the
    /// pressures times their gaps' derivatives, and the tractions.
    pub(crate) fn forces(&self, contacts: &[Contact], u: &[Vec3]) -> Vec<Vec3> {
        let mut forces = vec![[0.0; 3]; u.len()];
        let evaluated = self.evaluated(contacts, u);
        for (point, e) in self.points.iter().zip(&evaluated) {
            if e.status == ContactStatus::Open {
                continue;
            }
            for (node, c) in point.nodes.iter().zip(&point.coeffs) {
                forces[*node] = v3::add_scaled(forces[*node], e.total, c * point.area);
            }
        }
        for moving in &self.moving {
            let pressed = self.pressed(moving, &evaluated);
            if pressed == 0.0 {
                continue;
            }
            let (_, derivative) = self.change(moving, u);
            for (node, by) in moving.gap.nodes.iter().zip(derivative) {
                forces[*node] = v3::add_scaled(forces[*node], by, pressed);
            }
        }
        forces
    }

    /// The contacts' stiffness at the displacements `u`, `−∂forces/∂u`: each
    /// closed point's penalty on its gap's derivative and what holds it
    /// sideways, and each pressed place's `−p ∂²g/∂u²`.
    pub(crate) fn stiffness(&self, contacts: &[Contact], u: &[Vec3]) -> Vec<Stiffness> {
        let evaluated = self.evaluated(contacts, u);
        // Each point's derivative of what its gap changes past the first order.
        let mut further: Vec<BTreeMap<usize, Vec3>> = vec![BTreeMap::new(); self.points.len()];
        let mut parts = Vec::new();
        for moving in &self.moving {
            let (_, derivative) = self.change(moving, u);
            for (point, weight) in self.corners_of(moving) {
                if evaluated[point].status == ContactStatus::Open || weight == 0.0 {
                    continue;
                }
                let share = weight / self.points[point].area;
                for (node, by) in moving.gap.nodes.iter().zip(derivative) {
                    if by != [0.0; 3] {
                        let sum = further[point].entry(*node).or_insert([0.0; 3]);
                        *sum = v3::add_scaled(*sum, by, share);
                    }
                }
            }
            let pressed = self.pressed(moving, &evaluated);
            if pressed != 0.0 {
                parts.push(Stiffness {
                    by: moving
                        .gap
                        .by
                        .map(|by| moving.gap.nodes.iter().copied().zip(by).collect()),
                    form: moving.gap.form.map(|row| row.map(|v| -pressed * v)),
                });
            }
        }
        for ((point, e), further) in self.points.iter().zip(&evaluated).zip(further) {
            if e.status == ContactStatus::Open {
                continue;
            }
            // The relative displacement's components, then the gap's further
            // change: the penalty is on `n` times the first and the last.
            let along = |c: usize| -> Vec<(usize, Vec3)> {
                let mut axis = [0.0; 3];
                axis[c] = 1.0;
                let shares = point.nodes.iter().zip(&point.coeffs);
                shares
                    .map(|(node, share)| (*node, v3::scale(axis, *share)))
                    .collect()
            };
            let mut form = [[0.0; 4]; 4];
            for i in 0..3 {
                for j in 0..3 {
                    form[i][j] = point.area * e.tangent[i][j];
                }
                form[i][3] = point.area * point.penalty * point.normal[i];
                form[3][i] = form[i][3];
            }
            form[3][3] = point.area * point.penalty;
            parts.push(Stiffness {
                by: [along(0), along(1), along(2), further.into_iter().collect()],
                form,
            });
        }
        parts
    }

    /// The multipliers after a round that ended at `u`: the pressures and
    /// the tractions there.
    pub(crate) fn settled(&self, contacts: &[Contact], u: &[Vec3]) -> Known {
        self.evaluated(contacts, u)
            .into_iter()
            .zip(&self.keys)
            .filter_map(|(e, key)| {
                (e.status != ContactStatus::Open).then_some((
                    *key,
                    PointState {
                        lambda_n: e.pressure,
                        // A sliding point's traction is its limit, not a
                        // multiplier: it starts the next step from it.
                        lambda_t: e.traction,
                        ..PointState::default()
                    },
                ))
            })
            .collect()
    }

    /// Each point's status at the displacements `u`.
    pub(crate) fn statuses(&self, contacts: &[Contact], u: &[Vec3]) -> Vec<ContactStatus> {
        self.evaluated(contacts, u)
            .into_iter()
            .map(|e| e.status)
            .collect()
    }

    /// The corners that press at the round's start or at its end, `u`.
    pub(crate) fn corners(&self, contacts: &[Contact], u: &[Vec3]) -> Vec<RoundCorner> {
        self.points
            .iter()
            .zip(&self.states)
            .zip(self.evaluated(contacts, u))
            .filter_map(|((point, state), e)| {
                (state.lambda_n > 0.0 || e.pressure > 0.0).then(|| RoundCorner {
                    corner: point.corner,
                    // The other side's shares are taken off.
                    other_side: point
                        .nodes
                        .iter()
                        .zip(&point.coeffs)
                        .filter(|(_, share)| **share < 0.0)
                        .map(|(node, _)| *node)
                        .collect(),
                    was: state.lambda_n,
                    pressure: e.pressure,
                    gap: e.gap,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a corner sticks under a sideways pull, the pressures `known`.
    fn sticks(known: &Known, slip: f64) -> bool {
        let point = Point {
            contact: 1,
            corner: 7,
            nodes: vec![0],
            coeffs: vec![1.0],
            normal: [0.0, 1.0, 0.0],
            gap0: 0.0,
            area: 1.0,
            penalty: 100.0,
        };
        let earlier = known.get(&(1, 7, 3)).copied().unwrap_or_default();
        let state = PointState {
            limit_of: Some(limit_from(known, 1, earlier.lambda_n)),
            ..earlier
        };
        let kind = ContactKind::Friction { coefficient: 0.2 };
        let e = evaluate(&point, kind, &state, &[[slip, -0.01, 0.0]], 0.0);
        assert!(e.tangent.iter().flatten().all(|k| k.is_finite()));
        e.status == ContactStatus::Sticking
    }

    /// Before a contact has pressed its points stick, a sliding of nothing
    /// and one of a last digit alike; then each has its limit.
    #[test]
    fn a_contact_that_has_not_pressed_yet_sticks() {
        let pressed = |contact: usize, corner: usize| {
            let state = PointState {
                lambda_n: 1.0,
                ..PointState::default()
            };
            Known::from([((contact, corner, 3), state)])
        };
        for slip in [0.0, 1e-17, 1e-12, 0.05] {
            assert!(sticks(&Known::new(), slip), "{slip}");
            // Another contact's pressures tell nothing of this one's.
            assert!(sticks(&pressed(0, 7), slip) && sticks(&pressed(2, 7), slip));
        }
        // A limit of 0.2 from a pressure of 1, 100 per length of sliding.
        assert!(sticks(&pressed(1, 7), 0.001) && !sticks(&pressed(1, 7), 0.003));
        // A corner that comes to a contact that presses elsewhere: none yet.
        assert!(!sticks(&pressed(1, 8), 0.003));
    }
}
