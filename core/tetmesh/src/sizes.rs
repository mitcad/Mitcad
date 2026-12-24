// SPDX-License-Identifier: MIT
//! A study's mesh sizes (mitcad#1335, section 7.1): the largest element,
//! the smallest, the elements per 90° of a curved face's arc, the growth
//! between neighbouring elements and local sizes on chosen faces, edges
//! and vertices.

use std::f64::consts::FRAC_PI_2;

use mitcad_vec3::Vec3;

/// Where a local size applies.
#[derive(Clone, Debug, PartialEq)]
pub enum LocalRegion {
    /// Faces by their index.
    Faces(Vec<u32>),
    /// The segments of edges.
    Segments(Vec<[Vec3; 2]>),
    /// Vertices' points.
    Points(Vec<Vec3>),
    /// A box, axis-aligned: a part of the volume (mesh convergence's
    /// refinement where the error is large, mitcad#3330).
    Box { low: Vec3, high: Vec3 },
}

/// A local element size.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalSize {
    pub region: LocalRegion,
    /// mm.
    pub size: f64,
}

/// The sizes of a body's mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshSizes {
    /// The largest element (mm); none: a twentieth of the body's box
    /// diagonal.
    pub max_size: Option<f64>,
    /// The smallest element (mm); none: the mesher's own (a fiftieth of the
    /// largest).
    pub min_size: Option<f64>,
    /// Elements per 90° of a curved face's arc.
    pub curvature: f64,
    /// The largest size ratio of neighbouring elements (above 1).
    pub growth: f64,
    pub local: Vec<LocalSize>,
    /// The factor of every size the mesher takes from the body itself (its
    /// short edges, thin walls' concave faces): 1 as they are, 0.7 for a
    /// mesh finer by that ([`Self::finer`]).
    pub refined: f64,
}

impl Default for MeshSizes {
    fn default() -> Self {
        Self {
            max_size: None,
            min_size: None,
            curvature: 4.0,
            growth: 1.3,
            local: Vec::new(),
            refined: 1.0,
        }
    }
}

/// The tolerances of a triangulation, as the kernel's meshing takes them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceTolerance {
    /// The largest distance between a triangle and the surface (mm).
    pub deviation: f64,
    /// The largest angle between neighbouring triangles (radians).
    pub angle: f64,
}

impl MeshSizes {
    /// The sizes of a mesh whose elements are `factor` (below 1) as large
    /// everywhere, on a body whose box has this diagonal: the largest and
    /// the smallest, the arc on curved faces, the local sizes, those along
    /// the body's short edges and thin walls, and the growth between them
    /// (0.3 mm per mm becomes 0.21), so that the size at every place is
    /// `factor` times what it was.
    pub fn finer(&self, factor: f64, diagonal: f64) -> Self {
        let mut finer = self.clone();
        finer.max_size = Some(self.global(diagonal) * factor);
        finer.min_size = self.min_size.map(|min| min * factor);
        finer.curvature /= factor;
        finer.growth = 1.0 + (self.growth - 1.0) * factor;
        for local in &mut finer.local {
            local.size *= factor;
        }
        finer.refined *= factor;
        finer
    }

    /// The largest element of a body whose box has this diagonal.
    pub fn global(&self, diagonal: f64) -> f64 {
        self.max_size.unwrap_or(diagonal / 20.0)
    }

    /// The angle an element spans along a curved face (radians).
    pub fn arc(&self) -> f64 {
        FRAC_PI_2 / self.curvature.max(1.0)
    }

    /// The smallest element as a fraction of the largest (for a body whose
    /// box has this diagonal).
    pub fn min_fraction(&self, diagonal: f64) -> f64 {
        let global = self.global(diagonal);
        match self.min_size {
            Some(min) if global > 0.0 => (min / global).clamp(1e-4, 1.0),
            _ => 0.02,
        }
    }

    /// The tolerances of the triangulation the mesh starts from: fine
    /// enough that the curved faces' facets turn by less than an element's
    /// arc and lie within a hundredth of the largest element of the faces
    /// (the volume mesher then refines and coarsens it to the sizes).
    pub fn surface_tolerance(&self, diagonal: f64) -> SurfaceTolerance {
        let global = self.global(diagonal);
        let smallest = self
            .local
            .iter()
            .map(|l| l.size)
            .chain(self.min_size)
            .fold(global, f64::min);
        SurfaceTolerance {
            deviation: (smallest / 100.0).max(diagonal * 1e-6).max(1e-6),
            angle: self.arc().min(0.5),
        }
    }

    /// The tolerances of the finer triangulation the nodes of free-form
    /// faces are placed on: a tenth of [`Self::surface_tolerance`]'s
    /// deviation, half its angle.
    pub fn reference_tolerance(&self, diagonal: f64) -> SurfaceTolerance {
        let base = self.surface_tolerance(diagonal);
        SurfaceTolerance {
            deviation: base.deviation / 10.0,
            angle: base.angle / 2.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finer_mesh_has_every_size_smaller_by_the_factor() {
        let sizes = MeshSizes {
            local: vec![LocalSize {
                region: LocalRegion::Points(vec![[1.0, 2.0, 3.0]]),
                size: 0.5,
            }],
            min_size: Some(0.2),
            ..MeshSizes::default()
        };
        let finer = sizes.finer(0.7, 400.0);
        let close = |a: f64, b: f64| (a - b).abs() < 1e-12;
        // A twentieth of 400 mm, then 0.7 of it.
        assert!(close(finer.global(400.0), 14.0), "{finer:?}");
        assert!(close(finer.arc(), 0.7 * sizes.arc()), "{finer:?}");
        assert!(finer.min_size.is_some_and(|m| close(m, 0.14)), "{finer:?}");
        assert!(close(finer.local[0].size, 0.35), "{finer:?}");
        assert!(close(finer.growth, 1.21), "{finer:?}");
        assert!(close(finer.refined, 0.7), "{finer:?}");
        assert!(close(finer.finer(0.7, 400.0).refined, 0.49));
    }
}
