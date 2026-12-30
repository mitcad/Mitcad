// SPDX-License-Identifier: MIT
//! The filters as polynomials and as passive ladders.
//!
//! A low-pass is `1 / D(s)` with `D` of its family, over its frequency:
//!
//! - **Butterworth** and **Bessel**: 3 dB down at the frequency;
//! - **Linkwitz–Riley** (second and fourth order: two Butterworth filters
//!   in a row; Linkwitz, "Active Crossover Networks for Noncoincident
//!   Drivers", J. Audio Eng. Soc. 24, 1976): 6 dB down there, so that both
//!   ways add to the level of each.
//!
//! The high-pass is the same with `1/s` for `s`. The passive ladder between
//! a source without resistance and a load R has the same `D`: its values are
//! the continued fraction of `D`'s even part over its odd one (Guillemin,
//! "Synthesis of Passive Networks").

use std::f64::consts::{PI, SQRT_2, TAU};

use super::parts::{Network, Part, PartKind, Stage};
use crate::Complex;
use crate::error::{AcousticsError, setup};

/// A family of filters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Butterworth,
    LinkwitzRiley,
    Bessel,
}

/// Which side of its frequency a filter lets through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// What lies below.
    Low,
    /// What lies above.
    High,
}

/// The coefficients of `D(s)`, from s⁰ (always 1) up; none for an order the
/// family has none of.
fn denominator(family: Family, order: usize) -> Option<Vec<f64>> {
    // A Bessel filter's own frequency is where its delay counts; these are
    // the frequencies 3 dB down on that scale, |θ(jw)| = √2 θ(0).
    let bessel = |coefficients: &[f64], scale: f64| -> Vec<f64> {
        let first = coefficients[0];
        let mut power = 1.0;
        coefficients
            .iter()
            .map(|c| {
                let value = c / first * power;
                power *= scale;
                value
            })
            .collect()
    };
    let half = 2.0 * (2.0 + SQRT_2).sqrt() / SQRT_2;
    Some(match (family, order) {
        (Family::Butterworth | Family::Bessel, 1) => vec![1.0, 1.0],
        (Family::Butterworth, 2) => vec![1.0, SQRT_2, 1.0],
        (Family::Butterworth, 3) => vec![1.0, 2.0, 2.0, 1.0],
        (Family::Butterworth, 4) => vec![1.0, half, 2.0 + SQRT_2, half, 1.0],
        (Family::LinkwitzRiley, 2) => vec![1.0, 2.0, 1.0],
        (Family::LinkwitzRiley, 4) => vec![1.0, 2.0 * SQRT_2, 4.0, 2.0 * SQRT_2, 1.0],
        (Family::Bessel, 2) => bessel(&[3.0, 3.0, 1.0], 1.361_654_128_716_13),
        (Family::Bessel, 3) => bessel(&[15.0, 15.0, 6.0, 1.0], 1.755_672_368_681_21),
        (Family::Bessel, 4) => bessel(&[105.0, 105.0, 45.0, 10.0, 1.0], 2.113_917_674_904_22),
        _ => return None,
    })
}

/// A filter's transfer at `x` times its frequency; 1 for an order its
/// family has none of ([`Row::stages`] refuses those).
pub fn transfer(family: Family, order: usize, x: f64, pass: Pass) -> Complex {
    let Some(coefficients) = denominator(family, order) else {
        return Complex::new(1.0, 0.0);
    };
    let s = match pass {
        Pass::Low => Complex::new(0.0, x),
        Pass::High => Complex::new(0.0, x).inv(),
    };
    let whole = coefficients
        .iter()
        .rev()
        .fold(Complex::new(0.0, 0.0), |sum, c| sum * s + *c);
    whole.inv()
}

/// The form of an equalizer band.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandShape {
    /// A peak or a dip.
    Peak,
    /// Everything below.
    LowShelf,
    /// Everything above.
    HighShelf,
}

/// An equalizer band, as the analogue filters behind Bristow-Johnson's
/// "Cookbook formulae for audio EQ biquad filter coefficients" have it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub shape: BandShape,
    /// Its middle (a shelf's half way up), Hz.
    pub frequency: f64,
    /// dB.
    pub gain: f64,
    pub quality: f64,
}

impl Band {
    /// Its transfer at a frequency.
    pub fn transfer(&self, frequency: f64) -> Complex {
        let s = Complex::new(0.0, frequency / self.frequency);
        let a = 10f64.powf(self.gain / 40.0);
        let square = s * s;
        let q = self.quality;
        match self.shape {
            BandShape::Peak => (square + s * (a / q) + 1.0) / (square + s / (a * q) + 1.0),
            BandShape::LowShelf => {
                let middle = s * (a.sqrt() / q);
                (square + middle + a) / (square * a + middle + 1.0) * a
            }
            BandShape::HighShelf => {
                let middle = s * (a.sqrt() / q);
                (square * a + middle + 1.0) / (square + middle + a) * a
            }
        }
    }
}

/// A row of a way as the user picks it. A passive one is made for a load of
/// `load` Ω: the driver's impedance about there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    /// A passive low-pass. Its coils have no resistance yet
    /// ([`wind_coils`]).
    LowPass {
        family: Family,
        order: usize,
        frequency: f64,
        load: f64,
    },
    /// A passive high-pass.
    HighPass {
        family: Family,
        order: usize,
        frequency: f64,
        load: f64,
    },
    /// A passive high-pass at `from` and low-pass at `to` in a row.
    BandPass {
        family: Family,
        order: usize,
        from: f64,
        to: f64,
        load: f64,
    },
    /// Two resistors that take `reduction` dB and keep the load.
    Level { reduction: f64, load: f64 },
    /// A resistor and a capacitor across the driver against its coil's
    /// inductance (Zobel): Re and Le/Re².
    ImpedanceCorrection { resistance: f64, inductance: f64 },
    /// A series circuit across the driver against the peak of its
    /// impedance at a resonance.
    ResonanceCorrection {
        /// The resonance, Hz.
        frequency: f64,
        /// The coil's resistance, Ω.
        resistance: f64,
        /// The driver's Q by its suspension and by its motor there.
        qms: f64,
        qes: f64,
    },
    /// A parallel circuit in the line that takes `depth` dB at its middle.
    Notch {
        frequency: f64,
        depth: f64,
        quality: f64,
        load: f64,
    },
    /// The drivers joined the other way round.
    Inverted,
    /// Active: a low-pass.
    ActiveLowPass {
        family: Family,
        order: usize,
        frequency: f64,
    },
    /// Active: a high-pass.
    ActiveHighPass {
        family: Family,
        order: usize,
        frequency: f64,
    },
    /// Active: a gain, dB.
    Gain(f64),
    /// Active: a delay, s.
    Delay(f64),
    /// Active: an equalizer band.
    Equalizer(Band),
}

/// The normalised ladder of a low-pass from the source to the load: series
/// coils and shunt capacitors in turn, in units of R/ω and 1/(R ω).
fn ladder(family: Family, order: usize) -> Option<Vec<f64>> {
    let d = denominator(family, order)?;
    // `D` has two parts, of the powers of its order's parity and of the
    // other; dividing one by the other takes the value next to the load off
    // each time, `s` times it.
    let mut one: Vec<f64> = d.iter().rev().step_by(2).copied().collect();
    let mut other: Vec<f64> = d.iter().rev().skip(1).step_by(2).copied().collect();
    let mut values = Vec::with_capacity(order);
    for _ in 0..order {
        let value = one[0] / other[0];
        values.push(value);
        let rest: Vec<f64> = (1..one.len())
            .map(|at| one[at] - value * other.get(at).copied().unwrap_or(0.0))
            .collect();
        one = std::mem::replace(&mut other, rest);
    }
    values.reverse();
    Some(values)
}

/// The stages of a passive low-pass or high-pass ladder.
fn passive(
    family: Family,
    order: usize,
    frequency: f64,
    load: f64,
    pass: Pass,
) -> Result<Vec<Stage>, AcousticsError> {
    let Some(values) = ladder(family, order) else {
        return no_such_order(family);
    };
    let speed = TAU * frequency;
    Ok(values
        .iter()
        .enumerate()
        .map(|(place, value)| {
            let in_line = place % 2 == 0;
            let part = match (in_line, pass) {
                (true, Pass::Low) => Part::inductor(value * load / speed, 0.0),
                (true, Pass::High) => Part::capacitor(1.0 / (value * load * speed)),
                (false, Pass::Low) => Part::capacitor(value / (load * speed)),
                (false, Pass::High) => Part::inductor(load / (value * speed), 0.0),
            };
            let network = Network::Part(part);
            if in_line {
                Stage::Series(network)
            } else {
                Stage::Shunt(network)
            }
        })
        .collect())
}

fn no_such_order<T>(family: Family) -> Result<T, AcousticsError> {
    setup(match family {
        Family::LinkwitzRiley => "a Linkwitz-Riley filter is of the second or the fourth order",
        _ => "a filter is of the first to the fourth order",
    })
}

impl Row {
    /// The stages it stands for, from the amplifier to the driver.
    pub fn stages(&self) -> Result<Vec<Stage>, AcousticsError> {
        self.check()?;
        let part = |part: Part| Network::Part(part);
        Ok(match *self {
            Self::LowPass {
                family,
                order,
                frequency,
                load,
            } => passive(family, order, frequency, load, Pass::Low)?,
            Self::HighPass {
                family,
                order,
                frequency,
                load,
            } => passive(family, order, frequency, load, Pass::High)?,
            Self::BandPass {
                family,
                order,
                from,
                to,
                load,
            } => {
                let mut stages = passive(family, order, from, load, Pass::High)?;
                stages.extend(passive(family, order, to, load, Pass::Low)?);
                stages
            }
            Self::Level { reduction, load } => {
                let kept = 10f64.powf(-reduction / 20.0);
                if reduction == 0.0 {
                    return Ok(Vec::new());
                }
                vec![
                    Stage::Series(part(Part::resistor(load * (1.0 - kept)))),
                    Stage::Shunt(part(Part::resistor(load * kept / (1.0 - kept)))),
                ]
            }
            Self::ImpedanceCorrection {
                resistance,
                inductance,
            } => vec![Stage::Shunt(Network::Series(vec![
                part(Part::resistor(resistance)),
                part(Part::capacitor(inductance / (resistance * resistance))),
            ]))],
            Self::ResonanceCorrection {
                frequency,
                resistance,
                qms,
                qes,
            } => {
                // The dual of the driver's own circuit, Bl²/Rms beside
                // Mms/Bl² and Cms Bl²: with it across Re the source sees Re
                // at every frequency.
                let speed = TAU * frequency;
                let around = resistance / qes;
                vec![Stage::Shunt(Network::Series(vec![
                    part(Part::resistor(resistance * (1.0 + qes / qms))),
                    part(Part::inductor(resistance * qes / speed, 0.0)),
                    part(Part::capacitor(around / (resistance * resistance * speed))),
                ]))]
            }
            Self::Notch {
                frequency,
                depth,
                quality,
                load,
            } => {
                if depth == 0.0 {
                    return Ok(Vec::new());
                }
                // The dip of an equalizer band of this Q, whose gain is −A²
                // with A = 10^(depth / 40): the circuit's own Q is Q A.
                let a = 10f64.powf(depth / 40.0);
                let resistance = load * (a * a - 1.0);
                let speed = TAU * frequency;
                let own = quality * a;
                vec![Stage::Series(Network::Parallel(vec![
                    part(Part::resistor(resistance)),
                    part(Part::inductor(resistance / (own * speed), 0.0)),
                    part(Part::capacitor(own / (resistance * speed))),
                ]))]
            }
            Self::Inverted => vec![Stage::Inverted],
            Self::ActiveLowPass {
                family,
                order,
                frequency,
            } => vec![Stage::LowPass {
                family,
                order,
                frequency,
            }],
            Self::ActiveHighPass {
                family,
                order,
                frequency,
            } => vec![Stage::HighPass {
                family,
                order,
                frequency,
            }],
            Self::Gain(gain) => vec![Stage::Gain(gain)],
            Self::Delay(delay) => vec![Stage::Delay(delay)],
            Self::Equalizer(band) => vec![Stage::Equalizer(band)],
        })
    }

    fn check(&self) -> Result<(), AcousticsError> {
        let positive: Vec<f64> = match self {
            Self::LowPass {
                frequency, load, ..
            }
            | Self::HighPass {
                frequency, load, ..
            } => vec![*frequency, *load],
            Self::BandPass { from, to, load, .. } => {
                if from >= to {
                    return setup("a band-pass must end at a higher frequency than it begins");
                }
                vec![*from, *to, *load]
            }
            Self::Level { load, .. } => vec![*load],
            Self::ImpedanceCorrection {
                resistance,
                inductance,
            } => vec![*resistance, *inductance],
            Self::ResonanceCorrection {
                frequency,
                resistance,
                qms,
                qes,
            } => vec![*frequency, *resistance, *qms, *qes],
            Self::Notch {
                frequency,
                quality,
                load,
                ..
            } => vec![*frequency, *quality, *load],
            Self::ActiveLowPass { frequency, .. } | Self::ActiveHighPass { frequency, .. } => {
                vec![*frequency]
            }
            Self::Equalizer(band) => vec![band.frequency, band.quality],
            Self::Inverted | Self::Gain(_) | Self::Delay(_) => vec![],
        };
        if positive.iter().any(|v| !(v.is_finite() && *v > 0.0)) {
            return setup("a filter's frequency, impedance and quality must be over zero");
        }
        let kept = match self {
            Self::Level { reduction, .. } => *reduction,
            Self::Notch { depth, .. } => *depth,
            Self::Delay(delay) => *delay,
            _ => 0.0,
        };
        if !(kept.is_finite() && kept >= 0.0) {
            return setup("a level reduction, a notch's depth and a delay cannot be below zero");
        }
        if let Self::ActiveLowPass { family, order, .. }
        | Self::ActiveHighPass { family, order, .. } = self
            && denominator(*family, *order).is_none()
        {
            return no_such_order(*family);
        }
        Ok(())
    }
}

/// Takes the resistance of a wound coil off the resistor in a row with it
/// ([`Row::ResonanceCorrection`]), so that both together have the one the
/// row was worked out for. Refused when the coil alone has more.
pub fn spare_resistors(stages: &mut [Stage]) -> Result<(), AcousticsError> {
    for stage in stages {
        let (Stage::Series(Network::Series(row)) | Stage::Shunt(Network::Series(row))) = stage
        else {
            continue;
        };
        let wound: f64 = row
            .iter()
            .map(|one| match one {
                Network::Part(part) if part.kind == PartKind::Inductor => part.resistance,
                _ => 0.0,
            })
            .sum();
        for one in row {
            let Network::Part(part) = one else { continue };
            if part.kind != PartKind::Resistor {
                continue;
            }
            if part.value <= wound {
                return setup(
                    "the coil of a resonance correction has more resistance than the whole of it may have: choose a thicker coil wire",
                );
            }
            part.value -= wound;
            break;
        }
    }
    Ok(())
}

/// The resistance of a coil of `inductance` (H) wound of copper wire of
/// `diameter` (m) as Brooks' coil, the winding with the least wire: about
/// `R = 4ρ l / (π d²)` with its length from `L = 1.6994e-6 r N²` (Brooks
/// 1931, r the mean radius, the winding 2r/3 by 2r/3). An estimate to start
/// from; the coil's data sheet is better.
pub fn coil_resistance(inductance: f64, diameter: f64) -> f64 {
    // A turn takes d² of the winding: N = (2r/3)² / d², so r⁵ follows.
    let side: f64 = 2.0 / 3.0;
    let r = (inductance * diameter.powi(4) / (1.6994e-6 * side.powi(4))).powf(0.2);
    let turns = (side * r / diameter).powi(2);
    let length = turns * 2.0 * PI * r;
    1.72e-8 * length / (PI / 4.0 * diameter * diameter)
}

/// Gives every coil of `stages` the resistance of its wire
/// ([`coil_resistance`]). A coil in a row with a resistor, as in a resonance
/// correction, is a part of the resistance wanted there:
/// [`spare_resistors`] takes it off.
pub fn wind_coils(stages: &mut [Stage], diameter: f64) {
    for stage in stages {
        if let Stage::Series(network) | Stage::Shunt(network) = stage {
            network.parts_mut(&mut |part| {
                if part.kind == PartKind::Inductor {
                    part.resistance = coil_resistance(part.value, diameter);
                }
            });
        }
    }
}
