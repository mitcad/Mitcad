// SPDX-License-Identifier: MIT
//! Rigid maps of a 3D sketch's local frame (mitcad#4707): the reflections,
//! translations and rotations of its Mirror and patterns, whose copies the
//! relations [`super::SpatialConstraint::Image`],
//! [`super::SpatialConstraint::ImageNormal`] and
//! [`super::SpatialConstraint::ImageTangent`] bind to their originals.

/// `x' = linear x + offset`, `linear` orthogonal (a rotation, or with a
/// negative determinant a reflection).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialMap {
    /// Rows of the orthogonal matrix.
    pub linear: [[f64; 3]; 3],
    pub offset: [f64; 3],
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let n = dot(v, v).sqrt();
    (n > 1e-12 && n.is_finite()).then(|| [v[0] / n, v[1] / n, v[2] / n])
}

impl Default for SpatialMap {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl SpatialMap {
    pub const IDENTITY: Self = Self {
        linear: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        offset: [0.0; 3],
    };

    /// A move by `v`.
    pub fn translation(v: [f64; 3]) -> Self {
        Self {
            offset: v,
            ..Self::IDENTITY
        }
    }

    /// The reflection across the plane through `origin` square to
    /// `normal`; None for a normal of no length.
    pub fn mirror(origin: [f64; 3], normal: [f64; 3]) -> Option<Self> {
        let n = unit(normal)?;
        let mut linear = [[0.0; 3]; 3];
        for (i, row) in linear.iter_mut().enumerate() {
            for (j, value) in row.iter_mut().enumerate() {
                *value = f64::from(u8::from(i == j)) - 2.0 * n[i] * n[j];
            }
        }
        let d = 2.0 * dot(n, origin);
        Some(Self {
            linear,
            offset: [d * n[0], d * n[1], d * n[2]],
        })
    }

    /// The turn by `angle` (radians, counter-clockwise looking against
    /// `axis`) about the axis through `origin`; None for an axis of no
    /// length.
    pub fn rotation(origin: [f64; 3], axis: [f64; 3], angle: f64) -> Option<Self> {
        let k = unit(axis)?;
        let (s, c) = angle.sin_cos();
        let t = 1.0 - c;
        let linear = [
            [
                c + k[0] * k[0] * t,
                k[0] * k[1] * t - k[2] * s,
                k[0] * k[2] * t + k[1] * s,
            ],
            [
                k[1] * k[0] * t + k[2] * s,
                c + k[1] * k[1] * t,
                k[1] * k[2] * t - k[0] * s,
            ],
            [
                k[2] * k[0] * t - k[1] * s,
                k[2] * k[1] * t + k[0] * s,
                c + k[2] * k[2] * t,
            ],
        ];
        let turned = Self {
            linear,
            offset: [0.0; 3],
        }
        .turn(origin);
        Some(Self {
            linear,
            offset: [
                origin[0] - turned[0],
                origin[1] - turned[1],
                origin[2] - turned[2],
            ],
        })
    }

    /// `linear v`: a direction's image.
    pub fn turn(&self, v: [f64; 3]) -> [f64; 3] {
        [
            dot(self.linear[0], v),
            dot(self.linear[1], v),
            dot(self.linear[2], v),
        ]
    }

    /// `linear^T v`.
    pub fn pull(&self, v: [f64; 3]) -> [f64; 3] {
        let l = &self.linear;
        [
            l[0][0] * v[0] + l[1][0] * v[1] + l[2][0] * v[2],
            l[0][1] * v[0] + l[1][1] * v[1] + l[2][1] * v[2],
            l[0][2] * v[0] + l[1][2] * v[1] + l[2][2] * v[2],
        ]
    }

    /// A point's image.
    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        let t = self.turn(p);
        [
            t[0] + self.offset[0],
            t[1] + self.offset[1],
            t[2] + self.offset[2],
        ]
    }

    /// `self` after `first`: `self(first(x))`.
    pub fn after(&self, first: &Self) -> Self {
        let mut linear = [[0.0; 3]; 3];
        for (i, row) in linear.iter_mut().enumerate() {
            for (j, value) in row.iter_mut().enumerate() {
                *value = (0..3).map(|k| self.linear[i][k] * first.linear[k][j]).sum();
            }
        }
        Self {
            linear,
            offset: self.apply(first.offset),
        }
    }

    /// Whether it turns the sense of the space round (a reflection: the
    /// determinant is negative).
    pub fn reflects(&self) -> bool {
        let l = &self.linear;
        let det = l[0][0] * (l[1][1] * l[2][2] - l[1][2] * l[2][1])
            - l[0][1] * (l[1][0] * l[2][2] - l[1][2] * l[2][0])
            + l[0][2] * (l[1][0] * l[2][1] - l[1][1] * l[2][0]);
        det < 0.0
    }

    /// Whether every value is finite and `linear` is orthogonal.
    pub fn is_rigid(&self) -> bool {
        let l = &self.linear;
        if !self
            .offset
            .iter()
            .chain(l.iter().flatten())
            .all(|v| v.is_finite())
        {
            return false;
        }
        (0..3).all(|i| {
            (0..3).all(|j| {
                let want = f64::from(u8::from(i == j));
                (dot(l[i], l[j]) - want).abs() <= 1e-9
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-12)
    }

    #[test]
    fn mirror_reflects_across_its_plane() {
        let m = SpatialMap::mirror([5.0, 0.0, 0.0], [2.0, 0.0, 0.0]).unwrap();
        assert!(m.reflects() && m.is_rigid());
        assert!(close(m.apply([7.0, 1.0, 2.0]), [3.0, 1.0, 2.0]));
        assert!(close(m.apply([5.0, -4.0, 9.0]), [5.0, -4.0, 9.0]));
    }

    #[test]
    fn rotation_turns_about_its_axis_counter_clockwise() {
        let r = SpatialMap::rotation(
            [1.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            std::f64::consts::FRAC_PI_2,
        )
        .unwrap();
        assert!(!r.reflects() && r.is_rigid());
        assert!(close(r.apply([2.0, 1.0, 3.0]), [1.0, 2.0, 3.0]));
        assert!(close(r.apply([1.0, 1.0, -4.0]), [1.0, 1.0, -4.0]));
    }

    #[test]
    fn after_composes_and_pull_transposes() {
        let t = SpatialMap::translation([0.0, 0.0, 10.0]);
        let r = SpatialMap::rotation([0.0; 3], [1.0, 0.0, 0.0], 0.7).unwrap();
        let both = r.after(&t);
        let p = [1.0, 2.0, 3.0];
        assert!(close(both.apply(p), r.apply(t.apply(p))));
        let v = [0.3, -0.2, 0.9];
        assert!(close(r.pull(r.turn(v)), v));
    }
}
