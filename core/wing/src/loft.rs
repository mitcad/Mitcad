// SPDX-License-Identifier: MIT
//! A wingtip's faces through sections that are worked out one by one, for a
//! shape that is not linear in the last station's section.

use mitcad_vec3::add_scaled;

use crate::spline::larger;
use crate::wing::{Row, Skin};

/// The most sections the faces go through.
const MAX_SECTIONS: usize = 240;

/// The poles of the section at a place outwards.
pub(crate) type RowAt<'a> = &'a dyn Fn(f64) -> Row;

/// The cubic faces through the sections at `places` (three or more) and
/// between those as many more as keep them within `tolerance` of every
/// section, with the derivatives `ends` at the first and the last. The
/// error of a shape that needs too many is `too_sharp`.
pub(crate) fn loft(
    mut places: Vec<f64>,
    row: RowAt<'_>,
    ends: &[Row; 2],
    tolerance: f64,
    too_sharp: &str,
) -> Result<Skin, String> {
    const SAMPLES: [f64; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];
    loop {
        let rows: Vec<Row> = places.iter().map(|v| row(*v)).collect();
        let skin = Skin::through(&places, &rows, &ends[0], &ends[1]);
        let middles: Vec<f64> = places
            .windows(2)
            .filter(|w| {
                let far = SAMPLES
                    .iter()
                    .map(|share| {
                        let v = w[0] + (w[1] - w[0]) * share;
                        row(v).far(&skin.at(v))
                    })
                    .fold(0.0, larger);
                far > tolerance
            })
            .map(|w| 0.5 * (w[0] + w[1]))
            .collect();
        if middles.is_empty() {
            return Ok(skin);
        }
        if places.len() + middles.len() > MAX_SECTIONS {
            return Err(too_sharp.to_owned());
        }
        places.extend(middles);
        places.sort_by(f64::total_cmp);
    }
}

/// The derivative of the sections' poles at `from` by the place, from the
/// sections at five places `step` apart, against the direction outwards when
/// that is negative (one-sided, of the fourth order).
pub(crate) fn slope(row: RowAt<'_>, from: f64, step: f64) -> Row {
    const PARTS: [f64; 5] = [-25.0, 48.0, -36.0, 16.0, -3.0];
    let first = row(from);
    let mut sum = first.with(&first, |_, _| [0.0; 3]);
    for (i, part) in PARTS.iter().enumerate() {
        let part = part / (12.0 * step);
        sum = sum.with(&row(from + i as f64 * step), |a, b| add_scaled(a, b, part));
    }
    sum
}
