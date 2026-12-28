// SPDX-License-Identifier: MIT
//! An elliptical panel's chord (`docs/wings.md`, "Chord distribution"): an
//! arc of an ellipse whose axis is the panel's wider end, and where along it
//! the sections go that a face's spline runs through.
//!
//! With `t` the place on the arc, from `a` to `b`, evenly by the share `s` of
//! the span, the square of the chord goes from the inner end's to the outer
//! end's by `(t² − a²) / (b² − a²)`, which is `s (a + t) / (a + b)`: nothing
//! cancels however short a part of the arc is.

use std::f64::consts::PI;

/// The chord along a panel's span.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ChordArc {
    /// Where on the arc the panel's ends are.
    ends: [f64; 2],
    chords: [f64; 2],
}

impl ChordArc {
    /// Between the inner and the outer end's chord; without `ends` the whole
    /// arc, from the wider to the narrower one.
    pub fn new(ends: Option<[f64; 2]>, chords: [f64; 2]) -> Self {
        let whole = if chords[1] > chords[0] {
            [1.0, 0.0]
        } else {
            [0.0, 1.0]
        };
        Self {
            ends: ends.unwrap_or(whole),
            chords,
        }
    }

    /// How much the chord's square grows over the panel, by the sum of the
    /// places on the arc.
    fn growth(&self) -> f64 {
        let ([a, b], [inner, outer]) = (self.ends, self.chords);
        (outer - inner) * (outer + inner) / (a + b)
    }

    /// The chord's square at a share of the span, and half its derivative.
    fn square(&self, share: f64) -> (f64, f64) {
        let ([a, b], growth) = (self.ends, self.growth());
        let t = a + share * (b - a);
        (
            self.chords[0] * self.chords[0] + share * (a + t) * growth,
            t * growth,
        )
    }

    /// The chord at a share of the span and its derivative by the share.
    pub fn at(&self, share: f64) -> (f64, f64) {
        let (square, slope) = self.square(share);
        let chord = if share <= 0.0 {
            self.chords[0]
        } else if share >= 1.0 {
            self.chords[1]
        } else {
            square.sqrt()
        };
        (chord, slope / chord)
    }

    /// The mean chord: the integral of the square root of a quadratic.
    pub fn mean(&self) -> f64 {
        let ([a, b], [inner, outer]) = (self.ends, self.chords);
        // The chord's square is `middle + bend t²`.
        let bend = self.growth() / (b - a);
        if bend == 0.0 {
            return inner;
        }
        let root = bend.abs().sqrt();
        let middle = inner * inner - bend * a * a;
        let turned = if bend < 0.0 {
            (b * root).atan2(outer) - (a * root).atan2(inner)
        } else {
            ((b * root + outer) / (a * root + inner)).ln()
        };
        0.5 * (b * outer - a * inner + middle / root * turned) / (b - a)
    }

    /// The parts of the arc that the two panels have that this one is split
    /// into.
    pub fn split(&self, share: f64) -> [[f64; 2]; 2] {
        let [a, b] = self.ends;
        let t = a + share * (b - a);
        [[a, t], [t, b]]
    }

    /// The fourth root of how large the fourth derivative of a point of the
    /// section can be that turns by `turn` over the span: a cubic spline is
    /// equally far from the panel all along where its spans go with it.
    fn density(&self, share: f64, turn: f64) -> f64 {
        let [a, b] = self.ends;
        let (c, d1) = self.at(share);
        // From `c² = square`, a quadratic, derived again and again.
        let d2 = ((b - a) * self.growth() - d1 * d1) / c;
        let d3 = -3.0 * d1 * d2 / c;
        let d4 = -(4.0 * d1 * d3 + 3.0 * d2 * d2) / c;
        let bound = d4.abs()
            + turn
                * (4.0 * d3.abs() + turn * (6.0 * d2.abs() + turn * (4.0 * d1.abs() + turn * c)));
        bound.sqrt().sqrt()
    }
}

/// Where along a panel its spline's sections go: closer together where the
/// chord bends more.
pub(crate) struct Spread {
    /// Shares of the span, near together at both ends.
    shares: Vec<f64>,
    /// How much of the spans lies before each, 0 to 1.
    before: Vec<f64>,
}

impl Spread {
    pub fn new(arc: &ChordArc, turn: f64) -> Self {
        const STEPS: usize = 512;
        /// The part of the spans that goes evenly, so that none is long where
        /// the density is zero.
        const EVEN: f64 = 0.1;
        let shares: Vec<f64> = (0..=STEPS)
            .map(|i| 0.5 * (1.0 - (PI * i as f64 / STEPS as f64).cos()))
            .collect();
        let density: Vec<f64> = shares.iter().map(|s| arc.density(*s, turn.abs())).collect();
        let mut sum = 0.0;
        let mut before = vec![0.0];
        for (s, d) in shares.windows(2).zip(density.windows(2)) {
            sum += 0.5 * (d[0] + d[1]) * (s[1] - s[0]);
            before.push(sum);
        }
        if sum > 0.0 {
            for (part, share) in before.iter_mut().zip(&shares) {
                *part = (1.0 - EVEN) * *part / sum + EVEN * share;
            }
        } else {
            before.clone_from(&shares);
        }
        Self { shares, before }
    }

    /// The ends of so many spans, as shares of the panel's.
    pub fn places(&self, spans: usize) -> Vec<f64> {
        let mut places = vec![0.0];
        places.extend((1..spans).map(|i| {
            let wanted = i as f64 / spans as f64;
            let next = self
                .before
                .partition_point(|part| *part <= wanted)
                .clamp(1, self.before.len() - 1);
            let (from, to) = (self.before[next - 1], self.before[next]);
            let [a, b] = [self.shares[next - 1], self.shares[next]];
            a + (wanted - from) / (to - from) * (b - a)
        }));
        places.push(1.0);
        places
    }
}
