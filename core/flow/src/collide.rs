// SPDX-License-Identifier: MIT
//! The collision: the cumulant method on 27 directions of Geier, Schoenherr,
//! Pasquali and Krafczyk, "The cumulant lattice Boltzmann equation in three
//! dimensions: Theory and validation", Comput. Math. Appl. 70 (2015)
//! 507-547. The rest of the solver only calls [`collide`] with a cell's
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

use crate::lanes::Lanes;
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
fn forward(m: &mut [Lanes; Q], [n, z, p]: [usize; 3], u: Lanes, k: f32) {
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
fn backward(m: &mut [Lanes; Q], [n, z, p]: [usize; 3], u: Lanes, k: f32) {
    let (zeroth, first, second) = (m[n], m[z], m[p]);
    let whole = k + zeroth;
    let square = u * u * whole + 2.0 * (u * first) + second;
    let odd = u * whole + first;
    m[n] = 0.5 * (square - odd);
    m[z] = zeroth - square;
    m[p] = 0.5 * (square + odd);
}

/// The density less 1 and the velocity of populations less their weights.
#[inline(always)]
pub fn macros(f: &[Lanes; Q]) -> (Lanes, [Lanes; 3]) {
    // Opposite directions together, so that the small differences are not
    // lost in the sums (appendix J).
    let mut drho = f[13];
    let mut j = [Lanes::ZERO; 3];
    for i in 14..Q {
        let (p, n) = (f[i], f[26 - i]);
        drho = drho + (p + n);
        let d = p - n;
        match i % 3 {
            0 => j[0] = j[0] - d,
            2 => j[0] = j[0] + d,
            _ => {}
        }
        match i / 3 % 3 {
            0 => j[1] = j[1] - d,
            2 => j[1] = j[1] + d,
            _ => {}
        }
        if i / 9 == 2 {
            j[2] = j[2] + d;
        }
    }
    let inverse = (1.0 + drho).inverse();
    (drho, j.map(|v| v * inverse))
}

/// Collides the cells: the arriving populations less their weights become
/// the leaving ones. Returns the density less 1 and the velocity, which the
/// collision does not change.
#[inline(always)]
pub fn collide(m: &mut [Lanes; Q], rates: &Rates) -> (Lanes, [Lanes; 3]) {
    let (drho, [u, v, w]) = macros(m);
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
    let relaxed = |value: Lanes, rate: f32| {
        let limited = rate + (1.0 - rate) * value.share(LIMIT);
        value - limited * value
    };
    let pair = |p: Lanes, q: Lanes| {
        let sum = relaxed(p + q, rates.third_sum);
        let difference = relaxed(p - q, rates.third_difference);
        (0.5 * (sum + difference), 0.5 * (sum - difference))
    };
    let (xyy, xzz) = pair(m[at(1, 2, 0)], m[at(1, 0, 2)]);
    let (xxy, yzz) = pair(m[at(2, 1, 0)], m[at(0, 1, 2)]);
    let (xxz, yyz) = pair(m[at(2, 0, 1)], m[at(0, 2, 1)]);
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
    for (i, value) in [
        (at(1, 0, 0), Lanes::ZERO),
        (at(0, 1, 0), Lanes::ZERO),
        (at(0, 0, 1), Lanes::ZERO),
        (at(2, 0, 0), a),
        (at(0, 2, 0), b),
        (at(0, 0, 2), c),
        (at(1, 1, 0), xy),
        (at(1, 0, 1), xz),
        (at(0, 1, 1), yz),
        (at(1, 2, 0), xyy),
        (at(1, 0, 2), xzz),
        (at(2, 1, 0), xxy),
        (at(0, 1, 2), yzz),
        (at(2, 0, 1), xxz),
        (at(0, 2, 1), yyz),
        (at(1, 1, 1), xyz),
        (at(2, 1, 1), xxyz),
        (at(1, 2, 1), xyyz),
        (at(1, 1, 2), xyzz),
        (at(2, 2, 0), xxyy),
        (at(2, 0, 2), xxzz),
        (at(0, 2, 2), yyzz),
        (at(1, 2, 2), xyyzz),
        (at(2, 1, 2), xxyzz),
        (at(2, 2, 1), xxyyz),
        (at(2, 2, 2), xxyyzz),
    ] {
        m[i] = value;
    }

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
    (drho, [u, v, w])
}
