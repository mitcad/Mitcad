// SPDX-License-Identifier: MIT
//! Sheets as one PDF document, a page per sheet: vector lines in
//! millimetres (the pages' user space scaled from points), texts in the
//! standard Helvetica font with WinAnsi encoding, uncompressed content; a
//! title block's PNG and JPEG images as image objects shared by the pages
//! (mitcad#1625, [`super::pdf_image`]), an SVG image as vector paths with
//! its colours and opacities (mitcad#1627, [`super::svg_image`]), an image
//! that cannot be read as its outline; a shaded view's faces as triangle
//! mesh shadings in their bodies' colours (mitcad#2660, [`super::shade`]).
//!
//! The places filled in by hand (an inspection table's blank cells and its
//! sign-off row, mitcad#6963) are form fields over their cells
//! ([`super::pdf_form`]); a document without any has no form.
//!
//! Hangul, kana and CJK ideographs (mitcad#4011; [`super::sheet::is_wide`])
//! are written in an East Asian font of Adobe's character collections,
//! Korean, Japanese or Simplified Chinese, through its predefined Unicode
//! CMap, not embedded: the PDF reader shows them in its own font of that
//! collection, every glyph one em wide as [`super::sheet::text_width`]
//! measures them. A text's Latin letters stay in Helvetica, so a mixed
//! text ("M10 볼트") switches fonts between its runs. A document title
//! beyond Latin-1 is written in UTF-16.
//!
//! A sheet's 2D drafting as plotted (mitcad#4749, [`super::plot`]) is drawn
//! over its items by [`write_plotted`]: each space's pen groups in their
//! colors and line weights, a model space viewport's clipped to its
//! window, on the paper its plot settings name; a hatch's gradient as a
//! mesh shading clipped to its area (mitcad#5034, [`super::plot_gradient`]).
//!
//! A bold or italic text (a table's styled header, mitcad#5247) is written
//! in Helvetica's standard faces Helvetica-Bold (`/F5`), Helvetica-Oblique
//! (`/F6`) and Helvetica-BoldOblique (`/F7`), named by the pages only when
//! a text uses them; a bold text's East Asian letters are filled and
//! outlined (their fonts have no bold face every reader has), its italic
//! ones stay upright.

use std::f64::consts::{FRAC_PI_2, TAU};
use std::fmt::Write as _;

use super::P2;
use super::pdf_form;
use super::pdf_image::{self, PdfImage};
use super::plot::{PlotLayer, SheetPlot, dot_width, group_rgb, group_width};
use super::plot_gradient::Paint;
use super::plot_image;
use super::shade::{self, Gradient};
use super::sheet::{
    Anchor, Item, LineWidths, Pen, Sheet, TextFace, font_size, is_wide, text_width, text_width_in,
};
use super::svg_image::{self, Cap, Join, Segment, Shape, Subpath, SvgImage};
use super::template::ImageKind;
use super::trim_number;
use mitcad_model::appearance::ImageData;
use mitcad_model::drawing::annotate_def::AnnotationColor;

/// What a PDF holds of an image.
enum Form {
    /// An image object (PNG, JPEG; a plotted BMP, GIF or TIFF, mitcad#5318).
    Raster(PdfImage),
    /// Vector paths (SVG, mitcad#1627).
    Vector(SvgImage),
    /// Its outline: a file that cannot be read.
    Outline,
}

/// The images of a document: each file once, by its base64, with its PDF
/// form.
type Images = Vec<(ImageData, Form)>;

/// The index of an image in `images`, added when it is not there.
fn image_index(images: &mut Images, data: &ImageData, kind: ImageKind) -> usize {
    if let Some(i) = images.iter().position(|(d, _)| d == data) {
        return i;
    }
    let form = match mitcad_model::library::decode_base64(data.base64()) {
        Err(_) => Form::Outline,
        Ok(bytes) => match kind {
            ImageKind::Svg => svg_image::read(&bytes).map_or(Form::Outline, Form::Vector),
            ImageKind::Png | ImageKind::Jpeg => {
                pdf_image::of(&bytes, kind).map_or(Form::Outline, Form::Raster)
            }
        },
    };
    images.push((data.clone(), form));
    images.len() - 1
}

/// A path of subpaths (the operator that paints or clips it follows).
fn subpaths_path(content: &mut String, subpaths: &[Subpath]) {
    for s in subpaths {
        let _ = writeln!(content, "{} {} m", n(s.start[0]), n(s.start[1]));
        for segment in &s.segments {
            match segment {
                Segment::Line(p) => {
                    let _ = writeln!(content, "{} {} l", n(p[0]), n(p[1]));
                }
                Segment::Cubic(a, b, c) => {
                    let _ = writeln!(
                        content,
                        "{} {} {} {} {} {} c",
                        n(a[0]),
                        n(a[1]),
                        n(b[0]),
                        n(b[1]),
                        n(c[0]),
                        n(c[1])
                    );
                }
            }
        }
        if s.closed {
            let _ = writeln!(content, "h");
        }
    }
}

/// The graphics state of an opacity below one: `/Gf<thousandths>` for
/// fills, `/Gs<thousandths>` for strokes, which the page's resources
/// define ([`opacity_states`]).
fn set_opacity(content: &mut String, prefix: &str, alpha: f64) {
    let thousandths = (alpha * 1000.0).round().clamp(0.0, 1000.0) as u32;
    if thousandths < 1000 {
        let _ = writeln!(content, "/{prefix}{thousandths} gs");
    }
}

/// A title block's SVG image as vector paths (mitcad#1627), each shape in a
/// graphics state of its own (its clip paths, colours, opacities and
/// stroke), so that the sheet's pens and colours are kept around it.
fn vector_image(content: &mut String, shapes: &[Shape]) {
    for shape in shapes {
        // Clipped to nothing: not drawn.
        if shape.clips.iter().any(|c| c.subpaths.is_empty()) {
            continue;
        }
        let _ = writeln!(content, "q");
        for clip in &shape.clips {
            subpaths_path(content, &clip.subpaths);
            let _ = writeln!(content, "{} n", if clip.even_odd { "W*" } else { "W" });
        }
        let fill_op = shape.fill.map(|fill| {
            let [r, g, b] = fill.colour.rgb;
            let _ = writeln!(content, "{} {} {} rg", n(r), n(g), n(b));
            set_opacity(content, "Gf", fill.colour.alpha);
            if fill.even_odd { "f*" } else { "f" }
        });
        if let Some(stroke) = &shape.stroke {
            let [r, g, b] = stroke.colour.rgb;
            let dashes: Vec<String> = stroke.dashes.iter().map(|d| n(*d)).collect();
            let _ = writeln!(
                content,
                "{} {} {} RG {} w {} J {} j {} M [{}] {} d",
                n(r),
                n(g),
                n(b),
                n(stroke.width),
                match stroke.cap {
                    Cap::Butt => 0,
                    Cap::Round => 1,
                    Cap::Square => 2,
                },
                match stroke.join {
                    Join::Miter => 0,
                    Join::Round => 1,
                    Join::Bevel => 2,
                },
                n(stroke.miter_limit.max(1.0)),
                dashes.join(" "),
                n(stroke.dash_offset)
            );
            set_opacity(content, "Gs", stroke.colour.alpha);
        }
        match (fill_op, shape.stroke.is_some()) {
            (Some(fill), true) if shape.stroke_first => {
                subpaths_path(content, &shape.subpaths);
                let _ = writeln!(content, "S");
                subpaths_path(content, &shape.subpaths);
                let _ = writeln!(content, "{fill}");
            }
            (Some(fill), true) => {
                subpaths_path(content, &shape.subpaths);
                let _ = writeln!(content, "{}", if fill == "f*" { "B*" } else { "B" });
            }
            (Some(fill), false) => {
                subpaths_path(content, &shape.subpaths);
                let _ = writeln!(content, "{fill}");
            }
            (None, true) => {
                subpaths_path(content, &shape.subpaths);
                let _ = writeln!(content, "S");
            }
            (None, false) => {}
        }
        let _ = writeln!(content, "Q");
    }
}

/// The graphics states of opacity a page's content uses ([`set_opacity`]),
/// each once, as entries of its `/ExtGState`.
fn opacity_states(content: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in content.split(|b| *b == b'\n') {
        let Some(name) = line
            .strip_suffix(b" gs")
            .and_then(|l| l.strip_prefix(b"/"))
            .and_then(|l| std::str::from_utf8(l).ok())
        else {
            continue;
        };
        let (key, value) = if let Some(v) = name.strip_prefix("Gf") {
            ("ca", v)
        } else if let Some(v) = name.strip_prefix("Gs") {
            ("CA", v)
        } else {
            continue;
        };
        let Ok(thousandths) = value.parse::<u32>() else {
            continue;
        };
        let entry = format!(
            "/{name} << /{key} {} >>",
            n(f64::from(thousandths) / 1000.0)
        );
        if !out.contains(&entry) {
            out.push(entry);
        }
    }
    out
}

/// Points per millimetre.
pub(crate) const PT: f64 = 72.0 / 25.4;

pub(crate) fn n(v: f64) -> String {
    trim_number(v, 4)
}

/// The byte of a character that WinAnsi encoding has outside Latin-1: the
/// dashes, the curly quotes, the ellipsis, the euro and the like.
fn win_ansi(c: char) -> Option<u8> {
    const FROM_80: [Option<char>; 32] = [
        Some('€'),
        None,
        Some('‚'),
        Some('ƒ'),
        Some('„'),
        Some('…'),
        Some('†'),
        Some('‡'),
        Some('ˆ'),
        Some('‰'),
        Some('Š'),
        Some('‹'),
        Some('Œ'),
        None,
        Some('Ž'),
        None,
        None,
        Some('‘'),
        Some('’'),
        Some('“'),
        Some('”'),
        Some('•'),
        Some('–'),
        Some('—'),
        Some('˜'),
        Some('™'),
        Some('š'),
        Some('›'),
        Some('œ'),
        None,
        Some('ž'),
        Some('Ÿ'),
    ];
    let at = FROM_80.iter().position(|known| *known == Some(c))?;
    Some(0x80 + at as u8)
}

/// A text as a PDF string in WinAnsi encoding: Latin-1 letters as they are,
/// the encoding's own dashes and quotes by their bytes, what it lacks as
/// '?'.
fn pdf_string(text: &str) -> Vec<u8> {
    let mut out = vec![b'('];
    for c in text.chars() {
        let byte = match c {
            '(' | ')' | '\\' => {
                out.push(b'\\');
                c as u8
            }
            ' '..='~' => c as u8,
            '\u{a0}'..='\u{ff}' => c as u32 as u8,
            _ => win_ansi(c).unwrap_or(b'?'),
        };
        out.push(byte);
    }
    out.push(b')');
    out
}

/// A document's text string (its title): as [`pdf_string`] when Latin-1
/// holds it, otherwise UTF-16BE after its byte order mark, in hex
/// (mitcad#4011: a design named in Hangul).
pub(crate) fn pdf_text_string(text: &str) -> Vec<u8> {
    if text
        .chars()
        .all(|c| matches!(c, ' '..='~' | '\u{a0}'..='\u{ff}'))
    {
        return pdf_string(text);
    }
    let mut out = String::from("<FEFF");
    for unit in text.encode_utf16() {
        let _ = write!(out, "{unit:04X}");
    }
    out.push('>');
    out.into_bytes()
}

/// An East Asian font of the PDF (mitcad#4011): one of Adobe's character
/// collections with its predefined Unicode (UCS-2) CMap and a font name
/// PDF readers with Asian font support know. Not embedded: the reader takes
/// its own font of the collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EastAsian {
    Korean,
    Japanese,
    Chinese,
}

impl EastAsian {
    const ALL: [Self; 3] = [Self::Korean, Self::Japanese, Self::Chinese];

    fn index(self) -> usize {
        match self {
            Self::Korean => 0,
            Self::Japanese => 1,
            Self::Chinese => 2,
        }
    }

    /// Its name among a page's font resources (Helvetica is `/F1`).
    fn resource(self) -> &'static str {
        match self {
            Self::Korean => "/F2",
            Self::Japanese => "/F3",
            Self::Chinese => "/F4",
        }
    }

    /// The font, its CMap, its collection and the collection's supplement.
    fn font(self) -> (&'static str, &'static str, &'static str, u32) {
        match self {
            Self::Korean => ("HYGoThic-Medium", "UniKS-UCS2-H", "Korea1", 1),
            Self::Japanese => ("HeiseiKakuGo-W5", "UniJIS-UCS2-H", "Japan1", 2),
            Self::Chinese => ("STSong-Light", "UniGB-UCS2-H", "GB1", 2),
        }
    }

    /// The font a text's full-width characters are written in: Korean when
    /// it has Hangul, else Japanese when it has kana, else Simplified
    /// Chinese when it has other full-width characters (ideographs alone
    /// tell no language); None for a text without them.
    fn of(text: &str) -> Option<Self> {
        let mut wide = false;
        let mut kana = false;
        for c in text.chars() {
            match c as u32 {
                0x1100..=0x115F | 0x3131..=0x318E | 0xAC00..=0xD7A3 => return Some(Self::Korean),
                0x3041..=0x30FF | 0x31F0..=0x31FF => kana = true,
                _ => wide |= is_wide(c),
            }
        }
        if kana {
            Some(Self::Japanese)
        } else if wide {
            Some(Self::Chinese)
        } else {
            None
        }
    }

    /// Its three objects from `first` on: the Type 0 font, its CIDFont
    /// (every glyph one em wide) and the CIDFont's descriptor.
    fn objects(self, first: usize) -> [Vec<u8>; 3] {
        let (name, cmap, ordering, supplement) = self.font();
        [
            format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /{cmap} /DescendantFonts [{} 0 R] >>",
                first + 1
            )
            .into_bytes(),
            format!(
                "<< /Type /Font /Subtype /CIDFontType0 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering ({ordering}) /Supplement {supplement} >> /FontDescriptor {} 0 R /DW 1000 >>",
                first + 2
            )
            .into_bytes(),
            format!(
                "<< /Type /FontDescriptor /FontName /{name} /Flags 4 /FontBBox [-200 -200 1200 1000] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 720 /StemV 80 >>"
            )
            .into_bytes(),
        ]
    }
}

/// A text as the runs it is shown in, each with its font (None:
/// Helvetica) and its PDF string: the full-width characters in `east`'s
/// font as UCS-2 in hex, the rest as [`pdf_string`] writes them. One
/// Helvetica run for a text without full-width characters (an empty text
/// too).
fn text_runs(text: &str, east: Option<EastAsian>) -> Vec<(Option<EastAsian>, Vec<u8>)> {
    let mut runs: Vec<(Option<EastAsian>, String)> = Vec::new();
    for c in text.chars() {
        let font = east.filter(|_| is_wide(c));
        match runs.last_mut() {
            Some((last, run)) if *last == font => run.push(c),
            _ => runs.push((font, c.to_string())),
        }
    }
    if runs.is_empty() {
        runs.push((None, String::new()));
    }
    runs.into_iter()
        .map(|(font, run)| {
            let bytes = match font {
                None => pdf_string(&run),
                Some(_) => {
                    let mut hex = String::from("<");
                    for c in run.chars() {
                        // Full-width characters are all in the BMP.
                        let _ = write!(hex, "{:04X}", c as u32);
                    }
                    hex.push('>');
                    hex.into_bytes()
                }
            };
            (font, bytes)
        })
        .collect()
}

/// Helvetica's other standard faces (mitcad#5247: a table's bold or italic
/// headers), each a font resource of its own beside `/F1` and after the
/// East Asian fonts' names: their index among a page's fonts (after the
/// three East Asian ones), their resource and their base font.
const LATIN_FACES: [(usize, &str, &str); 3] = [
    (3, "/F5", "Helvetica-Bold"),
    (4, "/F6", "Helvetica-Oblique"),
    (5, "/F7", "Helvetica-BoldOblique"),
];

/// The Latin font of a text's face (mitcad#5247): `/F1` Helvetica for the
/// regular one, else its entry of [`LATIN_FACES`].
fn latin_face(face: TextFace) -> Option<(usize, &'static str, &'static str)> {
    match (face.bold, face.italic) {
        (false, false) => None,
        (true, false) => Some(LATIN_FACES[0]),
        (false, true) => Some(LATIN_FACES[1]),
        (true, true) => Some(LATIN_FACES[2]),
    }
}

/// The width of the outline that thickens a bold text's East Asian letters
/// (mitcad#5247: their fonts have no bold face the reader is sure to have),
/// per em.
const EAST_ASIAN_BOLD: f64 = 0.03;

/// A pen's width (by the sheet's Line Widths, mitcad#4683) and dashes, when
/// it is not the one in use.
fn set_pen(content: &mut String, pen: Pen, current: &mut Option<Pen>, widths: &LineWidths) {
    if *current == Some(pen) {
        return;
    }
    let dashes: Vec<String> = pen.dashes().iter().map(|d| n(*d)).collect();
    let _ = writeln!(
        content,
        "{} w [{}] 0 d",
        n(pen.width_in(widths)),
        dashes.join(" ")
    );
    *current = Some(pen);
}

/// A pen's width and its dashes and gaps `scale` times as long
/// (mitcad#6007: a title block line's Pattern Scale), always set: the next
/// pen is set again whatever it is.
fn set_scaled_pen(
    content: &mut String,
    pen: Pen,
    scale: f64,
    current: &mut Option<Pen>,
    widths: &LineWidths,
) {
    let dashes: Vec<String> = pen.dashes_scaled(scale).iter().map(|d| n(*d)).collect();
    let _ = writeln!(
        content,
        "{} w [{}] 0 d",
        n(pen.width_in(widths)),
        dashes.join(" ")
    );
    *current = None;
}

/// Cubic Bézier pieces of an arc, at most a quarter turn each.
fn arc_path(content: &mut String, center: P2, radius: f64, start: f64, end: f64) {
    let sweep = end - start;
    let pieces = (sweep / FRAC_PI_2).ceil().max(1.0) as usize;
    let step = sweep / pieces as f64;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |a: f64| [center[0] + radius * a.cos(), center[1] + radius * a.sin()];
    let p0 = at(start);
    let _ = writeln!(content, "{} {} m", n(p0[0]), n(p0[1]));
    for i in 0..pieces {
        let a0 = start + step * i as f64;
        let a1 = a0 + step;
        let (p0, p3) = (at(a0), at(a1));
        let p1 = [p0[0] - k * radius * a0.sin(), p0[1] + k * radius * a0.cos()];
        let p2 = [p3[0] + k * radius * a1.sin(), p3[1] - k * radius * a1.cos()];
        let _ = writeln!(
            content,
            "{} {} {} {} {} {} c",
            n(p1[0]),
            n(p1[1]),
            n(p2[0]),
            n(p2[1]),
            n(p3[0]),
            n(p3[1])
        );
    }
}

/// A run of a shaded view's faces (mitcad#2660) as one triangle mesh
/// shading (type 4, PDF 1.3): each polygon (convex) fanned into
/// triangles, each corner in the colour its gradient gives it there, which
/// is exact, the gradients being linear; the viewer interpolates the tones
/// across each triangle and paints the triangles one after another, so
/// that the faces show neither steps nor seams between them. Its
/// dictionary's entries and its stream; None for no triangle.
fn mesh_shading(faces: &[(&[P2], &Gradient)]) -> Option<(String, Vec<u8>)> {
    let mut corners: Vec<(P2, [u8; 3])> = Vec::new();
    for (points, paint) in faces {
        if points.len() < 3 {
            continue;
        }
        for i in 1..points.len() - 1 {
            for p in [points[0], points[i], points[i + 1]] {
                corners.push((p, shade::bytes(paint.at(p))));
            }
        }
    }
    if corners.is_empty() {
        return None;
    }
    // The coordinates' range in whole millimetres, so that the dictionary
    // writes it exactly as the stream's numbers are scaled by it.
    let range = |k: usize| {
        let low = corners.iter().map(|c| c.0[k]).fold(f64::INFINITY, f64::min);
        let high = corners
            .iter()
            .map(|c| c.0[k])
            .fold(f64::NEG_INFINITY, f64::max);
        (low.floor() - 1.0, high.ceil() + 1.0)
    };
    let (x0, x1) = range(0);
    let (y0, y1) = range(1);
    let scaled = |v: f64, low: f64, high: f64| -> u32 {
        (((v - low) / (high - low)).clamp(0.0, 1.0) * f64::from(u32::MAX)).round() as u32
    };
    let mut stream = Vec::with_capacity(corners.len() * 12);
    for (p, rgb) in &corners {
        // Flag 0: each triangle on its own.
        stream.push(0u8);
        stream.extend_from_slice(&scaled(p[0], x0, x1).to_be_bytes());
        stream.extend_from_slice(&scaled(p[1], y0, y1).to_be_bytes());
        stream.extend_from_slice(rgb);
    }
    let entries = format!(
        "/ShadingType 4 /ColorSpace /DeviceRGB /BitsPerCoordinate 32 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [{} {} {} {} 0 1 0 1 0 1]",
        n(x0),
        n(x1),
        n(y0),
        n(y1)
    );
    Some((entries, stream))
}

/// The shaded faces gathered since the last item of another kind, painted
/// as one mesh shading `/Sh<index in shadings>` ([`mesh_shading`]).
fn paint_shades(
    run: &mut Vec<(&[P2], &Gradient)>,
    text: &mut String,
    shadings: &mut Vec<(String, Vec<u8>)>,
) {
    if run.is_empty() {
        return;
    }
    if let Some(shading) = mesh_shading(run) {
        let _ = writeln!(text, "/Sh{} sh", shadings.len());
        shadings.push(shading);
    }
    run.clear();
}

/// Sets the stroke and the fill ink (mitcad#3188, mitcad#5680): an
/// annotation's color, or the sheet's black (None).
fn set_ink(text: &mut String, color: Option<AnnotationColor>) {
    match color {
        Some(color) => {
            let [r, g, b] = color.rgb();
            let _ = write!(
                text,
                "{r} {g} {b} RG {r} {g} {b} rg",
                r = n(r),
                g = n(g),
                b = n(b)
            );
        }
        None => text.push_str("0 G 0 g"),
    }
}

/// The page's content stream; its images are `/Im<index in images>`, its
/// shaded faces' meshes `/Sh<index in shadings>`.
/// A page's content stream; `fonts` notes the East Asian fonts its texts
/// use (by [`EastAsian::index`]) and Helvetica's other faces (by their
/// index in [`LATIN_FACES`], mitcad#5247). The tests'; the writer's is
/// [`content_plotted`].
#[cfg(test)]
fn content(
    sheet: &Sheet,
    images: &mut Images,
    shadings: &mut Vec<(String, Vec<u8>)>,
    fonts: &mut [bool; 6],
) -> Vec<u8> {
    content_plotted(sheet, None, images, shadings, fonts)
}

/// A page's content: the sheet, and its drafting as plotted over it on its
/// plot's paper (mitcad#4749).
fn content_plotted(
    sheet: &Sheet,
    plot: Option<&SheetPlot>,
    images: &mut Images,
    shadings: &mut Vec<(String, Vec<u8>)>,
    fonts: &mut [bool; 6],
) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut text = String::new();
    let _ = writeln!(text, "{k} 0 0 {k} 0 0 cm", k = n(PT));
    // A plot's paper (mitcad#4749): the sheet turned, scaled and centered
    // on it.
    if let Some(page) = plot.and_then(|p| p.page.as_ref()) {
        let [a, b, c, d, e, f] = page.transform;
        let _ = writeln!(
            text,
            "{} {} {} {} {} {} cm",
            n(a),
            n(b),
            n(c),
            n(d),
            n(e),
            n(f)
        );
    }
    let _ = writeln!(text, "1 J 1 j 0 G 0 g");
    let mut pen = None;
    let mut run: Vec<(&[P2], &Gradient)> = Vec::new();
    // The ink the lines, fills and texts are in now: black, or an
    // annotation's own color (mitcad#3188) for its group's.
    let mut ink: Option<AnnotationColor> = None;
    for group in &sheet.groups {
        if group.color != ink {
            paint_shades(&mut run, &mut text, shadings);
            set_ink(&mut text, group.color);
            text.push('\n');
            ink = group.color;
        }
        // Its texts in an ink of their own (mitcad#5680): each one set in
        // a state of its own, the group's ink back after it.
        let own_text_ink = (group.text_color != group.color).then_some(group.text_color);
        for (index, item) in group.items.iter().enumerate() {
            if !matches!(item, Item::Shade { .. }) {
                paint_shades(&mut run, &mut text, shadings);
            }
            match item {
                Item::Line { pen: p, a, b } => {
                    let scale = group.dash_scale(index);
                    if scale == 1.0 {
                        set_pen(&mut text, *p, &mut pen, &sheet.widths);
                    } else {
                        set_scaled_pen(&mut text, *p, scale, &mut pen, &sheet.widths);
                    }
                    let _ = writeln!(
                        text,
                        "{} {} m {} {} l S",
                        n(a[0]),
                        n(a[1]),
                        n(b[0]),
                        n(b[1])
                    );
                }
                Item::Arc {
                    pen: p,
                    center,
                    radius,
                    start,
                    end,
                } => {
                    set_pen(&mut text, *p, &mut pen, &sheet.widths);
                    arc_path(&mut text, *center, *radius, *start, *end);
                    let closed = end - start >= TAU - 1e-9;
                    let _ = writeln!(text, "{}", if closed { "s" } else { "S" });
                }
                Item::Polyline {
                    pen: p,
                    points,
                    closed,
                } => {
                    if points.len() < 2 {
                        continue;
                    }
                    set_pen(&mut text, *p, &mut pen, &sheet.widths);
                    let _ = write!(text, "{} {} m", n(points[0][0]), n(points[0][1]));
                    for q in &points[1..] {
                        let _ = write!(text, " {} {} l", n(q[0]), n(q[1]));
                    }
                    let _ = writeln!(text, " {}", if *closed { "s" } else { "S" });
                }
                Item::Fill { points } => {
                    if points.len() < 3 {
                        continue;
                    }
                    let _ = write!(text, "{} {} m", n(points[0][0]), n(points[0][1]));
                    for q in &points[1..] {
                        let _ = write!(text, " {} {} l", n(q[0]), n(q[1]));
                    }
                    let _ = writeln!(text, " h f");
                }
                Item::Shade { points, paint } => {
                    // Painted with its neighbours as one mesh (mitcad#2660).
                    run.push((points.as_slice(), paint));
                }
                Item::Image {
                    at,
                    size,
                    kind,
                    data,
                } => {
                    let i = image_index(images, data, *kind);
                    match &images[i].1 {
                        Form::Raster(_) => {
                            // The image's unit square onto its box.
                            let _ = writeln!(
                                text,
                                "q {} 0 0 {} {} {} cm /Im{i} Do Q",
                                n(size[0]),
                                n(size[1]),
                                n(at[0]),
                                n(at[1])
                            );
                        }
                        Form::Vector(svg) => vector_image(&mut text, &svg.placed(*at, *size)),
                        Form::Outline => {
                            // A file that cannot be read: its outline.
                            set_pen(&mut text, Pen::Thin, &mut pen, &sheet.widths);
                            let _ = writeln!(
                                text,
                                "{} {} {} {} re S",
                                n(at[0]),
                                n(at[1]),
                                n(size[0]),
                                n(size[1])
                            );
                        }
                    }
                }
                Item::Text {
                    at,
                    height,
                    angle,
                    anchor,
                    text: value,
                    face,
                } => {
                    // Its face's width (mitcad#5247: a bold header is
                    // wider) and Helvetica's face of it for its Latin runs.
                    let width = text_width_in(value, *height, *face);
                    let shift = match anchor {
                        Anchor::Start => 0.0,
                        Anchor::Middle => width / 2.0,
                        Anchor::End => width,
                    };
                    let latin = match latin_face(*face) {
                        Some((index, resource, _)) => {
                            fonts[index] = true;
                            resource
                        }
                        None => "/F1",
                    };
                    let (c, s) = (angle.cos(), angle.sin());
                    let x = at[0] - shift * c;
                    let y = at[1] - shift * s;
                    let em = font_size(*height);
                    let size = n(em);
                    let east = EastAsian::of(value);
                    // A bold text's East Asian runs filled and outlined
                    // (mitcad#5247), in a state of its own so that the
                    // pens' width and dashes stay.
                    let thicken = face.bold && east.is_some();
                    if let Some(text_ink) = own_text_ink {
                        text.push_str("q ");
                        set_ink(&mut text, text_ink);
                        text.push(' ');
                    }
                    if thicken {
                        let _ = write!(text, "q {} w [] 0 d ", n(em * EAST_ASIAN_BOLD));
                    }
                    let _ = write!(
                        text,
                        "BT {latin} {size} Tf {} {} {} {} {} {} Tm ",
                        n(c),
                        n(s),
                        n(-s),
                        n(c),
                        n(x),
                        n(y)
                    );
                    // Its runs, a font switch before each run in another
                    // font than the last (mitcad#4011).
                    let mut current: Option<EastAsian> = None;
                    for (i, (font, run)) in text_runs(value, east).into_iter().enumerate() {
                        if i > 0 {
                            text.push(' ');
                        }
                        if font != current {
                            let name = font.map_or(latin, EastAsian::resource);
                            let _ = write!(text, "{name} {size} Tf ");
                            if let Some(east) = font {
                                fonts[east.index()] = true;
                            }
                            if thicken {
                                text.push_str(if font.is_some() { "2 Tr " } else { "0 Tr " });
                            }
                            current = font;
                        }
                        out.extend_from_slice(text.as_bytes());
                        text.clear();
                        out.extend_from_slice(&run);
                        text.push_str(" Tj");
                    }
                    text.push_str(" ET");
                    if thicken {
                        text.push_str(" Q");
                    }
                    if own_text_ink.is_some() {
                        text.push_str(" Q");
                    }
                    text.push('\n');
                }
            }
        }
        paint_shades(&mut run, &mut text, shadings);
    }
    if let Some(plot) = plot {
        plot_content(&mut out, &mut text, plot, fonts, shadings, images);
    }
    out.extend_from_slice(text.as_bytes());
    out
}

// --- A sheet's drafting as plotted (mitcad#4749) -------------------------------------

/// A flat ring or polyline of a space as a path on the sheet: moved to its
/// first point, lines to the others, closed when `close`.
fn plot_path(text: &mut String, layer: &PlotLayer, points: &[f64], close: bool) {
    for (i, [px, py]) in points.as_chunks::<2>().0.iter().enumerate() {
        let [x, y] = layer.place(*px, *py);
        let _ = writeln!(text, "{} {} {}", n(x), n(y), if i == 0 { "m" } else { "l" });
    }
    if close {
        let _ = writeln!(text, "h");
    }
}

/// A plotted text: Helvetica (East Asian runs in their font) stretched to
/// its width, turned, slanted and mirrored as the renderer laid it out.
fn plot_text(
    out: &mut Vec<u8>,
    text: &mut String,
    layer: &PlotLayer,
    run: &mitcad_model::drafting::TextRun,
    fonts: &mut [bool; 6],
) {
    let height = run.height * layer.scale;
    if !(height.is_finite() && height > 0.0) || run.text.is_empty() {
        return;
    }
    let natural = text_width(&run.text, height);
    let width = run.width * layer.scale;
    let stretch = if natural > 0.0 && width > 0.0 {
        width / natural
    } else {
        1.0
    };
    let (s, c) = (run.rotation + layer.turn.radians()).sin_cos();
    let slant = run.oblique.tan();
    let (mut a, mut b) = (stretch * c, stretch * s);
    let (mut cc, mut d) = (-s + slant * c, c + slant * s);
    if run.mirror & 2 != 0 {
        a = -a;
        b = -b;
    }
    if run.mirror & 4 != 0 {
        cc = -cc;
        d = -d;
    }
    let [x, y] = layer.place(run.at[0], run.at[1]);
    let size = n(font_size(height));
    let _ = write!(
        text,
        "BT /F1 {size} Tf {} {} {} {} {} {} Tm ",
        n(a),
        n(b),
        n(cc),
        n(d),
        n(x),
        n(y)
    );
    let mut current: Option<EastAsian> = None;
    for (i, (font, bytes)) in text_runs(&run.text, EastAsian::of(&run.text))
        .into_iter()
        .enumerate()
    {
        if i > 0 {
            text.push(' ');
        }
        if font != current {
            let name = font.map_or("/F1", EastAsian::resource);
            let _ = write!(text, "{name} {size} Tf ");
            if let Some(east) = font {
                fonts[east.index()] = true;
            }
            current = font;
        }
        out.extend_from_slice(text.as_bytes());
        text.clear();
        out.extend_from_slice(&bytes);
        text.push_str(" Tj");
    }
    text.push_str(" ET\n");
}

/// A sheet's drafting as plotted: each space's groups in its own graphics
/// state, its dash pattern solid, a viewport's clipped to its window, a
/// detail's to its circle; each group's wipeouts (white), fills, polylines'
/// widths, gradients ([`plot_gradient`]), lines, dots and texts in its color,
/// line weight and opacity.
fn plot_content(
    out: &mut Vec<u8>,
    text: &mut String,
    plot: &SheetPlot,
    fonts: &mut [bool; 6],
    shadings: &mut Vec<(String, Vec<u8>)>,
    images: &mut Images,
) {
    for layer in &plot.layers {
        let _ = writeln!(text, "q");
        if let Some((center, radius)) = layer.circle {
            arc_path(text, center, radius, 0.0, TAU);
            let _ = writeln!(text, "W n");
        } else if let Some([min, max]) = layer.clip {
            let _ = writeln!(
                text,
                "{} {} {} {} re W n",
                n(min[0]),
                n(min[1]),
                n(max[0] - min[0]),
                n(max[1] - min[1])
            );
        }
        // Solid, whatever pen the sheet's own items ended with (mitcad#7743:
        // the projection symbol's chain dashed the whole plot): the renderer
        // has cut its patterned lines into their dashes already.
        let _ = writeln!(text, "[] 0 d");
        for group in &layer.groups {
            let [r, g, b] = group_rgb(group);
            let (r, g, b) = (n(r), n(g), n(b));
            let _ = writeln!(text, "q {r} {g} {b} RG {r} {g} {b} rg");
            let _ = writeln!(text, "{} w", n(group_width(group)));
            if let Some(alpha) = group.alpha {
                let alpha = f64::from(alpha) / 255.0;
                set_opacity(text, "Gs", alpha);
                set_opacity(text, "Gf", alpha);
            }
            // Raster images under the group's lines (mitcad#5219).
            for paint in &group.images {
                plot_raster(text, layer, paint, images);
            }
            if !group.wipeouts.is_empty() {
                let _ = writeln!(text, "q 1 g");
                for ring in &group.wipeouts {
                    plot_path(text, layer, ring, true);
                    let _ = writeln!(text, "f");
                }
                let _ = writeln!(text, "Q");
            }
            for rings in &group.fills {
                for ring in rings {
                    plot_path(text, layer, ring, true);
                }
                let _ = writeln!(text, "f*");
            }
            // Polylines' widths by the nonzero rule (mitcad#6196).
            for rings in &group.bands {
                for ring in rings {
                    plot_path(text, layer, ring, true);
                }
                let _ = writeln!(text, "f");
            }
            for gradient in &group.gradients {
                if let Some(paint) = Paint::of(gradient, layer, group_rgb(group)) {
                    plot_gradient(text, layer, &gradient.rings, &paint, shadings);
                }
            }
            for line in &group.lines {
                if line.len() >= 4 {
                    plot_path(text, layer, line, false);
                    let _ = writeln!(text, "S");
                }
            }
            if !group.dots.is_empty() {
                let _ = writeln!(text, "q {} w", n(dot_width(group)));
                for [px, py] in group.dots.as_chunks::<2>().0 {
                    let [x, y] = layer.place(*px, *py);
                    let _ = writeln!(text, "{} {} m {} {} l S", n(x), n(y), n(x), n(y));
                }
                let _ = writeln!(text, "Q");
            }
            for run in &group.texts {
                // Within the clip boundaries of the clipped references it
                // is drawn through (mitcad#5215): each a clip path, an
                // inverted one's the page round its boundary (even-odd).
                let clipped = !run.clips.is_empty();
                if clipped {
                    let _ = writeln!(text, "q");
                    for clip in run.clips.iter().filter(|c| c.ring.len() >= 6) {
                        if clip.inverted {
                            let _ = writeln!(text, "-100000 -100000 200000 200000 re");
                        }
                        plot_path(text, layer, &clip.ring, true);
                        let _ = writeln!(text, "W* n");
                    }
                }
                plot_text(out, text, layer, run, fonts);
                if clipped {
                    let _ = writeln!(text, "Q");
                }
            }
            let _ = writeln!(text, "Q");
        }
        let _ = writeln!(text, "Q");
    }
}

/// The index in `images` of a plotted BMP, GIF or TIFF file (mitcad#5318),
/// decoded once and added when it is not there (its outline when it
/// cannot be decoded).
fn bitmap_index(images: &mut Images, data: &ImageData, bytes: &[u8], mime: &str) -> usize {
    if let Some(i) = images.iter().position(|(d, _)| d == data) {
        return i;
    }
    let form = pdf_image::of_bitmap(bytes, mime).map_or(Form::Outline, Form::Raster);
    images.push((data.clone(), form));
    images.len() - 1
}

/// A 2D drafting image plotted (mitcad#5219): a PNG, JPEG, BMP, GIF or
/// TIFF file (mitcad#5318) as an image object `/Im<index in images>`
/// drawn onto its parallelogram, over white unless transparent, clipped by
/// its boundary (inverted: outside it), faded and its brightness and
/// contrast as the image's `/Decode` (an image whose file is not there or
/// cannot be decoded: its frame alone, which the renderer drew).
fn plot_raster(
    text: &mut String,
    layer: &PlotLayer,
    paint: &mitcad_model::drafting::render::ImagePaint,
    images: &mut Images,
) {
    let Some(file) = plot_image::read(paint) else {
        return;
    };
    let data = ImageData::from_bytes(&file.bytes);
    let mut i = match file.mime {
        "image/png" => image_index(images, &data, ImageKind::Png),
        "image/jpeg" => image_index(images, &data, ImageKind::Jpeg),
        mime => bitmap_index(images, &data, &file.bytes, mime),
    };
    let Form::Raster(raster) = &images[i].1 else {
        return;
    };
    if let Some((slope, intercept)) = plot_image::tone_map(paint.brightness, paint.contrast) {
        // Each image object toned: the image's own, or a tiled image's
        // tiles' (mitcad#5349).
        let toned = raster
            .colour_entries()
            .iter()
            .all(|e| toned_entries(e, slope, intercept).is_some());
        if toned {
            let adjusted = raster.with_colour_entries(|e| {
                toned_entries(e, slope, intercept).unwrap_or_else(|| e.to_owned())
            });
            i = match images.iter().position(|(d, f)| {
                d == &data
                    && matches!(f, Form::Raster(p) if p.entries == adjusted.entries
                        && p.colour_entries() == adjusted.colour_entries())
            }) {
                Some(k) => k,
                None => {
                    images.push((data.clone(), Form::Raster(adjusted)));
                    images.len() - 1
                }
            };
        }
    }
    let _ = writeln!(text, "q");
    if paint.clip.len() >= 6 {
        if paint.inverted {
            plot_path(text, layer, &plot_image::outline(paint), true);
        }
        plot_path(text, layer, &paint.clip, true);
        let _ = writeln!(text, "W* n");
    }
    // A PDF underlay page's image within the page's clip (mitcad#5319).
    let page_rings: Vec<&Vec<f64>> = paint.page_clip.iter().filter(|r| r.len() >= 6).collect();
    if !page_rings.is_empty() {
        for ring in page_rings {
            plot_path(text, layer, ring, true);
        }
        let _ = writeln!(text, "W* n");
    }
    if !paint.transparent {
        let _ = writeln!(text, "q 1 g");
        plot_path(text, layer, &plot_image::outline(paint), true);
        let _ = writeln!(text, "f Q");
    }
    set_opacity(text, "Gf", 1.0 - f64::from(paint.fade.min(100)) / 100.0);
    let [at, right, up] = plot_image::corners(layer, paint);
    let _ = writeln!(
        text,
        "{} {} {} {} {} {} cm /Im{i} Do",
        n(right[0] - at[0]),
        n(right[1] - at[1]),
        n(up[0] - at[0]),
        n(up[1] - at[1]),
        n(at[0]),
        n(at[1])
    );
    let _ = writeln!(text, "Q");
}

/// An image object's entries with an image's brightness and contrast as
/// its `/Decode` (mitcad#5219): each grey or RGB tone `t` shown as
/// `t * slope + intercept`; each CMYK ink (mitcad#5349) so that its
/// lightness (one less the ink) is, its samples kept inverted when an
/// Adobe marker stores them so. None for other colours.
fn toned_entries(entries: &str, slope: f64, intercept: f64) -> Option<String> {
    let pair = |from: f64, to: f64| format!("{} {}", n(from), n(to));
    let (base, pair, components) = if entries.contains("/DeviceGray") {
        (entries.to_owned(), pair(intercept, intercept + slope), 1)
    } else if entries.contains("/DeviceRGB") {
        (entries.to_owned(), pair(intercept, intercept + slope), 3)
    } else if entries.contains("/DeviceCMYK") {
        // An ink c shown as 1 - ((1 - c) * slope + intercept).
        let (none, full) = (1.0 - slope - intercept, 1.0 - intercept);
        if entries.contains(pdf_image::CMYK_INVERTED) {
            let base = entries.replace(pdf_image::CMYK_INVERTED, "");
            (base, pair(full, none), 4)
        } else {
            (entries.to_owned(), pair(none, full), 4)
        }
    } else {
        return None;
    };
    Some(format!(
        "{base} /Decode [{}]",
        vec![pair; components].join(" ")
    ))
}

/// A hatch's gradient (mitcad#5034) as the Model tab paints it: a mesh
/// shading `/Sh<index in shadings>` ([`mesh_shading`]) clipped to its
/// rings (even-odd); one color (a monochrome plot's) a solid fill of them.
fn plot_gradient(
    text: &mut String,
    layer: &PlotLayer,
    rings: &[Vec<f64>],
    paint: &Paint,
    shadings: &mut Vec<(String, Vec<u8>)>,
) {
    if let Some(color) = paint.solid() {
        let [r, g, b] = color.map(n);
        let _ = writeln!(text, "q {r} {g} {b} rg");
        for ring in rings {
            plot_path(text, layer, ring, true);
        }
        let _ = writeln!(text, "f*");
        let _ = writeln!(text, "Q");
        return;
    }
    let mesh = paint.mesh();
    let faces: Vec<(&[P2], &Gradient)> = mesh.iter().map(|(p, g)| (p.as_slice(), g)).collect();
    let Some(shading) = mesh_shading(&faces) else {
        return;
    };
    let _ = writeln!(text, "q");
    for ring in rings {
        plot_path(text, layer, ring, true);
    }
    let _ = writeln!(text, "W* n");
    let _ = writeln!(text, "/Sh{} sh", shadings.len());
    let _ = writeln!(text, "Q");
    shadings.push(shading);
}

/// The sheets as a PDF document (version 1.4).
pub fn write(sheets: &[Sheet], title: &str) -> Vec<u8> {
    write_plotted(sheets, &[], title)
}

/// The sheets as a PDF document with their 2D drafting as plotted
/// (mitcad#4749): `plots[i]` drawn over `sheets[i]` on the paper its
/// settings name (a sheet without one, or past the end of `plots`, as
/// [`write`] draws it).
pub fn write_plotted(sheets: &[Sheet], plots: &[Option<SheetPlot>], title: &str) -> Vec<u8> {
    // Objects: 1 catalog, 2 pages, 3 font, 4 info, then a page and its
    // content per sheet.
    let mut objects: Vec<Vec<u8>> = Vec::new();
    // The form's fields (mitcad#6963): numbered once every other object is.
    let mut form = pdf_form::Form::of(sheets, plots);
    let pages = sheets.len();
    let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", 5 + 2 * i)).collect();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(
        format!(
            "<< /Type /Pages /Kids [{}] /Count {pages} >>",
            kids.join(" ")
        )
        .into_bytes(),
    );
    objects.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    );
    let mut info = b"<< /Producer (MitCad) /Title ".to_vec();
    info.extend_from_slice(&pdf_text_string(title));
    info.extend_from_slice(b" >>");
    objects.push(info);
    // The pages' contents first: they find the images (mitcad#1625).
    let mut images: Images = Vec::new();
    // The shaded faces' meshes (mitcad#2660), each page's range of them.
    let mut shadings: Vec<(String, Vec<u8>)> = Vec::new();
    let mut page_shadings: Vec<std::ops::Range<usize>> = Vec::with_capacity(pages);
    // The East Asian fonts the texts use (mitcad#4011), and Helvetica's
    // bold and oblique faces (mitcad#5247).
    let mut fonts = [false; 6];
    let contents: Vec<Vec<u8>> = sheets
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let first = shadings.len();
            let plot = plots.get(i).and_then(Option::as_ref);
            let page = content_plotted(s, plot, &mut images, &mut shadings, &mut fonts);
            page_shadings.push(first..shadings.len());
            page
        })
        .collect();
    // The images' objects after the pages': each image's number, its soft
    // mask's right after it, then a tiled image's tiles' (mitcad#5349).
    let first_image = 5 + 2 * pages;
    let mut numbers: Vec<Option<usize>> = Vec::new();
    let mut next = first_image;
    for (_, form) in &images {
        match form {
            Form::Raster(pdf) => {
                numbers.push(Some(next));
                next += 1 + usize::from(pdf.mask.is_some()) + pdf.tiles.len();
            }
            Form::Vector(_) | Form::Outline => numbers.push(None),
        }
    }
    // The shadings' objects after the images'.
    let first_shading = next;
    // The East Asian fonts' objects after the shadings', three each, and
    // the pages' font resources: Helvetica and those fonts (mitcad#4011).
    let first_font = first_shading + shadings.len();
    let used_fonts: Vec<EastAsian> = EastAsian::ALL
        .into_iter()
        .filter(|f| fonts[f.index()])
        .collect();
    let mut font_resources = String::from("/F1 3 0 R");
    for (k, font) in used_fonts.iter().enumerate() {
        let _ = write!(
            font_resources,
            " {} {} 0 R",
            font.resource(),
            first_font + 3 * k
        );
    }
    // Helvetica's other faces the texts use (mitcad#5247) after them, one
    // object each.
    let used_faces: Vec<(&str, &str)> = LATIN_FACES
        .iter()
        .filter(|(index, _, _)| fonts[*index])
        .map(|(_, resource, base)| (*resource, *base))
        .collect();
    let first_face = first_font + 3 * used_fonts.len();
    for (k, (resource, _)) in used_faces.iter().enumerate() {
        let _ = write!(font_resources, " {resource} {} 0 R", first_face + k);
    }
    // The form's objects (mitcad#6963) after every other.
    form.number_from(first_face + used_faces.len());
    if !form.is_empty() {
        objects[0] = format!(
            "<< /Type /Catalog /Pages 2 0 R /AcroForm {} >>",
            form.dictionary()
        )
        .into_bytes();
    }
    for (i, sheet) in sheets.iter().enumerate() {
        // The images this page draws.
        let used: Vec<String> = numbers
            .iter()
            .enumerate()
            .filter_map(|(k, number)| {
                let number = (*number)?;
                let name = format!("/Im{k} ");
                contents[i]
                    .windows(name.len())
                    .any(|w| w == name.as_bytes())
                    .then(|| format!("/Im{k} {number} 0 R"))
            })
            .collect();
        let x_objects = if used.is_empty() {
            String::new()
        } else {
            format!(" /XObject << {} >>", used.join(" "))
        };
        // The opacities of its SVG images' paths (mitcad#1627).
        let opacities = opacity_states(&contents[i]);
        let states = if opacities.is_empty() {
            String::new()
        } else {
            format!(" /ExtGState << {} >>", opacities.join(" "))
        };
        // Its shaded faces' meshes (mitcad#2660).
        let meshes = if page_shadings[i].is_empty() {
            String::new()
        } else {
            let entries: Vec<String> = page_shadings[i]
                .clone()
                .map(|k| format!("/Sh{k} {} 0 R", first_shading + k))
                .collect();
            format!(" /Shading << {} >>", entries.join(" "))
        };
        // A plot's paper (mitcad#4749), else the sheet's own size.
        let (width, height) = plots
            .get(i)
            .and_then(Option::as_ref)
            .and_then(|p| p.page.as_ref())
            .map_or((sheet.width, sheet.height), |p| (p.width, p.height));
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << {font_resources} >>{x_objects}{states}{meshes} >> /Contents {} 0 R{} >>",
                n(width * PT),
                n(height * PT),
                6 + 2 * i,
                form.annotations(i)
            )
            .into_bytes(),
        );
        let stream = &contents[i];
        let mut object = format!("<< /Length {} >>\nstream\n", stream.len()).into_bytes();
        object.extend_from_slice(stream);
        object.extend_from_slice(b"\nendstream");
        objects.push(object);
    }
    for (number, (_, form)) in numbers.iter().zip(&images) {
        let (Some(number), Form::Raster(pdf)) = (number, form) else {
            continue;
        };
        let stream_object = |entries: &str, stream: &[u8], mask: Option<usize>| {
            let mask = mask.map_or_else(String::new, |m| format!(" /SMask {m} 0 R"));
            let mut object =
                format!("<< {entries}{mask} /Length {} >>\nstream\n", stream.len()).into_bytes();
            object.extend_from_slice(stream);
            object.extend_from_slice(b"\nendstream");
            object
        };
        let mask_number = pdf.mask.as_ref().map(|_| number + 1);
        // A tiled image (mitcad#5349): a form naming its tiles' objects.
        let first_tile = number + 1 + usize::from(pdf.mask.is_some());
        let entries = if pdf.tiles.is_empty() {
            pdf.entries.clone()
        } else {
            let names: Vec<String> = (0..pdf.tiles.len())
                .map(|k| format!("/T{k} {} 0 R", first_tile + k))
                .collect();
            format!(
                "{} /Resources << /XObject << {} >> >>",
                pdf.entries,
                names.join(" ")
            )
        };
        objects.push(stream_object(&entries, &pdf.stream, mask_number));
        if let Some((entries, stream)) = &pdf.mask {
            objects.push(stream_object(entries, stream, None));
        }
        for (entries, stream) in &pdf.tiles {
            objects.push(stream_object(entries, stream, None));
        }
    }
    debug_assert_eq!(objects.len() + 1, first_shading);
    for (entries, stream) in &shadings {
        let mut object = format!("<< {entries} /Length {} >>\nstream\n", stream.len()).into_bytes();
        object.extend_from_slice(stream);
        object.extend_from_slice(b"\nendstream");
        objects.push(object);
    }
    debug_assert_eq!(objects.len() + 1, first_font);
    for (k, font) in used_fonts.iter().enumerate() {
        objects.extend(font.objects(first_font + 3 * k));
    }
    debug_assert_eq!(objects.len() + 1, first_face);
    for (_, base) in &used_faces {
        objects.push(
            format!(
                "<< /Type /Font /Subtype /Type1 /BaseFont /{base} /Encoding /WinAnsiEncoding >>"
            )
            .into_bytes(),
        );
    }
    objects.extend(form.objects());
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        let _ = writeln!(table, "{offset:010} 00000 n ");
    }
    let _ = write!(
        table,
        "trailer\n<< /Size {} /Root 1 0 R /Info 4 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    out.extend_from_slice(table.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_shapes_are_paths_with_their_paint_and_opacity() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10">
            <rect width="20" height="10" fill="#ff0000" fill-opacity="0.5" stroke="#0000ff" stroke-width="2"/>
            <clipPath id="c"><rect width="10" height="10"/></clipPath>
            <path d="M0 0 C5 10 15 10 20 0" fill="none" stroke="#000000" clip-path="url(#c)"
                  stroke-linecap="round" stroke-dasharray="2 1"/>
        </svg>"##;
        let image = svg_image::read(svg).unwrap();
        let mut content = String::new();
        // 1 mm per unit, the image's top left at (0, 10).
        vector_image(&mut content, &image.placed([0.0, 0.0], [20.0, 10.0]));
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines[0], "q");
        assert_eq!(lines[1], "1 0 0 rg");
        assert_eq!(lines[2], "/Gf500 gs");
        assert_eq!(lines[3], "0 0 1 RG 2 w 0 J 0 j 4 M [] 0 d");
        assert_eq!(lines[4], "0 10 m");
        assert!(lines.contains(&"B"), "{content}");
        // The curve clipped, its stroke round and dashed.
        assert!(lines.contains(&"W n"), "{content}");
        assert!(
            lines.contains(&"0 0 0 RG 1 w 1 J 0 j 4 M [2 1] 0 d"),
            "{content}"
        );
        assert!(lines.contains(&"5 0 15 0 20 10 c"), "{content}");
        assert_eq!(lines.iter().filter(|l| **l == "Q").count(), 2);
        assert_eq!(
            opacity_states(content.as_bytes()),
            vec!["/Gf500 << /ca 0.5 >>".to_owned()]
        );
    }

    #[test]
    fn shaded_faces_are_one_smooth_mesh_in_their_colours() {
        use crate::sheet::Group;
        // A square lit from dark red on its left to light red on its right,
        // and a blue triangle of one colour, then a line (mitcad#2660).
        let red = Gradient {
            from: [10.0, 0.0],
            to: [20.0, 0.0],
            colors: [[0.4, 0.0, 0.0], [0.8, 0.0, 0.0]],
        };
        let blue = Gradient::solid([0.0, 0.0, 1.0]);
        let mut group = Group::new("view");
        group.items = vec![
            Item::Shade {
                points: vec![[10.0, 10.0], [20.0, 10.0], [20.0, 20.0], [10.0, 20.0]],
                paint: red,
            },
            Item::Shade {
                points: vec![[30.0, 10.0], [40.0, 10.0], [35.0, 20.0]],
                paint: blue,
            },
            Item::Line {
                pen: Pen::Thick,
                a: [0.0, 0.0],
                b: [5.0, 0.0],
            },
        ];
        let sheet = Sheet {
            width: 100.0,
            height: 50.0,
            title: "Shaded".to_owned(),
            groups: vec![group],
            widths: Default::default(),
        };
        let mut images = Images::new();
        let mut shadings = Vec::new();
        let page = String::from_utf8(content(&sheet, &mut images, &mut shadings, &mut [false; 6]))
            .unwrap();
        // One mesh, painted before the line.
        assert_eq!(shadings.len(), 1);
        let sh = page.find("/Sh0 sh").unwrap_or_else(|| panic!("{page}"));
        assert!(sh < page.find(" l S").unwrap(), "{page}");
        let (entries, stream) = &shadings[0];
        assert!(
            entries.starts_with("/ShadingType 4 /ColorSpace /DeviceRGB"),
            "{entries}"
        );
        assert!(
            entries.contains("/Decode [9 41 9 21 0 1 0 1 0 1]"),
            "{entries}"
        );
        // The square as two triangles and the blue one: nine corners of a
        // flag, two coordinates and three colour bytes each.
        assert_eq!(stream.len(), 9 * 12);
        let corner = |i: usize| {
            let c = &stream[i * 12..(i + 1) * 12];
            let x = u32::from_be_bytes([c[1], c[2], c[3], c[4]]);
            let y = u32::from_be_bytes([c[5], c[6], c[7], c[8]]);
            let at = |v: u32, low: f64, high: f64| {
                low + f64::from(v) / f64::from(u32::MAX) * (high - low)
            };
            ([at(x, 9.0, 41.0), at(y, 9.0, 21.0)], [c[9], c[10], c[11]])
        };
        let (p, rgb) = corner(0);
        assert!(
            (p[0] - 10.0).abs() < 1e-6 && (p[1] - 10.0).abs() < 1e-6,
            "{p:?}"
        );
        assert_eq!(rgb, [102, 0, 0]);
        let (p, rgb) = corner(1);
        assert!((p[0] - 20.0).abs() < 1e-6, "{p:?}");
        assert_eq!(rgb, [204, 0, 0]);
        for i in 6..9 {
            assert_eq!(corner(i).1, [0, 0, 255]);
        }
        // The page names the mesh among its resources, the document holds it.
        let pdf = String::from_utf8_lossy(&write(&[sheet], "Shaded")).into_owned();
        assert!(pdf.contains("/Shading << /Sh0 7 0 R >>"), "{pdf}");
        assert!(pdf.contains("7 0 obj\n<< /ShadingType 4"), "{pdf}");
    }

    /// A sheet of one group with these texts, 3.5 mm tall.
    fn text_sheet(texts: &[&str]) -> Sheet {
        use crate::sheet::Group;
        let mut group = Group::new("title-block");
        for (i, value) in texts.iter().enumerate() {
            group.text(
                [10.0, 10.0 + 10.0 * i as f64],
                3.5,
                0.0,
                Anchor::Start,
                *value,
            );
        }
        Sheet {
            width: 297.0,
            height: 210.0,
            title: "Sheet1".to_owned(),
            groups: vec![group],
            widths: Default::default(),
        }
    }

    #[test]
    fn latin_texts_are_written_as_before_in_helvetica_alone() {
        let size = n(font_size(3.5));
        let mut fonts = [false; 6];
        let page = content(
            &text_sheet(&["Ø10 H7 (2×)", "Größe"]),
            &mut Images::new(),
            &mut Vec::new(),
            &mut fonts,
        );
        let page = String::from_utf8_lossy(&page).into_owned();
        assert!(
            page.contains(&format!(
                "BT /F1 {size} Tf 1 0 0 1 10 10 Tm (\u{fffd}10 H7 \\(2\u{fffd}\\)) Tj ET\n"
            )),
            "{page}"
        );
        assert_eq!(fonts, [false; 6]);
        let pdf = String::from_utf8_lossy(&write(&[text_sheet(&["Part"])], "Part")).into_owned();
        assert!(pdf.contains("/Font << /F1 3 0 R >>"), "{pdf}");
        assert!(!pdf.contains("/Type0"), "{pdf}");
        assert!(pdf.contains("/Title (Part)"), "{pdf}");
    }

    #[test]
    fn hangul_is_written_in_the_korean_font_and_latin_in_helvetica() {
        // A mixed text (mitcad#4011): "M10 볼트" is a Latin run, then the
        // two syllables as UCS-2 in the Korean font.
        let size = n(font_size(3.5));
        let mut fonts = [false; 6];
        let page = content(
            &text_sheet(&["M10 볼트", "도면"]),
            &mut Images::new(),
            &mut Vec::new(),
            &mut fonts,
        );
        let page = String::from_utf8(page).unwrap();
        assert!(
            page.contains(&format!(
                "BT /F1 {size} Tf 1 0 0 1 10 10 Tm (M10 ) Tj /F2 {size} Tf <BCFCD2B8> Tj ET\n"
            )),
            "{page}"
        );
        // A text of Hangul alone switches to the Korean font at once.
        assert!(
            page.contains(&format!(
                "BT /F1 {size} Tf 1 0 0 1 10 20 Tm /F2 {size} Tf <B3C4BA74> Tj ET\n"
            )),
            "{page}"
        );
        assert!(!page.contains('?'), "{page}");
        assert_eq!(fonts, [true, false, false, false, false, false]);
        // The document: the page names the font, which is a Type 0 font of
        // Adobe's Korean collection with its Unicode CMap, one em a glyph.
        // The file's binary comment line is not UTF-8.
        let pdf =
            String::from_utf8_lossy(&write(&[text_sheet(&["M10 볼트"])], "Part")).into_owned();
        assert!(pdf.contains("/Font << /F1 3 0 R /F2 7 0 R >>"), "{pdf}");
        assert!(
            pdf.contains(
                "7 0 obj\n<< /Type /Font /Subtype /Type0 /BaseFont /HYGoThic-Medium /Encoding /UniKS-UCS2-H /DescendantFonts [8 0 R] >>"
            ),
            "{pdf}"
        );
        assert!(pdf.contains("/Ordering (Korea1)"), "{pdf}");
        assert!(pdf.contains("/FontDescriptor 9 0 R /DW 1000"), "{pdf}");
        assert!(pdf.contains("9 0 obj\n<< /Type /FontDescriptor"), "{pdf}");
        assert!(pdf.contains("/Size 10 "), "{pdf}");

        // Kana makes a text Japanese, ideographs alone Chinese.
        assert_eq!(EastAsian::of("部品 ボルト"), Some(EastAsian::Japanese));
        assert_eq!(EastAsian::of("零件"), Some(EastAsian::Chinese));
    }

    #[test]
    fn a_title_beyond_latin_1_is_utf_16() {
        // A design named in Hangul keeps its name in the document's title.
        let pdf = String::from_utf8_lossy(&write(&[text_sheet(&[])], "브래킷 A")).into_owned();
        assert!(pdf.contains("/Title <FEFFBE0CB798D0B700200041>"), "{pdf}");
        assert_eq!(pdf_text_string("Größe"), pdf_string("Größe"));
    }

    #[test]
    fn dashes_and_quotes_keep_their_win_ansi_bytes() {
        assert_eq!(pdf_string("2–4 — “a” …"), b"(2\x964 \x97 \x93a\x94 \x85)");
        // What the encoding lacks stays a question mark.
        assert_eq!(pdf_string("→"), b"(?)");
    }

    #[test]
    fn bold_and_italic_texts_take_helvetica_s_faces() {
        // A table's styled headers (mitcad#5247): Helvetica-Bold,
        // -Oblique and -BoldOblique beside /F1; a bold text's Hangul
        // filled and outlined in its own state.
        use crate::sheet::Group;
        let mut sheet = text_sheet(&[]);
        let mut group = Group::new("parts-list");
        let faces = [
            ("ITEM", true, false),
            ("QTY", false, true),
            ("NAME", true, true),
            ("볼트", true, false),
        ];
        for (i, (value, bold, italic)) in faces.iter().enumerate() {
            group.styled_text(
                [10.0, 10.0 + 10.0 * i as f64],
                3.5,
                0.0,
                Anchor::Start,
                *value,
                TextFace {
                    bold: *bold,
                    italic: *italic,
                },
            );
        }
        sheet.groups = vec![group];
        let size = n(font_size(3.5));
        let mut fonts = [false; 6];
        let page = content(&sheet, &mut Images::new(), &mut Vec::new(), &mut fonts);
        let page = String::from_utf8(page).unwrap();
        for (font, y, value) in [("/F5", 10, "ITEM"), ("/F6", 20, "QTY"), ("/F7", 30, "NAME")] {
            assert!(
                page.contains(&format!(
                    "BT {font} {size} Tf 1 0 0 1 10 {y} Tm ({value}) Tj ET\n"
                )),
                "{page}"
            );
        }
        let outline = n(font_size(3.5) * EAST_ASIAN_BOLD);
        assert!(
            page.contains(&format!(
                "q {outline} w [] 0 d BT /F5 {size} Tf 1 0 0 1 10 40 Tm /F2 {size} Tf 2 Tr <BCFCD2B8> Tj ET Q\n"
            )),
            "{page}"
        );
        assert_eq!(fonts, [true, false, false, true, true, true]);
        let pdf = String::from_utf8_lossy(&write(&[sheet], "Part")).into_owned();
        assert!(
            pdf.contains("/Font << /F1 3 0 R /F2 7 0 R /F5 10 0 R /F6 11 0 R /F7 12 0 R >>"),
            "{pdf}"
        );
        assert!(
            pdf.contains(
                "10 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            ),
            "{pdf}"
        );
        assert!(pdf.contains("/BaseFont /Helvetica-Oblique "), "{pdf}");
        assert!(pdf.contains("/BaseFont /Helvetica-BoldOblique "), "{pdf}");
        assert!(pdf.contains("/Size 13 "), "{pdf}");
        // Bold texts alone name no face they do not use.
        let mut group = Group::new("parts-list");
        group.styled_text(
            [10.0, 10.0],
            3.5,
            0.0,
            Anchor::Start,
            "ITEM",
            TextFace {
                bold: true,
                italic: false,
            },
        );
        let mut sheet = text_sheet(&[]);
        sheet.groups = vec![group];
        let pdf = String::from_utf8_lossy(&write(&[sheet], "Part")).into_owned();
        assert!(pdf.contains("/BaseFont /Helvetica-Bold "), "{pdf}");
        assert!(!pdf.contains("Oblique"), "{pdf}");
    }
}
