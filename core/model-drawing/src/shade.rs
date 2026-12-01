// SPDX-License-Identifier: MIT
//! A shaded view's faces in their bodies' colours (mitcad#2660): each
//! triangle lit by the surface's normals at its corners, so that a curved
//! face shades smoothly across its triangles while an edge between two
//! faces stays sharp (each face has its own corners), and painted as a
//! linear gradient. The light is affine in how squarely a point faces the
//! eye ([`lit`]), and that is interpolated linearly across a triangle, so
//! one gradient of two colours paints it exactly: the sheet, the SVG
//! (`<linearGradient>`) and the PDF (a triangle mesh shading) draw the
//! same tones.

use super::P2;

/// A linear gradient over a polygon of a shaded view: `colors[0]` at
/// `from`, `colors[1]` at `to`, the same along each line square to the
/// way from `from` to `to`, and the end colours beyond its ends; one
/// colour where `from` is `to`. sRGB, 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gradient {
    pub from: P2,
    pub to: P2,
    pub colors: [[f64; 3]; 2],
}

impl Gradient {
    /// One colour all over.
    pub fn solid(color: [f64; 3]) -> Self {
        Self {
            from: [0.0, 0.0],
            to: [0.0, 0.0],
            colors: [color, color],
        }
    }

    /// Whether it paints one colour: its ends at one point, or its two
    /// colours the same in 8-bit sRGB.
    pub fn is_solid(&self) -> bool {
        let d = [self.to[0] - self.from[0], self.to[1] - self.from[1]];
        d[0] * d[0] + d[1] * d[1] < 1e-18 || bytes(self.colors[0]) == bytes(self.colors[1])
    }

    /// Where a point lies between `from` (0) and `to` (1), held to that
    /// range.
    pub fn along(&self, p: P2) -> f64 {
        let d = [self.to[0] - self.from[0], self.to[1] - self.from[1]];
        let length = d[0] * d[0] + d[1] * d[1];
        if length < 1e-18 {
            return 0.0;
        }
        let t = ((p[0] - self.from[0]) * d[0] + (p[1] - self.from[1]) * d[1]) / length;
        t.clamp(0.0, 1.0)
    }

    /// Its colour at a point.
    pub fn at(&self, p: P2) -> [f64; 3] {
        let t = self.along(p);
        let [a, b] = self.colors;
        std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
    }

    /// The same gradient after a map of uniform scale and translation (a
    /// view's points onto the sheet): its ends mapped.
    pub fn mapped(&self, map: impl Fn(P2) -> P2) -> Self {
        Self {
            from: map(self.from),
            to: map(self.to),
            colors: self.colors,
        }
    }
}

/// A colour's 8-bit sRGB values.
pub fn bytes(color: [f64; 3]) -> [u8; 3] {
    color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The colour of a body's face where it faces the eye by `facing` (the
/// cosine between the surface's normal and the direction toward the eye:
/// 0 edge on, 1 square to the eye): its colour, darker toward the edge
/// and with a little white where it faces the eye. Affine in `facing`.
pub fn lit(color: [f64; 3], facing: f64) -> [f64; 3] {
    let f = facing.clamp(0.0, 1.0);
    color.map(|c| (c.clamp(0.0, 1.0) * (0.5 + 0.4 * f) + 0.1 * f).clamp(0.0, 1.0))
}

/// A triangle's gradient: its corners `points` (view coordinates), each
/// facing the eye by `facing` ([`lit`]), in `color`: the facing
/// interpolated linearly across it, from where it is least to where it is
/// most. One colour when its corners face the eye alike or it has no
/// area.
pub fn triangle(points: [P2; 3], facing: [f64; 3], color: [f64; 3]) -> Gradient {
    let f = facing.map(|v| v.clamp(0.0, 1.0));
    let low = f[0].min(f[1]).min(f[2]);
    let high = f[0].max(f[1]).max(f[2]);
    let mean = (f[0] + f[1] + f[2]) / 3.0;
    if high - low < 1e-4 {
        return Gradient::solid(lit(color, mean));
    }
    let [p0, p1, p2] = points;
    let e1 = [p1[0] - p0[0], p1[1] - p0[1]];
    let e2 = [p2[0] - p0[0], p2[1] - p0[1]];
    let (d1, d2) = (f[1] - f[0], f[2] - f[0]);
    let det = e1[0] * e2[1] - e1[1] * e2[0];
    let size = e1[0] * e1[0] + e1[1] * e1[1] + e2[0] * e2[0] + e2[1] * e2[1];
    if det.abs() <= 1e-12 * size || size <= 0.0 {
        return Gradient::solid(lit(color, mean));
    }
    // The facing's gradient g in the view's plane: g·e1 = d1, g·e2 = d2.
    let g = [
        (d1 * e2[1] - d2 * e1[1]) / det,
        (e1[0] * d2 - e2[0] * d1) / det,
    ];
    let g2 = g[0] * g[0] + g[1] * g[1];
    if g2 <= 0.0 || !g2.is_finite() {
        return Gradient::solid(lit(color, mean));
    }
    let point = |value: f64| {
        let k = (value - f[0]) / g2;
        [p0[0] + g[0] * k, p0[1] + g[1] * k]
    };
    Gradient {
        from: point(low),
        to: point(high),
        colors: [lit(color, low), lit(color, high)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9)
    }

    #[test]
    fn a_triangle_s_gradient_gives_each_corner_its_own_light() {
        let red = [0.8, 0.1, 0.1];
        let points = [[0.0, 0.0], [10.0, 0.0], [3.0, 7.0]];
        let facing = [0.2, 0.9, 0.5];
        let g = triangle(points, facing, red);
        for (p, f) in points.iter().zip(facing) {
            assert!(near(g.at(*p), lit(red, f)), "{p:?}: {:?}", g.at(*p));
        }
        // Linear in between: the middle has the corners' mean light.
        let middle = [13.0 / 3.0, 7.0 / 3.0];
        assert!(near(g.at(middle), lit(red, (0.2 + 0.9 + 0.5) / 3.0)));
        assert!(!g.is_solid());
    }

    #[test]
    fn a_flat_triangle_is_one_colour_and_colours_stay_apart() {
        let points = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        let blue = triangle(points, [0.7; 3], [0.1, 0.2, 0.9]);
        assert!(blue.is_solid());
        let red = triangle(points, [0.7; 3], [0.9, 0.1, 0.1]);
        assert_ne!(bytes(blue.colors[0]), bytes(red.colors[0]));
        // A triangle without area is one colour too.
        let line = triangle(
            [[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]],
            [0.0, 0.5, 1.0],
            [0.5; 3],
        );
        assert!(line.is_solid());
    }

    #[test]
    fn light_is_brighter_facing_the_eye() {
        let grey = [0.85, 0.87, 0.9];
        let edge = lit(grey, 0.0);
        let square = lit(grey, 1.0);
        assert!((0..3).all(|k| square[k] > edge[k]));
        assert!(square.iter().all(|c| *c <= 1.0));
    }
}
