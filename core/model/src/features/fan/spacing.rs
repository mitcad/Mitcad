// SPDX-License-Identifier: MIT
//! Where a rotor's blades stand round the shaft (mitcad#8138): evenly, or
//! unevenly and still balanced. Unevenly, blade `i` of `n` is moved by about
//! `cos(4 π i / n)` times the greatest shift, corrected by the least change
//! that brings the center of mass of the equal blades onto the axis.

use std::f64::consts::{PI, TAU};

/// The fewest blades that can stand unevenly and balanced.
const FEWEST: u32 = 4;

/// How far the unit vectors along the blades may be from adding up to
/// nothing.
const BALANCED: f64 = 1e-13;

/// The blades' angles from the first one, radians, rising; `shift` is how far
/// the blade that is moved most stands from its even place.
pub(super) fn angles(count: u32, shift: Option<f64>) -> Result<Vec<f64>, String> {
    let even = |i: u32| TAU * f64::from(i) / f64::from(count);
    let shift = shift.unwrap_or(0.0);
    if shift == 0.0 {
        return Ok((0..count).map(even).collect());
    }
    if count < FEWEST {
        return Err(format!(
            "uneven spacing needs {FEWEST} blades or more: fewer cannot be balanced"
        ));
    }
    if !shift.is_finite() || shift < 0.0 || shift >= PI / f64::from(count) {
        return Err(
            "the uneven spacing must be from 0 to less than half the angle between two blades"
                .to_owned(),
        );
    }
    let mut size = shift;
    let mut shifts = Vec::new();
    // The correction changes the greatest shift a little: aim again.
    for _ in 0..12 {
        shifts = balanced(
            (0..count)
                .map(|i| size * (2.0 * even(i)).cos())
                .collect::<Vec<_>>(),
        )?;
        let most = shifts.iter().fold(0.0, |most: f64, d| most.max(d.abs()));
        size *= shift / most;
    }
    let first = shifts[0];
    let angles: Vec<f64> = (0..count)
        .zip(&shifts)
        .map(|(i, d)| even(i) + d - first)
        .collect();
    let turned = angles.iter().copied().chain([TAU]).collect::<Vec<_>>();
    if turned.windows(2).any(|pair| pair[1] <= pair[0]) {
        return Err("the uneven spacing puts blades onto each other: use less of it".to_owned());
    }
    Ok(angles)
}

/// The shifts from the even places, changed as little as brings the blades
/// into balance.
fn balanced(mut shifts: Vec<f64>) -> Result<Vec<f64>, String> {
    const STEPS: usize = 40;
    let n = shifts.len() as f64;
    for _ in 0..STEPS {
        let ways: Vec<[f64; 2]> = shifts
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let (sin, cos) = (TAU * i as f64 / n + d).sin_cos();
                [cos, sin]
            })
            .collect();
        let sum = |of: &dyn Fn(&[f64; 2]) -> f64| ways.iter().map(of).sum::<f64>();
        let off = [sum(&|w| w[0]), sum(&|w| w[1])];
        if off[0].hypot(off[1]) <= BALANCED * n {
            return Ok(shifts);
        }
        // The sum changes by (-sin, cos) of each blade's shift; the shortest
        // step that takes `off` away.
        let (a, b, c) = (
            sum(&|w| w[1] * w[1]),
            sum(&|w| -w[0] * w[1]),
            sum(&|w| w[0] * w[0]),
        );
        let whole = a * c - b * b;
        let by = [
            (c * off[0] - b * off[1]) / whole,
            (a * off[1] - b * off[0]) / whole,
        ];
        for (shift, way) in shifts.iter_mut().zip(&ways) {
            *shift -= -way[1] * by[0] + way[0] * by[1];
        }
    }
    Err("the blades cannot be balanced at this uneven spacing: use less of it".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uneven_blades_keep_their_center_of_mass_on_the_shaft() {
        for count in 4..=13 {
            let shift = 5.0f64.to_radians();
            let angles = angles(count, Some(shift)).unwrap();
            let sum = angles.iter().fold([0.0; 2], |sum, a| {
                let (sin, cos) = a.sin_cos();
                [sum[0] + cos, sum[1] + sin]
            });
            assert!(sum[0].hypot(sum[1]) < 1e-11, "{count}: {sum:?}");
            assert_eq!(angles[0], 0.0);
            // Not even any more: the gaps differ by the shift at least.
            let gap = |i: usize| angles.get(i + 1).copied().unwrap_or(TAU) - angles[i];
            let gaps: Vec<f64> = (0..angles.len()).map(gap).collect();
            let least = gaps.iter().copied().fold(f64::INFINITY, f64::min);
            let most = gaps.iter().copied().fold(0.0, f64::max);
            assert!(most - least > shift, "{count}: {least} to {most}");
        }
        assert!(angles(3, Some(0.05)).is_err());
        assert!(angles(5, Some(0.7)).is_err());
        assert_eq!(angles(4, None).unwrap()[2], PI);
    }
}
