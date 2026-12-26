// SPDX-License-Identifier: MIT
//! NACA designations of all the families (mitcad#6187): which family a
//! written one names, and what is refused in words. A designation is read
//! by its form alone:
//!
//! | Form | Family |
//! |---|---|
//! | `2412` | four-digit |
//! | `23012`, `23112` | five-digit, simple and reflexed |
//! | `0012-63` | modified four-digit |
//! | `63-212`, `63-212 a=0.5` | 6-series |
//! | `63A409` | 6A-series |
//!
//! "NACA" may stand before it, letters may be small, and the digit after a
//! 6-series family, which tells the range of lift with low drag (`63₁-212`,
//! `631-212`, `63_1-212`, `64₁A212`), is read and says nothing about the
//! shape. A form that names one shape in one book and another in the next
//! is refused.

use std::ops::RangeInclusive;

use super::definition::AirfoilProfile;
use super::five_digit::NacaFiveDigit;
use super::four_digit::NacaFourDigit;
use super::four_digit_modified::NacaFourDigitModified;
use super::six_a_series::{NacaSixASeries, SixASeries};
use super::six_series::{NacaSixSeries, SixSeries};

/// What a text that is no designation is told.
const FORMS: &str = "a NACA airfoil is written by its code: four digits with the leading zeros, \
     such as 2412 or 0012, five digits, such as 23012, or 0012-63, 63-212 or 63A409";

/// How far from a code's value a profile's value still is it: rounding, not
/// a difference anybody could enter.
const SAME: f64 = 1e-12;

/// The whole number that `value` is, counted in shares of `1 / scale`; None
/// for a value that is none in the range.
pub(super) fn whole(value: f64, scale: f64, mut range: RangeInclusive<u32>) -> Option<u32> {
    range.find(|n| (value - f64::from(*n) / scale).abs() <= SAME)
}

/// The polynomial through points `[x, y]`, at `x`; exactly `y` at a point.
pub(super) fn interpolated(points: impl Iterator<Item = [f64; 2]> + Clone, x: f64) -> f64 {
    points
        .clone()
        .map(|[at, value]| {
            points
                .clone()
                .filter(|[other, _]| *other != at)
                .fold(value, |v, [other, _]| v * ((x - other) / (at - other)))
        })
        .sum()
}

/// The profile a designation names.
pub(super) fn read(text: &str) -> Result<AirfoilProfile<f64>, String> {
    let code = plain(text);
    let code = code.strip_prefix("naca").unwrap_or(&code);
    let (code, load) = match code.split_once("a=") {
        Some((code, load)) => (
            code.trim_end_matches([',', '(']),
            Some(load.trim_end_matches(')')),
        ),
        None => (code, None),
    };
    // The families told by a letter or a hyphen after 6.
    if let Some((series, rest)) = code.split_once('a')
        && let Some(series) = digits(series)
    {
        return match series[..] {
            [7, ..] => Err(unsupported_series("7-series")),
            [6, second] | [6, second, _] => {
                if load.is_some() {
                    return Err(
                        "a 6A-series airfoil has one mean line and no choice of the uniform \
                         load: leave out a= and its number"
                            .to_owned(),
                    );
                }
                six_a_series(second, rest)
            }
            _ => Err(FORMS.to_owned()),
        };
    }
    if code.starts_with('6') && code.contains([',', '(']) {
        return Err(
            "an airfoil written with a comma or parentheses, such as 65,3-218, has its own \
             thickness distribution, which is not supported: use a 6-series code, such as 65-218"
                .to_owned(),
        );
    }
    if let Some((series, rest)) = code.split_once('-')
        && let Some([6, second] | [6, second, _]) = digits(series).as_deref()
    {
        return six_series(*second, rest, load);
    }
    if load.is_some() {
        return Err("only a 6-series airfoil, such as 63-212, has a uniform load a=".to_owned());
    }
    let (head, tail) = match code.split_once('-') {
        Some((head, tail)) => (head, Some(tail)),
        None => (code, None),
    };
    let Some(numbers) = digits(head) else {
        return Err(FORMS.to_owned());
    };
    match (&numbers[..], tail) {
        ([_, _, _, _], None) => NacaFourDigit::from_code(head).map(AirfoilProfile::NacaFourDigit),
        ([a, b, c, d, e], None) => {
            NacaFiveDigit::from_digits([*a, *b, *c, *d, *e]).map(AirfoilProfile::NacaFiveDigit)
        }
        ([_, _, _, _], Some(tail)) => match digits(tail).as_deref() {
            Some([index, place]) => NacaFourDigitModified::from_digits(head, [*index, *place])
                .map(AirfoilProfile::NacaFourDigitModified),
            _ => Err(
                "a modified four-digit NACA code has two digits after the hyphen, such as \
                 0012-63: the leading edge index and the place of the greatest thickness"
                    .to_owned(),
            ),
        },
        ([_, _, _, _, _], Some(_)) => Err(
            "a modified five-digit NACA airfoil is not supported: use a five-digit code, such \
             as 23012, or a modified four-digit one, such as 0012-63"
                .to_owned(),
        ),
        ([1, _], Some(_)) => Err(unsupported_series("1-series")),
        _ => Err(FORMS.to_owned()),
    }
}

/// The text in small letters without spaces, with plain digits for lowered
/// ones and a plain hyphen for a dash.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != '_')
        .map(|c| match c {
            '₀'..='₉' => char::from_digit(u32::from(c) - u32::from('₀'), 10).unwrap_or(c),
            '\u{2010}'..='\u{2014}' | '\u{2212}' => '-',
            _ => c.to_ascii_lowercase(),
        })
        .collect()
}

/// The digits of a text that has nothing else.
fn digits(text: &str) -> Option<Vec<u32>> {
    text.chars().map(|c| c.to_digit(10)).collect()
}

fn unsupported_series(name: &str) -> String {
    format!(
        "a NACA {name} airfoil is not supported: use a four-digit, five-digit, 6-series or \
         6A-series code, such as 2412, 23012, 63-212 or 63A409"
    )
}

/// The lift coefficient and the thickness that end a 6-series or 6A-series
/// code.
fn lift_and_thickness(rest: &str) -> Result<(f64, f64), String> {
    let numbers = digits(rest);
    let Some([lift, tens, ones]) = numbers.as_deref() else {
        return Err(
            "a 6-series or 6A-series NACA code ends in three digits, the design lift in tenths \
             and the thickness in percent, such as 63-212 or 63A409"
                .to_owned(),
        );
    };
    Ok((f64::from(*lift) / 10.0, f64::from(10 * tens + ones) / 100.0))
}

fn six_series(second: u32, rest: &str, load: Option<&str>) -> Result<AirfoilProfile<f64>, String> {
    let series = match second {
        3 => SixSeries::S63,
        4 => SixSeries::S64,
        5 => SixSeries::S65,
        6 => SixSeries::S66,
        _ => {
            return Err(
                "the 6-series airfoils are the families 63, 64, 65 and 66, such as 63-212"
                    .to_owned(),
            );
        }
    };
    let (design_lift_coefficient, thickness_ratio) = lift_and_thickness(rest)?;
    let uniform_load_ratio = match load {
        None => 1.0,
        Some(load) => load
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|a| (0.0..=1.0).contains(a))
            .ok_or(
                "the uniform load of a 6-series airfoil, such as a=0.5, is a number from 0 to 1",
            )?,
    };
    let naca = NacaSixSeries {
        series,
        design_lift_coefficient,
        uniform_load_ratio,
        thickness_ratio,
    };
    naca.check()?;
    Ok(AirfoilProfile::NacaSixSeries(naca))
}

fn six_a_series(second: u32, rest: &str) -> Result<AirfoilProfile<f64>, String> {
    let series = match second {
        3 => SixASeries::S63A,
        4 => SixASeries::S64A,
        5 => SixASeries::S65A,
        _ => {
            return Err(
                "the 6A-series airfoils are the families 63A, 64A and 65A, such as 63A409"
                    .to_owned(),
            );
        }
    };
    let (design_lift_coefficient, thickness_ratio) = lift_and_thickness(rest)?;
    let naca = NacaSixASeries {
        series,
        design_lift_coefficient,
        thickness_ratio,
    };
    naca.check()?;
    Ok(AirfoilProfile::NacaSixASeries(naca))
}
