// SPDX-License-Identifier: MIT
//! A page of a PDF file as vector paths (mitcad#5219): the page found
//! through the page tree (its box, turn and resources inherited), its
//! optional content groups as layers (names, and which the file shows),
//! and its content streams run: the paths stroked and filled with their
//! colors, widths and layers, through the transforms (`cm`, form
//! XObjects' matrices) and the graphics state's saves. Curves are
//! flattened within [`FLATNESS`] on the page.
//!
//! What else the page paints (mitcad#5319): its texts, as their glyphs'
//! outlines where the file embeds their fonts (filled, stroked or clipping
//! as their rendering mode says, Type 3 glyphs run as the content they
//! are) and else in a font MitCad has at their size and place
//! ([`PdfText`]); its images, decoded once ([`super::pdf_image`]); its
//! shadings, painted by `sh` or as a pattern's fill ([`super::pdf_shading`]);
//! its clipping paths, applied to all of them (and a form's bounding box);
//! and its dash patterns, which cut the strokes into their dashes. What
//! MitCad cannot draw is counted, so that a note can say what is not drawn
//! and why ([`PdfPage::left_out_note`]).
//!
//! Coordinates come out in millimetres from the page's lower left corner
//! as the page is shown (its `/Rotate` applied).

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use mitcad_geom2d::geometry::P2;

use super::pdf_clip::{ClipArea, Ring, dash};
use super::pdf_color::ColorSpace;
use super::pdf_file::{Dict, Lexer, Obj, PdfFile, Tok, is_white, text_string};
use super::pdf_font::Font;
use super::pdf_image::{self, Decoded};
use super::pdf_shading;
use super::{PdfImage, PdfLayer, PdfPage, PdfPath, PdfText};

/// Millimetres per PDF point (1/72 inch).
pub const MM_PER_POINT: f64 = 25.4 / 72.0;

/// How far a flattened curve may be from the curve, millimetres on the
/// page.
pub const FLATNESS: f64 = 0.05;

/// The most points a page keeps; the paths after them are left out.
pub const MAX_POINTS: usize = 4_000_000;

/// The most bytes of images a page keeps; the images after them are not
/// drawn.
pub const MAX_IMAGE_BYTES: usize = 256 << 20;

/// How deep form XObjects are followed.
const MAX_FORMS: usize = 12;

/// The most pages followed in a page tree.
const MAX_PAGES: usize = 100_000;

/// A 2D affine map `[a, b, c, d, e, f]`: `x' = a x + c y + e`,
/// `y' = b x + d y + f`.
pub(crate) type Map = [f64; 6];

pub(crate) const IDENTITY: Map = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

pub(crate) fn apply(m: &Map, p: P2) -> P2 {
    [
        m[0] * p[0] + m[2] * p[1] + m[4],
        m[1] * p[0] + m[3] * p[1] + m[5],
    ]
}

/// `first`, then `then`.
pub(crate) fn concat(first: &Map, then: &Map) -> Map {
    [
        then[0] * first[0] + then[2] * first[1],
        then[1] * first[0] + then[3] * first[1],
        then[0] * first[2] + then[2] * first[3],
        then[1] * first[2] + then[3] * first[3],
        then[0] * first[4] + then[2] * first[5] + then[4],
        then[1] * first[4] + then[3] * first[5] + then[5],
    ]
}

/// The map back; None for a flat one.
pub(crate) fn invert(m: &Map) -> Option<Map> {
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() <= 1e-300 || !det.is_finite() {
        return None;
    }
    let (a, b, c, d) = (m[3] / det, -m[1] / det, -m[2] / det, m[0] / det);
    Some([a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])])
}

fn numbers(file: &PdfFile, o: &Obj) -> Vec<f64> {
    match file.resolve(o) {
        Obj::Array(items) => items.iter().filter_map(|i| file.resolve(i).num()).collect(),
        _ => Vec::new(),
    }
}

fn byte(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn gray(v: f64) -> [u8; 3] {
    let g = byte(v);
    [g, g, g]
}

fn cmyk(c: f64, m: f64, y: f64, k: f64) -> [u8; 3] {
    let k = k.clamp(0.0, 1.0);
    [
        byte((1.0 - c.clamp(0.0, 1.0)) * (1.0 - k)),
        byte((1.0 - m.clamp(0.0, 1.0)) * (1.0 - k)),
        byte((1.0 - y.clamp(0.0, 1.0)) * (1.0 - k)),
    ]
}

/// A color of operands: one gray, three red, green and blue, four cyan,
/// magenta, yellow and black; None for others (a pattern's).
fn color_of(values: &[f64]) -> Option<[u8; 3]> {
    match values {
        [g] => Some(gray(*g)),
        [r, g, b] => Some([byte(*r), byte(*g), byte(*b)]),
        [c, m, y, k] => Some(cmyk(*c, *m, *y, *k)),
        _ => None,
    }
}

/// How many pages a file has and the leaf of each, with what it
/// inherits (resources, boxes, turn) merged in.
fn pages(file: &PdfFile) -> Vec<Dict> {
    let mut out = Vec::new();
    let Some(root) = file.trailer.get("Root").map(|r| file.resolve(r)) else {
        return out;
    };
    let Some(catalog) = root.dict() else {
        return out;
    };
    let tree = catalog.get("Pages").cloned().unwrap_or(Obj::Null);
    let mut seen = HashSet::new();
    walk(file, &tree, &Dict::new(), &mut out, &mut seen, 0);
    out
}

fn walk(
    file: &PdfFile,
    node: &Obj,
    inherited: &Dict,
    out: &mut Vec<Dict>,
    seen: &mut HashSet<u32>,
    depth: usize,
) {
    if depth > 64 || out.len() >= MAX_PAGES {
        return;
    }
    if let Obj::Ref(n, _) = node
        && !seen.insert(*n)
    {
        return;
    }
    let resolved = file.resolve(node);
    let Some(dict) = resolved.dict() else {
        return;
    };
    let mut here = inherited.clone();
    for key in ["Resources", "MediaBox", "CropBox", "Rotate"] {
        if let Some(v) = dict.get(key) {
            here.insert(key.to_string(), v.clone());
        }
    }
    match dict.get("Kids").map(|k| file.resolve(k)) {
        Some(Obj::Array(kids)) => {
            for kid in &kids {
                walk(file, kid, &here, out, seen, depth + 1);
            }
        }
        _ => {
            for (k, v) in dict {
                here.entry(k.clone()).or_insert_with(|| v.clone());
            }
            if let Some(v) = dict.get("Contents") {
                here.insert("Contents".to_string(), v.clone());
            }
            out.push(here);
        }
    }
}

/// The file's layers (optional content groups) by object number, and
/// each in order with whether the file shows it.
fn layers(file: &PdfFile) -> (HashMap<u32, usize>, Vec<PdfLayer>) {
    let mut by_ref = HashMap::new();
    let mut list = Vec::new();
    let Some(root) = file.trailer.get("Root").map(|r| file.resolve(r)) else {
        return (by_ref, list);
    };
    let Some(catalog) = root.dict() else {
        return (by_ref, list);
    };
    let props = file.entry(catalog, "OCProperties");
    let Some(props) = props.dict() else {
        return (by_ref, list);
    };
    let off: HashSet<u32> = match file.entry(props, "D").dict().map(|d| file.entry(d, "OFF")) {
        Some(Obj::Array(items)) => items
            .iter()
            .filter_map(|o| match o {
                Obj::Ref(n, _) => Some(*n),
                _ => None,
            })
            .collect(),
        _ => HashSet::new(),
    };
    if let Obj::Array(groups) = file.entry(props, "OCGs") {
        for g in &groups {
            let Obj::Ref(n, _) = g else {
                continue;
            };
            if by_ref.contains_key(n) {
                continue;
            }
            let group = file.resolve(g);
            let name = group
                .dict()
                .map(|d| file.entry(d, "Name"))
                .and_then(|o| o.string().map(text_string))
                .unwrap_or_else(|| format!("Layer {}", list.len() + 1));
            by_ref.insert(*n, list.len());
            list.push(PdfLayer {
                name,
                on: !off.contains(n),
            });
        }
    }
    (by_ref, list)
}

/// How many pages a PDF file has.
pub fn page_count(data: Vec<u8>) -> Result<usize, String> {
    let file = PdfFile::parse(data)?;
    Ok(pages(&file).len())
}

/// A page of a PDF file (`page` from 1) as paths; refused in words for
/// what is no PDF file, an encrypted one or a page it does not have.
pub fn read_page(data: Vec<u8>, page: usize) -> Result<PdfPage, String> {
    let file = PdfFile::parse(data)?;
    let all = pages(&file);
    if all.is_empty() {
        return Err("The PDF file has no pages MitCad can read.".to_string());
    }
    let Some(leaf) = page.checked_sub(1).and_then(|i| all.get(i)) else {
        return Err(format!(
            "The PDF file has {} {}: there is no page {page}.",
            all.len(),
            if all.len() == 1 { "page" } else { "pages" }
        ));
    };
    let boxed = |key: &str| {
        let v = leaf.get(key).map(|o| numbers(&file, o)).unwrap_or_default();
        (v.len() == 4).then(|| {
            [
                v[0].min(v[2]),
                v[1].min(v[3]),
                v[0].max(v[2]),
                v[1].max(v[3]),
            ]
        })
    };
    let media = boxed("MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let shown = boxed("CropBox").unwrap_or(media);
    let (w, h) = (shown[2] - shown[0], shown[3] - shown[1]);
    if !(w > 0.0 && h > 0.0) {
        return Err("The PDF page has no size.".to_string());
    }
    let rotate = leaf
        .get("Rotate")
        .and_then(|o| file.resolve(o).num())
        .map_or(0, |r| (r as i64).rem_euclid(360) / 90 * 90);
    // The page's points to millimetres on the page as shown.
    let s = MM_PER_POINT;
    let shift: Map = [1.0, 0.0, 0.0, 1.0, -shown[0], -shown[1]];
    let turn: Map = match rotate {
        90 => [0.0, -1.0, 1.0, 0.0, 0.0, w],
        180 => [-1.0, 0.0, 0.0, -1.0, w, h],
        270 => [0.0, 1.0, -1.0, 0.0, h, 0.0],
        _ => IDENTITY,
    };
    let size = if rotate % 180 == 90 {
        [h * s, w * s]
    } else {
        [w * s, h * s]
    };
    let to_mm = concat(&concat(&shift, &turn), &[s, 0.0, 0.0, s, 0.0, 0.0]);
    let (by_ref, layer_list) = layers(&file);
    let resources = leaf
        .get("Resources")
        .map(|r| file.resolve(r))
        .and_then(|r| r.dict().cloned())
        .unwrap_or_default();
    let content = leaf
        .get("Contents")
        .map(|c| file.stream_bytes(c))
        .unwrap_or_default();
    let page_ring = vec![
        [shown[0], shown[1]],
        [shown[2], shown[1]],
        [shown[2], shown[3]],
        [shown[0], shown[3]],
    ];
    let mut run = Run {
        file: &file,
        layers: by_ref,
        to_mm,
        page_area: ClipArea::of(&[page_ring], false),
        out: Vec::new(),
        runs: Vec::new(),
        rasters: Vec::new(),
        points: 0,
        image_bytes: 0,
        texts: 0,
        images: 0,
        shadings: 0,
        reasons: Vec::new(),
        truncated: false,
        fonts: HashMap::new(),
        decoded: HashMap::new(),
        kept_images: HashSet::new(),
    };
    let mut state = State::default();
    run.content(&content, &resources, &mut state, None, 0);
    let mut out = PdfPage {
        size,
        pages: all.len(),
        layers: layer_list,
        paths: run.out,
        texts: run.texts,
        images: run.images,
        truncated: run.truncated,
        key: 0,
        runs: run.runs,
        rasters: run.rasters,
        shadings: run.shadings,
        reasons: run.reasons,
    };
    out.key = content_key(&out);
    Ok(out)
}

/// A key of a page's content, for the views' tiles.
fn content_key(page: &PdfPage) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    page.size[0].to_bits().hash(&mut h);
    page.size[1].to_bits().hash(&mut h);
    page.paths.len().hash(&mut h);
    for p in &page.paths {
        (p.layer, p.stroke, p.fill, p.even_odd, p.width.to_bits()).hash(&mut h);
        for part in &p.parts {
            for v in part {
                v.to_bits().hash(&mut h);
            }
        }
    }
    for t in &page.runs {
        (t.layer, t.order, &t.text, &t.font, t.color, t.outlined).hash(&mut h);
        for v in t.at.iter().chain(&t.along).chain(&t.up) {
            v.to_bits().hash(&mut h);
        }
    }
    for i in &page.rasters {
        (i.layer, i.order, &i.id).hash(&mut h);
        for v in i.at.iter().chain(&i.u).chain(&i.v) {
            v.to_bits().hash(&mut h);
        }
        for ring in &i.clip {
            for v in ring {
                v.to_bits().hash(&mut h);
            }
        }
    }
    h.finish()
}

/// The clip of the graphics state.
#[derive(Clone, Debug)]
enum Clip {
    None,
    /// Nothing is left inside it.
    Empty,
    Area(Rc<ClipArea>),
}

/// A color space being painted with: its space (None: by the count of
/// the operands, a device space) and a pattern set.
#[derive(Clone, Debug, Default)]
struct Paint {
    space: Option<Rc<ColorSpace>>,
    pattern: Option<Obj>,
}

/// The graphics state the paths take.
#[derive(Clone)]
struct State {
    ctm: Map,
    stroke: Option<[u8; 3]>,
    fill: Option<[u8; 3]>,
    stroke_paint: Paint,
    fill_paint: Paint,
    width: f64,
    /// The dash pattern and its phase; empty: solid.
    dash: Rc<(Vec<f64>, f64)>,
    clip: Clip,
    /// A Type 3 glyph's own colors are not used (`d1`).
    uncolored: bool,
    font: Option<Rc<Font>>,
    size: f64,
    char_space: f64,
    word_space: f64,
    /// Horizontal scaling, 1 as is.
    stretch: f64,
    leading: f64,
    rise: f64,
    mode: u8,
}

impl Default for State {
    fn default() -> Self {
        State {
            ctm: IDENTITY,
            stroke: Some([0, 0, 0]),
            fill: Some([0, 0, 0]),
            stroke_paint: Paint::default(),
            fill_paint: Paint::default(),
            width: 1.0,
            dash: Rc::new((Vec::new(), 0.0)),
            clip: Clip::None,
            uncolored: false,
            font: None,
            size: 0.0,
            char_space: 0.0,
            word_space: 0.0,
            stretch: 1.0,
            leading: 0.0,
            rise: 0.0,
            mode: 0,
        }
    }
}

/// The path being built, in the page's points.
#[derive(Default)]
struct Path {
    parts: Vec<(Vec<P2>, bool)>,
    current: Vec<P2>,
    start: P2,
}

impl Path {
    fn last(&self) -> Option<P2> {
        self.current.last().copied()
    }

    fn move_to(&mut self, p: P2) {
        self.end_part(false);
        self.current.push(p);
        self.start = p;
    }

    fn line_to(&mut self, p: P2) {
        if self.current.is_empty() {
            self.current.push(self.start);
        }
        self.current.push(p);
    }

    fn close(&mut self) {
        if self.current.is_empty() {
            return;
        }
        let start = self.current[0];
        self.end_part(true);
        self.current.push(start);
        self.start = start;
    }

    fn end_part(&mut self, closed: bool) {
        let mut part = std::mem::take(&mut self.current);
        if part.len() >= 2 {
            if closed && part.first() != part.last() {
                part.push(part[0]);
            }
            self.parts.push((part, closed));
        }
    }

    fn take(&mut self) -> Vec<(Vec<P2>, bool)> {
        self.end_part(false);
        std::mem::take(&mut self.parts)
    }
}

/// Points along a cubic Bézier from `p0` (not included), within
/// `tolerance`.
pub(crate) fn bezier(p0: P2, p1: P2, p2: P2, p3: P2, tolerance: f64, out: &mut Vec<P2>) {
    let d = |a: P2, b: P2| (b[0] - a[0]).hypot(b[1] - a[1]);
    let length = d(p0, p1) + d(p1, p2) + d(p2, p3);
    let n = if length.is_finite() && tolerance > 0.0 {
        ((length / tolerance).sqrt().ceil() as usize).clamp(1, 64)
    } else {
        1
    };
    for i in 1..=n {
        let t = i as f64 / n as f64;
        let u = 1.0 - t;
        let (a, b, c, e) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        out.push([
            a * p0[0] + b * p1[0] + c * p2[0] + e * p3[0],
            a * p0[1] + b * p1[1] + c * p2[1] + e * p3[1],
        ]);
    }
}

/// A part's points as a ring (closed or not: a fill closes it), its
/// repeated last point left out.
fn ring_of(points: &[P2]) -> Ring {
    let mut r = points.to_vec();
    if r.len() >= 2 && r.first() == r.last() {
        r.pop();
    }
    r
}

/// A text object being run (`BT` to `ET`).
#[derive(Default)]
struct TextObj {
    tm: Map,
    tlm: Map,
    /// Glyph outlines that clip, in the page's points (modes 4 to 7).
    clip: Vec<Ring>,
    /// Some of its texts are not drawn.
    left_out: bool,
}

/// A text drawn in a font MitCad has, being gathered.
struct Gathered {
    /// The text matrix it starts at.
    tm: Map,
    text: String,
    /// How far it reaches along its baseline, in text space.
    advance: f64,
}

/// A page's content being run.
struct Run<'f> {
    file: &'f PdfFile,
    layers: HashMap<u32, usize>,
    to_mm: Map,
    /// The page's box, what `sh` paints without a clip.
    page_area: Option<ClipArea>,
    out: Vec<PdfPath>,
    runs: Vec<PdfText>,
    rasters: Vec<PdfImage>,
    points: usize,
    image_bytes: usize,
    texts: usize,
    images: usize,
    shadings: usize,
    reasons: Vec<String>,
    truncated: bool,
    fonts: HashMap<u32, Option<Rc<Font>>>,
    /// Images decoded, by their object and the color a stencil paints.
    decoded: HashMap<(u32, [u8; 3]), Result<Rc<Kept>, String>>,
    /// The ids of the images whose bytes the page keeps already.
    kept_images: HashSet<String>,
}

/// An image decoded, as the page keeps it.
struct Kept {
    id: String,
    data: String,
    pixels: [u32; 2],
    jpeg: bool,
    alpha: bool,
}

impl Run<'_> {
    fn note(&mut self, reason: &str) {
        if !self.reasons.iter().any(|r| r == reason) && self.reasons.len() < 6 {
            self.reasons.push(reason.to_string());
        }
    }

    /// The layer a marked content's properties name: an optional content
    /// group's, or a membership dictionary's first group's.
    fn layer_of(&self, props: &Obj, resources: &Dict) -> Option<usize> {
        let props = match props {
            Obj::Name(n) => {
                let all = self.file.entry(resources, "Properties");
                all.dict()?.get(n.as_str())?.clone()
            }
            other => other.clone(),
        };
        let number = |o: &Obj| match o {
            Obj::Ref(n, _) => Some(*n),
            _ => None,
        };
        if let Some(n) = number(&props)
            && let Some(i) = self.layers.get(&n)
        {
            return Some(*i);
        }
        let dict = self.file.resolve(&props);
        let groups = dict.dict()?.get("OCGs")?.clone();
        match groups {
            Obj::Ref(n, _) => self.layers.get(&n).copied(),
            Obj::Array(items) => items
                .iter()
                .find_map(|i| number(i).and_then(|n| self.layers.get(&n).copied())),
            _ => None,
        }
    }

    /// Points of the page in millimetres, flat and rounded.
    fn flat_mm(&self, points: &[P2], close: bool) -> Vec<f64> {
        let mut v: Vec<f64> = Vec::with_capacity(points.len() * 2 + 2);
        for q in points {
            let m = apply(&self.to_mm, *q);
            v.push(round(m[0]));
            v.push(round(m[1]));
        }
        if close && points.len() >= 2 && points.first() != points.last() {
            let m = apply(&self.to_mm, points[0]);
            v.push(round(m[0]));
            v.push(round(m[1]));
        }
        v
    }

    /// Whether `count` more points fit; marks the page cut short if not.
    fn room(&mut self, count: usize) -> bool {
        if self.truncated {
            return false;
        }
        if self.points + count > MAX_POINTS {
            self.truncated = true;
            return false;
        }
        self.points += count;
        true
    }

    /// Adds a path of the page as it is.
    fn push(
        &mut self,
        parts: Vec<Vec<P2>>,
        stroke: Option<[u8; 3]>,
        fill: Option<[u8; 3]>,
        even_odd: bool,
        width: f64,
        layer: Option<usize>,
    ) {
        if parts.is_empty() || (stroke.is_none() && fill.is_none()) {
            return;
        }
        let count: usize = parts.iter().map(Vec::len).sum();
        if !self.room(count) {
            return;
        }
        let flat: Vec<Vec<f64>> = parts
            .iter()
            .filter(|p| p.len() >= 2)
            .map(|p| self.flat_mm(p, fill.is_some()))
            .collect();
        if flat.is_empty() {
            return;
        }
        self.out.push(PdfPath {
            layer: layer.map(|l| l as u32),
            stroke,
            fill,
            even_odd: fill.is_some() && even_odd,
            width: round(width),
            parts: flat,
        });
    }

    /// The clip's rings in millimetres, flat; empty when not clipped.
    fn clip_mm(&self, clip: &Clip) -> Vec<Vec<f64>> {
        match clip {
            Clip::Area(a) => a.rings.iter().map(|r| self.flat_mm(r, true)).collect(),
            _ => Vec::new(),
        }
    }

    /// Adds a painted path: filled (with its color or its shading
    /// pattern) within the clip, stroked in its dashes within the clip.
    #[allow(clippy::too_many_arguments)]
    fn paint(
        &mut self,
        parts: Vec<(Vec<P2>, bool)>,
        state: &State,
        stroke: bool,
        fill: bool,
        even_odd: bool,
        layer: Option<usize>,
        resources: &Dict,
    ) {
        if self.truncated || parts.is_empty() || !(stroke || fill) {
            return;
        }
        if matches!(state.clip, Clip::Empty) {
            return;
        }
        let scale = (state.ctm[0] * state.ctm[3] - state.ctm[1] * state.ctm[2])
            .abs()
            .sqrt();
        let width = (state.width * scale * MM_PER_POINT).max(0.0);
        let fill_pattern = fill && state.fill_paint.pattern.is_some();
        let stroke_pattern = stroke && state.stroke_paint.pattern.is_some();
        let dashed = stroke && !state.dash.0.is_empty();
        let clipped = matches!(state.clip, Clip::Area(_));
        if !clipped && !dashed && !fill_pattern && !stroke_pattern {
            // As the page has it: one path.
            let parts: Vec<Vec<P2>> = parts.into_iter().map(|(p, _)| p).collect();
            self.push(
                parts,
                if stroke { state.stroke } else { None },
                if fill { state.fill } else { None },
                even_odd,
                width,
                layer,
            );
            return;
        }
        if fill {
            let rings: Vec<Ring> = parts
                .iter()
                .filter(|(p, _)| p.len() >= 3)
                .map(|(p, _)| ring_of(p))
                .filter(|r| r.len() >= 3)
                .collect();
            if fill_pattern {
                self.pattern_fill(&rings, even_odd, state, layer, resources);
            } else if let Some(color) = state.fill {
                let (rings, rule) = match &state.clip {
                    Clip::Area(a) => a.cut_fill(rings, even_odd),
                    _ => (rings, even_odd),
                };
                self.push(rings, None, Some(color), rule, 0.0, layer);
            }
        }
        if stroke {
            if stroke_pattern {
                // A stroke painted with a pattern's colors.
                self.shadings += 1;
                self.note("a line is painted with a pattern");
                return;
            }
            let Some(color) = state.stroke else {
                return;
            };
            // Dashes measured in the user space the pattern is given in.
            let linear = [
                state.ctm[0],
                state.ctm[1],
                state.ctm[2],
                state.ctm[3],
                0.0,
                0.0,
            ];
            let back = invert(&linear);
            let length = |a: P2, b: P2| {
                let d = [b[0] - a[0], b[1] - a[1]];
                match &back {
                    Some(m) => {
                        let u = apply(m, d);
                        u[0].hypot(u[1])
                    }
                    None => d[0].hypot(d[1]),
                }
            };
            let mut pieces: Vec<Vec<P2>> = Vec::new();
            for (p, _) in &parts {
                let dashes = if dashed {
                    dash(p, &state.dash.0, state.dash.1, length)
                } else {
                    vec![p.clone()]
                };
                for d in dashes {
                    match &state.clip {
                        Clip::Area(a) => pieces.extend(a.cut_stroke(&d)),
                        _ => pieces.push(d),
                    }
                }
            }
            self.push(pieces, Some(color), None, false, width, layer);
        }
    }

    /// A fill with a shading pattern: the shading painted within the
    /// path and the clip.
    fn pattern_fill(
        &mut self,
        rings: &[Ring],
        even_odd: bool,
        state: &State,
        layer: Option<usize>,
        resources: &Dict,
    ) {
        let Some(pattern) = state.fill_paint.pattern.clone() else {
            return;
        };
        let p = self.file.resolve(&pattern);
        let Some(pd) = p.dict().cloned() else {
            return;
        };
        if self.file.entry(&pd, "PatternType").num() != Some(2.0) {
            // A tiling pattern: its cells are not drawn.
            self.shadings += 1;
            self.note("an area is filled with a repeated pattern");
            return;
        }
        let Some(area) = ClipArea::of(rings, even_odd) else {
            return;
        };
        let area = match &state.clip {
            Clip::Area(c) => match area.and(c) {
                Some(a) => a,
                None => return,
            },
            _ => area,
        };
        let m = numbers(self.file, pd.get("Matrix").unwrap_or(&Obj::Null));
        let matrix: Map = if m.len() == 6 {
            [m[0], m[1], m[2], m[3], m[4], m[5]]
        } else {
            IDENTITY
        };
        // The pattern's space is the page's default space.
        let shading = pd.get("Shading").cloned().unwrap_or(Obj::Null);
        self.shade(&shading, &matrix, &area, layer, resources);
    }

    /// A shading painted within an area.
    fn shade(
        &mut self,
        shading: &Obj,
        to_page: &Map,
        area: &ClipArea,
        layer: Option<usize>,
        resources: &Dict,
    ) {
        let tolerance = FLATNESS / MM_PER_POINT;
        match pdf_shading::shade(self.file, shading, resources, to_page, area, tolerance) {
            Ok(pieces) => {
                for (rings, color) in pieces {
                    self.push(rings, None, Some(color), true, 0.0, layer);
                    if self.truncated {
                        return;
                    }
                }
            }
            Err(e) => {
                self.shadings += 1;
                self.note(&e);
            }
        }
    }

    /// The color a paint's operands give; None to keep the one there is.
    /// A pattern's name is looked up among the resources' patterns.
    fn set_color(
        &self,
        paint: &mut Paint,
        operands: &[Obj],
        nums: &[f64],
        resources: &Dict,
    ) -> Option<Option<[u8; 3]>> {
        match paint.space.as_deref() {
            Some(ColorSpace::Pattern(under)) => {
                paint.pattern = match operands.last() {
                    Some(Obj::Name(n)) => {
                        let all = self.file.entry(resources, "Pattern");
                        all.dict().and_then(|d| d.get(n.as_str())).cloned()
                    }
                    _ => None,
                };
                under.as_ref().map(|u| u.rgb(nums))
            }
            Some(space) => Some(space.rgb(nums)),
            None => color_of(nums).map(Some),
        }
    }

    /// Runs a content stream with its resources; `layer` the layer of the
    /// form it is run for.
    fn content(
        &mut self,
        bytes: &[u8],
        resources: &Dict,
        state: &mut State,
        layer: Option<usize>,
        depth: usize,
    ) {
        let mut lex = Lexer::new(bytes, 0);
        let mut operands: Vec<Obj> = Vec::new();
        let mut saved: Vec<State> = Vec::new();
        let mut marked: Vec<Option<usize>> = Vec::new();
        let mut path = Path::default();
        let tolerance = FLATNESS / MM_PER_POINT;
        let mut text = TextObj::default();
        let mut in_text = false;
        // A clip set by `W` or `W*` for the next painting.
        let mut clip_next: Option<bool> = None;
        loop {
            if self.truncated {
                return;
            }
            lex.skip_white();
            if lex.pos >= bytes.len() {
                break;
            }
            let back = lex.pos;
            if let Some(o) = lex.object() {
                operands.push(o);
                if operands.len() > 64 {
                    operands.remove(0);
                }
                continue;
            }
            lex.pos = back;
            let Some(tok) = lex.token() else {
                break;
            };
            let Tok::Word(op) = tok else {
                continue;
            };
            let nums: Vec<f64> = operands.iter().filter_map(Obj::num).collect();
            let n = |i: usize| nums.get(i).copied().unwrap_or(0.0);
            let here = |state: &State, x: f64, y: f64| apply(&state.ctm, [x, y]);
            let current_layer = marked.iter().rev().find_map(|l| *l).or(layer);
            let painting = matches!(
                op.as_slice(),
                b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n"
            );
            let mut parts_painted: Option<Vec<(Vec<P2>, bool)>> = None;
            match op.as_slice() {
                b"q" => saved.push(state.clone()),
                b"Q" => {
                    if let Some(s) = saved.pop() {
                        *state = s;
                    }
                }
                b"cm" if nums.len() >= 6 => {
                    let m = [n(0), n(1), n(2), n(3), n(4), n(5)];
                    state.ctm = concat(&m, &state.ctm);
                }
                b"w" if !nums.is_empty() => state.width = n(0),
                b"d" => {
                    if let Some(Obj::Array(a)) = operands.first() {
                        let pattern: Vec<f64> = a
                            .iter()
                            .filter_map(|o| self.file.resolve(o).num())
                            .collect();
                        let phase = operands.get(1).and_then(Obj::num).unwrap_or(0.0);
                        state.dash = Rc::new((pattern, phase));
                    }
                }
                b"m" if nums.len() >= 2 => path.move_to(here(state, n(0), n(1))),
                b"l" if nums.len() >= 2 => path.line_to(here(state, n(0), n(1))),
                b"c" if nums.len() >= 6 => {
                    let p0 = path.last().unwrap_or(path.start);
                    let mut pts = Vec::new();
                    bezier(
                        p0,
                        here(state, n(0), n(1)),
                        here(state, n(2), n(3)),
                        here(state, n(4), n(5)),
                        tolerance,
                        &mut pts,
                    );
                    for p in pts {
                        path.line_to(p);
                    }
                }
                b"v" if nums.len() >= 4 => {
                    let p0 = path.last().unwrap_or(path.start);
                    let mut pts = Vec::new();
                    bezier(
                        p0,
                        p0,
                        here(state, n(0), n(1)),
                        here(state, n(2), n(3)),
                        tolerance,
                        &mut pts,
                    );
                    for p in pts {
                        path.line_to(p);
                    }
                }
                b"y" if nums.len() >= 4 => {
                    let p0 = path.last().unwrap_or(path.start);
                    let end = here(state, n(2), n(3));
                    let mut pts = Vec::new();
                    bezier(p0, here(state, n(0), n(1)), end, end, tolerance, &mut pts);
                    for p in pts {
                        path.line_to(p);
                    }
                }
                b"h" => path.close(),
                b"re" if nums.len() >= 4 => {
                    let (x, y, w, h) = (n(0), n(1), n(2), n(3));
                    path.move_to(here(state, x, y));
                    path.line_to(here(state, x + w, y));
                    path.line_to(here(state, x + w, y + h));
                    path.line_to(here(state, x, y + h));
                    path.close();
                }
                b"W" => clip_next = Some(false),
                b"W*" => clip_next = Some(true),
                b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n" => {
                    let op = op.as_slice();
                    if matches!(op, b"s" | b"b" | b"b*") {
                        path.close();
                    }
                    let parts = path.take();
                    let stroke = matches!(op, b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*");
                    let fill = matches!(op, b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*");
                    let even_odd = matches!(op, b"f*" | b"B*" | b"b*");
                    if clip_next.is_some() {
                        parts_painted = Some(parts.clone());
                    }
                    self.paint(
                        parts,
                        state,
                        stroke,
                        fill,
                        even_odd,
                        current_layer,
                        resources,
                    );
                }
                _ if state.uncolored
                    && matches!(
                        op.as_slice(),
                        b"G" | b"g"
                            | b"RG"
                            | b"rg"
                            | b"K"
                            | b"k"
                            | b"CS"
                            | b"cs"
                            | b"SC"
                            | b"SCN"
                            | b"sc"
                            | b"scn"
                    ) => {}
                b"G" => {
                    state.stroke = Some(gray(n(0)));
                    state.stroke_paint = Paint::default();
                }
                b"g" => {
                    state.fill = Some(gray(n(0)));
                    state.fill_paint = Paint::default();
                }
                b"RG" if nums.len() >= 3 => {
                    state.stroke = color_of(&nums[..3]);
                    state.stroke_paint = Paint::default();
                }
                b"rg" if nums.len() >= 3 => {
                    state.fill = color_of(&nums[..3]);
                    state.fill_paint = Paint::default();
                }
                b"K" if nums.len() >= 4 => {
                    state.stroke = color_of(&nums[..4]);
                    state.stroke_paint = Paint::default();
                }
                b"k" if nums.len() >= 4 => {
                    state.fill = color_of(&nums[..4]);
                    state.fill_paint = Paint::default();
                }
                b"CS" | b"cs" => {
                    let space = operands
                        .last()
                        .and_then(|o| ColorSpace::parse(self.file, o, resources))
                        .map(Rc::new);
                    let color = match space.as_deref() {
                        Some(ColorSpace::Pattern(_)) => None,
                        Some(s) => s.rgb(&s.initial()),
                        None => Some([0, 0, 0]),
                    };
                    let paint = Paint {
                        space,
                        pattern: None,
                    };
                    if op.as_slice() == b"CS" {
                        state.stroke = color;
                        state.stroke_paint = paint;
                    } else {
                        state.fill = color;
                        state.fill_paint = paint;
                    }
                }
                b"SC" | b"SCN" => {
                    let mut paint = state.stroke_paint.clone();
                    if let Some(c) = self.set_color(&mut paint, &operands, &nums, resources) {
                        state.stroke = c;
                    }
                    state.stroke_paint = paint;
                }
                b"sc" | b"scn" => {
                    let mut paint = state.fill_paint.clone();
                    if let Some(c) = self.set_color(&mut paint, &operands, &nums, resources) {
                        state.fill = c;
                    }
                    state.fill_paint = paint;
                }
                b"gs" => {
                    if let Some(Obj::Name(name)) = operands.last() {
                        self.ext_state(name, resources, state);
                    }
                }
                b"sh" => {
                    if let Some(Obj::Name(name)) = operands.last() {
                        let all = self.file.entry(resources, "Shading");
                        let found = all.dict().and_then(|d| d.get(name.as_str())).cloned();
                        let area = match &state.clip {
                            Clip::Area(a) => Some((**a).clone()),
                            Clip::Empty => None,
                            Clip::None => self.page_area.clone(),
                        };
                        if let (Some(found), Some(area)) = (found, area) {
                            let ctm = state.ctm;
                            self.shade(&found, &ctm, &area, current_layer, resources);
                        }
                    }
                }
                b"BMC" => marked.push(None),
                b"BDC" => {
                    let is_oc = matches!(operands.first(), Some(Obj::Name(t)) if t == "OC");
                    let found = if is_oc {
                        operands.get(1).and_then(|p| self.layer_of(p, resources))
                    } else {
                        None
                    };
                    marked.push(found);
                }
                b"EMC" => {
                    marked.pop();
                }
                b"BT" => {
                    in_text = true;
                    text = TextObj {
                        tm: IDENTITY,
                        tlm: IDENTITY,
                        ..TextObj::default()
                    };
                }
                b"ET" => {
                    if in_text {
                        if text.left_out {
                            self.texts += 1;
                        }
                        if !text.clip.is_empty() {
                            let rings = std::mem::take(&mut text.clip);
                            intersect_clip(state, &rings, false);
                        }
                    }
                    in_text = false;
                }
                b"Tf" => {
                    if let Some(Obj::Name(name)) = operands.first() {
                        state.font = self.font(name, resources);
                    }
                    state.size = n(0);
                }
                b"Tc" => state.char_space = n(0),
                b"Tw" => state.word_space = n(0),
                b"Tz" => state.stretch = n(0) / 100.0,
                b"TL" => state.leading = n(0),
                b"Ts" => state.rise = n(0),
                b"Tr" => state.mode = n(0).clamp(0.0, 7.0) as u8,
                b"Td" | b"TD" if nums.len() >= 2 => {
                    if op.as_slice() == b"TD" {
                        state.leading = -n(1);
                    }
                    text.tlm = concat(&[1.0, 0.0, 0.0, 1.0, n(0), n(1)], &text.tlm);
                    text.tm = text.tlm;
                }
                b"Tm" if nums.len() >= 6 => {
                    text.tlm = [n(0), n(1), n(2), n(3), n(4), n(5)];
                    text.tm = text.tlm;
                }
                b"T*" => {
                    text.tlm = concat(&[1.0, 0.0, 0.0, 1.0, 0.0, -state.leading], &text.tlm);
                    text.tm = text.tlm;
                }
                b"Tj" | b"'" | b"\"" | b"TJ" => {
                    if op.as_slice() == b"\"" && nums.len() >= 2 {
                        state.word_space = n(0);
                        state.char_space = n(1);
                    }
                    if matches!(op.as_slice(), b"'" | b"\"") {
                        text.tlm = concat(&[1.0, 0.0, 0.0, 1.0, 0.0, -state.leading], &text.tlm);
                        text.tm = text.tlm;
                    }
                    let items: Vec<Obj> = match (op.as_slice(), operands.last()) {
                        (b"TJ", Some(Obj::Array(a))) => a.clone(),
                        (_, Some(s @ Obj::Str(_))) => vec![s.clone()],
                        _ => Vec::new(),
                    };
                    self.show(&items, &mut text, state, current_layer, resources, depth);
                }
                b"d0" => {}
                b"d1" => state.uncolored = true,
                b"BI" => {
                    // An inline image: its dictionary to `ID`, its data to
                    // `EI`.
                    let mut dict = Dict::new();
                    loop {
                        lex.skip_white();
                        let at = lex.pos;
                        match lex.token() {
                            Some(Tok::Name(key)) => {
                                let value = lex.object().unwrap_or(Obj::Null);
                                dict.insert(key, value);
                            }
                            Some(Tok::Word(w)) if w == b"ID" => break,
                            None => break,
                            Some(_) => {
                                if lex.pos == at {
                                    break;
                                }
                            }
                        }
                    }
                    // One white space after `ID`.
                    lex.pos = (lex.pos + 1).min(bytes.len());
                    let dict = pdf_image::expand_inline(&dict);
                    let rest = &bytes[lex.pos..];
                    let known = self.inline_length(&dict, resources);
                    let (data_end, after) = match known {
                        Some(len) if len <= rest.len() => {
                            let tail = &rest[len..];
                            let skip = tail.iter().take_while(|b| is_white(**b)).count();
                            if tail[skip..].starts_with(b"EI") {
                                (len, len + skip + 2)
                            } else {
                                scan_ei(rest)
                            }
                        }
                        _ => scan_ei(rest),
                    };
                    let data = rest[..data_end].to_vec();
                    lex.pos += after;
                    self.image(&dict, &data, None, state, current_layer, resources);
                }
                b"Do" => {
                    if let Some(Obj::Name(name)) = operands.last() {
                        self.xobject(name, resources, state, current_layer, depth);
                    }
                }
                _ => {}
            }
            if painting {
                if let (Some(even_odd), Some(parts)) = (clip_next.take(), parts_painted) {
                    let rings: Vec<Ring> = parts
                        .iter()
                        .map(|(p, _)| ring_of(p))
                        .filter(|r| r.len() >= 3)
                        .collect();
                    intersect_clip(state, &rings, even_odd);
                }
                clip_next = None;
            }
            operands.clear();
        }
    }

    /// An extended graphics state's line width, dashes and font.
    fn ext_state(&mut self, name: &str, resources: &Dict, state: &mut State) {
        let all = self.file.entry(resources, "ExtGState");
        let Some(g) = all
            .dict()
            .and_then(|d| d.get(name))
            .map(|g| self.file.resolve(g))
        else {
            return;
        };
        let Some(g) = g.dict() else {
            return;
        };
        if let Some(lw) = g.get("LW").and_then(Obj::num) {
            state.width = lw;
        }
        if let Obj::Array(d) = self.file.entry(g, "D") {
            let pattern = d.first().map(|p| numbers(self.file, p)).unwrap_or_default();
            let phase = d
                .get(1)
                .and_then(|p| self.file.resolve(p).num())
                .unwrap_or(0.0);
            state.dash = Rc::new((pattern, phase));
        }
        if let Obj::Array(f) = self.file.entry(g, "Font")
            && let (Some(font), Some(size)) =
                (f.first(), f.get(1).and_then(|s| self.file.resolve(s).num()))
        {
            state.font = self.load_font(font);
            state.size = size;
        }
    }

    /// The font of a resource name.
    fn font(&mut self, name: &str, resources: &Dict) -> Option<Rc<Font>> {
        let all = self.file.entry(resources, "Font");
        let o = all.dict()?.get(name)?.clone();
        self.load_font(&o)
    }

    fn load_font(&mut self, o: &Obj) -> Option<Rc<Font>> {
        if let Obj::Ref(n, _) = o {
            if let Some(f) = self.fonts.get(n) {
                return f.clone();
            }
            let f = Font::load(self.file, o).map(Rc::new);
            self.fonts.insert(*n, f.clone());
            return f;
        }
        Font::load(self.file, o).map(Rc::new)
    }

    /// Shows a text's strings (and a `TJ` array's gaps).
    fn show(
        &mut self,
        items: &[Obj],
        text: &mut TextObj,
        state: &State,
        layer: Option<usize>,
        resources: &Dict,
        depth: usize,
    ) {
        let Some(font) = state.font.clone() else {
            if items
                .iter()
                .any(|i| matches!(i, Obj::Str(s) if !s.is_empty()))
            {
                text.left_out = true;
                self.note("a text's font is not one MitCad reads");
            }
            return;
        };
        let mode = state.mode;
        let invisible = mode == 3 || mode == 7;
        let (fills, strokes, clips) = (
            matches!(mode, 0 | 2 | 4 | 6),
            matches!(mode, 1 | 2 | 5 | 6),
            mode >= 4,
        );
        let outlined = font.embedded() || matches!(font.kind, super::pdf_font::Kind::Type3 { .. });
        let size = state.size;
        let stretch = state.stretch;
        let vertical = font.vertical();
        // The texts' start, for their insertion point.
        let start_tm = text.tm;
        let mut glyph_rings: Vec<Ring> = Vec::new();
        let mut gathered: Option<Gathered> = None;
        let mut shown_text = String::new();
        // The paths its letters are drawn with, and whether the file names
        // every letter drawn (mitcad#8119).
        let first_path = self.out.len() as u32;
        let mut unnamed = false;
        for item in items {
            match item {
                Obj::Num(adjust) => {
                    let shift = -adjust / 1000.0 * size;
                    let m = if vertical {
                        [1.0, 0.0, 0.0, 1.0, 0.0, shift]
                    } else {
                        [1.0, 0.0, 0.0, 1.0, shift * stretch, 0.0]
                    };
                    text.tm = concat(&m, &text.tm);
                    if adjust.abs() > 0.0
                        && let Some(g) = gathered.take()
                    {
                        self.gathered(g, &font, state, layer);
                    }
                    // A gap as wide as a space or more, for one.
                    if outlined && !vertical && *adjust <= -180.0 && !shown_text.is_empty() {
                        let spaces = (-adjust / 278.0).round().clamp(1.0, 64.0) as usize;
                        if spaces > 1 || !shown_text.ends_with(' ') {
                            shown_text.push_str(&" ".repeat(spaces));
                        }
                    }
                }
                Obj::Str(bytes) => {
                    for (code, len) in font.codes(bytes) {
                        let trm = concat(
                            &[size * stretch, 0.0, 0.0, size, 0.0, state.rise],
                            &concat(&text.tm, &state.ctm),
                        );
                        let chars = font.chars(code);
                        if let Some(c) = &chars {
                            shown_text.push_str(c);
                        }
                        if !invisible {
                            if let super::pdf_font::Kind::Type3 {
                                matrix,
                                resources: own,
                                ..
                            } = &font.kind
                            {
                                unnamed |= chars.is_none();
                                if let Some(proc) = font.type3_proc(code)
                                    && depth < MAX_FORMS
                                    && let Obj::Stream(d, raw) = self.file.resolve(&proc)
                                    && let Ok(content) = self.file.decode(&d, &raw)
                                {
                                    let mut inner = state.clone();
                                    inner.ctm = concat(matrix, &trm);
                                    inner.uncolored = false;
                                    let res = own.clone().unwrap_or_else(|| resources.clone());
                                    self.content(&content, &res, &mut inner, layer, depth + 1);
                                }
                            } else if outlined {
                                let scale = (trm[0] * trm[3] - trm[1] * trm[2]).abs().sqrt();
                                let tolerance = FLATNESS / MM_PER_POINT / scale.max(1e-12);
                                if let Some(rings) = font.glyph(code, tolerance) {
                                    unnamed |= chars.is_none() && !rings.is_empty();
                                    let shift = if vertical {
                                        let [_, vx, vy] = font.vertical_metrics(code);
                                        [-vx, -vy]
                                    } else {
                                        [0.0, 0.0]
                                    };
                                    for r in rings.iter() {
                                        glyph_rings.push(
                                            r.iter()
                                                .map(|p| {
                                                    apply(&trm, [p[0] + shift[0], p[1] + shift[1]])
                                                })
                                                .collect(),
                                        );
                                    }
                                }
                            } else {
                                match chars {
                                    Some(c) => {
                                        let g = gathered.get_or_insert_with(|| Gathered {
                                            tm: text.tm,
                                            text: String::new(),
                                            advance: 0.0,
                                        });
                                        g.text.push_str(&c);
                                    }
                                    None => {
                                        text.left_out = true;
                                        self.note("a text's characters are not named by its font");
                                        if let Some(g) = gathered.take() {
                                            self.gathered(g, &font, state, layer);
                                        }
                                    }
                                }
                            }
                        }
                        // On to the next glyph.
                        let word = if len == 1 && code == 32 {
                            state.word_space
                        } else {
                            0.0
                        };
                        if vertical {
                            let [w1, _, _] = font.vertical_metrics(code);
                            let ty = w1 * size + state.char_space + word;
                            text.tm = concat(&[1.0, 0.0, 0.0, 1.0, 0.0, ty], &text.tm);
                            // A vertical text in a font MitCad has: each
                            // glyph its own.
                            if let Some(g) = gathered.take() {
                                let mut g = g;
                                g.advance = font.width(code) * size;
                                self.gathered(g, &font, state, layer);
                            }
                        } else {
                            let tx = (font.width(code) * size + state.char_space + word) * stretch;
                            if let Some(g) = gathered.as_mut() {
                                g.advance += tx;
                            }
                            text.tm = concat(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], &text.tm);
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(g) = gathered.take() {
            self.gathered(g, &font, state, layer);
        }
        if invisible {
            return;
        }
        // The glyphs' outlines: filled, stroked, clipping.
        if !glyph_rings.is_empty() {
            let parts: Vec<(Vec<P2>, bool)> = glyph_rings
                .iter()
                .map(|r| {
                    let mut closed = r.clone();
                    if let Some(f) = r.first() {
                        closed.push(*f);
                    }
                    (closed, true)
                })
                .collect();
            if fills || strokes {
                self.paint(parts, state, strokes, fills, true, layer, resources);
            }
            if clips {
                text.clip.extend(glyph_rings);
            }
        }
        // The insertion point of a text drawn as outlines.
        if outlined && (unnamed || !shown_text.trim().is_empty()) {
            let base = concat(
                &[1.0, 0.0, 0.0, 1.0, 0.0, state.rise],
                &concat(&start_tm, &state.ctm),
            );
            let end_base = concat(
                &[1.0, 0.0, 0.0, 1.0, 0.0, state.rise],
                &concat(&text.tm, &state.ctm),
            );
            let at = apply(&base, [0.0, 0.0]);
            let end = apply(&end_base, [0.0, 0.0]);
            let up = apply(&base, [0.0, size]);
            let color = if fills { state.fill } else { state.stroke };
            let before = self.runs.len();
            let end_path = self.out.len() as u32;
            self.add_text(
                at,
                end,
                up,
                shown_text,
                &font,
                color.unwrap_or([0, 0, 0]),
                true,
                &state.clip,
                layer,
            );
            if let Some(run) = self.runs.get_mut(before) {
                run.glyphs = Some([first_path, end_path]);
                run.unnamed = unnamed;
            }
        }
    }

    /// A text gathered in a font MitCad has, added.
    fn gathered(&mut self, g: Gathered, font: &Font, state: &State, layer: Option<usize>) {
        if g.text.trim().is_empty() {
            return;
        }
        let base = concat(
            &[1.0, 0.0, 0.0, 1.0, 0.0, state.rise],
            &concat(&g.tm, &state.ctm),
        );
        let at = apply(&base, [0.0, 0.0]);
        let end = apply(&base, [g.advance, 0.0]);
        let up = apply(&base, [0.0, state.size]);
        let fills = matches!(state.mode, 0 | 2 | 4 | 6);
        let color = if fills { state.fill } else { state.stroke };
        let Some(color) = color else {
            return;
        };
        self.add_text(at, end, up, g.text, font, color, false, &state.clip, layer);
    }

    #[allow(clippy::too_many_arguments)]
    fn add_text(
        &mut self,
        at: P2,
        end: P2,
        up: P2,
        text: String,
        font: &Font,
        color: [u8; 3],
        outlined: bool,
        clip: &Clip,
        layer: Option<usize>,
    ) {
        if matches!(clip, Clip::Empty) {
            return;
        }
        let (a, e, u) = (
            apply(&self.to_mm, at),
            apply(&self.to_mm, end),
            apply(&self.to_mm, up),
        );
        if !self.room(4) {
            return;
        }
        let r2 = |p: [f64; 2]| [round(p[0]), round(p[1])];
        self.runs.push(PdfText {
            layer: layer.map(|l| l as u32),
            order: self.out.len() as u32,
            at: r2(a),
            along: r2([e[0] - a[0], e[1] - a[1]]),
            up: r2([u[0] - a[0], u[1] - a[1]]),
            text,
            font: font.name.clone(),
            bold: font.bold,
            italic: font.italic,
            cap: font.cap,
            color,
            outlined,
            glyphs: None,
            unnamed: false,
            clip: self.clip_mm(clip),
        });
    }

    /// The length of an inline image's data when it is not compressed.
    fn inline_length(&self, dict: &Dict, resources: &Dict) -> Option<usize> {
        if dict.contains_key("Filter") {
            return None;
        }
        let w = dict.get("Width").and_then(Obj::num)? as usize;
        let h = dict.get("Height").and_then(Obj::num)? as usize;
        let stencil = matches!(dict.get("ImageMask"), Some(Obj::Bool(true)));
        let (n, bits) = if stencil {
            (1, 1)
        } else {
            let space = dict
                .get("ColorSpace")
                .and_then(|c| ColorSpace::parse(self.file, c, resources))?;
            let bits = dict
                .get("BitsPerComponent")
                .and_then(Obj::num)
                .unwrap_or(8.0) as usize;
            (space.components(), bits)
        };
        Some((w * n * bits).div_ceil(8) * h)
    }

    /// An image painted in the unit square of the current transform.
    fn image(
        &mut self,
        dict: &Dict,
        data: &[u8],
        object: Option<u32>,
        state: &State,
        layer: Option<usize>,
        resources: &Dict,
    ) {
        if matches!(state.clip, Clip::Empty) {
            return;
        }
        let fill = state.fill.unwrap_or([0, 0, 0]);
        let decoded = match object.and_then(|n| self.decoded.get(&(n, fill)).cloned()) {
            Some(d) => d,
            None => {
                let made = pdf_image::decode(self.file, dict, data, resources, fill)
                    .map(|d| Rc::new(keep_of(d)));
                if let Some(n) = object {
                    self.decoded.insert((n, fill), made.clone());
                }
                made
            }
        };
        let kept = match decoded {
            Ok(k) => k,
            Err(e) => {
                self.images += 1;
                self.note(&e);
                return;
            }
        };
        let first = self.kept_images.insert(kept.id.clone());
        if first {
            if self.image_bytes + kept.data.len() > MAX_IMAGE_BYTES {
                self.kept_images.remove(&kept.id);
                self.images += 1;
                self.note("the page's images are larger than an underlay keeps");
                return;
            }
            self.image_bytes += kept.data.len();
        }
        let ctm = state.ctm;
        let at = apply(&self.to_mm, apply(&ctm, [0.0, 0.0]));
        let right = apply(&self.to_mm, apply(&ctm, [1.0, 0.0]));
        let top = apply(&self.to_mm, apply(&ctm, [0.0, 1.0]));
        let r = round;
        self.rasters.push(PdfImage {
            layer: layer.map(|l| l as u32),
            order: self.out.len() as u32,
            at: [r(at[0]), r(at[1])],
            u: [r(right[0] - at[0]), r(right[1] - at[1])],
            v: [r(top[0] - at[0]), r(top[1] - at[1])],
            pixels: kept.pixels,
            jpeg: kept.jpeg,
            alpha: kept.alpha,
            id: kept.id.clone(),
            data: if first {
                kept.data.clone()
            } else {
                String::new()
            },
            clip: self.clip_mm(&state.clip),
        });
    }

    /// Runs a form XObject within its bounding box; draws an image one.
    fn xobject(
        &mut self,
        name: &str,
        resources: &Dict,
        state: &State,
        layer: Option<usize>,
        depth: usize,
    ) {
        let all = self.file.entry(resources, "XObject");
        let Some(found) = all.dict().and_then(|d| d.get(name)).cloned() else {
            return;
        };
        let object = match &found {
            Obj::Ref(n, _) => Some(*n),
            _ => None,
        };
        let Obj::Stream(dict, raw) = self.file.resolve(&found) else {
            return;
        };
        let own_layer = dict.get("OC").and_then(|oc| self.layer_of(oc, resources));
        match self.file.entry(&dict, "Subtype").name() {
            Some("Image") => {
                self.image(&dict, &raw, object, state, own_layer.or(layer), resources);
            }
            Some("Form") if depth < MAX_FORMS => {
                let matrix = numbers(self.file, dict.get("Matrix").unwrap_or(&Obj::Null));
                let m: Map = if matrix.len() == 6 {
                    [
                        matrix[0], matrix[1], matrix[2], matrix[3], matrix[4], matrix[5],
                    ]
                } else {
                    IDENTITY
                };
                let own = match self.file.entry(&dict, "Resources") {
                    Obj::Dict(d) => d,
                    _ => resources.clone(),
                };
                let form_layer = dict
                    .get("OC")
                    .and_then(|oc| self.layer_of(oc, &own))
                    .or(layer);
                let Ok(bytes) = self.file.decode(&dict, &raw) else {
                    return;
                };
                let mut inner = state.clone();
                inner.ctm = concat(&m, &state.ctm);
                // The form's bounding box clips it.
                let bbox = numbers(self.file, dict.get("BBox").unwrap_or(&Obj::Null));
                if bbox.len() == 4 {
                    let ring: Ring = [
                        [bbox[0], bbox[1]],
                        [bbox[2], bbox[1]],
                        [bbox[2], bbox[3]],
                        [bbox[0], bbox[3]],
                    ]
                    .iter()
                    .map(|p| apply(&inner.ctm, *p))
                    .collect();
                    intersect_clip(&mut inner, &[ring], false);
                }
                self.content(&bytes, &own, &mut inner, form_layer, depth + 1);
            }
            _ => {}
        }
    }
}

fn keep_of(d: Decoded) -> Kept {
    Kept {
        id: pdf_image::id_of(&d.bytes),
        data: pdf_image::base64(&d.bytes),
        pixels: [d.width, d.height],
        jpeg: d.jpeg,
        alpha: d.alpha,
    }
}

/// Where an inline image's data ends (before white space and `EI`) and
/// where what follows `EI` starts.
fn scan_ei(rest: &[u8]) -> (usize, usize) {
    match rest
        .windows(4)
        .position(|w| is_white(w[0]) && w[1] == b'E' && w[2] == b'I' && is_white(w[3]))
    {
        Some(p) => (p, p + 3),
        None => (rest.len(), rest.len()),
    }
}

/// The clip made the part of itself inside rings (a path or text's).
fn intersect_clip(state: &mut State, rings: &[Ring], even_odd: bool) {
    if matches!(state.clip, Clip::Empty) {
        return;
    }
    let Some(new) = ClipArea::of(rings, even_odd) else {
        state.clip = Clip::Empty;
        return;
    };
    state.clip = match &state.clip {
        Clip::Area(old) => match old.and(&new) {
            Some(a) => Clip::Area(Rc::new(a)),
            None => Clip::Empty,
        },
        _ => Clip::Area(Rc::new(new)),
    };
}

/// A coordinate to a ten-thousandth of a millimetre, so that the saved
/// page stays small.
fn round(v: f64) -> f64 {
    (v * 1e4).round() / 1e4
}
