// SPDX-License-Identifier: MIT
//! The unit a setup sheet is written in (mitcad#7224): the setup's Program
//! Units, so that the operator reads the same numbers on the sheet as on
//! the control. Everything the sheet says of a length, a position or a
//! feed goes through [`SheetUnits`]: millimetres with three decimals,
//! inches with four, trailing zeros left out.

use crate::cam::engine::Units;

const MM_PER_INCH: f64 = 25.4;

/// The unit a setup's sheet is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SheetUnits {
    inches: bool,
}

/// A number with at most so many decimals, no zeros after the last.
fn rounded(value: f64, decimals: usize) -> String {
    let step = 10_f64.powi(decimals as i32);
    let s = format!("{:.decimals$}", (value * step).round() / step);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

/// An angle, in degrees whatever the lengths' unit.
pub(super) fn degrees(angle: f64) -> String {
    format!("{}\u{b0}", rounded(angle, 3))
}

impl From<Units> for SheetUnits {
    fn from(units: Units) -> Self {
        SheetUnits {
            inches: units == Units::Inches,
        }
    }
}

impl SheetUnits {
    /// The lengths' unit as written after a number.
    pub(super) fn name(self) -> &'static str {
        if self.inches { "in" } else { "mm" }
    }

    /// The line at the top of a setup's page that says its unit: a word of
    /// the sheet's ([`super::setup_sheet::SHEET_LABELS`]).
    pub(super) fn line(self) -> &'static str {
        if self.inches {
            "All lengths in inches, feeds in in/min"
        } else {
            "All lengths in millimeters, feeds in mm/min"
        }
    }

    /// `mm` millimetres (or mm/min) in the unit, without the unit's name.
    pub(super) fn number(self, mm: f64) -> String {
        let (value, decimals) = if self.inches {
            (mm / MM_PER_INCH, 4_usize)
        } else {
            (mm, 3)
        };
        rounded(value, decimals)
    }

    /// A length with its unit.
    pub(super) fn length(self, mm: f64) -> String {
        format!("{} {}", self.number(mm), self.name())
    }

    /// A feed with its unit, from mm/min.
    pub(super) fn feed(self, mm_per_min: f64) -> String {
        format!("{} {}/min", self.number(mm_per_min), self.name())
    }

    /// A range of one axis: from its low to its high end.
    pub(super) fn range(self, lo: f64, hi: f64) -> String {
        format!(
            "{} \u{2026} {} {}",
            self.number(lo),
            self.number(hi),
            self.name()
        )
    }

    /// A sentence of the model (why a setup has no sheet), which has its
    /// lengths in millimetres, with them in the unit. The `names` in it (a
    /// tool's, an operation's) stay as written.
    pub(super) fn sentence(self, text: &str, names: &[String]) -> String {
        if !self.inches {
            return text.to_owned();
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(first) = rest.chars().next() {
            let name = names
                .iter()
                .filter(|n| n.contains("mm") && rest.starts_with(n.as_str()))
                .max_by_key(|n| n.len());
            if let Some(name) = name {
                out.push_str(name);
                rest = &rest[name.len()..];
                continue;
            }
            if !first.is_ascii_digit() {
                out.push(first);
                rest = &rest[first.len_utf8()..];
                continue;
            }
            let end = rest
                .find(|c: char| !c.is_ascii_digit() && c != '.')
                .unwrap_or(rest.len());
            let (number, after) = rest.split_at(end);
            let unit = after.trim_start_matches([' ', '\u{a0}']);
            let millimetres = unit
                .strip_prefix("mm")
                .filter(|next| !next.starts_with(char::is_alphanumeric));
            match (number.parse::<f64>(), millimetres) {
                (Ok(value), Some(next)) => {
                    out.push_str(&self.length(value));
                    rest = next;
                }
                _ => {
                    out.push_str(number);
                    rest = after;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MM: SheetUnits = SheetUnits { inches: false };
    const INCH: SheetUnits = SheetUnits { inches: true };

    #[test]
    fn millimetres_have_three_decimals_and_inches_four() {
        assert_eq!(MM.number(10.0), "10");
        assert_eq!(MM.number(2.505), "2.505");
        assert_eq!(MM.number(0.1236), "0.124");
        assert_eq!(MM.number(-0.0001), "0");
        assert_eq!(MM.length(100.0), "100 mm");
        assert_eq!(MM.feed(1200.0), "1200 mm/min");
        assert_eq!(MM.range(-1.5, 20.0), "-1.5 \u{2026} 20 mm");
        assert_eq!(INCH.number(25.4), "1");
        assert_eq!(INCH.number(-0.001), "0");
        assert_eq!(INCH.length(1.5875), "0.0625 in");
        assert_eq!(INCH.length(25.0), "0.9843 in");
        assert_eq!(INCH.feed(200.0), "7.874 in/min");
        assert_eq!(INCH.range(-2.54, 254.0), "-0.1 \u{2026} 10 in");
        assert_eq!(SheetUnits::from(Units::Inches), INCH);
        assert_eq!(SheetUnits::from(Units::Millimetres), MM);
    }

    #[test]
    fn a_sentence_has_its_lengths_in_the_unit_and_its_names_as_written() {
        let names = ["10 mm flat end mill".to_owned(), String::new()];
        let text = "The 10 mm flat end mill cuts to Z-12.7 mm at 254 mm/min, 3 of 25.4 mm\u{b2}.";
        assert_eq!(MM.sentence(text, &names), text);
        assert_eq!(
            INCH.sentence(text, &names),
            "The 10 mm flat end mill cuts to Z-0.5 in at 10 in/min, 3 of 25.4 mm\u{b2}."
        );
        assert_eq!(INCH.sentence("0.5.1 mm, 7", &[]), "0.5.1 mm, 7");
    }
}
