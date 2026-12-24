// SPDX-License-Identifier: MIT
//! The flow in a plane, as triangles with a value at each corner.

use mitcad_vec3::{self as v3, Vec3};

use crate::field::{At, Field, When};

/// The most points along a side of the picture.
const MOST: usize = 400;

/// A plane's flow; points in the tunnel's coordinates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slice {
    pub points: Vec<Vec3>,
    pub at: Vec<At>,
    pub triangles: Vec<[u32; 3]>,
}

/// The flow where the plane through `origin` with `normal` cuts the second
/// finest box (the bodies and their near wake), at that box's cell size.
/// None when the plane misses it.
pub fn slice(field: &Field, when: When, origin: Vec3, normal: Vec3) -> Option<Slice> {
    let normal = v3::unit(normal)?;
    let grid = field.boxes.get(field.boxes.len().saturating_sub(2))?.grid;
    // Along the plane: as near the wind as it allows, and across.
    let along = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
        .into_iter()
        .map(|axis: Vec3| v3::add_scaled(axis, normal, -v3::dot(axis, normal)))
        .find(|a| v3::norm(*a) > 0.1)
        .and_then(v3::unit)?;
    let across = v3::cross(normal, along);
    // The box's corners in the plane.
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    let mut sides = [false; 2];
    for corner in 0..8usize {
        let p = [0, 1, 2].map(|d| {
            let end = if corner >> d & 1 == 1 {
                grid.cells[d] as f64 * grid.size
            } else {
                0.0
            };
            grid.origin[d] + end - origin[d]
        });
        sides[usize::from(v3::dot(p, normal) >= 0.0)] = true;
        for (d, axis) in [along, across].into_iter().enumerate() {
            low[d] = low[d].min(v3::dot(p, axis));
            high[d] = high[d].max(v3::dot(p, axis));
        }
    }
    if sides != [true; 2] {
        return None;
    }
    let step = grid
        .size
        .max((high[0] - low[0]).max(high[1] - low[1]) / MOST as f64);
    let count = [0, 1].map(|d| ((high[d] - low[d]) / step).ceil() as usize + 1);
    let within = |p: Vec3| {
        (0..3).all(|d| {
            let t = (p[d] - grid.origin[d]) / grid.size;
            t >= -1e-9 && t <= grid.cells[d] as f64 + 1e-9
        })
    };
    let mut slice = Slice::default();
    let mut numbers = vec![None; count[0] * count[1]];
    for j in 0..count[1] {
        for i in 0..count[0] {
            let u = (low[0] + i as f64 * step).min(high[0]);
            let v = (low[1] + j as f64 * step).min(high[1]);
            let p = v3::add_scaled(v3::add_scaled(origin, along, u), across, v);
            if !within(p) {
                continue;
            }
            if let Some(at) = field.at(p, when) {
                numbers[i + count[0] * j] = Some(slice.points.len() as u32);
                slice.points.push(p);
                slice.at.push(at);
            }
        }
    }
    for j in 1..count[1] {
        for i in 1..count[0] {
            let corner = |a: usize, b: usize| numbers[i - a + count[0] * (j - b)];
            let square = [corner(1, 1), corner(0, 1), corner(0, 0), corner(1, 0)];
            for [a, b, c] in [[0, 1, 2], [0, 2, 3]] {
                if let (Some(a), Some(b), Some(c)) = (square[a], square[b], square[c]) {
                    slice.triangles.push([a, b, c]);
                }
            }
        }
    }
    Some(slice)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plane_shows_the_flow_and_leaves_the_body_out() {
        let field = crate::field::tests::of(20, 1.0, |p| {
            (v3::norm(p) > 3.0).then_some(([1.0 + 0.05 * p[1], 0.0, 0.0], 0.0))
        });
        let slice = slice(&field, When::Mean, [0.0; 3], [0.0, 0.0, 1.0]).expect("a slice");
        assert!(slice.triangles.len() > 500);
        for (p, at) in slice.points.iter().zip(&slice.at) {
            assert_eq!(p[2], 0.0);
            assert!(v3::norm(*p) > 1.9, "{p:?}");
            if v3::norm(*p) > 5.0 && p[1].abs() < 9.4 {
                assert!((at.velocity[0] - 1.0 - 0.05 * p[1]).abs() < 1e-3);
            }
        }
        assert!(super::slice(&field, When::Mean, [0.0, 0.0, 50.0], [0.0, 0.0, 1.0]).is_none());
    }
}
