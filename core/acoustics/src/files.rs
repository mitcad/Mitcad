// SPDX-License-Identifier: MIT
//! The text files of loudspeaker building, read from and written to a
//! string: `.wdr` (a driver's values), `.frd` (level and phase over
//! frequency) and `.zma` (impedance and phase).
//!
//! They have no standard. Read are the usual variants: comments of every
//! sort, a head of text, blanks, tabs, commas or semicolons between the
//! numbers, a comma for the decimal point, no phase, a byte order mark,
//! either line end. What is no such file, or no possible value, is refused
//! with the line's number.

mod curves;
mod wdr;

pub use curves::{read_frd, read_zma, write_frd, write_zma};
pub use wdr::{DriverFile, read_wdr, write_wdr};

use crate::error::AcousticsError;

/// A line refused.
fn line_error<T>(line: usize, what: impl Into<String>) -> Result<T, AcousticsError> {
    Err(AcousticsError::Line {
        line,
        what: what.into(),
    })
}

/// The lines of a text with their numbers from 1, without a byte order
/// mark and blanks at the ends.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.strip_prefix('\u{feff}')
        .unwrap_or(text)
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line.trim()))
}
