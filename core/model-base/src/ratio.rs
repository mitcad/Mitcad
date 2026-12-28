// SPDX-License-Identifier: MIT
//! Ratios entered and shown as percentages (mitcad#6183): an airfoil's
//! camber, thickness and pivot, shares of its chord.
//!
//! The parameter of a ratio is an ordinary unitless one and holds the
//! fraction: 12 % is `0.12`, so `Chord * Thickness` is a length. In the
//! expression language `%` is the remainder, so a percentage is read here,
//! before the expression, and only where a slot holds a ratio
//! ([`is_ratio_slot`]):
//!
//! | Entered | Read as |
//! |---|---|
//! | `12 %`, `12%`, `12,5 %` | the fraction, `0.12`, `0.125` |
//! | `Thick = 12 %` | `Thick = 0.12` |
//! | `0.12`, `12` | as it is: 12 % and 1200 % |
//! | `Thick / 2`, `17 % 5` | the expression, `%` its remainder |
//! | `Thick %` | refused, with how to write it |
//!
//! A bare number is never taken for a percentage, however large: the same
//! text means the same in a panel, a command and the parameters table.

use crate::expr::{Expr, format_number, format_number_exact, with_decimal_points};
use crate::values::{ValueInput, split_named};

/// Whether a value slot holds a ratio shown as a percentage: its field's
/// name ends in `_ratio` (`profile.thickness_ratio`), or it is where a rib
/// of a wing structure is in its stretch or panel (`ribs[r1].extra[x1].ratio`,
/// mitcad#7196).
pub fn is_ratio_slot(slot: &str) -> bool {
    slot.rsplit('.').next().is_some_and(|field| {
        field.ends_with("_ratio") || (field == "ratio" && slot.starts_with("ribs["))
    })
}

/// The value a text with a percent sign at its end gives a ratio: a plain
/// number's fraction, with the name of `name = 12 %` kept. None for a text
/// without one, which is read as any other value.
pub fn ratio_input(text: &str) -> Result<Option<ValueInput>, String> {
    let (name, value) = match split_named(text) {
        Some((name, rest)) => (Some(name), rest),
        None => (None, text.trim()),
    };
    let Some(number) = value.strip_suffix('%') else {
        return Ok(None);
    };
    let fraction = percent_number(number).ok_or_else(|| {
        "a percent sign follows a plain number, such as 12 %: write a formula as a fraction, \
         such as Width / 100"
            .to_owned()
    })?;
    Ok(Some(match name {
        Some(name) => ValueInput::Name(format!("{name} = {}", format_number_exact(fraction))),
        None => ValueInput::Number(fraction),
    }))
}

/// The fraction of a number of percent, by its decimals (`14.1` is exactly
/// `0.141`); None for anything but a plain decimal number.
fn percent_number(text: &str) -> Option<f64> {
    let text = with_decimal_points(text.trim());
    let digits = text.trim_start_matches(['+', '-']);
    if text.len() > digits.len() + 1
        || !digits.chars().any(|c| c.is_ascii_digit())
        || !digits.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        return None;
    }
    format!("{text}e-2")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

/// A fraction as a percentage with at most `max_decimals` decimals: `0.12`
/// as `12 %`.
pub fn format_percent(fraction: f64, max_decimals: usize) -> String {
    format!("{} %", format_number(percent_of(fraction), max_decimals))
}

/// What a field of a ratio shows for its parameter's expression: a plain
/// number as the percentage that reads back as exactly it (`0.12` as
/// `12 %`), a formula as it is.
pub fn ratio_text(expression: &str) -> String {
    let text = with_decimal_points(expression.trim());
    let number = Expr::parse(&text)
        .ok()
        .filter(Expr::is_plain_number)
        .and_then(|_| text.parse::<f64>().ok())
        .filter(|v| v.is_finite());
    let Some(fraction) = number else {
        return expression.to_owned();
    };
    let percent = percent_of(fraction).to_string();
    // The decimals of a percentage that does not read back stay a fraction.
    if percent_number(&percent) == Some(fraction) {
        format!("{percent} %")
    } else {
        expression.to_owned()
    }
}

/// A fraction in percent, by its shortest decimals: 7 for 0.07, which times
/// 100 is not.
fn percent_of(fraction: f64) -> f64 {
    format!("{fraction}e2")
        .parse::<f64>()
        .unwrap_or(fraction * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::Unit;
    use crate::ids::FeatureUid;
    use crate::parameters::{Parameters, slot_unit};
    use crate::values::resolve_value;

    fn number(value: f64) -> Option<ValueInput> {
        Some(ValueInput::Number(value))
    }

    #[test]
    fn a_percent_sign_after_a_number_is_a_percentage() {
        assert_eq!(ratio_input("12 %"), Ok(number(0.12)));
        assert_eq!(ratio_input(" 12% "), Ok(number(0.12)));
        assert_eq!(ratio_input("12,5 %"), Ok(number(0.125)));
        assert_eq!(ratio_input("14.1 %"), Ok(number(0.141)));
        assert_eq!(ratio_input("0.5 %"), Ok(number(0.005)));
        assert_eq!(ratio_input("-3 %"), Ok(number(-0.03)));
        assert_eq!(
            ratio_input("Thick = 12 %"),
            Ok(Some(ValueInput::Name("Thick = 0.12".to_owned())))
        );
    }

    #[test]
    fn everything_else_is_the_expression_as_it_is() {
        for text in [
            "0.12",
            "12",
            "Thick / 2",
            "17 % 5",
            "Thick % 2",
            "",
            "T = 5",
        ] {
            assert_eq!(ratio_input(text), Ok(None), "{text}");
        }
        for text in [
            "Thick %",
            "(1 + 2) %",
            "%",
            "12 mm %",
            "1e1 %",
            "--1 %",
            "inf %",
        ] {
            let error = ratio_input(text).unwrap_err();
            assert!(error.contains("write a formula as a fraction"), "{error}");
        }
    }

    #[test]
    fn fractions_show_as_percentages_that_read_back() {
        assert_eq!(format_percent(0.12, 6), "12 %");
        assert_eq!(format_percent(0.07, 6), "7 %");
        assert_eq!(format_percent(1.0 / 3.0, 3), "33.333 %");
        assert_eq!(ratio_text("0.12"), "12 %");
        assert_eq!(ratio_text("0.0225"), "2.25 %");
        assert_eq!(ratio_text("Thick / 2"), "Thick / 2");
        for i in 0..=1000 {
            let fraction = f64::from(i) / 1000.0;
            let shown = ratio_text(&fraction.to_string());
            assert_eq!(ratio_input(&shown), Ok(number(fraction)), "{shown}");
        }
    }

    #[test]
    fn a_ratio_slot_takes_a_percentage_and_no_other_slot_does() {
        let mut params = Parameters::default();
        let owner = FeatureUid(1);
        let mut set = |slot: &str, text: &str, old: Option<crate::parameters::ParamId>| {
            resolve_value(
                &mut params,
                slot,
                &ValueInput::Name(text.to_owned()),
                owner,
                "",
                old.as_ref(),
            )
            .map(|(id, _)| (id, params.value(id), params.get(id).unwrap().unit()))
        };
        assert!(slot_unit("profile.thickness_ratio").is_unitless());
        let (id, value, unit) = set("profile.thickness_ratio", "Thick = 12 %", None).unwrap();
        assert_eq!((value, unit), (Some(0.12), Unit::NONE));
        // Edited: the same parameter, its name kept.
        assert_eq!(
            set("profile.thickness_ratio", "15 %", Some(id)).unwrap(),
            (id, Some(0.15), Unit::NONE)
        );
        assert!(set("placement.chord", "15 %", None).is_err());
        // A length is no ratio.
        assert!(set("profile.thickness_ratio", "12 mm", None).is_err());
    }
}
