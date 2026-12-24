// SPDX-License-Identifier: MIT
//! Sketch text as profile curves: the outlines of
//! the characters' glyphs, laid out at an anchor, in a frame or along a
//! curve, bound profiles like any other curves.
//!
//! - The kernel gives the glyph outlines of a font in em units
//!   ([`crate::kernel::Kernel::font_glyphs`]; OCCT's font manager, with a
//!   bundled font when the requested one is not installed). Layout is here:
//!   lines, alignment, spacing, rotation, frames and paths.
//! - Every contour of every glyph is one closed curve of the profile
//!   arrangement, named `t<n>.g<k>.c<j>` (text, the character's index in
//!   the text, the contour's index in the glyph), so a text inside a
//!   rectangle cuts holes in it and the letters' counters are islands. The
//!   contour is a composite curve: its pieces (lines and Bézier curves)
//!   become the edges of profile faces, so an extruded letter has a face
//!   per piece (`side(t5.g0.c0)#k`), or per edge where its stored glyphs
//!   take several pieces as one edge (`StoredGlyph::edges`, mitcad#2930).
//! - A glyph whose contours overlap (strokes drawn over each other, as some
//!   fonts draw a T or an R) is first merged into the outline of the area
//!   the font fills (`text_overlap`, mitcad#3465): no edges inside a letter,
//!   its counters holes of it. Contours the merge leaves whole keep their
//!   names; a new one is named after the first contour it has pieces of,
//!   or numbered after the glyph's contours.

use std::collections::BTreeMap;

use serde_json::Value;

use super::edit::{PointInput, SketchEdit};
use super::fonts::FontData;
use super::geometry::{Curve2, Nurbs, P2, add, dist, dot, perp, scale, sub, unit};
use super::regions::RegionCurve;
use super::tools::RectangleMode;
use super::{
    EntityIndex, EntityKind, FontFile, SketchText, StoredGlyph, StoredGlyphs, TextAlign, TextVAlign,
};
use crate::ids::EntityUid;
use crate::kernel::{FontGlyphs, FontRequest, Glyph};
use crate::topo::CurveId;

/// A glyph contour placed in the sketch: its pieces in order.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedContour {
    pub id: CurveId,
    pub parts: Vec<Curve2>,
    /// How many of its pieces make each edge of a profile face, in order
    /// (the text's stored edges, [`crate::StoredGlyph::edges`],
    /// mitcad#2930); empty: an edge per piece.
    pub edges: Vec<usize>,
    /// A single-line font's stroke, drawn once from end to end: a line that
    /// bounds nothing (`strokes_of`).
    pub stroke: bool,
}

/// The strokes of a contour that runs out and back along itself, as a
/// single-line font draws them: each piece once, in runs that join end to
/// end (a T's bar, then its stem). None for a contour that encloses
/// anything.
fn strokes_of(parts: &[Curve2]) -> Option<Vec<Vec<Curve2>>> {
    let ends = |part: &Curve2| {
        let control = bezier(part);
        Some((*control.first()?, *control.last()?))
    };
    let back = |out: &Curve2, part: &Curve2| {
        let (a, b) = (bezier(out), bezier(part));
        a.len() == b.len()
            && a.iter()
                .zip(b.iter().rev())
                .all(|(p, q)| dist(*p, *q) <= 1e-9 * (1.0 + p[0].abs() + p[1].abs()))
    };
    // The pieces gone out along and not come back yet: a walk round a tree
    // comes back along each before the ones before it.
    let mut out: Vec<&Curve2> = Vec::new();
    let mut runs: Vec<Vec<Curve2>> = Vec::new();
    let mut goes_on = false;
    for part in parts {
        ends(part)?;
        if out.last().is_some_and(|last| back(last, part)) {
            out.pop();
            goes_on = false;
            continue;
        }
        out.push(part);
        match runs.last_mut() {
            Some(run) if goes_on => run.push(part.clone()),
            _ => runs.push(vec![part.clone()]),
        }
        goes_on = true;
    }
    (out.is_empty() && !runs.is_empty()).then_some(runs)
}

/// A text laid out: the font its outlines come from and its contours.
#[derive(Debug, Clone, PartialEq)]
pub struct TextOutline {
    pub id: EntityUid,
    pub family: String,
    pub fallback: bool,
    /// The outlines are the ones stored with the text (its `glyphs`,
    /// mitcad#416), its font not being installed, or the design's own
    /// outlines (mitcad#3875).
    pub stored: bool,
    pub contours: Vec<PlacedContour>,
    /// The glyph contours that could not become profile curves (their
    /// pieces do not join end to end, or a piece is not a line or a Bézier
    /// curve): left out of the profiles, and told by the sketch
    /// (mitcad#1993).
    pub dropped: Vec<DroppedContour>,
    /// The lines the text was laid out in: its line breaks' and, wrapped
    /// in a frame, the wrap's (mitcad#2029); 0 for a QR code.
    pub lines: usize,
    /// The contours as the font gives them, before the overlapping strokes
    /// of a glyph were merged (mitcad#3465): None when no glyph's were. A
    /// profile reference picked while the strokes cut the letters into
    /// pieces finds its region by them ([`crate::def::OwnRegions`]).
    pub unmerged: Option<Vec<PlacedContour>>,
    /// The height the text was laid out at where Fit to Frame made it
    /// smaller than its `height` to fit its frame (mitcad#5708), mm; None
    /// at its own height.
    pub fitted: Option<f64>,
    /// The characters it laid out, by glyph number (a contour's
    /// `CurveId::Glyph::glyph` is the index here), and its height (mm, the
    /// text's own; see `fitted`): what a V-Carve names a letter by when
    /// its strokes are too narrow (mitcad#5836). Empty for a QR code.
    pub characters: Vec<char>,
    pub height: f64,
}

impl TextOutline {
    /// The character of glyph number `glyph`, when it has one.
    pub fn character(&self, glyph: u32) -> Option<char> {
        self.characters.get(usize::try_from(glyph).ok()?).copied()
    }

    /// The height it was laid out at (mm): Fit to Frame's, else its own.
    pub fn laid_height(&self) -> f64 {
        self.fitted.unwrap_or(self.height)
    }
}

/// A glyph contour that bounds no profile ([`TextOutline::dropped`]): the
/// character, the contour's index in its glyph and where its points lie in
/// the sketch (the lowest and highest x and y).
#[derive(Debug, Clone, PartialEq)]
pub struct DroppedContour {
    pub character: char,
    pub glyph: u32,
    pub contour: u32,
    pub low: P2,
    pub high: P2,
}

impl TextOutline {
    /// The contours as profile curves (composite curves of their pieces).
    pub fn region_curves(&self) -> Vec<RegionCurve> {
        self.contours
            .iter()
            .filter(|c| !c.stroke)
            .filter_map(|c| {
                let (parts, edges) = single_pieces(&c.parts, &c.edges);
                Some(RegionCurve {
                    uid: c.id.clone(),
                    curve: composite(&parts)?,
                    parts,
                    edges,
                })
            })
            .collect()
    }

    /// Takes the stored edges of the text's glyphs (`stored`, the outlines
    /// it was laid out from, [`crate::StoredGlyph::edges`], mitcad#2930):
    /// each contour's where they add up to its pieces.
    pub fn take_edges(&mut self, stored: &StoredGlyphs) {
        for c in &mut self.contours {
            let CurveId::Glyph { glyph, contour, .. } = &c.id else {
                continue;
            };
            let Some(edges) = stored
                .glyphs
                .get(*glyph as usize)
                .and_then(|g| g.edges.get(*contour as usize))
            else {
                continue;
            };
            if edges.iter().all(|&n| n > 0) && edges.iter().sum::<usize>() == c.parts.len() {
                c.edges = edges.clone();
            }
        }
    }

    /// The text as laid out before the overlapping strokes of its glyphs
    /// were merged (mitcad#3465); None when no glyph's were.
    pub fn before_merge(&self) -> Option<TextOutline> {
        let unmerged = self.unmerged.as_ref()?;
        Some(TextOutline {
            contours: unmerged.clone(),
            unmerged: None,
            ..self.clone()
        })
    }
}

/// The font request of a text.
pub fn request(text: &SketchText) -> FontRequest<'_> {
    FontRequest {
        family: &text.font,
        bold: text.bold,
        italic: text.italic,
        text: &text.text,
    }
}

/// The outlines stored with a text (its `glyphs`, mitcad#416) in place of
/// the substitute font's `font`: when the kernel fell back because the
/// text's font is not installed, and the text, its font and its style are
/// still the ones the outlines were stored for. Their outlines and advances
/// are in units of the text's height, so the em is the height (with
/// `cap_height` the capitals' height is too). The ascender, descender and
/// line spacing stay the substitute font's, as fractions of its capitals'
/// height with `cap_height`: a file stores none, and they place only what
/// the stored layout leaves to the font (the font's line spacing, an
/// ascender or descender alignment, a text above a path). None otherwise.
///
/// Outlines that are the design's own ([`StoredGlyphs::own`], mitcad#3875:
/// a `.f3d` file's letters drawn by another version of the installed
/// font) are used whether the font is installed or not. So are outlines
/// the file drew the text with (`as_drawn`, mitcad#2930: the `.sldprt`
/// import): they take the font's place where it is installed too.
pub fn stored_glyphs(text: &SketchText, font: &FontGlyphs) -> Option<FontGlyphs> {
    let stored = text
        .glyphs
        .as_ref()
        .filter(|g| (font.fallback || g.own || g.as_drawn) && g.fit(text))?;
    let unit = if text.cap_height && font.cap_height > 0.0 {
        1.0 / font.cap_height
    } else {
        1.0
    };
    let mut glyphs = stored_font(stored);
    if stored.line_spacing == 0.0 {
        glyphs.ascender = font.ascender * unit;
        glyphs.descender = font.descender * unit;
        glyphs.line_spacing = font.line_spacing * unit;
    }
    Some(glyphs)
}

/// A text laid out from its stored outlines with the pieces of each of
/// their runs ([`crate::StoredGlyph::runs`], mitcad#3875) joined into one
/// curve: a cubic B-spline through the pieces, each raised to a cubic
/// exactly, a knot of multiplicity three where two meet. The same shape,
/// one curve where the file has one edge. A contour whose runs do not add
/// up to its pieces keeps them as they are.
pub fn join_runs(outline: &mut TextOutline, stored: &StoredGlyphs) {
    let join = |contours: &mut Vec<PlacedContour>| {
        for c in contours {
            let CurveId::Glyph { glyph, contour, .. } = c.id else {
                continue;
            };
            let Some(runs) = stored
                .glyphs
                .get(glyph as usize)
                .and_then(|g| g.runs.get(contour as usize))
            else {
                continue;
            };
            if runs.iter().map(|r| *r as usize).sum::<usize>() != c.parts.len()
                || runs.iter().all(|r| *r == 1)
            {
                continue;
            }
            let mut parts = Vec::with_capacity(runs.len());
            let mut at = 0;
            for &r in runs {
                let run = &c.parts[at..at + r as usize];
                at += r as usize;
                match (run, joined(run)) {
                    ([one], _) => parts.push(one.clone()),
                    (_, Some(curve)) => parts.push(curve),
                    (_, None) => parts.extend(run.iter().cloned()),
                }
            }
            c.parts = parts;
        }
    };
    join(&mut outline.contours);
    if let Some(unmerged) = outline.unmerged.as_mut() {
        join(unmerged);
    }
}

/// Lines and Bézier curves end to end as one cubic B-spline (see
/// [`join_runs`]); None for another kind of piece.
fn joined(run: &[Curve2]) -> Option<Curve2> {
    let mut control: Vec<P2> = Vec::new();
    for part in run {
        let cubic: [P2; 4] = match part {
            Curve2::Line { a, b } => {
                let d = sub(*b, *a);
                [
                    *a,
                    add(*a, scale(d, 1.0 / 3.0)),
                    add(*a, scale(d, 2.0 / 3.0)),
                    *b,
                ]
            }
            Curve2::Nurbs(n) if n.weights.is_empty() && n.control.len() == n.degree + 1 => {
                match (n.degree, &n.control[..]) {
                    (2, [p0, p1, p2]) => [
                        *p0,
                        add(*p0, scale(sub(*p1, *p0), 2.0 / 3.0)),
                        add(*p2, scale(sub(*p1, *p2), 2.0 / 3.0)),
                        *p2,
                    ],
                    (3, [p0, p1, p2, p3]) => [*p0, *p1, *p2, *p3],
                    _ => return None,
                }
            }
            _ => return None,
        };
        if control.is_empty() {
            control.push(cubic[0]);
        }
        control.extend_from_slice(&cubic[1..]);
    }
    let spans = run.len();
    let mut knots = vec![0.0; 4];
    for k in 1..spans {
        knots.extend([k as f64; 3]);
    }
    knots.extend([spans as f64; 4]);
    Some(Curve2::Nurbs(Nurbs {
        degree: 3,
        control,
        weights: Vec::new(),
        knots,
    }))
}

/// Stored outlines as a font whose em is the text's height (see
/// [`stored_glyphs`]), with the vertical metrics stored with them.
pub fn stored_font(stored: &StoredGlyphs) -> FontGlyphs {
    FontGlyphs {
        family: stored.font.clone(),
        fallback: false,
        ascender: stored.ascender,
        descender: stored.descender,
        cap_height: 1.0,
        line_spacing: stored.line_spacing,
        glyphs: stored
            .glyphs
            .iter()
            .map(|g| Glyph {
                advance: g.advance,
                contours: g.contours.clone(),
            })
            .collect(),
    }
}

/// The outlines of a text to store with it (mitcad#473): a font's glyphs
/// in units of the text's height, with the font's vertical metrics.
pub fn to_stored(text: &SketchText, font: &FontGlyphs) -> StoredGlyphs {
    let unit = if text.cap_height && font.cap_height > 0.0 {
        1.0 / font.cap_height
    } else {
        1.0
    };
    let scaled = |p: &[f64; 2]| [p[0] * unit, p[1] * unit];
    StoredGlyphs {
        text: text.text.clone(),
        font: text.font.clone(),
        bold: text.bold,
        italic: text.italic,
        glyphs: font
            .glyphs
            .iter()
            .map(|g| StoredGlyph {
                advance: g.advance * unit,
                contours: g
                    .contours
                    .iter()
                    .map(|c| {
                        c.iter()
                            .map(|piece| piece.iter().map(scaled).collect())
                            .collect()
                    })
                    .collect(),
                runs: Vec::new(),
                edges: Vec::new(),
            })
            .collect(),
        ascender: font.ascender * unit,
        descender: font.descender * unit,
        line_spacing: font.line_spacing * unit,
        own: false,
        as_drawn: false,
    }
}

/// Gives a text the font of a file (mitcad#473): its family as the font,
/// the file's path and licence note, and the outlines of the text as it is
/// now stored with it.
pub fn use_font_file(text: &mut SketchText, path: &str) -> Result<(), String> {
    let font = FontData::read(std::path::Path::new(path), 0)?;
    let family = font.family();
    text.font = if family.is_empty() {
        FontFile {
            path: path.to_owned(),
            index: 0,
            licence: String::new(),
            chosen: true,
        }
        .name()
        .to_owned()
    } else {
        family
    };
    text.font_file = Some(FontFile {
        path: path.to_owned(),
        index: 0,
        licence: font.licence(),
        chosen: true,
    });
    let glyphs = font.shape(&text.text, text.italic).glyphs;
    text.glyphs = Some(to_stored(text, &glyphs));
    Ok(())
}

/// The font file of a text read and its text shaped (mitcad#473).
pub fn file_font(text: &SketchText, file: &FontFile) -> Result<FontGlyphs, String> {
    let font = FontData::read(std::path::Path::new(&file.path), file.index)?;
    Ok(font.shape(&text.text, text.italic).glyphs)
}

/// The error of a text whose font file is not read (mitcad#929): its
/// path came with the design, and the outlines stored with the text are
/// not the text's as it is now (or there are none).
fn unstored(text: &SketchText, file: &FontFile) -> String {
    format!(
        "t{}: the text has no outlines stored for its font file {}; choose the font file \
         again",
        text.id.0,
        file.name()
    )
}

/// The glyphs of a text whose font is a file (mitcad#473): the outlines
/// stored with it while they are the text's as it is now, so the design
/// is the same on every computer; otherwise the file's, read again, but
/// only a file chosen in this session (mitcad#929: a path in a design
/// file is never read; the font file is chosen again instead). None for
/// a text of an installed font. The flag tells stored outlines.
pub fn font_file_glyphs(text: &SketchText) -> Option<Result<(FontGlyphs, bool), String>> {
    let file = text.font_file.as_ref()?;
    if let Some(stored) = text.glyphs.as_ref().filter(|g| g.fit(text)) {
        return Some(Ok((stored_font(stored), true)));
    }
    if !file.chosen {
        return Some(Err(unstored(text, file)));
    }
    Some(file_font(text, file).map(|g| (g, false)).map_err(|e| {
        format!(
            "t{}: {e}; choose the font file again (the text has no outlines stored for it)",
            text.id.0
        )
    }))
}

/// Stores the outlines of a text's font file again after its string or
/// style changed (mitcad#473): read from the file when it was chosen in
/// this session, refused for a path that came with the design
/// (mitcad#929).
pub fn read_font_file_again(text: &mut SketchText) -> Result<(), String> {
    let Some(file) = text.font_file.clone() else {
        return Ok(());
    };
    if !file.chosen {
        return Err(format!(
            "the text has no outlines stored for its font file {} as it is now, and a font \
             file named by the design is not read",
            file.name()
        ));
    }
    use_font_file(text, &file.path)
}

/// The Bézier control points of a piece raised to `degree`.
fn elevate(points: &[P2], degree: usize) -> Vec<P2> {
    let mut p = points.to_vec();
    while p.len() - 1 < degree {
        let n = p.len() - 1;
        let mut q = Vec::with_capacity(n + 2);
        q.push(p[0]);
        for i in 1..=n {
            let a = i as f64 / (n + 1) as f64;
            q.push(add(scale(p[i - 1], a), scale(p[i], 1.0 - a)));
        }
        q.push(p[n]);
        p = q;
    }
    p
}

/// The Bézier control points of a placed piece.
pub(crate) fn bezier(part: &Curve2) -> Vec<P2> {
    match part {
        Curve2::Line { a, b } => vec![*a, *b],
        Curve2::Nurbs(n) => n.control.clone(),
        _ => Vec::new(),
    }
}

/// A contour's pieces as profile curves take them (mitcad#5497): each one
/// line or Bézier curve on [0, 1]. A piece that is several Bézier curves
/// joined end to end ([`join_runs`]: one curve where the file has one
/// edge) is those curves again, and the edge they make stays one edge
/// (`edges`, as many pieces as each edge takes). Taken whole, a joined
/// piece's seven or more control points were read as one curve of a higher
/// degree, which lies off the letter by up to a tenth of a millimetre:
/// where another curve crosses the letter, the profile's pieces of the two
/// did not meet.
pub(crate) fn single_pieces(parts: &[Curve2], edges: &[usize]) -> (Vec<Curve2>, Vec<usize>) {
    let split: Vec<Option<Vec<Curve2>>> = parts.iter().map(bezier_spans).collect();
    if split.iter().all(Option::is_none) {
        return (parts.to_vec(), edges.to_vec());
    }
    let counts: Vec<usize> = split
        .iter()
        .map(|s| s.as_ref().map_or(1, Vec::len))
        .collect();
    let edges = if !edges.is_empty() && edges.iter().sum::<usize>() == parts.len() {
        let mut at = 0;
        edges
            .iter()
            .map(|&n| {
                let pieces = counts[at..at + n].iter().sum();
                at += n;
                pieces
            })
            .collect()
    } else {
        counts
    };
    let pieces = split
        .into_iter()
        .zip(parts)
        .flat_map(|(s, part)| s.unwrap_or_else(|| vec![part.clone()]))
        .collect();
    (pieces, edges)
}

/// The Bézier curves of a B-spline that is several of them joined end to
/// end (each knot inside it as many times as its degree, as [`joined`]
/// makes them), each on [0, 1]; None for a curve of one piece or another
/// kind of curve.
fn bezier_spans(part: &Curve2) -> Option<Vec<Curve2>> {
    let Curve2::Nurbs(n) = part else {
        return None;
    };
    let d = n.degree;
    if d == 0 || !n.weights.is_empty() || n.knots.len() != n.control.len() + d + 1 {
        return None;
    }
    let (_, multiplicities) = n.distinct_knots();
    let spans = multiplicities.len().checked_sub(1)?;
    let full = (d + 1) as u32;
    if spans < 2
        || multiplicities.first() != Some(&full)
        || multiplicities.last() != Some(&full)
        || multiplicities[1..spans].iter().any(|&m| m as usize != d)
        || n.control.len() != spans * d + 1
    {
        return None;
    }
    let mut knots = vec![0.0; d + 1];
    knots.extend(std::iter::repeat_n(1.0, d + 1));
    Some(
        (0..spans)
            .map(|i| {
                Curve2::Nurbs(Nurbs {
                    degree: d,
                    control: n.control[i * d..=(i + 1) * d].to_vec(),
                    weights: Vec::new(),
                    knots: knots.clone(),
                })
            })
            .collect(),
    )
}

/// One B-spline of the pieces end to end, piece k on parameters [k, k + 1]
/// (C0 where they meet). None for fewer than two pieces or a gap.
pub fn composite(parts: &[Curve2]) -> Option<Curve2> {
    if parts.len() < 2 {
        return None;
    }
    let controls: Vec<Vec<P2>> = parts.iter().map(bezier).collect();
    if controls.iter().any(|c| c.len() < 2) {
        return None;
    }
    let degree = controls.iter().map(|c| c.len() - 1).max()?;
    let mut control: Vec<P2> = Vec::new();
    let mut knots = vec![0.0; degree + 1];
    for (k, c) in controls.iter().enumerate() {
        let raised = elevate(c, degree);
        if let Some(last) = control.last()
            && dist(*last, raised[0]) > 1e-9 * (1.0 + raised[0][0].abs() + raised[0][1].abs())
        {
            return None;
        }
        let skip = usize::from(!control.is_empty());
        control.extend_from_slice(&raised[skip..]);
        if k + 1 < controls.len() {
            knots.extend(std::iter::repeat_n((k + 1) as f64, degree));
        }
    }
    knots.extend(std::iter::repeat_n(controls.len() as f64, degree + 1));
    Some(Curve2::Nurbs(Nurbs {
        degree,
        control,
        weights: Vec::new(),
        knots,
    }))
}

/// One edge made of several pieces end to end (a text's stored edges,
/// [`crate::StoredGlyph::edges`], mitcad#2930): one clamped B-spline of
/// their highest degree. Where two quadratic pieces meet tangentially (the
/// control points on either side of their joint on one line with it,
/// within `1e-9` of their distances) the spline runs on smoothly (C1, one
/// knot, the joint no control point); elsewhere it turns there (the knot
/// repeated, the joint a control point). The same points as the pieces'.
/// None for no pieces, a piece that is no line or Bézier curve, or a gap.
pub fn edge_curve(parts: &[Curve2]) -> Option<Curve2> {
    let controls: Vec<Vec<P2>> = parts.iter().map(bezier).collect();
    if controls.is_empty() || controls.iter().any(|c| c.len() < 2) {
        return None;
    }
    let degree = controls.iter().map(|c| c.len() - 1).max()?;
    let raised: Vec<Vec<P2>> = controls.iter().map(|c| elevate(c, degree)).collect();
    let mut control = raised[0].clone();
    let mut knots = vec![0.0; degree + 1];
    // The parameter at the joint, and the length of the last span.
    let (mut u, mut span) = (0.0, 1.0);
    for pair in raised.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let joint = b[0];
        let size = 1.0 + joint[0].abs() + joint[1].abs();
        if dist(a[degree], joint) > 1e-9 * size {
            return None;
        }
        u += span;
        let (before, after) = (sub(joint, a[degree - 1]), sub(b[1], joint));
        let (lb, la) = (dist(joint, a[degree - 1]), dist(b[1], joint));
        let tangent = degree == 2
            && lb > 1e-12 * size
            && la > 1e-12 * size
            && (before[0] * after[1] - before[1] * after[0]).abs() <= 1e-9 * lb * la
            && before[0] * after[0] + before[1] * after[1] > 0.0;
        if tangent {
            // The joint divides the control points beside it as the spans'
            // lengths do.
            control.pop();
            control.extend_from_slice(&b[1..]);
            knots.push(u);
            span *= la / lb;
        } else {
            control.extend_from_slice(&b[1..]);
            knots.extend(std::iter::repeat_n(u, degree));
            span = 1.0;
        }
    }
    u += span;
    knots.extend(std::iter::repeat_n(u, degree + 1));
    if degree == 1 && control.len() == 2 {
        return Some(Curve2::Line {
            a: control[0],
            b: control[1],
        });
    }
    Some(Curve2::Nurbs(Nurbs {
        degree,
        control,
        weights: Vec::new(),
        knots,
    }))
}

/// A piece in the sketch from its control points.
pub(crate) fn piece(points: &[P2]) -> Option<Curve2> {
    match points.len() {
        2 => Some(Curve2::Line {
            a: points[0],
            b: points[1],
        }),
        3 | 4 => {
            let degree = points.len() - 1;
            let mut knots = vec![0.0; degree + 1];
            knots.extend(std::iter::repeat_n(1.0, degree + 1));
            Some(Curve2::Nurbs(Nurbs {
                degree,
                control: points.to_vec(),
                weights: Vec::new(),
                knots,
            }))
        }
        _ => None,
    }
}

/// Lengths along a curve, for placing characters on it.
struct ArcLength {
    params: Vec<f64>,
    lengths: Vec<f64>,
}

impl ArcLength {
    fn new(curve: &Curve2) -> Self {
        let (lo, hi) = curve.domain();
        let coarse = curve.sample_params(lo, hi);
        let mut params = Vec::new();
        for w in coarse.windows(2) {
            for k in 0..8 {
                params.push(w[0] + (w[1] - w[0]) * k as f64 / 8.0);
            }
        }
        params.push(hi);
        let mut lengths = vec![0.0];
        for w in params.windows(2) {
            let l = lengths.last().copied().unwrap_or(0.0);
            lengths.push(l + dist(curve.point(w[0]), curve.point(w[1])));
        }
        Self { params, lengths }
    }

    fn total(&self) -> f64 {
        self.lengths.last().copied().unwrap_or(0.0)
    }

    fn param(&self, s: f64) -> f64 {
        let i = self
            .lengths
            .partition_point(|l| *l < s)
            .clamp(1, self.lengths.len() - 1);
        let (l0, l1) = (self.lengths[i - 1], self.lengths[i]);
        let f = if l1 > l0 { (s - l0) / (l1 - l0) } else { 0.0 };
        self.params[i - 1] + f.clamp(0.0, 1.0) * (self.params[i] - self.params[i - 1])
    }
}

/// How a glyph's outline (em units) maps into the sketch.
type Placement = Box<dyn Fn(P2) -> P2>;

/// A text laid out ([`placements`]): where each character goes, the number
/// of lines, and the height Fit to Frame made it (mitcad#5708).
type Placed = (Vec<(usize, Placement)>, usize, Option<f64>);

/// The highest point of a Bézier piece given by its control points: its
/// ends, and where a quadratic's or a cubic's height stops rising (higher
/// degrees by samples).
fn highest(points: &[P2]) -> f64 {
    let ends = [points.first(), points.last()]
        .into_iter()
        .flatten()
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    let y: Vec<f64> = points.iter().map(|p| p[1]).collect();
    // The height at t of the piece (de Casteljau).
    let at = |t: f64| {
        let mut v = y.clone();
        for n in (1..v.len()).rev() {
            for i in 0..n {
                v[i] += t * (v[i + 1] - v[i]);
            }
        }
        v.first().copied().unwrap_or(f64::NEG_INFINITY)
    };
    let inside: Vec<f64> = match y[..] {
        [a, b, c] => {
            let d = a - 2.0 * b + c;
            if d.abs() > 1e-15 {
                vec![(a - b) / d]
            } else {
                Vec::new()
            }
        }
        [a, b, c, e] => {
            // The derivative's roots: (b-a)(1-t)² + 2(c-b)t(1-t) + (e-c)t².
            let (p, q, r) = (b - a, c - b, e - c);
            let (qa, qb, qc) = (p - 2.0 * q + r, 2.0 * (q - p), p);
            if qa.abs() < 1e-15 {
                if qb.abs() > 1e-15 {
                    vec![-qc / qb]
                } else {
                    Vec::new()
                }
            } else {
                let disc = qb * qb - 4.0 * qa * qc;
                if disc < 0.0 {
                    Vec::new()
                } else {
                    let s = disc.sqrt();
                    vec![(-qb + s) / (2.0 * qa), (-qb - s) / (2.0 * qa)]
                }
            }
        }
        [_, _] | [_] | [] => Vec::new(),
        _ => (1..64).map(|i| f64::from(i) / 64.0).collect(),
    };
    inside
        .into_iter()
        .filter(|t| (0.0..=1.0).contains(t))
        .map(at)
        .fold(ends, f64::max)
}

/// The horizontal extent of a glyph's outline (em units, from its pen): the
/// range of the pieces' end points; None for a glyph without outline.
fn ink(glyph: &Glyph) -> Option<(f64, f64)> {
    let xs = glyph
        .contours
        .iter()
        .flatten()
        .flat_map(|piece| [piece.first(), piece.last()])
        .flatten()
        .map(|p| p[0]);
    xs.fold(None, |range, x| match range {
        None => Some((x, x)),
        Some((lo, hi)) => Some((lo.min(x), hi.max(x))),
    })
}

/// How much wider than its frame a line's outlines may be and the line
/// still be kept whole, when the lines are measured by their outlines
/// (`cap_height` without `pen_align`), as a part of the em. The `.f3d`
/// files keep lines that overrun their frames by 0.017 and 0.020 em
/// (mitcad#3554) and wrap the next word, which overruns by far more.
const FRAME_OVERRUN: f64 = 0.05;

/// A line's extent along its baseline from its first pen (mm): its
/// outlines' lowest and highest x; None for a line without outlines.
type LineExtent = Option<(f64, f64)>;

/// Where each line of a block of several lines in a frame of width `bw`
/// starts (its first pen, from the frame's left side), for lines that
/// align by their outlines (`cap_height` without `pen_align`, the `.f3d`
/// import, mitcad#3554): the lines align with each other by their
/// advances (`width`, centred about one point, or starting or ending at
/// one), and the block of the lines that fit the frame (outlines, `ink`,
/// no wider than it) aligns in the frame by those lines' outlines; a line
/// the wrap kept although it overruns the frame ([`FRAME_OVERRUN`]) does
/// not move the block. When no line fits, all lines count. The `.f3d`
/// file lays a box text out so: its lines' advances centre on one point,
/// to 0.001 mm, and the outlines of those that fit centre in the box.
fn block_starts(
    lines: &[Vec<usize>],
    align: TextAlign,
    bw: f64,
    width: &dyn Fn(&[usize]) -> f64,
    ink: &dyn Fn(&[usize]) -> LineExtent,
) -> Vec<f64> {
    // Each line's pen start from the common point.
    let offsets: Vec<f64> = lines
        .iter()
        .map(|line| match align {
            TextAlign::Left => 0.0,
            TextAlign::Center => -width(line) / 2.0,
            TextAlign::Right => -width(line),
        })
        .collect();
    let outlines: Vec<Option<(f64, f64)>> = lines.iter().map(|line| ink(line)).collect();
    let block = |fitting: bool| {
        outlines
            .iter()
            .zip(&offsets)
            .filter_map(|(o, off)| o.map(|(l, r)| (off + l, off + r)))
            .filter(|(l, r)| !fitting || r - l <= bw + 1e-9)
            .fold(None, |acc: Option<(f64, f64)>, (l, r)| {
                Some(acc.map_or((l, r), |(lo, hi)| (lo.min(l), hi.max(r))))
            })
    };
    let Some((lo, hi)) = block(true).or_else(|| block(false)) else {
        return offsets
            .iter()
            .map(|o| match align {
                TextAlign::Left => *o,
                TextAlign::Center => bw / 2.0 + o,
                TextAlign::Right => bw + o,
            })
            .collect();
    };
    let point = match align {
        TextAlign::Left => -lo,
        TextAlign::Center => bw / 2.0 - (lo + hi) / 2.0,
        TextAlign::Right => bw - hi,
    };
    offsets.iter().map(|o| point + o).collect()
}

/// The extent of a line of characters along its baseline from its first
/// pen (mm): from the first outline point to the last of the characters
/// with an outline, `h` mm to the em; None for a line without outlines.
fn ink_extent(
    line: &[usize],
    glyphs: &FontGlyphs,
    advance: &dyn Fn(usize) -> f64,
    h: f64,
) -> Option<(f64, f64)> {
    let mut x = 0.0;
    let (mut l, mut r) = (f64::INFINITY, f64::NEG_INFINITY);
    for &k in line {
        if let Some((lo, hi)) = ink(&glyphs.glyphs[k]) {
            l = l.min(x + lo * h);
            r = r.max(x + hi * h);
        }
        x += advance(k);
    }
    (l <= r).then_some((l, r))
}

/// A line of characters broken at its spaces into lines no wider than
/// `limit` by `width` (a part of the line's width). A word wider than that
/// stays whole on a line of its own; the spaces a break replaces are
/// dropped.
fn wrap_line(
    line: &[usize],
    chars: &[char],
    width: &dyn Fn(&[usize]) -> f64,
    limit: f64,
) -> Vec<Vec<usize>> {
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut at = 0;
    while at < line.len() {
        let spaces = line[at..].iter().take_while(|k| chars[**k] == ' ').count();
        let word = line[at + spaces..]
            .iter()
            .take_while(|k| chars[**k] != ' ')
            .count();
        let (gap, word) = (
            &line[at..at + spaces],
            &line[at + spaces..at + spaces + word],
        );
        let joined: Vec<usize> = current.iter().chain(gap).chain(word).copied().collect();
        if current.is_empty() || width(&joined) <= limit + 1e-9 {
            current.extend_from_slice(gap);
            current.extend_from_slice(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.extend_from_slice(word);
        }
        at += spaces + word.len();
    }
    lines.push(current);
    lines
}

/// Lines of a text's characters (indices into its characters, in logical
/// order) in their visual order by the Unicode bidirectional algorithm
/// (mitcad#473): the runs of a line in the order they are seen, a
/// right-to-left run reversed. Lines without right-to-left characters stay
/// as they are.
pub fn visual_lines(text: &str, lines: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let bidi = unicode_bidi::BidiInfo::new(text, None);
    if !bidi.has_rtl() {
        return lines.to_vec();
    }
    let bytes: Vec<(usize, usize)> = text
        .char_indices()
        .map(|(b, c)| (b, b + c.len_utf8()))
        .collect();
    lines
        .iter()
        .map(|line| {
            let (Some(first), Some(last)) = (line.first(), line.last()) else {
                return line.clone();
            };
            let (start, end) = (bytes[*first].0, bytes[*last].1);
            let Some(para) = bidi
                .paragraphs
                .iter()
                .find(|p| p.range.start <= start && start < p.range.end)
            else {
                return line.clone();
            };
            let levels = bidi.reordered_levels_per_char(para, start..end.min(para.range.end));
            let ours: Vec<unicode_bidi::Level> = line.iter().map(|k| levels[*k]).collect();
            unicode_bidi::BidiInfo::reorder_visual(&ours)
                .into_iter()
                .map(|i| line[i])
                .collect()
        })
        .collect()
}

/// Lays a text out from its font's glyphs. `points` and `curves` are the
/// solved sketch (for frames and paths).
pub fn layout(
    text: &SketchText,
    glyphs: &FontGlyphs,
    points: &BTreeMap<EntityUid, P2>,
    curves: &BTreeMap<EntityUid, Curve2>,
) -> Result<TextOutline, String> {
    let chars: Vec<char> = text.text.chars().collect();
    let (placements, line_count, fitted) = placements(text, glyphs, points, curves)?;
    let mut outline = placed_outline(text, glyphs, &chars, placements, line_count)?;
    outline.fitted = fitted;
    Ok(outline)
}

/// How each character's glyph of a laid out text maps into the sketch
/// (mitcad#3875): per character with an outline or an advance, its index
/// in the text and the affine map `[a, b, c, d, e, f]` that takes a point
/// `(x, y)` of the glyph (in the units of `glyphs`) to `(a x + b y + c,
/// d x + e y + f)` in the sketch. The same placement [`layout`] gives the
/// contours.
pub fn glyph_frames(
    text: &SketchText,
    glyphs: &FontGlyphs,
    points: &BTreeMap<EntityUid, P2>,
    curves: &BTreeMap<EntityUid, Curve2>,
) -> Result<Vec<(usize, [f64; 6])>, String> {
    let (placements, _, _) = placements(text, glyphs, points, curves)?;
    Ok(placements
        .into_iter()
        .map(|(k, place)| {
            let o = place([0.0, 0.0]);
            let x = place([1.0, 0.0]);
            let y = place([0.0, 1.0]);
            (
                k,
                [
                    x[0] - o[0],
                    y[0] - o[0],
                    o[0],
                    x[1] - o[1],
                    y[1] - o[1],
                    o[1],
                ],
            )
        })
        .collect())
}

/// The scales a text is laid out at: `h` mm to the em up the glyphs (from
/// the capital height when `height` is that), `hx` along the baseline (the
/// em times the width scale, mitcad#5708), and the advances' stretch by
/// the character spacing.
struct Em {
    cap: bool,
    h: f64,
    hx: f64,
    stretch: f64,
}

impl Em {
    fn of(text: &SketchText, glyphs: &FontGlyphs) -> Self {
        let cap = text.cap_height && glyphs.cap_height > 0.0;
        let h = if cap {
            text.height / glyphs.cap_height
        } else {
            text.height
        };
        Self {
            cap,
            h,
            hx: h * text.width_scale / 100.0,
            stretch: 1.0 + text.spacing / 100.0,
        }
    }

    /// From character `k`'s pen to the next one's, mm.
    fn advance(&self, glyphs: &FontGlyphs, k: usize) -> f64 {
        glyphs.glyphs[k].advance * self.stretch * self.hx
    }

    /// From one baseline to the next: the text's own, the font's own
    /// spacing, or with `cap_height` the ascender and descender without a
    /// line gap.
    fn line_spacing(&self, text: &SketchText, glyphs: &FontGlyphs) -> f64 {
        if text.line_spacing > 0.0 {
            text.line_spacing
        } else if self.cap {
            (glyphs.ascender - glyphs.descender) * self.h
        } else {
            glyphs.line_spacing * self.h
        }
    }

    /// One row's top and bottom above its baseline: the capitals' top and
    /// the baseline with `cap_height`, else the ascender and the descender
    /// (a path text's one row, mitcad#5231, and a block's first and last
    /// line).
    fn row(&self, text: &SketchText, glyphs: &FontGlyphs) -> (f64, f64) {
        if self.cap {
            (text.height, 0.0)
        } else {
            (glyphs.ascender * self.h, glyphs.descender * self.h)
        }
    }

    /// The top and the bottom of a block of `lines` above its first
    /// baseline, for the vertical alignment: its first row's top (with
    /// `ink_top` the first line's highest outline point) and its last
    /// row's bottom.
    fn block(&self, text: &SketchText, glyphs: &FontGlyphs, lines: &[Vec<usize>]) -> (f64, f64) {
        let (row_top, row_bottom) = self.row(text, glyphs);
        let ink_top = || -> Option<f64> {
            lines
                .first()?
                .iter()
                .flat_map(|&k| glyphs.glyphs[k].contours.iter().flatten())
                .map(|points| highest(points))
                .reduce(f64::max)
                .map(|top| top * self.h)
        };
        let top = text.ink_top.then(ink_top).flatten().unwrap_or(row_top);
        let last_baseline = -self.line_spacing(text, glyphs) * lines.len().saturating_sub(1) as f64;
        (top, last_baseline + row_bottom)
    }

    /// How wide a line counts where it is fitted to a frame (the wrap, Fit
    /// to Frame). A text whose lines align by their outlines (`cap_height`
    /// without `pen_align`) fits a line to the frame by its outlines,
    /// which may overrun the frame by [`FRAME_OVERRUN`] of the em
    /// (mitcad#3554: the `.f3d` file keeps "8 mm", outlines 6.69 mm and
    /// advances 6.99 mm wide, on one line in a frame 6.65 mm wide, and "or
    /// not to", outlines 25.14 mm wide, in one of 25 mm). Otherwise by the
    /// characters' advances.
    fn fitted_width(&self, text: &SketchText, glyphs: &FontGlyphs, part: &[usize]) -> f64 {
        let advance = |k: usize| self.advance(glyphs, k);
        if self.cap && !text.pen_align {
            ink_extent(part, glyphs, &advance, self.hx)
                .map_or(0.0, |(l, r)| r - l - FRAME_OVERRUN * self.h)
        } else {
            part.iter().map(|k| advance(*k)).sum::<f64>()
        }
    }
}

/// The inside of a text's frame (mitcad#5708): the frame less its margin on
/// all four sides, its corner, its x and y directions and its size.
struct Inner {
    origin: P2,
    u: P2,
    v: P2,
    size: (f64, f64),
}

/// The inside of the frame of a text in a frame ([`Inner`]); None for a
/// text without one. Refused when the frame has no size or its margin
/// leaves no room.
fn inner_frame(
    text: &SketchText,
    points: &BTreeMap<EntityUid, P2>,
) -> Result<Option<Inner>, String> {
    if text.frame.is_empty() {
        return Ok(None);
    }
    let what = format!("t{}", text.id.0);
    let corner = |i: usize| {
        let p = text
            .frame
            .get(i)
            .ok_or_else(|| format!("{what}: a frame has three corner points"))?;
        points
            .get(p)
            .copied()
            .ok_or_else(|| format!("{what}: the frame point p{} is gone", p.0))
    };
    let (o, a, b) = (corner(0)?, corner(1)?, corner(2)?);
    let (w, hh) = (dist(o, a), dist(o, b));
    if w <= 0.0 || hh <= 0.0 {
        return Err(format!("{what}: the frame has no size"));
    }
    let (u, v) = (unit(sub(a, o)), unit(sub(b, o)));
    let m = text.frame_margin;
    let size = (w - 2.0 * m, hh - 2.0 * m);
    if size.0 <= 0.0 || size.1 <= 0.0 {
        return Err(crate::said(
            "the frame margin leaves no room for the text in its frame",
            format!("{what}: a margin of {m} mm in a frame of {w} × {hh} mm"),
        ));
    }
    Ok(Some(Inner {
        origin: add(o, add(scale(u, m), scale(v, m))),
        u,
        v,
        size: (size.0, size.1),
    }))
}

/// A text's lines of character indices in the order they are seen: its
/// line breaks', and with `wrap` in a frame `width` wide ([`wrap_line`]),
/// the wrap's.
fn text_lines(
    text: &SketchText,
    glyphs: &FontGlyphs,
    chars: &[char],
    em: &Em,
    width: Option<f64>,
) -> Vec<Vec<usize>> {
    let mut lines: Vec<Vec<usize>> = vec![Vec::new()];
    for (k, c) in chars.iter().enumerate() {
        if *c == '\n' {
            lines.push(Vec::new());
        } else {
            lines.last_mut().expect("a line").push(k);
        }
    }
    if text.wrap
        && let Some(limit) = width
    {
        let fits = |part: &[usize]| em.fitted_width(text, glyphs, part);
        lines = lines
            .iter()
            .flat_map(|line| wrap_line(line, chars, &fits, limit))
            .collect();
    }
    // Each line's characters in the order they are seen (mitcad#473): a
    // right-to-left run reads from right to left.
    visual_lines(&text.text, &lines)
}

/// A text at `factor` of its height and line spacing (Fit to Frame).
fn shrunk(text: &SketchText, factor: f64) -> SketchText {
    let mut t = text.clone();
    t.height *= factor;
    t.line_spacing *= factor;
    t
}

/// Fit to Frame (mitcad#5708): the part of its height a text in a frame
/// with `fit_frame` is laid out at so that it fits the inside of its frame
/// ([`Inner`]): its block no taller and its lines no wider (as the wrap
/// measures them) than that. None where it fits at its own height, or
/// does not fit to a frame. The largest such part, to 2^-48: smaller text
/// wraps into fewer or as many lines, each narrower.
fn fit_factor(
    text: &SketchText,
    glyphs: &FontGlyphs,
    chars: &[char],
    inner: Option<&Inner>,
) -> Result<Option<f64>, String> {
    let Some(inner) = inner.filter(|_| text.fit_frame && text.path.is_none()) else {
        return Ok(None);
    };
    let (bw, bh) = inner.size;
    let fits = |factor: f64| -> bool {
        let t = shrunk(text, factor);
        let em = Em::of(&t, glyphs);
        let lines = text_lines(&t, glyphs, chars, &em, Some(bw));
        let (top, bottom) = em.block(&t, glyphs, &lines);
        top - bottom <= bh + 1e-9
            && lines
                .iter()
                .all(|line| em.fitted_width(&t, glyphs, line) <= bw + 1e-9)
    };
    if fits(1.0) {
        return Ok(None);
    }
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..48 {
        let mid = 0.5 * (lo + hi);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if lo <= 0.0 {
        return Err(crate::said(
            "the text does not fit its frame at any height",
            format!("t{}: nothing fits the frame", text.id.0),
        ));
    }
    Ok(Some(lo))
}

/// Where each character of a text goes ([`layout`]): its placement, the
/// number of lines the text was laid out in, and the height it was laid
/// out at where Fit to Frame made it smaller (mitcad#5708).
fn placements(
    text: &SketchText,
    glyphs: &FontGlyphs,
    points: &BTreeMap<EntityUid, P2>,
    curves: &BTreeMap<EntityUid, Curve2>,
) -> Result<Placed, String> {
    let what = format!("t{}", text.id.0);
    let chars: Vec<char> = text.text.chars().collect();
    if glyphs.glyphs.len() != chars.len() {
        return Err(format!(
            "{what}: the font gave no glyph for some characters"
        ));
    }
    // The inside of its frame (less its margin, mitcad#5708); a text on a
    // path has none.
    let inner = if text.path.is_none() {
        inner_frame(text, points)?
    } else {
        None
    };
    // Smaller where Fit to Frame needs it (mitcad#5708).
    let fitted = fit_factor(text, glyphs, &chars, inner.as_ref())?;
    let smaller;
    let text = match fitted {
        Some(factor) => {
            smaller = shrunk(text, factor);
            &smaller
        }
        None => text,
    };
    let em = Em::of(text, glyphs);
    let (cap, h, hx) = (em.cap, em.h, em.hx);
    let advance = |k: usize| em.advance(glyphs, k);
    let width = |line: &[usize]| line.iter().map(|k| advance(*k)).sum::<f64>();
    let lines = text_lines(text, glyphs, &chars, &em, inner.as_ref().map(|i| i.size.0));
    let line_count = lines.len();
    let spacing = em.line_spacing(text, glyphs);
    let (row_top, row_bottom) = em.row(text, glyphs);
    // Where each character's pen starts and how its outline maps into the
    // sketch: a point p of the glyph (em units) goes to `place(k, p)`.
    let mut placements: Vec<(usize, Placement)> = Vec::new();
    if let Some(path) = &text.path {
        let curve = curves
            .get(&path.curve)
            .cloned()
            .ok_or_else(|| format!("{what}: the path c{} has no geometry", path.curve.0))?;
        let closed = curve.is_closed();
        // A whole circle runs from where it starts (its `start_angle`,
        // mitcad#1177), all the way round.
        let curve = match curve {
            Curve2::Circle {
                center,
                radius,
                start,
            } if start != 0.0 => Curve2::Arc {
                center,
                radius,
                start,
                end: start + std::f64::consts::TAU,
            },
            other => other,
        };
        let table = ArcLength::new(&curve);
        let total = table.total();
        let order: Vec<usize> = lines.iter().flatten().copied().collect();
        let w = width(&order);
        let scale_fit = if path.fit && w > 0.0 { total / w } else { 1.0 };
        let start = if path.fit {
            0.0
        } else {
            match text.align {
                TextAlign::Left => 0.0,
                TextAlign::Center => (total - w) / 2.0,
                TextAlign::Right => total - w,
            }
        };
        // The flips act in the path's own frame (mitcad#1946): Flip
        // Horizontal mirrors along the path about the middle of the text
        // block, Flip Vertical across the path (an offset d becomes -d, so
        // the baseline or the hanging top stays on the path and the text
        // moves to its other side); both turn the text half round about the
        // block's middle point on the path, reading from the other end.
        let middle = start + w * scale_fit / 2.0;
        let along = if text.flip_x { -1.0 } else { 1.0 };
        let across = if text.flip_y { -1.0 } else { 1.0 };
        // Which height of the one row the text lays out is on the path
        // (mitcad#5231): its baseline (above the path), its top (hanging
        // from the capitals' top when `height` is theirs, mitcad#1177, else
        // from the ascender; never `ink_top`, so that imported texts stay
        // where they were), the middle between its top and its bottom, or
        // its bottom (the baseline with `cap_height`, else the descender).
        // A flip across the path mirrors the row about the path, so a
        // middle text stays centered on it.
        let lift = match path.on_curve() {
            TextVAlign::Baseline => 0.0,
            TextVAlign::Top => -row_top,
            TextVAlign::Middle => -(row_top + row_bottom) / 2.0,
            TextVAlign::Bottom => -row_bottom,
        };
        let mut x = 0.0;
        for k in order {
            let a = advance(k);
            let mut s = start + (x + a / 2.0) * scale_fit;
            if text.flip_x {
                s = 2.0 * middle - s;
            }
            if closed && total > 0.0 {
                s = s.rem_euclid(total);
            }
            let [p, d1, _] = curve.eval(table.param(s.clamp(0.0, total)));
            let t = unit(d1);
            let n = perp(t);
            // A point of the glyph in the path's frame at the glyph's
            // middle: along the path from it, and off the path.
            placements.push((
                k,
                Box::new(move |g: P2| {
                    let along_path = along * (g[0] * hx - a / 2.0);
                    let off_path = across * (g[1] * h + lift);
                    add(p, add(scale(t, along_path), scale(n, off_path)))
                }),
            ));
            x += a;
        }
    } else {
        // The block of lines in its own axes: x along the baseline, y up,
        // the first baseline at y = 0. In a frame, the frame's inside less
        // its margin (mitcad#5708).
        let (origin, u, v, box_size) = match &inner {
            None => {
                let (s, c) = text.angle.sin_cos();
                (text.at, [c, s], [-s, c], None)
            }
            Some(inner) => (inner.origin, inner.u, inner.v, Some(inner.size)),
        };
        // The block's extent for the vertical alignment: the font's
        // ascender down to its descender, or the capitals' top down to the
        // last baseline.
        // With `ink_top`, the first line's highest outline point instead.
        let (block_top, block_bottom) = em.block(text, glyphs, &lines);
        // The first baseline's height above the origin.
        let first = match (box_size, text.valign) {
            (None, TextVAlign::Baseline) => 0.0,
            (None, TextVAlign::Top) => -block_top,
            (None, TextVAlign::Bottom) => -block_bottom,
            (None, TextVAlign::Middle) => -(block_top + block_bottom) / 2.0,
            (Some((_, hh)), TextVAlign::Baseline | TextVAlign::Top) => hh - block_top,
            (Some(_), TextVAlign::Bottom) => -block_bottom,
            (Some((_, hh)), TextVAlign::Middle) => hh / 2.0 - (block_top + block_bottom) / 2.0,
        };
        // The extent of a line along its baseline: its pen advance, or
        // with `cap_height` (and not `pen_align`) the extent of its
        // outlines (the first and the last character with an outline).
        let extent = |line: &[usize]| -> (f64, f64) {
            if !cap || text.pen_align {
                return (0.0, width(line));
            }
            ink_extent(line, glyphs, &advance, hx).unwrap_or((0.0, width(line)))
        };
        let line_start = |(l, r): (f64, f64)| match (box_size, text.align) {
            (_, TextAlign::Left) => -l,
            (None, TextAlign::Center) => -(l + r) / 2.0,
            (None, TextAlign::Right) => -r,
            (Some((bw, _)), TextAlign::Center) => bw / 2.0 - (l + r) / 2.0,
            (Some((bw, _)), TextAlign::Right) => bw - r,
        };
        let extents: Vec<(f64, f64)> = lines.iter().map(|l| extent(l)).collect();
        // Where each line's pen starts. Several lines in a frame that align
        // by their outlines (`cap_height` without `pen_align`, the `.f3d`
        // import) align with each other by their advances, and the block
        // by the outlines of its lines that fit the frame's width
        // ([`block_starts`], mitcad#3554); otherwise each line by its own
        // extent.
        let starts: Vec<f64> = match box_size {
            Some((bw, _)) if cap && !text.pen_align && lines.len() > 1 => {
                block_starts(&lines, text.align, bw, &|line| width(line), &|line| {
                    ink_extent(line, glyphs, &advance, hx)
                })
            }
            _ => extents.iter().map(|e| line_start(*e)).collect(),
        };
        // Extents of the block for flips.
        let left = extents
            .iter()
            .zip(&starts)
            .map(|(e, s)| s + e.0)
            .fold(f64::INFINITY, f64::min);
        let right = extents
            .iter()
            .zip(&starts)
            .map(|(e, s)| s + e.1)
            .fold(f64::NEG_INFINITY, f64::max);
        let (x_mid, y_mid) = (
            (left + right) / 2.0,
            first + (block_top + block_bottom) / 2.0,
        );
        let (flip_x, flip_y) = (text.flip_x, text.flip_y);
        for (i, line) in lines.iter().enumerate() {
            let baseline = first - spacing * i as f64;
            let mut x = starts[i];
            for &k in line {
                let pen = [x, baseline];
                placements.push((
                    k,
                    Box::new(move |g: P2| {
                        let mut q = [pen[0] + g[0] * hx, pen[1] + g[1] * h];
                        if flip_x {
                            q[0] = 2.0 * x_mid - q[0];
                        }
                        if flip_y {
                            q[1] = 2.0 * y_mid - q[1];
                        }
                        add(origin, add(scale(u, q[0]), scale(v, q[1])))
                    }),
                ));
                x += advance(k);
            }
        }
    }
    Ok((placements, line_count, fitted.map(|_| text.height)))
}

/// The contours of a text's characters where [`placements`] put them.
fn placed_outline(
    text: &SketchText,
    glyphs: &FontGlyphs,
    chars: &[char],
    placements: Vec<(usize, Placement)>,
    line_count: usize,
) -> Result<TextOutline, String> {
    let mut contours = Vec::new();
    let mut dropped = Vec::new();
    // The contours as the font gives them, kept when a glyph's strokes
    // were merged (mitcad#3465).
    let mut unmerged: Vec<PlacedContour> = Vec::new();
    let mut merged_any = false;
    for (k, place) in placements {
        let mut glyph_contours: Vec<PlacedContour> = Vec::new();
        for (j, contour) in glyphs.glyphs[k].contours.iter().enumerate() {
            let placed: Vec<Vec<P2>> = contour
                .iter()
                .map(|points| points.iter().map(|p| place(*p)).collect())
                .collect();
            let parts: Option<Vec<Curve2>> = placed.iter().map(|points| piece(points)).collect();
            if let Some(parts) = parts
                && composite(&parts).is_some()
            {
                glyph_contours.push(PlacedContour {
                    id: CurveId::Glyph {
                        text: text.id,
                        glyph: k as u32,
                        contour: j as u32,
                    },
                    parts,
                    edges: Vec::new(),
                    stroke: false,
                });
                continue;
            }
            // A contour that bounds no profile is told, not dropped
            // silently (mitcad#1993); one without points has nothing to
            // tell.
            let mut points = placed.iter().flatten();
            let Some(first) = points.next() else {
                continue;
            };
            let (low, high) = points.fold((*first, *first), |(low, high), p| {
                (
                    [low[0].min(p[0]), low[1].min(p[1])],
                    [high[0].max(p[0]), high[1].max(p[1])],
                )
            });
            dropped.push(DroppedContour {
                character: chars[k],
                glyph: k as u32,
                contour: j as u32,
                low,
                high,
            });
        }
        // Overlapping strokes of the glyph merged into the outline of the
        // area the font fills (mitcad#3465, `text_overlap`).
        let count = u32::try_from(glyphs.glyphs[k].contours.len()).unwrap_or(u32::MAX);
        // A single-line font's strokes enclose no area: the merging would
        // leave nothing of them.
        let strokes: Vec<Option<Vec<Vec<Curve2>>>> = glyph_contours
            .iter()
            .map(|c| strokes_of(&c.parts))
            .collect();
        if strokes.iter().any(Option::is_some) {
            merged_any = true;
            let (mut own, mut lines) = (Vec::new(), Vec::new());
            for (contour, runs) in glyph_contours.iter().zip(strokes) {
                match runs {
                    Some(runs) => lines.push((contour, runs)),
                    None => own.push(contour.clone()),
                }
            }
            let own = super::text_overlap::merge(&own, count).unwrap_or(own);
            // The first run keeps its contour's name, the others are named
            // after every contour of the glyph.
            let mut next = own
                .iter()
                .filter_map(|c| super::text_overlap::contour_index(&c.id))
                .map(|j| j.saturating_add(1))
                .fold(count, u32::max);
            contours.extend(own);
            for (contour, runs) in lines {
                for (r, parts) in runs.into_iter().enumerate() {
                    let id = if r == 0 {
                        contour.id.clone()
                    } else {
                        next = next.saturating_add(1);
                        super::text_overlap::renumbered(&contour.id, next - 1)
                    };
                    contours.push(PlacedContour {
                        id,
                        parts,
                        edges: Vec::new(),
                        stroke: true,
                    });
                }
            }
        } else {
            match super::text_overlap::merge(&glyph_contours, count) {
                Some(merged) => {
                    merged_any = true;
                    contours.extend(merged);
                }
                None => contours.extend(glyph_contours.iter().cloned()),
            }
        }
        unmerged.extend(glyph_contours);
    }
    Ok(TextOutline {
        id: text.id,
        family: glyphs.family.clone(),
        fallback: glyphs.fallback,
        stored: false,
        contours,
        dropped,
        lines: line_count,
        unmerged: merged_any.then_some(unmerged),
        fitted: None,
        characters: chars.to_vec(),
        height: text.height,
    })
}

/// Checks a text's placement, frame and path against the sketch.
pub fn check(text: &SketchText, index: &EntityIndex<'_>) -> Result<(), String> {
    let what = format!("text t{}", text.id.0);
    if text.text.is_empty() {
        return Err(format!("{what}: the text is empty"));
    }
    if !(text.height.is_finite() && text.height > 0.0)
        || !text.at.iter().all(|v| v.is_finite())
        || !text.angle.is_finite()
        || !(text.spacing.is_finite() && text.spacing > -100.0)
    {
        return Err(format!("{what}: invalid placement"));
    }
    // Width Scale and Frame Margin (mitcad#5708).
    if !(text.width_scale.is_finite() && text.width_scale > 0.0) {
        return Err(crate::said(
            "the width scale of a text must be more than 0 %",
            format!("{what}: width scale {} percent", text.width_scale),
        ));
    }
    if !(text.frame_margin.is_finite() && text.frame_margin >= 0.0) {
        return Err(crate::said(
            "the frame margin of a text cannot be negative",
            format!("{what}: frame margin {} mm", text.frame_margin),
        ));
    }
    if text.code.is_some() && (!text.frame.is_empty() || text.path.is_some()) {
        return Err(format!(
            "{what}: a code is placed by its corner, not in a frame or along a path"
        ));
    }
    if !text.frame.is_empty() {
        if text.frame.len() != 3 {
            return Err(format!("{what}: a frame has three corner points"));
        }
        if text.path.is_some() {
            return Err(format!(
                "{what}: a text is in a frame or on a path, not both"
            ));
        }
        for p in &text.frame {
            if !index.get(*p).is_some_and(|e| e.is_point()) {
                return Err(format!("{what}: the frame point p{} does not exist", p.0));
            }
        }
    }
    if let Some(stored) = &text.glyphs {
        let finite = |v: f64| v.is_finite();
        let pieces_ok = stored.glyphs.iter().all(|g| {
            finite(g.advance)
                && g.contours.iter().flatten().all(|piece| {
                    (2..=4).contains(&piece.len()) && piece.iter().flatten().all(|v| finite(*v))
                })
        });
        if !pieces_ok {
            return Err(format!(
                "{what}: its stored glyphs are not finite Bézier pieces of two to four points"
            ));
        }
        // Each contour's edges, where given, take its pieces one or more at
        // a time (mitcad#2930).
        let edges_ok = stored.glyphs.iter().all(|g| {
            g.edges.is_empty()
                || (g.edges.len() == g.contours.len()
                    && g.edges.iter().zip(&g.contours).all(|(e, c)| {
                        e.is_empty()
                            || (e.iter().all(|&n| n > 0) && e.iter().sum::<usize>() == c.len())
                    }))
        });
        if !edges_ok {
            return Err(format!(
                "{what}: its stored glyphs' edges do not take each contour's pieces"
            ));
        }
    }
    if let Some(path) = &text.path {
        match index.get(path.curve) {
            Some(e) if !e.is_point() => {}
            _ => {
                return Err(format!("{what}: the path c{} does not exist", path.curve.0));
            }
        }
    }
    Ok(())
}

/// The anchor and angle a text in a frame has now (its corner and its
/// x side's direction), kept in the definition for display.
pub fn frame_anchor(text: &SketchText, points: &BTreeMap<EntityUid, P2>) -> Option<(P2, f64)> {
    if text.frame.len() != 3 {
        return None;
    }
    let (o, a) = (points.get(&text.frame[0])?, points.get(&text.frame[1])?);
    let d = sub(*a, *o);
    Some((*o, d[1].atan2(d[0])))
}

impl SketchEdit<'_> {
    /// The frame of a new text: three existing points `["p3", "p4", "p6"]`
    /// (corner, x corner, y corner), or `{"corner": [x, y], "diagonal":
    /// [x, y]}`, which draws the frame as a construction rectangle along
    /// `angle` (a text box) and returns its corners.
    pub fn text_frame(&mut self, frame: &Value, angle: f64) -> Result<Vec<EntityUid>, String> {
        if let Value::Array(items) = frame {
            let points = items
                .iter()
                .map(|v| match v {
                    Value::String(s) => super::point_serde::parse(s).map_err(|e| e.to_string()),
                    _ => Err("a frame is three points like \"p3\"".to_owned()),
                })
                .collect::<Result<Vec<_>, _>>()?;
            if points.len() != 3 {
                return Err("a frame is three points: corner, x corner, y corner".to_owned());
            }
            for p in &points {
                self.at(*p)?;
            }
            return Ok(points);
        }
        let corner: P2 = serde_json::from_value(frame["corner"].clone())
            .map_err(|_| "a frame needs \"corner\" [x, y]".to_owned())?;
        let diagonal: P2 = serde_json::from_value(frame["diagonal"].clone())
            .map_err(|_| "a frame needs \"diagonal\" [x, y]".to_owned())?;
        let (s, c) = angle.sin_cos();
        let (u, v) = ([c, s], [-s, c]);
        let d = sub(diagonal, corner);
        let (dx, dy) = (dot(d, u), dot(d, v));
        let o = add(corner, add(scale(u, dx.min(0.0)), scale(v, dy.min(0.0))));
        let (w, h) = (dx.abs(), dy.abs());
        if w <= 0.0 || h <= 0.0 {
            return Err("the text frame has no area".to_owned());
        }
        let mode = if angle == 0.0 {
            RectangleMode::TwoPoint {
                a: PointInput::At(o),
                b: PointInput::At(add(o, [w, h])),
            }
        } else {
            let b = add(o, scale(u, w));
            RectangleMode::ThreePoint {
                a: PointInput::At(o),
                b: PointInput::At(b),
                c: add(b, scale(v, h)),
            }
        };
        let lines = self.rectangle(mode, true)?;
        let ends = |edit: &Self, l: EntityUid| match edit.def.entity(l).map(|e| &e.kind) {
            Some(EntityKind::Line { start, end, .. }) => Ok((*start, *end)),
            _ => Err("the frame's lines are missing".to_owned()),
        };
        let (p0, p1) = ends(self, lines[0])?;
        let (p3, _) = ends(self, lines[3])?;
        Ok(vec![p0, p1, p3])
    }

    /// The corner and x direction of a frame now.
    pub fn frame_corner(&self, frame: &[EntityUid]) -> Option<(P2, f64)> {
        let (o, a) = (
            self.at(*frame.first()?).ok()?,
            self.at(*frame.get(1)?).ok()?,
        );
        let d = sub(a, o);
        Some((o, d[1].atan2(d[0])))
    }

    /// Lets the frames of texts turn (mitcad#5708): a frame among whose
    /// sides one of `lines` is (an angle dimension's lines) and whose
    /// rectangle the Horizontal and Vertical constraints hold (the Text
    /// tool's frame) keeps its corners square by Perpendicular constraints
    /// instead, so that the dimension turns the frame and its text with it.
    /// Returns whether a frame was changed.
    pub fn free_text_frame_turn(&mut self, lines: &[EntityUid]) -> bool {
        let frames: Vec<Vec<EntityUid>> = self
            .def
            .texts
            .iter()
            .filter(|t| t.frame.len() == 3)
            .map(|t| t.frame.clone())
            .collect();
        let mut changed = false;
        for frame in frames {
            let sides: Vec<EntityUid> = self
                .frame_rectangle(&frame)
                .into_iter()
                .filter_map(|r| match r {
                    super::Ref::Curve(c) => Some(c),
                    _ => None,
                })
                .collect();
            if sides.len() != 4 || !lines.iter().any(|l| sides.contains(l)) {
                continue;
            }
            let held: Vec<super::ConstraintUid> = self
                .def
                .constraints
                .iter()
                .filter(|c| match c.kind {
                    super::ConstraintKind::Horizontal { line }
                    | super::ConstraintKind::Vertical { line } => sides.contains(&line),
                    _ => false,
                })
                .map(|c| c.id)
                .collect();
            if held.is_empty() {
                continue;
            }
            // The sides in order round the rectangle, each sharing a corner
            // with the one before it.
            let ends = |edit: &Self, l: EntityUid| match edit.def.entity(l).map(|e| &e.kind) {
                Some(EntityKind::Line { start, end, .. }) => Some([*start, *end]),
                _ => None,
            };
            let mut order = vec![sides[0]];
            while order.len() < 4 {
                let last = *order.last().expect("a side");
                let Some(last_ends) = ends(self, last) else {
                    break;
                };
                let next = sides.iter().copied().find(|s| {
                    !order.contains(s)
                        && ends(self, *s).is_some_and(|e| e.iter().any(|p| last_ends.contains(p)))
                });
                match next {
                    Some(s) => order.push(s),
                    None => break,
                }
            }
            if order.len() != 4 {
                continue;
            }
            self.def.constraints.retain(|c| !held.contains(&c.id));
            // Square corners: three sides each perpendicular to the next
            // (the fourth corner follows).
            for pair in order.windows(2) {
                self.add_constraint(super::ConstraintKind::perpendicular(pair[0], pair[1]));
            }
            changed = true;
        }
        changed
    }
}

/// The contours that bound a letter's material rather than a counter:
/// those inside an even number of the text's other contours (an outer
/// contour, or an island inside a counter).
pub fn letter_contours(outline: &TextOutline) -> std::collections::BTreeSet<CurveId> {
    // Each contour with a point of it off its ends (the middle of its first
    // piece): contours that touch at a corner (a QR code's modules,
    // mitcad#473) do not count each other there.
    let polygons: Vec<(CurveId, Vec<P2>, P2)> = outline
        .contours
        .iter()
        .filter(|c| !c.stroke)
        .filter_map(|c| {
            let curve = composite(&c.parts)?;
            let (lo, hi) = curve.domain();
            Some((c.id.clone(), curve.sample(lo, hi), curve.point(lo + 0.5)))
        })
        .collect();
    polygons
        .iter()
        .filter(|(id, _, probe)| {
            let probe = *probe;
            let depth = polygons
                .iter()
                .filter(|(other, polygon, _)| {
                    other != id && super::geometry::polygon_contains(polygon, probe)
                })
                .count();
            depth % 2 == 0
        })
        .map(|(id, _, _)| id.clone())
        .collect()
}
