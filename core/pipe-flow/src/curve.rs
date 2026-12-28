// SPDX-License-Identifier: MIT
//! A curve through published points that is monotone between them (Fritsch
//! and Carlson, SIAM J. Numer. Anal. 17 (1980) 238-246, with the weighted
//! harmonic mean of Fritsch and Butland): it passes through every point and
//! never swings beyond two neighbours, so no pump gets a hump its maker did
//! not draw. Beyond its ends it goes on straight, for a solver to converge
//! by; [`Curve::covers`] says whether a place is between the points.

/// A curve through points whose places rise.
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    x: Vec<f64>,
    y: Vec<f64>,
    slope: Vec<f64>,
}

/// The slope at an end of three points, kept from overshooting.
fn end_slope(h0: f64, h1: f64, d0: f64, d1: f64) -> f64 {
    let slope = ((2.0 * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
    if slope * d0 <= 0.0 {
        0.0
    } else if d0 * d1 <= 0.0 && slope.abs() > 3.0 * d0.abs() {
        3.0 * d0
    } else {
        slope
    }
}

impl Curve {
    /// The curve through the points (`x` rising, as many `y`), or why there
    /// is none.
    pub fn new(x: &[f64], y: &[f64]) -> Result<Self, String> {
        if x.len() != y.len() {
            return Err("its columns are not of the same length".to_owned());
        }
        if x.len() < 2 {
            return Err("it has fewer than two points".to_owned());
        }
        if x.iter().chain(y).any(|v| !v.is_finite()) {
            return Err("a point is not a number".to_owned());
        }
        if x.windows(2).any(|w| w[1] <= w[0]) {
            return Err("its points do not rise".to_owned());
        }
        let steps: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect();
        let rises: Vec<f64> = y
            .windows(2)
            .zip(&steps)
            .map(|(w, h)| (w[1] - w[0]) / h)
            .collect();
        let n = x.len();
        let mut slope = vec![0.0; n];
        if n == 2 {
            slope = vec![rises[0]; 2];
        } else {
            slope[0] = end_slope(steps[0], steps[1], rises[0], rises[1]);
            slope[n - 1] = end_slope(steps[n - 2], steps[n - 3], rises[n - 2], rises[n - 3]);
            for i in 1..n - 1 {
                let (before, after) = (rises[i - 1], rises[i]);
                if before * after > 0.0 {
                    let w1 = 2.0 * steps[i] + steps[i - 1];
                    let w2 = steps[i] + 2.0 * steps[i - 1];
                    slope[i] = (w1 + w2) / (w1 / before + w2 / after);
                }
            }
        }
        Ok(Self {
            x: x.to_vec(),
            y: y.to_vec(),
            slope,
        })
    }

    /// The first and the last place of the points.
    pub fn range(&self) -> [f64; 2] {
        [self.x[0], self.x[self.x.len() - 1]]
    }

    /// Whether `x` is between the first and the last point.
    pub fn covers(&self, x: f64) -> bool {
        let [first, last] = self.range();
        let slack = 1e-9 * last.abs().max(1.0);
        x >= first - slack && x <= last + slack
    }

    /// The curve at `x`; beyond the points straight on.
    pub fn at(&self, x: f64) -> f64 {
        let last = self.x.len() - 1;
        if x <= self.x[0] {
            return self.y[0] + self.slope[0] * (x - self.x[0]);
        }
        if x >= self.x[last] {
            return self.y[last] + self.slope[last] * (x - self.x[last]);
        }
        let i = self.x.partition_point(|v| *v <= x) - 1;
        let h = self.x[i + 1] - self.x[i];
        let t = (x - self.x[i]) / h;
        let (t2, t3) = (t * t, t * t * t);
        self.y[i] * (2.0 * t3 - 3.0 * t2 + 1.0)
            + h * self.slope[i] * (t3 - 2.0 * t2 + t)
            + self.y[i + 1] * (3.0 * t2 - 2.0 * t3)
            + h * self.slope[i + 1] * (t3 - t2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_passes_through_its_points_and_never_beyond_two_neighbours() {
        let curve = Curve::new(&[0.0, 1.0, 2.0, 4.0], &[6.0, 6.0, 4.0, 0.0]).unwrap();
        for (x, y) in [(0.0, 6.0), (1.0, 6.0), (2.0, 4.0), (4.0, 0.0)] {
            assert!((curve.at(x) - y).abs() < 1e-12, "{x}");
        }
        for i in 0..=100 {
            let y = curve.at(f64::from(i) / 100.0);
            assert!((y - 6.0).abs() < 1e-12, "{y}");
        }
        assert!(curve.covers(4.0) && !curve.covers(4.1) && !curve.covers(-0.1));
    }

    #[test]
    fn two_points_are_a_straight_line_also_beyond_them() {
        let line = Curve::new(&[0.0, 2.0], &[1.0, 5.0]).unwrap();
        for (x, y) in [(-1.0, -1.0), (0.5, 2.0), (3.0, 7.0)] {
            assert!((line.at(x) - y).abs() < 1e-12, "{x}");
        }
    }

    #[test]
    fn points_that_do_not_rise_are_refused() {
        assert!(Curve::new(&[0.0, 1.0, 1.0], &[0.0, 1.0, 2.0]).is_err());
        assert!(Curve::new(&[0.0], &[0.0]).is_err());
        assert!(Curve::new(&[0.0, 1.0], &[0.0]).is_err());
        assert!(Curve::new(&[0.0, f64::NAN], &[0.0, 1.0]).is_err());
    }
}
