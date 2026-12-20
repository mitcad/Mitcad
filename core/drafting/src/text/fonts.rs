// SPDX-License-Identifier: MIT
//! The fonts of drafting texts (mitcad#4744): what a text style's font
//! names ([`FontKind`]), the widths a text is laid out with
//! ([`FontMetrics`]) and the sheets' own font, whose widths every text is
//! measured with unless another font's are known.
//!
//! The sheets write their texts in Helvetica (ISO 3098 is a sans serif;
//! `mitcad-model-drawing`'s `sheet` module takes these widths from here),
//! so a drafting text in a style without a font of its own measures as a
//! sheet's note does. A TrueType font or a family is the app's to draw
//! (the font folders of Preferences, `app/sketch/FontFiles.hpp`): the
//! layout measures it with the sheets' widths and the app stretches the
//! font's letters to the width laid out, so that a text is drawn, picked
//! and wrapped alike.
//!
//! **Shape fonts (`.shx`)** come from mitcad#4903's font library
//! ([`crate::shx::FontLibrary`], its folders and substitution):
//! [`style_shape_fonts`] gives a style's font and big font as the library
//! finds them, [`ShapeMetrics`] their widths to the layout (the advance
//! of each character as [`crate::shx::measure_text`] measures it), and the
//! renderer draws the text's strokes with [`crate::shx::outline_text`]. A
//! font named without an extension (`txt`) is a shape font only when the
//! library finds a font of that name (itself, by the font map or by its
//! family's alternatives); otherwise it is the app's family as before.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde::Serialize;

use crate::shx::{
    BigEncoding, FontLibrary, FontRole, ResolvedBy, StyleFonts, TextShape, measure_text,
};

/// Helvetica's cap height per em.
pub const CAP_HEIGHT: f64 = 0.718;

/// The font size (em) of text whose capitals are `height` tall.
pub fn font_size(height: f64) -> f64 {
    height / CAP_HEIGHT
}

/// Helvetica's advance widths (per 1000 em) of the printable ASCII
/// characters from the space on.
const WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278,
    278, // ' '..'/'
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, // '0'..'9'
    278, 278, 584, 584, 584, 556, 1015, // ':'..'@'
    667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, // 'A'..'M'
    722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, // 'N'..'Z'
    278, 278, 278, 469, 556, 333, // '['..'`'
    556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, // 'a'..'m'
    556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, // 'n'..'z'
    334, 260, 334, 584, // '{'..'~'
];

/// The advance width of a character, per 1000 em.
pub fn char_width(c: char) -> u16 {
    match c {
        ' '..='~' => WIDTHS[c as usize - 32],
        'Ø' | 'ø' => 778,
        '°' => 400,
        '±' | '×' => 584,
        c if is_wide(c) => 1000,
        _ => 556,
    }
}

/// Whether a character is written full width, one em wide (mitcad#4011):
/// Hangul syllables and leading jamo, the compatibility jamo, kana, CJK
/// ideographs, CJK symbols and punctuation and the full-width forms, the
/// characters of the Basic Multilingual Plane that the PDF writes in an
/// East Asian font.
pub fn is_wide(c: char) -> bool {
    matches!(
        c as u32,
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF01..=0xFF60
            | 0xFFE0..=0xFFE6
    )
}

/// How wide a text is in the sheets' font, its capitals `height` tall.
pub fn text_width(text: &str, height: f64) -> f64 {
    let em: f64 = text.chars().map(|c| f64::from(char_width(c))).sum::<f64>() / 1000.0;
    em * font_size(height)
}

/// What a text style's font (DXF 3) names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FontKind {
    /// No font: the sheets' own.
    Sheet,
    /// A TrueType or OpenType font file (`arial.ttf`, `.ttc`, `.otf`).
    TrueType,
    /// A shape font file (`romans.shx`), mitcad#4903's.
    Shx,
    /// A name without an extension: an installed family (`Arial`), or a
    /// shape font as a DXF file names one (`txt`, `simplex`). The app looks
    /// for a family of that name first, then for a shape font.
    Named,
}

impl FontKind {
    /// The kind of a style's font.
    pub fn of(font: &str) -> FontKind {
        let font = font.trim();
        if font.is_empty() {
            return FontKind::Sheet;
        }
        let lower = font.to_ascii_lowercase();
        let extension = std::path::Path::new(&lower)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        match extension {
            "ttf" | "ttc" | "otf" | "otc" | "woff" | "woff2" => FontKind::TrueType,
            "shx" | "shp" => FontKind::Shx,
            _ => FontKind::Named,
        }
    }
}

/// The widths of a font's characters, as the layout measures them.
pub trait FontMetrics: Send + Sync {
    /// How far the pen moves past `c`, for letters whose capitals are one
    /// unit tall (before a style's width factor).
    fn advance(&self, c: char) -> f64;
}

/// The sheets' font: Helvetica's widths ([`char_width`]).
#[derive(Clone, Copy, Debug, Default)]
pub struct SheetFont;

impl FontMetrics for SheetFont {
    fn advance(&self, c: char) -> f64 {
        f64::from(char_width(c)) / 1000.0 / CAP_HEIGHT
    }
}

/// The sheets' font's widths, shared.
pub fn sheet_metrics() -> Arc<dyn FontMetrics> {
    static SHEET: OnceLock<Arc<dyn FontMetrics>> = OnceLock::new();
    SHEET.get_or_init(|| Arc::new(SheetFont)).clone()
}

/// A text style's shape fonts as `library` finds them: its font and big
/// font, the big font's codes in `encoding` (the drawing's Asian code
/// page; None lets the big font's escape ranges decide). None for the
/// sheets' font, an outline font, and a name without an extension that
/// the library knows no shape font of (an installed family).
pub fn style_shape_fonts(
    library: &FontLibrary,
    font: &str,
    big_font: &str,
    encoding: Option<BigEncoding>,
) -> Option<StyleFonts> {
    match FontKind::of(font) {
        FontKind::Sheet | FontKind::TrueType => None,
        FontKind::Shx => library.style_fonts(font, big_font, encoding),
        FontKind::Named => {
            let found = library.resolve(font, FontRole::Text).is_some_and(|r| {
                matches!(
                    r.by,
                    ResolvedBy::Found | ResolvedBy::Map | ResolvedBy::Table
                )
            });
            if found {
                library.style_fonts(font, big_font, encoding)
            } else {
                None
            }
        }
    }
}

/// A shape font's widths for the layout: each character's advance as the
/// style's fonts measure it at height 1, kept once measured.
pub struct ShapeMetrics {
    fonts: StyleFonts,
    advances: Mutex<HashMap<char, f64>>,
}

impl ShapeMetrics {
    pub fn new(fonts: StyleFonts) -> ShapeMetrics {
        ShapeMetrics {
            fonts,
            advances: Mutex::new(HashMap::new()),
        }
    }

    /// The fonts it measures with.
    pub fn fonts(&self) -> &StyleFonts {
        &self.fonts
    }
}

impl FontMetrics for ShapeMetrics {
    fn advance(&self, c: char) -> f64 {
        let mut advances = self.advances.lock().unwrap_or_else(PoisonError::into_inner);
        *advances.entry(c).or_insert_with(|| {
            let mut buf = [0u8; 4];
            measure_text(&self.fonts, c.encode_utf8(&mut buf), &TextShape::new(1.0))
        })
    }
}

/// A style's shape fonts ([`style_shape_fonts`]) with their widths, kept
/// per setup of the library ([`FontLibrary::generation`]) so that every
/// text of a style shares one measure of each character.
pub fn shape_metrics(
    library: &FontLibrary,
    font: &str,
    big_font: &str,
    encoding: Option<BigEncoding>,
) -> Option<Arc<ShapeMetrics>> {
    type Key = (u64, String, String, Option<BigEncoding>);
    static KNOWN: OnceLock<Mutex<HashMap<Key, Option<Arc<ShapeMetrics>>>>> = OnceLock::new();
    let key: Key = (
        library.generation(),
        font.trim().to_lowercase(),
        big_font.trim().to_lowercase(),
        encoding,
    );
    let known = KNOWN.get_or_init(Default::default);
    if let Some(metrics) = known
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
    {
        return metrics.clone();
    }
    let made = style_shape_fonts(library, font, big_font, encoding)
        .map(|fonts| Arc::new(ShapeMetrics::new(fonts)));
    known
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(key, made.clone());
    made
}

/// The widths a text in this font is laid out with: a shape font's own as
/// the shared font library finds it ([`style_shape_fonts`]), else the
/// sheets' font's.
pub fn metrics_for(font: &str) -> Arc<dyn FontMetrics> {
    match shape_metrics(FontLibrary::shared(), font, "", None) {
        Some(metrics) => metrics as Arc<dyn FontMetrics>,
        None => sheet_metrics(),
    }
}
