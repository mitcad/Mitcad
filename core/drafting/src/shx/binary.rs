// SPDX-License-Identifier: MIT
//! Compiled shape files (`.shx`). Every one starts with a line of text
//! naming its kind (`… shapes 1.0`, `… shapes 1.1`, `… unifont 1.0`,
//! `… bigfont 1.0`) ended by CR, LF and the byte 0x1A; the rest is little
//! endian:
//!
//! - shapes: the first and the last shape number and the count (16 bits
//!   each), an index of (number, record length) and the records in the
//!   index's order;
//! - Unicode font: the count of shapes (32 bits), the length of the font's
//!   record (16 bits) and that record (the name ended by 0, then above,
//!   below, modes, encoding, embedding and 0), then each shape as number,
//!   record length (16 bits each) and record;
//! - big font: a size, the count of shapes and the count of escape ranges
//!   (16 bits each), the ranges (first and last lead byte, 16 bits each),
//!   an index of (number and record length, 16 bits each, the record's
//!   offset in the file, 32 bits) and the records.
//!
//! A record is the shape's name ended by 0, then its specification bytes;
//! shape 0 is a font's header. Every count, length and offset is checked
//! against the file: a damaged file is refused or read as far as it holds.

use super::{FontError, FontKind, ShapeFont};

/// How far into the file the first line's end mark may be.
const HEAD_MAX: usize = 128;

/// Reads a compiled shape file: a text font, a Unicode font, a big font or
/// a shape file of a line type's shapes.
pub fn read_shx(bytes: &[u8]) -> Result<ShapeFont, FontError> {
    let Some(end) = bytes.iter().take(HEAD_MAX).position(|&b| b == 0x1A) else {
        return Err(FontError::new(
            "the file is no compiled shape file: its first line has no end mark",
        ));
    };
    let head = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
    let kind = if head.contains(" unifont ") {
        FontKind::Unicode
    } else if head.contains(" bigfont ") {
        FontKind::Big
    } else if head.contains(" shapes ") {
        FontKind::Shapes
    } else {
        return Err(FontError::new(
            "the file is no compiled shape file: its first line names no kind of shapes",
        ));
    };
    let mut r = Reader { bytes, at: end + 1 };
    let mut font = ShapeFont::new(kind);
    match kind {
        FontKind::Shapes => read_shapes(&mut r, &mut font)?,
        FontKind::Unicode => read_unifont(&mut r, &mut font)?,
        FontKind::Big => read_bigfont(&mut r, &mut font)?,
    }
    font.take_header();
    Ok(font)
}

fn read_shapes(r: &mut Reader<'_>, font: &mut ShapeFont) -> Result<(), FontError> {
    let _first = r.u16("its header")?;
    let _last = r.u16("its header")?;
    let count = r.u16("its header")?;
    let mut index = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let code = r.u16("its index")?;
        let len = r.u16("its index")?;
        index.push((code, len));
    }
    for (code, len) in index {
        let record = r.take(usize::from(len), "a shape")?;
        font.add_record(u32::from(code), record);
    }
    Ok(())
}

fn read_unifont(r: &mut Reader<'_>, font: &mut ShapeFont) -> Result<(), FontError> {
    // The count may or may not count the font's record: the shapes are
    // read to the file's end instead.
    let _count = r.u32("its header")?;
    let len = r.u16("its header")?;
    let record = r.take(usize::from(len), "the font's record")?;
    font.add_record(0, record);
    while r.remaining() >= 4 {
        let code = r.u16("a shape")?;
        let len = r.u16("a shape")?;
        let record = r.take(usize::from(len), "a shape")?;
        // A shape 0 after the record would replace the header.
        if code != 0 {
            font.add_record(u32::from(code), record);
        }
    }
    Ok(())
}

fn read_bigfont(r: &mut Reader<'_>, font: &mut ShapeFont) -> Result<(), FontError> {
    let _size = r.u16("its header")?;
    let count = r.u16("its header")?;
    let ranges = r.u16("its header")?;
    for _ in 0..ranges {
        let first = r.u16("its escape ranges")?;
        let last = r.u16("its escape ranges")?;
        font.ranges.push((first.min(last), first.max(last)));
    }
    let mut index = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let code = r.u16("its index")?;
        let len = r.u16("its index")?;
        let offset = r.u32("its index")?;
        index.push((code, len, offset));
    }
    for (code, len, offset) in index {
        if len == 0 {
            continue;
        }
        let start = usize::try_from(offset).unwrap_or(usize::MAX);
        let record = start
            .checked_add(usize::from(len))
            .and_then(|end| r.bytes.get(start..end));
        // An entry whose record lies outside the file is left out.
        if let Some(record) = record {
            font.add_record(u32::from(code), record);
        }
    }
    Ok(())
}

/// Little-endian reading with every length checked.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.at)
    }

    fn take(&mut self, n: usize, what: &str) -> Result<&'a [u8], FontError> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.bytes.len());
        let Some(end) = end else {
            return Err(FontError::new(format!("the file ends inside {what}")));
        };
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn u16(&mut self, what: &str) -> Result<u16, FontError> {
        let b = self.take(2, what)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self, what: &str) -> Result<u32, FontError> {
        let b = self.take(4, what)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}
