// SPDX-License-Identifier: MIT
//! A drawn text's style (mitcad#5430): Bold, Italic and Underline, each on
//! or off; all off is Normal. A Text, a Note, a title block field's label
//! and value and a custom table's cell keep one, left out of the file while
//! it is Normal, so that every file before reads and writes unchanged.
//!
//! A style applies to the whole text. Bold and Italic are the font's own
//! faces (Helvetica Bold and Oblique in the PDF, the bold and italic font
//! of the sheet, the SVG's `font-weight` and `font-style`, bold and italic
//! text styles in the DXF and the DWG); Underline is a thin line under each
//! of the text's lines, drawn by the layout, so that every output draws the
//! same line (`mitcad-model-drawing`, `sheet::Group::text_in_style`).

use serde::{Deserialize, Serialize};

fn is_false(value: &bool) -> bool {
    !*value
}

/// Bold, Italic and Underline of a text; all off: Normal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextStyle {
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
}

impl TextStyle {
    /// Every text's style until it is given another.
    pub const NORMAL: Self = Self {
        bold: false,
        italic: false,
        underline: false,
    };

    /// Whether it is Normal: no Bold, Italic or Underline (left out of the
    /// file).
    pub fn is_normal(&self) -> bool {
        *self == Self::NORMAL
    }

    /// Its words for a label or a log: `bold italic underline`, `normal`.
    pub fn words(&self) -> String {
        let mut out: Vec<&str> = Vec::new();
        if self.bold {
            out.push("bold");
        }
        if self.italic {
            out.push("italic");
        }
        if self.underline {
            out.push("underline");
        }
        if out.is_empty() {
            "normal".to_owned()
        } else {
            out.join(" ")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_normal_style_is_left_out_and_each_flag_is_kept_alone() {
        assert_eq!(serde_json::to_string(&TextStyle::NORMAL).unwrap(), "{}");
        let bold = TextStyle {
            bold: true,
            ..TextStyle::NORMAL
        };
        assert_eq!(serde_json::to_string(&bold).unwrap(), r#"{"bold":true}"#);
        let read: TextStyle = serde_json::from_str(r#"{"italic":true,"underline":true}"#).unwrap();
        assert!(!read.bold && read.italic && read.underline);
        assert_eq!(read.words(), "italic underline");
        assert_eq!(TextStyle::NORMAL.words(), "normal");
        assert!(serde_json::from_str::<TextStyle>(r#"{"heavy":true}"#).is_err());
    }
}
