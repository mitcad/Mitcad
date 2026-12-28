// SPDX-License-Identifier: MIT
//! Cubic splines through curves that are computed point by point, as the
//! airfoil sections are fitted (`mitcad_sketch::airfoil::section`): exact
//! points and end derivatives, and a span halved until the curve is within
//! the tolerance. Several curves are fitted on the same knots.

use std::collections::HashMap;

use mitcad_model_base::profile::SegmentGeometry;
use mitcad_model_base::segments::NamedSegment;
use mitcad_sketch::airfoil::spline::{clamped_knots, curve, distance_near, interpolate};
use mitcad_sketch::geometry::Nurbs;
use mitcad_vec3::vec2::{Vec2, add, scale};

/// A point of a curve by its parameter.
pub(crate) type CurveFn<'a> = &'a dyn Fn(f64) -> Result<Vec2, String>;

/// Where a span is compared with the curve, as shares of the span.
const SAMPLES: [f64; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];

/// The most control points of one curve.
const MAX_CONTROL: usize = 400;

/// The derivative at `a` of a curve on the span from `a` to `b`, from five
/// points in its nearest quarter (one-sided, of the fourth order).
fn derivative(
    at: &mut dyn FnMut(f64) -> Result<Vec2, String>,
    a: f64,
    b: f64,
) -> Result<Vec2, String> {
    const PARTS: [f64; 5] = [-25.0, 48.0, -36.0, 16.0, -3.0];
    let step = (b - a) / 16.0;
    let mut sum = [0.0; 2];
    for (i, part) in PARTS.iter().enumerate() {
        let p = at(a + i as f64 * step)?;
        sum = add(sum, scale(p, part / (12.0 * step)));
    }
    Ok(sum)
}

/// The splines of `curves` on common knots, each within `tolerance` of its
/// curve. `stations` are the first knots, from the first to the last
/// parameter.
pub(crate) fn fit(
    curves: &[CurveFn<'_>],
    mut stations: Vec<f64>,
    tolerance: f64,
) -> Result<Vec<Nurbs>, String> {
    let mut known: Vec<HashMap<u64, Vec2>> = vec![HashMap::new(); curves.len()];
    loop {
        let knots = clamped_knots(&stations);
        let mut wide: Vec<usize> = Vec::new();
        let mut splines = Vec::with_capacity(curves.len());
        for (f, known) in curves.iter().zip(&mut known) {
            let mut at = |t: f64| -> Result<Vec2, String> {
                if let Some(p) = known.get(&t.to_bits()) {
                    return Ok(*p);
                }
                let p = f(t)?;
                known.insert(t.to_bits(), p);
                Ok(p)
            };
            let points: Vec<Vec2> = stations
                .iter()
                .map(|s| at(*s))
                .collect::<Result<_, String>>()?;
            let last = stations.len() - 1;
            let start = derivative(&mut at, stations[0], stations[1])?;
            let end = derivative(&mut at, stations[last], stations[last - 1])?;
            let spline = curve(interpolate(&stations, &points, start, end), knots.clone());
            for (i, w) in stations.windows(2).enumerate() {
                for share in SAMPLES {
                    let t = w[0] + (w[1] - w[0]) * share;
                    let away = distance_near(&spline, at(t)?, t);
                    // Not a number is never within the tolerance.
                    if !(away.is_finite() && away <= tolerance) {
                        wide.push(i);
                        break;
                    }
                }
            }
            splines.push(spline);
        }
        if wide.is_empty() {
            return Ok(splines);
        }
        wide.sort_unstable();
        wide.dedup();
        if stations.len() + wide.len() + 2 > MAX_CONTROL {
            return Err(
                "a rib's outline bends too sharply to be drawn within its tolerance: change the \
                 skin allowances a little"
                    .to_owned(),
            );
        }
        let middles: Vec<f64> = wide
            .iter()
            .map(|i| 0.5 * (stations[*i] + stations[i + 1]))
            .collect();
        stations.extend(middles);
        stations.sort_by(f64::total_cmp);
    }
}

/// Stations from `from` to `to` with those of `knots` between them that are
/// not too near an end.
pub(crate) fn stations_between(knots: &[f64], from: f64, to: f64) -> Vec<f64> {
    let least = 0.02 * (to - from);
    let mut stations = vec![from];
    stations.extend(
        knots
            .iter()
            .copied()
            .filter(|k| *k > from + least && *k < to - least),
    );
    stations.push(to);
    stations
}

/// A spline as a segment of a profile.
pub(crate) fn segment(name: String, spline: &Nurbs) -> NamedSegment {
    let (knots, multiplicities) = spline.distinct_knots();
    NamedSegment {
        name,
        geometry: SegmentGeometry::BSpline {
            degree: spline.degree as u32,
            poles: spline.control.clone(),
            weights: spline.weights.clone(),
            knots,
            multiplicities,
            periodic: false,
        },
    }
}

/// A straight segment.
pub(crate) fn line(name: impl Into<String>, start: Vec2, end: Vec2) -> NamedSegment {
    NamedSegment {
        name: name.into(),
        geometry: SegmentGeometry::Line { start, end },
    }
}

/// The name of the `i`-th of several of a kind: `upper`, `upper2`, ….
pub(crate) fn numbered(name: &str, i: usize) -> String {
    if i == 0 {
        name.to_owned()
    } else {
        format!("{name}{}", i + 1)
    }
}
