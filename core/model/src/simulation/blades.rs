// SPDX-License-Identifier: MIT
//! What a propeller study reads its blades from (mitcad#6074): the bodies'
//! triangulations joined, and the lines they may turn about. The reading
//! itself is `mitcad_propeller::reader`'s. A fan study takes one body out of
//! them again ([`BladeSurface::split`], mitcad#8138).

use std::ops::Range;

use mitcad_propeller::Axis;
use mitcad_tetmesh::Triangulation;
use mitcad_vec3::{self as v3, Vec3};

use crate::datum::SurfaceGeometry;
use crate::point_cloud_tools::symmetric_eigen;

/// The bodies are triangulated to within this share of their box's
/// diagonal: a twist read to 0.1° and the outlines' thin edges need it.
pub const DEVIATION_SHARE: f64 = 5e-5;
/// The largest angle between neighboring triangles, in radians.
pub const ANGLE: f64 = 0.175;
/// The most lines tried.
const MOST_AXES: usize = 12;

/// The bodies' surfaces where the design places them (mm).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BladeSurface {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    /// The lines they may turn about, the likeliest first.
    pub axes: Vec<Axis>,
    /// The bodies, in their order.
    pub parts: Vec<BodyPart>,
}

/// One body of a [`BladeSurface`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyPart {
    points: Range<usize>,
    triangles: Range<usize>,
    faces: Vec<SurfaceGeometry>,
    /// The diagonal of its box, mm.
    pub size: f64,
}

impl BladeSurface {
    /// The surface of the bodies, whose faces' geometries are `faces` (none
    /// for a mesh body). Each body is seen from outside, whatever way it
    /// lists its triangles: joined with others, one listed inside out would
    /// count as a hole (mitcad#6634).
    pub fn of(bodies: &[Triangulation], faces: &[SurfaceGeometry]) -> Self {
        let mut points = Vec::new();
        let mut triangles = Vec::new();
        let mut parts = Vec::with_capacity(bodies.len());
        for body in bodies {
            let first = points.len() as u32;
            let (low, high) = body.points.iter().fold(
                ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
                |(low, high), p| {
                    (
                        [0, 1, 2].map(|k| f64::min(low[k], p[k])),
                        [0, 1, 2].map(|k| f64::max(high[k], p[k])),
                    )
                },
            );
            parts.push(BodyPart {
                points: points.len()..points.len() + body.points.len(),
                triangles: triangles.len()..triangles.len() + body.triangles.len(),
                faces: Vec::new(),
                size: v3::distance(low, high),
            });
            points.extend_from_slice(&body.points);
            let corner = |i: u32| v3::sub(body.points[i as usize], body.points[0]);
            let inside_out = body
                .triangles
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(corner);
                    v3::dot(a, v3::cross(b, c))
                })
                .sum::<f64>()
                < 0.0;
            triangles.extend(body.triangles.iter().map(|t| {
                let [a, b, c] = t.map(|i| i + first);
                if inside_out { [a, c, b] } else { [a, b, c] }
            }));
        }
        let axes = likely_axes(&points, &triangles, faces);
        Self {
            points,
            triangles,
            axes,
            parts,
        }
    }

    /// The same with each body's own faces, so that one of them can be taken
    /// out ([`Self::split`]).
    pub fn of_each(bodies: &[Triangulation], faces: Vec<Vec<SurfaceGeometry>>) -> Self {
        let mut surface = Self::of(bodies, &faces.concat());
        for (part, faces) in surface.parts.iter_mut().zip(faces) {
            part.faces = faces;
        }
        surface
    }

    /// The body `index` with the lines it may turn about, and all the others.
    pub fn split(&self, index: usize) -> (Self, Self) {
        let mut one = Self::default();
        let mut others = Self::default();
        for (i, part) in self.parts.iter().enumerate() {
            let into = if i == index { &mut one } else { &mut others };
            let shift = |corner: u32| corner - part.points.start as u32 + into.points.len() as u32;
            let turned: Vec<[u32; 3]> = self.triangles[part.triangles.clone()]
                .iter()
                .map(|t| t.map(shift))
                .collect();
            into.triangles.extend(turned);
            into.points
                .extend_from_slice(&self.points[part.points.clone()]);
        }
        if let Some(part) = self.parts.get(index) {
            one.axes = likely_axes(&one.points, &one.triangles, &part.faces);
        }
        (one, others)
    }
}

/// The volume, its center and its second moments about the center.
struct Volume {
    center: Vec3,
    second: [[f64; 3]; 3],
    size: f64,
}

fn volume(points: &[Vec3], triangles: &[[u32; 3]]) -> Option<Volume> {
    let first = *points.first()?;
    let (mut low, mut high) = (first, first);
    for p in points {
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    // Tetrahedra from one point: ∫ x xᵀ dV = V/20 (Σ pᵢ pᵢᵀ + s sᵀ) with
    // s the sum of the corners, one of which is the origin here.
    let (mut volume, mut moment, mut second) = (0.0, [0.0; 3], [[0.0; 3]; 3]);
    for t in triangles {
        let corners = t.map(|i| v3::sub(points[i as usize], first));
        let [a, b, c] = corners;
        let v = v3::dot(a, v3::cross(b, c)) / 6.0;
        let sum = v3::add(v3::add(a, b), c);
        volume += v;
        moment = v3::add_scaled(moment, sum, v / 4.0);
        for i in 0..3 {
            for j in 0..3 {
                let own: f64 = corners.iter().map(|p| p[i] * p[j]).sum();
                second[i][j] += v / 20.0 * (own + sum[i] * sum[j]);
            }
        }
    }
    let size = v3::distance(low, high);
    if volume.abs() <= 1e-12 * size.powi(3) {
        return None;
    }
    let middle = v3::scale(moment, 1.0 / volume);
    for i in 0..3 {
        for j in 0..3 {
            second[i][j] = second[i][j] / volume - middle[i] * middle[j];
        }
    }
    Some(Volume {
        center: v3::add(first, middle),
        second,
        size,
    })
}

/// The lines the bodies may turn about: the axes of their round faces,
/// those through the center of volume first (a propeller is balanced), the
/// ones more faces share before the others; then the principal axes of
/// their volume, the only ones of a mesh body. Blades alike and evenly
/// spaced put the axis they turn about among those.
fn likely_axes(points: &[Vec3], triangles: &[[u32; 3]], faces: &[SurfaceGeometry]) -> Vec<Axis> {
    let Some(volume) = volume(points, triangles) else {
        return Vec::new();
    };
    let off = |p: Vec3, axis: &Axis| {
        v3::norm(v3::cross(v3::sub(p, axis.origin), axis.direction)) / volume.size
    };
    let same = |a: &Axis, b: &Axis| {
        v3::norm(v3::cross(a.direction, b.direction)) < 1e-4 && off(a.origin, b) < 1e-4
    };
    let mut found: Vec<(Axis, usize)> = Vec::new();
    for face in faces {
        let (origin, direction) = match face {
            SurfaceGeometry::Cylinder { origin, axis, .. }
            | SurfaceGeometry::Cone { origin, axis, .. } => (*origin, *axis),
            SurfaceGeometry::Torus { center, axis, .. } => (*center, *axis),
            _ => continue,
        };
        let Some(direction) = v3::unit(direction) else {
            continue;
        };
        let axis = Axis { origin, direction };
        match found.iter_mut().find(|(known, _)| same(&axis, known)) {
            Some((_, count)) => *count += 1,
            None => found.push((axis, 1)),
        }
    }
    let central = |axis: &Axis| off(volume.center, axis) < 5e-3;
    // Stable: the faces' order decides between equals.
    found.sort_by_key(|(axis, count)| (!central(axis), std::cmp::Reverse(*count)));
    found.truncate(MOST_AXES);
    let mut axes: Vec<Axis> = found.into_iter().map(|(axis, _)| axis).collect();
    // By rising spread along them: a flat body turns about the first.
    let (_, vectors) = symmetric_eigen(volume.second);
    for k in 0..3 {
        let axis = Axis {
            origin: volume.center,
            direction: vectors.map(|row| row[k]),
        };
        if !axes.iter().any(|known| {
            v3::norm(v3::cross(axis.direction, known.direction)) < 1e-4 && central(known)
        }) {
            axes.push(axis);
        }
    }
    axes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box about `center`.
    fn block(center: Vec3, half: Vec3) -> Triangulation {
        let points: Vec<Vec3> = (0..8)
            .map(|i| {
                [0, 1, 2]
                    .map(|k: usize| center[k] + if i >> k & 1 == 0 { -half[k] } else { half[k] })
            })
            .collect();
        let quads: [[u32; 4]; 6] = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let triangles: Vec<[u32; 3]> = quads
            .iter()
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .collect();
        Triangulation {
            faces: vec![0; triangles.len()],
            points,
            triangles,
        }
    }

    fn cylinder(origin: Vec3, axis: Vec3) -> SurfaceGeometry {
        SurfaceGeometry::Cylinder {
            origin,
            axis,
            radius: 3.0,
        }
    }

    #[test]
    fn the_round_faces_through_the_center_come_first() {
        let bodies = [block([10.0, 20.0, 5.0], [50.0, 8.0, 3.0])];
        let up = [0.0, 0.0, 1.0];
        let faces = [
            // A blade's edge: shared by three faces, beside the center.
            cylinder([40.0, 20.0, 0.0], up),
            cylinder([40.0, 20.0, 1.0], up),
            cylinder([40.0, 20.0, 2.0], up),
            // The bore and the hub.
            cylinder([10.0, 20.0, 0.0], up),
            cylinder([10.0, 20.0, 5.0], [0.0, 0.0, -1.0]),
        ];
        let axes = BladeSurface::of(&bodies, &faces).axes;
        assert_eq!(axes[0].origin, [10.0, 20.0, 0.0]);
        assert_eq!(axes[1].origin, [40.0, 20.0, 0.0]);
        // The volume's own: across the blades and along them; the bore's is
        // there already.
        assert_eq!(axes.len(), 4);
    }

    /// Without round faces the flat way of the volume comes first, turned
    /// as the body is.
    #[test]
    fn a_mesh_body_has_its_volumes_axes() {
        let (s, c) = 0.3f64.sin_cos();
        let mut body = block([0.0; 3], [50.0, 8.0, 3.0]);
        for p in &mut body.points {
            *p = [p[0] + 7.0, c * p[1] - s * p[2], s * p[1] + c * p[2]];
        }
        let axes = BladeSurface::of(&[body], &[]).axes;
        assert_eq!(axes.len(), 3);
        assert!(v3::distance(axes[0].origin, [7.0, 0.0, 0.0]) < 1e-9);
        let along = v3::dot(axes[0].direction, [0.0, -s, c]);
        assert!((along.abs() - 1.0).abs() < 1e-9, "{axes:?}");
    }

    /// One body taken out has its own points, triangles and axes, whichever
    /// stand before it (mitcad#8138).
    #[test]
    fn a_body_is_taken_out_of_the_others() {
        let bodies = [
            block([0.0; 3], [1.0; 3]),
            block([50.0, 0.0, 0.0], [9.0, 9.0, 2.0]),
            block([0.0, 9.0, 0.0], [1.0; 3]),
        ];
        let up = [0.0, 0.0, 1.0];
        let faces = vec![Vec::new(), vec![cylinder([50.0, 0.0, 7.0], up)], Vec::new()];
        let surface = BladeSurface::of_each(&bodies, faces);
        let (one, others) = surface.split(1);
        let alone = BladeSurface::of(&bodies[1..2], &[cylinder([50.0, 0.0, 7.0], up)]);
        assert_eq!(one.points, alone.points);
        assert_eq!(one.triangles, alone.triangles);
        assert_eq!(one.axes, alone.axes);
        assert_eq!(one.axes[0].origin, [50.0, 0.0, 7.0]);
        let rest = BladeSurface::of(&[bodies[0].clone(), bodies[2].clone()], &[]);
        assert_eq!(others.points, rest.points);
        assert_eq!(others.triangles, rest.triangles);
        assert!((surface.parts[1].size - 664f64.sqrt()).abs() < 1e-9);
    }

    /// A part listed inside out beside another is not a hole: its triangles
    /// are turned, the other's stay.
    #[test]
    fn a_body_listed_inside_out_is_turned() {
        let bodies = [
            block([0.0; 3], [1.0; 3]),
            block([5.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        ];
        let right = BladeSurface::of(&bodies, &[]);
        let mut turned = bodies.clone();
        for t in &mut turned[0].triangles {
            t.swap(1, 2);
        }
        let again = BladeSurface::of(&turned, &[]);
        assert_eq!(again.points, right.points);
        assert_eq!(again.triangles, right.triangles);
    }
}
