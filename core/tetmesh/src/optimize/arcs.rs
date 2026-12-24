// SPDX-License-Identifier: MIT
//! The nodes on a curve between two faces that touch along it
//! (mitcad#5949).
//!
//! A node on the curve between two faces moves along it, the curve's
//! direction taken from the two surfaces' normals ([`super::curve_freedom`]).
//! Where the surfaces touch, a fillet's edge or a sphere divided in two, the
//! normals are the same and give none, so such nodes never moved. The worst
//! element of a body of the comparison (0.028 against the reference's 0.039)
//! lay at a corner of 2.24° between two such curves: on one the first node
//! was 0.184 mm from the corner, on the other 0.367 mm, and no place of the
//! element's inner node gives a triangle like that more than 0.029.
//!
//! Such a curve is a line or a circle for the surfaces a body has exactly
//! (planes, cylinders, cones, spheres and tori), so the node and its two
//! neighbours on it give it whole ([`Arc`]). A place on it is then put onto
//! both surfaces, and not used when that takes it away from the arc: the
//! curve is another one there.
//!
//! Only the worst elements' own moves and the collapses move these nodes
//! ([`free`]). The smoothing leaves them, as every fillet has its edges full
//! of them.

use mitcad_vec3::{self as v3, Vec3};

use super::{Freedom, Shape, on_curve};
use crate::hash::IdMap;
use crate::volume::VolumeMesh;

/// The neighbours of a node on an arc lie at least this far round it from
/// each other (the cosine of 120°): a curve that turns more there has a kink
/// or is known by too few nodes.
const WIDEST: f64 = -0.5;

/// Three points are on a line when the middle one is off it by less than
/// this times the ends' distance.
const LEVEL: f64 = 1e-7;

/// A place on the arc is on the curve when both surfaces are within this of
/// it, times the length of the edges there.
const NEAR: f64 = 1e-2;

/// The line or the circle through a node and its two neighbours on a curve.
#[derive(Clone, Copy, Debug)]
pub(super) struct Arc {
    ends: [Vec3; 2],
    middle: Vec3,
}

impl Arc {
    /// Through `middle`, between `a` and `b`; none where they turn too much.
    pub(super) fn through(a: Vec3, middle: Vec3, b: Vec3) -> Option<Self> {
        let to_a = v3::unit(v3::sub(a, middle))?;
        let to_b = v3::unit(v3::sub(b, middle))?;
        (v3::dot(to_a, to_b) <= WIDEST).then_some(Self {
            ends: [a, b],
            middle,
        })
    }

    /// From one end to the other.
    fn along(&self) -> Option<Vec3> {
        v3::unit(v3::sub(self.ends[1], self.ends[0]))
    }

    /// The circle's centre, its axis and its radius; none for a line.
    fn circle(&self) -> Option<(Vec3, Vec3, f64)> {
        let [a, b] = self.ends;
        let (u, w) = (v3::sub(self.middle, a), v3::sub(b, a));
        let n = v3::cross(u, w);
        let (uu, ww, nn) = (v3::dot(u, u), v3::dot(w, w), v3::dot(n, n));
        // The middle's distance from the line is |n| / |w|.
        if nn.is_nan() || nn.sqrt() <= LEVEL * ww {
            return None;
        }
        let to_centre = v3::combine(
            v3::cross(n, u),
            ww / (2.0 * nn),
            v3::cross(w, n),
            uu / (2.0 * nn),
        );
        Some((v3::add(a, to_centre), v3::unit(n)?, v3::norm(to_centre)))
    }

    /// The direction of the arc at its point `p`.
    pub(super) fn tangent(&self, p: Vec3) -> Option<Vec3> {
        match self.circle() {
            Some((centre, axis, _)) => v3::unit(v3::cross(axis, v3::sub(p, centre))),
            None => self.along(),
        }
    }

    /// The point of the whole line or circle next to `q`.
    pub(super) fn nearest(&self, q: Vec3) -> Option<Vec3> {
        match self.circle() {
            Some((centre, axis, radius)) => {
                let d = v3::sub(q, centre);
                let in_plane = v3::add_scaled(d, axis, -v3::dot(d, axis));
                Some(v3::add_scaled(centre, v3::unit(in_plane)?, radius))
            }
            None => {
                let (a, d) = (self.ends[0], self.along()?);
                Some(v3::add_scaled(a, d, v3::dot(v3::sub(q, a), d)))
            }
        }
    }

    /// Where the ends and `q` lie along the arc's chord from `at`: the lower
    /// end, the upper one and `q`.
    pub(super) fn spans(&self, at: Vec3, q: Vec3) -> Option<(f64, f64, f64)> {
        let d = self.along()?;
        let t = |p: Vec3| v3::dot(v3::sub(p, at), d);
        Some((t(self.ends[0]), t(self.ends[1]), t(q)))
    }

    /// The place on both surfaces next to `q`, `length` the size of the
    /// edges there: the arc's, put onto them; none where they are not on the
    /// arc.
    pub(super) fn put(
        &self,
        shape: &Shape,
        (f, g): (u32, u32),
        length: f64,
        q: Vec3,
    ) -> Option<Vec3> {
        let surface = |f: u32| shape.surfaces.get(f as usize).copied().flatten();
        let on_arc = self.nearest(q)?;
        let place = on_curve(&surface(f)?, &surface(g)?, on_arc, length)?;
        (v3::distance(place, on_arc) <= NEAR * length).then_some(place)
    }
}

/// A node's neighbours along the edges between two faces, each with the faces.
type Beside = Vec<(usize, (u32, u32))>;

/// Gives each fixed node on the curve between two faces with exact surfaces
/// its [`Arc`]: one with two neighbours along edges between the same two
/// faces and with no edge between others.
pub(super) fn free(mesh: &VolumeMesh, shape: &Shape, freedom: &mut [Freedom]) {
    let exact = |f: u32| shape.surfaces.get(f as usize).is_some_and(Option::is_some);
    let mut beside: IdMap<usize, Beside> = IdMap::default();
    for (&(a, b), &(f, g)) in &shape.edge_face {
        if f == g {
            continue;
        }
        for (n, other) in [(a, b), (b, a)] {
            if matches!(freedom[n], Freedom::Fixed) {
                beside.entry(n).or_default().push((other, (f, g)));
            }
        }
    }
    for (n, list) in beside {
        let [(a, faces), (b, other)] = list[..] else {
            continue;
        };
        if faces != other || !exact(faces.0) || !exact(faces.1) {
            continue;
        }
        // By their numbers, so that the arc runs the same way on every run.
        let (pa, pb) = (mesh.nodes[a.min(b)], mesh.nodes[a.max(b)]);
        if let Some(arc) = Arc::through(pa, mesh.nodes[n], pb) {
            freedom[n] = Freedom::Arc(faces.0, faces.1, arc);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use mitcad_fea::mesh::TET10_FACES;

    use super::super::boundary::{Aim, LIFT_PASSES, lift};
    use super::super::quiet::Quiet;
    use super::super::{Care, Run, corners4, free_moves, key3, measures, valid};
    use super::*;
    use crate::chords::tests::tet10;
    use crate::surface::FaceSurface;
    use crate::volume::MeshControl;

    /// The angle between the two curves at the tip.
    const TIP: f64 = 2.24;

    /// The point of the unit sphere `s` from its top, `q` round its axis.
    fn on(s: f64, q: f64) -> Vec3 {
        [s.sin() * q.cos(), s.sin() * q.sin(), s.cos()]
    }

    /// The tip of the comparison's body on a sphere of 1 mm: node 0 the
    /// tip, 1 at 0.184 and 2 at `next` along one great circle, 3 at 0.367
    /// along another at 2.24° to it, 4 on the circle's other side and 5
    /// above the sphere, joined to them all. Faces 0 (between the circles)
    /// and 1 are the same sphere, the outer sides faces of no surface known.
    pub(in super::super) fn tip(
        next: f64,
        beside: Vec3,
        above: Vec3,
    ) -> (VolumeMesh, Vec<FaceSurface>) {
        let corners = [
            on(0.0, 0.0),
            on(0.184, 0.0),
            on(next, 0.0),
            on(0.367, TIP.to_radians()),
            beside,
            above,
        ];
        let elements = [[0, 1, 3, 5], [1, 2, 3, 5], [0, 1, 4, 5], [1, 2, 4, 5]];
        let mut mesh = tet10(&corners, &elements, &|c| {
            let has = |n: usize| c.contains(&n);
            match (has(5), has(1)) {
                (false, _) => Some(u32::from(has(4))),
                (true, true) => None,
                (true, false) => Some(2 + 2 * u32::from(has(4)) + u32::from(has(2))),
            }
        });
        mesh.size = 1.0;
        let sphere = FaceSurface::Sphere {
            center: [0.0; 3],
            radius: 1.0,
        };
        let mut surfaces = vec![sphere; 2];
        surfaces.extend(vec![FaceSurface::Other; 4]);
        (mesh, surfaces)
    }

    /// The tip's node on the curve between the two halves of the sphere: no
    /// direction by their normals, fixed; along the curve's arc it is
    /// lifted, from 0.0054 to where an element beside it reaches 0.3 (its
    /// worst 0.071 there), still on the great circle.
    #[test]
    fn a_node_between_two_faces_that_touch_is_lifted_along_their_curve() {
        let (mut mesh, surfaces) = tip(0.52, on(0.45, -0.9), [0.3, 0.03, 1.25]);
        let shape = Shape::new(&mesh, &surfaces, None);
        let mut freedom = free_moves(&mesh, &surfaces, &shape);
        assert!(matches!(freedom[1], Freedom::Fixed));
        free(&mesh, &shape, &mut freedom);
        for (n, freedom) in freedom.iter().enumerate().take(6) {
            let on_arc = matches!(freedom, Freedom::Arc(0, 1, _));
            assert_eq!(on_arc, n == 1, "{n}: {freedom:?}");
        }
        let before = measures(&mesh).low.ratio;
        assert!((before - 0.0054).abs() < 1e-3, "{before}");

        let control = MeshControl::new();
        let run = Run {
            surfaces: &surfaces,
            reference: None,
            control: &control,
            care: Care::Usual,
        };
        let moves = lift(
            &mut mesh,
            &run,
            Aim::Ratio,
            LIFT_PASSES,
            &mut Quiet::default(),
        );
        assert!(moves.is_ok_and(|n| n > 0));
        let after = measures(&mesh);
        assert!(after.low.ratio > 0.05, "{after:?}");
        assert_eq!(after.poor, 2);
        let p = mesh.nodes[1];
        assert!(
            p[1].abs() < 1e-9 && (v3::norm(p) - 1.0).abs() < 1e-9,
            "{p:?}"
        );
        assert!(p[0] > 0.184f64.sin() && p[0] < 0.52f64.sin(), "{p:?}");
        assert!((0..4).all(|e| valid(&mesh, e)));
    }

    /// Every side of the tip's mesh is one of its boundary's triangles or
    /// two elements': the case is a whole body.
    #[test]
    fn the_tips_mesh_is_closed() {
        let (mesh, _) = tip(0.52, on(0.45, -0.9), [0.3, 0.03, 1.25]);
        let mut sides: Vec<[usize; 3]> = mesh
            .elements
            .iter()
            .flat_map(|e| {
                let c = corners4(e);
                TET10_FACES.map(|face| key3([0, 1, 2].map(|k| c[face[k]])))
            })
            .collect();
        sides.sort_unstable();
        let alone = sides.chunk_by(|a, b| a == b).filter(|run| run.len() == 1);
        assert_eq!(alone.count(), mesh.boundary.len());
        assert_eq!(mesh.boundary.len(), 8);
    }

    /// The circle of 10 mm round (1, 2, 3) through three of its points, and
    /// a line; a turn of 90° is no arc.
    #[test]
    fn three_points_give_their_circle_or_their_line() {
        let at = |degrees: f64| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            [1.0 + 10.0 * cos, 2.0, 3.0 + 10.0 * sin]
        };
        let near = |p: Option<Vec3>, q: Vec3| p.is_some_and(|p| v3::distance(p, q) < 1e-9);
        let arc = Arc::through(at(0.0), at(10.0), at(35.0)).expect("an arc");
        let outside = [1.0 + 11.0 * 0.5f64.sqrt(), 2.7, 3.0 + 11.0 * 0.5f64.sqrt()];
        assert!(near(arc.nearest(outside), at(45.0)));
        let tangent = arc.tangent(at(0.0)).expect("a direction");
        assert!((tangent[2].abs() - 1.0).abs() < 1e-9, "{tangent:?}");

        let line = Arc::through([0.0; 3], [1.0, 1.0, 0.0], [3.0, 3.0, 0.0]).expect("a line");
        assert!(near(line.nearest([2.0, 0.0, 5.0]), [1.0, 1.0, 0.0]));
        assert!(Arc::through([1.0, 0.0, 0.0], [0.0; 3], [0.0, 1.0, 0.0]).is_none());
    }
}
