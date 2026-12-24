// SPDX-License-Identifier: MIT
//! Vortices drawn as surfaces: where the flow turns more than it is
//! strained, by the Q criterion (Hunt, Wray and Moin, "Eddies, streams, and
//! convergence zones in turbulent flows", Center for Turbulence Research
//! Report CTR-S88, 1988, 193-208): `Q = (|Ω|² - |S|²) / 2` of the
//! velocity's gradient, here times the square of the body's length over the
//! wind's speed.

use mitcad_vec3::Vec3;
use mitcad_voxel::{IsoSurface, VoxelGrid, iso_surface};

use crate::field::{Field, When};

/// The Q whose surfaces are drawn unless the caller chooses.
pub const STRENGTH: f64 = 1.0;
/// The most cells Q is worked out in.
const MOST: usize = 6_000_000;

/// The surfaces of Q at `strength` around the bodies and in their near
/// wake, in the tunnel's coordinates, with the speed over the wind's at
/// each point. `length` is the bodies' (mm).
pub fn vortices(field: &Field, when: When, strength: f64, length: f64) -> (IsoSurface, Vec<f64>) {
    // The second finest box reaches over the near wake.
    let around = field.boxes.len().saturating_sub(2);
    let Some(chosen) = field.boxes.get(around) else {
        return (
            IsoSurface {
                points: Vec::new(),
                triangles: Vec::new(),
                dropped: 0,
            },
            Vec::new(),
        );
    };
    let mut grid = chosen.grid;
    while grid.cell_count() > MOST {
        grid = VoxelGrid {
            origin: grid.origin,
            size: 2.0 * grid.size,
            cells: grid.cells.map(|c| c.div_ceil(2)),
        };
    }
    let velocity: Vec<Option<Vec3>> = (0..grid.cell_count())
        .map(|i| {
            let centre = grid.cell_centre(grid.cell_coords(i));
            field.at(centre, when).map(|at| at.velocity)
        })
        .collect();
    let steps = [1, grid.cells[0], grid.cells[0] * grid.cells[1]];
    let scale = length / (2.0 * grid.size);
    let q: Vec<f64> = (0..velocity.len())
        .map(|i| {
            let at = grid.cell_coords(i);
            if (0..3).any(|d| at[d] == 0 || at[d] + 1 == grid.cells[d]) {
                return 0.0;
            }
            // By axis, the change of each part of the velocity.
            let mut gradient = [[0.0; 3]; 3];
            for d in 0..3 {
                let (Some(low), Some(high)) = (velocity[i - steps[d]], velocity[i + steps[d]])
                else {
                    return 0.0;
                };
                for part in 0..3 {
                    gradient[d][part] = scale * (high[part] - low[part]);
                }
            }
            // Q = -tr(G²) / 2 in a flow of constant density.
            let mut sum = 0.0;
            for a in 0..3 {
                for b in 0..3 {
                    sum -= gradient[a][b] * gradient[b][a];
                }
            }
            0.5 * sum
        })
        .collect();
    let surface = iso_surface(&grid, &q, strength.max(1e-6), 1);
    let speeds = surface
        .points
        .iter()
        .map(|p| field.at(*p, when).map_or(0.0, |at| at.speed()))
        .collect();
    (surface, speeds)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vortex with a core of radius `a` turning as a solid inside and
    /// freely outside has Q = ω² (over the scale) in the core and less
    /// than 0 outside: its surface is the core's.
    #[test]
    fn a_vortex_is_drawn_at_its_core() {
        let a = 4.0;
        let spin = 0.05;
        let field = crate::field::tests::of(32, 1.0, |p| {
            let r2 = p[0] * p[0] + p[1] * p[1];
            let turn = spin * (a * a / r2.max(a * a));
            Some(([-turn * p[1], turn * p[0], 0.0], 0.0))
        });
        let length = 20.0;
        let core = (spin * length) * (spin * length);
        let (surface, speeds) = vortices(&field, When::Mean, 0.5 * core, length);
        assert!(!surface.triangles.is_empty());
        let mut sides = 0;
        for (p, speed) in surface.points.iter().zip(&speeds) {
            // The tube's ends are at the grid's.
            if p[2].abs() > 13.0 {
                continue;
            }
            sides += 1;
            let r = p[0].hypot(p[1]);
            assert!((r - a).abs() < 0.8, "{r}");
            assert!((speed - spin * a).abs() < 0.04, "{speed}");
        }
        assert!(sides > 100);
        // Twice as strong as the core: nothing.
        assert!(
            vortices(&field, When::Mean, 2.0 * core, length)
                .0
                .triangles
                .is_empty()
        );
    }
}
