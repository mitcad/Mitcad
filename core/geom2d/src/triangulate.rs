// SPDX-License-Identifier: MIT
//! Polygons cut into triangles by ear clipping (mitcad#6466; moved here
//! from the IFC reader): the one copy the file readers and the drafting's
//! clip boundaries share.
//!
//! - [`triangulate`] cuts a planar polygon in space, with holes.
//! - [`Plane`] is the plane of such a polygon, with coordinates in it.
//! - [`clip_ears`] cuts a ring in the plane and says what could not be cut.
//! - [`is_convex`] tells whether a ring needs no cutting at all: a fan from
//!   any corner covers it.

use mitcad_vec3::Vec3;

use crate::geometry::{P2, cross, dist, dot, norm, sub};

/// The sine of the turn below which two sides run straight on.
const STRAIGHT: f64 = 1e-12;

/// How near a point is taken to lie on a side, or at a corner, as a part
/// of the ring's extent: above the rounding of a tilted plane's
/// coordinates, so that a corner on the line between two others is
/// neither cut off nor cut past.
const TOUCHING: f64 = 1e-9;

/// The plane of a polygon in space: a point of it and two unit directions
/// at right angles, about which the polygon runs counter-clockwise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    origin: Vec3,
    x: Vec3,
    y: Vec3,
}

impl Plane {
    /// The plane of a polygon by its corners (Newell's method: the mean
    /// plane when they are not quite in one). None without an area.
    pub fn of(ring: &[Vec3]) -> Option<Plane> {
        use mitcad_vec3::{cross, dot, scale, sub, unit};
        let origin = *ring.first()?;
        let mut normal = [0.0; 3];
        for (k, &p) in ring.iter().enumerate() {
            let (a, b) = (sub(p, origin), sub(ring[(k + 1) % ring.len()], origin));
            normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
            normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
            normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let z = unit(normal)?;
        let along = |v: Vec3| unit(sub(v, scale(z, dot(v, z))));
        let x = along([1.0, 0.0, 0.0]).or_else(|| along([0.0, 1.0, 0.0]))?;
        Some(Plane {
            origin,
            x,
            y: cross(z, x),
        })
    }

    /// A point's coordinates in the plane.
    pub fn flat(&self, p: Vec3) -> P2 {
        let d = mitcad_vec3::sub(p, self.origin);
        [mitcad_vec3::dot(d, self.x), mitcad_vec3::dot(d, self.y)]
    }
}

/// Whether a ring is convex: its turns all one way, and no side back over
/// the one before. Repeated points and points along a side do not matter.
pub fn is_convex(ring: &[P2]) -> bool {
    let n = ring.len();
    let sides: Vec<P2> = (0..n)
        .map(|i| sub(ring[(i + 1) % n], ring[i]))
        .filter(|s| *s != [0.0, 0.0])
        .collect();
    let mut sign = 0.0_f64;
    for (i, &u) in sides.iter().enumerate() {
        let v = sides[(i + 1) % sides.len()];
        let turn = cross(u, v);
        if turn.abs() <= STRAIGHT * norm(u) * norm(v) {
            if dot(u, v) < 0.0 {
                return false;
            }
            continue;
        }
        if sign == 0.0 {
            sign = turn.signum();
        } else if turn.signum() != sign {
            return false;
        }
    }
    true
}

/// A ring cut by [`clip_ears`], as indices into its points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ears {
    pub triangles: Vec<[usize; 3]>,
    /// What is left where no ear is: the ring crosses itself, or the rest
    /// of it has no area. Empty when the triangles cover the ring.
    pub rest: Vec<usize>,
}

/// Cuts a counter-clockwise ring into triangles by ear clipping. The ring
/// may repeat a point (a hole joined to it by a side there and back).
pub fn clip_ears(ring: &[P2]) -> Ears {
    clip_ears_of(ring, (0..ring.len()).collect())
}

/// [`clip_ears`] of the ring of some of the points, in the order given.
fn clip_ears_of(points: &[P2], mut ring: Vec<usize>) -> Ears {
    let extent = |axis: usize| {
        let (lo, hi) = ring
            .iter()
            .map(|&i| points[i][axis])
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            });
        hi - lo
    };
    let near = TOUCHING * extent(0).max(extent(1));
    let mut triangles = Vec::with_capacity(ring.len().saturating_sub(2));
    while ring.len() > 3 {
        let m = ring.len();
        let ear = (0..m).find(|&k| {
            let (a, b, c) = (
                points[ring[(k + m - 1) % m]],
                points[ring[k]],
                points[ring[(k + 1) % m]],
            );
            // Straight on, or an inward corner.
            if side(a, b, c) <= near * dist(a, c) {
                return false;
            }
            !ring.iter().any(|&i| {
                let q = points[i];
                [a, b, c].iter().all(|&p| dist(p, q) > near) && in_triangle(q, a, b, c, near)
            })
        });
        let Some(k) = ear else {
            return Ears {
                triangles,
                rest: ring,
            };
        };
        triangles.push([ring[(k + m - 1) % m], ring[k], ring[(k + 1) % m]]);
        ring.remove(k);
    }
    if let [a, b, c] = ring[..] {
        triangles.push([a, b, c]);
    }
    Ears {
        triangles,
        rest: Vec::new(),
    }
}

/// Triangles of a planar polygon with holes (indices into `points`), by
/// ear clipping in the polygon's plane after joining the holes to the outer
/// loop. They run round as the outer loop does. Degenerate polygons give
/// what can be clipped.
pub fn triangulate(points: &[Vec3], outer: &[u32], holes: &[Vec<u32>]) -> Vec<[u32; 3]> {
    if outer.len() < 3 {
        return Vec::new();
    }
    if outer.len() == 3 && holes.is_empty() {
        return vec![[outer[0], outer[1], outer[2]]];
    }
    let p = |i: u32| points[i as usize];
    let corners: Vec<Vec3> = outer.iter().map(|&i| p(i)).collect();
    let Some(plane) = Plane::of(&corners) else {
        return Vec::new();
    };
    // The corners of all the loops, in the plane: `ids` are theirs in
    // `points`, the rings below index `flat`.
    let mut ids: Vec<u32> = outer.to_vec();
    let mut loops: Vec<Vec<usize>> = Vec::new();
    for hole in holes.iter().filter(|h| h.len() >= 3) {
        loops.push((ids.len()..ids.len() + hole.len()).collect());
        ids.extend_from_slice(hole);
    }
    let flat: Vec<P2> = ids.iter().map(|&i| plane.flat(p(i))).collect();
    let ring = join_holes(&flat, (0..outer.len()).collect(), loops);
    let ears = clip_ears_of(&flat, ring);
    let mut out: Vec<[u32; 3]> = ears.triangles.iter().map(|t| t.map(|i| ids[i])).collect();
    // Nothing convex is left (collinear or tangled points): a fan.
    if let [first, others @ ..] = &ears.rest[..] {
        out.extend(
            others
                .windows(2)
                .map(|w| [ids[*first], ids[w[0]], ids[w[1]]]),
        );
    }
    out
}

/// The counter-clockwise `ring` with the holes joined to it: each at its
/// rightmost point to the nearest visible corner, by a side there and back.
fn join_holes(flat: &[P2], mut ring: Vec<usize>, mut holes: Vec<Vec<usize>>) -> Vec<usize> {
    let area = |ring: &[usize]| -> f64 {
        (0..ring.len())
            .map(|k| cross(flat[ring[k]], flat[ring[(k + 1) % ring.len()]]))
            .sum::<f64>()
    };
    let right = |ring: &[usize]| {
        ring.iter()
            .map(|&i| flat[i][0])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    for hole in &mut holes {
        if area(hole) > 0.0 {
            hole.reverse();
        }
    }
    holes.sort_by(|a, b| right(b).total_cmp(&right(a)));
    for hole in holes {
        let Some((hk, hp)) = hole
            .iter()
            .enumerate()
            .map(|(k, &i)| (k, flat[i]))
            .max_by(|a, b| a.1[0].total_cmp(&b.1[0]))
        else {
            continue;
        };
        // The ring's corner nearest to the hole's point whose join crosses
        // no side of the ring.
        let hidden = |q: P2| {
            (0..ring.len())
                .any(|k| segments_cross(hp, q, flat[ring[k]], flat[ring[(k + 1) % ring.len()]]))
        };
        let mut best: Option<(usize, f64)> = None;
        for (k, &i) in ring.iter().enumerate() {
            let q = flat[i];
            let d = (q[0] - hp[0]).hypot(q[1] - hp[1]);
            if best.is_some_and(|(_, bd)| bd <= d) {
                continue;
            }
            if !hidden(q) {
                best = Some((k, d));
            }
        }
        let Some((rk, _)) = best else {
            continue;
        };
        let mut joined = Vec::with_capacity(ring.len() + hole.len() + 2);
        joined.extend_from_slice(&ring[..=rk]);
        joined.extend((0..=hole.len()).map(|j| hole[(hk + j) % hole.len()]));
        joined.extend_from_slice(&ring[rk..]);
        ring = joined;
    }
    ring
}

/// Twice the signed area of a triangle: positive counter-clockwise.
fn side(p: P2, q: P2, r: P2) -> f64 {
    (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
}

/// Whether a point is in a counter-clockwise triangle or on its sides,
/// within `near` of them.
fn in_triangle(p: P2, a: P2, b: P2, c: P2, near: f64) -> bool {
    [(a, b), (b, c), (c, a)]
        .iter()
        .all(|&(q, r)| side(q, r, p) >= -near * dist(q, r))
}

/// Whether two segments cross. Proper crossings only: shared end points do
/// not count.
fn segments_cross(a: P2, b: P2, c: P2, d: P2) -> bool {
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An L of area 3, counter-clockwise.
    const L: [P2; 6] = [
        [0.0, 0.0],
        [2.0, 0.0],
        [2.0, 1.0],
        [1.0, 1.0],
        [1.0, 2.0],
        [0.0, 2.0],
    ];

    /// The vector areas of the triangles.
    fn areas(points: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vec3> {
        triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| points[i as usize]);
                let n = mitcad_vec3::cross(mitcad_vec3::sub(b, a), mitcad_vec3::sub(c, a));
                mitcad_vec3::scale(n, 0.5)
            })
            .collect()
    }

    #[test]
    fn a_polygon_with_a_hole_is_cut_round_it() {
        let points = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [4.0, 4.0, 0.0],
            [6.0, 4.0, 0.0],
            [6.0, 6.0, 0.0],
            [4.0, 6.0, 0.0],
        ];
        let triangles = triangulate(&points, &[0, 1, 2, 3], &[vec![4, 5, 6, 7]]);
        let areas = areas(&points, &triangles);
        assert!(areas.iter().all(|a| a[2] > 0.0), "{triangles:?}");
        let area: f64 = areas.iter().map(|a| a[2]).sum();
        assert!((area - 96.0).abs() < 1e-9, "{area}");
    }

    #[test]
    fn an_l_is_cut_from_every_corner_either_way_round_on_a_tilted_plane() {
        // (u, v) on the plane of the directions (0.6, 0, 0.8) and y, far
        // from the origin.
        let points = L.map(|[u, v]| [5000.0 + 0.6 * u, v - 300.0, 0.8 * u]);
        let normal = [-0.8, 0.0, 0.6];
        for start in 0..6 {
            for back in [false, true] {
                let mut ring: Vec<u32> = (0..6).map(|k| (start + k) % 6).collect();
                if back {
                    ring.reverse();
                }
                let triangles = triangulate(&points, &ring, &[]);
                assert_eq!(triangles.len(), 4, "{ring:?}");
                // Every triangle runs round as the ring, so that none lies
                // over another one when the areas add up to the L's.
                let way = if back { -1.0 } else { 1.0 };
                let along: Vec<f64> = areas(&points, &triangles)
                    .iter()
                    .map(|a| mitcad_vec3::dot(*a, normal) * way)
                    .collect();
                assert!(along.iter().all(|a| *a > 0.1), "{ring:?}: {along:?}");
                let area: f64 = along.iter().sum();
                assert!((area - 3.0).abs() < 1e-9, "{ring:?}: {area}");
            }
        }
    }

    #[test]
    fn convex_rings_are_told_from_others() {
        let square = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        assert!(is_convex(&square));
        let mut back = square;
        back.reverse();
        assert!(is_convex(&back));
        // A point along a side and a repeated one.
        assert!(is_convex(&[
            [0.0, 0.0],
            [1.0, 0.0],
            [2.0, 0.0],
            [2.0, 0.0],
            [2.0, 2.0],
        ]));
        assert!(!is_convex(&L));
        // The inward corner given twice.
        let mut twice = L.to_vec();
        twice.insert(3, L[3]);
        assert!(!is_convex(&twice));
        // A side back over the one before.
        assert!(!is_convex(&[
            [0.0, 0.0],
            [3.0, 0.0],
            [2.0, 0.0],
            [2.0, 2.0],
        ]));
    }

    #[test]
    fn a_ring_without_an_ear_is_left_as_the_rest() {
        assert!(clip_ears(&L).rest.is_empty());
        // Four corners along a line: nothing to cut.
        let line = [[0.0, 0.0], [1.0, 0.0], [3.0, 0.0], [2.0, 0.0]];
        let ears = clip_ears(&line);
        assert!(ears.triangles.is_empty());
        assert_eq!(ears.rest, [0, 1, 2, 3]);
    }
}
