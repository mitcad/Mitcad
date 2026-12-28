// SPDX-License-Identifier: MIT
//! The bolts, nuts and washers of the component libraries (mitcad#7429):
//! what a component is by the standard its library gives it, and the thread
//! and the length of each of its rows by the values of its options. How a
//! library names its components and options does not matter
//! (`docs/libraries.md`, "Bolts, nuts and washers").

use crate::DocState;
use crate::features::ThreadStandard;
use crate::features::thread_table;

/// What a fastener is to a bolted joint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FastenerKind {
    /// A screw or bolt with a hexagon head.
    Screw,
    /// A hexagon nut.
    Nut,
    /// A plain washer.
    Washer,
}

/// The standards of each kind, without spaces.
const STANDARDS: [(FastenerKind, &[&str]); 3] = [
    (
        FastenerKind::Screw,
        &[
            "ISO4014",
            "ISO4017",
            "ISO8676",
            "ISO8765",
            "DIN931",
            "DIN933",
            "DIN960",
            "DIN961",
            "ASMEB18.2.1",
        ],
    ),
    (
        FastenerKind::Nut,
        &[
            "ISO4032",
            "ISO4033",
            "ISO8673",
            "ISO8674",
            "DIN934",
            "ASMEB18.2.2",
        ],
    ),
    (
        FastenerKind::Washer,
        &[
            "ISO7089",
            "ISO7090",
            "ISO7091",
            "DIN125",
            "DIN126",
            "ASMEB18.21.1",
            "ASMEB18.22.1",
        ],
    ),
];

/// The kind of the parts of a standard (`ISO 4017 / DIN 933`, `DIN EN ISO
/// 4032:2013`); None for any other standard.
pub fn kind_of_standard(standard: &str) -> Option<FastenerKind> {
    let text: String = standard
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect();
    // (`DIN 125 A` is of DIN 125, `DIN 1255` is not.)
    let names = |name: &str| {
        text.match_indices(name).any(|(at, _)| {
            let rest = &text[at + name.len()..];
            !rest.starts_with(|c: char| c.is_ascii_digit())
        })
    };
    STANDARDS
        .iter()
        .find(|(_, list)| list.iter().any(|name| names(name)))
        .map(|(kind, _)| *kind)
}

/// A row of a fastener's table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FastenerRow {
    /// The row's name.
    pub row: String,
    /// Its thread as the library writes it (`M16`, `1/2-13 UNC`), a
    /// washer's the size it is for.
    pub thread: String,
    /// A screw's length as the library writes it (`60`, `2 1/4 in`).
    pub length: Option<String>,
}

/// A library component that is a bolt, a nut or a washer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fastener {
    pub kind: FastenerKind,
    pub rows: Vec<FastenerRow>,
}

impl Fastener {
    /// What a component is by its `standards` and its design; None for one
    /// of no fastener's standard.
    pub fn of<'a>(standards: impl IntoIterator<Item = &'a str>, design: &DocState) -> Option<Self> {
        let kind = standards.into_iter().find_map(kind_of_standard)?;
        let table = &design.configurations;
        let rows = table
            .rows
            .iter()
            .filter_map(|row| {
                let texts = table.row_option_texts(row);
                let values: Vec<&str> = table
                    .options
                    .iter()
                    .filter_map(|option| texts.get(option).map(String::as_str))
                    .chain([row.name.as_str()])
                    .collect();
                let (thread, length) = thread_and_length(&values, kind == FastenerKind::Screw)?;
                Some(FastenerRow {
                    row: row.name.clone(),
                    thread,
                    length,
                })
            })
            .collect();
        Some(Self { kind, rows })
    }
}

/// The thread among a row's values and, `with_length`, the length: each a
/// value of its own (`M16` and `60`), or both in one (`M16x60`).
fn thread_and_length(values: &[&str], with_length: bool) -> Option<(String, Option<String>)> {
    // (`2 1/4 in` may be a length: a value with its pitch comes first.)
    let is_thread = |value: &str| BoltThread::of(value).is_some_and(|t| t.pitch.is_some());
    let at = values
        .iter()
        .position(|v| is_thread(v))
        .or_else(|| values.iter().position(|v| BoltThread::of(v).is_some()));
    if let Some(at) = at {
        let thread = values[at].trim().to_owned();
        if !with_length {
            return Some((thread, None));
        }
        let own = values
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != at)
            .find(|(_, v)| fastener_length(v).is_some());
        if let Some((_, length)) = own {
            return Some((thread, Some(length.trim().to_owned())));
        }
    }
    values.iter().find_map(|value| {
        let value = value.replace('×', "x");
        let (thread, length) = value.rsplit_once(['x', 'X'])?;
        BoltThread::of(thread)?;
        fastener_length(length)?;
        Some((
            thread.trim().to_owned(),
            with_length.then(|| length.trim().to_owned()),
        ))
    })
}

/// A length as a fastener's row writes it, mm: `60`, `60 mm`, `2 1/4 in`.
pub fn fastener_length(text: &str) -> Option<f64> {
    let text = text.trim();
    let mm = if let Some(inches) = text.strip_suffix("in").or_else(|| text.strip_suffix('"')) {
        25.4 * inches_of(inches)?
    } else {
        let number = text.strip_suffix("mm").unwrap_or(text).trim();
        number.replace(',', ".").parse::<f64>().ok()?
    };
    (mm.is_finite() && mm > 0.0).then_some(mm)
}

/// A whole number or a fraction of an inch: `2`, `1/2`.
fn inch_word(word: &str) -> Option<f64> {
    let value = match word.split_once('/') {
        Some((over, under)) => over.parse::<f64>().ok()? / under.parse::<f64>().ok()?,
        None => word.parse::<f64>().ok()?,
    };
    (value.is_finite() && value > 0.0).then_some(value)
}

/// Inches: `2`, `1/2`, `2 1/4`, `2-1/4`.
fn inches_of(text: &str) -> Option<f64> {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c == '-')
        .filter(|word| !word.is_empty())
        .collect();
    match words.as_slice() {
        [one] => inch_word(one),
        [whole, part] if !whole.contains('/') && part.contains('/') => {
            Some(inch_word(whole)? + inch_word(part)?)
        }
        _ => None,
    }
}

/// A bolt's thread by its size: `M16`, `M16x1.5`, `1/2`, `1 1/8`, `1/2-13
/// UNC`, `1 1/8-8 UN`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoltThread {
    pub metric: bool,
    /// The outside diameter, mm.
    pub diameter: f64,
    /// The pitch, mm; None where neither the text nor the thread tables
    /// give it (an inch size alone, a washer's).
    pub pitch: Option<f64>,
}

/// How close two sizes of one thread are, mm.
const SAME: f64 = 1e-3;

impl BoltThread {
    pub fn of(text: &str) -> Option<Self> {
        let text = text.trim().replace('×', "x");
        if text.starts_with(['M', 'm']) {
            let data = thread_table::lookup(ThreadStandard::IsoMetric, &text).ok()?;
            return Some(Self {
                metric: true,
                diameter: data.major,
                pitch: Some(data.pitch),
            });
        }
        // The series after the size and the threads per inch.
        let upper = text.to_uppercase();
        let (rest, series) = ["UNEF", "UNC", "UNF", "UN"]
            .iter()
            .find_map(|series| Some((upper.strip_suffix(*series)?, Some(*series))))
            .unwrap_or((upper.as_str(), None));
        let rest = rest.replace('"', " ");
        let rest = rest.trim().trim_end_matches("IN").trim();
        // (A size is no plain number: `16` is a length or a diameter in mm.)
        if series.is_none() && !rest.contains(['/', '-']) && !text.contains(['"', 'i', 'I']) {
            return None;
        }
        let words: Vec<&str> = rest
            .split(|c: char| c.is_whitespace() || c == '-')
            .filter(|word| !word.is_empty())
            .collect();
        let (size, left) = match words.as_slice() {
            [whole, part, left @ ..] if !whole.contains('/') && part.contains('/') => {
                (inch_word(whole)? + inch_word(part)?, left)
            }
            [size, left @ ..] => (inch_word(size)?, left),
            [] => return None,
        };
        let diameter = 25.4 * size;
        let pitch = match left {
            [] => series.and_then(|series| inch_pitch(diameter, series)),
            [per_inch] => Some(25.4 / inch_word(per_inch).filter(|n| *n >= 1.0)?),
            _ => return None,
        };
        Some(Self {
            metric: false,
            diameter,
            pitch,
        })
    }

    /// The threads a bolt of this size has: its own, and for an inch size
    /// without its threads per inch the coarse one, and over 1 inch the one
    /// of 8 threads per inch that flanges are bolted with.
    pub fn choices(&self) -> Vec<Self> {
        if self.pitch.is_some() {
            return vec![*self];
        }
        let coarse = inch_pitch(self.diameter, "UNC");
        let eight = (self.diameter > 25.4 + SAME).then_some(25.4 / 8.0);
        [coarse, eight]
            .into_iter()
            .flatten()
            .map(|pitch| Self {
                pitch: Some(pitch),
                ..*self
            })
            .collect()
    }

    pub fn same_size(&self, other: &Self) -> bool {
        self.metric == other.metric && (self.diameter - other.diameter).abs() <= SAME
    }

    /// Whether a screw and a nut of the two threads go together.
    pub fn same_thread(&self, other: &Self) -> bool {
        self.same_size(other)
            && matches!((self.pitch, other.pitch), (Some(a), Some(b)) if (a - b).abs() <= SAME)
    }

    /// The height of a hexagon nut of this size, mm.
    pub fn nut_height(&self) -> Option<f64> {
        let list: &[(f64, f64)] = if self.metric {
            &METRIC_NUTS
        } else {
            &INCH_NUTS
        };
        let unit = if self.metric { 1.0 } else { 25.4 };
        list.iter()
            .find(|(size, _)| (size * unit - self.diameter).abs() <= SAME)
            .map(|(_, height)| height * unit)
    }
}

/// The pitch of an inch size in a series of the thread tables, mm.
fn inch_pitch(diameter: f64, series: &str) -> Option<f64> {
    thread_table::sizes(ThreadStandard::Unified)
        .iter()
        .filter(|size| (size.major - diameter).abs() <= SAME)
        .flat_map(|size| &size.designations)
        .find(|name| name.split_whitespace().last() == Some(series))
        .and_then(|name| thread_table::lookup(ThreadStandard::Unified, name).ok())
        .map(|data| data.pitch)
}

/// The nuts of ISO 4032: size and greatest height, mm.
const METRIC_NUTS: [(f64, f64); 23] = [
    (5.0, 4.7),
    (6.0, 5.2),
    (8.0, 6.8),
    (10.0, 8.4),
    (12.0, 10.8),
    (14.0, 12.8),
    (16.0, 14.8),
    (18.0, 15.8),
    (20.0, 18.0),
    (22.0, 19.4),
    (24.0, 21.5),
    (27.0, 23.8),
    (30.0, 25.6),
    (33.0, 28.7),
    (36.0, 31.0),
    (39.0, 33.4),
    (42.0, 34.0),
    (45.0, 36.0),
    (48.0, 38.0),
    (52.0, 42.0),
    (56.0, 45.0),
    (60.0, 48.0),
    (64.0, 51.0),
];

/// The nuts of ASME B18.2.2: size and height, inches; hex nuts to 1 1/2,
/// heavy hex nuts over it.
const INCH_NUTS: [(f64, f64); 22] = [
    (1.0 / 4.0, 7.0 / 32.0),
    (5.0 / 16.0, 17.0 / 64.0),
    (3.0 / 8.0, 21.0 / 64.0),
    (7.0 / 16.0, 3.0 / 8.0),
    (1.0 / 2.0, 7.0 / 16.0),
    (9.0 / 16.0, 31.0 / 64.0),
    (5.0 / 8.0, 35.0 / 64.0),
    (3.0 / 4.0, 41.0 / 64.0),
    (7.0 / 8.0, 3.0 / 4.0),
    (1.0, 55.0 / 64.0),
    (1.125, 31.0 / 32.0),
    (1.25, 1.0 + 1.0 / 16.0),
    (1.375, 1.0 + 11.0 / 64.0),
    (1.5, 1.0 + 9.0 / 32.0),
    (1.625, 1.0 + 19.0 / 32.0),
    (1.75, 1.0 + 23.0 / 32.0),
    (1.875, 1.0 + 27.0 / 32.0),
    (2.0, 1.0 + 31.0 / 32.0),
    (2.25, 2.0 + 13.0 / 64.0),
    (2.5, 2.0 + 29.0 / 64.0),
    (2.75, 2.0 + 45.0 / 64.0),
    (3.0, 2.0 + 61.0 / 64.0),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_is_read_as_libraries_and_flanges_write_it() {
        let coarse = BoltThread::of("1/2-13 UNC").unwrap();
        assert!((coarse.diameter - 12.7).abs() < 1e-9);
        assert!((coarse.pitch.unwrap() - 25.4 / 13.0).abs() < 1e-9);
        // A size alone takes the coarse thread, and over an inch 8 an inch.
        let of = |text: &str| BoltThread::of(text).unwrap();
        assert!(of("1/2").choices()[0].same_thread(&coarse));
        for text in ["1 1/8", "1-1/8", "1 1/8 in"] {
            let choices = of(text).choices();
            assert_eq!(choices.len(), 2, "{text}");
            assert!(choices[0].same_thread(&of("1 1/8-7 UNC")), "{text}");
            assert!(choices[1].same_thread(&of("1-1/8-8 UN")), "{text}");
        }
        assert!(of("M16").same_thread(&of("M16x2")));
        assert!(!of("M16").same_thread(&of("M16x1.5")));
        for text in ["M16x60", "60", "Narrow", "2 1/4 1/2", ""] {
            assert_eq!(BoltThread::of(text), None, "{text}");
        }
    }

    #[test]
    fn a_rows_thread_and_length_are_two_values_or_one() {
        let read = |values: &[&str]| thread_and_length(values, true);
        let is = |thread: &str, length: &str| Some((thread.to_owned(), Some(length.to_owned())));
        assert_eq!(read(&["M16", "60", "M16x60"]), is("M16", "60"));
        assert_eq!(read(&["M16x1.5x60"]), is("M16x1.5", "60"));
        assert_eq!(
            read(&["2 1/4 in", "1/2-13 UNC", "any"]),
            is("1/2-13 UNC", "2 1/4 in")
        );
        assert_eq!(
            read(&["1/2-13 UNC x 2 1/4 in"]),
            is("1/2-13 UNC", "2 1/4 in")
        );
        assert_eq!(fastener_length("2 1/4 in"), Some(57.15));
    }
}
