// SPDX-License-Identifier: MIT
//! The text styles of written DXF and DWG files (mitcad#4020).
//!
//! Every file has the style `Standard` with the font `txt`, which every
//! receiving program has. A shape font like `txt` has no Hangul, kana or
//! CJK ideographs, so a text with full-width characters names a style of
//! its own with a TrueType font of the script, the font a Windows system
//! of that language has:
//!
//! | Style | Font file | Font | For a text with |
//! |-------|-----------|------|-----------------|
//! | `Korean` | `malgun.ttf` | Malgun Gothic | Hangul |
//! | `Japanese` | `msgothic.ttc` | MS Gothic | kana, no Hangul |
//! | `Chinese` | `simsun.ttc` | SimSun | other full-width characters only |
//!
//! The choice: Korean when a text has Hangul, else Japanese when it has
//! kana, else Chinese (ideographs alone tell no language). Each of these fonts has the Latin
//! letters, digits and drawing symbols too, so a mixed text (`M10 볼트`)
//! reads in one style. A drawing without such texts has `Standard` alone,
//! as before.
//!
//! A bold or an italic text without full-width characters (a table's
//! styled header, mitcad#5247; a styled text, note, title block field or
//! custom table cell, mitcad#5430) names a style of its face, in Arial's
//! TrueType file of that face, which every Windows system has and other
//! programs map to their Helvetica: a shape font has no bold face.
//!
//! | Style | Font file | For a Latin text that is |
//! |-------|-----------|--------------------------|
//! | `Bold` | `arialbd.ttf` | bold |
//! | `Italic` | `ariali.ttf` | italic |
//! | `BoldItalic` | `arialbi.ttf` | bold and italic |
//!
//! A full-width text keeps its script's style whatever its face: those
//! fonts have no bold or italic file of their own.

use crate::types::{Drawing, Geometry, Text, TextFace};

/// A text style of a written file: its name and its font file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextStyle {
    /// The style's name (`Standard`; written `STANDARD` in R12).
    pub name: &'static str,
    /// The font file the style names: a shape font, or a TrueType font
    /// (`.ttf`, `.ttc`) the receiving program finds among the system's.
    pub font: &'static str,
}

impl TextStyle {
    /// The style every file has, in the shape font `txt`: Latin texts.
    pub const STANDARD: Self = Self {
        name: "Standard",
        font: "txt",
    };
    /// Texts with Hangul: Malgun Gothic.
    pub const KOREAN: Self = Self {
        name: "Korean",
        font: "malgun.ttf",
    };
    /// Texts with kana and no Hangul: MS Gothic.
    pub const JAPANESE: Self = Self {
        name: "Japanese",
        font: "msgothic.ttc",
    };
    /// Texts with ideographs or other full-width characters but neither
    /// Hangul nor kana: SimSun.
    pub const CHINESE: Self = Self {
        name: "Chinese",
        font: "simsun.ttc",
    };
    /// Bold Latin texts (mitcad#5247): Arial Bold.
    pub const BOLD: Self = Self {
        name: "Bold",
        font: "arialbd.ttf",
    };
    /// Italic Latin texts (mitcad#5247): Arial Italic.
    pub const ITALIC: Self = Self {
        name: "Italic",
        font: "ariali.ttf",
    };
    /// Bold italic Latin texts (mitcad#5247): Arial Bold Italic.
    pub const BOLD_ITALIC: Self = Self {
        name: "BoldItalic",
        font: "arialbi.ttf",
    };
    /// Every style a file can have, in the order the style table lists
    /// them.
    pub const ALL: [Self; 7] = [
        Self::STANDARD,
        Self::KOREAN,
        Self::JAPANESE,
        Self::CHINESE,
        Self::BOLD,
        Self::ITALIC,
        Self::BOLD_ITALIC,
    ];

    /// The style a text is written in, by its characters and its face
    /// (see the module's tables): a full-width text in its script's style,
    /// a bold or italic Latin text in its face's.
    pub fn of_text(text: &Text) -> Self {
        let style = Self::of(&text.content);
        if style != Self::STANDARD {
            return style;
        }
        Self::of_face(text.face)
    }

    /// The style of a Latin text in this face (mitcad#5247).
    pub fn of_face(face: TextFace) -> Self {
        match (face.bold, face.italic) {
            (false, false) => Self::STANDARD,
            (true, false) => Self::BOLD,
            (false, true) => Self::ITALIC,
            (true, true) => Self::BOLD_ITALIC,
        }
    }

    /// The style a text is written in (see the module's table).
    pub fn of(text: &str) -> Self {
        let mut wide = false;
        let mut kana = false;
        for c in text.chars() {
            match script(c) {
                Script::Hangul => return Self::KOREAN,
                Script::Kana => kana = true,
                Script::Wide => wide = true,
                Script::Other => {}
            }
        }
        if kana {
            Self::JAPANESE
        } else if wide {
            Self::CHINESE
        } else {
            Self::STANDARD
        }
    }

    /// The styles a drawing's file lists: `Standard`, then the ones its
    /// texts are written in, in the order of [`Self::ALL`].
    pub fn of_drawing(drawing: &Drawing) -> Vec<Self> {
        let used: Vec<Self> = drawing
            .entities
            .iter()
            .filter_map(|e| match &e.geometry {
                Geometry::Text(t) => Some(Self::of_text(t)),
                _ => None,
            })
            .collect();
        Self::ALL
            .into_iter()
            .filter(|s| *s == Self::STANDARD || used.contains(s))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Hangul,
    Kana,
    /// Another full-width character: ideographs, CJK symbols and
    /// punctuation, the full-width forms.
    Wide,
    Other,
}

fn script(c: char) -> Script {
    match c as u32 {
        // Jamo, compatibility jamo, extended jamo, syllables, half-width
        // Hangul.
        0x1100..=0x11FF
        | 0x3131..=0x318E
        | 0xA960..=0xA97F
        | 0xAC00..=0xD7A3
        | 0xD7B0..=0xD7FF
        | 0xFFA0..=0xFFDC => Script::Hangul,
        // Hiragana, katakana, their phonetic extensions, half-width
        // katakana.
        0x3041..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F => Script::Kana,
        // Radicals, CJK symbols and punctuation, bopomofo, enclosed and
        // compatibility characters, ideographs (with their extensions
        // beyond the Basic Multilingual Plane), compatibility ideographs,
        // vertical and compatibility forms, full-width forms.
        0x2E80..=0x303F
        | 0x3040..=0x33FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFE10..=0xFE1F
        | 0xFE30..=0xFE4F
        | 0xFF01..=0xFF65
        | 0xFFE0..=0xFFEE
        | 0x20000..=0x3FFFF => Script::Wide,
        _ => Script::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Point2, Text};
    use crate::units::Units;

    #[test]
    fn latin_texts_keep_the_standard_style() {
        for text in [
            "",
            "Hole \u{2300}5 \u{E4}",
            "M10 x 1.5",
            "\u{B1}0.1 \u{B0}",
            "Ж",
        ] {
            assert_eq!(TextStyle::of(text), TextStyle::STANDARD, "{text}");
        }
    }

    #[test]
    fn east_asian_texts_take_the_font_of_their_script() {
        assert_eq!(TextStyle::of("M10 볼트"), TextStyle::KOREAN);
        assert_eq!(TextStyle::of("ㄱ"), TextStyle::KOREAN);
        // Hangul decides even after kana and ideographs.
        assert_eq!(TextStyle::of("部品 ボルト 한"), TextStyle::KOREAN);
        assert_eq!(TextStyle::of("部品 ボルト"), TextStyle::JAPANESE);
        assert_eq!(TextStyle::of("ｶﾅ"), TextStyle::JAPANESE);
        assert_eq!(TextStyle::of("零件 图"), TextStyle::CHINESE);
        assert_eq!(TextStyle::of("（1）"), TextStyle::CHINESE);
        assert_eq!(TextStyle::KOREAN.font, "malgun.ttf");
    }

    #[test]
    fn a_drawing_lists_standard_and_the_styles_its_texts_use() {
        let mut d = Drawing::new(Units::Millimeters);
        let text = |content: &str| {
            Geometry::Text(Text {
                position: Point2::new(0.0, 0.0),
                height: 3.5,
                rotation: 0.0,
                content: content.into(),
                ..Default::default()
            })
        };
        assert_eq!(TextStyle::of_drawing(&d), [TextStyle::STANDARD]);
        d.push("0", text("Note"));
        assert_eq!(TextStyle::of_drawing(&d), [TextStyle::STANDARD]);
        d.push("0", text("零件"));
        d.push("0", text("주의"));
        d.push("0", text("주의 2"));
        assert_eq!(
            TextStyle::of_drawing(&d),
            [TextStyle::STANDARD, TextStyle::KOREAN, TextStyle::CHINESE]
        );
    }

    #[test]
    fn bold_and_italic_latin_texts_take_a_style_of_their_face() {
        let text = |content: &str, bold: bool, italic: bool| Text {
            content: content.into(),
            height: 2.5,
            face: TextFace { bold, italic },
            ..Default::default()
        };
        assert_eq!(
            TextStyle::of_text(&text("ITEM", false, false)),
            TextStyle::STANDARD
        );
        assert_eq!(
            TextStyle::of_text(&text("ITEM", true, false)),
            TextStyle::BOLD
        );
        assert_eq!(
            TextStyle::of_text(&text("ITEM", false, true)),
            TextStyle::ITALIC
        );
        assert_eq!(
            TextStyle::of_text(&text("ITEM", true, true)),
            TextStyle::BOLD_ITALIC
        );
        // A full-width text keeps its script's font.
        assert_eq!(
            TextStyle::of_text(&text("품번", true, true)),
            TextStyle::KOREAN
        );
        assert_eq!(TextStyle::BOLD.font, "arialbd.ttf");
        let mut d = Drawing::new(Units::Millimeters);
        d.push("0", Geometry::Text(text("QTY", false, false)));
        d.push("0", Geometry::Text(text("ITEM", true, true)));
        d.push("0", Geometry::Text(text("NAME", true, false)));
        assert_eq!(
            TextStyle::of_drawing(&d),
            [TextStyle::STANDARD, TextStyle::BOLD, TextStyle::BOLD_ITALIC]
        );
    }
}
