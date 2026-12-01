// SPDX-License-Identifier: MIT
//! The image's edges after Canny (1986): the brightness smoothed by a
//! Gaussian, its gradient by Sobel's weights, the gradient's strength
//! thinned to its ridge across the edge (non-maximum suppression, with the
//! ridge's sub-pixel place from a parabola through the three strengths)
//! and kept where it reaches a contrast threshold, or half of it next to
//! an edge that reaches it (hysteresis).

use crate::grey::Grey;
use crate::path::Path;

/// How much the brightness is smoothed before its gradient is taken,
/// pixels.
pub const SIGMA: f32 = 1.0;

/// An image's gradient and its edges.
#[derive(Debug, Clone)]
pub struct Edges {
    pub width: usize,
    pub height: usize,
    /// The gradient along `u` and `v`, brightness per pixel.
    pub gx: Vec<f32>,
    pub gy: Vec<f32>,
    /// The gradient's strength.
    pub strength: Vec<f32>,
    /// The edge pixels: ridges of the strength over the thresholds.
    pub edge: Vec<bool>,
    /// Each edge pixel's ridge across the edge from its centre, pixels.
    pub offset: Vec<[f32; 2]>,
    /// The strength a step of the threshold's contrast gives.
    pub high: f32,
}

/// The step of brightness (0 to 1) an edge must have at `sensitivity`
/// (0 to 1): 0.5 at none, 0.02 at the most.
pub fn contrast(sensitivity: f64) -> f32 {
    let s = sensitivity.clamp(0.0, 1.0) as f32;
    0.02 + 0.48 * (1.0 - s)
}

/// The peak gradient a step of `contrast` gives after the smoothing.
fn peak(contrast: f32) -> f32 {
    contrast / (SIGMA * (2.0 * std::f32::consts::PI).sqrt())
}

impl Edges {
    pub fn index(&self, x: usize, y: usize) -> usize {
        y * self.width + x
    }

    /// The place of an edge pixel's ridge (its centre moved across the
    /// edge to where the strength peaks).
    pub fn place(&self, i: usize) -> [f64; 2] {
        let (x, y) = (i % self.width, i / self.width);
        let o = self.offset[i];
        [
            x as f64 + 0.5 + f64::from(o[0]),
            y as f64 + 0.5 + f64::from(o[1]),
        ]
    }

    /// The strength relative to the threshold's, at most 1.
    pub fn relative(&self, i: usize) -> f32 {
        (self.strength[i] / self.high.max(1e-6)).min(1.0)
    }
}

/// The edges of `grey` at `sensitivity` (0 to 1).
pub fn detect(grey: &Grey, sensitivity: f64) -> Edges {
    let (w, h) = (grey.width, grey.height);
    let smooth = grey.blurred(SIGMA);
    let mut gx = vec![0.0f32; w * h];
    let mut gy = vec![0.0f32; w * h];
    let mut strength = vec![0.0f32; w * h];
    for y in 0..h as isize {
        for x in 0..w as isize {
            let p = |dx: isize, dy: isize| smooth.clamped(x + dx, y + dy);
            let sx =
                (p(1, -1) + 2.0 * p(1, 0) + p(1, 1) - p(-1, -1) - 2.0 * p(-1, 0) - p(-1, 1)) / 8.0;
            let sy =
                (p(-1, 1) + 2.0 * p(0, 1) + p(1, 1) - p(-1, -1) - 2.0 * p(0, -1) - p(1, -1)) / 8.0;
            let i = y as usize * w + x as usize;
            gx[i] = sx;
            gy[i] = sy;
            strength[i] = sx.hypot(sy);
        }
    }
    let high = peak(contrast(sensitivity));
    let low = 0.5 * high;
    // Thinned to the ridges, each with its sub-pixel place.
    let mut ridge = vec![false; w * h];
    let mut offset = vec![[0.0f32; 2]; w * h];
    let at = |x: isize, y: isize| -> f32 {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            0.0
        } else {
            strength[y as usize * w + x as usize]
        }
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let m = strength[i];
            if m < low {
                continue;
            }
            // The neighbour across the edge: the gradient's direction
            // rounded to a multiple of 45 degrees.
            let (dx, dy) = step(gx[i], gy[i]);
            let (xi, yi) = (x as isize, y as isize);
            let before = at(xi - dx, yi - dy);
            let after = at(xi + dx, yi + dy);
            if m >= before && m > after {
                ridge[i] = true;
                let curve = before - 2.0 * m + after;
                let t = if curve < 0.0 {
                    (0.5 * (before - after) / curve).clamp(-0.5, 0.5)
                } else {
                    0.0
                };
                offset[i] = [t * dx as f32, t * dy as f32];
            }
        }
    }
    // Hysteresis: from the strong ridge pixels through the weak ones.
    let mut edge = vec![false; w * h];
    let mut stack: Vec<usize> = (0..w * h)
        .filter(|&i| ridge[i] && strength[i] >= high)
        .collect();
    for &i in &stack {
        edge[i] = true;
    }
    while let Some(i) = stack.pop() {
        let (x, y) = ((i % w) as isize, (i / w) as isize);
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                    continue;
                }
                let j = ny as usize * w + nx as usize;
                if ridge[j] && !edge[j] {
                    edge[j] = true;
                    stack.push(j);
                }
            }
        }
    }
    Edges {
        width: w,
        height: h,
        gx,
        gy,
        strength,
        edge,
        offset,
        high,
    }
}

/// The pixel step nearest the direction `(gx, gy)`.
fn step(gx: f32, gy: f32) -> (isize, isize) {
    let angle = gy.atan2(gx);
    let sector = (angle / std::f32::consts::FRAC_PI_4).round() as i32;
    match sector.rem_euclid(8) {
        0 => (1, 0),
        1 => (1, 1),
        2 => (0, 1),
        3 => (-1, 1),
        4 => (-1, 0),
        5 => (-1, -1),
        6 => (0, -1),
        _ => (1, -1),
    }
}

/// The edges as paths: chains of edge pixels at their ridges' places,
/// smoothed once.
pub fn paths(edges: &Edges) -> Vec<Path> {
    crate::centerline::chains(&edges.edge, edges.width, edges.height)
        .into_iter()
        .map(|(pixels, closed)| {
            let points = pixels.iter().map(|&i| edges.place(i)).collect();
            Path { points, closed }.smoothed(1)
        })
        .collect()
}
