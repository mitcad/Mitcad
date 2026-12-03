// SPDX-License-Identifier: MIT
//! The texts of the outer copper and silkscreen layers (mitcad#2847):
//! each text as the file places it (its anchor, turn, size,
//! justification, mirror, font and style), its variables put in, and its
//! letters laid out from a font's outlines into areas on the board. The
//! outlines come from the caller (the model asks the geometry kernel's
//! fonts), so this stays without a kernel.

use crate::geom::{Affine, Area, Loop, P2, Seg, chain, dist, nest};
use crate::sexpr::Node;

/// From one baseline to the next of a text of several lines, in letter
/// heights (the board program's line pitch; a text's own line spacing
/// multiplies it).
pub const LINE_PITCH: f64 = 1.62;

/// Where a text's lines lie across its anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HAlign {
    /// Each line begins at the anchor.
    Left,
    #[default]
    Center,
    /// Each line ends at the anchor.
    Right,
}

/// Where a text's block lies along its anchor: the first line's capitals'
/// top at the anchor, the block's middle, or the last line's baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VAlign {
    Top,
    #[default]
    Center,
    Bottom,
}

/// A text on an outer copper or silkscreen layer as the file places it.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardText {
    /// Its characters, its variables put in where the file gives them;
    /// lines break at `\n`.
    pub text: String,
    /// Its layer: `F.SilkS`, `B.SilkS`, `F.Cu` or `B.Cu`.
    pub layer: String,
    /// Its anchor on the board (mm, y up).
    pub at: P2,
    /// Its turn as drawn, degrees counter-clockwise as the board is seen
    /// from the top.
    pub angle: f64,
    /// The letters' height (the capitals') and width (mm); a width other
    /// than the height stretches the letters along the line.
    pub size: [f64; 2],
    pub bold: bool,
    pub italic: bool,
    /// The font the file names; None for the board program's own font.
    pub face: Option<String>,
    pub halign: HAlign,
    pub valign: VAlign,
    /// Mirrored along its line, as a text read from the board's other side.
    pub mirrored: bool,
    /// The file's line spacing (1 by default), times [`LINE_PITCH`].
    pub line_spacing: f64,
}

/// One character's outline in a font, in units of the font's size, from
/// its pen on the baseline, y up: closed contours of pieces, each piece the
/// control points of a line or a quadratic or cubic Bézier curve (two to
/// four), starting where the one before it ends.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GlyphOutline {
    /// Where the pen goes next.
    pub advance: f64,
    pub contours: Vec<Vec<Vec<P2>>>,
}

/// A text's characters in a font: one outline per character of the text
/// (newlines included), and the height of the font's capitals in the same
/// units.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextGlyphs {
    pub cap_height: f64,
    pub glyphs: Vec<GlyphOutline>,
}

/// What a text item of the file is.
pub(crate) enum TextRead {
    /// A text on an outer copper or silkscreen layer.
    Drawn(BoardText),
    /// A knockout text there (the letters cut out of a filled box), which
    /// is not drawn; its layer.
    Knockout(&'static str),
    /// On another layer, or hidden.
    Other,
}

/// The outer copper or silkscreen layer a layer name is (its name as the
/// file writes it since version 6), else None.
fn drawn_layer(layer: Option<&str>) -> Option<&'static str> {
    match layer? {
        "F.SilkS" | "F.Silkscreen" => Some("F.SilkS"),
        "B.SilkS" | "B.Silkscreen" => Some("B.SilkS"),
        "F.Cu" => Some("F.Cu"),
        "B.Cu" => Some("B.Cu"),
        _ => None,
    }
}

/// Whether a text item is hidden: `hide` as a word or `(hide yes)`, in the
/// item or in its effects.
fn hidden(item: &Node) -> bool {
    let effects = item.child("effects");
    item.has_atom("hide")
        || item.flag("hide") == Some(true)
        || effects.is_some_and(|e| e.has_atom("hide") || e.flag("hide") == Some(true))
}

/// A yes/no word of a font: `bold` as a word or `(bold yes)`.
fn style(font: Option<&Node>, name: &str) -> bool {
    font.is_some_and(|f| f.has_atom(name) || f.flag(name) == Some(true))
}

/// A text item (`gr_text`, `fp_text`, a footprint's `property`) whose
/// characters are `text`, its coordinates mapped to the board by
/// `to_board`. A footprint's text (`in_footprint`) is turned to read from
/// below or from the right unless it is unlocked, as the board program
/// draws it.
pub(crate) fn read_text(
    item: &Node,
    text: &str,
    to_board: &Affine,
    in_footprint: bool,
) -> TextRead {
    let layer = item.child("layer");
    let Some(name) = drawn_layer(layer.and_then(|l| l.str_at(1))) else {
        return TextRead::Other;
    };
    if hidden(item) || text.is_empty() {
        return TextRead::Other;
    }
    if layer.is_some_and(|l| l.has_atom("knockout")) {
        return TextRead::Knockout(name);
    }
    let at = item.child("at");
    let local = [
        at.and_then(|a| a.num_at(1)).unwrap_or(0.0),
        at.and_then(|a| a.num_at(2)).unwrap_or(0.0),
    ];
    // The file's angle is the text's on the board (a footprint's turn
    // included), as a pad's is.
    let mut angle = at.and_then(|a| a.num_at(3)).unwrap_or(0.0);
    let unlocked =
        at.is_some_and(|a| a.has_atom("unlocked")) || item.flag("unlocked") == Some(true);
    if in_footprint && !unlocked {
        // Kept upright: turned by a half turn when it would read upside
        // down.
        while angle > 90.0 + 1e-9 {
            angle -= 180.0;
        }
        while angle <= -90.0 + 1e-9 {
            angle += 180.0;
        }
    }
    let effects = item.child("effects");
    let font = effects.and_then(|e| e.child("font"));
    let size = font
        .and_then(|f| f.point("size"))
        .filter(|s| s[0] > 0.0 && s[1] > 0.0)
        .unwrap_or([1.0, 1.0]);
    let justify = effects.and_then(|e| e.child("justify"));
    let word = |w: &str| justify.is_some_and(|j| j.has_atom(w));
    let halign = if word("left") {
        HAlign::Left
    } else if word("right") {
        HAlign::Right
    } else {
        HAlign::Center
    };
    let valign = if word("top") {
        VAlign::Top
    } else if word("bottom") {
        VAlign::Bottom
    } else {
        VAlign::Center
    };
    let face = font
        .and_then(|f| f.text("face"))
        .map(str::trim)
        .filter(|f| !f.is_empty() && *f != "KiCad Font")
        .map(str::to_owned);
    TextRead::Drawn(BoardText {
        text: text.to_owned(),
        layer: name.to_owned(),
        at: to_board.apply(local),
        angle,
        size,
        bold: style(font, "bold"),
        italic: style(font, "italic"),
        face,
        halign,
        valign,
        mirrored: word("mirror"),
        line_spacing: font
            .and_then(|f| f.number("line_spacing"))
            .filter(|s| *s > 0.0)
            .unwrap_or(1.0),
    })
}

/// The outer copper or silkscreen layer a visible text box (`gr_text_box`,
/// `fp_text_box`) is on; None for another layer or a hidden one.
pub(crate) fn drawn_box_layer(item: &Node) -> Option<&'static str> {
    drawn_layer(item.text("layer")).filter(|_| !hidden(item))
}

/// `${NAME}` put in where `lookup` knows the name; other text as it is.
pub(crate) fn expand_variables(text: &str, lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("${") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        match after.find('}') {
            Some(j) => {
                match lookup(&after[..j]) {
                    Some(value) => out.push_str(&value),
                    None => out.push_str(&rest[i..i + 3 + j]),
                }
                rest = &after[j + 1..];
            }
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

impl BoardText {
    /// Whether it still names a variable (`${NAME}`): after reading, one
    /// the file does not give (the board's project's), drawn as written.
    pub fn names_variable(&self) -> bool {
        self.text
            .find("${")
            .is_some_and(|i| self.text[i + 2..].contains('}'))
    }
}

/// A glyph contour's pieces as curves (a quadratic piece raised to a
/// cubic one), mapped by `map`; pieces without length left out.
fn contour_segs(contour: &[Vec<P2>], map: &Affine) -> Vec<Seg> {
    let mut segs = Vec::new();
    for piece in contour {
        let p: Vec<P2> = piece.iter().map(|q| map.apply(*q)).collect();
        let seg = match p.as_slice() {
            [a, b] => Seg::Line { start: *a, end: *b },
            [a, c, b] => {
                let third = |from: P2, to: P2| {
                    [
                        from[0] + (to[0] - from[0]) * 2.0 / 3.0,
                        from[1] + (to[1] - from[1]) * 2.0 / 3.0,
                    ]
                };
                Seg::Bezier {
                    points: [*a, third(*a, *c), third(*b, *c), *b],
                }
            }
            [a, c1, c2, b] => Seg::Bezier {
                points: [*a, *c1, *c2, *b],
            },
            _ => continue,
        };
        let long = match &seg {
            Seg::Bezier { points } => points.windows(2).any(|w| dist(w[0], w[1]) > 1e-9),
            other => other.ends().is_some_and(|(a, b)| dist(a, b) > 1e-9),
        };
        if long {
            segs.push(seg);
        }
    }
    segs
}

/// A text's letters as areas on the board (a letter with its counters as
/// holes), laid out from `font`'s outlines: the capitals `size[0]` high,
/// stretched along the line by `size[1]` against it, the lines
/// [`LINE_PITCH`] times the height (and the text's line spacing) apart,
/// placed by its justification about its anchor, mirrored along its line
/// when it is, turned by its angle and moved to its anchor.
pub fn text_areas(text: &BoardText, font: &TextGlyphs) -> Vec<Area> {
    if font.cap_height <= 0.0 || text.size[0] <= 0.0 {
        return Vec::new();
    }
    let sy = text.size[0] / font.cap_height;
    let sx = sy * text.size[1] / text.size[0];
    // The characters of each line with their glyphs.
    let mut lines: Vec<Vec<&GlyphOutline>> = vec![Vec::new()];
    for (c, g) in text.text.chars().zip(&font.glyphs) {
        if c == '\n' {
            lines.push(Vec::new());
        } else if let Some(line) = lines.last_mut() {
            line.push(g);
        }
    }
    let n = lines.len();
    let pitch = text.size[0] * LINE_PITCH * text.line_spacing;
    // The block from the first line's capitals' top to the last baseline.
    let top = text.size[0];
    let bottom = -((n - 1) as f64) * pitch;
    let dy = match text.valign {
        VAlign::Top => -top,
        VAlign::Bottom => -bottom,
        VAlign::Center => -(top + bottom) / 2.0,
    };
    let turn = {
        let (s, c) = text.angle.to_radians().sin_cos();
        Affine {
            linear: [[c, -s], [s, c]],
            offset: text.at,
        }
    };
    let mirror = Affine {
        linear: [[if text.mirrored { -1.0 } else { 1.0 }, 0.0], [0.0, 1.0]],
        offset: [0.0, 0.0],
    };
    let place = turn.after(&mirror);
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let width: f64 = line.iter().map(|g| g.advance * sx).sum();
        let mut pen = match text.halign {
            HAlign::Left => 0.0,
            HAlign::Center => -width / 2.0,
            HAlign::Right => -width,
        };
        let baseline = -(i as f64) * pitch + dy;
        for g in line {
            let glyph = Affine {
                linear: [[sx, 0.0], [0.0, sy]],
                offset: [pen, baseline],
            };
            let map = place.after(&glyph);
            // Each contour joined alone into its loop (one whose pieces do
            // not join bounds nothing); a letter's counters are the loops
            // inside its outline.
            let loops: Vec<Loop> = g
                .contours
                .iter()
                .filter_map(|contour| {
                    let (mut loops, open) = chain(&contour_segs(contour, &map));
                    (loops.len() == 1 && open == 0).then(|| loops.remove(0))
                })
                .collect();
            out.extend(nest(loops));
            pen += g.advance * sx;
        }
    }
    out
}
