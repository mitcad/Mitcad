// SPDX-License-Identifier: MIT
//! The collision: the cumulant method on 27 directions of Geier, Schoenherr,
//! Pasquali and Krafczyk, "The cumulant lattice Boltzmann equation in three
//! dimensions: Theory and validation", Comput. Math. Appl. 70 (2015)
//! 507-547. The rest of the solver only calls `collide` with a cell's
//! arriving populations and gets the leaving ones, so another collision can
//! take its place.
//!
//! - **Moments** in the frame moving with the fluid, one axis after the
//!   other (the paper's (43) to (45)), of the populations less their weights
//!   (appendix J), which single precision needs: with `K` the sum of the
//!   weights a partial moment stands for, the zeroth moment is `m + K` and
//!   the second is kept less `K / 3`.
//! - **Second order**: relaxed by `ω₁` (the viscosity) and, for the trace,
//!   by 1, with the correction from the velocity's gradients that makes the
//!   viscosity independent of the speed, (58) to (63).
//! - **Third order**: relaxed by the rates of Pasquali, Geier and Krafczyk,
//!   "Near-wall treatment for the simulation of turbulent flow by the
//!   cumulant lattice Boltzmann method", Comput. Math. Appl. 79 (2020)
//!   195-212, their (29), which waste less of the flow's energy than rates
//!   of 1, and with their limiter (their appendix B): where a cumulant is
//!   large, its rate goes to 1.
//! - **Fourth to sixth order**: relaxed by 1, so they are zero after the
//!   collision (the paper's usual choice) and are not computed from the
//!   arriving populations at all; the moments follow from the lower ones
//!   by (81) to (84), written for the populations less their weights.

use crate::lanes::{Eight, Lanes};
use crate::lattice::Q;

/// The third-order cumulant at which the limiter is halfway: smooth flow
/// stays orders of magnitude below it.
pub const LIMIT: f32 = 0.01;

/// The relaxation rates of a viscosity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub shear: f32,
    pub third_sum: f32,
    pub third_difference: f32,
    pub third_mixed: f32,
}

impl Rates {
    /// The rates of a viscosity in cells squared per step.
    pub fn of_viscosity(nu: f64) -> Self {
        let w = 1.0 / (3.0 * nu + 0.5);
        Self {
            shear: w as f32,
            third_sum: (3.0 * (w - 2.0) / (w - 3.0)) as f32,
            third_difference: (6.0 * (w - 2.0) / (w - 6.0)) as f32,
            third_mixed: (12.0 * (2.0 - w) / (12.0 + w)) as f32,
        }
    }
}

/// The place of moment `(a, b, c)` (or population of direction `a - 1`,
/// `b - 1`, `c - 1`).
#[inline(always)]
const fn at(a: usize, b: usize, c: usize) -> usize {
    a + 3 * b + 9 * c
}

/// The weights along one axis: of the directions -1, 0, 1, and of the
/// moments 0, 1, 2.
const ALONG: [f32; 3] = [1.0 / 6.0, 2.0 / 3.0, 1.0 / 6.0];
const MOMENT: [f32; 3] = [1.0, 0.0, 1.0 / 3.0];

/// One axis' moments in the frame of speed `u` from its three values.
#[inline(always)]
fn forward<V: Eight>(m: &mut [Lanes<V>; Q], [n, z, p]: [usize; 3], u: Lanes<V>, k: f32) {
    let sum = m[p] + m[n];
    let difference = m[p] - m[n];
    let zeroth = sum + m[z];
    let whole = k + zeroth;
    m[n] = zeroth;
    m[z] = difference - u * whole;
    m[p] = sum - u * (2.0 * difference - u * whole);
}

/// The inverse of [`forward`].
#[inline(always)]
fn backward<V: Eight>(m: &mut [Lanes<V>; Q], [n, z, p]: [usize; 3], u: Lanes<V>, k: f32) {
    let (zeroth, first, second) = (m[n], m[z], m[p]);
    let whole = k + zeroth;
    let square = u * u * whole + 2.0 * (u * first) + second;
    let odd = u * whole + first;
    m[n] = 0.5 * (square - odd);
    m[z] = zeroth - square;
    m[p] = 0.5 * (square + odd);
}

/// What moves along `i` and against it together.
#[inline(always)]
fn both<V: Eight>(f: &[Lanes<V>; Q], i: usize) -> Lanes<V> {
    f[i] + f[26 - i]
}

/// What moves along `i` less what moves against it.
#[inline(always)]
fn along<V: Eight>(f: &[Lanes<V>; Q], i: usize) -> Lanes<V> {
    f[i] - f[26 - i]
}

/// The density less 1 and the velocity of populations less their weights.
#[inline(always)]
fn macros<V: Eight>(f: &[Lanes<V>; Q]) -> (Lanes<V>, [Lanes<V>; 3]) {
    // Opposite directions together, so that the small differences are not
    // lost in the sums (appendix J). Written out: a loop over the directions
    // is not unrolled, and each step of it would look its axes up again.
    let drho = f[13]
        + both(f, 14)
        + both(f, 15)
        + both(f, 16)
        + both(f, 17)
        + both(f, 18)
        + both(f, 19)
        + both(f, 20)
        + both(f, 21)
        + both(f, 22)
        + both(f, 23)
        + both(f, 24)
        + both(f, 25)
        + both(f, 26);
    let x = along(f, 14) - along(f, 15) + along(f, 17) - along(f, 18) + along(f, 20) - along(f, 21)
        + along(f, 23)
        - along(f, 24)
        + along(f, 26);
    let y = along(f, 15) + along(f, 16) + along(f, 17) - along(f, 18) - along(f, 19) - along(f, 20)
        + along(f, 24)
        + along(f, 25)
        + along(f, 26);
    let z = along(f, 18)
        + along(f, 19)
        + along(f, 20)
        + along(f, 21)
        + along(f, 22)
        + along(f, 23)
        + along(f, 24)
        + along(f, 25)
        + along(f, 26);
    let inverse = (1.0 + drho).inverse();
    (drho, [x * inverse, y * inverse, z * inverse])
}

/// A third-order cumulant relaxed at a rate, with the limiter.
#[inline(always)]
fn relaxed<V: Eight>(value: Lanes<V>, rate: f32) -> Lanes<V> {
    let limited = rate + (1.0 - rate) * value.share(LIMIT);
    value - limited * value
}

/// Two third-order cumulants, their sum and their difference relaxed at rates
/// of their own.
#[inline(always)]
fn relaxed_pair<V: Eight>(p: Lanes<V>, q: Lanes<V>, rates: &Rates) -> (Lanes<V>, Lanes<V>) {
    let sum = relaxed(p + q, rates.third_sum);
    let difference = relaxed(p - q, rates.third_difference);
    (0.5 * (sum + difference), 0.5 * (sum - difference))
}

/// Collides the cells: the arriving populations less their weights become
/// the leaving ones. Returns the density less 1 and the velocity, which the
/// collision does not change.
#[inline(always)]
pub(crate) fn collide<V: Eight>(m: &mut [Lanes<V>; Q], rates: &Rates) -> (Lanes<V>, [Lanes<V>; 3]) {
    let (drho, u) = macros(m);
    relax(m, rates, drho, u, [Lanes::zero(); 3]);
    (drho, u)
}

/// What pushes the cells' air (mitcad#6431): warm air's lift, a fan, and
/// the resistance of a vent.
#[derive(Clone, Copy)]
pub(crate) struct Push<V> {
    /// Cells per step squared.
    pub along: [Lanes<V>; 3],
    /// The resistance slows the air by this times its speed squared; none
    /// where no cell has one.
    pub resistance: Option<Lanes<V>>,
}

/// [`collide`] with a push. The velocity is the one halfway through the step
/// (Guo, Zheng and Shi, Phys. Rev. E 65 (2002) 046308): half the push before
/// the collision, half after it, which the first moments in the frame of that
/// velocity are. The resistance follows the velocity it makes, solved for
/// exactly (Guo and Zhao, Phys. Rev. E 66 (2002) 036304), so a strong one
/// stays stable.
#[inline(always)]
pub(crate) fn collide_pushed<V: Eight>(
    m: &mut [Lanes<V>; Q],
    rates: &Rates,
    push: &Push<V>,
) -> (Lanes<V>, [Lanes<V>; 3]) {
    let (drho, before) = macros(m);
    // Written out: a build without link-time optimisation leaves a call for
    // each of an array's closures.
    let mut u = [
        before[0] + 0.5 * push.along[0],
        before[1] + 0.5 * push.along[1],
        before[2] + 0.5 * push.along[2],
    ];
    if let Some(resistance) = push.resistance {
        let (r, along) = (resistance.values(), u.map(Lanes::values));
        let share = Lanes::load(&std::array::from_fn(|lane| {
            let speed = along.iter().map(|v| v[lane] * v[lane]).sum::<f32>().sqrt();
            1.0 / (0.5 + (0.25 + 0.5 * r[lane] * speed).sqrt())
        }));
        u = u.map(|v| v * share);
    }
    let rho = 1.0 + drho;
    let half = [
        rho * (u[0] - before[0]),
        rho * (u[1] - before[1]),
        rho * (u[2] - before[2]),
    ];
    relax(m, rates, drho, u, half);
    (drho, u)
}

/// The collision in the frame of velocity `u`; `first_moments`: the first moments
/// after it.
#[inline(always)]
fn relax<V: Eight>(
    m: &mut [Lanes<V>; Q],
    rates: &Rates,
    drho: Lanes<V>,
    [u, v, w]: [Lanes<V>; 3],
    first_moments: [Lanes<V>; 3],
) {
    let rho = 1.0 + drho;
    let over = rho.inverse();
    // Forwards: Z, Y, X; no moment above the third order is needed.
    for j in 0..3 {
        for i in 0..3 {
            let k = ALONG[i] * ALONG[j];
            forward(m, [at(i, j, 0), at(i, j, 1), at(i, j, 2)], w, k);
        }
    }
    for (c, moment) in MOMENT.iter().enumerate() {
        for (i, along) in ALONG.iter().enumerate() {
            forward(
                m,
                [at(i, 0, c), at(i, 1, c), at(i, 2, c)],
                v,
                along * moment,
            );
        }
    }
    for c in 0..3 {
        for b in 0..3 {
            if b + c <= 3 {
                let k = MOMENT[b] * MOMENT[c];
                forward(m, [at(0, b, c), at(1, b, c), at(2, b, c)], u, k);
            }
        }
    }

    // Second order.
    let w1 = rates.shear;
    let keep = 1.0 - w1;
    let xy = keep * m[at(1, 1, 0)];
    let xz = keep * m[at(1, 0, 1)];
    let yz = keep * m[at(0, 1, 1)];
    let (a, b, c) = (m[at(2, 0, 0)], m[at(0, 2, 0)], m[at(0, 0, 2)]);
    let (ab, ac) = (a - b, a - c);
    let du = -((0.5 * over) * (w1 * (ab + ac) + (a + b + c - drho)));
    let dv = du + (1.5 * w1) * (over * ab);
    let dw = du + (1.5 * w1) * (over * ac);
    let (uu, vv, ww) = (u * u, v * v, w * w);
    let shift = (3.0 * (1.0 - 0.5 * w1)) * rho;
    let ab = keep * ab - shift * (uu * du - vv * dv);
    let ac = keep * ac - shift * (uu * du - ww * dw);
    let trace = drho - 1.5 * (rho * (uu * du + vv * dv + ww * dw));
    let third = 1.0 / 3.0;
    let a = third * (trace + ab + ac);
    let b = a - ab;
    let c = a - ac;

    // Third order.
    let (xyy, xzz) = relaxed_pair(m[at(1, 2, 0)], m[at(1, 0, 2)], rates);
    let (xxy, yzz) = relaxed_pair(m[at(2, 1, 0)], m[at(0, 1, 2)], rates);
    let (xxz, yyz) = relaxed_pair(m[at(2, 0, 1)], m[at(0, 2, 1)], rates);
    let xyz = relaxed(m[at(1, 1, 1)], rates.third_mixed);

    // Fourth to sixth order from the lower ones, their cumulants zero.
    let (ta, tb, tc) = (third + a, third + b, third + c);
    let ninth = 1.0 / 9.0;
    let (xy2, xz2, yz2) = (xy * xy, xz * xz, yz * yz);
    let xxyz = over * (ta * yz + 2.0 * (xy * xz));
    let xyyz = over * (tb * xz + 2.0 * (xy * yz));
    let xyzz = over * (tc * xy + 2.0 * (xz * yz));
    let xxyy = over * (a * b + 2.0 * xy2 + third * (a + b) - ninth * drho);
    let xxzz = over * (a * c + 2.0 * xz2 + third * (a + c) - ninth * drho);
    let yyzz = over * (b * c + 2.0 * yz2 + third * (b + c) - ninth * drho);
    let xyyzz = over * (tc * xyy + tb * xzz + 4.0 * (yz * xyz) + 2.0 * (xz * yyz + xy * yzz));
    let xxyzz = over * (tc * xxy + ta * yzz + 4.0 * (xz * xyz) + 2.0 * (yz * xxz + xy * xzz));
    let xxyyz = over * (tb * xxz + ta * yyz + 4.0 * (xy * xyz) + 2.0 * (yz * xxy + xz * xyy));
    let first = 4.0 * (xyz * xyz)
        + (a * yyzz + b * xxzz + c * xxyy)
        + ninth * (a + b + c)
        + third * (yyzz + xxzz + xxyy)
        + 4.0 * (yz * xxyz + xz * xyyz + xy * xyzz)
        + 2.0 * (xyy * xzz + xxy * yzz + xxz * yyz);
    let second = 16.0 * (xy * xz * yz)
        + 4.0 * (xz2 * tb + yz2 * ta + xy2 * tc)
        + 2.0 * (a * b * c + third * (a * b + b * c + a * c) + ninth * (a + b + c));
    let rest = (1.0 / 27.0) * (drho * (1.0 + -drho));
    let xxyyzz = over * (first - over * (second - rest));

    m[at(0, 0, 0)] = drho;
    m[at(1, 0, 0)] = first_moments[0];
    m[at(0, 1, 0)] = first_moments[1];
    m[at(0, 0, 1)] = first_moments[2];
    m[at(2, 0, 0)] = a;
    m[at(0, 2, 0)] = b;
    m[at(0, 0, 2)] = c;
    m[at(1, 1, 0)] = xy;
    m[at(1, 0, 1)] = xz;
    m[at(0, 1, 1)] = yz;
    m[at(1, 2, 0)] = xyy;
    m[at(1, 0, 2)] = xzz;
    m[at(2, 1, 0)] = xxy;
    m[at(0, 1, 2)] = yzz;
    m[at(2, 0, 1)] = xxz;
    m[at(0, 2, 1)] = yyz;
    m[at(1, 1, 1)] = xyz;
    m[at(2, 1, 1)] = xxyz;
    m[at(1, 2, 1)] = xyyz;
    m[at(1, 1, 2)] = xyzz;
    m[at(2, 2, 0)] = xxyy;
    m[at(2, 0, 2)] = xxzz;
    m[at(0, 2, 2)] = yyzz;
    m[at(1, 2, 2)] = xyyzz;
    m[at(2, 1, 2)] = xxyzz;
    m[at(2, 2, 1)] = xxyyz;
    m[at(2, 2, 2)] = xxyyzz;

    // Backwards: X, Y, Z.
    for c in 0..3 {
        for b in 0..3 {
            let k = MOMENT[b] * MOMENT[c];
            backward(m, [at(0, b, c), at(1, b, c), at(2, b, c)], u, k);
        }
    }
    for (c, moment) in MOMENT.iter().enumerate() {
        for (i, along) in ALONG.iter().enumerate() {
            backward(
                m,
                [at(i, 0, c), at(i, 1, c), at(i, 2, c)],
                v,
                along * moment,
            );
        }
    }
    for j in 0..3 {
        for i in 0..3 {
            let k = ALONG[i] * ALONG[j];
            backward(m, [at(i, j, 0), at(i, j, 1), at(i, j, 2)], w, k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lanes::{Base, LANES, plain};
    use crate::lattice::equilibrium;

    /// The leaving populations, the density and the velocity, as bits.
    fn collided<V: Eight>(arriving: &[[f32; LANES]; Q], rates: &Rates) -> Vec<[u32; LANES]> {
        let mut m = [Lanes::<V>::zero(); Q];
        for i in 0..Q {
            m[i] = Lanes::load(&arriving[i]);
        }
        let (drho, [u, v, w]) = collide(&mut m, rates);
        let bits = |lanes: Lanes<V>| lanes.values().map(f32::to_bits);
        m.into_iter().chain([drho, u, v, w]).map(bits).collect()
    }

    /// Every kind of register gives the same flow, to the last bit, and the
    /// collision keeps each cell's mass and momentum.
    #[test]
    fn the_registers_do_not_change_the_flow() {
        // Eight cells' air, each with a velocity and a disturbance of its own.
        let arriving: [[f32; LANES]; Q] = std::array::from_fn(|i| {
            std::array::from_fn(|cell| {
                let k = cell as f64;
                let u = [0.01 * k, 0.03 - 0.008 * k, -0.05 + 0.011 * k];
                let off = 1e-3 * ((7 * i + 3 * cell) as f64).sin();
                (equilibrium(i, 0.002 * k - 0.005, u) + off) as f32
            })
        });
        let rates = Rates::of_viscosity(0.01);
        let expected = collided::<plain::Array>(&arriving, &rates);
        assert!(collided::<Base>(&arriving, &rates) == expected);
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx") {
            assert!(collided::<crate::lanes::Wide>(&arriving, &rates) == expected);
        }
        for cell in 0..LANES {
            let mass = |of: &dyn Fn(usize) -> f32| (0..Q).map(|i| f64::from(of(i))).sum::<f64>();
            let before = mass(&|i| arriving[i][cell]);
            let after = mass(&|i| f32::from_bits(expected[i][cell]));
            assert!((after - before).abs() < 5e-6, "{before} to {after}");
            for d in 0..3 {
                let along = |i: usize| crate::lattice::direction(i)[d] as f32;
                let before = mass(&|i| along(i) * arriving[i][cell]);
                let after = mass(&|i| along(i) * f32::from_bits(expected[i][cell]));
                assert!((after - before).abs() < 5e-6, "{before} to {after}");
            }
        }
    }
}
