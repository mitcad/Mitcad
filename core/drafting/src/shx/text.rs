// SPDX-License-Identifier: MIT
//! A line of text drawn with a text style's shape fonts: the API the text
//! rendering calls (texts, multiline texts' lines, dimension texts,
//! attributes) and complex line types' texts.
//!
//! The text runs from (0, 0) along the baseline in the text's own frame:
//! each character's shape scaled so that the font's `above` spans the
//! height, then the width factor, the obliquing angle, backward (mirrored
//! about the start, so that it runs to the left) and upside down (mirrored
//! about the baseline). The caller places the outline ([`TextOutline::placed`])
//! by the text's alignment, which the width and the bounds give.

use std::sync::Arc;

use serde::Serialize;

use super::pen::bounds_of;
use super::{FontKind, ShapeFont};
use crate::rect::Rect;

/// A text style's fonts: its font and, for Asian characters, its big font
/// with the code page its two-byte codes are in.
#[derive(Clone, Debug)]
pub struct StyleFonts {
    pub main: Arc<ShapeFont>,
    pub big: Option<Arc<ShapeFont>>,
    pub encoding: BigEncoding,
}

/// The code page of a big font's two-byte codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BigEncoding {
    /// Japanese (code page 932).
    ShiftJis,
    /// Simplified Chinese (code page 936).
    Gbk,
    /// Traditional Chinese (code page 950).
    Big5,
    /// Korean (code page 949).
    EucKr,
}

impl BigEncoding {
    /// The encoding of a drawing's code page (`$DWGCODEPAGE`: `ANSI_932`,
    /// `ANSI_936`, `ANSI_949`, `ANSI_950`, or the number); None for a code
    /// page of single bytes.
    pub fn from_codepage(codepage: &str) -> Option<BigEncoding> {
        let digits: String = codepage.chars().filter(char::is_ascii_digit).collect();
        match digits.as_str() {
            "932" => Some(BigEncoding::ShiftJis),
            "936" => Some(BigEncoding::Gbk),
            "949" => Some(BigEncoding::EucKr),
            "950" => Some(BigEncoding::Big5),
            _ => None,
        }
    }

    /// The encoding a big font's escape ranges suggest when the drawing
    /// does not say: the Japanese ones (0x81 to 0x9F and 0xE0 to 0xFC),
    /// else Simplified Chinese.
    pub fn guess(font: &ShapeFont) -> BigEncoding {
        let japanese = font.ranges.iter().any(|&(a, b)| a == 0x81 && b == 0x9F)
            && font.ranges.iter().any(|&(a, _)| a == 0xE0);
        if japanese {
            BigEncoding::ShiftJis
        } else {
            BigEncoding::Gbk
        }
    }

    fn encoding(self) -> &'static encoding_rs::Encoding {
        match self {
            BigEncoding::ShiftJis => encoding_rs::SHIFT_JIS,
            BigEncoding::Gbk => encoding_rs::GBK,
            BigEncoding::Big5 => encoding_rs::BIG5,
            BigEncoding::EucKr => encoding_rs::EUC_KR,
        }
    }

    /// A character's two-byte code, None when the code page has none.
    pub fn code(self, c: char) -> Option<u32> {
        let mut buf = [0u8; 4];
        let (bytes, _, unmappable) = self.encoding().encode(c.encode_utf8(&mut buf));
        match (unmappable, bytes.as_ref()) {
            (false, &[hi, lo]) => Some(u32::from(u16::from_be_bytes([hi, lo]))),
            _ => None,
        }
    }
}

/// How a line of text is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextShape {
    /// The text's height, in the drawing's unit.
    pub height: f64,
    /// DXF 41: the widths times this.
    pub width_factor: f64,
    /// DXF 51: the slant from the vertical, radians, positive to the right.
    pub oblique: f64,
    /// Mirrored about its start: it runs to the left.
    pub backward: bool,
    /// Mirrored about its baseline.
    pub upside_down: bool,
    /// Vertical text, where the font has it.
    pub vertical: bool,
}

impl TextShape {
    /// Upright text of a height, its width as the font has it.
    pub fn new(height: f64) -> TextShape {
        TextShape {
            height,
            width_factor: 1.0,
            oblique: 0.0,
            backward: false,
            upside_down: false,
            vertical: false,
        }
    }
}

/// A line of text drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextOutline {
    /// The strokes in the text's frame (the start of its baseline at
    /// (0, 0)).
    pub strokes: Vec<Vec<[f64; 2]>>,
    /// Where the pen ends: (width, 0) for horizontal text, the width as
    /// the fonts measure it (negative when backward); (0, -depth) for
    /// vertical text.
    pub end: [f64; 2],
    /// Characters neither font has: not drawn, each advanced by half the
    /// height.
    pub missing: usize,
    /// The box of the strokes, None without any.
    pub bounds: Option<Rect>,
}

impl TextOutline {
    /// The width the fonts measure: how far along the baseline the pen
    /// ends.
    pub fn width(&self) -> f64 {
        self.end[0].abs()
    }

    /// The strokes turned by `rotation` (radians) about the start and moved
    /// to `at`.
    pub fn placed(&self, at: [f64; 2], rotation: f64) -> Vec<Vec<[f64; 2]>> {
        let (sin, cos) = rotation.sin_cos();
        self.strokes
            .iter()
            .map(|stroke| {
                stroke
                    .iter()
                    .map(|p| {
                        [
                            at[0] + p[0] * cos - p[1] * sin,
                            at[1] + p[0] * sin + p[1] * cos,
                        ]
                    })
                    .collect()
            })
            .collect()
    }
}

/// The font and shape number of a character: the big font's two-byte code
/// for an Asian character it has, else the font's own code (a Unicode
/// font's code point; a text font's byte in the Windows Latin code page,
/// the degree, plus-minus and diameter signs at 127, 128 and 129 where the
/// font has no other).
fn shape_of(fonts: &StyleFonts, c: char) -> Option<(&ShapeFont, u32)> {
    if let Some(big) = fonts.big.as_deref()
        && !c.is_ascii()
        && let Some(code) = fonts.encoding.code(c)
        && big.is_lead_byte((code >> 8) as u8)
        && big.shape(code).is_some()
    {
        return Some((big, code));
    }
    let main = fonts.main.as_ref();
    let has = |code: u32| main.shape(code).is_some().then_some((main, code));
    match main.kind {
        FontKind::Unicode => has(u32::from(c)).or_else(|| {
            // The diameter sign by the other code points it goes by.
            match c {
                '\u{2300}' => has(0x2205).or_else(|| has(0x00D8)),
                '\u{2205}' => has(0x2300).or_else(|| has(0x00D8)),
                _ => None,
            }
        }),
        FontKind::Shapes | FontKind::Big => {
            let byte = if c.is_ascii() {
                Some(u32::from(c))
            } else {
                let mut buf = [0u8; 4];
                let (bytes, _, unmappable) =
                    encoding_rs::WINDOWS_1252.encode(c.encode_utf8(&mut buf));
                match (unmappable, bytes.as_ref()) {
                    (false, &[b]) if b >= 0x80 => Some(u32::from(b)),
                    _ => None,
                }
            };
            byte.and_then(has).or_else(|| match c {
                '°' => has(127),
                '±' => has(128),
                '\u{2300}' | '\u{2205}' | 'Ø' => has(129),
                _ => None,
            })
        }
    }
}

/// Draws one line of text with a style's fonts (a line break is not
/// drawn: the caller lays out lines).
pub fn outline_text(fonts: &StyleFonts, text: &str, shape: &TextShape) -> TextOutline {
    let tan = shape.oblique.tan();
    let mut pen = [0.0f64, 0.0f64];
    let mut strokes: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut missing = 0;
    let fx = shape.width_factor;
    for c in text.chars() {
        if c == '\n' || c == '\r' {
            continue;
        }
        let Some((font, code)) = shape_of(fonts, c) else {
            missing += 1;
            if shape.vertical {
                pen[1] -= shape.height * 1.5;
            } else {
                pen[0] += shape.height * 0.5 * fx;
            }
            continue;
        };
        let Some(glyph) = font.glyph(code, shape.vertical) else {
            missing += 1;
            continue;
        };
        let s = shape.height / font.height_units();
        let origin = pen;
        for stroke in &glyph.strokes {
            strokes.push(
                stroke
                    .iter()
                    .map(|p| {
                        let x = p[0] * s * fx;
                        let y = p[1] * s;
                        [origin[0] + x + y * tan, origin[1] + y]
                    })
                    .collect(),
            );
        }
        pen = [
            origin[0] + glyph.advance[0] * s * fx,
            origin[1] + glyph.advance[1] * s,
        ];
    }
    if !shape.vertical {
        // The text runs along its baseline.
        pen[1] = 0.0;
    }
    let mirror = |p: [f64; 2]| {
        [
            if shape.backward { -p[0] } else { p[0] },
            if shape.upside_down { -p[1] } else { p[1] },
        ]
    };
    if shape.backward || shape.upside_down {
        for stroke in &mut strokes {
            for p in stroke.iter_mut() {
                *p = mirror(*p);
            }
        }
        pen = mirror(pen);
    }
    let bounds = bounds_of(&strokes);
    TextOutline {
        strokes,
        end: pen,
        missing,
        bounds,
    }
}

/// The width of a line of text as its fonts measure it.
pub fn measure_text(fonts: &StyleFonts, text: &str, shape: &TextShape) -> f64 {
    outline_text(fonts, text, shape).width()
}

/// The width factor that makes a line of text `width` wide (a fitted
/// text, DXF 72 = 5): the shape's own factor times the width over the
/// measured width; the shape's own when the text measures nothing.
pub fn fit_width_factor(fonts: &StyleFonts, text: &str, shape: &TextShape, width: f64) -> f64 {
    let measured = measure_text(fonts, text, shape);
    if measured > 0.0 && width > 0.0 {
        shape.width_factor * width / measured
    } else {
        shape.width_factor
    }
}
