// SPDX-License-Identifier: MIT
//! Shape fonts and shape files (mitcad#4903): MitCad's own reader of
//! compiled shape fonts (`.shx`: normal, Unicode and big fonts) and of
//! shape source files (`.shp`), the pen that draws their shapes, the text
//! outlines a text style's fonts give, and where a drawing's fonts are
//! found, with the substitution of a missing one.
//!
//! Written from the shape format's published facts alone (the shape
//! description language's vector codes and special codes 0 to 14, the
//! source file's syntax and the compiled files' layouts), never from
//! another program's reader (`docs/development.md`, "Licence policy").
//!
//! - [`read_shx`] reads a compiled file, [`compile_shp`] a source file;
//!   both give a [`ShapeFont`] of shapes by number, each a name and its
//!   specification bytes, and the font's header (above, below, modes; a
//!   Unicode font's encoding, a big font's escape ranges).
//! - [`ShapeFont::glyph`] runs a shape's bytes ([`Glyph`]: strokes in the
//!   font's units and where the pen ends).
//! - [`outline_text`] draws a line of text with a text style's fonts
//!   ([`StyleFonts`], a font and a big font) at a height, width factor,
//!   obliquing angle, backward or upside down ([`TextShape`]): the strokes
//!   and the width the fonts measure ([`TextOutline`]). The text rendering
//!   of texts, multiline texts, dimension texts and attributes calls it;
//!   [`ShapeFont::shape_outline`] gives a complex line type's shape.
//! - [`FontLibrary`] finds the files a drawing names in the user's font
//!   folders and substitutes a missing one ([`FontLibrary::resolve`],
//!   [`Resolution`]): the user's font map ([`FontMap`]), then a table of
//!   the established alternatives, then the established default font
//!   (`simplex.shx`) when there is one, else MitCad's own font
//!   ([`BUILTIN_FONT`], `core/drafting/fonts/mitcad-lines.shp`). A
//!   missing big font has no stand-in: its characters are not drawn and
//!   are counted ([`TextOutline::missing`]).

mod binary;
mod library;
mod pen;
mod source;
mod text;

#[cfg(test)]
mod tests;

pub use binary::read_shx;
pub use library::{
    BUILTIN_FILE, BUILTIN_FONT, DEFAULT_FONT, FontLibrary, FontMap, FontRole, Resolution,
    ResolvedBy, font_key,
};
pub use pen::Glyph;
pub use source::compile_shp;
pub use text::{
    BigEncoding, StyleFonts, TextOutline, TextShape, fit_width_factor, measure_text, outline_text,
};

use std::collections::HashMap;
use std::fmt;

use serde::Serialize;

/// What a shape file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FontKind {
    /// Shapes by numbers from 1 to 255: a text font (with its header,
    /// shape 0) whose shape numbers are the characters' codes in the
    /// drawing's code page, or a shape file of a complex line type's
    /// shapes (without one).
    Shapes,
    /// A Unicode font: shapes by Unicode code points.
    Unicode,
    /// A big font: shapes by two-byte codes of an Asian code page, each
    /// code's first byte in one of the font's escape ranges.
    Big,
}

/// One shape: its name and its specification bytes, the 0 that ends them
/// included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// A shape font or shape file as read: its header and its shapes by
/// number.
#[derive(Clone, Debug, PartialEq)]
pub struct ShapeFont {
    /// The font's name as its header gives it (empty for a shape file).
    pub name: String,
    pub kind: FontKind,
    /// Whether the file has a font header (shape 0): a text font, not a
    /// shape file.
    pub has_header: bool,
    /// How far an upper-case letter reaches above the baseline, in the
    /// font's units: a text's height is this many units (an extended big
    /// font's character height).
    pub above: u8,
    /// How far letters reach below the baseline.
    pub below: u8,
    /// 0: horizontal text only; 2: vertical text too.
    pub modes: u8,
    /// A Unicode font's encoding byte (0: Unicode).
    pub encoding: u8,
    /// A Unicode font's embedding byte.
    pub embedding: u8,
    /// A big font's escape ranges: the first bytes of its two-byte codes,
    /// each range from its first to its last, both included.
    pub ranges: Vec<(u16, u16)>,
    /// An extended big font's character width (its header's fourth byte).
    pub width: Option<u8>,
    shapes: HashMap<u32, Shape>,
}

impl ShapeFont {
    /// An empty font of a kind.
    pub fn new(kind: FontKind) -> ShapeFont {
        ShapeFont {
            name: String::new(),
            kind,
            has_header: false,
            above: 0,
            below: 0,
            modes: 0,
            encoding: 0,
            embedding: 0,
            ranges: Vec::new(),
            width: None,
            shapes: HashMap::new(),
        }
    }

    /// Adds a shape from its record as a file keeps it: the name ended by
    /// a 0 byte, then the specification bytes.
    pub(crate) fn add_record(&mut self, code: u32, record: &[u8]) {
        let (name, bytes) = match record.iter().position(|&b| b == 0) {
            Some(end) => (&record[..end], &record[end + 1..]),
            None => (&record[..0], record),
        };
        self.add(
            code,
            Shape {
                name: String::from_utf8_lossy(name).trim().to_string(),
                bytes: bytes.to_vec(),
            },
        );
    }

    pub(crate) fn add(&mut self, code: u32, shape: Shape) {
        self.shapes.insert(code, shape);
    }

    /// Takes the font header out of shape 0, when there is one: above,
    /// below and modes (a Unicode font's encoding and embedding after
    /// them; an extended big font's character height, modes and width).
    pub(crate) fn take_header(&mut self) {
        let Some(head) = self.shapes.remove(&0) else {
            return;
        };
        if !head.name.is_empty() {
            self.name = head.name;
        }
        let b = |i: usize| head.bytes.get(i).copied().unwrap_or(0);
        self.above = b(0);
        self.modes = b(2);
        match self.kind {
            FontKind::Unicode => {
                self.below = b(1);
                self.encoding = b(3);
                self.embedding = b(4);
            }
            // An extended big font: character height, 0, modes, width, 0.
            FontKind::Big if head.bytes.len() >= 5 => self.width = Some(b(3)),
            _ => self.below = b(1),
        }
        self.has_header = true;
    }

    /// A shape by its number.
    pub fn shape(&self, code: u32) -> Option<&Shape> {
        self.shapes.get(&code)
    }

    /// The number of a shape by its name (any case): a line type names its
    /// shapes so.
    pub fn shape_named(&self, name: &str) -> Option<u32> {
        let name = name.trim();
        self.shapes
            .iter()
            .filter(|(_, s)| s.name.eq_ignore_ascii_case(name))
            .map(|(code, _)| *code)
            .min()
    }

    /// How many shapes it has (the header not counted).
    pub fn len(&self) -> usize {
        self.shapes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    /// Its shape numbers, in order.
    pub fn codes(&self) -> Vec<u32> {
        let mut codes: Vec<u32> = self.shapes.keys().copied().collect();
        codes.sort_unstable();
        codes
    }

    /// The units a text's height spans: `above` (1 when a font gives 0).
    pub fn height_units(&self) -> f64 {
        f64::from(self.above.max(1))
    }

    /// Whether a byte starts a big font's two-byte code.
    pub fn is_lead_byte(&self, byte: u8) -> bool {
        let b = u16::from(byte);
        self.ranges
            .iter()
            .any(|&(first, last)| first <= b && b <= last)
    }

    /// A shape drawn: its strokes in the font's units from where the pen
    /// starts (0, 0), and where the pen ends. `vertical` runs the commands
    /// a font gives for vertical text (code 14). None when the font has no
    /// such shape.
    pub fn glyph(&self, code: u32, vertical: bool) -> Option<Glyph> {
        pen::draw(self, code, vertical)
    }

    /// A shape as a complex line type draws it: scaled by `scale` (a text
    /// font's shapes so that `above` spans `scale`, a shape file's in its
    /// own units times `scale`), turned by `rotation` (radians) and moved
    /// to `at`.
    pub fn shape_outline(
        &self,
        code: u32,
        scale: f64,
        rotation: f64,
        at: [f64; 2],
    ) -> Option<Vec<Vec<[f64; 2]>>> {
        let glyph = self.glyph(code, false)?;
        let s = if self.has_header {
            scale / self.height_units()
        } else {
            scale
        };
        let (sin, cos) = rotation.sin_cos();
        Some(
            glyph
                .strokes
                .iter()
                .map(|stroke| {
                    stroke
                        .iter()
                        .map(|p| {
                            let (x, y) = (p[0] * s, p[1] * s);
                            [at[0] + x * cos - y * sin, at[1] + x * sin + y * cos]
                        })
                        .collect()
                })
                .collect(),
        )
    }
}

/// Why a font file could not be read, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontError(pub String);

impl FontError {
    pub(crate) fn new(reason: impl Into<String>) -> FontError {
        FontError(reason.into())
    }
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FontError {}
