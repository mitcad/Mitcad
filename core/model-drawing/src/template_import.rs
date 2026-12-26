// SPDX-License-Identifier: MIT
//! A sheet template made from a drawing of one (mitcad#3855, Import
//! Template…): a DWG or DXF drawing of a sheet's frame and title block, or
//! a template file that holds such a drawing in a zip archive, read into
//! the template data of [`crate::template`].
//!
//! What the drawing gives:
//!
//! - **The sheet**: the outermost closed rectangle of its lines. When a
//!   second closed rectangle lies inside it (at least half its size), the
//!   outer one is the sheet's edge and the inner one the frame; else the
//!   rectangle is the frame, and the sheet is the smallest named size that
//!   holds it with at most 60 mm to spare on a side, the frame in its
//!   middle (a size of its own 10 mm larger all round when none does). A
//!   sheet that matches a named size within 1.5 mm takes its name, else it
//!   is a size of its own. No closed rectangle: the drawing is a title
//!   block alone, and the template draws no frame.
//! - **The title block**: the largest closed rectangle in the frame's lower
//!   right corner (at most 60 % of the frame's height) without a revision
//!   table's header in it; with none, the box of what lies in the frame's
//!   lower half. Its straight lines become the block's lines (its outline
//!   is drawn anyway), its texts its fields. A line takes its Pattern from
//!   its layer's line type (dashed or hidden: Dashed; center, chain or
//!   dash dot: Center Line; phantom, divide or dash dot dot: Long Dash
//!   Double Dot) and its Width from its layer's line weight (up to 0.3
//!   mm Thin, up to 0.6 mm Thick, more Extra Thick; mitcad#6007), so that a
//!   sheet MitCad wrote reads back as it was drawn.
//! - **Fields**: each text belongs to the cell its lines close round it.
//!   A text in angle brackets, square brackets or braces (`<Title>`,
//!   `[PART NUMBER]`) is linked: a name the title block knows (title,
//!   part number, drawing number, description, material, mass, drawn by,
//!   date, scale, sheet, size, revision, units, projection, the design's
//!   name) shows that value, any other name the component's property of
//!   that name. A cell with a known label alone (`SCALE`) shows that
//!   label over its value; a cell with a label and a linked text the
//!   label over the link; other text is fixed, kept as written.
//! - **The revision table**: a header row with `REV` (or `REVISION`) and
//!   `DESCRIPTION` makes the template's revision table above the block,
//!   with as many rows as the drawing's table has (4 when it cannot tell).
//!   A header that upright lines cut into four cells, `REV` in the first
//!   and `DESCRIPTION` in the second, keeps its cells' texts as the
//!   columns' headings and their widths (mitcad#5159); any other gets
//!   MitCad's REV, DESCRIPTION, DATE and BY.
//! - **Projection and standard**: `FIRST ANGLE` or `THIRD ANGLE` written
//!   in the drawing, else third angle and ASME on an ANSI sheet, first
//!   angle and ISO on any other.
//!
//! What the template cannot keep is listed in words in
//! [`Imported::notes`] (arcs and circles of the block, lines and texts
//! outside the frame and the block, images, filled areas, block
//! references the reader leaves out), so that the user sees them before
//! the template is saved and finishes it with Edit Title Block.

use mitcad_dxf::{Drawing as Flat, Geometry, Units};

use super::annotate::{PenPattern, PenWidth};
use super::template::{
    BlockLayout, BlockLine, RevisionColumn, RevisionLayout, SheetTemplate, TemplateField,
};
use super::{P2, Projection, SheetSize, Standard};

/// The largest file read, and the largest drawing inside an archive.
pub const MAX_IMPORT: u64 = 64 << 20;
/// The most entities and block references a DXF drawing places.
const DXF_BUDGET: u64 = 200_000;
/// Points closer than this are one, mm.
const TOL: f64 = 0.5;
/// The most of a side its lines may leave open for it to be closed: a
/// hundredth of it (a gap for a text or a zone mark), at least `2 * TOL`;
/// a frame's margin of 10 mm on a side of 420 is open.
const OPEN: f64 = 0.01;
/// The most a named sheet may be larger than a frame drawn without its
/// sheet's edge, on a side, mm.
const SPARE: f64 = 60.0;
/// How far a sheet may differ from a named size and take its name, mm.
const NAMED: f64 = 1.5;
/// The highest part of the frame a title block takes.
const BLOCK_SHARE: f64 = 0.6;
/// The most rows between two lines of a revision table, mm.
const REVISION_PITCH: f64 = 15.0;

/// Refusals, in words.
const NO_DRAWING: &str = "MitCad cannot read a title block from this file: it is no DWG or DXF \
     drawing and holds none. Export the template as a DWG or DXF drawing and import that file.";
const NO_DRAWING_IN_ARCHIVE: &str = "This template file holds no DWG or DXF drawing that MitCad \
     reads: its title block is stored in a form MitCad does not know. Export the template as a \
     DWG or DXF drawing and import that file.";
const BAD_ARCHIVE: &str = "This file is a damaged archive: MitCad cannot read what it holds.";
const BAD_DWG: &str = "This DWG drawing is damaged or of a kind MitCad does not read.";
const BAD_DXF: &str = "This DXF drawing is damaged or of a kind MitCad does not read.";
const BINARY_DXF: &str =
    "This DXF drawing is stored in binary form, which MitCad does not read: save it as a text DXF.";
const EMPTY: &str = "This drawing has no lines: it holds no frame or title block to make a \
     template of.";
const NO_FIT: &str = "The frame and title block of this drawing do not make a template that fits \
     its sheet: the title block is wider or higher than the frame.";

/// A template made from a drawing, with what it could not keep.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub template: SheetTemplate,
    /// What the drawing has that the template does not keep, and what was
    /// assumed, in words.
    pub notes: Vec<String>,
    /// The linked names the title block does not know, which show the
    /// component's property of that name, each once.
    pub properties: Vec<String>,
}

/// A template named `name` with the id `id` made from a file's bytes: a
/// DWG or DXF drawing, or a zip archive holding one.
pub fn import(bytes: &[u8], name: &str, id: &str) -> Result<Imported, String> {
    let flat = read_drawing(bytes)?.to_millimeters(Units::Millimeters);
    let mut out = from_drawing(&flat, name, id)?;
    out.notes.extend(reader_notes(&flat.warnings));
    Ok(out)
}

// --- The file ----------------------------------------------------------------

/// The drawing of a file: itself, or the first drawing in its archive.
fn read_drawing(bytes: &[u8]) -> Result<Flat, String> {
    if !bytes.starts_with(b"PK\x03\x04") && !bytes.starts_with(b"PK\x05\x06") {
        return read_plain(bytes)?.ok_or_else(|| NO_DRAWING.to_owned());
    }
    let archive = mitcad_zip::Archive::new(bytes.to_vec()).map_err(|_| BAD_ARCHIVE.to_owned())?;
    let mut entries: Vec<_> = archive
        .entries()
        .iter()
        .filter(|e| !e.is_dir() && e.size <= MAX_IMPORT)
        .collect();
    // Those named as drawings first, then the rest by what they hold.
    let named = |name: &str| {
        let lower = name.to_ascii_lowercase();
        lower.ends_with(".dwg") || lower.ends_with(".dxf")
    };
    entries.sort_by_key(|e| !named(&e.name));
    let mut problem = None;
    for entry in entries {
        let Ok(data) = archive.read_with_limit(entry, MAX_IMPORT) else {
            continue;
        };
        match read_plain(&data) {
            Ok(Some(flat)) => return Ok(flat),
            Ok(None) => {}
            Err(e) => problem = problem.or(Some(e)),
        }
    }
    Err(problem.unwrap_or_else(|| NO_DRAWING_IN_ARCHIVE.to_owned()))
}

/// A DWG or DXF drawing read; none when the bytes are neither.
fn read_plain(bytes: &[u8]) -> Result<Option<Flat>, String> {
    if is_dwg(bytes) {
        let file = mitcad_dwg::read(bytes).map_err(|_| BAD_DWG.to_owned())?;
        return Ok(Some(mitcad_dwg::flat::sheet_drawing(&file)));
    }
    if bytes.get(7..22) == Some(b" Binary DXF\r\n\x1a\x00".as_slice()) {
        return Err(BINARY_DXF.to_owned());
    }
    if is_dxf(bytes) {
        return mitcad_dxf::read_within(bytes, DXF_BUDGET)
            .map(Some)
            .map_err(|_| BAD_DXF.to_owned());
    }
    Ok(None)
}

/// A DWG file starts with its version, `AC1012` to `AC1032`.
fn is_dwg(bytes: &[u8]) -> bool {
    bytes.len() > 6 && bytes.starts_with(b"AC10") && bytes[4..6].iter().all(u8::is_ascii_digit)
}

/// A text DXF file starts with a group code (0 or a 999 comment) and has a
/// `SECTION` near its start.
fn is_dxf(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    let Ok(text) = std::str::from_utf8(head).or_else(|e| {
        // A head cut inside a character, or a code page's letters.
        std::str::from_utf8(&head[..e.valid_up_to()])
    }) else {
        return false;
    };
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().map(str::trim).find(|l| !l.is_empty());
    matches!(first, Some("0" | "999")) && text.contains("SECTION")
}

/// The reader's warnings in words: what it left out.
fn reader_notes(warnings: &[String]) -> Vec<String> {
    let mut images = 0;
    let mut fills = 0;
    let mut inserts = 0;
    let mut other = 0;
    for w in warnings {
        let Some(rest) = w.strip_prefix("skipped ") else {
            continue;
        };
        let mut words = rest.split_whitespace();
        let count: usize = words.next().and_then(|n| n.parse().ok()).unwrap_or(1);
        match words.next().unwrap_or("") {
            "IMAGE" | "OLE2FRAME" | "OLEFRAME" => images += count,
            "HATCH" | "SOLID" | "WIPEOUT" | "TRACE" => fills += count,
            "INSERT" => inserts += count,
            _ => other += count,
        }
    }
    let mut out = Vec::new();
    if images > 0 {
        out.push(format!(
            "{images} images (such as a logo) are not kept: add them with Edit Title Block."
        ));
    }
    if fills > 0 {
        out.push(format!("{fills} filled areas are left out."));
    }
    if inserts > 0 {
        out.push(format!(
            "{inserts} block references are left out: explode them in the drawing to bring \
             their lines and texts."
        ));
    }
    if other > 0 {
        out.push(format!(
            "{other} items of kinds MitCad does not read are left out."
        ));
    }
    out
}

// --- The drawing -------------------------------------------------------------

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Box2 {
    lo: P2,
    hi: P2,
}

impl Box2 {
    fn width(&self) -> f64 {
        self.hi[0] - self.lo[0]
    }

    fn height(&self) -> f64 {
        self.hi[1] - self.lo[1]
    }

    fn area(&self) -> f64 {
        self.width() * self.height()
    }

    fn holds(&self, p: P2) -> bool {
        p[0] >= self.lo[0] - TOL
            && p[0] <= self.hi[0] + TOL
            && p[1] >= self.lo[1] - TOL
            && p[1] <= self.hi[1] + TOL
    }

    fn same(&self, other: &Box2) -> bool {
        (0..2).all(|i| {
            (self.lo[i] - other.lo[i]).abs() <= TOL && (self.hi[i] - other.hi[i]).abs() <= TOL
        })
    }

    /// Whether a segment lies along one of its sides.
    fn on_outline(&self, s: &Seg) -> bool {
        let along = |a: f64, b: f64, v: f64| (a - v).abs() <= TOL && (b - v).abs() <= TOL;
        (along(s.a[1], s.b[1], self.lo[1]) || along(s.a[1], s.b[1], self.hi[1]))
            || (along(s.a[0], s.b[0], self.lo[0]) || along(s.a[0], s.b[0], self.hi[0]))
    }

    fn of(points: impl IntoIterator<Item = P2>) -> Option<Box2> {
        let mut it = points.into_iter();
        let first = it.next()?;
        let mut b = Box2 {
            lo: first,
            hi: first,
        };
        for p in it {
            b.lo = [b.lo[0].min(p[0]), b.lo[1].min(p[1])];
            b.hi = [b.hi[0].max(p[0]), b.hi[1].max(p[1])];
        }
        Some(b)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Seg {
    a: P2,
    b: P2,
    /// Its layer's line weight and line type as a title block line's
    /// Width and Pattern (mitcad#6007).
    width: PenWidth,
    pattern: PenPattern,
}

/// A layer's line weight as a line's Width (mitcad#6007): up to 0.3 mm
/// thin (ISO 128's 0.13 to 0.25, ASME's 0.3), up to 0.6 mm thick (0.35,
/// 0.5, 0.6), more extra thick; thin without a weight of its own.
fn width_of(weight: Option<i16>) -> PenWidth {
    match weight {
        Some(w) if w > 60 => PenWidth::ExtraThick,
        Some(w) if w > 30 => PenWidth::Thick,
        _ => PenWidth::Thin,
    }
}

/// A layer's line type as a line's Pattern (mitcad#6007), by its name:
/// the names MitCad writes (DASHED, CHAIN, PHANTOM) and the common ones.
fn pattern_of(linetype: &str) -> PenPattern {
    let name = linetype.to_ascii_uppercase();
    if name.contains("PHANTOM") || name.contains("DIVIDE") || name.contains("DASHDOTDOT") {
        PenPattern::Phantom
    } else if name.contains("CENTER")
        || name.contains("CENTRE")
        || name.contains("CHAIN")
        || name.contains("DASHDOT")
    {
        PenPattern::Chain
    } else if name.contains("DASH") || name.contains("HIDDEN") {
        PenPattern::Dashed
    } else {
        PenPattern::Continuous
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Label {
    at: P2,
    height: f64,
    rotation: f64,
    text: String,
}

/// A horizontal (`y`, from `x0` to `x1`) or vertical line, as intervals.
#[derive(Debug, Clone, Copy)]
struct Run {
    at: f64,
    from: f64,
    to: f64,
}

/// The drawing's straight lines split into horizontal and vertical runs.
struct Lines {
    horizontal: Vec<Run>,
    vertical: Vec<Run>,
}

impl Lines {
    fn new(segs: &[Seg]) -> Self {
        let mut horizontal = Vec::new();
        let mut vertical = Vec::new();
        for s in segs {
            let (dx, dy) = (s.b[0] - s.a[0], s.b[1] - s.a[1]);
            let length = dx.hypot(dy);
            if length <= TOL {
                continue;
            }
            if dy.abs() <= 1e-3 * length {
                horizontal.push(Run {
                    at: (s.a[1] + s.b[1]) / 2.0,
                    from: s.a[0].min(s.b[0]),
                    to: s.a[0].max(s.b[0]),
                });
            } else if dx.abs() <= 1e-3 * length {
                vertical.push(Run {
                    at: (s.a[0] + s.b[0]) / 2.0,
                    from: s.a[1].min(s.b[1]),
                    to: s.a[1].max(s.b[1]),
                });
            }
        }
        Self {
            horizontal,
            vertical,
        }
    }

    /// Whether the runs at `at` cover `from` to `to`.
    fn covered(runs: &[Run], at: f64, from: f64, to: f64) -> bool {
        let length = to - from;
        if length <= TOL {
            return true;
        }
        let mut parts: Vec<(f64, f64)> = runs
            .iter()
            .filter(|r| (r.at - at).abs() <= TOL)
            .map(|r| (r.from.max(from), r.to.min(to)))
            .filter(|(a, b)| b > a)
            .collect();
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut sum = 0.0;
        let mut reach = from;
        for (a, b) in parts {
            let a = a.max(reach);
            if b > a {
                sum += b - a;
                reach = b;
            }
        }
        length - sum <= (OPEN * length).max(2.0 * TOL)
    }

    fn closed(&self, b: &Box2) -> bool {
        Self::covered(&self.horizontal, b.lo[1], b.lo[0], b.hi[0])
            && Self::covered(&self.horizontal, b.hi[1], b.lo[0], b.hi[0])
            && Self::covered(&self.vertical, b.lo[0], b.lo[1], b.hi[1])
            && Self::covered(&self.vertical, b.hi[0], b.lo[1], b.hi[1])
    }

    /// The places of runs at least `min` long, one per cluster, at most
    /// `most` of the longest.
    fn places(runs: &[Run], min: f64, most: usize) -> Vec<f64> {
        let mut long: Vec<&Run> = runs.iter().filter(|r| r.to - r.from >= min).collect();
        long.sort_by(|a, b| (b.to - b.from).total_cmp(&(a.to - a.from)));
        let mut out: Vec<f64> = Vec::new();
        for r in long {
            if out.len() >= most {
                break;
            }
            if out.iter().all(|v| (v - r.at).abs() > TOL) {
                out.push(r.at);
            }
        }
        out.sort_by(f64::total_cmp);
        out
    }
}

/// The parts of a drawing a template is made of.
struct Parts {
    segs: Vec<Seg>,
    texts: Vec<Label>,
    /// The boxes of its arcs, circles, ellipses and splines.
    curves: Vec<Box2>,
}

fn parts(flat: &Flat) -> Parts {
    let mut out = Parts {
        segs: Vec::new(),
        texts: Vec::new(),
        curves: Vec::new(),
    };
    for e in &flat.entities {
        match &e.geometry {
            Geometry::Line { start, end } => {
                let layer = flat.layer(&e.layer);
                out.segs.push(Seg {
                    a: [start.x, start.y],
                    b: [end.x, end.y],
                    width: width_of(layer.and_then(|l| l.lineweight)),
                    pattern: layer.map_or(PenPattern::Continuous, |l| pattern_of(&l.linetype)),
                })
            }
            Geometry::Text(t) => {
                let text = t
                    .content
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                if !text.is_empty() && t.position.x.is_finite() && t.position.y.is_finite() {
                    out.texts.push(Label {
                        at: [t.position.x, t.position.y],
                        height: if t.height.is_finite() { t.height } else { 0.0 },
                        rotation: t.rotation,
                        text,
                    });
                }
            }
            Geometry::Point(_) => {}
            curve => {
                if let Some(b) = Box2::of(
                    curve
                        .extent_points()
                        .into_iter()
                        .filter(|p| p.x.is_finite() && p.y.is_finite())
                        .map(|p| [p.x, p.y]),
                ) {
                    out.curves.push(b);
                }
            }
        }
    }
    out.segs
        .retain(|s| s.a.iter().chain(&s.b).all(|v| v.is_finite()));
    out
}

/// The sheet, the frame and whether the frame is drawn.
struct Layout {
    sheet: Box2,
    size: SheetSize,
    frame: Box2,
    show_frame: bool,
}

/// The largest closed rectangle inside `outer` (not `outer` itself), at
/// least half its width and height.
fn inner_rectangle(lines: &Lines, outer: &Box2) -> Option<Box2> {
    let xs = Lines::places(&lines.vertical, outer.height() / 2.0, 48);
    let ys = Lines::places(&lines.horizontal, outer.width() / 2.0, 48);
    let mut best: Option<Box2> = None;
    for (i, &x0) in xs.iter().enumerate() {
        for &x1 in &xs[i + 1..] {
            if x1 - x0 < outer.width() / 2.0 {
                continue;
            }
            for (j, &y0) in ys.iter().enumerate() {
                for &y1 in &ys[j + 1..] {
                    if y1 - y0 < outer.height() / 2.0 {
                        continue;
                    }
                    let b = Box2 {
                        lo: [x0, y0],
                        hi: [x1, y1],
                    };
                    if b.same(outer) || best.is_some_and(|k| k.area() >= b.area()) {
                        continue;
                    }
                    if lines.closed(&b) {
                        best = Some(b);
                    }
                }
            }
        }
    }
    best
}

/// A named size this big lying either way, within [`NAMED`].
fn named_size(width: f64, height: f64) -> Option<SheetSize> {
    SheetSize::ALL.into_iter().find(|s| {
        let (long, short) = s.landscape();
        let near = |a: f64, b: f64| (a - b).abs() <= NAMED;
        (near(width, long) && near(height, short)) || (near(width, short) && near(height, long))
    })
}

/// A size of this sheet: its name, else a size of its own.
fn size_of(width: f64, height: f64) -> Result<SheetSize, String> {
    if let Some(named) = named_size(width, height) {
        return Ok(named);
    }
    SheetSize::custom(width, height).map_err(|_| {
        "This drawing's sheet is too small or too large for a MitCad sheet (10 mm to 10 m a side)."
            .to_owned()
    })
}

/// The sheet of a frame drawn without its sheet's edge: the smallest named
/// size lying as it does that holds it with at most [`SPARE`] to spare,
/// the frame in its middle; else a size of its own 10 mm larger all round.
fn sheet_round(frame: &Box2, notes: &mut Vec<String>) -> Result<(Box2, SheetSize), String> {
    let (fw, fh) = (frame.width(), frame.height());
    let mut best: Option<(f64, f64, SheetSize)> = None;
    for s in SheetSize::ALL {
        let (long, short) = s.landscape();
        let (w, h) = if fw >= fh {
            (long, short)
        } else {
            (short, long)
        };
        let fits = w >= fw - TOL && h >= fh - TOL && w - fw <= SPARE && h - fh <= SPARE;
        if fits && best.is_none_or(|(bw, bh, _)| w * h < bw * bh) {
            best = Some((w, h, s));
        }
    }
    let (w, h, size) = match best {
        Some(found) => found,
        None => {
            let (w, h) = (fw + 20.0, fh + 20.0);
            (w, h, size_of(w, h)?)
        }
    };
    notes.push(format!(
        "The drawing does not show the sheet's edge: the frame is placed in the middle of a sheet \
         of size {}.",
        size.name()
    ));
    let (dx, dy) = ((w - fw) / 2.0, (h - fh) / 2.0);
    let sheet = Box2 {
        lo: [frame.lo[0] - dx, frame.lo[1] - dy],
        hi: [frame.hi[0] + dx, frame.hi[1] + dy],
    };
    Ok((sheet, size))
}

fn layout(p: &Parts, lines: &Lines, notes: &mut Vec<String>) -> Result<Layout, String> {
    let all = Box2::of(
        p.segs
            .iter()
            .flat_map(|s| [s.a, s.b])
            .chain(p.curves.iter().flat_map(|c| [c.lo, c.hi])),
    )
    .ok_or_else(|| EMPTY.to_owned())?;
    if all.width() <= TOL || all.height() <= TOL {
        return Err(EMPTY.to_owned());
    }
    if !lines.closed(&all) {
        // A title block alone: no frame.
        notes.push(
            "The drawing has no closed frame: the template draws none, and its title block is \
             what the drawing shows."
                .to_owned(),
        );
        let (sheet, size) = sheet_round(&all, notes)?;
        return Ok(Layout {
            sheet,
            size,
            frame: all,
            show_frame: false,
        });
    }
    if let Some(frame) = inner_rectangle(lines, &all) {
        let size = size_of(all.width(), all.height())?;
        return Ok(Layout {
            sheet: all,
            size,
            frame,
            show_frame: true,
        });
    }
    let (sheet, size) = sheet_round(&all, notes)?;
    Ok(Layout {
        sheet,
        size,
        frame: all,
        show_frame: true,
    })
}

// --- The title block and the revision table ---------------------------------

/// A text's words in lower case without punctuation.
fn words(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The title block's name of a label or a linked name, if it knows it.
fn known(text: &str) -> Option<&'static str> {
    let w = words(text);
    let key = match w.as_str() {
        "title" | "drawing title" | "part name" => "title",
        "part number" | "part no" | "part nr" | "p n" | "pn" | "item number" => "part_number",
        "drawing number" | "drawing no" | "dwg no" | "dwg number" | "document number"
        | "doc no" | "number" => "number",
        "description" | "desc" => "description",
        "material" | "materials" => "material",
        "mass" | "weight" => "mass",
        "drawn by" | "drawn" | "author" | "designer" | "designed by" | "created by" => "author",
        "date" | "drawn date" | "creation date" | "created date" | "created on" => "date",
        "scale" | "sheet scale" => "scale",
        "sheet" | "sheet number" | "sheet no" => "sheet",
        "size" | "sheet size" | "format" => "size",
        "rev" | "revision" | "rev no" => "revision",
        "units" | "unit" => "units",
        "projection" => "projection",
        "name" | "design name" | "file name" | "filename" => "name",
        "drawing name" => "drawing",
        _ => return None,
    };
    Some(key)
}

/// The name inside a linked text's brackets.
fn linked(text: &str) -> Option<&str> {
    let t = text.trim();
    for (open, close) in [("%<", ">%"), ("<", ">"), ("[", "]"), ("{", "}")] {
        if let Some(inner) = t.strip_prefix(open).and_then(|r| r.strip_suffix(close)) {
            let inner = inner.trim();
            if !inner.is_empty() && !inner.contains(['<', '>', '[', ']', '{', '}']) {
                return Some(inner);
            }
        }
    }
    None
}

/// A revision table's header: a `REV` text with a `DESCRIPTION` beside it
/// (the `REV` text).
fn revision_header(texts: &[Label]) -> Option<&Label> {
    texts.iter().find(|rev| {
        if !matches!(words(&rev.text).as_str(), "rev" | "revision" | "rev no") {
            return false;
        }
        let row = rev.height.max(1.0) * 1.5;
        texts
            .iter()
            .any(|d| words(&d.text).starts_with("desc") && (d.at[1] - rev.at[1]).abs() <= row)
    })
}

/// Where a text's letters are, to find the cell it is in: a little right
/// of its start and up from its baseline.
fn probe(t: &Label) -> P2 {
    [t.at[0] + 0.3, t.at[1] + 0.4 * t.height.max(0.5)]
}

/// The drawing's own columns of the revision table `table` whose header
/// holds the text `rev` (mitcad#5159): its header row cut by upright lines
/// into four cells, the first holding `rev` and the second a
/// `DESCRIPTION`; each column's heading is the texts of its cell, its
/// width the cell's. The description takes the rest, as the table spans
/// the block. None when the header has other than four cells.
fn revision_columns(
    texts: &[Label],
    lines: &Lines,
    table: &Box2,
    rev: &Label,
) -> Option<Vec<RevisionColumn>> {
    let at = probe(rev);
    // The header row: between the level lines across the table below and
    // above the `REV` text.
    let mut bottom = table.lo[1];
    let mut top = table.hi[1];
    for h in &lines.horizontal {
        if h.from - TOL <= at[0] && at[0] <= h.to + TOL && table.holds([at[0], h.at]) {
            if h.at <= at[1] {
                bottom = bottom.max(h.at);
            } else {
                top = top.min(h.at);
            }
        }
    }
    // The upright lines across it inside the table.
    let mut xs: Vec<f64> = lines
        .vertical
        .iter()
        .filter(|v| v.at > table.lo[0] + TOL && v.at < table.hi[0] - TOL)
        .filter(|v| v.from - TOL <= at[1] && at[1] <= v.to + TOL)
        .map(|v| v.at)
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() <= TOL);
    if xs.len() != 3 {
        return None;
    }
    let edges = [table.lo[0], xs[0], xs[1], xs[2], table.hi[0]];
    let mut cells: Vec<Vec<&Label>> = vec![Vec::new(); 4];
    for t in texts {
        let p = probe(t);
        if p[1] < bottom || p[1] > top || !table.holds(t.at) {
            continue;
        }
        if let Some(i) = (0..4).find(|&i| p[0] >= edges[i] && p[0] < edges[i + 1]) {
            cells[i].push(t);
        }
    }
    let rev_words = words(&rev.text);
    if !cells[0].iter().any(|t| words(&t.text) == rev_words)
        || !cells[1].iter().any(|t| words(&t.text).starts_with("desc"))
    {
        return None;
    }
    Some(
        cells
            .iter_mut()
            .enumerate()
            .map(|(i, cell)| {
                cell.sort_by(|a, b| a.at[0].total_cmp(&b.at[0]));
                let heading: Vec<&str> = cell.iter().map(|t| t.text.trim()).collect();
                RevisionColumn {
                    heading: heading.join(" "),
                    width: (i != 1).then(|| round(edges[i + 1] - edges[i])),
                }
            })
            .collect(),
    )
}

/// The title block's box in the frame's lower right corner.
fn block_box(p: &Parts, lines: &Lines, frame: &Box2, header: Option<P2>) -> Option<Box2> {
    let xs = Lines::places(&lines.vertical, TOL, 96);
    let ys = Lines::places(&lines.horizontal, TOL, 96);
    let high = frame.height() * BLOCK_SHARE;
    let mut best: Option<Box2> = None;
    for &x in xs
        .iter()
        .filter(|x| **x > frame.lo[0] + TOL && **x < frame.hi[0] - TOL)
    {
        for &y in ys
            .iter()
            .filter(|y| **y > frame.lo[1] + TOL && **y < frame.hi[1] - TOL)
        {
            let b = Box2 {
                lo: [x, frame.lo[1]],
                hi: [frame.hi[0], y],
            };
            if b.height() > high
                || best.is_some_and(|k| k.area() >= b.area())
                || header.is_some_and(|h| b.holds(h))
            {
                continue;
            }
            if lines.closed(&b) {
                best = Some(b);
            }
        }
    }
    best.or_else(|| {
        // No outline: the box of what the frame's lower half holds, from
        // the frame's lower right corner.
        let half = frame.lo[1] + frame.height() / 2.0;
        let inside = |q: P2| q[1] <= half && frame.holds(q);
        let points = p
            .segs
            .iter()
            .filter(|s| !frame.on_outline(s) && inside(s.a) && inside(s.b))
            .flat_map(|s| [s.a, s.b])
            .chain(p.texts.iter().map(|t| t.at).filter(|q| inside(*q)))
            .chain(
                p.curves
                    .iter()
                    .filter(|c| inside(c.lo) && inside(c.hi))
                    .flat_map(|c| [c.lo, c.hi]),
            )
            .chain([[frame.hi[0], frame.lo[1]]]);
        Box2::of(points).filter(|b| b.width() > TOL && b.height() > TOL)
    })
}

/// The revision table above the block: its box and its rows (without the
/// header). The table's lines run across the block's width from its top,
/// one above another at most [`REVISION_PITCH`] apart.
fn revision_rows(lines: &Lines, block: &Box2, header: P2) -> (Option<Box2>, usize) {
    let mut ys: Vec<f64> = lines
        .horizontal
        .iter()
        .filter(|r| r.at > block.hi[1] + TOL)
        .filter(|r| Lines::covered(&lines.horizontal, r.at, block.lo[0], block.hi[0]))
        .map(|r| r.at)
        .collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup_by(|a, b| (*a - *b).abs() <= TOL);
    let mut top = block.hi[1];
    let mut count = 0;
    for y in ys {
        if y - top > REVISION_PITCH {
            break;
        }
        top = y;
        count += 1;
    }
    let table = Box2 {
        lo: [block.lo[0], block.hi[1]],
        hi: [block.hi[0], top],
    };
    if count >= 2 && table.holds(header) {
        (Some(table), (count - 1).clamp(1, 50))
    } else {
        (None, 4)
    }
}

// --- Fields ------------------------------------------------------------------

/// A text of a cell: linked, a known label, or fixed.
#[derive(Debug, Clone, PartialEq)]
enum Part {
    Linked(String),
    Label(&'static str, String),
    Fixed(String),
}

fn classify(text: &str, properties: &mut Vec<String>) -> Part {
    if let Some(inner) = linked(text) {
        let key = known(inner).map_or_else(
            || {
                let key = inner.to_owned();
                if !properties.contains(&key) {
                    properties.push(key.clone());
                }
                key
            },
            str::to_owned,
        );
        return Part::Linked(key);
    }
    match known(text) {
        Some(key) => Part::Label(key, text.trim().to_owned()),
        None => Part::Fixed(text.trim().to_owned()),
    }
}

/// The cell its lines close round a point, in the block's coordinates.
fn cell(lines: &Lines, size: P2, p: P2) -> Box2 {
    let mut left: f64 = 0.0;
    let mut right = size[0];
    let mut bottom: f64 = 0.0;
    let mut top = size[1];
    for v in &lines.vertical {
        if v.from - TOL <= p[1] && p[1] <= v.to + TOL {
            if v.at <= p[0] {
                left = left.max(v.at);
            } else {
                right = right.min(v.at);
            }
        }
    }
    for h in &lines.horizontal {
        if h.from - TOL <= p[0] && p[0] <= h.to + TOL {
            if h.at <= p[1] {
                bottom = bottom.max(h.at);
            } else {
                top = top.min(h.at);
            }
        }
    }
    Box2 {
        lo: [left, bottom],
        hi: [right, top],
    }
}

/// The block's fields: one per cell that holds texts.
fn fields(
    texts: &[Label],
    lines: &Lines,
    size: P2,
    properties: &mut Vec<String>,
) -> Vec<TemplateField> {
    // Cells in the order their first text comes, each with its texts.
    let mut cells: Vec<(Box2, Vec<&Label>)> = Vec::new();
    for t in texts {
        let probe = [t.at[0] + 0.3, t.at[1] + 0.4 * t.height.max(0.5)];
        let mut c = cell(lines, size, probe);
        if c.width() <= TOL || c.height() <= TOL {
            // A text on a line: a cell of its own round it.
            let h = t.height.max(1.0);
            let w = 0.7 * h * t.text.chars().count() as f64;
            c = Box2 {
                lo: [t.at[0] - 1.5, t.at[1] - 2.0],
                hi: [t.at[0] + w + 1.5, t.at[1] + h + 2.0],
            };
        }
        match cells.iter_mut().find(|(k, _)| k.same(&c)) {
            Some((_, list)) => list.push(t),
            None => cells.push((c, vec![t])),
        }
    }
    let mut out = Vec::new();
    for (c, mut list) in cells {
        // From the top down, then from the left.
        list.sort_by(|a, b| {
            b.at[1]
                .total_cmp(&a.at[1])
                .then(a.at[0].total_cmp(&b.at[0]))
        });
        let parts: Vec<Part> = list.iter().map(|t| classify(&t.text, properties)).collect();
        let shown = |p: &Part| match p {
            Part::Linked(key) => format!("{{{key}}}"),
            Part::Label(_, written) | Part::Fixed(written) => written.clone(),
        };
        let (label, value, from) = match parts.as_slice() {
            [Part::Linked(key)] => (String::new(), format!("{{{key}}}"), 0),
            [Part::Label(key, written)] => (written.clone(), format!("{{{key}}}"), 0),
            [Part::Fixed(text)] => (String::new(), text.clone(), 0),
            [Part::Label(_, written), ..] => {
                let rest: Vec<String> = parts[1..].iter().map(shown).collect();
                (written.clone(), rest.join(" "), 1)
            }
            [Part::Fixed(written), rest @ ..]
                if rest.iter().any(|p| matches!(p, Part::Linked(_))) =>
            {
                let rest: Vec<String> = rest.iter().map(shown).collect();
                (written.clone(), rest.join(" "), 1)
            }
            _ => {
                let all: Vec<String> = parts.iter().map(shown).collect();
                (String::new(), all.join(" "), 0)
            }
        };
        let height = list[from..]
            .iter()
            .map(|t| t.height)
            .filter(|h| h.is_finite() && *h > 0.0)
            .fold(0.0_f64, f64::max);
        out.push(TemplateField {
            label,
            text: value,
            at: c.lo,
            size: [c.width(), c.height()],
            height: (height > 0.0 && (height - 3.5).abs() > 1e-6).then(|| round(height)),
            label_height: None,
            align: Default::default(),
            style: Default::default(),
            label_style: Default::default(),
        });
    }
    out
}

/// A length rounded to a thousandth of a millimetre.
fn round(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    // No negative zero.
    r + 0.0
}

// --- The template ------------------------------------------------------------

/// A template made from a drawing in millimetres.
fn from_drawing(flat: &Flat, name: &str, id: &str) -> Result<Imported, String> {
    let p = parts(flat);
    let all_lines = Lines::new(&p.segs);
    let mut notes = Vec::new();
    let mut properties = Vec::new();
    let lay = layout(&p, &all_lines, &mut notes)?;
    let frame = lay.frame;
    let header_text = revision_header(&p.texts);
    let header = header_text.map(|t| t.at);
    let block = if lay.show_frame {
        block_box(&p, &all_lines, &frame, header)
    } else {
        Some(frame)
    };
    let (table, rows) = match (block, header) {
        (Some(b), Some(h)) => revision_rows(&all_lines, &b, h),
        _ => (None, 4),
    };
    // The drawing's own headings and column widths (mitcad#5159).
    let columns = match (table, header_text) {
        (Some(t), Some(rev)) => revision_columns(&p.texts, &all_lines, &t, rev),
        _ => None,
    };
    if header.is_some() && table.is_none() {
        notes.push(
            "The drawing's revision table becomes MitCad's own, above the title block.".to_owned(),
        );
    } else if table.is_some() && columns.is_none() {
        notes.push(
            "The drawing's revision table has no four columns between lines that MitCad reads: \
             it gets MitCad's columns REV, DESCRIPTION, DATE and BY, which Edit Title Block \
             changes."
                .to_owned(),
        );
    }
    let outline = |s: &Seg| lay.sheet.on_outline(s) || (lay.show_frame && frame.on_outline(s));
    // What lies in the block, in its coordinates.
    let mut block_segs = Vec::new();
    let mut block_texts = Vec::new();
    let (mut out_lines, mut out_texts, mut out_curves, mut block_curves) = (0, 0, 0, 0);
    let mut turned = 0;
    let in_table = |q: P2| table.is_some_and(|t| t.holds(q));
    for s in &p.segs {
        let inside = block.is_some_and(|b| b.holds(s.a) && b.holds(s.b));
        if inside {
            let b = block.unwrap_or(frame);
            if !b.on_outline(s) {
                block_segs.push(Seg {
                    a: [s.a[0] - b.lo[0], s.a[1] - b.lo[1]],
                    b: [s.b[0] - b.lo[0], s.b[1] - b.lo[1]],
                    ..*s
                });
            }
        } else if !outline(s) && !(in_table(s.a) && in_table(s.b)) {
            out_lines += 1;
        }
    }
    for t in &p.texts {
        match block {
            Some(b) if b.holds(t.at) => {
                if t.rotation.is_finite() && t.rotation.sin().abs() > 1e-3 {
                    turned += 1;
                }
                block_texts.push(Label {
                    at: [t.at[0] - b.lo[0], t.at[1] - b.lo[1]],
                    ..t.clone()
                });
            }
            _ if in_table(t.at) => {}
            _ => out_texts += 1,
        }
    }
    for c in &p.curves {
        if block.is_some_and(|b| b.holds(c.lo) && b.holds(c.hi)) {
            block_curves += 1;
        } else {
            out_curves += 1;
        }
    }
    if block_curves > 0 {
        notes.push(format!(
            "{block_curves} arcs, circles or curves in the title block are left out: a title \
             block's lines are straight."
        ));
    }
    if out_lines + out_texts + out_curves > 0 {
        notes.push(format!(
            "{out_lines} lines, {out_texts} texts and {out_curves} curves outside the frame and \
             the title block (such as zone marks or notes) are left out."
        ));
    }
    if turned > 0 {
        notes.push(format!(
            "{turned} turned texts of the title block are written level."
        ));
    }
    let title_block = match block {
        Some(b) => {
            let size = [b.width(), b.height()];
            let mut lines_with_outline = Lines::new(&block_segs);
            for (at, from, to, horizontal) in [
                (0.0, 0.0, size[0], true),
                (size[1], 0.0, size[0], true),
                (0.0, 0.0, size[1], false),
                (size[0], 0.0, size[1], false),
            ] {
                let run = Run { at, from, to };
                if horizontal {
                    lines_with_outline.horizontal.push(run);
                } else {
                    lines_with_outline.vertical.push(run);
                }
            }
            BlockLayout {
                width: round(size[0]),
                height: round(size[1]),
                lines: block_segs
                    .iter()
                    .map(|s| BlockLine {
                        width: s.width,
                        pattern: s.pattern,
                        ..BlockLine::plain([
                            round(s.a[0]),
                            round(s.a[1]),
                            round(s.b[0]),
                            round(s.b[1]),
                        ])
                    })
                    .collect(),
                fields: fields(&block_texts, &lines_with_outline, size, &mut properties)
                    .into_iter()
                    .map(|mut f| {
                        f.at = [round(f.at[0]), round(f.at[1])];
                        f.size = [round(f.size[0]), round(f.size[1])];
                        f
                    })
                    .collect(),
                projection_symbol: None,
                images: Vec::new(),
            }
        }
        None => {
            notes.push(
                "The drawing has no title block in the frame's lower right corner: the template \
                 draws none."
                    .to_owned(),
            );
            BlockLayout {
                width: 180.0,
                height: 36.0,
                lines: Vec::new(),
                fields: Vec::new(),
                projection_symbol: None,
                images: Vec::new(),
            }
        }
    };
    if !properties.is_empty() {
        notes.push(format!(
            "These fields show the component's property of the same name: {}.",
            properties.join(", ")
        ));
    }
    let ansi = matches!(
        lay.size,
        SheetSize::AnsiA
            | SheetSize::AnsiB
            | SheetSize::AnsiC
            | SheetSize::AnsiD
            | SheetSize::AnsiE
    );
    let written = |what: &str| p.texts.iter().any(|t| words(&t.text).contains(what));
    let projection = if written("first angle") {
        Projection::FirstAngle
    } else if written("third angle") || ansi {
        Projection::ThirdAngle
    } else {
        Projection::FirstAngle
    };
    let margins = [
        frame.lo[0] - lay.sheet.lo[0],
        frame.lo[1] - lay.sheet.lo[1],
        lay.sheet.hi[0] - frame.hi[0],
        lay.sheet.hi[1] - frame.hi[1],
    ]
    .map(|m| round(m.max(0.0)));
    let template = SheetTemplate {
        format: None,
        id: id.to_owned(),
        name: name.trim().to_owned(),
        library: None,
        size: Some(lay.size),
        projection: Some(projection),
        standard: Some(if ansi { Standard::Asme } else { Standard::Iso }),
        dimension_color: None,
        margins,
        show_title_block: block.is_some(),
        title_block,
        revision_table: (header.is_some() && block.is_some()).then(|| RevisionLayout {
            columns: columns.unwrap_or_default(),
            ..RevisionLayout::new(rows)
        }),
        show_frame: lay.show_frame,
        // The file's own zone marks are not read (its notes say so).
        zones: false,
        properties: Vec::new(),
        table_formats: Default::default(),
    };
    template.check().map_err(|_| NO_FIT.to_owned())?;
    Ok(Imported {
        template,
        notes,
        properties,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_dxf::{Drawing as Dxf, Point2, Text, WriteOptions, write_string};

    fn line(d: &mut Dxf, a: P2, b: P2) {
        d.push(
            "0",
            Geometry::Line {
                start: Point2::new(a[0], a[1]),
                end: Point2::new(b[0], b[1]),
            },
        );
    }

    fn rect(d: &mut Dxf, lo: P2, hi: P2) {
        line(d, lo, [hi[0], lo[1]]);
        line(d, [hi[0], lo[1]], hi);
        line(d, hi, [lo[0], hi[1]]);
        line(d, [lo[0], hi[1]], lo);
    }

    fn text(d: &mut Dxf, at: P2, height: f64, content: &str) {
        d.push(
            "0",
            Geometry::Text(Text {
                position: Point2::new(at[0], at[1]),
                height,
                rotation: 0.0,
                content: content.to_owned(),
                ..Default::default()
            }),
        );
    }

    /// A company's A3 sheet as a template drawing gives it: the sheet's
    /// edge, a frame 20/10/10/10, a 180 x 40 block in its lower right
    /// corner (its outline drawn as one closed rectangle) with cells of
    /// labels and linked values, a fixed company name, a field of the
    /// company's own, a revision table of three rows and its header above
    /// it, a circle in the block and zone marks outside it.
    fn company_a3() -> Dxf {
        let mut d = Dxf::new(Units::Millimeters);
        rect(&mut d, [0.0, 0.0], [420.0, 297.0]);
        rect(&mut d, [20.0, 10.0], [410.0, 287.0]);
        // The block from x 230 to 410, y 10 to 50: two rows of 20.
        rect(&mut d, [230.0, 10.0], [410.0, 50.0]);
        line(&mut d, [230.0, 30.0], [410.0, 30.0]);
        line(&mut d, [290.0, 10.0], [290.0, 50.0]);
        line(&mut d, [350.0, 10.0], [350.0, 30.0]);
        // The upper row: the company's name (fixed) and the title.
        text(&mut d, [232.0, 37.0], 5.0, "ACME WORKS");
        text(&mut d, [292.0, 45.0], 2.0, "TITLE");
        text(&mut d, [292.0, 33.0], 4.0, "<Title>");
        // The lower row: the part number with its label and link, the
        // scale's label alone, and a field of the company's own.
        text(&mut d, [232.0, 25.0], 2.0, "PART NUMBER");
        text(&mut d, [232.0, 13.0], 3.5, "[Part Number]");
        text(&mut d, [292.0, 25.0], 2.0, "SCALE");
        text(&mut d, [352.0, 25.0], 2.0, "CHECKED");
        text(&mut d, [352.0, 13.0], 3.5, "<Checked By>");
        // A revision table above the block: header and three rows.
        for y in [55.0, 60.0, 65.0, 70.0] {
            line(&mut d, [230.0, y], [410.0, y]);
        }
        line(&mut d, [230.0, 50.0], [230.0, 70.0]);
        line(&mut d, [410.0, 50.0], [410.0, 70.0]);
        text(&mut d, [232.0, 51.0], 2.5, "REV");
        text(&mut d, [250.0, 51.0], 2.5, "DESCRIPTION");
        // A circle in the block, zone marks outside it.
        d.push(
            "0",
            Geometry::Circle {
                center: Point2::new(270.0, 20.0),
                radius: 3.0,
            },
        );
        line(&mut d, [120.0, 287.0], [120.0, 297.0]);
        text(&mut d, [70.0, 290.0], 3.5, "A");
        d
    }

    fn dxf_bytes(d: &Dxf) -> Vec<u8> {
        write_string(d, &WriteOptions::default())
            .expect("a DXF")
            .into_bytes()
    }

    fn field<'a>(t: &'a SheetTemplate, text: &str) -> &'a TemplateField {
        t.title_block
            .fields
            .iter()
            .find(|f| f.text == text)
            .unwrap_or_else(|| panic!("no field {text}: {:?}", t.title_block.fields))
    }

    #[test]
    fn a_company_template_drawing_maps_its_sheet_block_fields_and_revisions() {
        let got = import(&dxf_bytes(&company_a3()), "Company A3", "company-a3").expect("imported");
        let t = &got.template;
        assert_eq!(t.size, Some(SheetSize::A3));
        assert_eq!(t.margins, [20.0, 10.0, 10.0, 10.0]);
        assert!(t.show_frame && t.show_title_block);
        assert_eq!((t.title_block.width, t.title_block.height), (180.0, 40.0));
        assert_eq!(t.projection, Some(Projection::FirstAngle));
        assert_eq!(t.standard, Some(Standard::Iso));
        assert_eq!(t.revision_table, Some(RevisionLayout::new(3)));
        // The inner lines in the block's coordinates, not its outline.
        assert_eq!(t.title_block.lines.len(), 3, "{:?}", t.title_block.lines);
        assert!(
            t.title_block
                .lines
                .contains(&BlockLine::plain([0.0, 20.0, 180.0, 20.0]))
        );
        // Fixed text, linked values under their labels, a label alone.
        let company = field(t, "ACME WORKS");
        assert_eq!(company.label, "");
        assert_eq!((company.at, company.size), ([0.0, 20.0], [60.0, 20.0]));
        assert_eq!(company.height, Some(5.0));
        let title = field(t, "{title}");
        assert_eq!(title.label, "TITLE");
        assert_eq!((title.at, title.size), ([60.0, 20.0], [120.0, 20.0]));
        assert_eq!(title.height, Some(4.0));
        assert_eq!(field(t, "{part_number}").label, "PART NUMBER");
        assert_eq!(field(t, "{scale}").label, "SCALE");
        let checked = field(t, "{Checked By}");
        assert_eq!(checked.label, "CHECKED");
        assert_eq!(got.properties, vec!["Checked By".to_owned()]);
        assert_eq!(t.title_block.fields.len(), 5);
        // What it could not keep, in words.
        let notes = got.notes.join("\n");
        assert!(
            notes.contains("1 arcs, circles or curves in the title block"),
            "{notes}"
        );
        assert!(
            notes.contains("1 lines, 1 texts and 0 curves outside"),
            "{notes}"
        );
        assert!(notes.contains("Checked By"), "{notes}");
        // Its header has no column lines: MitCad's columns, said so.
        assert!(notes.contains("no four columns between lines"), "{notes}");
        assert!(t.check().is_ok());
    }

    #[test]
    fn a_revision_table_keeps_its_own_headings_and_column_lines() {
        // mitcad#5159: the company's table cut into four columns by
        // upright lines, its own headings in them.
        let mut d = company_a3();
        for x in [245.0, 345.0, 375.0] {
            line(&mut d, [x, 50.0], [x, 70.0]);
        }
        text(&mut d, [347.0, 51.0], 2.5, "DATE");
        text(&mut d, [377.0, 51.0], 2.5, "APPROVED");
        let got = import(&dxf_bytes(&d), "Company A3", "company-a3").expect("imported");
        let table = got
            .template
            .revision_table
            .as_ref()
            .expect("a revision table");
        assert_eq!(table.rows, 3);
        let column = |heading: &str, width: Option<f64>| RevisionColumn {
            heading: heading.to_owned(),
            width,
        };
        assert_eq!(
            table.columns,
            [
                column("REV", Some(15.0)),
                column("DESCRIPTION", None),
                column("DATE", Some(30.0)),
                column("APPROVED", Some(35.0)),
            ]
        );
        // Drawn as the drawing has them, across the block.
        assert_eq!(table.widths(180.0), [15.0, 100.0, 30.0, 35.0]);
        let notes = got.notes.join("\n");
        assert!(!notes.contains("columns"), "{notes}");
        // The table's lines and texts are no lines or texts left out.
        assert!(
            notes.contains("1 lines, 1 texts and 0 curves outside"),
            "{notes}"
        );
        got.template.check().unwrap();

        // Three cells: MitCad's columns.
        let mut d = company_a3();
        for x in [245.0, 345.0] {
            line(&mut d, [x, 50.0], [x, 70.0]);
        }
        let got = import(&dxf_bytes(&d), "Company A3", "company-a3").expect("imported");
        assert_eq!(got.template.revision_table, Some(RevisionLayout::new(3)));
    }

    #[test]
    fn a_frame_without_its_sheet_edge_and_a_custom_sheet() {
        // An ANSI B frame drawn alone, in inches.
        let mut d = Dxf::new(Units::Inches);
        rect(&mut d, [0.5, 0.5], [16.5, 10.5]);
        rect(&mut d, [9.5, 0.5], [16.5, 2.0]);
        text(&mut d, [9.6, 1.6], 0.08, "TITLE");
        text(&mut d, [9.6, 1.0], 0.15, "<Title>");
        text(&mut d, [1.0, 10.0], 0.15, "THIRD ANGLE PROJECTION");
        let got = import(&dxf_bytes(&d), "Ours B", "ours-b").expect("imported");
        let t = &got.template;
        assert_eq!(t.size, Some(SheetSize::AnsiB));
        assert_eq!(t.projection, Some(Projection::ThirdAngle));
        assert_eq!(t.standard, Some(Standard::Asme));
        assert!(
            t.margins.iter().all(|m| (m - 12.7).abs() < 1e-3),
            "{:?}",
            t.margins
        );
        assert_eq!((t.title_block.width, t.title_block.height), (177.8, 38.1));
        assert_eq!(field(t, "{title}").label, "TITLE");
        assert!(
            got.notes
                .iter()
                .any(|n| n.contains("does not show the sheet's edge"))
        );

        // A sheet of its own: 500 x 300 with a 10 mm frame.
        let mut d = Dxf::new(Units::Millimeters);
        rect(&mut d, [0.0, 0.0], [500.0, 300.0]);
        rect(&mut d, [10.0, 10.0], [490.0, 290.0]);
        rect(&mut d, [290.0, 10.0], [490.0, 60.0]);
        let got = import(&dxf_bytes(&d), "Wide", "wide").expect("imported");
        assert_eq!(
            got.template.size,
            Some(SheetSize::Custom {
                width: 500.0,
                height: 300.0
            })
        );
        assert_eq!(got.template.margins, [10.0; 4]);
        assert!(got.template.revision_table.is_none());
    }

    #[test]
    fn a_template_file_holding_a_drawing_is_read() {
        let drawing = dxf_bytes(&company_a3());
        let archive = mitcad_zip::stored_zip(&[
            ("Manifest.dat", b"not a drawing".as_slice()),
            ("sheet/TitleBlock.dxf", drawing.as_slice()),
        ]);
        let got = import(&archive, "Company A3", "company-a3").expect("imported");
        assert_eq!(got.template.size, Some(SheetSize::A3));
        assert_eq!(got.template.title_block.fields.len(), 5);
    }

    #[test]
    fn files_without_a_readable_drawing_fail_in_words() {
        let words = |bytes: &[u8]| import(bytes, "X", "x").expect_err("refused");
        // Not a drawing at all.
        assert_eq!(words(b"just some text"), NO_DRAWING);
        // An archive without a drawing: the template's own form.
        let archive = mitcad_zip::stored_zip(&[("Data.bin", [1u8, 2, 3].as_slice())]);
        assert_eq!(words(&archive), NO_DRAWING_IN_ARCHIVE);
        // A cut archive.
        assert_eq!(words(&archive[..10]), BAD_ARCHIVE);
        // A drawing with no lines.
        let mut d = Dxf::new(Units::Millimeters);
        text(&mut d, [0.0, 0.0], 3.5, "NOTE");
        assert_eq!(words(&dxf_bytes(&d)), EMPTY);
        // A DWG header with nothing behind it.
        assert_eq!(words(b"AC1027\0\0\0\0\0\0"), BAD_DWG);
    }

    #[test]
    fn a_frame_without_a_title_block_draws_none() {
        let mut d = Dxf::new(Units::Millimeters);
        rect(&mut d, [0.0, 0.0], [297.0, 210.0]);
        rect(&mut d, [10.0, 10.0], [287.0, 200.0]);
        let got = from_drawing(&d, "Frame A4", "frame-a4").expect("a template");
        assert_eq!(got.template.size, Some(SheetSize::A4));
        assert!(got.template.show_frame);
        assert!(!got.template.show_title_block);
        assert!(got.notes.iter().any(|n| n.contains("no title block")));
    }

    #[test]
    fn a_block_line_takes_its_layer_s_line_type_and_weight() {
        // mitcad#6007: a line on a dashed layer of 0.35 mm is a Thick
        // Dashed line of the title block, as MitCad's own DXF writes it;
        // the lines on layer 0 stay thin and continuous.
        let mut d = company_a3();
        let mut layer = mitcad_dxf::Layer::new("HIDDEN_THICK");
        layer.linetype = "DASHED".to_owned();
        layer.lineweight = Some(35);
        d.layers.push(layer);
        let mut phantom = mitcad_dxf::Layer::new("PHANTOM_EXTRA_THICK");
        phantom.linetype = "PHANTOM".to_owned();
        phantom.lineweight = Some(70);
        d.layers.push(phantom);
        for e in &mut d.entities {
            if let Geometry::Line { start, end } = &e.geometry {
                if (start.x, start.y, end.x, end.y) == (350.0, 10.0, 350.0, 30.0) {
                    e.layer = "HIDDEN_THICK".to_owned();
                } else if (start.x, start.y, end.x, end.y) == (290.0, 10.0, 290.0, 50.0) {
                    e.layer = "PHANTOM_EXTRA_THICK".to_owned();
                }
            }
        }
        let got = import(&dxf_bytes(&d), "Styled", "styled").expect("imported");
        let lines = &got.template.title_block.lines;
        assert_eq!(lines.len(), 3, "{lines:?}");
        let dashed = lines
            .iter()
            .find(|l| l.points == [120.0, 0.0, 120.0, 20.0])
            .unwrap_or_else(|| panic!("{lines:?}"));
        assert_eq!(
            (dashed.width, dashed.pattern, dashed.pattern_scale),
            (PenWidth::Thick, PenPattern::Dashed, 1.0)
        );
        let phantom = lines
            .iter()
            .find(|l| l.points == [60.0, 0.0, 60.0, 40.0])
            .unwrap_or_else(|| panic!("{lines:?}"));
        assert_eq!(
            (phantom.width, phantom.pattern),
            (PenWidth::ExtraThick, PenPattern::Phantom)
        );
        assert!(lines.contains(&BlockLine::plain([0.0, 20.0, 180.0, 20.0])));
        // The names and weights read so.
        assert_eq!(pattern_of("CENTER2"), PenPattern::Chain);
        assert_eq!(pattern_of("HIDDEN"), PenPattern::Dashed);
        assert_eq!(pattern_of("Continuous"), PenPattern::Continuous);
        assert_eq!(width_of(None), PenWidth::Thin);
        assert_eq!(width_of(Some(30)), PenWidth::Thin);
        assert_eq!(width_of(Some(50)), PenWidth::Thick);
        assert_eq!(width_of(Some(100)), PenWidth::ExtraThick);
    }
}
