// SPDX-License-Identifier: MIT
//! Shape source files (`.shp`): the text a compiled shape file is made
//! from, compiled here into the same [`ShapeFont`].
//!
//! - A shape starts with a line `*number,bytes,name`, its specification
//!   bytes follow on the next lines, separated by commas; parentheses only
//!   group them. `bytes` counts them, the 0 that ends them included.
//! - A number with a leading 0 is hexadecimal (`012`, `*00041`), any other
//!   decimal; a byte may be negative (`-3`, written as the byte of its
//!   two's complement).
//! - A text font's header is shape 0 (`*0,4,name`, then above, below,
//!   modes, 0); a Unicode font starts with `*UNIFONT,6,name` (then above,
//!   below, modes, encoding, embedding, 0); a big font with
//!   `*BIGFONT count,ranges,first,last,…` before its shape 0.
//! - `;` starts a comment to the line's end.

use super::{FontError, FontKind, Shape, ShapeFont};

/// Compiles a shape source file. A line it cannot read, or a shape whose
/// bytes do not match its count or do not end with 0, refuses the file,
/// saying where.
pub fn compile_shp(text: &str) -> Result<ShapeFont, FontError> {
    let mut font = ShapeFont::new(FontKind::Shapes);
    let mut pending: Option<Pending> = None;
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.split(';').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        if let Some(head) = line.strip_prefix('*') {
            if let Some(done) = pending.take() {
                done.finish(&mut font)?;
            }
            let head = head.trim();
            let upper = head.to_ascii_uppercase();
            if let Some(rest) = upper.strip_prefix("BIGFONT") {
                font.kind = FontKind::Big;
                font.ranges = big_font_ranges(rest, line_no)?;
                continue;
            }
            let fields: Vec<&str> = head.splitn(3, ',').collect();
            if fields.len() < 2 {
                return Err(at(line_no, "a shape's first line is *number,bytes,name"));
            }
            let code = if fields[0].trim().eq_ignore_ascii_case("UNIFONT") {
                font.kind = FontKind::Unicode;
                0
            } else {
                number(fields[0], line_no)?
            };
            let declared = fields[1]
                .trim()
                .parse::<usize>()
                .map_err(|_| at(line_no, "a shape's byte count is a number"))?;
            pending = Some(Pending {
                code,
                declared,
                name: fields
                    .get(2)
                    .map(|n| n.trim())
                    .unwrap_or_default()
                    .to_string(),
                bytes: Vec::new(),
                line: line_no,
            });
            continue;
        }
        let Some(shape) = pending.as_mut() else {
            return Err(at(line_no, "bytes come after a shape's first line"));
        };
        for token in line.split(',') {
            let token = token.trim().trim_matches(|c| c == '(' || c == ')').trim();
            if token.is_empty() {
                continue;
            }
            shape.bytes.push(byte(token, line_no)?);
        }
    }
    if let Some(done) = pending.take() {
        done.finish(&mut font)?;
    }
    font.take_header();
    Ok(font)
}

/// A shape being read.
struct Pending {
    code: u32,
    declared: usize,
    name: String,
    bytes: Vec<u8>,
    line: usize,
}

impl Pending {
    fn finish(self, font: &mut ShapeFont) -> Result<(), FontError> {
        if self.bytes.len() != self.declared {
            return Err(at(
                self.line,
                &format!(
                    "the shape says it has {} bytes but has {}",
                    self.declared,
                    self.bytes.len()
                ),
            ));
        }
        if self.bytes.last() != Some(&0) {
            return Err(at(self.line, "the shape's bytes do not end with 0"));
        }
        font.add(
            self.code,
            Shape {
                name: self.name,
                bytes: self.bytes,
            },
        );
        Ok(())
    }
}

/// `*BIGFONT count,ranges,first,last,…`: the escape ranges.
fn big_font_ranges(rest: &str, line_no: usize) -> Result<Vec<(u16, u16)>, FontError> {
    let values: Vec<u32> = rest
        .split([',', ' ', '\t'])
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| number(t, line_no))
        .collect::<Result<_, _>>()?;
    let Some(&count) = values.get(1) else {
        return Err(at(
            line_no,
            "a big font's line is *BIGFONT count,ranges,first,last,…",
        ));
    };
    let pairs = &values[2..];
    if pairs.len() != 2 * usize::try_from(count).unwrap_or(usize::MAX) {
        return Err(at(
            line_no,
            "a big font's line has a first and a last byte for each of its ranges",
        ));
    }
    Ok(pairs
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[a, b]| {
            let a = u16::try_from(a).unwrap_or(u16::MAX);
            let b = u16::try_from(b).unwrap_or(u16::MAX);
            (a.min(b), a.max(b))
        })
        .collect())
}

/// A shape number: hexadecimal with a leading 0, else decimal.
fn number(token: &str, line_no: usize) -> Result<u32, FontError> {
    let token = token.trim();
    let parsed = if token.len() > 1 && token.starts_with('0') {
        u32::from_str_radix(&token[1..], 16)
    } else {
        token.parse::<u32>()
    };
    parsed.map_err(|_| at(line_no, &format!("{token} is no shape number")))
}

/// A specification byte: -128 to 255, hexadecimal with a leading 0.
fn byte(token: &str, line_no: usize) -> Result<u8, FontError> {
    let (negative, digits) = match token.strip_prefix('-') {
        Some(rest) => (true, rest.trim()),
        None => (false, token.strip_prefix('+').unwrap_or(token).trim()),
    };
    let value = if digits.len() > 1 && digits.starts_with('0') {
        i32::from_str_radix(&digits[1..], 16)
    } else {
        digits.parse::<i32>()
    }
    .map_err(|_| at(line_no, &format!("{token} is no byte")))?;
    let value = if negative { -value } else { value };
    if !(-128..=255).contains(&value) {
        return Err(at(line_no, &format!("{token} is outside a byte")));
    }
    // A negative byte as its two's complement.
    Ok(value.rem_euclid(256) as u8)
}

fn at(line_no: usize, reason: &str) -> FontError {
    FontError::new(format!("line {line_no}: {reason}"))
}
