// SPDX-License-Identifier: MIT
//! Panels without an edge between them (`docs/wings.md`, "Panel
//! transitions"): the values that change along the span, each a cubic of
//! the place on a panel with a slope at either end.
//!
//! What a value does over a row of panels follows from its values at the
//! stations and from the transitions between the panels:
//!
//! - at an end that has an edge, and at the wing's ends, the cubic is
//!   straight (its second derivative is zero);
//! - at a tangent transition the inner panel ends as at an edge, and the
//!   outer one starts with the slope the inner one ends with;
//! - at a smooth one both have one slope and one second derivative.
//!
//! A panel with an edge or a tangent transition at its outer end and an edge
//! at its inner one is therefore the straight one it always was. All values
//! follow the same rule, which is linear in them: a chord that grows evenly
//! over such panels goes on growing evenly.

use mitcad_sketch::airfoil::UnitSection;
use mitcad_sketch::geometry::Nurbs;

use crate::spec::Transition;

/// The values that say where a section is, or how each of them changes for
/// each millimeter along the span.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlaceSlope {
    pub x: f64,
    pub y: f64,
    pub chord: f64,
    pub incidence: f64,
    pub pivot_ratio: f64,
}

/// A panel that bends into a neighbor: the slopes at its two ends.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Flow {
    pub places: [PlaceSlope; 2],
    /// Of the section's poles at their own size, in the chord's directions.
    pub sections: [UnitSection; 2],
}

/// Where a cubic is between its ends: the weights of its values and slopes
/// at both, for its own value and for its slope.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cubic {
    values: [f64; 4],
    slopes: [f64; 4],
}

impl Cubic {
    /// At the share `s` of a panel that is `length` long.
    pub fn at(s: f64, length: f64) -> Self {
        let (s2, s3) = (s * s, s * s * s);
        Self {
            values: [
                1.0 - 3.0 * s2 + 2.0 * s3,
                (s - 2.0 * s2 + s3) * length,
                3.0 * s2 - 2.0 * s3,
                (s3 - s2) * length,
            ],
            slopes: [
                (6.0 * s2 - 6.0 * s) / length,
                1.0 - 4.0 * s + 3.0 * s2,
                (6.0 * s - 6.0 * s2) / length,
                3.0 * s2 - 2.0 * s,
            ],
        }
    }

    /// The value and the slope of the cubic with these values and slopes at
    /// its ends.
    pub fn of(&self, values: [f64; 2], slopes: [f64; 2]) -> (f64, f64) {
        let with = |w: &[f64; 4]| {
            w[0] * values[0] + w[1] * slopes[0] + w[2] * values[1] + w[3] * slopes[1]
        };
        (with(&self.values), with(&self.slopes))
    }
}

/// The slopes at the inner and the outer end of each panel of a value that
/// is `at` the stations; `lengths` are the panels' and `joins` what is
/// between each two of them (None: an edge).
pub(crate) fn slopes(lengths: &[f64], joins: &[Option<Transition>], at: &[f64]) -> Vec<[f64; 2]> {
    let straight = |i: usize| (at[i + 1] - at[i]) / lengths[i];
    let mut found = Vec::with_capacity(lengths.len());
    let mut from = 0;
    // What the panel before gives this one to start with.
    let mut start: Option<f64> = None;
    while from < lengths.len() {
        // The panels up to the next place where no curvature goes over.
        let mut to = from;
        while joins.get(to) == Some(&Some(Transition::Smooth)) {
            to += 1;
        }
        if from == to && start.is_none() {
            found.push([straight(from); 2]);
        } else {
            let ends = row(&lengths[from..=to], &at[from..=to + 1], start);
            found.extend(ends.windows(2).map(|w| [w[0], w[1]]));
        }
        start = match joins.get(to) {
            Some(Some(Transition::Tangent)) => found.last().map(|ends| ends[1]),
            _ => None,
        };
        from = to + 1;
    }
    found
}

/// The slopes at the stations of a row of panels with one curvature on both
/// sides of each station between them: straight at the last station and,
/// without a slope given, at the first.
fn row(lengths: &[f64], at: &[f64], start: Option<f64>) -> Vec<f64> {
    let panels = lengths.len();
    let straight = |i: usize| (at[i + 1] - at[i]) / lengths[i];
    // Each station's equation: before, own, after, right side.
    let mut rows: Vec<[f64; 4]> = Vec::with_capacity(panels + 1);
    rows.push(match start {
        Some(slope) => [0.0, 1.0, 0.0, slope],
        None => [0.0, 2.0, 1.0, 3.0 * straight(0)],
    });
    for i in 1..panels {
        let (inner, outer) = (lengths[i - 1], lengths[i]);
        rows.push([
            outer,
            2.0 * (inner + outer),
            inner,
            3.0 * (outer * straight(i - 1) + inner * straight(i)),
        ]);
    }
    rows.push([1.0, 2.0, 0.0, 3.0 * straight(panels - 1)]);
    for i in 1..rows.len() {
        let before = rows[i - 1];
        let part = rows[i][0] / before[1];
        rows[i][1] -= part * before[2];
        rows[i][3] -= part * before[3];
    }
    let mut slopes = vec![0.0; rows.len()];
    for i in (0..rows.len()).rev() {
        let after = slopes.get(i + 1).copied().unwrap_or(0.0);
        slopes[i] = (rows[i][3] - rows[i][2] * after) / rows[i][1];
    }
    slopes
}

/// Whether the panel `i` bends: one that a smooth transition is at, or whose
/// inner end takes over a slope.
pub(crate) fn bends(joins: &[Option<Transition>], i: usize) -> bool {
    let inner = i
        .checked_sub(1)
        .and_then(|i| joins.get(i).copied().flatten());
    let outer = joins.get(i).copied().flatten();
    inner.is_some() || outer == Some(Transition::Smooth)
}

/// The panels' flows, None for a straight one, from where the stations are
/// and the sections there on a chord of 1.
pub(crate) fn flows(
    lengths: &[f64],
    joins: &[Option<Transition>],
    places: &[PlaceSlope],
    sections: &[UnitSection],
) -> Vec<Option<Flow>> {
    let count = lengths.len();
    if (0..count).all(|i| !bends(joins, i)) {
        return vec![None; count];
    }
    let of = |value: &dyn Fn(usize) -> f64| {
        let at: Vec<f64> = (0..=count).map(value).collect();
        slopes(lengths, joins, &at)
    };
    let x = of(&|i| places[i].x);
    let y = of(&|i| places[i].y);
    let chord = of(&|i| places[i].chord);
    let incidence = of(&|i| places[i].incidence);
    let pivot = of(&|i| places[i].pivot_ratio);
    // Curves with the poles' slopes as their poles, two for each panel.
    let side = |curve: &dyn Fn(&UnitSection) -> &Nurbs| -> Vec<[Nurbs; 2]> {
        let mut found: Vec<[Nurbs; 2]> = (0..count)
            .map(|i| [i, i + 1].map(|k| curve(&sections[k]).clone()))
            .collect();
        for pole in 0..curve(&sections[0]).control.len() {
            for axis in 0..2 {
                let own = of(&|i| places[i].chord * curve(&sections[i]).control[pole][axis]);
                for (curves, ends) in found.iter_mut().zip(own) {
                    for (curve, slope) in curves.iter_mut().zip(ends) {
                        curve.control[pole][axis] = slope;
                    }
                }
            }
        }
        found
    };
    let upper = side(&|section| &section.upper);
    let lower = side(&|section| &section.lower);
    upper
        .into_iter()
        .zip(lower)
        .enumerate()
        .map(|(i, ([a, b], [c, d]))| {
            bends(joins, i).then(|| Flow {
                places: [0, 1].map(|k| PlaceSlope {
                    x: x[i][k],
                    y: y[i][k],
                    chord: chord[i][k],
                    incidence: incidence[i][k],
                    pivot_ratio: pivot[i][k],
                }),
                sections: [(a, c), (b, d)].map(|(upper, lower)| UnitSection {
                    upper,
                    lower,
                    deviation: 0.0,
                }),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENGTHS: [f64; 4] = [2.0, 1.0, 3.0, 2.0];
    const AT: [f64; 5] = [0.0, 4.0, 5.0, 2.0, 2.0];

    /// The second derivative of the cubic at its ends.
    fn curvature(i: usize, [m, n]: [f64; 2]) -> [f64; 2] {
        let (h, d) = (LENGTHS[i], (AT[i + 1] - AT[i]) / LENGTHS[i]);
        [
            2.0 / h * (3.0 * d - 2.0 * m - n),
            2.0 / h * (m + 2.0 * n - 3.0 * d),
        ]
    }

    #[test]
    fn edges_leave_every_panel_straight() {
        let found = slopes(&LENGTHS, &[None; 3], &AT);
        assert_eq!(found, [[2.0; 2], [1.0; 2], [-1.0; 2], [0.0; 2]]);
    }

    #[test]
    fn transitions_have_one_slope_and_a_smooth_one_a_curvature() {
        use Transition::{Smooth, Tangent};
        let joins = [Some(Tangent), Some(Smooth), None];
        let found = slopes(&LENGTHS, &joins, &AT);
        // The inner panel of a tangent transition stays straight.
        assert_eq!(found[0], [2.0; 2]);
        assert_eq!(found[3], [0.0; 2]);
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} {b}");
        near(found[1][0], 2.0);
        near(found[1][1], found[2][0]);
        near(curvature(1, found[1])[1], curvature(2, found[2])[0]);
        near(curvature(2, found[2])[1], 0.0);
        assert_eq!(
            [0, 1, 2, 3].map(|i| bends(&joins, i)),
            [false, true, true, false]
        );
    }

    #[test]
    fn a_cubic_has_its_values_and_slopes_at_its_ends() {
        let (values, slopes) = ([3.0, 7.0], [2.0, -1.0]);
        assert_eq!(Cubic::at(0.0, 5.0).of(values, slopes), (3.0, 2.0));
        assert_eq!(Cubic::at(1.0, 5.0).of(values, slopes), (7.0, -1.0));
        let step = 1e-5;
        let [a, b] = [0.4 - step, 0.4 + step].map(|s| Cubic::at(s, 5.0).of(values, slopes).0);
        let (_, slope) = Cubic::at(0.4, 5.0).of(values, slopes);
        assert!((slope - (b - a) / (2.0 * step * 5.0)).abs() < 1e-7);
    }
}
