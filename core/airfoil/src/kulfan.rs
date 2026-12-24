// SPDX-License-Identifier: MIT
//! An outline as 18 numbers (mitcad#6073): eight for each side, one for the
//! nose and the trailing edge's thickness, and an outline made of them
//! again. The sides are `√x (1 − x)` times a sum of Bernstein polynomials
//! (Kulfan, "Universal Parametric Geometry Representation Method", Journal
//! of Aircraft 45(1), 2008), with a term for the nose between them.

use crate::outline::{Outline, PLACES, place};

/// The polynomials of one side.
pub const SIDE: usize = 8;

/// An outline's shape values.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    pub upper: [f64; SIDE],
    pub lower: [f64; SIDE],
    /// The nose: it lifts both sides alike.
    pub nose: f64,
    /// The trailing edge's thickness.
    pub trailing: f64,
}

const COUNT: usize = 2 * SIDE + 2;
/// The place of the trailing edge's thickness among the values.
const TRAILING: usize = 2 * SIDE + 1;

fn bernstein(k: usize, x: f64) -> f64 {
    let n = SIDE - 1;
    let choose = (0..k).fold(1.0, |c, i| c * (n - i) as f64 / (i + 1) as f64);
    choose * x.powi(k as i32) * (1.0 - x).powi((n - k) as i32)
}

/// Each shape value's share of the height of a side at `x`.
fn shares(x: f64, upper: bool) -> [f64; COUNT] {
    let mut row = [0.0; COUNT];
    let class = x.sqrt() * (1.0 - x);
    let from = if upper { 0 } else { SIDE };
    for k in 0..SIDE {
        row[from + k] = class * bernstein(k, x);
    }
    row[2 * SIDE] = x * (1.0 - x).max(0.0).powf(SIDE as f64 + 0.5);
    row[TRAILING] = if upper { 0.5 * x } else { -0.5 * x };
    row
}

impl Shape {
    fn values(&self) -> [f64; COUNT] {
        let mut v = [0.0; COUNT];
        v[..SIDE].copy_from_slice(&self.upper);
        v[SIDE..2 * SIDE].copy_from_slice(&self.lower);
        v[2 * SIDE] = self.nose;
        v[TRAILING] = self.trailing;
        v
    }

    /// The height of the upper or lower side at `x`.
    pub fn side(&self, x: f64, upper: bool) -> f64 {
        shares(x, upper)
            .iter()
            .zip(self.values())
            .map(|(a, b)| a * b)
            .sum()
    }

    /// The shape values nearest to an outline (least squares over its
    /// places). Where the nearest ones would have the sides cross at the
    /// trailing edge, a thickness below 0, they are the nearest ones with a
    /// closed edge.
    pub fn of(outline: &Outline) -> Result<Shape, String> {
        let mut a = [[0.0; COUNT + 1]; COUNT];
        for i in 0..PLACES {
            for (upper, side) in [(true, outline.upper()), (false, outline.lower())] {
                let row = shares(place(i), upper);
                for (line, &share) in a.iter_mut().zip(&row) {
                    for (value, other) in line.iter_mut().zip(&row) {
                        *value += share * other;
                    }
                    line[COUNT] += share * side[i];
                }
            }
        }
        let unsolved = || "the section has no shape values".to_owned();
        // The same system with the edge's thickness held at 0.
        let mut closed = a;
        closed[TRAILING] = [0.0; COUNT + 1];
        for line in &mut closed {
            line[TRAILING] = 0.0;
        }
        closed[TRAILING][TRAILING] = 1.0;
        let mut v = solve(&mut a).ok_or_else(unsolved)?;
        if v[TRAILING] < 0.0 {
            v = solve(&mut closed).ok_or_else(unsolved)?;
        }
        let mut shape = Shape::default();
        shape.upper.copy_from_slice(&v[..SIDE]);
        shape.lower.copy_from_slice(&v[SIDE..2 * SIDE]);
        shape.nose = v[2 * SIDE];
        shape.trailing = v[TRAILING];
        Ok(shape)
    }
}

/// Gauss elimination with row exchanges of a system with its right-hand
/// side in the last column.
fn solve(a: &mut [[f64; COUNT + 1]; COUNT]) -> Option<[f64; COUNT]> {
    for k in 0..COUNT {
        let pivot = (k..COUNT).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))?;
        if a[pivot][k].abs() < 1e-14 {
            return None;
        }
        a.swap(k, pivot);
        let head = a[k];
        for row in &mut a[k + 1..] {
            let factor = row[k] / head[k];
            for (value, up) in row.iter_mut().zip(&head).skip(k) {
                *value -= factor * up;
            }
        }
    }
    let mut x = [0.0; COUNT];
    for k in (0..COUNT).rev() {
        let sum: f64 = (k + 1..COUNT).map(|c| a[k][c] * x[c]).sum();
        x[k] = (a[k][COUNT] - sum) / a[k][k];
    }
    Some(x)
}
