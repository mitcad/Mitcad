// SPDX-License-Identifier: MIT
//! The elements: flat triangles with their centroids, normals and sizes.

use crate::surface::Surface;
use crate::vector::{Vector, add, cross, length, scale, sub};

/// The triangles solved for.
#[derive(Clone, Debug, Default)]
pub(super) struct Elements {
    pub(super) corners: Vec<[Vector; 3]>,
    pub(super) centres: Vec<Vector>,
    /// Into the air, of length 1.
    pub(super) normals: Vec<Vector>,
    pub(super) areas: Vec<f64>,
    /// The longest edge of each.
    pub(super) sizes: Vec<f64>,
}

impl Elements {
    pub(super) fn of(surface: &Surface) -> Self {
        let mut elements = Self::default();
        for triangle in 0..surface.triangles.len() {
            elements.push(surface.corners(triangle));
        }
        elements
    }

    pub(super) fn push(&mut self, corners: [Vector; 3]) {
        let [a, b, c] = corners;
        let normal = cross(sub(b, a), sub(c, a));
        let double = length(normal);
        let edges = [sub(b, a), sub(c, b), sub(a, c)].map(length);
        self.corners.push(corners);
        self.centres.push(scale(add(add(a, b), c), 1.0 / 3.0));
        self.normals.push(scale(normal, 1.0 / double));
        self.areas.push(0.5 * double);
        self.sizes.push(edges.into_iter().fold(0.0, f64::max));
    }

    pub(super) fn len(&self) -> usize {
        self.centres.len()
    }

    /// The corners of the box around all of them.
    pub(super) fn bounds(&self) -> (Vector, Vector) {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for corner in self.corners.iter().flatten() {
            for axis in 0..3 {
                low[axis] = low[axis].min(corner[axis]);
                high[axis] = high[axis].max(corner[axis]);
            }
        }
        (low, high)
    }
}
