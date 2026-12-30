// SPDX-License-Identifier: MIT
//! Volumes and tunings to suggest for a driver (section B4): the usual
//! closed boxes by the Q of the system (Small 1972), and the vented box
//! whose response is as flat as this driver allows (Small 1973: the fourth
//! order Butterworth response, the quasi-Butterworth third order one below
//! its Q, the Chebyshev one above it).
//!
//! The vented box's response is `s⁴ / (s⁴ + a₃ s³ + a₂ s² + a₁ s + 1)` over
//! `√(fs fb)`, with `h = fb / fs`, `α = Vas / Vb`, the driver's Q in the
//! circuit Qt and the box's Q by its leaks Ql:
//!
//! - `a₁ = 1 / (√h Ql) + √h / Qt`
//! - `a₂ = (α + 1) / h + 1 / (Ql Qt) + h`
//! - `a₃ = 1 / (√h Qt) + √h / Ql`

use std::f64::consts::SQRT_2;

use crate::Complex;
use crate::air::Air;
use crate::driver::Driver;

/// A kind of box to suggest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignmentKind {
    /// Closed, a system Q of 0.5: the shortest ringing, the largest closed
    /// box.
    ClosedCritical,
    /// Closed, a system Q of 0.577: the flattest group delay.
    ClosedBessel,
    /// Closed, a system Q of 0.707: the flattest response.
    ClosedButterworth,
    /// Closed, a system Q of 1: the smallest box, 1.2 dB more at its peak.
    ClosedSmall,
    /// Vented, flat, for a driver with a low Q (QB3).
    VentedQuasiButterworth,
    /// Vented, the flattest there is (B4).
    VentedButterworth,
    /// Vented, for a driver with a high Q: a small even ripple (C4).
    VentedChebyshev,
}

/// A box suggested for a driver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alignment {
    pub kind: AlignmentKind,
    /// The volume of air, m³.
    pub volume: f64,
    /// The box's resonance with the driver: a closed box's system
    /// resonance, a vented box's tuning, Hz.
    pub resonance: f64,
    /// Where the level is 3 dB down, Hz.
    pub lower_limit: f64,
    /// The ripple above that, dB.
    pub ripple: f64,
}

/// The smallest `k` of a Chebyshev response to suggest: about 1 dB of
/// ripple.
const LEAST_K: f64 = 0.35;

/// The largest `a₃` of a quasi-Butterworth response tried: a Qt near 0.1.
const MOST_A3: f64 = 6.0;

/// The boxes to suggest for a driver fed through `source_resistance` (Ω),
/// closed ones first. `box_quality` is the vented box's Q by all its losses
/// (Small measured 5 to 20 and took 7 as usual). A box the driver has none
/// of (a closed one whose Q is below the driver's own) is left out.
pub fn alignments(
    driver: &Driver,
    air: &Air,
    source_resistance: f64,
    box_quality: f64,
) -> Vec<Alignment> {
    let (fs, qt, vas) = (driver.fs(), driver.qts(source_resistance), driver.vas(air));
    let closed = [
        (AlignmentKind::ClosedCritical, 0.5),
        (AlignmentKind::ClosedBessel, 1.0 / 3f64.sqrt()),
        (AlignmentKind::ClosedButterworth, 1.0 / SQRT_2),
        (AlignmentKind::ClosedSmall, 1.0),
    ];
    let mut found: Vec<Alignment> = closed
        .into_iter()
        .filter(|(_, q)| *q > 1.02 * qt)
        .map(|(kind, q)| {
            let resonance = fs * q / qt;
            // |G|² = x⁴ / ((x² − 1)² + x² / Q²) = 1/2.
            let b = 1.0 / (2.0 * q * q) - 1.0;
            let ripple = if q > 1.0 / SQRT_2 + 1e-9 {
                10.0 * (q.powi(4) / (q * q - 0.25)).log10()
            } else {
                0.0
            };
            Alignment {
                kind,
                volume: vas / ((q / qt).powi(2) - 1.0),
                resonance,
                lower_limit: resonance * (b + b.hypot(1.0)).sqrt(),
                ripple,
            }
        })
        .collect();
    found.extend(vented(fs, qt, vas, box_quality));
    found
}

/// The coefficients of a fourth order high-pass.
#[derive(Clone, Copy)]
struct Fourth {
    a1: f64,
    a2: f64,
    a3: f64,
}

impl Fourth {
    /// The quasi-Butterworth response of such an a₃: the powers ω⁶ and ω⁴
    /// of the squared response vanish.
    fn quasi(a3: f64) -> Self {
        let a2 = a3 * a3 / 2.0;
        Self {
            a1: (a2 * a2 + 2.0) / (2.0 * a3),
            a2,
            a3,
        }
    }

    /// The Chebyshev response of such a `k` (1: the Butterworth one).
    fn chebyshev(k: f64) -> Self {
        let d = (k.powi(4) + 6.0 * k * k + 1.0) / 8.0;
        let a1 = k * (4.0 + 2.0 * SQRT_2).sqrt() / d.powf(0.25);
        Self {
            a1,
            a2: (1.0 + k * k * (1.0 + SQRT_2)) / d.sqrt(),
            a3: a1 / d.sqrt() * (1.0 - (1.0 - k * k) / (2.0 * SQRT_2)),
        }
    }

    /// The tuning `h`, the driver's Q and the compliance ratio `α` that
    /// give this response in a box of such a Q.
    fn box_of(&self, box_quality: f64) -> (f64, f64, f64) {
        let loss = 1.0 / box_quality;
        let mut root = (self.a1 / self.a3).sqrt();
        for _ in 0..200 {
            let next = ((self.a1 - loss / root) / (self.a3 - loss * root)).sqrt();
            if !next.is_finite() {
                return (f64::NAN, f64::NAN, f64::NAN);
            }
            root = next;
        }
        let share = (self.a1 - loss / root) / root;
        let h = root * root;
        let alpha = (self.a2 - h - share * loss) * h - 1.0;
        (h, 1.0 / share, alpha)
    }

    /// The size of the response at `x` times `√(fs fb)`.
    fn size(&self, x: f64) -> f64 {
        let s = Complex::new(0.0, x);
        let below = 1.0 + s * (self.a1 + s * (self.a2 + s * (self.a3 + s)));
        x.powi(4) / below.norm()
    }
}

/// The vented box as flat as a driver of such a Q allows; none for one it
/// has no such box for.
fn vented(fs: f64, qt: f64, vas: f64, box_quality: f64) -> Option<Alignment> {
    let flattest = Fourth::chebyshev(1.0);
    let quality = |response: &Fourth| response.box_of(box_quality).1;
    let middle = quality(&flattest);
    let (response, kind) = if (qt / middle - 1.0).abs() < 0.005 {
        (flattest, AlignmentKind::VentedButterworth)
    } else if qt < middle {
        // A higher a₃ is for a lower Q.
        let of = |a3| (Fourth::quasi(a3), quality(&Fourth::quasi(a3)));
        let found = between(of, flattest.a3, MOST_A3, qt)?;
        (found, AlignmentKind::VentedQuasiButterworth)
    } else {
        let of = |k| (Fourth::chebyshev(k), quality(&Fourth::chebyshev(k)));
        let found = between(of, LEAST_K, 1.0, qt)?;
        (found, AlignmentKind::VentedChebyshev)
    };
    let (h, _, alpha) = response.box_of(box_quality);
    if !(alpha > 0.0 && h > 0.0) {
        return None;
    }
    // From far above down to the first place 3 dB below.
    let steps = 4000;
    let place = |step: usize| 10f64.powf(1.5 - 3.0 * step as f64 / steps as f64);
    let first = (0..steps).find(|step| response.size(place(*step)) < 1.0 / SQRT_2)?;
    let peak = (0..first)
        .map(|step| response.size(place(step)))
        .fold(1.0f64, f64::max);
    Some(Alignment {
        kind,
        volume: vas / alpha,
        resonance: h * fs,
        lower_limit: place(first) * fs * h.sqrt(),
        ripple: 20.0 * peak.log10(),
    })
}

/// The response between two parameters whose driver Q is `wanted`; the Q
/// falls as the parameter rises. None when it lies outside.
fn between(
    of: impl Fn(f64) -> (Fourth, f64),
    mut low: f64,
    mut high: f64,
    wanted: f64,
) -> Option<Fourth> {
    let (_, most) = of(low);
    let (_, least) = of(high);
    if !(least <= wanted && wanted <= most) {
        return None;
    }
    for _ in 0..80 {
        let middle = 0.5 * (low + high);
        if of(middle).1 > wanted {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(of(0.5 * (low + high)).0)
}
