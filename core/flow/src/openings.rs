// SPDX-License-Identifier: MIT
//! Fans and vents (mitcad#6431): places picked as flat faces. What lies
//! behind the face, through the body, is opened to the air, so neither a
//! grille's holes nor a fan's blades are modelled:
//!
//! - a **vent** slows the air as a perforated plate of its open share does
//!   (Idelchik, "Handbook of Hydraulic Resistance", 3rd ed. (1994), the
//!   thin plate with sharp holes across a straight channel, diagram 8-1);
//! - a **fan** pushes it with the pressure its curve has at the flow through
//!   it, evenly over the opening.

use mitcad_vec3::{self as v3, Vec3};
use mitcad_voxel::VoxelGrid;

use crate::cuts::{Links, extent};
use crate::error::FlowError;
use crate::lattice::{Q, direction, opposite};
use crate::tank::OPEN;

/// The fewest cells an opening is deep.
const LEAST_DEPTH: f64 = 2.0;
/// How far a flat face may stand off its plane, as a share of its size.
const FLAT: f64 = 0.01;

/// A place the air passes through.
#[derive(Clone, Debug, PartialEq)]
pub struct Opening {
    /// The picked flat face in the design (mm), triangles counter-clockwise
    /// seen from outside its body.
    pub face: Vec<[Vec3; 3]>,
    pub kind: OpeningKind,
}

/// What an opening does to the air.
#[derive(Clone, Debug, PartialEq)]
pub enum OpeningKind {
    /// The open share of its area, above 0 and at most 1.
    Vent { open: f64 },
    /// The volume flow (m³/s) and the pressure (Pa) along the fan's curve,
    /// the flow rising; `inward`: it blows into the face, not out of it.
    Fan { curve: Vec<[f64; 2]>, inward: bool },
}

/// The pressure a vent takes, over half the density times the squared speed of
/// the air ahead of it.
pub fn vent_loss(open: f64) -> f64 {
    let shut = 1.0 - open;
    let share = 0.707 * shut.powf(0.375) + shut;
    share * share / (open * open)
}

/// A fan's pressure at a flow: linear between its points, the first point's
/// below them, and none past the last flow.
pub fn fan_pressure(curve: &[[f64; 2]], flow: f64) -> f64 {
    let Some(first) = curve.first() else {
        return 0.0;
    };
    if flow <= first[0] {
        return first[1];
    }
    for pair in curve.windows(2) {
        let [[q0, p0], [q1, p1]] = [pair[0], pair[1]];
        if flow <= q1 {
            return p0 + (p1 - p0) * (flow - q0) / (q1 - q0);
        }
    }
    curve.last().map_or(0.0, |last| last[1])
}

/// An opening's place in the tunnel (mm).
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    face: Vec<[Vec3; 3]>,
    centre: Vec3,
    /// Out of the face.
    pub normal: Vec3,
    /// mm².
    pub area: f64,
    /// How deep the body behind the face is.
    depth: f64,
}

impl Place {
    /// The place of a face among the bodies, both in the tunnel; refused in
    /// words when the face is not flat.
    pub fn of(face: Vec<[Vec3; 3]>, bodies: &[Vec<[Vec3; 3]>]) -> Result<Self, FlowError> {
        let refuse = |why: &str| Err(FlowError::Setup(why.to_owned()));
        let mut sum = [0.0; 3];
        let mut weighted = [0.0; 3];
        let mut area = 0.0;
        for [a, b, c] in &face {
            let part = v3::scale(v3::cross(v3::sub(*b, *a), v3::sub(*c, *a)), 0.5);
            let size = v3::norm(part);
            sum = v3::add(sum, part);
            area += size;
            weighted = v3::add_scaled(weighted, v3::add(v3::add(*a, *b), *c), size / 3.0);
        }
        let Some(normal) = v3::unit(sum).filter(|_| area > 0.0) else {
            return refuse("a fan or a vent needs a face with an area");
        };
        let centre = v3::scale(weighted, 1.0 / area);
        let off = face
            .iter()
            .flatten()
            .map(|p| v3::dot(v3::sub(*p, centre), normal).abs())
            .fold(0.0, f64::max);
        if off > FLAT * area.sqrt() || v3::norm(sum) < (1.0 - FLAT) * area {
            return refuse("a fan or a vent needs a flat face");
        }
        // Straight in from the middle of the largest triangle, which lies on
        // the face even when the face is a ring.
        let from = face
            .iter()
            .max_by(|s, t| twice_area(s).total_cmp(&twice_area(t)))
            .map_or(centre, |[a, b, c]| {
                v3::scale(v3::add(v3::add(*a, *b), *c), 1.0 / 3.0)
            });
        let depth = bodies
            .iter()
            .flatten()
            .filter_map(|t| leaves(t, from, v3::scale(normal, -1.0)))
            .fold(f64::INFINITY, f64::min);
        Ok(Self {
            face,
            centre,
            normal,
            area,
            depth: if depth.is_finite() { depth } else { 0.0 },
        })
    }

    /// Whether a point lies over the face.
    fn covers(&self, p: Vec3) -> bool {
        self.face.iter().any(|[a, b, c]| {
            [(a, b), (b, c), (c, a)].iter().all(|(from, to)| {
                let side = v3::cross(v3::sub(**to, **from), v3::sub(p, **from));
                v3::dot(side, self.normal) >= 0.0
            })
        })
    }

    /// Opens the place in a grid: its cells are no longer body and the walls
    /// across the way through it are gone. Returns the cells.
    pub(crate) fn open(&self, grid: &VoxelGrid, owners: &mut [u32], links: &mut Links) -> Vec<u32> {
        let h = grid.size;
        let room = 0.5 * (LEAST_DEPTH * h - self.depth).max(0.0);
        // Half a rounding wider, so that a face on the cells' middles counts.
        let (deepest, front) = (self.depth + room + 1e-6 * h, room + 1e-6 * h);
        let reach = deepest.max(front) + h;
        let (low, high) = extent(self.face.iter().flatten().copied());
        let range = [0, 1, 2].map(|d| {
            let at = |v: f64| ((v - grid.origin[d]) / h).floor().max(0.0) as usize;
            at(low[d] - reach)..(at(high[d] + reach) + 1).min(grid.cells[d])
        });
        let mut cells = Vec::new();
        for z in range[2].clone() {
            for y in range[1].clone() {
                for x in range[0].clone() {
                    let p = grid.cell_centre([x, y, z]);
                    let off = v3::dot(v3::sub(p, self.centre), self.normal);
                    if off <= front && off >= -deepest && self.covers(p) {
                        cells.push(grid.cell_index([x, y, z]) as u32);
                    }
                }
            }
        }
        for cell in &cells {
            owners[*cell as usize] = 0;
        }
        for cell in &cells {
            let here = grid.cell_coords(*cell as usize);
            let from = grid.cell_centre(here);
            for i in (0..Q).filter(|i| *i != 13) {
                let c = direction(i);
                let there = [0, 1, 2].map(|d| here[d] as i64 + i64::from(c[d]));
                if (0..3).any(|d| there[d] < 0 || there[d] >= grid.cells[d] as i64) {
                    continue;
                }
                let other = grid.cell_index(there.map(|v| v as usize));
                // Where both ends lie over the face the way between them runs
                // through the opening; past its edge a wall stays.
                let to = v3::add_scaled(from, c.map(f64::from), h);
                if owners[other] > 0 || !self.covers(to) {
                    continue;
                }
                for (end, along) in [(*cell as usize, i), (other, opposite(i))] {
                    if let Some(q) = links.get_mut(&end) {
                        q[along] = OPEN;
                    }
                }
            }
        }
        cells
    }
}

fn twice_area([a, b, c]: &[Vec3; 3]) -> f64 {
    v3::norm(v3::cross(v3::sub(*b, *a), v3::sub(*c, *a)))
}

/// How far from a point along a unit way a triangle lets it out of its body.
fn leaves([a, b, c]: &[Vec3; 3], from: Vec3, along: Vec3) -> Option<f64> {
    let (ab, ac) = (v3::sub(*b, *a), v3::sub(*c, *a));
    let normal = v3::cross(ab, ac);
    let slope = v3::dot(normal, along);
    if slope.is_nan() || slope <= 1e-9 * v3::norm(normal) {
        return None;
    }
    let reach = v3::sub(from, *a);
    let far = -v3::dot(normal, reach) / slope;
    if far <= 1e-6 {
        return None;
    }
    let at = v3::add_scaled(reach, along, far);
    let over = 1.0 / v3::dot(normal, normal);
    let u = v3::dot(v3::cross(at, ac), normal) * over;
    let v = v3::dot(v3::cross(ab, at), normal) * over;
    (u >= -1e-9 && v >= -1e-9 && u + v <= 1.0 + 1e-9).then_some(far)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fans_curve_is_read_between_its_points() {
        let curve = [[0.0, 30.0], [0.01, 20.0], [0.02, 0.0]];
        assert_eq!(fan_pressure(&curve, -0.01), 30.0);
        assert!((fan_pressure(&curve, 0.005) - 25.0).abs() < 1e-12);
        assert!((fan_pressure(&curve, 0.015) - 10.0).abs() < 1e-12);
        assert_eq!(fan_pressure(&curve, 0.05), 0.0);
    }

    /// An open hole takes nothing, half a plate 4.4 times the air's own
    /// pressure (0.5 + 0.707 * 0.5^0.375 = 1.0452, squared, over a quarter).
    #[test]
    fn a_vents_loss_follows_its_open_share() {
        assert_eq!(vent_loss(1.0), 0.0);
        assert!((vent_loss(0.5) - 4.37).abs() < 0.01);
        assert!(vent_loss(0.3) > vent_loss(0.4));
    }

    #[test]
    fn a_bent_face_is_refused() {
        let flat = vec![[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]]];
        let place = Place::of(flat.clone(), &[]).expect("a place");
        assert_eq!(place.normal, [0.0, 0.0, 1.0]);
        assert_eq!((place.area, place.depth), (50.0, 0.0));
        let mut bent = flat;
        bent.push([[10.0, 0.0, 0.0], [10.0, 10.0, 5.0], [0.0, 10.0, 0.0]]);
        assert!(Place::of(bent, &[]).is_err());
        assert!(Place::of(Vec::new(), &[]).is_err());
    }
}
