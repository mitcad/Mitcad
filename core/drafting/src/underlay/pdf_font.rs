// SPDX-License-Identifier: MIT
//! A PDF page's fonts (mitcad#5319), for its texts: a font's codes in a
//! shown string (one byte each for a simple font, by its CMap's code
//! ranges for a composite one), each code's width, its characters (by the
//! font's `/ToUnicode` CMap, else its glyph's name), and its glyph's
//! outline when the file embeds the font's program: TrueType and OpenType
//! programs, bare CFF ones (also CID-keyed) and Type 1 ones, read by the
//! `skrifa` and `read-fonts` crates the sketch's texts use. The glyph of a
//! code is found as the format's specification says for each kind of
//! font: through its encoding's glyph names, a TrueType program's `cmap`
//! subtables, a CFF program's charset, and a CID font's CID to glyph map.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use mitcad_geom2d::geometry::P2;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::ps::agl;
use skrifa::raw::ps::cff::CffFontRef;
use skrifa::raw::ps::encoding::PredefinedEncoding;
use skrifa::raw::ps::string::Sid;
use skrifa::raw::ps::type1::Type1Font;
use skrifa::raw::tables::cmap::PlatformId;
use skrifa::raw::{TableProvider, types::Tag};
use skrifa::{FontRef, GlyphId, MetadataProvider};

use super::pdf_clip::{Area, Op, Ring, boolean};
use super::pdf_file::{Dict, Lexer, Obj, PdfFile, Tok};

/// A glyph's outline in em (the font size 1), as drawn by its program.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Seg {
    Move(P2),
    Line(P2),
    Quad(P2, P2),
    Cubic(P2, P2, P2),
    Close,
}

#[derive(Default)]
struct Pen {
    segs: Vec<Seg>,
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.segs.push(Seg::Move(em(x, y)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.segs.push(Seg::Line(em(x, y)));
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.segs.push(Seg::Quad(em(cx0, cy0), em(x, y)));
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.segs
            .push(Seg::Cubic(em(cx0, cy0), em(cx1, cy1), em(x, y)));
    }
    fn close(&mut self) {
        self.segs.push(Seg::Close);
    }
}

/// The programs draw at 1000 pixels per em: their points in thousandths
/// of an em, as PDF's glyph space has them.
const PPEM: f32 = 1000.0;

fn em(x: f32, y: f32) -> P2 {
    [
        f64::from(x) / f64::from(PPEM),
        f64::from(y) / f64::from(PPEM),
    ]
}

/// A glyph's rings flattened within `tolerance` (em) and made into an
/// area of the non-zero rule as even-odd rings, so that its contours'
/// overlaps do not cut holes.
pub(crate) fn glyph_rings(segs: &[Seg], tolerance: f64) -> Vec<Ring> {
    let mut rings: Vec<Ring> = Vec::new();
    let mut cur: Ring = Vec::new();
    let flush = |cur: &mut Ring, rings: &mut Vec<Ring>| {
        if cur.len() >= 3 {
            rings.push(std::mem::take(cur));
        } else {
            cur.clear();
        }
    };
    for s in segs {
        let last = cur.last().copied().unwrap_or([0.0, 0.0]);
        match s {
            Seg::Move(p) => {
                flush(&mut cur, &mut rings);
                cur.push(*p);
            }
            Seg::Line(p) => cur.push(*p),
            Seg::Quad(c, p) => {
                // As a cubic.
                let c1 = [
                    last[0] + 2.0 / 3.0 * (c[0] - last[0]),
                    last[1] + 2.0 / 3.0 * (c[1] - last[1]),
                ];
                let c2 = [
                    p[0] + 2.0 / 3.0 * (c[0] - p[0]),
                    p[1] + 2.0 / 3.0 * (c[1] - p[1]),
                ];
                super::pdf_page::bezier(last, c1, c2, *p, tolerance, &mut cur);
            }
            Seg::Cubic(c1, c2, p) => {
                super::pdf_page::bezier(last, *c1, *c2, *p, tolerance, &mut cur)
            }
            Seg::Close => flush(&mut cur, &mut rings),
        }
    }
    flush(&mut cur, &mut rings);
    if rings.is_empty() {
        return rings;
    }
    boolean(
        Area {
            rings: &rings,
            even_odd: false,
        },
        None,
        Op::Union,
    )
}

// --- CMaps --------------------------------------------------------------------------

/// A CMap: its code space ranges, codes to CIDs and codes to characters.
#[derive(Clone, Debug, Default)]
pub(crate) struct CMap {
    /// Code space ranges: their lows and highs, as many bytes each.
    spaces: Vec<(Vec<u8>, Vec<u8>)>,
    cids: HashMap<u32, u32>,
    cid_ranges: Vec<(u32, u32, u32)>,
    chars: HashMap<u32, String>,
    char_ranges: Vec<(u32, u32, Vec<u16>)>,
}

fn code_of(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0u32, |v, b| (v << 8) | u32::from(*b))
}

fn utf16(bytes: &[u8]) -> Vec<u16> {
    bytes
        .chunks(2)
        .map(|c| u16::from_be_bytes([c[0], c.get(1).copied().unwrap_or(0)]))
        .collect()
}

/// The most codes a range of a CMap gives one by one.
const MAX_RANGE: u32 = 1 << 16;

impl CMap {
    /// A two-byte identity CMap (`Identity-H`, `Identity-V`).
    fn identity() -> CMap {
        CMap {
            spaces: vec![(vec![0, 0], vec![0xff, 0xff])],
            cid_ranges: vec![(0, 0xffff, 0)],
            ..CMap::default()
        }
    }

    /// Reads a CMap's text; `usecmap` of an identity one is followed.
    pub(crate) fn parse(text: &[u8]) -> CMap {
        let mut out = CMap::default();
        let mut lex = Lexer::new(text, 0);
        let mut operands: Vec<Obj> = Vec::new();
        loop {
            lex.skip_white();
            if lex.pos >= text.len() {
                break;
            }
            let back = lex.pos;
            if let Some(o) = lex.object() {
                operands.push(o);
                if operands.len() > 4096 {
                    operands.drain(..2048);
                }
                continue;
            }
            lex.pos = back;
            let Some(tok) = lex.token() else { break };
            let Tok::Word(w) = tok else {
                continue;
            };
            match w.as_slice() {
                b"endcodespacerange" => {
                    for pair in operands.chunks(2) {
                        if let [Obj::Str(lo), Obj::Str(hi)] = pair
                            && lo.len() == hi.len()
                            && !lo.is_empty()
                        {
                            out.spaces.push((lo.clone(), hi.clone()));
                        }
                    }
                }
                b"endcidchar" => {
                    for pair in operands.chunks(2) {
                        if let [Obj::Str(code), Obj::Num(cid)] = pair {
                            out.cids.insert(code_of(code), *cid as u32);
                        }
                    }
                }
                b"endcidrange" => {
                    for triple in operands.chunks(3) {
                        if let [Obj::Str(lo), Obj::Str(hi), Obj::Num(cid)] = triple {
                            out.cid_ranges.push((code_of(lo), code_of(hi), *cid as u32));
                        }
                    }
                }
                b"endbfchar" => {
                    for pair in operands.chunks(2) {
                        match pair {
                            [Obj::Str(code), Obj::Str(dst)] => {
                                out.chars
                                    .insert(code_of(code), String::from_utf16_lossy(&utf16(dst)));
                            }
                            [Obj::Str(code), Obj::Name(name)] => {
                                let s: String = agl::name_to_chars(name).collect();
                                out.chars.insert(code_of(code), s);
                            }
                            _ => {}
                        }
                    }
                }
                b"endbfrange" => {
                    for triple in operands.chunks(3) {
                        match triple {
                            [Obj::Str(lo), Obj::Str(hi), Obj::Str(dst)] => {
                                out.char_ranges.push((code_of(lo), code_of(hi), utf16(dst)));
                            }
                            [Obj::Str(lo), Obj::Str(hi), Obj::Array(list)] => {
                                let (lo, hi) = (code_of(lo), code_of(hi));
                                for (k, d) in list.iter().enumerate() {
                                    let code = lo.saturating_add(k as u32);
                                    if code > hi || k as u32 >= MAX_RANGE {
                                        break;
                                    }
                                    if let Obj::Str(d) = d {
                                        out.chars.insert(code, String::from_utf16_lossy(&utf16(d)));
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                b"usecmap" => {
                    if let Some(Obj::Name(n)) = operands.last()
                        && n.starts_with("Identity")
                    {
                        let id = CMap::identity();
                        out.spaces.extend(id.spaces);
                        out.cid_ranges.extend(id.cid_ranges);
                    }
                }
                _ => {}
            }
            operands.clear();
        }
        out
    }

    /// How many bytes the code at the start of `bytes` takes.
    fn code_len(&self, bytes: &[u8]) -> usize {
        if self.spaces.is_empty() {
            return 2.min(bytes.len()).max(1);
        }
        for n in 1..=4 {
            if n > bytes.len() {
                break;
            }
            let code = &bytes[..n];
            if self.spaces.iter().any(|(lo, hi)| {
                lo.len() == n
                    && code
                        .iter()
                        .zip(lo.iter().zip(hi))
                        .all(|(c, (l, h))| c >= l && c <= h)
            }) {
                return n;
            }
        }
        // No range holds it: as long as the shortest range.
        self.spaces
            .iter()
            .map(|(lo, _)| lo.len())
            .min()
            .unwrap_or(1)
            .min(bytes.len())
            .max(1)
    }

    fn cid(&self, code: u32) -> Option<u32> {
        if let Some(c) = self.cids.get(&code) {
            return Some(*c);
        }
        self.cid_ranges
            .iter()
            .find(|(lo, hi, _)| code >= *lo && code <= *hi)
            .map(|(lo, _, cid)| cid + (code - lo))
    }

    fn chars(&self, code: u32) -> Option<String> {
        if let Some(s) = self.chars.get(&code) {
            return Some(s.clone());
        }
        let (lo, _, dst) = self
            .char_ranges
            .iter()
            .find(|(lo, hi, _)| code >= *lo && code <= *hi)?;
        let mut units = dst.clone();
        if let Some(last) = units.last_mut() {
            *last = last.wrapping_add((code - lo) as u16);
        }
        Some(String::from_utf16_lossy(&units))
    }
}

// --- Fonts ------------------------------------------------------------------------

/// The glyph names a simple font's codes stand for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Base {
    Standard,
    WinAnsi,
    MacRoman,
    /// The font program's own.
    Builtin,
}

/// A font's program, as the file embeds it.
enum Program {
    /// TrueType or OpenType.
    Sfnt(Vec<u8>),
    Cff(Vec<u8>),
    Type1(Box<Type1Font>),
}

/// What kind of font, with its widths (in text space: em).
pub(crate) enum Kind {
    Simple {
        first: u32,
        widths: Vec<f64>,
        missing: f64,
    },
    Composite {
        cmap: CMap,
        widths: HashMap<u32, f64>,
        default: f64,
        vertical: bool,
        /// Vertical metrics by CID: displacement, and the position
        /// vector's x and y (em).
        metrics2: HashMap<u32, [f64; 3]>,
        default2: [f64; 2],
        /// Codes stand for characters themselves (a predefined Unicode
        /// CMap): their CIDs are not known.
        unicode: bool,
    },
    Type3 {
        first: u32,
        /// In glyph space.
        widths: Vec<f64>,
        matrix: [f64; 6],
        procs: Dict,
        resources: Option<Dict>,
    },
}

pub(crate) struct Font {
    /// Its name without a subset's tag (`ABCDEF+`).
    pub name: String,
    pub bold: bool,
    pub italic: bool,
    /// The height of its capitals, em.
    pub cap: f64,
    pub kind: Kind,
    to_unicode: Option<CMap>,
    program: Option<Program>,
    base: Base,
    differences: HashMap<u8, String>,
    symbolic: bool,
    has_encoding: bool,
    cid_to_gid: Option<Vec<u16>>,
    names: RefCell<Option<HashMap<String, u32>>>,
    glyphs: RefCell<GlyphCache>,
}

/// A font's glyph outlines drawn so far, by glyph and size: none for a
/// glyph with no outline.
type GlyphCache = HashMap<(u32, i32), Option<Rc<Vec<Ring>>>>;

fn nums(file: &PdfFile, o: Option<&Obj>) -> Vec<f64> {
    match o.map(|o| file.resolve(o)) {
        Some(Obj::Array(items)) => items.iter().filter_map(|i| file.resolve(i).num()).collect(),
        _ => Vec::new(),
    }
}

fn stream_bytes(file: &PdfFile, o: &Obj) -> Option<Vec<u8>> {
    match file.resolve(o) {
        Obj::Stream(d, raw) => file.decode(&d, &raw).ok(),
        _ => None,
    }
}

impl Font {
    /// A font dictionary read; None for what is no font.
    pub(crate) fn load(file: &PdfFile, o: &Obj) -> Option<Font> {
        let dict = file.resolve(o).dict()?.clone();
        let subtype = file.entry(&dict, "Subtype");
        let subtype = subtype.name().unwrap_or("");
        let base_font = file.entry(&dict, "BaseFont");
        let raw_name = base_font.name().unwrap_or("");
        let name = match raw_name.split_once('+') {
            Some((tag, rest)) if tag.len() == 6 && tag.bytes().all(|b| b.is_ascii_uppercase()) => {
                rest.to_string()
            }
            _ => raw_name.to_string(),
        };
        let to_unicode = dict
            .get("ToUnicode")
            .and_then(|t| stream_bytes(file, t))
            .map(|t| CMap::parse(&t));
        // A composite font's descendant holds its descriptor and widths.
        let descendant = if subtype == "Type0" {
            match file.entry(&dict, "DescendantFonts") {
                Obj::Array(a) => a
                    .first()
                    .map(|d| file.resolve(d))
                    .and_then(|d| d.dict().cloned()),
                _ => None,
            }
        } else {
            None
        };
        let holder = descendant.as_ref().unwrap_or(&dict);
        let descriptor = file
            .entry(holder, "FontDescriptor")
            .dict()
            .cloned()
            .unwrap_or_default();
        let flags = file.entry(&descriptor, "Flags").num().unwrap_or(0.0) as u32;
        let weight = file.entry(&descriptor, "FontWeight").num().unwrap_or(400.0);
        let angle = file.entry(&descriptor, "ItalicAngle").num().unwrap_or(0.0);
        let lower = name.to_ascii_lowercase();
        let bold = weight >= 600.0
            || flags & (1 << 18) != 0
            || ["bold", "black", "heavy", "semibold", "demi"]
                .iter()
                .any(|w| lower.contains(w));
        let italic = angle != 0.0
            || flags & (1 << 6) != 0
            || lower.contains("italic")
            || lower.contains("oblique");
        let cap = file
            .entry(&descriptor, "CapHeight")
            .num()
            .filter(|c| *c > 0.0 && *c < 2000.0)
            .map_or(0.7, |c| c / 1000.0);
        let symbolic = flags & 4 != 0 && flags & 32 == 0;
        let program = if subtype == "Type3" {
            None
        } else {
            load_program(file, &descriptor)
        };
        // A simple font's encoding: its base and its differences.
        let mut base = match subtype {
            "Type1" | "MMType1" if program.is_some() => Base::Builtin,
            "TrueType" if symbolic => Base::Builtin,
            "Type3" => Base::Builtin,
            _ => Base::Standard,
        };
        let mut differences = HashMap::new();
        let encoding = file.entry(&dict, "Encoding");
        let mut has_encoding = false;
        let mut cmap_name: Option<String> = None;
        let mut cmap_stream: Option<CMap> = None;
        match &encoding {
            Obj::Name(n) => {
                has_encoding = true;
                if subtype == "Type0" {
                    cmap_name = Some(n.clone());
                } else {
                    base = base_named(n).unwrap_or(base);
                }
            }
            Obj::Stream(d, raw) if subtype == "Type0" => {
                cmap_stream = file.decode(d, raw).ok().map(|t| CMap::parse(&t));
            }
            Obj::Dict(d) => {
                has_encoding = true;
                if let Some(n) = file.entry(d, "BaseEncoding").name() {
                    base = base_named(n).unwrap_or(base);
                } else if base == Base::Builtin && program.is_none() {
                    base = Base::Standard;
                }
                if let Obj::Array(items) = file.entry(d, "Differences") {
                    let mut code = 0u32;
                    for item in &items {
                        match file.resolve(item) {
                            Obj::Num(v) => code = v.max(0.0) as u32,
                            Obj::Name(n) => {
                                if code < 256 {
                                    differences.insert(code as u8, n);
                                }
                                code += 1;
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
        let kind = match subtype {
            "Type0" => {
                let (cmap, unicode, vertical) = match (&cmap_name, cmap_stream) {
                    (_, Some(c)) => (c, false, false),
                    (Some(n), None) if n.starts_with("Identity") => {
                        (CMap::identity(), false, n.ends_with("-V"))
                    }
                    (Some(n), None) if n.contains("UCS2") || n.contains("UTF16") => {
                        (CMap::identity(), true, n.ends_with("-V"))
                    }
                    _ => return None,
                };
                let mut widths = HashMap::new();
                if let Obj::Array(w) = file.entry(holder, "W") {
                    let items: Vec<Obj> = w.iter().map(|o| file.resolve(o)).collect();
                    let mut i = 0;
                    while i < items.len() {
                        let Some(first) = items[i].num() else { break };
                        match items.get(i + 1) {
                            Some(Obj::Array(list)) => {
                                for (k, v) in list.iter().enumerate() {
                                    if let Some(v) = file.resolve(v).num() {
                                        widths.insert(first as u32 + k as u32, v / 1000.0);
                                    }
                                }
                                i += 2;
                            }
                            Some(Obj::Num(last)) => {
                                let v = items.get(i + 2).and_then(Obj::num).unwrap_or(0.0) / 1000.0;
                                let (lo, hi) = (first as u32, *last as u32);
                                for c in lo..=hi.min(lo.saturating_add(MAX_RANGE)) {
                                    widths.insert(c, v);
                                }
                                i += 3;
                            }
                            _ => break,
                        }
                    }
                }
                let default = file.entry(holder, "DW").num().unwrap_or(1000.0) / 1000.0;
                let d2 = nums(file, holder.get("DW2"));
                let default2 = if d2.len() == 2 {
                    [d2[0] / 1000.0, d2[1] / 1000.0]
                } else {
                    [0.88, -1.0]
                };
                let mut metrics2 = HashMap::new();
                if let Obj::Array(w) = file.entry(holder, "W2") {
                    let items: Vec<Obj> = w.iter().map(|o| file.resolve(o)).collect();
                    let mut i = 0;
                    while i < items.len() {
                        let Some(first) = items[i].num() else { break };
                        match items.get(i + 1) {
                            Some(Obj::Array(list)) => {
                                let vals: Vec<f64> =
                                    list.iter().filter_map(|v| file.resolve(v).num()).collect();
                                for (k, t) in vals.chunks(3).enumerate() {
                                    if let [w1, vx, vy] = t {
                                        metrics2.insert(
                                            first as u32 + k as u32,
                                            [w1 / 1000.0, vx / 1000.0, vy / 1000.0],
                                        );
                                    }
                                }
                                i += 2;
                            }
                            Some(Obj::Num(last)) => {
                                let get = |k: usize| {
                                    items.get(i + k).and_then(Obj::num).unwrap_or(0.0) / 1000.0
                                };
                                let m = [get(2), get(3), get(4)];
                                let (lo, hi) = (first as u32, *last as u32);
                                for c in lo..=hi.min(lo.saturating_add(MAX_RANGE)) {
                                    metrics2.insert(c, m);
                                }
                                i += 5;
                            }
                            _ => break,
                        }
                    }
                }
                Kind::Composite {
                    cmap,
                    widths,
                    default,
                    vertical,
                    metrics2,
                    default2,
                    unicode,
                }
            }
            "Type3" => {
                let m = nums(file, dict.get("FontMatrix"));
                let matrix = if m.len() == 6 {
                    [m[0], m[1], m[2], m[3], m[4], m[5]]
                } else {
                    [0.001, 0.0, 0.0, 0.001, 0.0, 0.0]
                };
                let procs = file
                    .entry(&dict, "CharProcs")
                    .dict()
                    .cloned()
                    .unwrap_or_default();
                let resources = file.entry(&dict, "Resources").dict().cloned();
                Kind::Type3 {
                    first: file.entry(&dict, "FirstChar").num().unwrap_or(0.0) as u32,
                    widths: nums(file, dict.get("Widths")),
                    matrix,
                    procs,
                    resources,
                }
            }
            _ => Kind::Simple {
                first: file.entry(&dict, "FirstChar").num().unwrap_or(0.0) as u32,
                widths: nums(file, dict.get("Widths"))
                    .iter()
                    .map(|w| w / 1000.0)
                    .collect(),
                missing: file.entry(&descriptor, "MissingWidth").num().unwrap_or(0.0) / 1000.0,
            },
        };
        let cid_to_gid = descendant
            .as_ref()
            .and_then(|d| match file.entry(d, "CIDToGIDMap") {
                Obj::Stream(sd, raw) => file.decode(&sd, &raw).ok().map(|b| {
                    b.chunks(2)
                        .map(|c| u16::from_be_bytes([c[0], c.get(1).copied().unwrap_or(0)]))
                        .collect()
                }),
                _ => None,
            });
        Some(Font {
            name,
            bold,
            italic,
            cap,
            kind,
            to_unicode,
            program,
            base,
            differences,
            symbolic,
            has_encoding,
            cid_to_gid,
            names: RefCell::new(None),
            glyphs: RefCell::new(HashMap::new()),
        })
    }

    /// The codes of a shown string and how many bytes each took.
    pub(crate) fn codes(&self, bytes: &[u8]) -> Vec<(u32, usize)> {
        match &self.kind {
            Kind::Composite { cmap, .. } => {
                let mut out = Vec::new();
                let mut i = 0;
                while i < bytes.len() {
                    let n = cmap.code_len(&bytes[i..]);
                    out.push((code_of(&bytes[i..i + n]), n));
                    i += n;
                }
                out
            }
            _ => bytes.iter().map(|b| (u32::from(*b), 1)).collect(),
        }
    }

    /// Whether it writes downwards.
    pub(crate) fn vertical(&self) -> bool {
        matches!(self.kind, Kind::Composite { vertical: true, .. })
    }

    fn cid(&self, code: u32) -> u32 {
        match &self.kind {
            Kind::Composite { cmap, .. } => cmap.cid(code).unwrap_or(0),
            _ => code,
        }
    }

    /// A code's horizontal width, em.
    pub(crate) fn width(&self, code: u32) -> f64 {
        match &self.kind {
            Kind::Simple {
                first,
                widths,
                missing,
            } => code
                .checked_sub(*first)
                .and_then(|i| widths.get(i as usize))
                .copied()
                .unwrap_or(*missing),
            Kind::Composite {
                widths, default, ..
            } => widths.get(&self.cid(code)).copied().unwrap_or(*default),
            Kind::Type3 {
                first,
                widths,
                matrix,
                ..
            } => {
                let w = code
                    .checked_sub(*first)
                    .and_then(|i| widths.get(i as usize))
                    .copied()
                    .unwrap_or(0.0);
                w * matrix[0]
            }
        }
    }

    /// A code's vertical displacement and position vector (em).
    pub(crate) fn vertical_metrics(&self, code: u32) -> [f64; 3] {
        match &self.kind {
            Kind::Composite {
                metrics2, default2, ..
            } => {
                let cid = self.cid(code);
                metrics2.get(&cid).copied().unwrap_or([
                    default2[1],
                    self.width(code) / 2.0,
                    default2[0],
                ])
            }
            _ => [-1.0, self.width(code) / 2.0, 0.88],
        }
    }

    /// A simple font's glyph name for a code.
    fn glyph_name(&self, code: u32) -> Option<String> {
        let byte = u8::try_from(code).ok()?;
        if let Some(n) = self.differences.get(&byte) {
            return Some(n.clone());
        }
        match self.base {
            Base::Standard => {
                let n = PredefinedEncoding::Standard.name(byte);
                (!n.is_empty() && n != ".notdef").then(|| n.to_string())
            }
            Base::WinAnsi | Base::MacRoman => {
                let c = base_char(self.base, byte)?;
                let mut buf = [0u8; 64];
                agl::char_to_name(u32::from(c), &mut buf).map(str::to_string)
            }
            Base::Builtin => None,
        }
    }

    /// A code's characters: its font's `/ToUnicode`, else its glyph's
    /// name's; None when they are not known.
    pub(crate) fn chars(&self, code: u32) -> Option<String> {
        if let Some(s) = self.to_unicode.as_ref().and_then(|m| m.chars(code)) {
            return Some(s);
        }
        match &self.kind {
            Kind::Composite { unicode: true, .. } => char::from_u32(code).map(String::from),
            Kind::Composite { .. } => None,
            _ => {
                if let Some(n) = self.glyph_name(code) {
                    let s: String = agl::name_to_chars(&n).collect();
                    if !s.is_empty() {
                        return Some(s);
                    }
                }
                let byte = u8::try_from(code).ok()?;
                if self.base != Base::Builtin
                    && let Some(c) = base_char(self.base, byte)
                {
                    return Some(c.to_string());
                }
                (byte >= 0x20).then(|| char::from(byte).to_string())
            }
        }
    }

    /// Whether the file embeds the font's program (its glyphs are drawn
    /// as their outlines).
    pub(crate) fn embedded(&self) -> bool {
        self.program.is_some()
    }

    /// The Type 3 glyph procedure of a code.
    pub(crate) fn type3_proc(&self, code: u32) -> Option<Obj> {
        let Kind::Type3 { procs, .. } = &self.kind else {
            return None;
        };
        let name = self.glyph_name(code)?;
        procs.get(&name).cloned()
    }

    /// A code's glyph as even-odd rings in em, flattened within
    /// `tolerance` em; None when the program has none for it.
    pub(crate) fn glyph(&self, code: u32, tolerance: f64) -> Option<Rc<Vec<Ring>>> {
        let bucket = tolerance.max(1e-6).log2().floor() as i32;
        if let Some(found) = self.glyphs.borrow().get(&(code, bucket)) {
            return found.clone();
        }
        let made = self
            .outline(code)
            .map(|segs| Rc::new(glyph_rings(&segs, 2f64.powi(bucket))));
        if self.glyphs.borrow().len() < 20_000 {
            self.glyphs
                .borrow_mut()
                .insert((code, bucket), made.clone());
        }
        made
    }

    fn outline(&self, code: u32) -> Option<Vec<Seg>> {
        let mut pen = Pen::default();
        match self.program.as_ref()? {
            Program::Sfnt(bytes) => {
                let font = FontRef::new(bytes).ok()?;
                let gid = self.sfnt_glyph(&font, code)?;
                let glyph = font.outline_glyphs().get(gid)?;
                let settings = DrawSettings::unhinted(Size::new(PPEM), LocationRef::default());
                glyph.draw(settings, &mut pen).ok()?;
            }
            Program::Cff(bytes) => {
                let cff = CffFontRef::new(bytes, 0, None).ok()?;
                let gid = self.cff_glyph(&cff, code)?;
                let sub = cff.subfont(cff.subfont_index(gid)?, &[]).ok()?;
                cff.draw(&sub, gid, &[], Some(PPEM), &mut pen).ok()?;
            }
            Program::Type1(font) => {
                let gid = self.type1_glyph(font, code)?;
                font.draw(gid, Some(PPEM), &mut pen).ok()?;
            }
        }
        (!pen.segs.is_empty()).then_some(pen.segs)
    }

    fn sfnt_glyph(&self, font: &FontRef<'_>, code: u32) -> Option<GlyphId> {
        if let Kind::Composite { unicode, .. } = &self.kind {
            if *unicode {
                return font.charmap().map(code);
            }
            let cid = self.cid(code);
            let gid = match &self.cid_to_gid {
                Some(map) => u32::from(*map.get(cid as usize)?),
                None => cid,
            };
            return Some(GlyphId::new(gid));
        }
        let cmap = font.cmap().ok();
        let sub = |platform: PlatformId, encoding: u16, c: u32| -> Option<GlyphId> {
            let cmap = cmap.as_ref()?;
            let data = cmap.offset_data();
            cmap.encoding_records()
                .iter()
                .filter(|r| r.platform_id() == platform && r.encoding_id() == encoding)
                .find_map(|r| r.subtable(data).ok()?.map_codepoint(c))
                .filter(|g| g.to_u32() != 0)
        };
        if !self.symbolic || self.has_encoding {
            if let Some(name) = self.glyph_name(code)
                && let Some(c) = agl::name_to_char(&name)
                && let Some(g) = sub(PlatformId::Windows, 1, u32::from(c))
            {
                return Some(g);
            }
            if let Some(c) = u8::try_from(code)
                .ok()
                .and_then(|b| base_char(Base::WinAnsi, b))
                && let Some(g) = sub(PlatformId::Windows, 1, u32::from(c))
            {
                return Some(g);
            }
        }
        for c in [code, 0xf000 + code, 0xf100 + code, 0xf200 + code] {
            if let Some(g) = sub(PlatformId::Windows, 0, c) {
                return Some(g);
            }
        }
        if let Some(g) = sub(PlatformId::Macintosh, 0, code) {
            return Some(g);
        }
        // A subset without a `cmap`: its glyphs by their codes.
        Some(GlyphId::new(code))
    }

    /// The glyph of a name in a CFF or Type 1 program, by its charset.
    fn by_name(&self, name: &str, all: impl FnOnce() -> HashMap<String, u32>) -> Option<GlyphId> {
        let mut names = self.names.borrow_mut();
        let map = names.get_or_insert_with(all);
        map.get(name).map(|g| GlyphId::new(*g))
    }

    fn cff_glyph(&self, cff: &CffFontRef<'_>, code: u32) -> Option<GlyphId> {
        if let Kind::Composite { .. } = &self.kind {
            let cid = self.cid(code);
            if !cff.is_cid() {
                return Some(GlyphId::new(cid));
            }
            return cff.charset()?.glyph_id(Sid::new(u16::try_from(cid).ok()?));
        }
        let name = self.glyph_name(code);
        match name {
            Some(name) => self.by_name(&name, || {
                let mut map = HashMap::new();
                if let Some(charset) = cff.charset() {
                    for (gid, sid) in charset.iter() {
                        if let Some(s) = cff.string(sid) {
                            map.insert(String::from_utf8_lossy(s).into_owned(), gid.to_u32());
                        }
                    }
                }
                map
            }),
            None => cff.encoding()?.map(u8::try_from(code).ok()?),
        }
    }

    fn type1_glyph(&self, font: &Type1Font, code: u32) -> Option<GlyphId> {
        match self.glyph_name(code) {
            Some(name) => self.by_name(&name, || {
                font.glyph_names()
                    .map(|(g, n)| (n.to_string(), g.to_u32()))
                    .collect()
            }),
            None => font.encoding()?.map(u8::try_from(code).ok()?),
        }
    }
}

fn base_named(n: &str) -> Option<Base> {
    match n {
        "StandardEncoding" => Some(Base::Standard),
        "WinAnsiEncoding" => Some(Base::WinAnsi),
        "MacRomanEncoding" | "MacExpertEncoding" => Some(Base::MacRoman),
        _ => None,
    }
}

/// The character a code stands for in an encoding of characters.
fn base_char(base: Base, byte: u8) -> Option<char> {
    let enc = match base {
        Base::WinAnsi => encoding_rs::WINDOWS_1252,
        Base::MacRoman => encoding_rs::MACINTOSH,
        _ => return None,
    };
    let bytes = [byte];
    let (text, bad) = enc.decode_without_bom_handling(&bytes);
    if bad {
        return None;
    }
    text.chars().next()
}

/// A font descriptor's program: `/FontFile2` (TrueType), `/FontFile3`
/// (CFF, CID-keyed CFF or OpenType) or `/FontFile` (Type 1).
fn load_program(file: &PdfFile, descriptor: &Dict) -> Option<Program> {
    if let Some(bytes) = descriptor
        .get("FontFile2")
        .and_then(|o| stream_bytes(file, o))
    {
        return sfnt_usable(bytes).map(Program::Sfnt);
    }
    if let Some(o) = descriptor.get("FontFile3") {
        let resolved = file.resolve(o);
        let subtype = resolved
            .dict()
            .map(|d| file.entry(d, "Subtype"))
            .and_then(|s| s.name().map(str::to_string))
            .unwrap_or_default();
        let bytes = stream_bytes(file, o)?;
        return if subtype == "OpenType"
            || bytes.starts_with(b"OTTO")
            || bytes.starts_with(&[0, 1, 0, 0])
        {
            sfnt_usable(bytes).map(Program::Sfnt)
        } else {
            CffFontRef::new(&bytes, 0, None).ok()?;
            Some(Program::Cff(bytes))
        };
    }
    if let Some(bytes) = descriptor
        .get("FontFile")
        .and_then(|o| stream_bytes(file, o))
    {
        return Type1Font::new(&bytes)
            .ok()
            .map(|f| Program::Type1(Box::new(f)));
    }
    None
}

/// A TrueType or OpenType program as the outline reader takes it: its
/// horizontal metrics' tables added when a subset left them out.
fn sfnt_usable(bytes: Vec<u8>) -> Option<Vec<u8>> {
    let font = FontRef::new(&bytes).ok()?;
    let has = |tag: &[u8; 4]| font.table_data(Tag::new(tag)).is_some();
    if !has(b"head") {
        return None;
    }
    if has(b"hhea") && has(b"hmtx") && has(b"maxp") {
        return Some(bytes);
    }
    let mut tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for record in font.table_directory.table_records() {
        let tag = record.tag().to_be_bytes();
        if let Some(data) = font.table_data(record.tag()) {
            tables.push((tag, data.as_bytes().to_vec()));
        }
    }
    if !has(b"maxp") {
        // Version 0.5: the glyph count, from `loca`'s entries.
        let long = font.head().ok()?.index_to_loc_format() == 1;
        let loca = font.table_data(Tag::new(b"loca")).map_or(0, |d| d.len());
        let count = (loca / if long { 4 } else { 2 })
            .saturating_sub(1)
            .min(0xffff) as u16;
        let mut maxp = vec![0, 0, 0x50, 0];
        maxp.extend(count.to_be_bytes());
        tables.push((*b"maxp", maxp));
    }
    if !has(b"hhea") {
        let mut hhea = vec![0u8; 36];
        hhea[0..4].copy_from_slice(&[0, 1, 0, 0]);
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        tables.push((*b"hhea", hhea));
    }
    if !has(b"hmtx") || !has(b"hhea") {
        tables.retain(|(t, _)| t != b"hmtx");
        tables.push((*b"hmtx", vec![0, 0, 0, 0]));
    }
    tables.sort_by_key(|a| a.0);
    let n = tables.len() as u16;
    let mut out = Vec::new();
    out.extend([0, 1, 0, 0]);
    out.extend(n.to_be_bytes());
    out.extend([0u8; 6]);
    let mut offset = 12 + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, data) in &tables {
        out.extend(tag);
        out.extend([0u8; 4]);
        out.extend((offset as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        body.extend(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        offset = 12 + 16 * tables.len() + body.len();
    }
    out.extend(body);
    Some(out)
}
