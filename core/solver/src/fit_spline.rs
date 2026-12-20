// SPDX-License-Identifier: MIT
//! A spline through points in space outside any sketch (mitcad#4130:
//! Curve Through Points): the interpolation of the sketches' fit point
//! splines ([`crate::spline::interpolate_with`]), so that a curve through
//! points runs as the same points sketched would.

use crate::spline::interpolate_with;

/// A non-rational B-spline: its degree, its full knot vector
/// (`poles.len() + degree + 1` knots, clamped at 0 and 1) and its control
/// points.
#[derive(Debug, Clone, PartialEq)]
pub struct FitSpline {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub poles: Vec<[f64; 3]>,
}

/// The open cubic spline through `points` (two or more, in order; two
/// following each other at the same place give none): chord length
/// parameters, a knot at each inner point, C2 throughout. `start` and
/// `end` are the directions the curve leaves its first point and reaches
/// its last in (unit vectors along the way it runs, their speed that of an
/// automatic tangent); none gives a natural end (no bending there), as a
/// sketch's fit point spline has without a tangent of its own. None when
/// no spline is found (points at one place, a direction not finite).
pub fn fit_spline_through(
    points: &[[f64; 3]],
    start: Option<[f64; 3]>,
    end: Option<[f64; 3]>,
) -> Option<FitSpline> {
    if points.len() < 2 {
        return None;
    }
    let mut tangents = vec![None; points.len()];
    tangents[0] = start;
    tangents[points.len() - 1] = end;
    let fitted = interpolate_with(points, false, &tangents)?;
    if fitted.ctrl.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    Some(FitSpline {
        degree: fitted.basis.degree,
        knots: fitted.basis.knots,
        poles: fitted.ctrl,
    })
}

/// The curve a sketch's fit point spline makes through `points` in its
/// plane (Simplify Spline, mitcad#5550: a fit point's removal tried without
/// solving the sketch): the same interpolation the solve makes
/// ([`crate::System::add_fitted_spline_with_tangents`]), open or `closed`,
/// with each point's own tangent `dC/ds` in `tangents` (by index, none for
/// an automatic one). None where the solve would refuse the points (fewer
/// than two, a closed one fewer than three, two following each other at
/// one place) or a tangent is not finite.
pub fn fitted_spline_2d(
    points: &[[f64; 2]],
    closed: bool,
    tangents: &[Option<[f64; 2]>],
) -> Option<crate::SplineGeometry> {
    if points.len() < 2 {
        return None;
    }
    let fitted = interpolate_with(points, closed, tangents)?;
    if fitted.ctrl.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    Some(crate::SplineGeometry {
        degree: fitted.basis.degree,
        knots: fitted.basis.knots,
        weights: Vec::new(),
        control_points: fitted.ctrl,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The curve's point at `t` by de Boor's algorithm.
    fn at(spline: &FitSpline, t: f64) -> [f64; 3] {
        let p = spline.degree;
        let k = &spline.knots;
        let n = spline.poles.len();
        let mut span = p;
        while span + 1 < n && k[span + 1] <= t {
            span += 1;
        }
        let mut d: Vec<[f64; 3]> = (0..=p).map(|j| spline.poles[span - p + j]).collect();
        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = span - p + j;
                let den = k[i + p + 1 - r] - k[i];
                let a = if den == 0.0 { 0.0 } else { (t - k[i]) / den };
                let before = d[j - 1];
                d[j] = std::array::from_fn(|c| (1.0 - a) * before[c] + a * d[j][c]);
            }
        }
        d[p]
    }

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|c| (a[c] - b[c]).abs() < 1e-7)
    }

    #[test]
    fn runs_through_every_point_in_space() {
        let points = [
            [0.0, 0.0, 0.0],
            [10.0, 5.0, 2.0],
            [20.0, -5.0, 8.0],
            [30.0, 0.0, 0.0],
        ];
        let spline = fit_spline_through(&points, None, None).unwrap();
        assert_eq!(spline.degree, 3);
        assert_eq!(spline.knots.len(), spline.poles.len() + 4);
        assert!(near(spline.poles[0], points[0]));
        assert!(near(*spline.poles.last().unwrap(), points[3]));
        // The knots are the chord length parameters of the inner points.
        for (j, point) in points.iter().enumerate().skip(1).take(2) {
            assert!(near(at(&spline, spline.knots[3 + j]), *point));
        }
    }

    #[test]
    fn an_end_direction_is_the_curves_tangent_there() {
        let points = [[0.0, 0.0, 0.0], [10.0, 0.0, 10.0], [20.0, 0.0, 0.0]];
        let up = [0.0, 0.0, 1.0];
        let spline = fit_spline_through(&points, Some(up), Some([0.0, 0.0, -1.0])).unwrap();
        // The second pole lies straight up from the first: the curve leaves
        // along the direction given; the one before the last straight above
        // the last point.
        let first = spline.poles[1];
        assert!(first[0].abs() < 1e-9 && first[1].abs() < 1e-9 && first[2] > 0.0);
        let last = spline.poles[spline.poles.len() - 2];
        assert!((last[0] - 20.0).abs() < 1e-9 && last[2] > 0.0);
    }

    #[test]
    fn two_points_at_one_place_give_no_spline() {
        assert!(fit_spline_through(&[[1.0, 2.0, 3.0], [1.0, 2.0, 3.0]], None, None).is_none());
        assert!(fit_spline_through(&[[1.0, 2.0, 3.0]], None, None).is_none());
        assert!(
            fit_spline_through(&[[0.0; 3], [1.0, 0.0, 0.0]], Some([f64::NAN; 3]), None).is_none()
        );
    }
}
