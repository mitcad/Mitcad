// SPDX-License-Identifier: MIT
//! The faces of a driver's cone (mitcad#7998): picked in the view, kept as
//! places in the driver's own axes ([`ConeFace`]), and found again on the
//! driver's bodies wherever the driver is placed.

use mitcad_vec3::{self as v3, Vec3};

use super::{Document, ModelError, invalid};
use crate::assembly::inverse;
use crate::driver_data::ConeFace;
use crate::exchange::{FaceMeshes, MeshTolerance};
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::simulation::StudyBody;
use crate::transform::Transform;

/// The triangles a cone's place is taken on and looked for on lie within
/// this of their face (mm).
const DEVIATION: f64 = 0.05;
/// The farthest a kept place may be from the face it names (mm): twice the
/// triangles' deviation and what a file's rounding adds.
const REACH: f64 = 0.15;
/// The largest angle between neighboring triangles, in radians.
const ANGLE: f64 = 0.2;
/// The least cosine between a kept direction and its face's.
const SAME_WAY: f64 = 0.9;

/// A face picked as part of a cone.
#[derive(Debug, Clone, PartialEq)]
pub struct ConePick {
    pub body: BodyUid,
    /// One of the face's names.
    pub face: String,
    /// Where it was picked, from the design's root; empty: the body's first
    /// placement.
    pub occurrence: OccurrencePath,
}

fn tolerance() -> MeshTolerance {
    MeshTolerance {
        deviation: DEVIATION,
        angle: ANGLE,
        face_triangles: 0,
        max_edge: 0.0,
    }
}

/// The triangles of each face, by the order of the kernel's faces.
fn by_face(mesh: &FaceMeshes) -> Vec<&[[u32; 3]]> {
    let mut rest = mesh.triangles.as_slice();
    mesh.face_triangles
        .iter()
        .map(|&count| {
            let (own, after) = rest.split_at((count as usize).min(rest.len()));
            rest = after;
            own
        })
        .collect()
}

fn corners(mesh: &FaceMeshes, triangle: &[u32; 3]) -> [Vec3; 3] {
    triangle.map(|i| mesh.vertices[i as usize])
}

/// The middle of the face's largest triangle and the way out of the body
/// there; None for a face without triangles.
fn place_on(mesh: &FaceMeshes, triangles: &[[u32; 3]]) -> Option<ConeFace> {
    let mut best: Option<(f64, ConeFace)> = None;
    for triangle in triangles {
        let [a, b, c] = corners(mesh, triangle);
        let across = v3::cross(v3::sub(b, a), v3::sub(c, a));
        let size = v3::norm(across);
        let Some(normal) = v3::unit(across) else {
            continue;
        };
        if best.as_ref().is_none_or(|(largest, _)| size > *largest) {
            let at = v3::scale(v3::add(v3::add(a, b), c), 1.0 / 3.0);
            best = Some((size, ConeFace { at, normal }));
        }
    }
    best.map(|(_, place)| place)
}

/// The distance from a point to a triangle.
fn distance_to(p: Vec3, [a, b, c]: [Vec3; 3]) -> f64 {
    let (ab, ac, ap) = (v3::sub(b, a), v3::sub(c, a), v3::sub(p, a));
    let normal = v3::cross(ab, ac);
    let size = v3::dot(normal, normal);
    if size > 0.0 {
        // Where the point lies over the triangle, by its shares.
        let v = v3::dot(v3::cross(ap, ac), normal) / size;
        let w = v3::dot(v3::cross(ab, ap), normal) / size;
        if v >= 0.0 && w >= 0.0 && v + w <= 1.0 {
            return v3::dot(ap, normal).abs() / size.sqrt();
        }
    }
    let to_edge = |from: Vec3, to: Vec3| {
        let along = v3::sub(to, from);
        let length = v3::dot(along, along);
        let share = if length > 0.0 {
            (v3::dot(v3::sub(p, from), along) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        v3::distance(p, v3::add_scaled(from, along, share))
    };
    to_edge(a, b).min(to_edge(b, c)).min(to_edge(c, a))
}

/// The face that has the kept place: the nearest one within [`REACH`] that
/// looks the same way there.
fn face_at(mesh: &FaceMeshes, faces: &[&[[u32; 3]]], place: &ConeFace) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for (index, triangles) in faces.iter().enumerate() {
        for triangle in *triangles {
            let [a, b, c] = corners(mesh, triangle);
            let Some(normal) = v3::unit(v3::cross(v3::sub(b, a), v3::sub(c, a))) else {
                continue;
            };
            if v3::dot(normal, place.normal) < SAME_WAY {
                continue;
            }
            let distance = distance_to(place.at, [a, b, c]);
            if distance <= REACH && best.is_none_or(|(_, nearest)| distance < nearest) {
                best = Some((index, distance));
            }
        }
    }
    best
}

impl<K: Kernel> Document<K> {
    /// The transform from a body of a driver into the driver's own axes,
    /// the body seen through `path`; None when the body is not in it.
    fn in_driver(&self, driver: ComponentUid, path: &[OccurrenceUid]) -> Option<Transform> {
        if driver.is_root() {
            return Some(self.path_transform(path));
        }
        let at = path.iter().position(|o| {
            self.assembly()
                .occurrence(*o)
                .is_some_and(|o| o.component == driver)
        })?;
        Some(self.path_transform_in(&path[..=at], &path[at + 1..]))
    }

    /// The places of the picked faces in the axes of `driver`. Refused in
    /// words for a face that is not there or not on the driver.
    pub fn driver_cone(
        &self,
        driver: ComponentUid,
        picks: &[ConePick],
    ) -> Result<Vec<ConeFace>, ModelError> {
        let mut out = Vec::with_capacity(picks.len());
        for pick in picks {
            let name = self.body_name(pick.body);
            let shape = self
                .body_shape(pick.body)
                .ok_or_else(|| invalid(format!("body {name} is gone")))?;
            let into = if self.body_component(pick.body) == Some(driver) {
                Transform::IDENTITY
            } else {
                let path = self.simulation_body_path(&StudyBody {
                    body: pick.body,
                    occurrence: pick.occurrence.clone(),
                });
                self.in_driver(driver, &path).ok_or_else(|| {
                    invalid(format!(
                        "body {name} is not a body of {}",
                        self.assembly().name(driver)
                    ))
                })?
            };
            let failed = |e| invalid(format!("body {name}: {e}"));
            let index = self
                .kernel()
                .faces(shape)
                .map_err(failed)?
                .iter()
                .position(|face| face.names.contains(&pick.face))
                .ok_or_else(|| invalid(format!("a picked face of body {name} is gone")))?;
            let mesh = self
                .kernel()
                .face_meshes(shape, &tolerance())
                .map_err(failed)?;
            let faces = by_face(&mesh);
            let place = faces
                .get(index)
                .and_then(|triangles| place_on(&mesh, triangles))
                .ok_or_else(|| {
                    invalid(format!(
                        "a picked face of body {name} has no surface to take"
                    ))
                })?;
            out.push(ConeFace {
                at: into.apply_point(place.at),
                normal: v3::unit(into.apply_vector(place.normal)).unwrap_or(place.normal),
            });
        }
        Ok(out)
    }

    /// The faces of a driver's bodies that its cone's places name, by body
    /// and by the order of the kernel's faces, each once. `bodies` are the
    /// driver's as the design places them, `placed` is the driver's own
    /// placement. The second number tells how many places are on no face.
    pub fn driver_cone_faces(
        &self,
        bodies: &[StudyBody],
        placed: &Transform,
        cone: &[ConeFace],
    ) -> Result<(Vec<(usize, u32)>, usize), ModelError> {
        let mut meshes = Vec::with_capacity(bodies.len());
        for body in bodies {
            let name = self.body_name(body.body);
            let shape = self
                .body_shape(body.body)
                .ok_or_else(|| invalid(format!("body {name} is gone")))?;
            let mesh = self
                .kernel()
                .face_meshes(shape, &tolerance())
                .map_err(|e| invalid(format!("body {name}: {e}")))?;
            // From the driver's axes into the body's own.
            let from = inverse(&self.simulation_body_placement(body)).after(placed);
            meshes.push((mesh, from));
        }
        let (mut out, mut lost) = (Vec::new(), 0);
        for place in cone {
            let mut best: Option<((usize, u32), f64)> = None;
            for (index, (mesh, from)) in meshes.iter().enumerate() {
                let own = ConeFace {
                    at: from.apply_point(place.at),
                    normal: from.apply_vector(place.normal),
                };
                if let Some((face, distance)) = face_at(mesh, &by_face(mesh), &own)
                    && best.is_none_or(|(_, nearest)| distance < nearest)
                {
                    best = Some(((index, face as u32), distance));
                }
            }
            match best {
                Some((face, _)) if out.contains(&face) => {}
                Some((face, _)) => out.push(face),
                None => lost += 1,
            }
        }
        Ok((out, lost))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two squares of 10 mm side by side at z = 0, looking up, and one below
    /// them looking down.
    fn mesh() -> FaceMeshes {
        let square = |x: f64, z: f64| {
            [
                [x, 0.0, z],
                [x + 10.0, 0.0, z],
                [x + 10.0, 10.0, z],
                [x, 10.0, z],
            ]
        };
        FaceMeshes {
            vertices: [square(0.0, 0.0), square(10.0, 0.0), square(0.0, -0.1)].concat(),
            normals: vec![[0.0, 0.0, 1.0]; 12],
            triangles: vec![
                [0, 1, 2],
                [0, 2, 3],
                [4, 5, 6],
                [4, 6, 7],
                [8, 10, 9],
                [8, 11, 10],
            ],
            face_triangles: vec![2, 2, 2],
            uvs: Vec::new(),
        }
    }

    /// A place taken on a face is found on that face, not on its neighbor
    /// nor on the back of a thin cone; one off the faces is on none.
    #[test]
    fn a_kept_place_finds_its_own_face() {
        let mesh = mesh();
        let faces = by_face(&mesh);
        for (index, triangles) in faces.iter().enumerate() {
            let place = place_on(&mesh, triangles).unwrap();
            assert_eq!(face_at(&mesh, &faces, &place).unwrap().0, index);
        }
        let away = ConeFace {
            at: [5.0, 5.0, 1.0],
            normal: [0.0, 0.0, 1.0],
        };
        assert_eq!(face_at(&mesh, &faces, &away), None);
    }
}
