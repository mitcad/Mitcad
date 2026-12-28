// SPDX-License-Identifier: MIT
//! The splines the wing's faces are made of: cubic curves through exact
//! points with exact derivatives at their ends, on as few knots as a
//! tolerance needs, and the values of a B-spline.

use mitcad_sketch::airfoil::{MAX_CONTROL, interpolate};

/// A value and its derivative.
pub(crate) type Jet<const N: usize> = ([f64; N], [f64; N]);

/// The cubic curve through points at `stations`, its knots once each but
/// the ends' four times.
#[derive(Debug, Clone)]
pub(crate) struct Curve<const N: usize> {
    pub stations: Vec<f64>,
    pub poles: Vec<[f64; N]>,
}

impl<const N: usize> Curve<N> {
    /// Through `f` at `stations`, with its derivatives at the two ends.
    pub fn through(stations: Vec<f64>, f: &dyn Fn(f64) -> Jet<N>) -> Self {
        let values: Vec<Jet<N>> = stations.iter().map(|s| f(*s)).collect();
        let points: Vec<[f64; N]> = values.iter().map(|v| v.0).collect();
        let (start, end) = (values[0].1, values[values.len() - 1].1);
        let poles = interpolate(&stations, &points, start, end);
        Self { stations, poles }
    }

    pub fn mults(&self) -> Vec<u32> {
        clamped(self.stations.len(), 3)
    }

    pub fn eval(&self, t: f64) -> Jet<N> {
        eval(&self.poles, &flat(&self.stations, &self.mults()), t)
    }
}

/// The multiplicities of `count` distinct knots, the ends' `degree + 1`.
pub(crate) fn clamped(count: usize, degree: u32) -> Vec<u32> {
    let mut mults = vec![1; count];
    mults[0] = degree + 1;
    mults[count - 1] = degree + 1;
    mults
}

/// The full knot vector.
pub(crate) fn flat(knots: &[f64], mults: &[u32]) -> Vec<f64> {
    knots
        .iter()
        .zip(mults)
        .flat_map(|(k, m)| std::iter::repeat_n(*k, *m as usize))
        .collect()
}

/// The basis functions of a degree up to 3 that are not zero at `t`: the
/// number of the first, their values and their derivatives. `knots` is the
/// full vector of `poles` poles.
pub(crate) struct Basis {
    pub first: usize,
    pub values: [f64; 4],
    pub slopes: [f64; 4],
}

impl Basis {
    pub fn at(degree: usize, knots: &[f64], poles: usize, t: f64) -> Self {
        let mut span = degree;
        while span + 1 < poles && knots[span + 1] <= t {
            span += 1;
        }
        let mut values = [1.0, 0.0, 0.0, 0.0];
        let mut slopes = [0.0; 4];
        for j in 1..=degree {
            let before = values;
            values = [0.0; 4];
            for r in 0..j {
                let (a, b) = (knots[span + 1 + r - j], knots[span + 1 + r]);
                let weight = before[r] / (b - a);
                values[r] += (b - t) * weight;
                values[r + 1] += (t - a) * weight;
                if j == degree {
                    slopes[r] -= j as f64 * weight;
                    slopes[r + 1] += j as f64 * weight;
                }
            }
        }
        Self {
            first: span - degree,
            values,
            slopes,
        }
    }
}

/// A cubic curve's point and derivative.
pub(crate) fn eval<const N: usize>(poles: &[[f64; N]], knots: &[f64], t: f64) -> Jet<N> {
    let basis = Basis::at(3, knots, poles.len(), t);
    let (mut at, mut slope) = ([0.0; N], [0.0; N]);
    for (i, pole) in poles[basis.first..basis.first + 4].iter().enumerate() {
        for (axis, value) in pole.iter().enumerate() {
            at[axis] += basis.values[i] * value;
            slope[axis] += basis.slopes[i] * value;
        }
    }
    (at, slope)
}

const TOO_FINE: &str = "the wingtip bends too sharply to be drawn within its tolerance: use a \
     longer extension";

/// The most spans [`fitted`] tries.
const MAX_SPANS: usize = 400;

/// The curve of `f` from `from` to `to` on an even number of equal spans, as
/// many as bring `far` (of the curve's value and the exact one) within the
/// tolerance.
pub(crate) fn fitted<const N: usize>(
    [from, to]: [f64; 2],
    tolerance: f64,
    f: &dyn Fn(f64) -> Jet<N>,
    far: &dyn Fn(&[f64; N]) -> f64,
) -> Result<Curve<N>, String> {
    const SAMPLES: usize = 8;
    let mut spans = 4;
    while spans <= MAX_SPANS {
        let mut stations: Vec<f64> = (0..=spans)
            .map(|i| from + (to - from) * i as f64 / spans as f64)
            .collect();
        stations[spans] = to;
        let curve = Curve::through(stations, f);
        let mut worst = 0.0f64;
        for w in curve.stations.windows(2) {
            for i in 1..SAMPLES {
                let t = w[0] + (w[1] - w[0]) * i as f64 / SAMPLES as f64;
                worst = larger(worst, far(&less(&curve.eval(t).0, &f(t).0)));
            }
        }
        if worst <= tolerance {
            return Ok(curve);
        }
        // The distance falls with the fourth power of the spans.
        let more = (spans as f64 / 2.0 * (worst / tolerance).sqrt().sqrt()).ceil();
        spans = if more < MAX_SPANS as f64 {
            (2 * more as usize).max(spans + 2)
        } else {
            MAX_SPANS + 1
        };
    }
    Err(TOO_FINE.to_owned())
}

/// The curve of `f` through `stations`, every span it is farther from than
/// the tolerance halved.
pub(crate) fn refined<const N: usize>(
    mut stations: Vec<f64>,
    tolerance: f64,
    f: &dyn Fn(f64) -> Jet<N>,
    far: &dyn Fn(&[f64; N]) -> f64,
) -> Result<Curve<N>, String> {
    const SAMPLES: [f64; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];
    loop {
        let curve = Curve::through(stations.clone(), f);
        let middles: Vec<f64> = stations
            .windows(2)
            .filter(|w| {
                let worst = SAMPLES
                    .iter()
                    .map(|share| {
                        let t = w[0] + (w[1] - w[0]) * share;
                        far(&less(&curve.eval(t).0, &f(t).0))
                    })
                    .fold(0.0, larger);
                worst > tolerance
            })
            .map(|w| 0.5 * (w[0] + w[1]))
            .collect();
        if middles.is_empty() {
            return Ok(curve);
        }
        stations.extend(middles);
        stations.sort_by(f64::total_cmp);
        if stations.len() + 2 > 2 * MAX_CONTROL {
            return Err(TOO_FINE.to_owned());
        }
    }
}

fn less<const N: usize>(a: &[f64; N], b: &[f64; N]) -> [f64; N] {
    let mut difference = *a;
    for (d, b) in difference.iter_mut().zip(b) {
        *d -= b;
    }
    difference
}

/// The larger distance; not a number is never within a tolerance.
pub(crate) fn larger(a: f64, b: f64) -> f64 {
    if b.is_finite() {
        a.max(b)
    } else {
        f64::INFINITY
    }
}

/// The greatest value of `f` over `stations`, found among eight places a
/// span and then closed in on between that one's neighbors.
pub(crate) fn greatest(stations: &[f64], f: &dyn Fn(f64) -> f64) -> f64 {
    const PIECES: usize = 8;
    let mut places = vec![stations[0]];
    for w in stations.windows(2) {
        places.extend((1..=PIECES).map(|i| w[0] + (w[1] - w[0]) * i as f64 / PIECES as f64));
    }
    let values: Vec<f64> = places.iter().map(|t| f(*t)).collect();
    let mut best = 0;
    for (i, value) in values.iter().enumerate() {
        if *value > values[best] {
            best = i;
        }
    }
    let mut low = places[best.saturating_sub(1)];
    let mut high = places[(best + 1).min(places.len() - 1)];
    for _ in 0..60 {
        let third = (high - low) / 3.0;
        if f(low + third) < f(high - third) {
            low += third;
        } else {
            high -= third;
        }
    }
    values[best].max(f(0.5 * (low + high)))
}
