// SPDX-License-Identifier: MIT
//! How a propeller blade's values run along its radius (mitcad#7254), each
//! as its value and its derivative there. Pure numbers.
//!
//! - [`Monotone`]: the cubic through the stations' values that never goes
//!   beyond two neighboring ones (Fritsch and Butland's slopes): the widest
//!   station is the blade's widest place, and two equal stations keep their
//!   value all the way between them.
//! - [`Twist`]: the chord's angle to the plane of rotation, of a constant
//!   pitch `atan(P / (2 π r))` or through the stations' angles. Over a round
//!   shank it does not turn: from the last circle to the next station it
//!   comes in on a parabola, still at the circle and with its own slope at
//!   the station.

use std::f64::consts::TAU;

/// A value and its derivative.
pub(super) type Rate = [f64; 2];

/// See the module.
#[derive(Debug, Clone)]
pub(super) struct Monotone {
    at: Vec<f64>,
    values: Vec<f64>,
    slopes: Vec<f64>,
}

impl Monotone {
    /// Through `values` at the rising places `at`, one or more.
    pub(super) fn new(at: Vec<f64>, values: Vec<f64>) -> Self {
        let steps: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
        let rises: Vec<f64> = values
            .windows(2)
            .zip(&steps)
            .map(|(w, step)| (w[1] - w[0]) / step)
            .collect();
        let mut slopes = vec![0.0; values.len()];
        for i in 1..rises.len() {
            let (a, b) = (rises[i - 1], rises[i]);
            if a * b > 0.0 {
                let (wa, wb) = (2.0 * steps[i] + steps[i - 1], steps[i] + 2.0 * steps[i - 1]);
                slopes[i] = (wa + wb) / (wa / a + wb / b);
            }
        }
        // The ends: the parabola's slope through three, never turning back.
        let end = |near: f64, far: f64, rise: f64, next: f64| {
            let slope = ((2.0 * near + far) * rise - near * next) / (near + far);
            if slope * rise <= 0.0 {
                0.0
            } else if rise * next <= 0.0 && slope.abs() > 3.0 * rise.abs() {
                3.0 * rise
            } else {
                slope
            }
        };
        match rises.len() {
            0 => {}
            1 => slopes.fill(rises[0]),
            n => {
                slopes[0] = end(steps[0], steps[1], rises[0], rises[1]);
                slopes[n] = end(steps[n - 1], steps[n - 2], rises[n - 1], rises[n - 2]);
            }
        }
        Self { at, values, slopes }
    }

    /// At `x`; beyond the last place straight on with its slope, before the
    /// first one likewise.
    pub(super) fn eval(&self, x: f64) -> Rate {
        let last = self.at.len() - 1;
        for end in [0, last] {
            let beyond = x - self.at[end];
            if (end == 0 && beyond <= 0.0) || (end == last && beyond >= 0.0) {
                return [
                    self.values[end] + self.slopes[end] * beyond,
                    self.slopes[end],
                ];
            }
        }
        let i = self.at.partition_point(|a| *a <= x) - 1;
        let step = self.at[i + 1] - self.at[i];
        let t = (x - self.at[i]) / step;
        let (t2, t3) = (t * t, t * t * t);
        let (a, b) = (self.values[i], self.values[i + 1]);
        let (ma, mb) = (self.slopes[i], self.slopes[i + 1]);
        [
            (2.0 * t3 - 3.0 * t2 + 1.0) * a
                + (t3 - 2.0 * t2 + t) * step * ma
                + (3.0 * t2 - 2.0 * t3) * b
                + (t3 - t2) * step * mb,
            6.0 * (t2 - t) * (a - b) / step
                + (3.0 * t2 - 4.0 * t + 1.0) * ma
                + (3.0 * t2 - 2.0 * t) * mb,
        ]
    }
}

/// `3 t² - 2 t³` from 0 to 1 over the length `over`, with its derivative.
pub(super) fn smooth_step(x: f64, over: f64) -> Rate {
    let t = (x / over).clamp(0.0, 1.0);
    [t * t * (3.0 - 2.0 * t), 6.0 * t * (1.0 - t) / over]
}

/// The blade angle's law before the shank.
#[derive(Debug, Clone)]
pub(super) enum TwistLaw {
    /// The way ahead in one turn, mm.
    Pitch(f64),
    Angles(Monotone),
}

impl TwistLaw {
    fn eval(&self, r: f64) -> Rate {
        match self {
            Self::Pitch(pitch) => {
                let k = pitch / TAU;
                [k.atan2(r), -k / (r * r + k * k)]
            }
            Self::Angles(angles) => angles.eval(r),
        }
    }
}

/// See the module.
#[derive(Debug, Clone)]
pub(super) struct Twist {
    pub(super) law: TwistLaw,
    /// The radii of the shank's last circle and of the station after it.
    pub(super) shank: Option<[f64; 2]>,
}

impl Twist {
    pub(super) fn eval(&self, r: f64) -> Rate {
        match self.shank {
            Some([circle, station]) if r < station => {
                let [angle, slope] = self.law.eval(station);
                let over = station - circle;
                let way = (r - circle).max(0.0);
                [
                    angle - 0.5 * slope * over + 0.5 * slope * way * way / over,
                    slope * way / over,
                ]
            }
            _ => self.law.eval(r),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The derivative is the value's, by a central difference.
    fn derivative_holds(law: impl Fn(f64) -> Rate, at: &[f64]) {
        for x in at {
            let h = 1e-5;
            let slope = (law(x + h)[0] - law(x - h)[0]) / (2.0 * h);
            assert!((slope - law(*x)[1]).abs() < 1e-6, "{x}: {slope}");
        }
    }

    #[test]
    fn a_monotone_law_stays_between_its_stations() {
        let law = Monotone::new(
            vec![0.0, 10.0, 25.0, 60.0, 90.0],
            vec![8.0, 8.0, 14.0, 26.0, 12.0],
        );
        for (x, value) in [
            (0.0, 8.0),
            (10.0, 8.0),
            (25.0, 14.0),
            (60.0, 26.0),
            (90.0, 12.0),
        ] {
            assert!((law.eval(x)[0] - value).abs() < 1e-12, "{x}");
        }
        // Constant between equal stations, and widest at the widest one.
        for i in 0..=100 {
            assert!((law.eval(f64::from(i) * 0.1)[0] - 8.0).abs() < 1e-12);
        }
        let widest = (0..=900)
            .map(|i| law.eval(f64::from(i) * 0.1)[0])
            .fold(0.0, f64::max);
        assert!((widest - 26.0).abs() < 1e-12, "{widest}");
        assert_eq!(law.eval(60.0)[1], 0.0);
        derivative_holds(|x| law.eval(x), &[-3.0, 12.0, 24.0, 40.0, 77.0, 95.0]);
        // A scaled law is the law scaled.
        let half = Monotone::new(
            vec![0.0, 10.0, 25.0, 60.0, 90.0],
            vec![4.0, 4.0, 7.0, 13.0, 6.0],
        );
        for x in [3.0, 17.0, 45.0, 80.0] {
            assert!((law.eval(x)[0] - 2.0 * half.eval(x)[0]).abs() < 1e-12);
        }
    }

    #[test]
    fn a_shank_does_not_turn() {
        let law = TwistLaw::Pitch(150.0);
        let twist = Twist {
            law: law.clone(),
            shank: Some([20.0, 35.0]),
        };
        // atan(150 / (2 π 60)) = 21.6970 degrees.
        assert!((twist.eval(60.0)[0].to_degrees() - 21.697_0).abs() < 1e-3);
        assert_eq!(twist.eval(60.0), law.eval(60.0));
        assert_eq!(twist.eval(5.0), twist.eval(20.0));
        assert_eq!(twist.eval(12.0)[1], 0.0);
        let [before, after] = [35.0 - 1e-9, 35.0].map(|r| twist.eval(r));
        assert!((before[0] - after[0]).abs() < 1e-8 && (before[1] - after[1]).abs() < 1e-8);
        derivative_holds(|r| twist.eval(r), &[22.0, 28.0, 34.0, 36.0, 90.0]);
    }

    #[test]
    fn a_smooth_step_is_still_at_its_ends() {
        assert_eq!(smooth_step(0.0, 4.0), [0.0, 0.0]);
        assert_eq!(smooth_step(4.0, 4.0), [1.0, 0.0]);
        assert_eq!(smooth_step(2.0, 4.0)[0], 0.5);
        derivative_holds(|x| smooth_step(x, 4.0), &[0.5, 2.0, 3.7]);
    }
}
