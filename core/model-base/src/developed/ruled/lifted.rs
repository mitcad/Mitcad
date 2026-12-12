// SPDX-License-Identifier: MIT
//! A general cone or cylinder moved along its normals, unrolled
//! (mitcad#4312): the surface a tapered emboss's top lies on, on which the
//! taper moves the profiles' loops (as an emboss on a cylinder of
//! revolution moves them on its top's development, mitcad#1547).
//!
//! The face's normal is the same all along each of its straight lines, so
//! the moved surface is made of the lines moved by `h` along their normals
//! and unrolls flat too. Across the lines the normal turns at the rate `nu`
//! (per millimetre along the face across a cylinder's lines, per radian of
//! the development about a cone's apex): positive where the face bends
//! away from its outside, as a cylinder's outer face does (`nu = 1 / r`)
//! and a cone's (`nu = cot(half angle)`). A general cylinder's sketch point
//! `(x, y)` then lies on the moved surface's development at `(x + h M(x),
//! y)`, `M` the integral of `nu` from the origin's line; a general cone's,
//! at the distance `rho` from the apex at the angle `psi` (`x = rho sin
//! psi`, `y + rho0 = rho cos psi`), lies at `rho e(psi) + W(psi) - (0,
//! rho0)`, `e(psi) = (sin psi, cos psi)` and `W(psi) = h` times the
//! integral of `nu e'(psi)`: the moved lines no longer meet in one point,
//! and lengths across them grow by `rho + h nu` for `rho`.
//!
//! `nu` is read from the face's normals by central differences at the nodes
//! of a table across the region (and halfway between them), the integrals
//! by Simpson's rule from node to node and between the nodes by cubic
//! Hermite interpolation (the integrands are the derivatives).

use mitcad_vec3::{dot, sub, unit};

use super::{Lines, Ruled};

/// Steps of the table across the region.
const NODES: usize = 256;

impl Ruled {
    /// A general cone's apex in the sketch (the centre its development
    /// fans about); None for a general cylinder.
    pub fn apex_image(&self) -> Option<[f64; 2]> {
        match self.lines {
            Lines::Cone { .. } => Some([0.0, -self.rho0]),
            Lines::Cylinder { .. } => None,
        }
    }

    /// Once round a closed face in its development: the length across a
    /// general cylinder's lines, the angle about a general cone's apex;
    /// None for an open face.
    pub fn period(&self) -> Option<f64> {
        self.closed.then(|| self.total())
    }

    /// Where the sketch point `p` lies across the face's lines: its x on a
    /// general cylinder, its angle about the apex from the sketch's y axis
    /// (towards +x) on a general cone.
    pub fn across(&self, [x, y]: [f64; 2]) -> f64 {
        match self.lines {
            Lines::Cone { .. } => x.atan2(y + self.rho0),
            Lines::Cylinder { .. } => x,
        }
    }

    /// The sketch point on the origin's distance from a cone's apex (on a
    /// cylinder's origin height) at `xi` across the lines.
    fn across_point(&self, xi: f64) -> [f64; 2] {
        match self.lines {
            Lines::Cone { .. } => {
                let (sin, cos) = xi.sin_cos();
                [self.rho0 * sin, self.rho0 * cos - self.rho0]
            }
            Lines::Cylinder { .. } => [xi, 0.0],
        }
    }

    /// How fast the face's outward normal turns across its lines at `xi`
    /// (see the module documentation): the derivative of the normal along
    /// `xi` against the face's unit direction there.
    pub fn turn_rate(&self, xi: f64) -> f64 {
        let delta = match self.lines {
            Lines::Cone { .. } => 1e-5,
            Lines::Cylinder { .. } => 1e-5 * self.size,
        };
        let (a, b) = (self.across_point(xi - delta), self.across_point(xi + delta));
        let Some(along) = unit(sub(self.point(b), self.point(a))) else {
            return 0.0;
        };
        dot(sub(self.normal(b), self.normal(a)), along) / (2.0 * delta)
    }

    /// The face moved `h` along its outward normals (into the material
    /// when negative), unrolled over the sketch points between `from` and
    /// `to` across the lines ([`Ruled::across`]; widened to take in the
    /// origin's line). Points beyond them are taken on along the table's
    /// end.
    pub fn lifted(&self, h: f64, from: f64, to: f64) -> Lifted<'_> {
        let (from, to) = (from.min(0.0), to.max(0.0));
        let span = (to - from).max(match self.lines {
            Lines::Cone { .. } => 1e-6,
            Lines::Cylinder { .. } => 1e-6 * self.size,
        });
        let step = span / NODES as f64;
        let integrand = |xi: f64| -> [f64; 2] {
            let nu = self.turn_rate(xi);
            match self.lines {
                Lines::Cone { .. } => [nu * xi.cos(), -nu * xi.sin()],
                Lines::Cylinder { .. } => [nu, 0.0],
            }
        };
        let mut rates = Vec::with_capacity(NODES + 1);
        let mut sums = Vec::with_capacity(NODES + 1);
        let mut sum = [0.0; 2];
        let mut before = integrand(from);
        rates.push(before);
        sums.push(sum);
        for k in 0..NODES {
            let a = from + step * k as f64;
            let middle = integrand(a + step / 2.0);
            let after = integrand(a + step);
            for i in 0..2 {
                sum[i] += step / 6.0 * (before[i] + 4.0 * middle[i] + after[i]);
            }
            rates.push(after);
            sums.push(sum);
            before = after;
        }
        let mut lifted = Lifted {
            ruled: self,
            h,
            from,
            step,
            rates,
            sums,
            origin: [0.0; 2],
        };
        // The integrals from the origin's line.
        lifted.origin = lifted.integral(0.0);
        lifted
    }
}

/// A general cone or cylinder moved along its normals, unrolled (see the
/// module documentation), over a range across its lines.
#[derive(Debug, Clone)]
pub struct Lifted<'a> {
    ruled: &'a Ruled,
    h: f64,
    /// The table's first node across the lines and the step between nodes.
    from: f64,
    step: f64,
    /// At each node, the integrand (`nu`, or `nu e'(psi)` on a cone) and
    /// its integral from the first node.
    rates: Vec<[f64; 2]>,
    sums: Vec<[f64; 2]>,
    /// The integral at the origin's line.
    origin: [f64; 2],
}

impl Lifted<'_> {
    /// The integral from the table's first node to `xi`, and the integrand
    /// there (Hermite interpolation; straight on beyond the table).
    fn integral_and_rate(&self, xi: f64) -> ([f64; 2], [f64; 2]) {
        let last = self.rates.len() - 1;
        let at = (xi - self.from) / self.step;
        if at <= 0.0 || at >= last as f64 {
            let k = if at <= 0.0 { 0 } else { last };
            let beyond = xi - (self.from + self.step * k as f64);
            let rate = self.rates[k];
            return (
                std::array::from_fn(|i| self.sums[k][i] + rate[i] * beyond),
                rate,
            );
        }
        let k = (at.floor() as usize).min(last - 1);
        let t = at - k as f64;
        let (t2, t3) = (t * t, t * t * t);
        let (h00, h10, h01, h11) = (
            2.0 * t3 - 3.0 * t2 + 1.0,
            t3 - 2.0 * t2 + t,
            -2.0 * t3 + 3.0 * t2,
            t3 - t2,
        );
        let (d00, d10, d01, d11) = (
            6.0 * t2 - 6.0 * t,
            3.0 * t2 - 4.0 * t + 1.0,
            -6.0 * t2 + 6.0 * t,
            3.0 * t2 - 2.0 * t,
        );
        let s = self.step;
        let (a, b) = (self.sums[k], self.sums[k + 1]);
        let (ra, rb) = (self.rates[k], self.rates[k + 1]);
        let value =
            std::array::from_fn(|i| h00 * a[i] + h10 * s * ra[i] + h01 * b[i] + h11 * s * rb[i]);
        let rate =
            std::array::from_fn(|i| (d00 * a[i] + d01 * b[i]) / s + d10 * ra[i] + d11 * rb[i]);
        (value, rate)
    }

    fn integral(&self, xi: f64) -> [f64; 2] {
        self.integral_and_rate(xi).0
    }

    /// `h M(x)` on a cylinder (`[h M, 0]`), `W(psi)` on a cone, and `h nu`
    /// there.
    fn shift(&self, xi: f64) -> ([f64; 2], f64) {
        let (sum, rate) = self.integral_and_rate(xi);
        let w = std::array::from_fn(|i| self.h * (sum[i] - self.origin[i]));
        let nu = match self.ruled.lines {
            Lines::Cone { .. } => rate[0] * xi.cos() - rate[1] * xi.sin(),
            Lines::Cylinder { .. } => rate[0],
        };
        (w, self.h * nu)
    }

    /// The moved surface's development at the sketch point `p` (the point
    /// of the moved surface over `p`). None where the moved surface folds
    /// over (the height reaches the face's centre of bend there) or at a
    /// cone's apex.
    pub fn top_of(&self, p: [f64; 2]) -> Option<[f64; 2]> {
        let xi = self.ruled.across(p);
        let (w, hnu) = self.shift(xi);
        match self.ruled.lines {
            Lines::Cylinder { .. } => (1.0 + hnu > 1e-6).then_some([p[0] + w[0], p[1]]),
            Lines::Cone { .. } => {
                let u = p[1] + self.ruled.rho0;
                let rho = p[0].hypot(u);
                if rho + hnu <= 1e-6 * self.ruled.size {
                    return None;
                }
                let (sin, cos) = xi.sin_cos();
                Some([rho * sin + w[0], rho * cos + w[1] - self.ruled.rho0])
            }
        }
    }

    /// The sketch point under the moved surface's development point `q`
    /// (the inverse of [`Lifted::top_of`], by Newton's steps). None where
    /// the moved surface folds over or the steps do not settle.
    pub fn base_of(&self, q: [f64; 2]) -> Option<[f64; 2]> {
        let tiny = 1e-13 * self.ruled.size;
        match self.ruled.lines {
            Lines::Cylinder { .. } => {
                let mut x = q[0];
                for _ in 0..60 {
                    let (w, hnu) = self.shift(x);
                    if 1.0 + hnu <= 1e-6 {
                        return None;
                    }
                    let miss = x + w[0] - q[0];
                    x -= miss / (1.0 + hnu);
                    if miss.abs() <= tiny {
                        return Some([x, q[1]]);
                    }
                }
                None
            }
            Lines::Cone { .. } => {
                let target = [q[0], q[1] + self.ruled.rho0];
                let mut psi = target[0].atan2(target[1]);
                for _ in 0..60 {
                    let (w, hnu) = self.shift(psi);
                    let d = [target[0] - w[0], target[1] - w[1]];
                    let (sin, cos) = psi.sin_cos();
                    let rho = d[0] * sin + d[1] * cos;
                    let miss = d[0] * cos - d[1] * sin;
                    if rho + hnu <= 1e-6 * self.ruled.size {
                        return None;
                    }
                    psi += miss / (rho + hnu);
                    if miss.abs() <= tiny {
                        let (sin, cos) = psi.sin_cos();
                        let (w, _) = self.shift(psi);
                        let d = [target[0] - w[0], target[1] - w[1]];
                        let rho = d[0] * sin + d[1] * cos;
                        return Some([rho * sin, rho * cos - self.ruled.rho0]);
                    }
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{ellipse, oblique_cone};
    use super::*;
    use mitcad_vec3::{add, norm, scale};

    /// The length of the moved surface's curve over the sketch's straight
    /// line from a to b, by chords.
    fn lifted_length(ruled: &Ruled, h: f64, a: [f64; 2], b: [f64; 2]) -> f64 {
        let n = 4000;
        let at = |k: usize| {
            let f = k as f64 / n as f64;
            let p = [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
            add(ruled.point(p), scale(ruled.normal(p), h))
        };
        (1..=n).map(|k| norm(sub(at(k), at(k - 1)))).sum()
    }

    /// The length of the moved surface's development's straight line from
    /// the image of a to that of b, by chords over the sketch points under
    /// it.
    fn lifted_chord(ruled: &Ruled, lifted: &Lifted<'_>, h: f64, a: [f64; 2], b: [f64; 2]) -> f64 {
        let (ta, tb) = (lifted.top_of(a).unwrap(), lifted.top_of(b).unwrap());
        let n = 2000;
        let at = |k: usize| {
            let f = k as f64 / n as f64;
            let q = [ta[0] + (tb[0] - ta[0]) * f, ta[1] + (tb[1] - ta[1]) * f];
            let p = lifted.base_of(q).unwrap();
            add(ruled.point(p), scale(ruled.normal(p), h))
        };
        (1..=n).map(|k| norm(sub(at(k), at(k - 1)))).sum()
    }

    #[test]
    fn a_moved_general_cylinder_unrolls_with_its_lengths() {
        let (cylinder, _) = Ruled::new(
            Lines::Cylinder {
                direction: [0.0, 0.0, 1.0],
            },
            ellipse(std::f64::consts::PI),
            [0.0, 10.0, 0.0],
            [0.0, 1.0, 0.0],
        )
        .unwrap();
        // At the ellipse's end of the minor axis it bends at 1 / (a^2 / b).
        let nu = cylinder.turn_rate(0.0);
        assert!((nu - 10.0 / 400.0).abs() < 1e-6, "{nu}");
        for h in [1.5, -1.5] {
            let lifted = cylinder.lifted(h, -20.0, 20.0);
            // Straight lines of the moved surface's development keep their
            // lengths on it, across the lines and slanted.
            for (a, b) in [([-12.0, 3.0], [9.0, 3.0]), ([-8.0, -2.0], [6.0, 9.0])] {
                let (ta, tb) = (lifted.top_of(a).unwrap(), lifted.top_of(b).unwrap());
                let want = (tb[0] - ta[0]).hypot(tb[1] - ta[1]);
                let got = lifted_chord(&cylinder, &lifted, h, a, b);
                assert!((got - want).abs() < 1e-4, "{h} {a:?} {b:?}: {got} {want}");
            }
            // Across the lines, the moved curve's length.
            let (a, b) = ([-12.0, 3.0], [9.0, 3.0]);
            let (ta, tb) = (lifted.top_of(a).unwrap(), lifted.top_of(b).unwrap());
            let got = lifted_length(&cylinder, h, a, b);
            assert!((got - (tb[0] - ta[0])).abs() < 1e-4, "{got}");
            // And back.
            for p in [[-15.0, 2.0], [0.0, 0.0], [7.5, -4.0]] {
                let back = lifted.base_of(lifted.top_of(p).unwrap()).unwrap();
                assert!((back[0] - p[0]).abs() < 1e-9 && (back[1] - p[1]).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_moved_general_cone_unrolls_with_its_lengths() {
        let (cone, _) = oblique_cone();
        for h in [1.0, -1.0] {
            let lifted = cone.lifted(h, -0.8, 0.8);
            for (a, b) in [([-5.0, 2.0], [6.0, 2.0]), ([-3.0, -4.0], [4.0, 6.0])] {
                let (ta, tb) = (lifted.top_of(a).unwrap(), lifted.top_of(b).unwrap());
                let want = (tb[0] - ta[0]).hypot(tb[1] - ta[1]);
                let got = lifted_chord(&cone, &lifted, h, a, b);
                assert!((got - want).abs() < 1e-4, "{h} {a:?} {b:?}: {got} {want}");
            }
            for p in [[-4.0, 1.0], [0.0, 0.0], [5.0, -3.0]] {
                let back = lifted.base_of(lifted.top_of(p).unwrap()).unwrap();
                assert!(
                    (back[0] - p[0]).abs() < 1e-9 && (back[1] - p[1]).abs() < 1e-9,
                    "{p:?} {back:?}"
                );
            }
        }
        // The cone's line through the origin moves straight out by h.
        let lifted = cone.lifted(1.0, -0.5, 0.5);
        let top = lifted.top_of([0.0, 4.0]).unwrap();
        assert!(
            top[0].abs() < 1e-9 && (top[1] - 4.0).abs() < 1e-9,
            "{top:?}"
        );
    }
}
