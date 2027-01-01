// SPDX-License-Identifier: MIT
//! How the design shows lengths (mitcad#3252): as decimals of its length
//! unit, the default and what every design saved before shows, or as
//! fractional inches (`122 1/2"`) or feet and fractional inches
//! (`10' 2 1/2"`), rounded to 1/64 inch. Saved with the design
//! (`length_display` in the file). Only the shown texts change: the
//! design's length unit, which bare numbers in expressions are read in,
//! the stored lengths, the expressions and their values stay as they are.
//! The application formats the texts (`app/framework/LengthUnits.hpp`,
//! `fractionalLengthText`).
//!
//! Drawings (mitcad#5022) write their lengths with the same rules in the
//! model: [`fractional_length_text`], with a fraction precision of 1/2 to
//! 1/64 inch, shared by every drawing text that writes a length, and a
//! dimension's own display ([`DimensionDisplay`]).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{Document, ModelError};
use crate::kernel::Kernel;

/// How the design shows lengths: sketch dimension values and Measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LengthDisplay {
    /// Decimals of the design's length unit.
    #[default]
    Decimal,
    /// Inches with a fraction, `122 1/2"`.
    FractionalInches,
    /// Feet and inches with a fraction, `10' 2 1/2"`.
    FeetInches,
}

impl LengthDisplay {
    /// Every display, in the order the Units dialog offers them.
    pub const ALL: [Self; 3] = [Self::Decimal, Self::FractionalInches, Self::FeetInches];

    /// The name the commands, queries and the file use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Decimal => "decimal",
            Self::FractionalInches => "fractional_inches",
            Self::FeetInches => "feet_inches",
        }
    }

    /// The display of a name, None for another text.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|display| display.name() == name)
    }

    /// Whether it is the default, decimals of the design's unit.
    pub fn is_decimal(&self) -> bool {
        *self == Self::Decimal
    }
}

impl<K: Kernel> Document<K> {
    /// How the design shows lengths.
    pub fn length_display(&self) -> LengthDisplay {
        self.state.length_display
    }

    /// Sets how the design shows lengths: an undo step `Length Display`
    /// that recomputes nothing and changes no value, none when nothing
    /// changes.
    pub fn set_length_display(&mut self, display: LengthDisplay) -> Result<(), ModelError> {
        if self.state.length_display == display {
            return Ok(());
        }
        self.apply_with(|state| {
            state.length_display = display;
            Ok(("Length Display".to_owned(), (), false))
        })
    }
}

/// The fraction precisions a drawing and its dimensions offer
/// (mitcad#5022): the denominators of 1/2 to 1/64 inch.
pub const FRACTION_PRECISIONS: [u8; 6] = [2, 4, 8, 16, 32, 64];

/// The precision of the design's fractional display, and a drawing's when
/// it has none of its own: 1/64 inch.
pub const DEFAULT_FRACTION_PRECISION: u8 = 64;

/// Why a fraction precision cannot be kept, if it cannot.
pub fn check_fraction_precision(precision: u8) -> Result<(), String> {
    if FRACTION_PRECISIONS.contains(&precision) {
        Ok(())
    } else {
        Err("a fraction precision is 1/2, 1/4, 1/8, 1/16, 1/32 or 1/64 inch".to_owned())
    }
}

/// `millimetres` as fractional inches (`122 1/2"`) or feet and fractional
/// inches (`10' 2 1/2"`), rounded to 1/`precision` inch (mitcad#5022; the
/// rules of the application's `fractionalLengthText`, mitcad#3252): the
/// fraction in lowest terms and none for whole inches, feet from a whole
/// foot up (`1' 0"` for 11.999 inches), the sign in front, `0"` for what
/// rounds to nothing (without a sign). None for the decimal display, a
/// length that cannot be counted (not finite, or beyond 2^53 steps) and a
/// precision that is not one of [`FRACTION_PRECISIONS`].
pub fn fractional_length_text(
    millimetres: f64,
    display: LengthDisplay,
    precision: u8,
) -> Option<String> {
    // Counted in steps of the precision, exactly up to 2^53.
    const LARGEST: f64 = 9.0e15;
    if display.is_decimal() || check_fraction_precision(precision).is_err() {
        return None;
    }
    let denominator = u64::from(precision);
    let steps = (millimetres.abs() / 25.4 * f64::from(precision)).round();
    if !steps.is_finite() || steps > LARGEST {
        return None;
    }
    let mut count = steps as u64;
    let negative = millimetres < 0.0 && count > 0;
    let mut feet = 0;
    if display == LengthDisplay::FeetInches {
        let foot = 12 * denominator;
        feet = count / foot;
        count %= foot;
    }
    let whole = count / denominator;
    let (mut numerator, mut denominator) = (count % denominator, denominator);
    while numerator > 0 && numerator % 2 == 0 {
        numerator /= 2;
        denominator /= 2;
    }
    let inches = match (whole, numerator) {
        (whole, 0) => format!("{whole}\""),
        (0, numerator) => format!("{numerator}/{denominator}\""),
        (whole, numerator) => format!("{whole} {numerator}/{denominator}\""),
    };
    let text = if feet > 0 {
        format!("{feet}' {inches}")
    } else {
        inches
    };
    Some(if negative { format!("-{text}") } else { text })
}

/// The units a drawing dimension's own Length Display offers besides the
/// displays (mitcad#5022): the length table's mm, cm, m, in and ft.
pub const DIMENSION_UNITS: [crate::expr::LengthUnit; 5] = [
    crate::expr::LengthUnit::Millimetre,
    crate::expr::LengthUnit::Centimetre,
    crate::expr::LengthUnit::Metre,
    crate::expr::LengthUnit::Inch,
    crate::expr::LengthUnit::Foot,
];

/// A drawing dimension's own Length Display, and its alternate units
/// (mitcad#5022): one of the displays (decimals of its sheet's unit,
/// fractional inches, feet and fractional inches) or decimals of a unit
/// of [`DIMENSION_UNITS`]. Kept as its name: `decimal`,
/// `fractional_inches`, `feet_inches`, `mm`, `cm`, `m`, `in`, `ft`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionDisplay {
    Display(LengthDisplay),
    Unit(crate::expr::LengthUnit),
}

impl DimensionDisplay {
    /// Every choice, in the order a dimension's panel offers them.
    pub fn all() -> Vec<Self> {
        LengthDisplay::ALL
            .into_iter()
            .map(Self::Display)
            .chain(DIMENSION_UNITS.into_iter().map(Self::Unit))
            .collect()
    }

    /// The name the commands, queries and the file use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Display(display) => display.name(),
            Self::Unit(unit) => unit.symbol(),
        }
    }

    /// The choice of a name, None for another text.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::all().into_iter().find(|choice| choice.name() == name)
    }

    /// Whether it writes fractions (fractional inches, feet and fractional
    /// inches).
    pub fn fractional(self) -> bool {
        matches!(self, Self::Display(display) if !display.is_decimal())
    }
}

impl Serialize for DimensionDisplay {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for DimensionDisplay {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Self::from_name(&name).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "a dimension's length display is decimal, fractional_inches, feet_inches, mm, \
                 cm, m, in or ft, not “{name}”"
            ))
        })
    }
}

/// A dimension's own choice of alternate units over its drawing's
/// (mitcad#8119): `off`, none whatever the drawing shows, or the unit or
/// fractional display its length is written in again. Kept as `off` or the
/// display's name. A dimension without a choice follows its drawing
/// (`DrawingDefaults::alternate_units`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlternateUnits {
    Off,
    In(DimensionDisplay),
}

impl AlternateUnits {
    /// The name of the choice of none.
    pub const OFF: &'static str = "off";

    /// The name the commands, queries and the file use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => Self::OFF,
            Self::In(display) => display.name(),
        }
    }

    /// What the length is written in again; None for Off.
    pub fn shown(self) -> Option<DimensionDisplay> {
        match self {
            Self::Off => None,
            Self::In(display) => Some(display),
        }
    }
}

impl Serialize for AlternateUnits {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for AlternateUnits {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        if name == Self::OFF {
            return Ok(Self::Off);
        }
        DimensionDisplay::from_name(&name)
            .map(Self::In)
            .ok_or_else(|| {
                serde::de::Error::custom(format!(
                    "alternate units are off, fractional_inches, feet_inches, mm, cm, m, in or \
                     ft, not “{name}”"
                ))
            })
    }
}

/// Why lengths cannot be written again in this display, if they cannot: the
/// decimal display has no unit of its own.
pub fn check_alternate_units(display: DimensionDisplay) -> Result<(), String> {
    if display == DimensionDisplay::Display(LengthDisplay::Decimal) {
        return Err(
            "alternate units are a unit (mm, cm, m, in, ft) or a fractional display".to_owned(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A length given in inches, at a precision.
    fn text(inches: f64, display: LengthDisplay, precision: u8) -> String {
        fractional_length_text(inches * 25.4, display, precision).unwrap_or_default()
    }

    fn inches(value: f64) -> String {
        text(
            value,
            LengthDisplay::FractionalInches,
            DEFAULT_FRACTION_PRECISION,
        )
    }

    fn feet(value: f64) -> String {
        text(value, LengthDisplay::FeetInches, DEFAULT_FRACTION_PRECISION)
    }

    /// The cases of the application's `fractionalTests`
    /// (`app/tests/length_units.cpp`, mitcad#3252), at its 1/64 inch: the
    /// model's formatter writes the same texts.
    #[test]
    fn the_applications_fractional_cases_read_the_same() {
        // The reported length, in each format.
        assert_eq!(inches(122.5), "122 1/2\"");
        assert_eq!(feet(122.5), "10' 2 1/2\"");
        // Fractions in lowest terms, none for whole inches.
        assert_eq!(inches(1.625), "1 5/8\"");
        assert_eq!(inches(0.75), "3/4\"");
        assert_eq!(inches(12.0), "12\"");
        assert_eq!(inches(0.3), "19/64\"");
        assert_eq!(feet(1.625), "1 5/8\"");
        assert_eq!(feet(0.75), "3/4\"");
        assert_eq!(feet(24.5), "2' 1/2\"");
        assert_eq!(feet(36.0), "3' 0\"");
        // Signs.
        assert_eq!(inches(-1.625), "-1 5/8\"");
        assert_eq!(feet(-122.5), "-10' 2 1/2\"");
        assert_eq!(feet(-12.0), "-1' 0\"");
        // Zero, and what rounds to it, without a sign.
        assert_eq!(inches(0.0), "0\"");
        assert_eq!(feet(0.0), "0\"");
        assert_eq!(inches(-0.001), "0\"");
        assert_eq!(feet(-0.001), "0\"");
        // Rounding to the nearest 1/64 inch, over a whole inch and a whole
        // foot.
        assert_eq!(inches(1.999), "2\"");
        assert_eq!(inches(11.999), "12\"");
        assert_eq!(feet(11.999), "1' 0\"");
        assert_eq!(feet(-11.999), "-1' 0\"");
        assert_eq!(feet(11.99), "11 63/64\"");
        assert_eq!(feet(23.999), "2' 0\"");
        assert_eq!(inches(1.0 + 1.0 / 64.0 + 0.001), "1 1/64\"");
        // Decimal, and lengths that cannot be counted, have no fractional
        // text.
        assert_eq!(
            fractional_length_text(3111.5, LengthDisplay::Decimal, 64),
            None
        );
        assert_eq!(
            fractional_length_text(f64::NAN, LengthDisplay::FractionalInches, 64),
            None
        );
        assert_eq!(
            fractional_length_text(1e300, LengthDisplay::FeetInches, 64),
            None
        );
    }

    /// Each precision rounds to its own step (mitcad#5022): 1.6 inches is
    /// `1 5/8"` at 1/16 and `1 1/2"` at 1/2; the carry over a whole inch and
    /// a whole foot, signs and zero at every precision.
    #[test]
    fn each_precision_rounds_to_its_own_step() {
        let fractional = LengthDisplay::FractionalInches;
        let feet_inches = LengthDisplay::FeetInches;
        assert_eq!(text(1.6, fractional, 16), "1 5/8\"");
        assert_eq!(text(1.6, fractional, 2), "1 1/2\"");
        assert_eq!(text(1.6, fractional, 4), "1 1/2\"");
        assert_eq!(text(1.6, fractional, 8), "1 5/8\"");
        assert_eq!(text(1.6, fractional, 32), "1 19/32\"");
        assert_eq!(text(1.6, fractional, 64), "1 19/32\"");
        assert_eq!(text(122.5, fractional, 2), "122 1/2\"");
        assert_eq!(text(122.5, feet_inches, 2), "10' 2 1/2\"");
        for precision in FRACTION_PRECISIONS {
            let half_step = 0.4 / f64::from(precision);
            // Up to the next whole inch and foot.
            assert_eq!(text(2.0 - half_step, fractional, precision), "2\"");
            assert_eq!(text(12.0 - half_step, feet_inches, precision), "1' 0\"");
            assert_eq!(text(-12.0 + half_step, feet_inches, precision), "-1' 0\"");
            // Zero and what rounds to it, no sign.
            assert_eq!(text(-half_step, fractional, precision), "0\"");
            assert_eq!(text(0.0, feet_inches, precision), "0\"");
            // The smallest step, in lowest terms.
            assert_eq!(
                text(-1.0 / f64::from(precision), fractional, precision),
                format!("-1/{precision}\"")
            );
        }
        // A precision not offered writes nothing.
        assert_eq!(fractional_length_text(25.4, fractional, 3), None);
        assert_eq!(fractional_length_text(25.4, fractional, 128), None);
        assert!(check_fraction_precision(16).is_ok());
        assert!(check_fraction_precision(10).is_err());
    }
}
