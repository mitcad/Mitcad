// SPDX-License-Identifier: MIT
//! What a section measures: its area, the length round it and its greatest
//! thickness.

use mitcad_sketch::airfoil::AirfoilSection;
use mitcad_sketch::geometry::{Nurbs, P2, cross, dist};

use crate::spline::greatest;

/// The outline as a closed polyline, eight pieces a span of the curves.
pub fn polyline(section: &AirfoilSection) -> Vec<P2> {
    const PIECES: usize = 8;
    let side = |spline: &Nurbs| {
        let (knots, _) = spline.distinct_knots();
        let mut points = vec![spline.control[0]];
        for w in knots.windows(2) {
            for i in 1..=PIECES {
                points.push(spline.point(w[0] + (w[1] - w[0]) * i as f64 / PIECES as f64));
            }
        }
        points
    };
    let mut outline = side(&section.lower);
    outline.extend(side(&section.upper).into_iter().rev());
    outline
}

/// The length round a section, by its polyline.
pub fn length_round(section: &AirfoilSection) -> f64 {
    polyline(section).windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// The area inside the outline: half the integral of `x dy - y dx` round
/// it, a polynomial of the fifth degree on each span of the cubic curves,
/// which three Gauss points integrate exactly.
pub fn area(section: &AirfoilSection) -> f64 {
    let outer = 0.6f64.sqrt();
    let gauss = [(-outer, 5.0 / 9.0), (0.0, 8.0 / 9.0), (outer, 5.0 / 9.0)];
    let swept = |spline: &Nurbs| -> f64 {
        let (knots, _) = spline.distinct_knots();
        knots
            .windows(2)
            .map(|w| {
                let (middle, half) = ((w[0] + w[1]) / 2.0, (w[1] - w[0]) / 2.0);
                gauss
                    .iter()
                    .map(|(x, weight)| {
                        let [point, derivative, _] = spline.eval(middle + half * x);
                        weight * half * cross(point, derivative)
                    })
                    .sum::<f64>()
            })
            .sum()
    };
    let closing = section.trailing_edge.map_or(0.0, |[a, b]| cross(a, b));
    (swept(&section.lower) + closing - swept(&section.upper)) / 2.0
}

/// The greatest distance between the points of the two surfaces with the
/// same parameter: of a NACA section, twice its greatest thickness laid off
/// square to the mean line on either side.
pub fn greatest_thickness(section: &AirfoilSection) -> f64 {
    let (stations, _) = section.upper.distinct_knots();
    greatest(&stations, &|u| {
        dist(section.upper.point(u), section.lower.point(u))
    })
}
