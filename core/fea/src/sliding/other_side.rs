// SPDX-License-Identifier: MIT
//! The master side of a contact as the bodies are now, and the places the
//! slave side's integration points meet on it (mitcad#8099).
//!
//! The nearest place on a curved triangle takes some iterations. Of the
//! triangles near a point of a body that touches itself most are those beside
//! it, whose outside is on the same side as its own, and on a lattice there
//! are hundreds. So a triangle is asked first whether it can count at all
//! ([`Triangle::may_meet`]): that never leaves out one that does. The slave
//! faces are looked at side by side. What the body's own material joins as
//! drawn does not touch ([`is_behind`]).

use std::collections::{BTreeMap, HashSet};

use mitcad_vec3::{self as v3, Vec3};

use super::{BESIDE, Found, Side, faces_it, near_it};
use crate::contacts::{self, Grid};
use crate::element::{self, SurfacePoint};
use crate::mesh::Mesh;
use crate::parallel;

/// The slave faces that make a thread worth starting.
const FACES_PER_THREAD: usize = 64;

/// How far, of the triangles' size, a place may lie behind a triangle and still
/// be on it as drawn.
const TRACE: f64 = 1e-3;

/// A slave face's integration point that meets the other side.
pub(super) struct Met {
    /// The point as the bodies are now, and as they were meshed.
    pub(super) sample: SurfacePoint,
    pub(super) undeformed: SurfacePoint,
    /// The nearest place on each face of the other side.
    pub(super) on: BTreeMap<u32, Found>,
}

/// A triangle of the master side.
struct Triangle {
    nodes: [usize; 6],
    x: [Vec3; 6],
    /// The face a place on it is told by.
    face: u32,
    /// How far through it a place may lie.
    through: f64,
    /// A box that holds every place that may count on it.
    low: Vec3,
    high: Vec3,
    /// Each of its normals is a sum of these with shares that are not
    /// negative (the Bernstein coefficients of its tangents' product).
    normals: [Vec3; 6],
}

impl Triangle {
    fn of(nodes: [usize; 6], x: [Vec3; 6], face: u32, through: f64, side: &Side) -> Self {
        let tangents = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]].map(|[s, t]| {
            let (_, d) = element::tri6_shape(s, t);
            let mut along = [[0.0; 3]; 2];
            for (x, [by_s, by_t]) in x.iter().zip(d) {
                along[0] = v3::add_scaled(along[0], *x, by_s);
                along[1] = v3::add_scaled(along[1], *x, by_t);
            }
            along
        });
        let product = |i: usize, j: usize| v3::cross(tangents[i][0], tangents[j][1]);
        let both = |i: usize, j: usize| v3::add(product(i, j), product(j, i));
        // The curved triangle lies among its corners and these.
        let bulge = |mid: usize, a: usize, b: usize| {
            let middle = v3::scale(v3::add(x[a], x[b]), 0.5);
            v3::sub(v3::scale(x[mid], 2.0), middle)
        };
        let around = [
            x[0],
            x[1],
            x[2],
            bulge(3, 0, 1),
            bulge(4, 1, 2),
            bulge(5, 2, 0),
        ];
        let reach = side.reach.max(through) * (1.0 + BESIDE) + 1e-6 * side.size;
        let (low, high) = contacts::bounds_of(&around, reach);
        Self {
            nodes,
            x,
            face,
            through,
            low,
            high,
            normals: [
                product(0, 0),
                product(1, 1),
                product(2, 2),
                both(0, 1),
                both(1, 2),
                both(2, 0),
            ],
        }
    }

    /// Whether a place may count on the triangle: near enough, and not turned
    /// the same way as all of it.
    fn may_meet(&self, place: &SurfacePoint) -> bool {
        let within = |k: usize| (self.low[k]..=self.high[k]).contains(&place.point[k]);
        (0..3).all(within)
            && self
                .normals
                .iter()
                .any(|normal| v3::dot(*normal, place.normal) < 0.0)
    }

    /// Where the place lies on the triangle, none when it does not count.
    fn meet(&self, place: &SurfacePoint, side: &Side) -> Option<Found> {
        let (weights, at, normal) = contacts::project_tri6(place.point, &self.x)?;
        let facing = -v3::dot(normal, place.normal);
        let counts = faces_it(facing, side.own);
        if counts <= 0.0 {
            return None;
        }
        let offset = v3::sub(place.point, at);
        let across = v3::dot(offset, normal);
        let beside = v3::norm(v3::add_scaled(offset, normal, -across));
        if across > side.reach
            || across < -self.through
            || beside > 1e-6 * side.size + BESIDE * across.abs()
        {
            return None;
        }
        Some(Found {
            counts: counts * near_it(across, side.reach),
            // Along the place's own normal, so that a wall beside it is not
            // taken for the face it lies on.
            away: across.abs() / facing,
            across,
            nodes: self.nodes,
            weights,
            normal,
            at,
        })
    }
}

/// Whether `place` lies behind the triangle `x`, by more than a trace and by at
/// most `through`: as drawn, a body's own material is between them there. A
/// strut cut off at a slant has such places at its thin edge, and nothing the
/// body does brings them together from outside.
fn is_behind(place: Vec3, x: &[Vec3; 6], through: f64, size: f64) -> bool {
    contacts::project_tri6(place, x).is_some_and(|(_, at, normal)| {
        let offset = v3::sub(place, at);
        let depth = -v3::dot(offset, normal);
        let beside = v3::norm(v3::add_scaled(offset, normal, depth));
        depth > TRACE * size && depth <= through && beside <= 1e-6 * size + BESIDE * depth
    })
}

/// A contact's master side, its triangles found by their place.
pub(super) struct OtherSide<'a> {
    mesh: &'a Mesh,
    side: &'a Side,
    /// The nodes' places now.
    now: &'a [Vec3],
    triangles: Vec<Triangle>,
    grid: Grid,
}

impl<'a> OtherSide<'a> {
    /// The master side of `side` with the nodes at `now`; `through` gives how
    /// far through each of its faces a place may lie.
    pub(super) fn of(mesh: &'a Mesh, side: &'a Side, now: &'a [Vec3], through: &[f64]) -> Self {
        let triangles: Vec<Triangle> = side
            .master
            .iter()
            .zip(through)
            .map(|(face, through)| {
                let nodes = mesh.face_nodes(face);
                let on = if side.own { 0 } else { face.face };
                Triangle::of(nodes, nodes.map(|i| now[i]), on, *through, side)
            })
            .collect();
        let boxes = triangles
            .iter()
            .map(|triangle| contacts::bounds_of(&triangle.x, side.reach));
        let size = contacts::mean_size(triangles.iter().map(|t| [t.x[0], t.x[1], t.x[2]]));
        let grid = Grid::new(boxes, size.max(side.reach));
        Self {
            mesh,
            side,
            now,
            triangles,
            grid,
        }
    }

    /// The points of each slave face that meet this side, in the faces' order.
    pub(super) fn met(&self) -> Vec<Vec<Met>> {
        let faces = self.side.slave.len();
        let workers = parallel::workers(faces, FACES_PER_THREAD);
        parallel::map(0..faces, workers, |face| self.met_by(face))
    }

    /// Whether the body itself is between the place and the triangle as drawn.
    fn is_own_material(&self, undeformed: &SurfacePoint, triangle: &Triangle) -> bool {
        let x = triangle.nodes.map(|i| self.mesh.nodes[i]);
        is_behind(undeformed.point, &x, triangle.through, self.side.size)
    }

    /// The points of the slave side's face number `index` that meet this side.
    fn met_by(&self, index: usize) -> Vec<Met> {
        let face = &self.side.slave[index];
        let nodes = self.mesh.face_nodes(face);
        let behind = &self.mesh.elements[face.element];
        let element: HashSet<usize> = if self.side.own {
            behind.nodes.into_iter().collect()
        } else {
            HashSet::new()
        };
        let x = nodes.map(|i| self.now[i]);
        let meshed = nodes.map(|i| self.mesh.nodes[i]);
        element::surface_points(&x)
            .zip(element::surface_points(&meshed))
            .filter_map(|(sample, undeformed)| {
                let mut on: BTreeMap<u32, Found> = BTreeMap::new();
                for &number in self.grid.near(sample.point) {
                    let triangle = &self.triangles[number];
                    if !triangle.may_meet(&sample)
                        || triangle.nodes.iter().any(|node| element.contains(node))
                    {
                        continue;
                    }
                    let Some(found) = triangle.meet(&sample, self.side) else {
                        continue;
                    };
                    let best = on.get(&triangle.face);
                    if best.is_none_or(|best| found.away < best.away)
                        && !(self.side.own && self.is_own_material(&undeformed, triangle))
                    {
                        on.insert(triangle.face, found);
                    }
                }
                (!on.is_empty()).then_some(Met {
                    sample,
                    undeformed,
                    on,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bulging triangle, its outside up.
    const BULGING: [Vec3; 6] = [
        [0.0, 0.0, 0.0],
        [1.0, 0.1, 0.05],
        [0.1, 0.9, -0.04],
        [0.5, 0.02, 0.18],
        [0.56, 0.5, 0.16],
        [0.04, 0.46, 0.13],
    ];

    /// No place that counts on a triangle is left out before it is looked
    /// for, and more than half of all are: else a lattice that touches itself
    /// takes minutes to pair.
    #[test]
    fn only_what_cannot_count_is_left_out() {
        for own in [true, false] {
            let side = Side {
                contact: 0,
                slave: Vec::new(),
                master: Vec::new(),
                own,
                reach: 0.6,
                size: 1.0,
                penalty: 1.0,
            };
            let triangle = Triangle::of([0, 1, 2, 3, 4, 5], BULGING, 0, 0.3, &side);
            let (mut looked_at, mut counted, mut all) = (0, 0, 0);
            for place in 0..12 * 12 * 12 {
                let step = |by: i32| f64::from(place / by % 12);
                let point = [
                    -1.0 + 0.25 * step(1),
                    -1.0 + 0.25 * step(12),
                    -1.2 + 0.2 * step(144),
                ];
                for turn in 0..27 {
                    let towards = |by: i32| f64::from(turn / by % 3 - 1);
                    let Some(normal) = v3::unit([towards(1), towards(3), towards(9)]) else {
                        continue;
                    };
                    let place = SurfacePoint {
                        point,
                        normal,
                        area: 1.0,
                        shape: [0.0; 6],
                    };
                    let counts = triangle.meet(&place, &side).is_some();
                    let may = triangle.may_meet(&place);
                    assert!(may || !counts, "{point:?} {normal:?}");
                    all += 1;
                    counted += usize::from(counts);
                    looked_at += usize::from(may);
                }
            }
            assert!(counted > 0, "no place counts");
            assert!(2 * looked_at < all, "{looked_at} of {all} looked at");
        }
    }

    /// As drawn, only a place a little inside the body has its material before
    /// the triangle: not one outside, on the surface, or beyond half the depth.
    #[test]
    fn a_bodys_own_material_is_told_from_a_wall_it_may_meet() {
        let (shape, _) = element::tri6_shape(0.3, 0.3);
        let mut at = [0.0; 3];
        for (x, share) in BULGING.iter().zip(shape) {
            at = v3::add_scaled(at, *x, share);
        }
        let (_, _, normal) = contacts::project_tri6(at, &BULGING).expect("a triangle");
        for (depth, behind) in [(0.1, true), (0.0, false), (-0.1, false), (0.4, false)] {
            let place = v3::add_scaled(at, normal, -depth);
            assert_eq!(is_behind(place, &BULGING, 0.3, 1.0), behind, "{depth}");
        }
    }
}
