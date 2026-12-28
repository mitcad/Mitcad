// SPDX-License-Identifier: MIT
//! The surface a body is meshed from: the one interface between a body's
//! geometry and the volume mesher (mitcad#2630). A closed, consistently
//! oriented triangulation whose every triangle carries the index of the
//! body's face it lies on, the faces' exact surfaces where they are planes,
//! cylinders, cones, spheres or tori, and for the other faces a finer
//! triangulation of the same body that their nodes are placed on.
//!
//! Today the model makes it from the OCCT body's triangulation at analysis
//! tolerances (`core/model/src/simulation/mesher.rs`); the model's own
//! kernel (mitcad#1767) will make the same data, and nothing after it
//! changes.

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};

/// The exact surface of a face.
#[derive(Clone, Debug, PartialEq)]
pub enum FaceSurface {
    Plane {
        point: Vec3,
        normal: Vec3,
    },
    Cylinder {
        origin: Vec3,
        axis: Vec3,
        radius: f64,
    },
    /// The radius is `radius` at `origin` and grows along `axis` by
    /// tan(`half_angle`).
    Cone {
        origin: Vec3,
        axis: Vec3,
        radius: f64,
        half_angle: f64,
    },
    Sphere {
        center: Vec3,
        radius: f64,
    },
    Torus {
        center: Vec3,
        axis: Vec3,
        major: f64,
        minor: f64,
    },
    /// Another surface (a spline, a surface of revolution...): its nodes
    /// are placed on [`SurfaceMesh::reference`].
    Other,
}

impl FaceSurface {
    pub fn is_analytic(&self) -> bool {
        !matches!(self, Self::Other)
    }
}

/// Triangles over points, each on a face of the body.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Triangulation {
    pub points: Vec<Vec3>,
    /// Counter-clockwise seen from outside the body.
    pub triangles: Vec<[u32; 3]>,
    /// One per triangle: the index of its face.
    pub faces: Vec<u32>,
}

impl Triangulation {
    /// The corners of triangle `t`.
    pub fn corners(&self, t: usize) -> [Vec3; 3] {
        self.triangles[t].map(|v| self.points[v as usize])
    }

    /// The length of the diagonal of the points' box (0 without points).
    pub fn diagonal(&self) -> f64 {
        let Some(first) = self.points.first() else {
            return 0.0;
        };
        let (mut lo, mut hi) = (*first, *first);
        for p in &self.points {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        v3::distance(lo, hi)
    }

    /// The volume the triangles enclose (positive when they face out).
    pub fn enclosed_volume(&self) -> f64 {
        let mut six = 0.0;
        for t in 0..self.triangles.len() {
            let [a, b, c] = self.corners(t);
            six += v3::dot(a, v3::cross(b, c));
        }
        six / 6.0
    }

    /// The area of the triangles.
    pub fn area(&self) -> f64 {
        (0..self.triangles.len())
            .map(|t| {
                let [a, b, c] = self.corners(t);
                v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a))) / 2.0
            })
            .sum()
    }
}

/// A body's surface for meshing (see the module).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceMesh {
    /// The closed triangulation the mesh starts from: points shared by the
    /// triangles that meet there, so that faces conform along their edges.
    pub triangulation: Triangulation,
    /// One per face index.
    pub surfaces: Vec<FaceSurface>,
    /// A finer triangulation of the same body with the same face indices,
    /// for the faces whose surface is [`FaceSurface::Other`]; none when
    /// every face is analytic.
    pub reference: Option<Triangulation>,
    /// The body's own volume, for the check after meshing.
    pub volume: Option<f64>,
}

impl SurfaceMesh {
    /// Why the surface cannot be meshed, in words: it must be closed (every
    /// edge between exactly two triangles), consistently oriented (the two
    /// run along their edge in opposite directions), without triangles of
    /// no area, facing out, every triangle on a face the surface has.
    pub fn check(&self) -> Result<(), String> {
        let t = &self.triangulation;
        if t.triangles.is_empty() {
            return Err("it has no surface to mesh".to_owned());
        }
        if t.faces.len() != t.triangles.len() {
            return Err("its surface's triangles and faces do not match".to_owned());
        }
        if t.points.iter().flatten().any(|c| !c.is_finite()) {
            return Err("its surface has points that are not numbers".to_owned());
        }
        let points = t.points.len();
        if t.triangles.iter().flatten().any(|&v| v as usize >= points)
            || t.faces.iter().any(|&f| f as usize >= self.surfaces.len())
        {
            return Err("its surface refers to points or faces it does not have".to_owned());
        }
        let mut problems = Vec::new();
        let flat = (0..t.triangles.len())
            .filter(|&i| {
                let [a, b, c] = t.corners(i);
                v3::cross(v3::sub(b, a), v3::sub(c, a)) == [0.0; 3]
            })
            .count();
        // Per edge (its lower point first): the triangles running along it
        // from the lower point and from the higher one.
        let mut edges: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
        for triangle in &t.triangles {
            for k in 0..3 {
                let (a, b) = (triangle[k], triangle[(k + 1) % 3]);
                let entry = edges.entry((a.min(b), a.max(b))).or_insert((0, 0));
                if a < b {
                    entry.0 += 1;
                } else {
                    entry.1 += 1;
                }
            }
        }
        let (mut open, mut shared, mut turned) = (0, 0, 0);
        for &(forward, backward) in edges.values() {
            match forward + backward {
                1 => open += 1,
                2 if forward != 1 => turned += 1,
                2 => {}
                _ => shared += 1,
            }
        }
        if open > 0 {
            problems.push(format!(
                "it is not closed: {open} edges of its surface have a triangle on one side only"
            ));
        }
        if shared > 0 {
            problems.push(format!(
                "{shared} edges of its surface are shared by more than two triangles"
            ));
        }
        if turned > 0 {
            problems.push(format!(
                "{turned} edges of its surface have triangles facing opposite ways"
            ));
        }
        if flat > 0 {
            problems.push(format!("{flat} triangles of its surface have no area"));
        }
        if problems.is_empty() && t.enclosed_volume() <= 0.0 {
            problems.push("its surface faces inwards".to_owned());
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "its surface cannot be meshed: {}",
                problems.join("; ")
            ))
        }
    }
}
