// SPDX-License-Identifier: MIT
//! Plot style table files written (mitcad#5225): a [`PlotStyleTable`] as a
//! `.ctb` or `.stb` file in the form [`super::table::read_table`] reads,
//! compressed as other programs write them: the format's first line
//! (`PIAFILEVERSION_2.0,CTBVER1,compress` or `STBVER1`), `pmzlibcodec`,
//! three little-endian 32-bit numbers (a check sum, the text's length and
//! the compressed length) and the zlib stream of the table's text in the
//! Windows Latin code page. The check sum is written as the text's
//! Adler-32; MitCad's reader does not check it.
//!
//! The text is written from the format's published facts alone (the same
//! as the reader's): the table's values, a color-dependent table's colors'
//! names (`aci_table`), a block for each style with every field in the
//! order the files have them, and the line weights the styles index
//! (`custom_lineweight_table`: the standard ones, then any other a style
//! has).

use encoding_rs::WINDOWS_1252;

use super::table::{DEFAULT_LINEWEIGHTS, PlotStyle, PlotStyleTable, TableKind};

/// A style's color that keeps the object's own: the indexed color mode's
/// marker (0xC3) with white's bytes, as the files write it.
const OBJECT_COLOR: u32 = 0xC3FF_FFFF;

/// The marker of a true color (0xC2 in the top byte).
const TRUE_COLOR: u32 = 0xC200_0000;

/// A table's line type number that keeps the object's line type.
const OBJECT_LINETYPE: u8 = 31;

/// A text value as the files write one: an opening quote, no closing one,
/// on one line.
fn quoted(text: &str) -> String {
    let one_line: String = text
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect();
    format!("\"{one_line}")
}

fn truth(v: bool) -> &'static str {
    if v { "TRUE" } else { "FALSE" }
}

/// A style's color as the files write it (a signed 32-bit number).
fn color_value(style: &PlotStyle) -> i32 {
    let v = match style.color {
        None => OBJECT_COLOR,
        Some([r, g, b]) => TRUE_COLOR | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
    };
    v as i32
}

/// A style's `color_policy`: 1 dithered, 2 in gray, 4 a color of its own.
fn color_policy(style: &PlotStyle) -> u8 {
    u8::from(style.dither)
        | (u8::from(style.grayscale) << 1)
        | (u8::from(style.color.is_some()) << 2)
}

/// The line weights a table's styles index: the standard ones, then each
/// other weight a style has, in the styles' order.
fn weight_table(table: &PlotStyleTable) -> Vec<f64> {
    let mut weights = DEFAULT_LINEWEIGHTS.to_vec();
    for w in table.styles.iter().filter_map(|s| s.lineweight) {
        if w.is_finite() && w > 0.0 && !weights.iter().any(|k| (k - w).abs() < 1e-9) {
            weights.push(w);
        }
    }
    weights
}

/// The index of a weight in the weight table; 0 (the object's own) for
/// none.
fn weight_index(weights: &[f64], weight: Option<f64>) -> usize {
    weight
        .filter(|w| w.is_finite() && *w > 0.0)
        .and_then(|w| weights.iter().position(|k| (k - w).abs() < 1e-9))
        .unwrap_or(0)
}

/// A table's text as a file holds it.
pub fn table_text(table: &PlotStyleTable) -> String {
    let color = table.kind == TableKind::Color;
    let weights = weight_table(table);
    let mut out = String::new();
    out += &format!("description={}\n", quoted(&table.description));
    out += &format!("aci_table_available={}\n", truth(color));
    out += "scale_factor=1.0\napply_factor=FALSE\ncustom_lineweight_display_units=0\n";
    if color {
        out += "aci_table{\n";
        for (i, s) in table.styles.iter().enumerate() {
            out += &format!(" {i}={}\n", quoted(&s.name));
        }
        out += "}\n";
    }
    out += "plot_style{\n";
    for (i, s) in table.styles.iter().enumerate() {
        let c = color_value(s);
        out += &format!(" {i}{{\n");
        out += &format!("  name={}\n", quoted(&s.name));
        out += &format!("  localized_name={}\n", quoted(&s.name));
        out += &format!("  description={}\n", quoted(&s.description));
        out += &format!("  color={c}\n  mode_color={c}\n");
        out += &format!("  color_policy={}\n", color_policy(s));
        out += &format!("  physical_pen_number={}\n", s.pen);
        out += &format!("  virtual_pen_number={}\n", s.virtual_pen);
        out += &format!("  screen={}\n", s.screening.min(100));
        out += "  linepattern_size=0.5\n";
        let linetype = s
            .linetype
            .filter(|t| *t < OBJECT_LINETYPE)
            .unwrap_or(OBJECT_LINETYPE);
        out += &format!("  linetype={linetype}\n");
        out += &format!("  adaptive_linetype={}\n", truth(s.adaptive));
        out += &format!("  lineweight={}\n", weight_index(&weights, s.lineweight));
        out += &format!("  fill_style={}\n", s.fill.code());
        out += &format!("  end_style={}\n", s.line_end.code());
        out += &format!("  join_style={}\n", s.line_join.code());
        out += " }\n";
    }
    out += "}\ncustom_lineweight_table{\n";
    for (i, w) in weights.iter().enumerate() {
        out += &format!(" {i}={w:?}\n");
    }
    out += "}\n";
    out
}

/// The Adler-32 check sum of some bytes.
fn adler32(bytes: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in bytes.chunks(5552) {
        for byte in chunk {
            a += u32::from(*byte);
            b += a;
        }
        a %= MOD;
        b %= MOD;
    }
    (b << 16) | a
}

/// A table as a `.ctb` (a color-dependent table) or `.stb` (a named one)
/// file's bytes, compressed; or why it cannot be written, in words (a
/// letter the Windows Latin code page lacks).
pub fn write_table(table: &PlotStyleTable) -> Result<Vec<u8>, String> {
    let text = table_text(table);
    let (bytes, _, unmapped) = WINDOWS_1252.encode(&text);
    if unmapped {
        return Err(format!(
            "“{}” has a letter a plot style table file cannot hold (Windows Latin)",
            table.name
        ));
    }
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&bytes, 6);
    let kind = match table.kind {
        TableKind::Color => "CTB",
        TableKind::Named => "STB",
    };
    let mut out = format!("PIAFILEVERSION_2.0,{kind}VER1,compress\r\npmzlibcodec").into_bytes();
    out.extend_from_slice(&adler32(&bytes).to_le_bytes());
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    out.extend_from_slice(&compressed);
    Ok(out)
}
