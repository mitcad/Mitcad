// SPDX-License-Identifier: MIT
//! Manufacturing Check (mitcad#7292): what the way a part is made asks of
//! its shape, worked out in Rust on what the kernel measures: flat sheet
//! outlines ([`flat`]), and triangle meshes with their faces and cylinders
//! ([`milling`], [`molding`]). The rays and balls are those of the kept
//! analyses ([`crate::accessibility`], [`crate::print_analysis`]). Nothing
//! here knows a document or words: the query
//! (`model-api/src/manufacturing_check.rs`) asks, and says what is found.

pub mod flat;
pub mod limits;
pub mod milling;
pub mod molding;
pub mod walls;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use mitcad_vec3::{Vec3, cross, dot, norm, sub, unit};

use crate::exchange::TriangleMesh;

/// Two directions are along each other within about 0.6 degrees.
pub(crate) const ALONG: f64 = 0.999_95;

/// A mesh with what the checks ask of its triangles again and again.
pub struct Surface<'a> {
    pub mesh: &'a TriangleMesh,
    /// Each triangle's face, in the kernel's order.
    pub faces: &'a [u32],
    /// Unit outward normals; none for a triangle without area.
    pub normals: Vec<Option<Vec3>>,
    pub areas: Vec<f64>,
    /// Each triangle's corners as welded vertices: faces that meet share
    /// them, whether or not the mesh does.
    pub corners: Vec<[usize; 3]>,
    /// The place of each welded vertex.
    pub places: Vec<Vec3>,
}

impl<'a> Surface<'a> {
    pub fn new(mesh: &'a TriangleMesh, faces: &'a [u32]) -> Self {
        let mut places = Vec::new();
        let mut index: HashMap<[i64; 3], usize> = HashMap::new();
        let welded: Vec<usize> = mesh
            .vertices
            .iter()
            .map(|v| {
                let key = v.map(|x| (x * 1e5).round() as i64);
                *index.entry(key).or_insert_with(|| {
                    places.push(*v);
                    places.len() - 1
                })
            })
            .collect();
        let corners: Vec<[usize; 3]> = mesh
            .triangles
            .iter()
            .map(|t| t.map(|v| welded[v as usize]))
            .collect();
        let doubles: Vec<Vec3> = corners
            .iter()
            .map(|c| {
                cross(
                    sub(places[c[1]], places[c[0]]),
                    sub(places[c[2]], places[c[0]]),
                )
            })
            .collect();
        Self {
            mesh,
            faces,
            normals: doubles.iter().map(|n| unit(*n)).collect(),
            areas: doubles.iter().map(|n| norm(*n) / 2.0).collect(),
            corners,
            places,
        }
    }

    pub fn len(&self) -> usize {
        self.corners.len()
    }

    pub fn is_empty(&self) -> bool {
        self.corners.is_empty()
    }

    pub fn face(&self, triangle: usize) -> usize {
        self.faces.get(triangle).copied().unwrap_or(0) as usize
    }

    /// The triangles in connected groups: those that share a corner, the
    /// group with the largest area first.
    pub fn groups(&self, triangles: &[usize]) -> Vec<Patch> {
        let mut parent: Vec<usize> = (0..triangles.len()).collect();
        fn root(parent: &mut [usize], mut i: usize) -> usize {
            while parent[i] != i {
                parent[i] = parent[parent[i]];
                i = parent[i];
            }
            i
        }
        let mut at: HashMap<usize, usize> = HashMap::new();
        for (i, &t) in triangles.iter().enumerate() {
            for v in self.corners[t] {
                match at.get(&v) {
                    Some(&other) => {
                        let (a, b) = (root(&mut parent, i), root(&mut parent, other));
                        parent[a] = b;
                    }
                    None => {
                        at.insert(v, i);
                    }
                }
            }
        }
        let mut patches: Vec<Patch> = Vec::new();
        let mut of_root: HashMap<usize, usize> = HashMap::new();
        for (i, &t) in triangles.iter().enumerate() {
            let r = root(&mut parent, i);
            let patch = *of_root.entry(r).or_insert_with(|| {
                patches.push(Patch::default());
                patches.len() - 1
            });
            patches[patch].take(self, t);
        }
        patches.sort_by(|a, b| b.area.total_cmp(&a.area));
        patches
    }

    /// The extent of the mesh along a unit direction: from and to.
    pub fn extent(&self, direction: Vec3) -> (f64, f64) {
        self.places
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), p| {
                let h = dot(*p, direction);
                (low.min(h), high.max(h))
            })
    }
}

/// A piece of the surface: its triangles, the faces they lie on, its area
/// and the box around it.
#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    pub triangles: Vec<usize>,
    /// Sorted, each once.
    pub faces: Vec<usize>,
    pub area: f64,
    pub min: Vec3,
    pub max: Vec3,
}

impl Default for Patch {
    fn default() -> Self {
        Self {
            triangles: Vec::new(),
            faces: Vec::new(),
            area: 0.0,
            min: [f64::INFINITY; 3],
            max: [f64::NEG_INFINITY; 3],
        }
    }
}

impl Patch {
    fn take(&mut self, surface: &Surface<'_>, triangle: usize) {
        self.triangles.push(triangle);
        self.area += surface.areas[triangle];
        let face = surface.face(triangle);
        if let Err(at) = self.faces.binary_search(&face) {
            self.faces.insert(at, face);
        }
        for v in surface.corners[triangle] {
            let p = surface.places[v];
            self.min = std::array::from_fn(|a| self.min[a].min(p[a]));
            self.max = std::array::from_fn(|a| self.max[a].max(p[a]));
        }
    }

    /// A patch of these triangles.
    pub fn of(surface: &Surface<'_>, triangles: &[usize]) -> Self {
        let mut patch = Self::default();
        for &t in triangles {
            patch.take(surface, t);
        }
        patch
    }
}

/// A cylindrical face as the kernel measures it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CylinderFace {
    /// The face's index in the kernel's order.
    pub face: usize,
    pub origin: Vec3,
    /// Unit.
    pub axis: Vec3,
    pub radius: f64,
    /// The material is outside it: a hole's or a rounded inside corner's.
    pub internal: bool,
}

/// Internal cylindrical faces of one axis and radius that touch: a hole, or
/// a rounded inside corner.
#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    pub faces: Vec<usize>,
    pub triangles: Vec<usize>,
    pub axis: Vec3,
    pub radius: f64,
    /// How far it goes round, degrees; 360 for a hole's.
    pub turn: f64,
    /// Where it starts and ends along its axis.
    pub from: f64,
    pub to: f64,
}

impl Round {
    pub fn depth(&self) -> f64 {
        self.to - self.from
    }

    /// Whether it goes all the way round.
    pub fn is_hole(&self) -> bool {
        self.turn > 330.0
    }
}

/// The internal cylinders of a body as holes and rounded corners: faces of
/// the same axis and radius that touch are one.
pub fn rounds(surface: &Surface<'_>, cylinders: &[CylinderFace]) -> Vec<Round> {
    let mut by_face: HashMap<usize, Vec<usize>> = HashMap::new();
    for t in 0..surface.len() {
        if surface.normals[t].is_some() {
            by_face.entry(surface.face(t)).or_default().push(t);
        }
    }
    let mut out: Vec<Round> = Vec::new();
    let mut taken = vec![false; cylinders.len()];
    for (i, cylinder) in cylinders.iter().enumerate() {
        if taken[i] || !cylinder.internal {
            continue;
        }
        let same = |other: &CylinderFace| {
            let apart = sub(other.origin, cylinder.origin);
            let across = norm(cross(apart, cylinder.axis));
            other.internal
                && dot(other.axis, cylinder.axis).abs() > 1.0 - 1e-9
                && (other.radius - cylinder.radius).abs() < 1e-4
                && across < 1e-3
        };
        let mut triangles = Vec::new();
        let mut owner: HashMap<usize, usize> = HashMap::new();
        for (j, other) in cylinders.iter().enumerate().skip(i) {
            if !taken[j] && same(other) {
                for &t in by_face.get(&other.face).into_iter().flatten() {
                    triangles.push(t);
                    owner.insert(t, j);
                }
            }
        }
        taken[i] = true;
        for patch in surface.groups(&triangles) {
            // A group without the cylinder looked at comes up again on its
            // own turn.
            if !patch.triangles.iter().any(|t| owner[t] == i) {
                continue;
            }
            for t in &patch.triangles {
                taken[owner[t]] = true;
            }
            let axis = cylinder.axis;
            let along = |t: usize| {
                surface.corners[t].map(|v| dot(sub(surface.places[v], cylinder.origin), axis))
            };
            let (mut from, mut to) = (f64::INFINITY, f64::NEG_INFINITY);
            for &t in &patch.triangles {
                for h in along(t) {
                    from = from.min(h);
                    to = to.max(h);
                }
            }
            let turn = turn(surface, &patch.triangles, cylinder);
            out.push(Round {
                faces: patch.faces,
                triangles: patch.triangles,
                axis,
                radius: cylinder.radius,
                turn,
                from,
                to,
            });
        }
    }
    out
}

/// How far triangles go round a cylinder's axis, degrees: the full turn
/// less the widest gap between their corners.
fn turn(surface: &Surface<'_>, triangles: &[usize], cylinder: &CylinderFace) -> f64 {
    let axis = cylinder.axis;
    let helper = if axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let Some(u) = unit(cross(axis, helper)) else {
        return 0.0;
    };
    let v = cross(axis, u);
    let mut spans: Vec<(f64, f64)> = Vec::new();
    for &t in triangles {
        let angles = surface.corners[t].map(|c| {
            let p = sub(surface.places[c], cylinder.origin);
            dot(p, v).atan2(dot(p, u)).to_degrees()
        });
        // A triangle covers the short way between its corners.
        let first = angles[0];
        let near = angles.map(|a| {
            let mut a = a - first;
            while a > 180.0 {
                a -= 360.0;
            }
            while a < -180.0 {
                a += 360.0;
            }
            a
        });
        let low = near.iter().copied().fold(f64::INFINITY, f64::min) + first;
        let high = near.iter().copied().fold(f64::NEG_INFINITY, f64::max) + first;
        let shift = (low / 360.0).floor() * 360.0;
        spans.push((low - shift, high - shift));
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let Some(&(start, mut reached)) = spans.first() else {
        return 0.0;
    };
    let mut gap: f64 = 0.0;
    for &(low, high) in &spans[1..] {
        gap = gap.max(low - reached);
        reached = reached.max(high);
    }
    gap = gap.max(start + 360.0 - reached);
    360.0 - gap.max(0.0)
}
