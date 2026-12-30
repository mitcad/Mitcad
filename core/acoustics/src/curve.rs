// SPDX-License-Identifier: MIT
//! A curve over frequency, measured or worked out: a level or an impedance
//! with its phase.

use std::f64::consts::TAU;

use crate::Complex;
use crate::air::{ratio, unwrapped_phase};
use crate::error::{AcousticsError, setup};

/// The longest time a measured phase is looked for apart from the model's,
/// either way, s: ten meters of air.
const LONGEST_DELAY: f64 = 0.03;

/// The turn (rad) for each Hz that phases at ascending frequencies share,
/// about: the one that brings them closest together, the smallest of those
/// that do so alike. The frequencies must not be evenly spaced, else delays a
/// whole turn apart look the same.
fn common_delay(places: &[f64], phases: &[Complex]) -> f64 {
    let (Some(first), Some(last)) = (places.first(), places.last()) else {
        return 0.0;
    };
    if last <= first {
        return 0.0;
    }
    let together = |delay: f64| -> f64 {
        places
            .iter()
            .zip(phases)
            .map(|(f, p)| Complex::from_polar(1.0, p.arg() - delay * f))
            .sum::<Complex>()
            .norm()
    };
    // Eight steps over the width of the peak.
    let step = TAU / (8.0 * (last - first));
    let steps = (TAU * LONGEST_DELAY / step).ceil() as u32;
    let mut best = (together(0.0), 0.0);
    for k in 1..=steps {
        for delay in [f64::from(k) * step, -f64::from(k) * step] {
            let own = together(delay);
            if own > 1.02 * best.0 {
                best = (own, delay);
            }
        }
    }
    best.1
}

/// A curve over frequency.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve {
    /// Hz, ascending.
    pub frequencies: Vec<f64>,
    /// At each frequency: dB of a level, Ω of an impedance.
    pub values: Vec<f64>,
    /// Degrees; empty when the curve has none.
    pub phases: Vec<f64>,
}

impl Curve {
    /// A curve of such values, checked: ascending frequencies over zero, a
    /// value for each, and either all phases or none.
    pub fn new(
        frequencies: Vec<f64>,
        values: Vec<f64>,
        phases: Vec<f64>,
    ) -> Result<Self, AcousticsError> {
        let curve = Self {
            frequencies,
            values,
            phases,
        };
        curve.check()?;
        Ok(curve)
    }

    pub(crate) fn check(&self) -> Result<(), AcousticsError> {
        let count = self.frequencies.len();
        if count == 0 {
            return setup("the curve has no points");
        }
        if self.values.len() != count || !(self.phases.is_empty() || self.phases.len() == count) {
            return setup("the curve does not have a value for each of its frequencies");
        }
        let ascending = self.frequencies.windows(2).all(|two| two[1] > two[0]);
        if !ascending || self.frequencies[0] <= 0.0 {
            return setup("the curve's frequencies do not rise from a value over zero");
        }
        let all = [&self.frequencies, &self.values, &self.phases];
        if all.into_iter().flatten().any(|value| !value.is_finite()) {
            return setup("the curve has a value that is not a number");
        }
        Ok(())
    }

    /// Whether `frequency` lies between its first and its last.
    pub fn covers(&self, frequency: f64) -> bool {
        match (self.frequencies.first(), self.frequencies.last()) {
            (Some(first), Some(last)) => (*first..=*last).contains(&frequency),
            _ => false,
        }
    }

    /// Its value and phase (degrees, 0 when it has none) at a frequency,
    /// between two points along the logarithm of frequency, the phase the
    /// short way round; none outside its range.
    pub fn at(&self, frequency: f64) -> Option<(f64, f64)> {
        if !self.covers(frequency) {
            return None;
        }
        let after = self.frequencies.partition_point(|f| *f < frequency);
        let phase = |point: usize| self.phases.get(point).copied().unwrap_or(0.0);
        if self.frequencies[after] == frequency || after == 0 {
            return Some((self.values[after], phase(after)));
        }
        let before = after - 1;
        let (low, high) = (self.frequencies[before], self.frequencies[after]);
        let share = (frequency / low).ln() / (high / low).ln();
        let value = self.values[before] + share * (self.values[after] - self.values[before]);
        let turn = phase(after) - phase(before);
        let turn = turn - 360.0 * (turn / 360.0).round();
        Some((value, phase(before) + share * turn))
    }

    /// A level curve's pressure at a frequency, Pa (rms).
    pub fn pressure_at(&self, frequency: f64) -> Option<Complex> {
        self.at(frequency).map(|(level, phase)| {
            Complex::from_polar(
                crate::air::REFERENCE_PRESSURE * ratio(level),
                phase.to_radians(),
            )
        })
    }

    /// An impedance curve's impedance at a frequency, Ω.
    pub fn impedance_at(&self, frequency: f64) -> Option<Complex> {
        self.at(frequency)
            .map(|(size, phase)| Complex::from_polar(size.max(0.0), phase.to_radians()))
    }

    /// The pressures of a model (Pa, rms) with this measured level curve in
    /// their place from a frequency on, over a third of an octave from one
    /// to the other. None above the curve's last point, where neither is
    /// known. Refused when the curve begins above `from`.
    ///
    /// The levels are taken as measured. A measured phase has the way to the
    /// microphone in it, which no file tells: it is turned and shifted in
    /// time so that it goes on from the model's, by the line that fits their
    /// difference best over the octave around `from`. A curve without phases
    /// keeps the model's.
    pub fn pressures_above(
        &self,
        from: f64,
        frequencies: &[f64],
        model: &[Complex],
    ) -> Result<Vec<Option<Complex>>, AcousticsError> {
        self.check()?;
        let (turn, delay) = self.origin(from, frequencies, model);
        // In time with the model at its own points: between them its phase
        // then no longer turns by the way to the microphone.
        let in_time = Self {
            phases: self
                .phases
                .iter()
                .zip(&self.frequencies)
                .map(|(phase, f)| phase + (turn + delay * f).to_degrees())
                .collect(),
            ..self.clone()
        };
        self.above(from, frequencies, model, &|frequency, modelled| {
            let measured = in_time.pressure_at(frequency)?;
            Some(if self.phases.is_empty() {
                Complex::from_polar(measured.norm(), modelled.arg())
            } else {
                measured
            })
        })
    }

    /// The impedances of a model (Ω) with this measured impedance curve in
    /// their place from a frequency on, as [`Curve::pressures_above`]; its
    /// phase is taken as measured.
    pub fn impedances_above(
        &self,
        from: f64,
        frequencies: &[f64],
        model: &[Complex],
    ) -> Result<Vec<Option<Complex>>, AcousticsError> {
        self.above(from, frequencies, model, &|frequency, modelled| {
            let measured = self.impedance_at(frequency)?;
            Some(if self.phases.is_empty() {
                Complex::from_polar(measured.norm(), modelled.arg())
            } else {
                measured
            })
        })
    }

    fn above(
        &self,
        from: f64,
        frequencies: &[f64],
        model: &[Complex],
        measured: &dyn Fn(f64, Complex) -> Option<Complex>,
    ) -> Result<Vec<Option<Complex>>, AcousticsError> {
        self.check()?;
        if frequencies.len() != model.len() {
            return setup("the model does not have a value for each frequency");
        }
        if !self.covers(from) {
            return setup("the measured curve does not reach the frequency it is to be used from");
        }
        let blended = |frequency: f64, modelled: Complex| {
            if frequency <= from {
                return Some(modelled);
            }
            let measured = measured(frequency, modelled)?;
            let share = 3.0 * (frequency / from).log2();
            if share >= 1.0 || modelled.norm() == 0.0 {
                return Some(measured);
            }
            // The levels and the phases, the short way round.
            let step = measured / modelled;
            Some(modelled * Complex::from_polar(step.norm().powf(share), share * step.arg()))
        };
        Ok(frequencies
            .iter()
            .zip(model)
            .map(|(frequency, modelled)| blended(*frequency, *modelled))
            .collect())
    }

    /// The turn (rad) and the turn for each Hz that take this curve's phase
    /// to a model's around a frequency.
    fn origin(&self, from: f64, frequencies: &[f64], model: &[Complex]) -> (f64, f64) {
        let mut places = Vec::new();
        let mut apart = Vec::new();
        for (frequency, modelled) in frequencies.iter().zip(model) {
            let near = (frequency / from).log2().abs() <= 0.5;
            if let Some(measured) = self.pressure_at(*frequency).filter(|_| near) {
                places.push(*frequency);
                apart.push(modelled * measured.conj());
            }
        }
        // High up the way to the microphone turns the phase by more than half
        // a turn from one frequency to the next: it is taken off roughly
        // first, so that the jumps left are none.
        let way = common_delay(&places, &apart);
        for (frequency, pressure) in places.iter().zip(&mut apart) {
            *pressure *= Complex::from_polar(1.0, -way * frequency);
        }
        let turns: Vec<f64> = unwrapped_phase(&apart)
            .into_iter()
            .map(f64::to_radians)
            .collect();
        let count = turns.len() as f64;
        if turns.is_empty() {
            return (0.0, 0.0);
        }
        let (x, y) = (
            places.iter().sum::<f64>() / count,
            turns.iter().sum::<f64>() / count,
        );
        let wide: f64 = places.iter().map(|f| (f - x) * (f - x)).sum();
        let both: f64 = places
            .iter()
            .zip(&turns)
            .map(|(f, turn)| (f - x) * (turn - y))
            .sum();
        let delay = if wide > 0.0 { both / wide } else { 0.0 };
        (y - delay * x, way + delay)
    }

    /// A level curve of pressures (Pa, rms).
    pub fn of_pressures(frequencies: &[f64], pressures: &[Complex]) -> Self {
        Self {
            frequencies: frequencies.to_vec(),
            values: pressures.iter().map(|p| crate::air::level(*p)).collect(),
            phases: pressures.iter().map(|p| p.arg().to_degrees()).collect(),
        }
    }

    /// An impedance curve (Ω).
    pub fn of_impedances(frequencies: &[f64], impedances: &[Complex]) -> Self {
        Self {
            frequencies: frequencies.to_vec(),
            values: impedances.iter().map(|z| z.norm()).collect(),
            phases: impedances.iter().map(|z| z.arg().to_degrees()).collect(),
        }
    }
}
