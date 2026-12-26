// SPDX-License-Identifier: MIT
//! The texts of the outer copper, silkscreen and solder mask layers
//! (mitcad#2847; the solder mask's mitcad#3192):
//! each text as the file places it (its anchor, turn, size,
//! justification, mirror, font and style), its variables put in, and its
//! letters laid out from a font's outlines into areas on the board;
//! knockout texts (the letters cut out of a filled box) and text boxes
//! (the text wrapped inside a box, its border) too (mitcad#3141). The
//! outlines come from the caller (the model asks the geometry kernel's
//! fonts), so this stays without a kernel.
//!
//! The layout follows the board program's own drawing, measured with it
//! (mitcad#3141; see the crate's README, "Texts").

use crate::geom::{Affine, Area, Loop, P2, STROKE_TOLERANCE, Seg, chain, dist, nest};
use crate::sexpr::Node;

/// From one baseline to the next of a text of several lines in a font the
/// file names, in text heights (a text's own line spacing multiplies it).
pub const LINE_PITCH: f64 = 1.68;

/// The same in the board program's own font, whose lines are a little
/// closer: 1.68 × 0.9583 (1.6099) heights.
pub const STROKE_LINE_PITCH: f64 = 1.68 * 0.9583;

/// How much of a text block the first line takes, in text heights: the
/// block of a text of `n` lines is this plus `n - 1` line pitches high,
/// and its top is a text height above the first line's baseline.
pub const FIRST_LINE_HEIGHT: f64 = 1.17;

/// A font the file names is drawn with its em this many text heights
/// high (and its width's as wide).
pub const OUTLINE_EM: f64 = 1.4;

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

/// Where a text's block lies along its anchor: its top, its middle or its
/// bottom there (the block of [`FIRST_LINE_HEIGHT`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VAlign {
    Top,
    #[default]
    Center,
    Bottom,
}

/// A text on an outer copper, silkscreen or solder mask layer as the file
/// places it.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardText {
    /// Its characters, its variables put in where the file gives them;
    /// lines break at `\n`.
    pub text: String,
    /// Its layer: `F.SilkS`, `B.SilkS`, `F.Cu`, `B.Cu`, `F.Mask` or `B.Mask`.
    pub layer: String,
    /// Its anchor on the board (mm, y up).
    pub at: P2,
    /// Its turn as drawn, degrees counter-clockwise as the board is seen
    /// from the top.
    pub angle: f64,
    /// The text's height and width (mm), as the file writes them: in the
    /// board program's own font the capitals' strokes are the height
    /// high, the letters the width's em wide.
    pub size: [f64; 2],
    /// The width of the letters' strokes in the board program's own font
    /// (mm): the file's `thickness`, else an eighth of the width (a fifth
    /// when bold).
    pub thickness: f64,
    pub bold: bool,
    pub italic: bool,
    /// The font the file names; None for the board program's own font.
    pub face: Option<String>,
    pub halign: HAlign,
    pub valign: VAlign,
    /// Mirrored along its line, as a text read from the board's other side.
    pub mirrored: bool,
    /// The file's line spacing (1 by default), times the line pitch.
    pub line_spacing: f64,
    /// A knockout text: its letters cut out of a filled box around them
    /// (mitcad#3141, [`knockout`]).
    pub knockout: bool,
}

/// A text box on one of those layers (`gr_text_box`,
/// `fp_text_box`; mitcad#3141): its text wrapped inside it, and its
/// border when it shows one.
#[derive(Debug, Clone, PartialEq)]
pub struct TextBox {
    /// Its text, anchored inside the box by its justification, its
    /// margins in from the box's sides (the board program measures them
    /// from half the border's width out); its lines not broken yet.
    pub text: BoardText,
    /// The box's corners on the board (mm, y up).
    pub corners: [P2; 4],
    /// The width of its border's stroke when it shows one.
    pub border: Option<f64>,
    /// How wide its lines may run: the box's width along the text less
    /// its margins.
    pub column: f64,
}

/// A knockout text drawn: the filled box around its letters, with the
/// letters to be cut out of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Knockout {
    pub area: Area,
    pub letters: Vec<Area>,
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
/// (newlines included), and the height of the font's capitals, in units
/// of its em.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextGlyphs {
    pub cap_height: f64,
    pub glyphs: Vec<GlyphOutline>,
    /// A single-line font's: the contours are the pen's way, a stroke drawn
    /// out and back, and enclose nothing. Drawn as wide as the text's
    /// `thickness`.
    pub strokes: bool,
}

/// What a text item of the file is.
pub(crate) enum TextRead {
    /// A text on an outer copper, silkscreen or solder mask layer (a
    /// knockout one too).
    Drawn(BoardText),
    /// A text box there.
    Boxed(TextBox),
    /// On another layer, or hidden.
    Other,
}

/// The outer copper, silkscreen or solder mask layer a layer name is (its
/// name as the file writes it since version 6), else None.
fn drawn_layer(layer: Option<&str>) -> Option<&'static str> {
    match layer? {
        "F.SilkS" | "F.Silkscreen" => Some("F.SilkS"),
        "B.SilkS" | "B.Silkscreen" => Some("B.SilkS"),
        "F.Cu" => Some("F.Cu"),
        "B.Cu" => Some("B.Cu"),
        // Artwork on the solder mask: openings in it (mitcad#3192).
        "F.Mask" => Some("F.Mask"),
        "B.Mask" => Some("B.Mask"),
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

/// A text's look from its `effects` (its size, stroke, style, font,
/// justification, mirror and line spacing) at `at`, turned by `angle`.
fn styled(item: &Node, text: &str, layer: &str, at: P2, angle: f64) -> BoardText {
    let effects = item.child("effects");
    let font = effects.and_then(|e| e.child("font"));
    let size = font
        .and_then(|f| f.point("size"))
        .filter(|s| s[0] > 0.0 && s[1] > 0.0)
        .unwrap_or([1.0, 1.0]);
    let bold = style(font, "bold");
    // The board program's pen when the file gives none: an eighth of the
    // width, a fifth when bold.
    let thickness = font
        .and_then(|f| f.number("thickness"))
        .filter(|t| *t > 0.0)
        .unwrap_or(if bold { size[1] / 5.0 } else { size[1] / 8.0 });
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
    BoardText {
        text: text.to_owned(),
        layer: layer.to_owned(),
        at,
        angle,
        size,
        thickness,
        bold,
        italic: style(font, "italic"),
        face,
        halign,
        valign,
        mirrored: word("mirror"),
        line_spacing: font
            .and_then(|f| f.number("line_spacing"))
            .filter(|s| *s > 0.0)
            .unwrap_or(1.0),
        knockout: false,
    }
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
    let mut t = styled(item, text, name, to_board.apply(local), angle);
    t.knockout = layer.is_some_and(|l| l.has_atom("knockout"));
    TextRead::Drawn(t)
}

/// A text box (`gr_text_box`, `fp_text_box`) whose characters are
/// `text`, its coordinates mapped to the board by `to_board` (which turns
/// the file's y over: its angles are as the board is seen from the top).
/// Its corners are `start` and `end` (a box along the axes) or its four
/// `pts` (a turned box, whose `angle` its text has); its text is placed
/// inside it by its justification and `margins` (when the file has none,
/// half the border's width and three quarters of the text's height, as
/// the board program takes them), its anchor's side swapped when it is
/// mirrored.
pub(crate) fn read_text_box(item: &Node, text: &str, to_board: &Affine) -> TextRead {
    let Some(name) = drawn_layer(item.text("layer")) else {
        return TextRead::Other;
    };
    if hidden(item) || text.is_empty() {
        return TextRead::Other;
    }
    let file_corners: Option<[P2; 4]> = match (item.point("start"), item.point("end")) {
        (Some(a), Some(b)) => Some([a, [b[0], a[1]], b, [a[0], b[1]]]),
        _ => item.child("pts").and_then(|pts| {
            let p: Vec<P2> = pts
                .children("xy")
                .filter_map(|n| Some([n.num_at(1)?, n.num_at(2)?]))
                .collect();
            (p.len() == 4).then(|| [p[0], p[1], p[2], p[3]])
        }),
    };
    let Some(file_corners) = file_corners else {
        return TextRead::Other;
    };
    let corners = file_corners.map(|p| to_board.apply(p));
    let angle = item.number("angle").unwrap_or(0.0);
    let stroke = item
        .child("stroke")
        .and_then(|s| s.number("width"))
        .unwrap_or(0.0)
        .max(0.0);
    let border = match item.flag("border") {
        Some(shown) => shown,
        // Before the border had a word of its own: shown with a stroke.
        None => item.child("stroke").is_some(),
    };
    let mut t = styled(item, text, name, [0.0, 0.0], angle);
    let legacy = stroke / 2.0 + 0.75 * t.size[0];
    let margins = item
        .child("margins")
        .and_then(|m| Some([m.num_at(1)?, m.num_at(2)?, m.num_at(3)?, m.num_at(4)?]))
        .unwrap_or([legacy; 4]);
    // The box in the text's own frame: along its line and up from it.
    let (s, c) = angle.to_radians().sin_cos();
    let along = [c, s];
    let up = [-s, c];
    let dot = |p: P2, d: P2| p[0] * d[0] + p[1] * d[1];
    let span = |d: P2| {
        corners
            .iter()
            .map(|p| dot(*p, d))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            })
    };
    let (left, right) = span(along);
    let (bottom, top) = span(up);
    let [m_left, m_top, m_right, m_bottom] = margins.map(|m| m - stroke / 2.0);
    // A mirrored text runs the other way from its anchor: its anchor on
    // the other side.
    let halign = match (t.halign, t.mirrored) {
        (HAlign::Left, true) => HAlign::Right,
        (HAlign::Right, true) => HAlign::Left,
        (h, _) => h,
    };
    let u = match halign {
        HAlign::Left => left + m_left,
        HAlign::Right => right - m_right,
        HAlign::Center => (left + right) / 2.0,
    };
    let v = match t.valign {
        VAlign::Top => top - m_top,
        VAlign::Bottom => bottom + m_bottom,
        VAlign::Center => (top + bottom) / 2.0,
    };
    t.at = [u * along[0] + v * up[0], u * along[1] + v * up[1]];
    // The board program takes the side margins off the column of a
    // level text (at 0° or 180°), the top and bottom ones off a turned
    // one's.
    let level = {
        let a = angle.rem_euclid(180.0);
        a < 1e-9 || a > 180.0 - 1e-9
    };
    let column = (right - left)
        - if level {
            margins[0] + margins[2]
        } else {
            margins[1] + margins[3]
        };
    TextRead::Boxed(TextBox {
        text: t,
        corners,
        border: (border && stroke > 0.0).then_some(stroke),
        column,
    })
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
    /// that neither the board file nor its project's gives, drawn as
    /// written.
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

/// How a font's em maps to a text: the scales along and across its line,
/// and how far the glyphs' baseline lies above the line's baseline of the
/// board program's layout (below: negative).
struct GlyphScale {
    sx: f64,
    sy: f64,
    rise: f64,
    /// The line's start after the anchor (a left one; a right one ends
    /// as far before it).
    lead: f64,
}

/// In the board program's own font a capital's strokes run from its
/// baseline, which lies 1/21 of the height below the layout's, to the
/// height above it, and the pen's width rounds them: so the capitals are
/// drawn as high as the height and the pen together, from half the pen
/// below that baseline. The board program moves the lines of its own font
/// by a fraction of the pen: up by 0.052 pens, along by 1/1.52 pens. A
/// font the file names is drawn with its em [`OUTLINE_EM`] text heights
/// high, its baseline on the layout's.
fn glyph_scale(text: &BoardText, font: &TextGlyphs) -> Option<GlyphScale> {
    let [h, w] = text.size;
    if h <= 0.0 {
        return None;
    }
    let (sy, rise, lead) = if text.face.is_none() {
        if font.cap_height <= 0.0 {
            return None;
        }
        let pen = text.thickness.max(0.0);
        (
            (h + pen) / font.cap_height,
            -h / 21.0 + 0.052 * pen - pen / 2.0,
            pen / 1.52,
        )
    } else {
        (OUTLINE_EM * h, 0.0, 0.0)
    };
    Some(GlyphScale {
        sx: sy * w / h,
        sy,
        rise,
        lead,
    })
}

/// A letter as laid out: the pieces of each of its contours.
type Contours = Vec<Vec<Seg>>;

/// A text's letters in its own frame (its anchor at the origin, its line
/// along x, not mirrored or turned yet): the pieces of each glyph's
/// contours, and the map from that frame to the board.
fn laid_out(text: &BoardText, font: &TextGlyphs) -> Option<(Vec<Contours>, Affine)> {
    let scale = glyph_scale(text, font)?;
    let (sx, sy) = (scale.sx, scale.sy);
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
    let h = text.size[0];
    let ratio = if text.face.is_none() {
        STROKE_LINE_PITCH
    } else {
        LINE_PITCH
    };
    let pitch = h * ratio * text.line_spacing;
    // The block's top is a height above the first baseline, its bottom
    // the rest of the first line's FIRST_LINE_HEIGHT below the last one.
    let block = FIRST_LINE_HEIGHT * h + (n - 1) as f64 * pitch;
    let first = -h
        + match text.valign {
            VAlign::Top => 0.0,
            VAlign::Center => block / 2.0,
            VAlign::Bottom => block,
        };
    let mirror = Affine {
        linear: [[if text.mirrored { -1.0 } else { 1.0 }, 0.0], [0.0, 1.0]],
        offset: [0.0, 0.0],
    };
    let turn = {
        let (s, c) = text.angle.to_radians().sin_cos();
        Affine {
            linear: [[c, -s], [s, c]],
            offset: text.at,
        }
    };
    let mut glyphs = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let width: f64 = line.iter().map(|g| g.advance * sx).sum();
        let mut pen = match text.halign {
            HAlign::Left => scale.lead,
            HAlign::Center => -width / 2.0,
            HAlign::Right => -width - scale.lead,
        };
        let baseline = first - (i as f64) * pitch + scale.rise;
        for g in line {
            let map = Affine {
                linear: [[sx, 0.0], [0.0, sy]],
                offset: [pen, baseline],
            };
            glyphs.push(g.contours.iter().map(|c| contour_segs(c, &map)).collect());
            pen += g.advance * sx;
        }
    }
    Some((glyphs, turn.after(&mirror)))
}

/// The areas of a letter laid out, in the text's frame.
fn letter_areas(contours: &Contours, text: &BoardText, font: &TextGlyphs) -> Vec<Area> {
    if font.strokes {
        if text.thickness <= 0.0 {
            return Vec::new();
        }
        return contours
            .iter()
            .flat_map(|c| once(c))
            .flat_map(|seg| Area::stroke(seg, text.thickness))
            .collect();
    }
    // Each contour joined alone into its loop (one whose pieces do not join
    // bounds nothing). A letter's counters are the loops inside its outline.
    let loops = contours.iter().filter_map(|c| {
        let (mut loops, open) = chain(c);
        (loops.len() == 1 && open == 0).then(|| loops.remove(0))
    });
    nest(loops.collect())
}

/// The pieces of a stroke drawn out and back along itself, on its way out;
/// all of a ring's.
fn once(contour: &[Seg]) -> &[Seg] {
    let n = contour.len();
    let points = |seg: &Seg| seg.flatten(STROKE_TOLERANCE);
    let back = |a: &Seg, b: &Seg| {
        let (a, b) = (points(a), points(b));
        a.len() == b.len()
            && a.iter()
                .zip(b.iter().rev())
                .all(|(p, q)| dist(*p, *q) < 1e-6)
    };
    if n.is_multiple_of(2) && (0..n / 2).all(|i| back(&contour[i], &contour[n - 1 - i])) {
        &contour[..n / 2]
    } else {
        contour
    }
}

/// A text's letters as areas on the board (a letter with its counters as
/// holes), laid out from `font`'s outlines as the board program lays the
/// text out: in its own font the capitals as high as the text's height
/// and its pen together, in a font the file names its em
/// [`OUTLINE_EM`] heights high; stretched along the line by the width
/// against the height; the lines [`STROKE_LINE_PITCH`] (a named font's
/// [`LINE_PITCH`]) heights times the text's line spacing apart; the block
/// ([`FIRST_LINE_HEIGHT`]) placed by its justification about its anchor,
/// mirrored along its line when it is, turned by its angle and moved to
/// its anchor. A single-line font's strokes are as wide as the text's pen.
pub fn text_areas(text: &BoardText, font: &TextGlyphs) -> Vec<Area> {
    let Some((glyphs, place)) = laid_out(text, font) else {
        return Vec::new();
    };
    glyphs
        .iter()
        .flat_map(|g| letter_areas(g, text, font))
        .map(|a| a.map(&place))
        .collect()
}

/// A knockout text's box with its letters to be cut out of it (none for a
/// text that is not one, or has no letters): the box around the letters
/// in the text's own frame, wider on each side by the board program's
/// margin, half the pen or a ninth of the height, whichever is more.
pub fn knockout(text: &BoardText, font: &TextGlyphs) -> Option<Knockout> {
    if !text.knockout {
        return None;
    }
    let (glyphs, place) = laid_out(text, font)?;
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let letters: Vec<Area> = glyphs
        .iter()
        .flat_map(|g| letter_areas(g, text, font))
        .collect();
    for l in &letters {
        let [a, b] = l.outer.bounds();
        for k in 0..2 {
            lo[k] = lo[k].min(a[k]);
            hi[k] = hi[k].max(b[k]);
        }
    }
    if lo[0] > hi[0] || lo[1] > hi[1] {
        return None;
    }
    let margin = (text.thickness / 2.0).max(text.size[0] / 9.0);
    let (x0, y0, x1, y1) = (
        lo[0] - margin,
        lo[1] - margin,
        hi[0] + margin,
        hi[1] + margin,
    );
    let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|p| place.apply(p));
    Some(Knockout {
        area: Area::new(Loop::polygon(&corners)),
        letters: letters.iter().map(|a| a.map(&place)).collect(),
    })
}

/// A text box's text with its lines broken to fit its column, as the board
/// program breaks them: at spaces, a word going to the next line when the
/// line with it would run past the column less the pen's width; a word
/// longer than the column stays whole. A space broken at becomes the new
/// line, so the characters keep their glyphs.
pub fn wrapped(text_box: &TextBox, font: &TextGlyphs) -> BoardText {
    let t = &text_box.text;
    let mut out = t.clone();
    let Some(scale) = glyph_scale(t, font) else {
        return out;
    };
    let limit = text_box.column - t.thickness;
    let width = |g: Option<&GlyphOutline>| g.map_or(0.0, |g| g.advance * scale.sx);
    let chars: Vec<char> = t.text.chars().collect();
    let mut result: Vec<char> = chars.clone();
    let mut i = 0;
    while i < chars.len() {
        // One line of the text: its words and the spaces between them.
        let mut line_width = 0.0;
        let mut first_word = true;
        while i < chars.len() && chars[i] != '\n' {
            let start = i;
            while i < chars.len() && chars[i] != ' ' && chars[i] != '\n' {
                i += 1;
            }
            let word: f64 = (start..i).map(|k| width(font.glyphs.get(k))).sum();
            if !first_word {
                // The space before this word, at `start - 1`.
                let space = width(font.glyphs.get(start - 1));
                if line_width + space + word > limit {
                    result[start - 1] = '\n';
                    line_width = word;
                } else {
                    line_width += space + word;
                }
            } else {
                line_width = word;
                first_word = false;
            }
            if i < chars.len() && chars[i] == ' ' {
                i += 1;
                // A space at the line's end, or before another space,
                // starts a word of no width.
            }
        }
        i += 1;
    }
    out.text = result.into_iter().collect();
    out
}

/// A text box drawn: its text's letters, its lines broken to fit
/// ([`wrapped`]), and its border's bands with round ends along the box's
/// sides when it shows one.
pub fn text_box_areas(text_box: &TextBox, font: &TextGlyphs) -> Vec<Area> {
    let mut out = text_areas(&wrapped(text_box, font), font);
    if let Some(width) = text_box.border {
        let c = &text_box.corners;
        for k in 0..4 {
            out.push(Area::stadium(c[k], c[(k + 1) % 4], width));
        }
    }
    out
}
