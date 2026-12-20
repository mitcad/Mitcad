// SPDX-License-Identifier: MIT
//! A drawing's units (mitcad#4900): the unit its coordinates are in
//! (DXF's `$INSUNITS`: millimetres, inches, feet, metres, …, or none) and
//! how it shows and reads lengths and angles (`$LUNITS`, `$LUPREC`,
//! `$AUNITS`, `$AUPREC`, `$ANGBASE`, `$ANGDIR`).
//!
//! A drafting space keeps its coordinates in the drawing's own unit, as
//! established drafting does: a file's values are kept as they are, and
//! nothing is multiplied on the way in or out. Where a drawing's value
//! meets millimetres (a model space viewport on a sheet, the 3D model) it
//! is converted explicitly ([`DrawingUnits::to_mm`]); a unitless drawing
//! is taken there as millimetres.
//!
//! Typed lengths: a number in the drawing's unit (`12.5`, `1.25E+01`), a
//! fraction (`3/4`, `1-3/4`, `1 3/4`), and feet and inches (`12'`,
//! `12'6"`, `12'-6 1/2"`, `6"`), read as inches and given in the
//! drawing's unit (a unitless drawing takes them as inches). Typed angles:
//! a number in the drawing's angle unit (degrees, gradians or radians),
//! or marked: `45d30'15"` or `45°` (degrees, minutes, seconds), `50g`
//! (gradians), `0.8r` (radians), and a surveyor's bearing (`N45d30'E`,
//! `S20W`, `N`, `E`, `S`, `W`). An angle is measured from the drawing's
//! base angle in its direction; a bearing is the compass's.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use serde::{Deserialize, Serialize};

pub use mitcad_dxf::Units;

/// The names of the units in the JSON, by `$INSUNITS` code (0 to 24).
const UNIT_NAMES: [&str; 25] = [
    "unitless",
    "inches",
    "feet",
    "miles",
    "millimeters",
    "centimeters",
    "meters",
    "kilometers",
    "microinches",
    "mils",
    "yards",
    "angstroms",
    "nanometers",
    "microns",
    "decimeters",
    "decameters",
    "hectometers",
    "gigameters",
    "astronomical_units",
    "light_years",
    "parsecs",
    "us_survey_feet",
    "us_survey_inches",
    "us_survey_yards",
    "us_survey_miles",
];

/// A unit's name in the JSON (`millimeters`, `inches`, `unitless`, …).
pub fn unit_name(unit: Units) -> &'static str {
    usize::try_from(unit.code())
        .ok()
        .and_then(|i| UNIT_NAMES.get(i))
        .copied()
        .unwrap_or("unitless")
}

/// The unit of a name of [`unit_name`], in any case.
pub fn unit_by_name(name: &str) -> Option<Units> {
    let name = name.trim().to_ascii_lowercase();
    let code = UNIT_NAMES.iter().position(|n| *n == name)?;
    Units::from_code(i32::try_from(code).ok()?)
}

/// Serde of a [`Units`] by its name.
mod unit_serde {
    use serde::{Deserialize, Deserializer, Serializer};

    use super::{Units, unit_by_name, unit_name};

    pub fn serialize<S: Serializer>(unit: &Units, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(unit_name(*unit))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Units, D::Error> {
        let name = String::deserialize(d)?;
        unit_by_name(&name)
            .ok_or_else(|| serde::de::Error::custom(format!("“{name}” is not a drawing unit")))
    }
}

/// How lengths are shown (DXF `$LUNITS`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LengthFormat {
    /// `1.2500E+01` (1).
    Scientific,
    /// `12.5000` (2).
    #[default]
    Decimal,
    /// Feet and decimal inches, `1'-0.50"` (3).
    Engineering,
    /// Feet and fractional inches, `1'-0 1/2"` (4).
    Architectural,
    /// A whole number and a fraction, `12 1/2` (5).
    Fractional,
}

impl LengthFormat {
    /// The format of a `$LUNITS` code; None for another.
    pub fn from_code(code: i64) -> Option<LengthFormat> {
        Some(match code {
            1 => LengthFormat::Scientific,
            2 => LengthFormat::Decimal,
            3 => LengthFormat::Engineering,
            4 => LengthFormat::Architectural,
            5 => LengthFormat::Fractional,
            _ => return None,
        })
    }

    /// Its `$LUNITS` code.
    pub fn code(self) -> i64 {
        match self {
            LengthFormat::Scientific => 1,
            LengthFormat::Decimal => 2,
            LengthFormat::Engineering => 3,
            LengthFormat::Architectural => 4,
            LengthFormat::Fractional => 5,
        }
    }
}

/// How angles are shown (DXF `$AUNITS`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AngleFormat {
    /// Decimal degrees, `45.5` (0).
    #[default]
    Degrees,
    /// `45d30'0"` (1).
    DegreesMinutesSeconds,
    /// `50.5g` (2).
    Gradians,
    /// `0.7854r` (3).
    Radians,
    /// A surveyor's bearing, `N45d30'E` (4).
    Surveyor,
}

impl AngleFormat {
    /// The format of an `$AUNITS` code; None for another.
    pub fn from_code(code: i64) -> Option<AngleFormat> {
        Some(match code {
            0 => AngleFormat::Degrees,
            1 => AngleFormat::DegreesMinutesSeconds,
            2 => AngleFormat::Gradians,
            3 => AngleFormat::Radians,
            4 => AngleFormat::Surveyor,
            _ => return None,
        })
    }

    /// Its `$AUNITS` code.
    pub fn code(self) -> i64 {
        match self {
            AngleFormat::Degrees => 0,
            AngleFormat::DegreesMinutesSeconds => 1,
            AngleFormat::Gradians => 2,
            AngleFormat::Radians => 3,
            AngleFormat::Surveyor => 4,
        }
    }
}

/// A drawing's unit and its formats of lengths and angles.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DrawingUnits {
    /// `$INSUNITS`: what one unit of the drawing's coordinates is.
    #[serde(with = "unit_serde")]
    pub unit: Units,
    /// `$LUNITS`.
    pub length_format: LengthFormat,
    /// `$LUPREC`: decimals shown, or for architectural and fractional
    /// lengths the fraction's smallest part, 1/2 to the power.
    pub length_precision: u8,
    /// `$AUNITS`.
    pub angle_format: AngleFormat,
    /// `$AUPREC`.
    pub angle_precision: u8,
    /// `$ANGBASE`, radians: the direction of angle 0, counter-clockwise
    /// from the x axis.
    pub angle_base: f64,
    /// `$ANGDIR`: angles go clockwise.
    pub angle_clockwise: bool,
}

impl Default for DrawingUnits {
    /// Millimetres, decimal lengths of four decimals, degrees.
    fn default() -> Self {
        DrawingUnits::of(Units::Millimeters)
    }
}

impl DrawingUnits {
    /// A drawing in this unit: decimal lengths of four decimals, decimal
    /// degrees, angle 0 along the x axis, counter-clockwise.
    pub fn of(unit: Units) -> DrawingUnits {
        DrawingUnits {
            unit,
            length_format: LengthFormat::Decimal,
            length_precision: 4,
            angle_format: AngleFormat::Degrees,
            angle_precision: 0,
            angle_base: 0.0,
            angle_clockwise: false,
        }
    }

    /// Millimetres per unit; None for a unitless drawing.
    pub fn mm_per_unit(&self) -> Option<f64> {
        self.unit.millimeters()
    }

    /// A length of the drawing in millimetres (a unitless drawing's as
    /// millimetres): where a drafting value meets the sheets and the 3D
    /// model.
    pub fn to_mm(&self, length: f64) -> f64 {
        length * self.mm_per_unit().unwrap_or(1.0)
    }

    /// A length in millimetres in the drawing's unit.
    pub fn from_mm(&self, mm: f64) -> f64 {
        mm / self.mm_per_unit().unwrap_or(1.0)
    }

    /// The drawing's units per inch (a unitless drawing's: 1), for feet and
    /// inches typed or shown.
    fn units_per_inch(&self) -> f64 {
        match self.mm_per_unit() {
            Some(mm) if mm > 0.0 => 25.4 / mm,
            _ => 1.0,
        }
    }

    // --- Typed lengths -------------------------------------------------------

    /// A length as typed, in the drawing's unit: a number, a fraction, or
    /// feet and inches. None for anything else.
    pub fn parse_length(&self, text: &str) -> Option<f64> {
        let text = text.trim();
        if text.contains('\'') || text.contains('"') {
            return parse_feet_inches(text).map(|inches| inches * self.units_per_inch());
        }
        parse_fraction(text)
    }

    // --- Typed angles --------------------------------------------------------

    /// An angle as typed, as the drawing reads it: radians,
    /// counter-clockwise from the x axis (its base angle and direction
    /// applied; a bearing is the compass's). None for anything else.
    pub fn parse_angle(&self, text: &str) -> Option<f64> {
        let text = text.trim();
        if let Some(bearing) = parse_bearing(text) {
            return Some(bearing);
        }
        let user = self.parse_angle_value(text)?;
        Some(self.from_user_angle(user))
    }

    /// The angle a text gives before the base angle and direction:
    /// radians.
    fn parse_angle_value(&self, text: &str) -> Option<f64> {
        if text.is_empty() {
            return None;
        }
        if let Some(r) = text.strip_suffix(['r', 'R']) {
            return parse_number(r);
        }
        if let Some(g) = text.strip_suffix(['g', 'G']) {
            return parse_number(g).map(|g| g * PI / 200.0);
        }
        if text.contains(['d', 'D', '°', '\'', '"']) {
            return parse_dms(text).map(f64::to_radians);
        }
        let v = parse_number(text)?;
        Some(match self.angle_format {
            AngleFormat::Gradians => v * PI / 200.0,
            AngleFormat::Radians => v,
            _ => v.to_radians(),
        })
    }

    /// An angle as the user reads it (from the base angle, in the
    /// drawing's direction) as radians counter-clockwise from the x axis.
    pub fn from_user_angle(&self, user: f64) -> f64 {
        if self.angle_clockwise {
            self.angle_base - user
        } else {
            self.angle_base + user
        }
    }

    /// An angle (radians counter-clockwise from the x axis) as the user
    /// reads it, from 0 to a full turn.
    pub fn to_user_angle(&self, angle: f64) -> f64 {
        let user = if self.angle_clockwise {
            self.angle_base - angle
        } else {
            angle - self.angle_base
        };
        let user = user.rem_euclid(TAU);
        // A whole turn by rounding is no turn.
        if (TAU - user) < 1e-12 { 0.0 } else { user }
    }

    // --- Shown values ---------------------------------------------------------

    /// A length of the drawing as its format shows it (and as it can be
    /// typed again).
    pub fn show_length(&self, length: f64) -> String {
        let p = usize::from(self.length_precision.min(16));
        match self.length_format {
            LengthFormat::Decimal => no_negative_zero(format!("{length:.p$}")),
            LengthFormat::Scientific => scientific(length, p),
            LengthFormat::Fractional => fraction_text(length, self.length_precision),
            LengthFormat::Engineering | LengthFormat::Architectural => {
                let inches = length / self.units_per_inch();
                feet_inches_text(
                    inches,
                    self.length_format == LengthFormat::Architectural,
                    self.length_precision,
                )
            }
        }
    }

    /// An angle (radians counter-clockwise from the x axis) as the
    /// drawing's format shows it (and as it can be typed again).
    pub fn show_angle(&self, angle: f64) -> String {
        let p = usize::from(self.angle_precision.min(16));
        let user = self.to_user_angle(angle);
        match self.angle_format {
            AngleFormat::Degrees => no_negative_zero(format!("{:.p$}", user.to_degrees())),
            AngleFormat::DegreesMinutesSeconds => dms_text(user.to_degrees(), self.angle_precision),
            AngleFormat::Gradians => format!(
                "{}g",
                no_negative_zero(format!("{:.p$}", user * 200.0 / PI))
            ),
            AngleFormat::Radians => format!("{}r", no_negative_zero(format!("{user:.p$}"))),
            AngleFormat::Surveyor => bearing_text(angle, self.angle_precision),
        }
    }
}

// --- Numbers, fractions, feet and inches ----------------------------------------

/// A number as typed: digits with an optional sign, decimal point and
/// exponent; None for anything else or a number without end.
pub fn parse_number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty()
        || !text
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'+' | b'-' | b'e' | b'E'))
    {
        return None;
    }
    text.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A number or a fraction: `12.5`, `3/4`, `1-3/4`, `1 3/4`, signed.
pub fn parse_fraction(text: &str) -> Option<f64> {
    let text = text.trim();
    if let Some(v) = parse_number(text) {
        return Some(v);
    }
    let (sign, body) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest.trim_start()),
        None => (1.0, text.strip_prefix('+').unwrap_or(text).trim_start()),
    };
    let (whole, part) = match body.rsplit_once([' ', '-']) {
        Some((whole, part)) if part.contains('/') => (whole.trim(), part.trim()),
        _ => ("0", body),
    };
    let (num, den) = part.split_once('/')?;
    let whole = unsigned(whole)?;
    let num = unsigned(num)?;
    let den = unsigned(den).filter(|d| *d > 0.0)?;
    Some(sign * (whole + num / den))
}

/// A number without a sign.
fn unsigned(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.starts_with(['-', '+']) {
        return None;
    }
    parse_number(text)
}

/// Feet and inches as typed: `12'`, `12'6"`, `12'-6"`, `12'6-1/2"`,
/// `12'6 1/2"`, `6"`, `-1'6"`; inches. The inch mark may be left out
/// after feet (`12'6`).
fn parse_feet_inches(text: &str) -> Option<f64> {
    let text = text.trim();
    let (sign, body) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest.trim_start()),
        None => (1.0, text),
    };
    let feet_given = body.contains('\'');
    let (feet, rest) = match body.split_once('\'') {
        Some((feet, rest)) => (unsigned_fraction(feet)?, rest.trim()),
        None => (0.0, body),
    };
    let inches_text = rest.strip_suffix('"').unwrap_or(rest).trim();
    // `12'-6"`: the dash between feet and inches.
    let inches_text = inches_text.strip_prefix('-').unwrap_or(inches_text).trim();
    let inches = if inches_text.is_empty() {
        // `12'` or `12'"`; a mark alone is no length.
        if feet_given && (rest.is_empty() || rest == "\"") {
            0.0
        } else {
            return None;
        }
    } else {
        unsigned_fraction(inches_text)?
    };
    if body.matches('\'').count() > 1 || rest.matches('"').count() > 1 {
        return None;
    }
    Some(sign * (feet * 12.0 + inches))
}

/// A number or a fraction without a sign.
fn unsigned_fraction(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.starts_with(['-', '+']) {
        return None;
    }
    parse_fraction(text)
}

/// Degrees, minutes and seconds as typed: `45d30'15"`, `45°30'`, `45d`,
/// `-12.5d`; degrees.
fn parse_dms(text: &str) -> Option<f64> {
    let (sign, body) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest.trim_start()),
        None => (1.0, text),
    };
    let (degrees, rest) = match body.split_once(['d', 'D', '°']) {
        Some((d, rest)) => (unsigned(d)?, rest.trim()),
        None => (0.0, body),
    };
    let (minutes, rest) = match rest.split_once('\'') {
        Some((m, rest)) => (unsigned(m)?, rest.trim()),
        None => (0.0, rest),
    };
    let seconds = match rest.strip_suffix('"') {
        Some(s) => unsigned(s)?,
        None if rest.is_empty() => 0.0,
        None => return None,
    };
    Some(sign * (degrees + minutes / 60.0 + seconds / 3600.0))
}

/// A surveyor's bearing: `N45d30'E`, `S20W`, `N`, `E`, `S`, `W`; radians
/// counter-clockwise from east.
fn parse_bearing(text: &str) -> Option<f64> {
    let upper = text.trim().to_ascii_uppercase();
    match upper.as_str() {
        "E" => return Some(0.0),
        "N" => return Some(FRAC_PI_2),
        "W" => return Some(PI),
        "S" => return Some(3.0 * FRAC_PI_2),
        _ => {}
    }
    let first = upper.chars().next()?;
    let last = upper.chars().last()?;
    if !matches!(first, 'N' | 'S') || !matches!(last, 'E' | 'W') || upper.len() < 3 {
        return None;
    }
    let inner = &text.trim()[1..text.trim().len() - 1];
    let inner = inner.trim();
    let degrees = parse_number(inner)
        .or_else(|| parse_dms(inner))
        .filter(|d| (0.0..=90.0).contains(d))?;
    let b = degrees.to_radians();
    Some(match (first, last) {
        ('N', 'E') => FRAC_PI_2 - b,
        ('N', _) => FRAC_PI_2 + b,
        ('S', 'E') => 3.0 * FRAC_PI_2 + b,
        _ => 3.0 * FRAC_PI_2 - b,
    })
}

// --- Shown values -----------------------------------------------------------------

/// A number's text without a negative zero.
fn no_negative_zero(text: String) -> String {
    let all_zero = text
        .trim_start_matches('-')
        .chars()
        .all(|c| c == '0' || c == '.');
    if text.starts_with('-') && all_zero {
        text[1..].to_string()
    } else {
        text
    }
}

/// `1.2500E+01`.
fn scientific(v: f64, p: usize) -> String {
    if v == 0.0 || !v.is_finite() {
        return format!("{:.p$}E+00", 0.0);
    }
    let mut exponent = v.abs().log10().floor() as i32;
    let mut mantissa = v / 10f64.powi(exponent);
    // Rounding may give 10.0: one more digit in the exponent.
    let rounded: f64 = format!("{mantissa:.p$}").parse().unwrap_or(mantissa);
    if rounded.abs() >= 10.0 {
        exponent += 1;
        mantissa = v / 10f64.powi(exponent);
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa:.p$}E{sign}{:02}", exponent.abs())
}

/// A value rounded to the nearest 1/2^precision as (whole, numerator,
/// denominator), the fraction reduced; the sign apart.
fn split_fraction(v: f64, precision: u8) -> (f64, u64, u64) {
    let den = 1u64 << precision.min(8);
    let units = (v.abs() * den as f64).round() as u64;
    let whole = (units / den) as f64;
    let mut num = units % den;
    let mut den = den;
    while num > 0 && num.is_multiple_of(2) {
        num /= 2;
        den /= 2;
    }
    (whole, num, den)
}

/// `12 1/2`, `-3/4`, `5`.
fn fraction_text(v: f64, precision: u8) -> String {
    let (whole, num, den) = split_fraction(v, precision);
    let sign = if v < 0.0 && (whole > 0.0 || num > 0) {
        "-"
    } else {
        ""
    };
    match (whole, num) {
        (_, 0) => format!("{sign}{whole}"),
        (0.0, _) => format!("{sign}{num}/{den}"),
        _ => format!("{sign}{whole} {num}/{den}"),
    }
}

/// Feet and inches: engineering `1'-3.50"`, architectural `1'-3 1/2"`.
fn feet_inches_text(inches: f64, architectural: bool, precision: u8) -> String {
    let sign = if inches < 0.0 { "-" } else { "" };
    let a = inches.abs();
    if architectural {
        let (whole, num, den) = split_fraction(a, precision);
        let feet = (whole / 12.0).floor();
        let rest = whole - feet * 12.0;
        let inch = if num == 0 {
            format!("{rest}")
        } else {
            format!("{rest} {num}/{den}")
        };
        let text = format!("{feet}'-{inch}\"");
        if text == "0'-0\"" {
            text
        } else {
            format!("{sign}{text}")
        }
    } else {
        let p = usize::from(precision.min(16));
        let factor = 10f64.powi(i32::from(precision.min(16)));
        let rounded = (a * factor).round() / factor;
        let feet = (rounded / 12.0).floor();
        let rest = rounded - feet * 12.0;
        let text = format!("{feet}'-{rest:.p$}\"");
        if rounded == 0.0 {
            text
        } else {
            format!("{sign}{text}")
        }
    }
}

/// Degrees as `45d30'15"` at a precision: 0 degrees, 1–2 minutes, 3–4
/// seconds, more: decimals of the seconds.
fn dms_text(degrees: f64, precision: u8) -> String {
    let sign = if degrees < 0.0 { "-" } else { "" };
    let d = degrees.abs();
    match precision {
        0 => format!("{sign}{}d", d.round()),
        1 | 2 => {
            let total = (d * 60.0).round();
            format!("{sign}{}d{}'", (total / 60.0).floor(), total % 60.0)
        }
        _ => {
            let decimals = usize::from(precision.saturating_sub(4).min(8));
            let factor = 10f64.powi(decimals as i32);
            let total = (d * 3600.0 * factor).round() / factor;
            let whole_minutes = (total / 60.0).floor();
            let seconds = total - whole_minutes * 60.0;
            format!(
                "{sign}{}d{}'{seconds:.decimals$}\"",
                (whole_minutes / 60.0).floor(),
                whole_minutes % 60.0
            )
        }
    }
}

/// A direction (radians counter-clockwise from east) as a surveyor's
/// bearing: `N45d0'E`; the four directions as their letters.
fn bearing_text(angle: f64, precision: u8) -> String {
    let deg = angle.to_degrees().rem_euclid(360.0);
    let near = |v: f64| (deg - v).abs() < 1e-9 || (deg - v - 360.0).abs() < 1e-9;
    if near(0.0) {
        return "E".to_string();
    }
    if near(90.0) {
        return "N".to_string();
    }
    if near(180.0) {
        return "W".to_string();
    }
    if near(270.0) {
        return "S".to_string();
    }
    let (ns, b, ew) = if deg < 90.0 {
        ('N', 90.0 - deg, 'E')
    } else if deg < 180.0 {
        ('N', deg - 90.0, 'W')
    } else if deg < 270.0 {
        ('S', 270.0 - deg, 'W')
    } else {
        ('S', deg - 270.0, 'E')
    };
    format!("{ns}{}{ew}", dms_text(b, precision))
}

#[cfg(test)]
mod tests;
