// SPDX-License-Identifier: MIT
//! Fitting the crossover's values to a target: least squares of the level's
//! difference in dB by the method of Levenberg and Marquardt (Marquardt,
//! 1963), each value within its limits, the others held; then the parts
//! rounded to values that are sold, those chosen together that keep nearest
//! to the target.

use super::filters::Band;
use super::parts::{PartKind, Series, Stage};
use super::sum::{Sum, SumInput, sum};
use crate::air::{decibels, level};
use crate::curve::Curve;
use crate::dense::solve_real;
use crate::error::{AcousticsError, setup};

/// Which value of a stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// The value of a part of a passive stage, by its place among the
    /// stage's parts.
    Part(usize),
    /// A filter's or a band's frequency.
    Frequency,
    /// A gain or a band's gain, dB.
    Gain,
    /// A band's quality.
    Quality,
    /// A delay, s.
    Delay,
}

/// Where a value of the crossover is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub way: usize,
    pub stage: usize,
    pub value: Value,
}

/// A value to fit, between its limits. What is not named is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuned {
    pub place: Place,
    pub low: f64,
    pub high: f64,
}

impl Tuned {
    /// Whether it moves by ratios: a gain and a delay do not.
    fn by_ratio(&self) -> bool {
        !matches!(self.place.value, Value::Gain | Value::Delay)
    }

    /// Its value at a share of the way from its lower limit to its upper.
    fn at(&self, share: f64) -> f64 {
        if self.by_ratio() {
            self.low * (self.high / self.low).powf(share)
        } else {
            self.low + share * (self.high - self.low)
        }
    }

    fn share(&self, value: f64) -> f64 {
        let share = if self.by_ratio() {
            (value / self.low).ln() / (self.high / self.low).ln()
        } else {
            (value - self.low) / (self.high - self.low)
        };
        if share.is_finite() {
            share.clamp(0.0, 1.0)
        } else {
            0.5
        }
    }
}

/// The level wanted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target {
    /// dB in the middle of the range (on its logarithmic axis); none: as
    /// loud as the drivers can be made to follow the target's shape.
    pub level: Option<f64>,
    /// dB for each octave upwards: 0 flat, negative falling.
    pub slope: f64,
    /// A shape of its own instead, dB; outside its range its ends go on.
    pub curve: Option<Curve>,
}

impl Target {
    /// Its shape at a frequency, 0 dB in the middle of the range.
    pub fn shape(&self, frequency: f64, from: f64, to: f64) -> f64 {
        let middle = (from * to).sqrt();
        match &self.curve {
            Some(curve) => {
                let (Some(first), Some(last)) =
                    (curve.frequencies.first(), curve.frequencies.last())
                else {
                    return 0.0;
                };
                let value = |f: f64| curve.at(f.clamp(*first, *last)).map_or(0.0, |v| v.0);
                value(frequency) - value(middle)
            }
            None => self.slope * (frequency / middle).log2(),
        }
    }
}

/// What to fit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FitProblem {
    /// The crossover to start from.
    pub input: SumInput,
    pub tuned: Vec<Tuned>,
    pub target: Target,
    /// The range of the target, Hz.
    pub from: f64,
    pub to: f64,
    /// How much each point counts; empty: the first one alone (the axis).
    pub weights: Vec<f64>,
    /// The lowest impedance the amplifiers may see, Ω.
    pub least_impedance: Option<f64>,
}

/// The crossover fitted.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    /// The stages of each way.
    pub ways: Vec<Vec<Stage>>,
    /// The value of each of the problem's `tuned`.
    pub values: Vec<f64>,
    /// The difference from the target over the range: its root mean square
    /// and its largest, dB.
    pub error: f64,
    pub largest: f64,
    /// The same root mean square before the fit.
    pub before: f64,
    /// The target's level in the middle of the range, dB.
    pub level: f64,
}

/// The value at a place; none when there is no such value.
fn read(ways: &[Vec<Stage>], place: Place) -> Option<f64> {
    let stage = ways.get(place.way)?.get(place.stage)?;
    match (stage, place.value) {
        (Stage::Series(network) | Stage::Shunt(network), Value::Part(wanted)) => {
            let (mut found, mut at) = (None, 0);
            network.parts(&mut |part| {
                if at == wanted {
                    found = Some(part.value);
                }
                at += 1;
            });
            found
        }
        (
            Stage::LowPass { frequency, .. } | Stage::HighPass { frequency, .. },
            Value::Frequency,
        ) => Some(*frequency),
        (Stage::Gain(gain), Value::Gain) => Some(*gain),
        (Stage::Delay(delay), Value::Delay) => Some(*delay),
        (Stage::Equalizer(band), Value::Frequency) => Some(band.frequency),
        (Stage::Equalizer(band), Value::Gain) => Some(band.gain),
        (Stage::Equalizer(band), Value::Quality) => Some(band.quality),
        _ => None,
    }
}

/// Writes the value at a place that [`read`] finds. A coil's own resistance
/// goes with its value as that of the same wire does
/// ([`super::coil_resistance`]).
fn write(ways: &mut [Vec<Stage>], place: Place, value: f64) {
    let stage = &mut ways[place.way][place.stage];
    match (stage, place.value) {
        (Stage::Series(network) | Stage::Shunt(network), Value::Part(wanted)) => {
            let mut at = 0;
            network.parts_mut(&mut |part| {
                if at == wanted {
                    if part.kind == PartKind::Inductor && part.value > 0.0 {
                        part.resistance *= (value / part.value).powf(0.6);
                    }
                    part.value = value;
                }
                at += 1;
            });
        }
        (
            Stage::LowPass { frequency, .. } | Stage::HighPass { frequency, .. },
            Value::Frequency,
        ) => *frequency = value,
        (Stage::Gain(gain), Value::Gain) => *gain = value,
        (Stage::Delay(delay), Value::Delay) => *delay = value,
        (Stage::Equalizer(Band { frequency, .. }), Value::Frequency) => *frequency = value,
        (Stage::Equalizer(Band { gain, .. }), Value::Gain) => *gain = value,
        (Stage::Equalizer(Band { quality, .. }), Value::Quality) => *quality = value,
        _ => {}
    }
}

/// The kind of the part at a place.
fn kind(ways: &[Vec<Stage>], place: Place) -> Option<PartKind> {
    let Value::Part(wanted) = place.value else {
        return None;
    };
    let stage = ways.get(place.way)?.get(place.stage)?;
    let (Stage::Series(network) | Stage::Shunt(network)) = stage else {
        return None;
    };
    let (mut found, mut at) = (None, 0);
    network.parts(&mut |part| {
        if at == wanted {
            found = Some(part.kind);
        }
        at += 1;
    });
    found
}

/// The pull towards a louder target when its level is free, dB for each
/// dB: enough to choose among equals, too little to bend the curve.
const LOUDER: f64 = 0.02;

/// The differences of one try from the target.
struct Trial {
    /// What the least squares take: weighted differences and penalties.
    residuals: Vec<f64>,
    error: f64,
    largest: f64,
    level: f64,
}

struct Work<'a> {
    problem: &'a FitProblem,
    /// The places of the frequencies within the range, and the shape there.
    within: Vec<(usize, f64)>,
    weights: Vec<f64>,
    /// The loudest level the start gives in the range.
    loudest: f64,
}

impl<'a> Work<'a> {
    fn new(problem: &'a FitProblem) -> Result<Self, AcousticsError> {
        problem.input.check()?;
        if !(problem.from > 0.0 && problem.to > problem.from) {
            return setup("the range of the target must begin over zero and end higher");
        }
        let points = problem.input.ways[0].pressure.len();
        let mut weights = problem.weights.clone();
        if weights.is_empty() {
            weights = vec![1.0];
        }
        weights.resize(points, 0.0);
        if !weights.iter().any(|weight| *weight > 0.0) {
            return setup("the target needs a direction to hold for");
        }
        let within: Vec<(usize, f64)> = problem
            .input
            .frequencies
            .iter()
            .enumerate()
            .filter(|(_, f)| (problem.from..=problem.to).contains(*f))
            .map(|(at, f)| (at, problem.target.shape(*f, problem.from, problem.to)))
            .collect();
        if within.len() < 2 {
            return setup("the drivers have no response in the range of the target");
        }
        for tuned in &problem.tuned {
            let from = if tuned.by_ratio() { 0.0 } else { -f64::MAX };
            if !(tuned.low > from && tuned.high > tuned.low && tuned.high.is_finite()) {
                return setup("a value to fit needs a lower and a higher limit");
            }
        }
        Ok(Self {
            problem,
            within,
            weights,
            loudest: 0.0,
        })
    }

    fn stages(&self) -> Vec<Vec<Stage>> {
        let ways = self.problem.input.ways.iter();
        ways.map(|way| way.stages.clone()).collect()
    }

    fn with(&self, ways: &[Vec<Stage>]) -> Result<Sum, AcousticsError> {
        let mut input = self.problem.input.clone();
        for (way, stages) in input.ways.iter_mut().zip(ways) {
            way.stages.clone_from(stages);
        }
        sum(&input)
    }

    fn try_ways(&self, ways: &[Vec<Stage>]) -> Result<Trial, AcousticsError> {
        let result = self.with(ways)?;
        let mut above = Vec::new();
        for (point, weight) in self.weights.iter().enumerate() {
            if *weight <= 0.0 {
                continue;
            }
            for (at, shape) in &self.within {
                above.push((level(result.pressure[point][*at]) - shape, weight.sqrt()));
            }
        }
        let total: f64 = above.iter().map(|(_, w)| w * w).sum();
        let mean = above.iter().map(|(v, w)| v * w * w).sum::<f64>() / total;
        let goal = self.problem.target.level.unwrap_or(mean);
        let mut residuals: Vec<f64> = above.iter().map(|(v, w)| (v - goal) * w).collect();
        let squares: f64 = residuals.iter().map(|r| r * r).sum();
        let largest = above.iter().map(|(v, _)| (v - goal).abs());
        let largest = largest.fold(0.0f64, f64::max);
        if self.problem.target.level.is_none() {
            residuals.push(LOUDER * (self.loudest - mean) * (residuals.len() as f64).sqrt());
        }
        if let Some(least) = self.problem.least_impedance {
            for channel in &result.impedance {
                for z in channel {
                    let below = decibels(least / z.norm());
                    residuals.push(if below > 0.0 { 3.0 * below } else { 0.0 });
                }
            }
        }
        if residuals.iter().any(|r| !r.is_finite()) {
            return setup("a driver has no sound at a frequency of the target");
        }
        Ok(Trial {
            residuals,
            error: (squares / total).sqrt(),
            largest,
            level: goal,
        })
    }

    fn finished(&self, ways: Vec<Vec<Stage>>, before: f64) -> Result<Fitted, AcousticsError> {
        let trial = self.try_ways(&ways)?;
        let values = self
            .problem
            .tuned
            .iter()
            .map(|tuned| read(&ways, tuned.place).unwrap_or(f64::NAN))
            .collect();
        Ok(Fitted {
            ways,
            values,
            error: trial.error,
            largest: trial.largest,
            before,
            level: trial.level,
        })
    }
}

fn squares(residuals: &[f64]) -> f64 {
    residuals.iter().map(|r| r * r).sum()
}

/// Fits the problem's values. The crossover it starts from counts: a value
/// far off may stay in a valley of its own.
pub fn fit(problem: &FitProblem) -> Result<Fitted, AcousticsError> {
    let mut work = Work::new(problem)?;
    let start = work.stages();
    let mut shares = Vec::with_capacity(problem.tuned.len());
    for tuned in &problem.tuned {
        let Some(value) = read(&start, tuned.place) else {
            return setup("a value to fit is not in the crossover");
        };
        shares.push(tuned.share(value));
    }
    let before = work.try_ways(&start)?;
    work.loudest = before.level + before.largest;
    let before = before.error;
    let of = |shares: &[f64]| {
        let mut ways = start.clone();
        for (tuned, share) in problem.tuned.iter().zip(shares) {
            write(&mut ways, tuned.place, tuned.at(*share));
        }
        ways
    };
    let n = shares.len();
    let mut here = work.try_ways(&of(&shares))?.residuals;
    let mut damping = 1e-3;
    let mut idle = 0;
    for _ in 0..200 {
        if n == 0 || idle >= 3 {
            break;
        }
        // The slopes, by a small step of each value away from its limit.
        let mut slopes = Vec::with_capacity(n);
        for index in 0..n {
            let step = if shares[index] > 0.5 { -1e-5 } else { 1e-5 };
            let mut moved = shares.clone();
            moved[index] += step;
            let there = work.try_ways(&of(&moved))?.residuals;
            let slope: Vec<f64> = there
                .iter()
                .zip(&here)
                .map(|(a, b)| (a - b) / step)
                .collect();
            slopes.push(slope);
        }
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
        let gradient: Vec<f64> = slopes.iter().map(|slope| dot(slope, &here)).collect();
        // A value at a limit that wants past it is held for this step.
        let free: Vec<usize> = (0..n)
            .filter(|&i| {
                !(shares[i] <= 0.0 && gradient[i] > 0.0 || shares[i] >= 1.0 && gradient[i] < 0.0)
            })
            .collect();
        if free.is_empty() {
            break;
        }
        let now = squares(&here);
        let mut better = false;
        while damping < 1e8 {
            let m = free.len();
            let mut normal = vec![0.0; m * m];
            for (row, &i) in free.iter().enumerate() {
                for (column, &j) in free.iter().enumerate() {
                    normal[row * m + column] = dot(&slopes[i], &slopes[j]);
                }
                normal[row * m + row] += damping * (normal[row * m + row] + 1e-9);
            }
            let right: Vec<f64> = free.iter().map(|&i| -gradient[i]).collect();
            let Some(step) = solve_real(&normal, &right) else {
                damping *= 10.0;
                continue;
            };
            let mut moved = shares.clone();
            for (&i, change) in free.iter().zip(&step) {
                moved[i] = (moved[i] + change.clamp(-0.25, 0.25)).clamp(0.0, 1.0);
            }
            let there = work.try_ways(&of(&moved))?.residuals;
            let new = squares(&there);
            if new < now {
                idle = if new > now * (1.0 - 1e-6) {
                    idle + 1
                } else {
                    0
                };
                shares = moved;
                here = there;
                damping = (damping * 0.3).max(1e-9);
                better = true;
                break;
            }
            damping *= 4.0;
        }
        if !better {
            break;
        }
    }
    work.finished(of(&shares), before)
}

/// Which series each kind of part is rounded to; none: kept as it is (a
/// coil wound to its value).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rounding {
    pub resistors: Option<Series>,
    pub inductors: Option<Series>,
    pub capacitors: Option<Series>,
}

impl Default for Rounding {
    /// Resistors to E24, coils and capacitors to E12.
    fn default() -> Self {
        Self {
            resistors: Some(Series::E24),
            inductors: Some(Series::E12),
            capacitors: Some(Series::E12),
        }
    }
}

/// Rounds the fitted parts to values that are sold: each to its nearest
/// first, then one step up or down as long as that brings the whole nearer
/// to the target. The parts that were held stay as they are.
pub fn round_parts(
    problem: &FitProblem,
    fitted: &Fitted,
    rounding: Rounding,
) -> Result<Fitted, AcousticsError> {
    let mut work = Work::new(problem)?;
    work.loudest = fitted.level + fitted.largest;
    let mut ways = fitted.ways.clone();
    let mut parts = Vec::new();
    for tuned in &problem.tuned {
        let series = match kind(&ways, tuned.place) {
            Some(PartKind::Resistor) => rounding.resistors,
            Some(PartKind::Inductor) => rounding.inductors,
            Some(PartKind::Capacitor) => rounding.capacitors,
            None => None,
        };
        if let (Some(series), Some(value)) = (series, read(&ways, tuned.place)) {
            parts.push((tuned, series));
            // The nearest one within the part's limits.
            let sold = [0, -1, 1]
                .map(|steps| series.step(value, steps))
                .into_iter()
                .find(|sold| (tuned.low..=tuned.high).contains(sold))
                .unwrap_or_else(|| series.step(value, 0));
            write(&mut ways, tuned.place, sold);
        }
    }
    let mut now = squares(&work.try_ways(&ways)?.residuals);
    for _ in 0..20 {
        let mut better = false;
        for (tuned, series) in &parts {
            for steps in [-1, 1] {
                let Some(value) = read(&ways, tuned.place) else {
                    continue;
                };
                let sold = series.step(value, steps);
                if !(tuned.low..=tuned.high).contains(&sold) {
                    continue;
                }
                let mut moved = ways.clone();
                write(&mut moved, tuned.place, sold);
                let new = squares(&work.try_ways(&moved)?.residuals);
                if new < now * (1.0 - 1e-9) {
                    (ways, now, better) = (moved, new, true);
                }
            }
        }
        if !better {
            break;
        }
    }
    work.finished(ways, fitted.before)
}
