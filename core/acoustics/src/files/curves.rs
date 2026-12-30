// SPDX-License-Identifier: MIT
//! `.frd` and `.zma`: a line per frequency with its level (dB) or impedance
//! (Ω) and its phase in degrees.

use super::{line_error, lines};
use crate::curve::Curve;
use crate::error::{AcousticsError, setup};

/// The characters a comment starts with.
const COMMENTS: [char; 8] = ['*', '#', ';', '"', '\'', '/', '!', '%'];

/// The highest frequency taken for one, Hz.
const HIGHEST: f64 = 1e6;

/// Reads a `.frd` file: level in dB and phase in degrees.
pub fn read_frd(text: &str) -> Result<Curve, AcousticsError> {
    read(text, |level| {
        (level.abs() > 300.0).then_some("a level must lie between -300 and 300 dB")
    })
}

/// Reads a `.zma` file: the size of the impedance in Ω and its phase in
/// degrees.
pub fn read_zma(text: &str) -> Result<Curve, AcousticsError> {
    read(text, |size| {
        if size <= 0.0 {
            Some("an impedance must be over zero")
        } else if size > 1e6 {
            Some("an impedance cannot be over a million ohms")
        } else {
            None
        }
    })
}

/// Writes a `.frd` file with a line of comment.
pub fn write_frd(curve: &Curve, comment: &str) -> Result<String, AcousticsError> {
    write(curve, comment, "Frequency (Hz), level (dB), phase (deg)")
}

/// Writes a `.zma` file with a line of comment.
pub fn write_zma(curve: &Curve, comment: &str) -> Result<String, AcousticsError> {
    write(
        curve,
        comment,
        "Frequency (Hz), impedance (ohm), phase (deg)",
    )
}

/// The numbers of a line. A comma stands for the decimal point when nothing
/// else in the line does and it does not part the numbers itself.
fn numbers(line: &str) -> Option<Vec<f64>> {
    let parts = |c: char| c.is_whitespace() || c == ';';
    let fields = line.split(parts).filter(|field| !field.is_empty()).count();
    let comma_ends = line
        .split(parts)
        .any(|field| field.ends_with(',') || field.starts_with(','));
    let comma_parts = line.contains('.') || fields < 2 || comma_ends;
    line.split(|c: char| parts(c) || (comma_parts && c == ','))
        .filter(|field| !field.is_empty())
        .map(|field| {
            let field = field.replace(',', ".");
            field.parse::<f64>().ok().filter(|value| value.is_finite())
        })
        .collect()
}

fn read(
    text: &str,
    refused: impl Fn(f64) -> Option<&'static str>,
) -> Result<Curve, AcousticsError> {
    let mut curve = Curve::default();
    // Whether the lines have a phase, from the first one.
    let mut phases = None;
    for (number, line) in lines(text) {
        if line.is_empty() || line.starts_with(COMMENTS) {
            continue;
        }
        let Some(values) = numbers(line) else {
            if curve.frequencies.is_empty() && !line.starts_with(|c: char| c.is_ascii_digit()) {
                // A head: titles of the columns, a name.
                continue;
            }
            return line_error(number, "this is not a frequency with its values");
        };
        let [frequency, value, rest @ ..] = &values[..] else {
            return line_error(number, "a frequency needs a value beside it");
        };
        if *frequency == 0.0 && curve.frequencies.is_empty() {
            // The first point of a transform, which no chart shows.
            continue;
        }
        if *frequency < 0.0 || *frequency > HIGHEST {
            return line_error(number, "this is not a possible frequency");
        }
        if let Some(last) = curve.frequencies.last() {
            if frequency < last {
                return line_error(number, "the frequency is lower than the one before it");
            }
            if frequency == last {
                // Two that its digits do not tell apart: the first counts.
                continue;
            }
        }
        if let Some(what) = refused(*value) {
            return line_error(number, what);
        }
        let phase = rest.first();
        if *phases.get_or_insert(phase.is_some()) != phase.is_some() {
            return line_error(number, "some lines have a phase and others have none");
        }
        if let Some(phase) = phase {
            if phase.abs() > 1e7 {
                return line_error(number, "this is not a possible phase");
            }
            curve.phases.push(*phase);
        }
        curve.frequencies.push(*frequency);
        curve.values.push(*value);
    }
    if curve.frequencies.len() < 2 {
        return setup("the file has no curve: it needs a line for each of two or more frequencies");
    }
    Ok(curve)
}

fn write(curve: &Curve, comment: &str, columns: &str) -> Result<String, AcousticsError> {
    curve.check()?;
    let mut text = String::new();
    for line in comment.lines().chain([columns]) {
        text.push_str("* ");
        text.push_str(line.trim());
        text.push('\n');
    }
    for (index, frequency) in curve.frequencies.iter().enumerate() {
        let value = curve.values[index];
        let phase = curve.phases.get(index).copied().unwrap_or(0.0);
        // The phase as charts of these files have it: -180 to 180.
        let phase = phase - 360.0 * (phase / 360.0).round();
        text.push_str(&format!("{frequency:.4}\t{value:.4}\t{phase:.4}\n"));
    }
    Ok(text)
}
