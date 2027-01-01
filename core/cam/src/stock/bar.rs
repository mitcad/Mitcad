// SPDX-License-Identifier: MIT
//! Round bar stock on a mill (GitHub #2061): a bar along a work axis,
//! upright (Z) or lying (X, Y), as the simulation, the collision checks
//! and the checks against meshes take it.
//!
//! The height map holds the bar's upper side exactly. Upright, a node
//! outside the circle holds nothing. Lying, a node holds the bar's top over
//! it and, as every height map, all below: the bar's lower side, which
//! turns in under its axis, counts as stock down to the bar's lowest line.
//! No tool that comes from above meets that first: it would pass through
//! the bar's widest place, at its axis, on its way there.

use super::{Grid, HeightMap};
use crate::collision::TriMesh;
use crate::pattern::CopyPlace;
use crate::toolpath::P3;

/// A node this far outside the bar (mm) is on its edge.
const ON_EDGE: f64 = 1e-9;

/// A bar of stock by the box round it (work coordinates).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    /// The work axis it lies along: 0 X, 1 Y, 2 Z (upright).
    pub axis: usize,
    pub min: P3,
    pub max: P3,
}

impl Bar {
    pub fn radius(&self) -> f64 {
        let across = usize::from(self.axis == 0);
        (self.max[across] - self.min[across]) / 2.0
    }

    pub fn length(&self) -> f64 {
        self.max[self.axis] - self.min[self.axis]
    }

    fn middle(&self) -> P3 {
        std::array::from_fn(|k| f64::midpoint(self.min[k], self.max[k]))
    }

    /// The bar's top over a point of the work plane; none beside it.
    pub fn top_over(&self, p: [f64; 2]) -> Option<f64> {
        let (r, mid) = (self.radius(), self.middle());
        if self.axis == 2 {
            let out = (p[0] - mid[0]).hypot(p[1] - mid[1]);
            return (out <= r + ON_EDGE).then_some(self.max[2]);
        }
        let along = p[self.axis];
        if along < self.min[self.axis] - ON_EDGE || along > self.max[self.axis] + ON_EDGE {
            return None;
        }
        let across = 1 - self.axis;
        let d = (p[across] - mid[across]).abs();
        (d <= r + ON_EDGE).then(|| mid[2] + (r * r - d * d).max(0.0).sqrt())
    }

    /// The bar as a closed mesh that faces out, its corners on the bar and
    /// its sides within `deviation` (mm) of it.
    pub fn mesh(&self, deviation: f64) -> TriMesh {
        let (r, mid) = (self.radius(), self.middle());
        let half = (1.0 - (deviation / r).clamp(1e-6, 0.5)).acos();
        let n = ((std::f64::consts::PI / half).ceil() as u32).clamp(12, 2000);
        let (a, b) = ((self.axis + 1) % 3, (self.axis + 2) % 3);
        let ends = [self.min[self.axis], self.max[self.axis]];
        let mut vertices = Vec::with_capacity(2 * n as usize + 2);
        for end in ends {
            for k in 0..n {
                let (sin, cos) = (std::f64::consts::TAU * f64::from(k) / f64::from(n)).sin_cos();
                let mut p = mid;
                p[self.axis] = end;
                p[a] += r * cos;
                p[b] += r * sin;
                vertices.push(p);
            }
        }
        for end in ends {
            let mut p = mid;
            p[self.axis] = end;
            vertices.push(p);
        }
        let mut triangles = Vec::with_capacity(4 * n as usize);
        for i in 0..n {
            let j = (i + 1) % n;
            triangles.push([i, j, j + n]);
            triangles.push([i, j + n, i + n]);
            triangles.push([2 * n, j, i]);
            triangles.push([2 * n + 1, i + n, j + n]);
        }
        TriMesh {
            vertices,
            triangles,
        }
    }
}

impl HeightMap {
    /// A round bar at every one of `places` on `grid`, exactly over each
    /// node, on the bar's lowest point.
    pub fn of_bar(grid: Grid, bar: &Bar, places: &[CopyPlace]) -> HeightMap {
        let mut map = HeightMap::flat(grid, bar.min[2], bar.min[2]);
        for place in places {
            let corners = place.corners([bar.min[0], bar.min[1]], [bar.max[0], bar.max[1]]);
            let reach = |k: usize| {
                let c = corners.iter().map(|c| c[k]);
                (
                    c.clone().fold(f64::INFINITY, f64::min),
                    c.fold(f64::NEG_INFINITY, f64::max),
                )
            };
            let ((x0, x1), (y0, y1)) = (reach(0), reach(1));
            let (Some((i0, i1)), Some((j0, j1))) = (grid.span(0, x0, x1), grid.span(1, y0, y1))
            else {
                continue;
            };
            let back = place.back().at();
            for j in j0..=j1 {
                for i in i0..=i1 {
                    if let Some(top) = bar.top_over(back([grid.x(i), grid.y(j)])) {
                        let k = grid.index(i, j);
                        map.z[k] = map.z[k].max(top);
                    }
                }
            }
        }
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(axis: usize) -> Bar {
        // 40 across and 100 long, its lowest point at Z -40 (lying) or its
        // end at Z -100 (upright).
        let mut min = [-20.0, -20.0, -40.0];
        let mut max = [20.0, 20.0, 0.0];
        if axis == 2 {
            min[2] = -100.0;
        } else {
            min[axis] = -50.0;
            max[axis] = 50.0;
        }
        Bar { axis, min, max }
    }

    #[test]
    fn an_upright_and_a_lying_bar_stand_on_the_height_map() {
        let map = |axis: usize, places: &[CopyPlace]| {
            HeightMap::of_bar(
                Grid::covering([-60.0, -60.0], [60.0, 60.0], 1.0),
                &bar(axis),
                places,
            )
        };
        let one = [CopyPlace::default()];
        // Upright: full height in the circle and nothing in the box's
        // corners.
        let up = map(2, &one);
        assert_eq!(up.bottom, -100.0);
        assert_eq!(up.height_at(0.0, 0.0), Some(0.0));
        assert_eq!(up.height_at(20.0, 0.0), Some(0.0));
        assert_eq!(up.height_at(16.0, 16.0), Some(-100.0));
        // Lying along X: the top line, the round side, its widest place at
        // the axis, nothing past its end or beside it.
        let lying = map(0, &one);
        assert_eq!(lying.bottom, -40.0);
        assert_eq!(lying.height_at(50.0, 0.0), Some(0.0));
        assert!((lying.height_at(-50.0, 12.0).unwrap() + 4.0).abs() < 1e-9);
        assert!((lying.height_at(0.0, -20.0).unwrap() + 20.0).abs() < 1e-9);
        assert_eq!(lying.height_at(51.0, 0.0), Some(-40.0));
        assert_eq!(lying.height_at(0.0, 21.0), Some(-40.0));
        // Along Y it is the same bar turned a quarter, by the axis or by a
        // pattern.
        let turned = map(0, &[CopyPlace::turned_about([0.0, 0.0], 90.0)]);
        for (a, b) in map(1, &one).z.iter().zip(&turned.z) {
            assert!((a - b).abs() < 1e-6, "{a} {b}");
        }
    }

    #[test]
    fn the_mesh_is_closed_and_faces_out() {
        for axis in 0..3 {
            let bar = bar(axis);
            let mesh = bar.mesh(0.01);
            // Six times the volume by the divergence: positive when it
            // faces out, and a little under the bar's own.
            let volume: f64 = mesh
                .triangles
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(|i| mesh.vertices[i as usize]);
                    mitcad_vec3::dot(a, mitcad_vec3::cross(b, c)) / 6.0
                })
                .sum();
            let whole = std::f64::consts::PI * 400.0 * 100.0;
            assert!(volume < whole && volume > 0.998 * whole, "{axis}: {volume}");
        }
    }
}
