// SPDX-License-Identifier: MIT
//! The calculation of a tolerance stack (mitcad#7237): the gap a chain of
//! dimensions in one direction leaves when each is off within its
//! tolerance. A pure function of numbers ([`calculate`]): no document, no
//! kernel, no units (millimetres in the callers).
//!
//! A row's dimension opens the gap (it is added) or closes it (it is taken
//! off), once or, for a coating on both sides, twice: the same dimension
//! counted twice, both off by the same amount. Its tolerance is a signed
//! upper and lower deviation, kept as they are.
//!
//! - **Worst case**: every row at the end of its tolerance that makes the
//!   gap least, and largest.
//! - **Statistical**: root sum of squares about the middle of each
//!   tolerance. A row's standard deviation is half its tolerance's width
//!   over 3 Cpk, so that the tolerance is ±3 standard deviations at Cpk 1.
//!   The range is the mean ±3 standard deviations of the gap (99.73 % of
//!   the assemblies). It takes the rows as independent, normally
//!   distributed and centered on the middle of their tolerance.
//! - **Simulated**: [`StackSettings::tries`] random assemblies, each row
//!   drawn from its own distribution: normal with the statistical method's
//!   standard deviation, or even over the tolerance. The range is what
//!   holds the same 99.73 % of them. The generator starts from a fixed
//!   seed, so that the same input gives the same numbers.

use serde::{Deserialize, Serialize};

/// The fewest and the most random assemblies a simulation makes.
pub const TRIES: std::ops::RangeInclusive<u32> = 1_000..=1_000_000;

/// The random assemblies made when none is said.
pub const DEFAULT_TRIES: u32 = 100_000;

/// The seed of every simulation.
pub const SEED: u64 = 1;

/// The process capability (Cpk) when none is said.
pub const DEFAULT_CPK: f64 = 1.0;

/// The largest process capability taken: more is a mistake.
pub const MOST_CPK: f64 = 10.0;

/// The share of a normal distribution outside three standard deviations,
/// on one side: what the simulated range leaves out at each end.
const TAIL: f64 = 0.001_349_898_031_630_095;

/// A gap this little (mm) past a limit is on it: rounding of the sum.
const ROUNDING: f64 = 1e-9;

/// How a simulated row is spread over its tolerance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Distribution {
    /// Normal about the middle of the tolerance.
    #[default]
    Normal,
    /// Every size of the tolerance as likely.
    Even,
}

/// A dimension of the chain, in numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StackRow {
    /// It opens the gap, else it closes it.
    pub opens: bool,
    /// How many times it counts (a coating on both sides: 2).
    pub times: u32,
    pub nominal: f64,
    /// The signed deviations from the nominal, `upper` >= `lower`.
    pub upper: f64,
    pub lower: f64,
    pub distribution: Distribution,
}

impl StackRow {
    /// The row's factor in the gap: +1, -1, +2, -2.
    fn factor(&self) -> f64 {
        let times = f64::from(self.times);
        if self.opens { times } else { -times }
    }

    /// The middle of its tolerance.
    fn middle(&self) -> f64 {
        self.nominal + (self.upper + self.lower) / 2.0
    }

    /// Half the width of its tolerance.
    fn half(&self) -> f64 {
        (self.upper - self.lower) / 2.0
    }
}

/// What the stack is held against and how it is reckoned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StackSettings {
    /// The least and the largest gap allowed; None: no limit that way.
    pub least: Option<f64>,
    pub largest: Option<f64>,
    pub cpk: f64,
    pub tries: u32,
    pub seed: u64,
}

impl Default for StackSettings {
    fn default() -> Self {
        Self {
            least: None,
            largest: None,
            cpk: DEFAULT_CPK,
            tries: DEFAULT_TRIES,
            seed: SEED,
        }
    }
}

/// A gap's range by one method, against the target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GapRange {
    pub minimum: f64,
    pub maximum: f64,
    /// How much the least gap is under the least allowed, 0 when it is not.
    pub under: f64,
    /// How much the largest gap is over the largest allowed, 0 when it is
    /// not.
    pub over: f64,
    /// Whether the range is within the target; None without a target.
    pub passed: Option<bool>,
}

impl GapRange {
    fn new(minimum: f64, maximum: f64, settings: &StackSettings) -> Self {
        let past = |by: f64| if by > ROUNDING { by } else { 0.0 };
        let under = settings.least.map_or(0.0, |least| past(least - minimum));
        let over = settings
            .largest
            .map_or(0.0, |largest| past(maximum - largest));
        let target = settings.least.is_some() || settings.largest.is_some();
        // + 0.0 turns -0.0 into 0.0.
        Self {
            minimum: minimum + 0.0,
            maximum: maximum + 0.0,
            under,
            over,
            passed: target.then_some(under == 0.0 && over == 0.0),
        }
    }
}

/// A gap's range by a method that knows how the gaps are spread.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpreadGap {
    pub range: GapRange,
    pub mean: f64,
    /// The gaps' standard deviation.
    pub deviation: f64,
    /// The share of the assemblies outside the target, 0 to 1; None without
    /// a target.
    pub outside: Option<f64>,
}

/// The simulated gap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimulatedGap {
    pub gap: SpreadGap,
    /// The least and the largest gap of all the assemblies made.
    pub least_seen: f64,
    pub largest_seen: f64,
    pub tries: u32,
    pub seed: u64,
}

/// How much a row matters: its share of the worst case's range and of the
/// variance of the statistical method, 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowShare {
    /// The row, by its place in the chain.
    pub row: usize,
    pub worst_case: f64,
    pub variance: f64,
}

/// A calculated stack.
#[derive(Debug, Clone, PartialEq)]
pub struct StackResult {
    /// The gap with every dimension at its nominal.
    pub nominal: f64,
    pub worst_case: GapRange,
    pub statistical: SpreadGap,
    pub simulated: SimulatedGap,
    /// Every row's share, the largest first.
    pub shares: Vec<RowShare>,
}

/// The gap of the rows' nominals: those that open it less those that close
/// it.
pub fn nominal_gap(rows: &[StackRow]) -> f64 {
    rows.iter()
        .map(|row| row.factor() * row.nominal)
        .sum::<f64>()
        + 0.0
}

/// Why a process capability is not one.
pub fn check_cpk(cpk: f64) -> Result<(), String> {
    if cpk.is_finite() && cpk > 0.0 && cpk <= MOST_CPK {
        Ok(())
    } else {
        Err(format!(
            "the process capability must be more than 0 and at most {MOST_CPK}, got {cpk}"
        ))
    }
}

/// Why a number of random assemblies is not one the simulation makes.
pub fn check_tries(tries: u32) -> Result<(), String> {
    if TRIES.contains(&tries) {
        Ok(())
    } else {
        Err(format!(
            "the simulation makes from {} to {} assemblies, got {tries}",
            TRIES.start(),
            TRIES.end()
        ))
    }
}

/// Why a target is none: the least gap allowed over the largest.
pub fn check_target(least: Option<f64>, largest: Option<f64>) -> Result<(), String> {
    match (least, largest) {
        (Some(least), Some(largest)) if least > largest => {
            Err("the least gap allowed is more than the largest".to_owned())
        }
        _ => Ok(()),
    }
}

/// The gap of the chain by each method, or why the numbers give none.
pub fn calculate(rows: &[StackRow], settings: &StackSettings) -> Result<StackResult, String> {
    if rows.is_empty() {
        return Err("the tolerance stack has no rows".to_owned());
    }
    check_cpk(settings.cpk)?;
    check_tries(settings.tries)?;
    check_target(settings.least, settings.largest)?;
    for row in rows {
        if ![row.nominal, row.upper, row.lower]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err("a dimension of the tolerance stack is not a number".to_owned());
        }
        if row.upper < row.lower {
            return Err("the upper deviation is less than the lower".to_owned());
        }
    }
    let (mut minimum, mut maximum) = (0.0, 0.0);
    for row in rows {
        let ends = [row.nominal + row.lower, row.nominal + row.upper].map(|v| row.factor() * v);
        minimum += ends[0].min(ends[1]);
        maximum += ends[0].max(ends[1]);
    }
    Ok(StackResult {
        nominal: nominal_gap(rows),
        worst_case: GapRange::new(minimum, maximum, settings),
        statistical: statistical(rows, settings),
        simulated: simulated(rows, settings),
        shares: shares(rows),
    })
}

fn statistical(rows: &[StackRow], settings: &StackSettings) -> SpreadGap {
    let mean = rows
        .iter()
        .map(|row| row.factor() * row.middle())
        .sum::<f64>();
    let deviation = rows
        .iter()
        .map(|row| (row.factor() * row.half() / (3.0 * settings.cpk)).powi(2))
        .sum::<f64>()
        .sqrt();
    let target = settings.least.is_some() || settings.largest.is_some();
    let under = settings
        .least
        .map_or(0.0, |least| tail_past(mean - least, deviation));
    let over = settings
        .largest
        .map_or(0.0, |largest| tail_past(largest - mean, deviation));
    SpreadGap {
        range: GapRange::new(mean - 3.0 * deviation, mean + 3.0 * deviation, settings),
        mean: mean + 0.0,
        deviation,
        outside: target.then_some((under + over).min(1.0)),
    }
}

fn simulated(rows: &[StackRow], settings: &StackSettings) -> SimulatedGap {
    let mut random = Random::new(settings.seed);
    let mut gaps = Vec::with_capacity(settings.tries as usize);
    for _ in 0..settings.tries {
        let gap: f64 = rows
            .iter()
            .map(|row| {
                let half = row.half();
                // A dimension without a tolerance takes no random number.
                let off = if half == 0.0 {
                    0.0
                } else {
                    match row.distribution {
                        Distribution::Normal => random.normal() * half / (3.0 * settings.cpk),
                        Distribution::Even => (2.0 * random.unit() - 1.0) * half,
                    }
                };
                row.factor() * (row.middle() + off)
            })
            .sum();
        gaps.push(gap);
    }
    let count = f64::from(settings.tries);
    let mean = gaps.iter().sum::<f64>() / count;
    let variance = gaps.iter().map(|gap| (gap - mean).powi(2)).sum::<f64>() / (count - 1.0);
    let outside = gaps
        .iter()
        .filter(|gap| {
            settings.least.is_some_and(|least| **gap < least - ROUNDING)
                || settings
                    .largest
                    .is_some_and(|largest| **gap > largest + ROUNDING)
        })
        .count();
    gaps.sort_unstable_by(f64::total_cmp);
    let last = gaps.len() - 1;
    let left_out = (TAIL * count).round() as usize;
    let target = settings.least.is_some() || settings.largest.is_some();
    SimulatedGap {
        gap: SpreadGap {
            range: GapRange::new(gaps[left_out], gaps[last - left_out], settings),
            mean: mean + 0.0,
            deviation: variance.sqrt(),
            outside: target.then_some(outside as f64 / count),
        },
        least_seen: gaps[0] + 0.0,
        largest_seen: gaps[last] + 0.0,
        tries: settings.tries,
        seed: settings.seed,
    }
}

fn shares(rows: &[StackRow]) -> Vec<RowShare> {
    let widths: Vec<f64> = rows
        .iter()
        .map(|row| f64::from(row.times) * row.half())
        .collect();
    let whole = widths.iter().sum::<f64>();
    let squares = widths.iter().map(|w| w * w).sum::<f64>();
    let of = |part: f64, all: f64| if all > 0.0 { part / all } else { 0.0 };
    let mut shares: Vec<RowShare> = widths
        .iter()
        .enumerate()
        .map(|(row, width)| RowShare {
            row,
            worst_case: of(*width, whole),
            variance: of(width * width, squares),
        })
        .collect();
    // (A stable sort: equal rows stay in the chain's order.)
    shares.sort_by(|a, b| b.worst_case.total_cmp(&a.worst_case));
    shares
}

/// The share of a normal distribution past a limit `room` away from its
/// mean, on the limit's side; without any spread all of it or none.
fn tail_past(room: f64, deviation: f64) -> f64 {
    if deviation > 0.0 {
        normal_tail(room / deviation)
    } else if room < -ROUNDING {
        1.0
    } else {
        0.0
    }
}

/// The share of a standard normal distribution over `x`: near the middle by
/// the power series of its integral, in the tail by the integral's
/// continued fraction, so that a share of a few in a million keeps its
/// digits.
fn normal_tail(x: f64) -> f64 {
    if x < 0.0 {
        return 1.0 - normal_tail(-x);
    }
    let density = (-x * x / 2.0).exp() / std::f64::consts::TAU.sqrt();
    if x < 3.0 {
        // x + x³/3 + x⁵/(3·5) + …
        let mut term = x;
        let mut sum = x;
        let mut n = 3.0;
        while term > sum * 1e-17 {
            term *= x * x / n;
            sum += term;
            n += 2.0;
        }
        0.5 - density * sum
    } else {
        // 1/(x + 1/(x + 2/(x + 3/(x + …)))), from the inside out.
        let fraction = (1..=100).rev().fold(x, |below, k| x + f64::from(k) / below);
        density / fraction
    }
}

/// The simulation's random numbers (the SplitMix64 generator: a counter,
/// its bits mixed): the same ones after the same seed on every machine.
struct Random {
    state: u64,
    /// The second of a pair of normal numbers.
    spare: Option<f64>,
}

impl Random {
    fn new(seed: u64) -> Self {
        Self {
            state: seed,
            spare: None,
        }
    }

    fn bits(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// From 0 to less than 1.
    fn unit(&mut self) -> f64 {
        (self.bits() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Of mean 0 and standard deviation 1 (Box and Muller's pairs).
    fn normal(&mut self) -> f64 {
        if let Some(spare) = self.spare.take() {
            return spare;
        }
        // Over 0, for the logarithm.
        let radius = (-2.0 * (1.0 - self.unit()).ln()).sqrt();
        let (sin, cos) = (std::f64::consts::TAU * self.unit()).sin_cos();
        self.spare = Some(radius * sin);
        radius * cos
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(opens: bool, nominal: f64, upper: f64, lower: f64) -> StackRow {
        StackRow {
            opens,
            times: 1,
            nominal,
            upper,
            lower,
            distribution: Distribution::Normal,
        }
    }

    fn close(found: f64, expected: f64, within: f64) {
        assert!(
            (found - expected).abs() <= within,
            "{found} is not {expected} within {within}"
        );
    }

    fn target(least: f64, largest: f64) -> StackSettings {
        StackSettings {
            least: Some(least),
            largest: Some(largest),
            ..StackSettings::default()
        }
    }

    /// The user guide's example: a housing, two bearings, a spacer and a
    /// retaining ring.
    fn guide() -> Vec<StackRow> {
        vec![
            row(true, 52.3, 0.15, -0.15),
            row(false, 15.0, 0.05, -0.05),
            row(false, 20.0, 0.1, -0.1),
            row(false, 15.0, 0.05, -0.05),
            row(false, 2.0, 0.05, -0.05),
        ]
    }

    #[test]
    fn five_symmetric_rows_as_worked_out_by_hand() {
        // 52.3 - 15 - 20 - 15 - 2 = 0.3; the tolerances add to 0.4; the
        // squares 0.0225 + 0.0025 + 0.01 + 0.0025 + 0.0025 = 0.04 = 0.2².
        let result = calculate(&guide(), &target(0.05, 0.6)).unwrap();
        close(result.nominal, 0.3, 1e-9);
        close(result.worst_case.minimum, -0.1, 1e-9);
        close(result.worst_case.maximum, 0.7, 1e-9);
        assert_eq!(result.worst_case.passed, Some(false));
        close(result.worst_case.under, 0.15, 1e-9);
        close(result.worst_case.over, 0.1, 1e-9);
        let statistical = result.statistical;
        close(statistical.range.minimum, 0.1, 1e-9);
        close(statistical.range.maximum, 0.5, 1e-9);
        close(statistical.deviation, 0.2 / 3.0, 1e-9);
        assert_eq!(statistical.range.passed, Some(true));
        // 3.75 and 4.5 standard deviations: 8.842e-5 + 3.398e-6.
        close(statistical.outside.unwrap(), 9.1815e-5, 5e-9);
        // The housing 0.15 of 0.4 and 0.0225 of 0.04; the spacer 0.1 and
        // 0.01; the others 0.05 and 0.0025 each, in the chain's order.
        let shares = &result.shares;
        assert_eq!(
            shares.iter().map(|s| s.row).collect::<Vec<_>>(),
            [0, 2, 1, 3, 4]
        );
        for (share, (worst, variance)) in shares.iter().zip([
            (0.375, 0.5625),
            (0.25, 0.25),
            (0.125, 0.0625),
            (0.125, 0.0625),
            (0.125, 0.0625),
        ]) {
            close(share.worst_case, worst, 1e-9);
            close(share.variance, variance, 1e-9);
        }
    }

    #[test]
    fn a_published_bearing_stack_gives_its_published_result() {
        // "Tolerance Stack Up Analysis: Worst Case vs RSS Methods",
        // section "Worked Example: A Five-Part Bearing Stack", Wevolver,
        // https://www.wevolver.com/article/tolerance-stack-up-analysis-worst-case-vs-rss-methods
        // (as of 18 August 2026): the gap 0.40 mm, by the worst case
        // -0.05 to 0.85 mm, by the root sum of squares ±0.240, 0.16 to
        // 0.64 mm; the variance 69.6 % the housing's, 17.4 % the spacer's,
        // 4.3 % each of the others'; allowed 0.05 to 0.70 mm.
        let rows = [
            row(true, 52.4, 0.2, -0.2),
            row(false, 15.0, 0.05, -0.05),
            row(false, 20.0, 0.1, -0.1),
            row(false, 15.0, 0.05, -0.05),
            row(false, 2.0, 0.05, -0.05),
        ];
        let result = calculate(&rows, &target(0.05, 0.7)).unwrap();
        close(result.nominal, 0.4, 1e-9);
        close(result.worst_case.minimum, -0.05, 1e-9);
        close(result.worst_case.maximum, 0.85, 1e-9);
        assert_eq!(result.worst_case.passed, Some(false));
        let range = result.statistical.range;
        close(range.maximum - result.statistical.mean, 0.24, 5e-4);
        close(range.minimum, 0.16, 5e-3);
        close(range.maximum, 0.64, 5e-3);
        assert_eq!(range.passed, Some(true));
        let percent: Vec<(usize, f64)> = result
            .shares
            .iter()
            .map(|s| (s.row, (s.variance * 1000.0).round() / 10.0))
            .collect();
        assert_eq!(
            percent,
            [(0, 69.6), (2, 17.4), (1, 4.3), (3, 4.3), (4, 4.3)]
        );
    }

    #[test]
    fn unequal_deviations_stay_unequal() {
        // 10 +0.2/0 less 9.8 0/-0.1: the gap 0.2, least 10 - 9.8 = 0.2,
        // largest 10.2 - 9.7 = 0.5; the middles 10.1 and 9.75: 0.35, the
        // halves 0.1 and 0.05: ±sqrt(0.0125).
        let rows = [row(true, 10.0, 0.2, 0.0), row(false, 9.8, 0.0, -0.1)];
        let result = calculate(&rows, &StackSettings::default()).unwrap();
        close(result.nominal, 0.2, 1e-9);
        close(result.worst_case.minimum, 0.2, 1e-9);
        close(result.worst_case.maximum, 0.5, 1e-9);
        close(result.statistical.mean, 0.35, 1e-9);
        close(
            result.statistical.range.minimum,
            0.35 - 0.0125_f64.sqrt(),
            1e-9,
        );
        // Nothing to hold it against.
        assert_eq!(result.worst_case.passed, None);
        assert_eq!(result.statistical.outside, None);
        assert_eq!(result.simulated.gap.outside, None);
    }

    #[test]
    fn a_fit_s_deviations() {
        // Ø25 H7/g6: the hole +0.021/0, the shaft -0.007/-0.020: a
        // clearance of 0.007 to 0.041.
        let class = |opens, code: &str| {
            let (upper, lower) = crate::iso286::deviations(code, 25.0).unwrap();
            row(opens, 25.0, upper, lower)
        };
        let result =
            calculate(&[class(true, "H7"), class(false, "g6")], &target(0.0, 0.05)).unwrap();
        close(result.nominal, 0.0, 1e-12);
        close(result.worst_case.minimum, 0.007, 1e-9);
        close(result.worst_case.maximum, 0.041, 1e-9);
        assert_eq!(result.worst_case.passed, Some(true));
    }

    #[test]
    fn a_coating_counted_twice_is_one_dimension_twice() {
        // 10 ±0.1 less 9 ±0.1 less twice 0.02 ±0.005: 0.96, ±0.21; the
        // squares 0.01 + 0.01 + (2 · 0.005)² = 0.0201, not twice 0.005².
        let mut coating = row(false, 0.02, 0.005, -0.005);
        coating.times = 2;
        let rows = [
            row(true, 10.0, 0.1, -0.1),
            row(false, 9.0, 0.1, -0.1),
            coating,
        ];
        let result = calculate(&rows, &StackSettings::default()).unwrap();
        close(result.nominal, 0.96, 1e-9);
        close(result.worst_case.minimum, 0.75, 1e-9);
        close(result.worst_case.maximum, 1.17, 1e-9);
        close(result.statistical.deviation * 3.0, 0.0201_f64.sqrt(), 1e-9);
    }

    #[test]
    fn general_tolerances_at_the_limits_of_their_ranges() {
        // Class m: 30 ±0.2 and 6 ±0.1, but 30.01 ±0.3 and 6.01 ±0.2.
        let class = |opens, size: f64| {
            let off = crate::iso2768::GeneralClass::M.deviation(size).unwrap();
            row(opens, size, off, -off)
        };
        let width = |a: f64, b: f64| {
            let result = calculate(
                &[class(true, a), class(false, b)],
                &StackSettings::default(),
            )
            .unwrap();
            result.worst_case.maximum - result.worst_case.minimum
        };
        close(width(30.0, 6.0), 0.6, 1e-9);
        close(width(30.01, 6.0), 0.8, 1e-9);
        close(width(30.01, 6.01), 1.0, 1e-9);
    }

    #[test]
    fn a_better_process_narrows_the_statistical_range() {
        let settings = StackSettings {
            cpk: 1.25,
            ..target(0.05, 0.6)
        };
        let result = calculate(&guide(), &settings).unwrap();
        close(result.statistical.range.minimum, 0.3 - 0.16, 1e-9);
        close(result.statistical.range.maximum, 0.3 + 0.16, 1e-9);
        // The worst case does not know of it.
        close(result.worst_case.minimum, -0.1, 1e-9);
    }

    #[test]
    fn the_simulation_agrees_with_the_statistics() {
        // 100000 tries: the mean within 4 standard errors (0.0667 / 316 =
        // 0.00021), the ends of the range within 0.004.
        let result = calculate(&guide(), &target(0.15, 0.6)).unwrap();
        let simulated = result.simulated;
        assert_eq!((simulated.tries, simulated.seed), (DEFAULT_TRIES, SEED));
        close(simulated.gap.mean, 0.3, 0.001);
        close(simulated.gap.deviation, 0.2 / 3.0, 0.001);
        close(simulated.gap.range.minimum, 0.1, 0.004);
        close(simulated.gap.range.maximum, 0.5, 0.004);
        // Under 0.15: 2.25 standard deviations, 1.222 %.
        close(result.statistical.outside.unwrap(), 0.012_224_5, 1e-5);
        close(simulated.gap.outside.unwrap(), 0.012_224_5, 0.0015);
        assert!(simulated.least_seen < simulated.gap.range.minimum);
        assert!(simulated.largest_seen > simulated.gap.range.maximum);
        // The same input, the same numbers.
        assert_eq!(calculate(&guide(), &target(0.15, 0.6)).unwrap(), result);
    }

    #[test]
    fn an_even_row_is_spread_wider_and_ends_at_its_tolerance() {
        let mut even = row(true, 5.0, 0.3, -0.3);
        even.distribution = Distribution::Even;
        let result = calculate(&[even], &StackSettings::default()).unwrap();
        // The standard deviation of an even distribution: half the width
        // over the square root of 3.
        close(result.simulated.gap.deviation, 0.3 / 3.0_f64.sqrt(), 0.001);
        assert!(result.simulated.least_seen >= 4.7);
        assert!(result.simulated.largest_seen <= 5.3);
        close(result.simulated.least_seen, 4.7, 0.001);
        // The statistical method takes every row as normal.
        close(result.statistical.deviation, 0.1, 1e-9);
    }

    #[test]
    fn dimensions_without_any_tolerance_leave_one_gap() {
        let rows = [row(true, 3.0, 0.0, 0.0), row(false, 2.0, 0.0, 0.0)];
        let result = calculate(&rows, &target(1.0, 1.0)).unwrap();
        assert_eq!(result.worst_case.passed, Some(true));
        assert_eq!(result.statistical.outside, Some(0.0));
        assert_eq!(result.simulated.gap.outside, Some(0.0));
        assert!(result.shares.iter().all(|s| s.worst_case == 0.0));
        let missed = calculate(&rows, &target(1.5, 2.0)).unwrap();
        assert_eq!(missed.statistical.outside, Some(1.0));
        close(missed.worst_case.under, 0.5, 1e-12);
    }

    #[test]
    fn the_tail_keeps_its_digits() {
        close(normal_tail(0.0), 0.5, 1e-15);
        close(normal_tail(1.0), 0.158_655_253_931_457, 1e-14);
        close(normal_tail(-1.0), 0.841_344_746_068_543, 1e-14);
        close(normal_tail(3.0), TAIL, 1e-15);
        close(normal_tail(2.999_999_999), TAIL, 1e-11);
        close(normal_tail(6.0) * 1e9, 0.986_587_645, 1e-8);
    }

    #[test]
    fn numbers_that_give_no_gap_are_refused_in_words() {
        let fails = |rows: &[StackRow], settings: StackSettings| {
            calculate(rows, &settings).expect_err("refused")
        };
        assert!(fails(&[], StackSettings::default()).contains("no rows"));
        assert!(fails(&[row(true, 1.0, -0.1, 0.1)], StackSettings::default()).contains("upper"));
        assert!(
            fails(&[row(true, f64::NAN, 0.1, 0.1)], StackSettings::default())
                .contains("not a number")
        );
        assert!(fails(&guide(), target(0.6, 0.1)).contains("more than the largest"));
        for cpk in [0.0, -1.0, 11.0, f64::INFINITY] {
            let settings = StackSettings {
                cpk,
                ..StackSettings::default()
            };
            assert!(fails(&guide(), settings).contains("process capability"));
        }
        let settings = StackSettings {
            tries: 10,
            ..StackSettings::default()
        };
        assert!(fails(&guide(), settings).contains("from 1000 to 1000000"));
    }
}
