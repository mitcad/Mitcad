// SPDX-License-Identifier: MIT
//! The drafting renderer (mitcad#4737): what a view of a space shows,
//! tessellated at the view's resolution, as tiles by chunk token.
//!
//! A view asks for a window of a space at a pixel size (the drawing's
//! length of one pixel). The store's `view` query gives the entities the
//! window shows by chunk, without those smaller than a pixel, so nothing
//! here walks every entity of a space. Each chunk becomes a tile: its
//! entities' strokes, fills, dots and texts in the space's coordinates,
//! grouped by pen (colour, line weight, transparency) in the order of
//! their first entity. A view keeps its tiles under their chunks' tokens
//! and asks again with the tokens it holds ([`render_view`]'s `known`):
//! those chunks come back by token alone, so an edit brings back only the
//! tiles of the chunks it touched.
//!
//! What a tile holds depends on the window, the pixel size and the
//! drawing's styles too: a view keeps its tiles for one window and pixel
//! size, and [`style_key`] says when the header's line type scales, point
//! style or line weight display, or the layers, line types and blocks,
//! changed under them.
//!
//! - **Pens:** colours by layer and by block resolved, the indexed ones
//!   to red, green and blue (colour 7 and an unresolved one are the
//!   view's ink: black on paper, white on a dark background); line
//!   weights by layer, by block and the default (0.25 mm), drawn only when
//!   the header's `$LWDISPLAY` is on; transparency, a locked layer's
//!   entities (a block's through a reference on one too) faded to half
//!   their opacity.
//! - **Dashes:** a line type's pattern times [`Header::dash_scale`]
//!   (`$LTSCALE`, `$CELTSCALE` through the entity's own scale, `$PSLTSCALE`
//!   in a model space viewport, `$MSLTSCALE` with the annotation scale in
//!   the model space); a paper space's patterns in paper millimetres. A
//!   pattern shorter than two pixels on the screen is drawn continuous. It
//!   starts again at each vertex of a polyline, or runs on over them all
//!   where the polyline says so ([`Polyline::linetype_gen`], mitcad#6468).
//! - **Polylines with a width** (mitcad#6196) filled at it, in the
//!   drawing's units: each segment from its start to its end width, the
//!   corners between them joined, dashed by the line type along their
//!   middle; one narrower than a pixel as its line.
//! - **Curves** within half a pixel at every zoom: arcs, ellipses and
//!   splines (mitcad#6468, `render/spline.rs`) alike.
//! - **Points** by `$PDMODE` and [`Header::point_size`] (`$PDSIZE`).
//! - **Block references** with their block's entities moved, scaled and
//!   turned (a dimension's block too), by-block properties and layer 0
//!   taken from the reference, nested up to [`MAX_DEPTH`] deep, their
//!   attributes as texts.
//! - **Hatches:** a solid fill, or the pattern's lines cut to the
//!   boundary (even-odd) and to the window (mitcad#6468); a pattern denser
//!   than the screen shows is filled. A gradient (mitcad#4746) as its
//!   area, kind, direction and colors ([`GradientFill`]), which the view
//!   paints.
//! - **Texts** as runs (mitcad#4744): a baseline's start, height, turn,
//!   width (as the text layout measures it, so that a view paints them as
//!   wide as the pick boxes are), the letters, the style's font, slant
//!   and mirroring; a multiline text a run per line and format, its
//!   underlines, overlines and strike-throughs as lines.
//! - **Multileaders** with their leader lines, arrowheads, doglegs and
//!   text or block; **tables** by the block a file brought, else by their
//!   rows, columns and cell texts.
//!
//! The renderer's shape follows CADCraft's `crates/render` as a reference
//! only (dashes, line weights, hatch fill tessellation); no code of it is
//! taken.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::f64::consts::FRAC_PI_2;
use std::hash::{Hash, Hasher};

use serde::Serialize;

use mitcad_geom2d::geometry::{Curve2, P2};

use crate::entity::{
    Color, Entity, EntityKind, Gradient, Hatch, Insert, LinetypeRef, Lineweight, PlotStyleRef,
    Polyline, Text, Transparency, is_default,
};
use crate::handle::Handle;
use crate::header::Header;
use crate::outline::{Outline, chain_runs, loop_curves};
use crate::plot::PlotPens;
use crate::rect::Rect;
use crate::shx::{BigEncoding, FontLibrary};
use crate::space::{Drafting, SpaceId};
use crate::store::ChunkToken;
use crate::tables::{Layer, Tables};
use crate::xref::clip::{Region, XClip};

/// How deep block references are followed into blocks.
pub const MAX_DEPTH: usize = 8;

/// The most segments one curve is drawn with.
const MAX_SEGMENTS: usize = 4096;

/// The most pattern periods a curve is dashed with; a longer curve is
/// drawn continuous.
const MAX_PERIODS: f64 = 20_000.0;

/// The most copies of a block an arrayed reference is drawn with.
const MAX_INSTANCES: u32 = 10_000;

/// The most lines a hatch's pattern line family is drawn with in the
/// window; more of them are filled (on a sheet a meter wide, lines a tenth
/// of a millimeter apart: closer than the pens are thick).
const MAX_HATCH_LINES: f64 = 10_000.0;

/// How far past the window a hatch's lines and a spline's curve are drawn,
/// in pixels: more than half the thickest pen, on a screen and on a plot
/// (whose pixel is a hundredth of a millimeter), so that no line's end or
/// edge is missing at the window's sides.
const WINDOW_MARGIN: f64 = 128.0;

/// A line weight's default (DXF `$LWDEFAULT`'s own), mm.
const DEFAULT_WEIGHT: f64 = 0.25;

/// The part of its own opacity a locked layer's entity is drawn with:
/// faded, so that what cannot be changed looks it (`$LAYLOCKFADECTL`'s
/// default, 50).
const LOCKED_FADE: f64 = 0.5;

/// What a view asks the renderer for.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewSpec {
    /// The window, in the space's coordinates.
    pub window: Rect,
    /// The length of one pixel in the space's coordinates: curves are
    /// drawn within half of it, and entities smaller than it are left out.
    pub pixel: f64,
    /// A model space viewport's scale (paper millimetres per model
    /// millimetre), for `$PSLTSCALE`; None in the space's own view.
    pub viewport_scale: Option<f64>,
    /// Layers a model space viewport freezes.
    pub frozen_layers: Vec<Handle>,
    /// The height of the window the screen shows, which a point's size in
    /// percent (`$PDSIZE` below 0, or 0) is of; the window's own when None
    /// (a view asking for more than it shows, to pan in it).
    pub view_height: Option<f64>,
}

/// A text as a view paints it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TextRun {
    /// The start of its baseline.
    pub at: P2,
    /// The height of its capitals.
    pub height: f64,
    /// Its baseline's direction, radians counter-clockwise.
    pub rotation: f64,
    /// How wide it is painted (its box's width).
    pub width: f64,
    pub text: String,
    /// Its style's font (a font file or family); left out for the sheets'
    /// font (mitcad#4744). A text in a shape font (`.shx`, mitcad#4903) is
    /// no run: the renderer draws its strokes as lines.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub font: String,
    /// Its letters' slant from upright, radians.
    #[serde(skip_serializing_if = "is_default")]
    pub oblique: f64,
    /// 2: mirrored along its baseline (about `at`), 4: across it.
    #[serde(skip_serializing_if = "is_default")]
    pub mirror: u8,
    #[serde(skip_serializing_if = "is_default")]
    pub bold: bool,
    #[serde(skip_serializing_if = "is_default")]
    pub italic: bool,
    /// The clip boundaries of the clipped references it is drawn through
    /// (mitcad#5215) that cut it: a view paints only what each shows.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<RunClip>,
}

/// A clip boundary a text run is painted within (mitcad#5215): its ring's
/// points flat (`x0, y0, …`, closed) in the space's coordinates; inverted,
/// what lies outside it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RunClip {
    pub ring: Vec<f64>,
    #[serde(skip_serializing_if = "is_default")]
    pub inverted: bool,
}

/// What a tile draws with one pen, in the space's coordinates. Points of
/// lines, fills and dots are flat: `x0, y0, x1, y1, …`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct PenGroup {
    /// `#rrggbb`; left out for the view's ink.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The line weight in millimetres, when the drawing shows line
    /// weights; left out for the thinnest line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    /// Its opacity, 0 to 254; left out when opaque.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alpha: Option<u8>,
    /// Open polylines (a closed one repeats its first point).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Vec<f64>>,
    /// Filled areas, each its rings (even-odd).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fills: Vec<Vec<Vec<f64>>>,
    /// The areas polylines' widths cover (mitcad#6196), each its rings,
    /// all counter-clockwise and overlapping: filled by the nonzero rule,
    /// so that what several rings cover is filled once.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bands: Vec<Vec<Vec<f64>>>,
    /// Points drawn as a dot of the pen.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dots: Vec<f64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<TextRun>,
    /// Areas filled with the view's background (wipeouts).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wipeouts: Vec<Vec<f64>>,
    /// Areas filled with a gradient (mitcad#4746).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gradients: Vec<GradientFill>,
    /// Raster images for the view to paint (mitcad#5219), under the
    /// group's lines.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImagePaint>,
}

/// An area filled with a gradient (a hatch's, mitcad#4746).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GradientFill {
    /// Its rings, flat points as a fill's, even-odd.
    pub rings: Vec<Vec<f64>>,
    /// How the colors run: `linear`, `cylinder`, `invcylinder`,
    /// `spherical`, `invspherical`, `hemispherical`, `invhemispherical`,
    /// `curved` or `invcurved` (DXF's names in lower case).
    pub kind: String,
    /// The direction the colors run in, radians in the space.
    pub angle: f64,
    /// 0 centered on the area, up to 1 shifted towards its side.
    pub shift: f64,
    /// `#rrggbb` from the first color to the last (at least two); null
    /// for the pen's color.
    pub colors: Vec<Option<String>>,
}

impl PenGroup {
    fn is_empty(&self) -> bool {
        self.lines.is_empty()
            && self.fills.is_empty()
            && self.bands.is_empty()
            && self.dots.is_empty()
            && self.texts.is_empty()
            && self.wipeouts.is_empty()
            && self.gradients.is_empty()
            && self.images.is_empty()
    }
}

/// What a view draws of one chunk.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tile {
    /// The chunk's content token, as text.
    pub token: String,
    /// The chunk's place among the store's chunks.
    pub position: usize,
    /// How many of its entities the view shows.
    pub entities: usize,
    pub groups: Vec<PenGroup>,
}

/// What a view of a space shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ViewTiles {
    /// The drawing's styles' key ([`style_key`]), as text.
    pub style: String,
    /// The tokens of every chunk the window shows, in draw order: a view
    /// draws these tiles and drops the others it holds.
    pub chunks: Vec<String>,
    /// The tiles of the chunks not known to the asker.
    pub tiles: Vec<Tile>,
    /// How many entities the window shows.
    pub shown: usize,
    /// How many were left out as smaller than a pixel.
    pub culled: usize,
    /// The space's bounds (for a zoom to its extents); None when it holds
    /// nothing bounded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extents: Option<Rect>,
}

/// A chunk's token as a view names it.
pub fn token_text(token: ChunkToken) -> String {
    token.value().to_string()
}

/// A key of what a tile's look depends on besides its chunk: the
/// header's line type scales, point style and line weight display, the
/// unit, the shape fonts' setup and code page, and the layers, line
/// types, blocks and text, multileader and table styles. Two drawings
/// with the same
/// key draw a chunk alike.
pub fn style_key(drafting: &Drafting) -> u64 {
    let mut h = DefaultHasher::new();
    let header = &drafting.header;
    for v in [
        header.ltscale,
        header.celtscale,
        header.pdsize,
        drafting.mm_per_unit(&SpaceId::Model),
    ] {
        v.to_bits().hash(&mut h);
    }
    (header.psltscale, header.msltscale, header.lwdisplay).hash(&mut h);
    header.pdmode.hash(&mut h);
    header.cannoscale.hash(&mut h);
    // The clip frame setting (mitcad#5215).
    crate::xref::clip::clip_frame(header).hash(&mut h);
    // The scale list the annotation scale is read by (mitcad#4901).
    for e in drafting.scale_list().iter() {
        e.scale.name.hash(&mut h);
        e.scale.paper.to_bits().hash(&mut h);
        e.scale.drawing.to_bits().hash(&mut h);
    }
    // The shape fonts' setup and the code page their big fonts' codes are
    // in (mitcad#4903).
    FontLibrary::shared().generation().hash(&mut h);
    text_encoding(header).hash(&mut h);
    let tables = &drafting.tables;
    for l in tables.layers.iter() {
        (
            l.handle,
            l.color,
            l.linetype,
            l.lineweight,
            l.alpha,
            l.off,
            l.frozen,
            l.locked,
        )
            .hash(&mut h);
    }
    for l in tables.linetypes.iter() {
        l.handle.hash(&mut h);
        for d in &l.pattern {
            d.to_bits().hash(&mut h);
        }
    }
    for b in tables.blocks.iter() {
        (b.handle, b.entities.content_token()).hash(&mut h);
        b.base[0].to_bits().hash(&mut h);
        b.base[1].to_bits().hash(&mut h);
    }
    annotation::style_key(tables, &mut h);
    // The images' frames and files found, the PDF underlays' pages as
    // read (mitcad#5219).
    header.image_frame.hash(&mut h);
    for d in tables.image_defs.iter() {
        (d.handle, d.loaded, &d.path, &d.found).hash(&mut h);
    }
    for d in tables.pdf_defs.iter() {
        (d.handle, d.content.key, d.content.paths.len()).hash(&mut h);
    }
    // The dimension styles the dimensions without a block are drawn by
    // (mitcad#4745).
    dimension::style_key(tables, &mut h);
    // A block edited in place fades the rest of its space (mitcad#4747).
    if let Some(edit) = &tables.block_edit {
        (edit.block, &edit.paper, edit.reference, edit.first_new).hash(&mut h);
        edit.working.hash(&mut h);
    }
    h.finish()
}

/// What a view of `space` shows: the tiles of the chunks the window shows
/// but those in `known` (which the asker holds for the same window, pixel
/// size and style), and the tokens of all of them in draw order. Entities
/// `skip` takes are left out (a sheet's own items, which the sheet draws).
/// None when the drawing has no such space.
pub fn render_view(
    drafting: &Drafting,
    space: &SpaceId,
    spec: &ViewSpec,
    known: &HashSet<ChunkToken>,
    skip: &dyn Fn(&Entity) -> bool,
) -> Option<ViewTiles> {
    render_with(drafting, space, spec, known, &[], skip, None, None, false)
}

/// [`render_view`] with every token the asker holds as it names them
/// (`held`, mitcad#5132): the annotational constraints' tile
/// ([`CONSTRAINTS_TOKEN`] and its number) comes back by token alone when
/// the asker holds it, as a chunk's does. `sheet` is the key of the paper
/// space a model space viewport lies in (None for a space's own view):
/// while a block or an external reference is edited in place in that paper
/// space, all the viewport shows is drawn faded, as the rest of the sheet
/// is (mitcad#6121).
pub fn render_view_holding(
    drafting: &Drafting,
    space: &SpaceId,
    spec: &ViewSpec,
    known: &HashSet<ChunkToken>,
    held: &[String],
    skip: &dyn Fn(&Entity) -> bool,
    sheet: Option<&str>,
) -> Option<ViewTiles> {
    render_with(drafting, space, spec, known, held, skip, sheet, None, false)
}

/// [`render_view_holding`] of a sheet shown with its plot styles
/// (mitcad#5225, [`crate::plot::display_view`]): drawn with the pens of
/// its plot style table, otherwise as the screen draws it (layers that do
/// not plot shown, locked ones faded, line weights as `$LWDISPLAY` says).
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_display(
    drafting: &Drafting,
    space: &SpaceId,
    spec: &ViewSpec,
    known: &HashSet<ChunkToken>,
    held: &[String],
    skip: &dyn Fn(&Entity) -> bool,
    sheet: Option<&str>,
    pens: &PlotPens,
) -> Option<ViewTiles> {
    render_with(
        drafting,
        space,
        spec,
        known,
        held,
        skip,
        sheet,
        Some(pens),
        true,
    )
}

/// [`render_view`] for a plot (mitcad#4749, [`crate::plot`]): every
/// tile, drawn with the plot's pens.
pub(crate) fn render_plot(
    drafting: &Drafting,
    space: &SpaceId,
    spec: &ViewSpec,
    skip: &dyn Fn(&Entity) -> bool,
    pens: &PlotPens,
) -> Option<ViewTiles> {
    render_with(
        drafting,
        space,
        spec,
        &HashSet::new(),
        &[],
        skip,
        None,
        Some(pens),
        false,
    )
}

/// The view's tiles; `sheet` the paper space a model space viewport lies
/// in, `plot` the pens of a plot, or with `display` of a sheet shown with
/// its plot styles.
#[allow(clippy::too_many_arguments)]
fn render_with(
    drafting: &Drafting,
    space: &SpaceId,
    spec: &ViewSpec,
    known: &HashSet<ChunkToken>,
    held: &[String],
    skip: &dyn Fn(&Entity) -> bool,
    sheet: Option<&str>,
    plot: Option<&PlotPens>,
    display: bool,
) -> Option<ViewTiles> {
    let store = drafting.space(space)?;
    let pixel = if spec.pixel.is_finite() && spec.pixel > 0.0 {
        spec.pixel
    } else {
        spec.window.width().max(spec.window.height()).max(1e-9) / 1000.0
    };
    let mut renderer = Renderer::new(drafting, space, spec, pixel);
    // The sheet the viewport lies on has an edit in place open (mitcad#6121).
    renderer.beside_edit = sheet.is_some_and(|key| {
        let edit = drafting.tables.block_edit.as_ref();
        edit.is_some_and(|e| e.paper.as_deref() == Some(key))
    });
    if plot.is_some() {
        renderer.plot = plot;
        renderer.display = display;
        // A plot draws the drawing as it is, a block edited in place too.
        if !display {
            renderer.editing = None;
            renderer.beside_edit = false;
        }
    }
    let shown = store.view(&spec.window, pixel);
    let mut chunks = Vec::with_capacity(shown.chunks.len());
    let mut tiles = Vec::new();
    for chunk in &shown.chunks {
        chunks.push(token_text(chunk.token));
        if known.contains(&chunk.token) {
            continue;
        }
        let mut out = TileBuilder::default();
        for entity in &chunk.entities {
            let entity: &Entity = entity;
            if skip(entity) {
                continue;
            }
            out.entities += 1;
            renderer.entity(entity, &Affine::IDENTITY, &Inherit::TOP, 0, &mut out);
        }
        tiles.push(out.finish(chunk.token, chunk.position));
    }
    // The annotational dimensional constraints (mitcad#4753), after the
    // entities; their tile by token alone when the asker holds it
    // (mitcad#5132).
    if let Some((token, tile)) = renderer.constraints_tile(shown.chunks.len(), held) {
        chunks.push(token);
        tiles.extend(tile);
    }
    Some(ViewTiles {
        style: style_key(drafting).to_string(),
        chunks,
        tiles,
        shown: shown.len(),
        culled: shown.culled,
        extents: store.bounds(),
    })
}

// --- Colours --------------------------------------------------------------------

/// An indexed colour's red, green and blue (DXF's 255 colours); None for
/// 7, which is the view's ink (white on dark, black on paper).
pub fn indexed_rgb(index: u8) -> Option<[u8; 3]> {
    let fixed = match index {
        1 => [255, 0, 0],
        2 => [255, 255, 0],
        3 => [0, 255, 0],
        4 => [0, 255, 255],
        5 => [0, 0, 255],
        6 => [255, 0, 255],
        0 | 7 => return None,
        8 => [128, 128, 128],
        9 => [192, 192, 192],
        250..=255 => {
            let grey = [51, 91, 132, 173, 214, 255][usize::from(index - 250)];
            [grey, grey, grey]
        }
        _ => {
            // 10 to 249: 24 hues 15 degrees apart, each in five shades,
            // full (even) and half saturated (odd).
            let hue = f64::from(index / 10 - 1) * 15.0;
            let shade = index % 10;
            let value = [1.0, 0.8, 0.6, 0.5, 0.3][usize::from(shade / 2)];
            let saturation = if shade.is_multiple_of(2) { 1.0 } else { 0.5 };
            return Some(hsv(hue, saturation, value));
        }
    };
    Some(fixed)
}

fn hsv(hue: f64, saturation: f64, value: f64) -> [u8; 3] {
    let c = value * saturation;
    let h = (hue / 60.0).rem_euclid(6.0);
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = value - c;
    let byte = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [byte(r), byte(g), byte(b)]
}

/// A colour's index for a plot style table (mitcad#4749): 0 for a true
/// colour, 7 (the ink) for by layer and by block.
fn color_index(color: Color) -> u8 {
    match color {
        Color::Index(i) => i,
        Color::Rgb(_) => 0,
        Color::ByLayer | Color::ByBlock => 7,
    }
}

/// A colour of a layer or an entity of its own: None for the ink.
fn own_rgb(color: Color) -> Option<[u8; 3]> {
    match color {
        Color::Index(i) => indexed_rgb(i),
        Color::Rgb(rgb) => Some(rgb),
        Color::ByLayer | Color::ByBlock => None,
    }
}

// --- Transforms -------------------------------------------------------------------

/// A 2D affine map: `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Affine {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Affine {
    const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    fn apply(&self, p: P2) -> P2 {
        [
            self.a * p[0] + self.c * p[1] + self.e,
            self.b * p[0] + self.d * p[1] + self.f,
        ]
    }

    /// A direction mapped (without the move).
    fn vector(&self, v: P2) -> P2 {
        [self.a * v[0] + self.c * v[1], self.b * v[0] + self.d * v[1]]
    }

    /// This map, then `outer`.
    fn then(&self, outer: &Affine) -> Affine {
        Affine {
            a: outer.a * self.a + outer.c * self.b,
            b: outer.b * self.a + outer.d * self.b,
            c: outer.a * self.c + outer.c * self.d,
            d: outer.b * self.c + outer.d * self.d,
            e: outer.a * self.e + outer.c * self.f + outer.e,
            f: outer.b * self.e + outer.d * self.f + outer.f,
        }
    }

    /// How much longer it makes lengths at most.
    fn stretch(&self) -> f64 {
        (self.a.hypot(self.b)).max(self.c.hypot(self.d))
    }

    fn inverse(&self) -> Option<Affine> {
        let det = self.a * self.d - self.b * self.c;
        if !det.is_finite() || det.abs() < 1e-300 {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Affine {
            a,
            b,
            c,
            d,
            e: -(a * self.e + c * self.f),
            f: -(b * self.e + d * self.f),
        })
    }

    /// The rectangle round a rectangle mapped.
    fn rect(&self, r: &Rect) -> Option<Rect> {
        Rect::of_points(r.corners().iter().map(|p| self.apply(*p)))
    }
}

/// The map of a block reference's copy in column `col` and row `row`:
/// the block's base point to the reference's point, scaled, turned (the
/// blocks' own [`crate::transform::Placement::of_insert`]).
fn insert_map(insert: &Insert, base: P2, col: u32, row: u32) -> Affine {
    let p = crate::transform::Placement::of_insert(insert, base, col, row);
    Affine {
        a: p.a,
        b: p.b,
        c: p.c,
        d: p.d,
        e: p.e,
        f: p.f,
    }
}

// --- Pens -----------------------------------------------------------------------

/// What a block's entities take from the reference that draws them.
#[derive(Clone, Copy, Debug)]
struct Inherit {
    /// The reference's colour (None: the ink).
    color: Option<[u8; 3]>,
    /// Its line weight, mm.
    weight: f64,
    alpha: Option<u8>,
    /// Its line type; None continuous.
    linetype: Option<Handle>,
    /// Its layer, which entities on layer 0 take; None outside blocks.
    layer: Option<Handle>,
    /// Its layer is locked: the block's entities are drawn faded too.
    locked: bool,
    /// Its color's index, which a color-dependent plot style table
    /// chooses by (mitcad#4749): 0 for a true color.
    index: u8,
    /// Its plot style name (a raw object), which a named plot style table
    /// chooses by; None for `Normal`.
    style: Option<Handle>,
}

impl Inherit {
    /// Outside any block: by block is the ink, the default weight,
    /// opaque and continuous.
    const TOP: Inherit = Inherit {
        color: None,
        weight: DEFAULT_WEIGHT,
        alpha: None,
        linetype: None,
        layer: None,
        locked: false,
        index: 7,
        style: None,
    };
}

/// An entity's pen and line type, resolved.
#[derive(Clone, Copy, Debug)]
struct Pen {
    color: Option<[u8; 3]>,
    weight: f64,
    /// Its own opacity (None opaque), which a block's entities by block
    /// take.
    alpha: Option<u8>,
    linetype: Option<Handle>,
    /// On a locked layer, or drawn through a reference on one; or beside
    /// a block or an external reference edited in place.
    faded: bool,
    /// The color's index for a plot (mitcad#4749): 1 to 255, 7 for the
    /// ink, 0 for a true color.
    index: u8,
    /// The plot style name (a raw object); None for `Normal`.
    style: Option<Handle>,
}

impl Pen {
    /// The opacity it is drawn with: its own, a locked layer's faded.
    fn shown_alpha(&self) -> Option<u8> {
        if !self.faded {
            return self.alpha;
        }
        Some(faded_alpha(self.alpha))
    }
}

/// The opacity something faded is drawn with, `own` its own (None opaque).
pub fn faded_alpha(own: Option<u8>) -> u8 {
    (f64::from(own.unwrap_or(u8::MAX)) * LOCKED_FADE).round() as u8
}

/// Whether the screen draws an entity of `space` faded, as the renderer
/// draws those of the space's own view: on a locked layer, or beside the
/// block or external reference edited in place in that space. For the
/// entities a sheet draws itself instead of the renderer (mitcad#6137).
pub fn faded_on_screen(tables: &Tables, space: &SpaceId, entity: &Entity) -> bool {
    let locked = tables
        .layers
        .get(entity.common.layer)
        .is_some_and(|l| l.locked);
    let edit = tables.block_edit.as_ref();
    locked || edit.is_some_and(|e| e.space() == *space && !e.is_working(entity.handle))
}

/// The key of a tile's pen group.
type PenKey = (Option<[u8; 3]>, Option<u64>, Option<u8>);

/// A tile being drawn.
#[derive(Default)]
struct TileBuilder {
    groups: Vec<PenGroup>,
    index: HashMap<PenKey, usize>,
    entities: usize,
}

impl TileBuilder {
    fn group(
        &mut self,
        color: Option<[u8; 3]>,
        weight: Option<f64>,
        alpha: Option<u8>,
    ) -> &mut PenGroup {
        let key = (color, weight.map(f64::to_bits), alpha);
        let next = self.groups.len();
        let at = *self.index.entry(key).or_insert(next);
        if at == next {
            self.groups.push(PenGroup {
                color: color.map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}")),
                weight,
                alpha,
                ..PenGroup::default()
            });
        }
        &mut self.groups[at]
    }

    /// Starts new groups for what is drawn from now on, so that it is
    /// painted over everything drawn before it (a background mask,
    /// mitcad#5222): a pen's group gathers its entities' lines, fills and
    /// wipeouts, and a group's wipeouts and fills are painted before its
    /// lines.
    fn seal(&mut self) {
        self.index.clear();
    }

    fn finish(self, token: ChunkToken, position: usize) -> Tile {
        Tile {
            token: token_text(token),
            position,
            entities: self.entities,
            groups: self.groups.into_iter().filter(|g| !g.is_empty()).collect(),
        }
    }
}

/// What a clipped reference's copy drew (`part`) cut at its clip boundary
/// (mitcad#5215) and added to the tile, pen by pen in the order of their
/// first entity: lines and fills cut, dots kept where they show, a text
/// run kept whole, left out, or given the boundary as its clip.
fn merge_cut(out: &mut TileBuilder, part: TileBuilder, region: &Region) {
    let mut keyed: Vec<(PenKey, usize)> = part.index.iter().map(|(k, i)| (*k, *i)).collect();
    keyed.sort_by_key(|(_, i)| *i);
    out.entities += part.entities;
    let mut groups = part.groups;
    for (key, i) in keyed {
        let Some(slot) = groups.get_mut(i) else {
            continue;
        };
        let g = std::mem::take(slot);
        let points = |xs: &[f64]| -> Vec<P2> { xs.as_chunks::<2>().0.to_vec() };
        let dst = out.group(key.0, key.1.map(f64::from_bits), key.2);
        for line in &g.lines {
            for piece in region.cut_polyline(&points(line)) {
                dst.lines.push(flat(&piece));
            }
        }
        for fill in &g.fills {
            let rings: Vec<Vec<P2>> = fill.iter().map(|r| points(r.as_slice())).collect();
            let cut = region.cut_rings(&rings);
            if !cut.is_empty() {
                dst.fills
                    .push(cut.iter().map(|r| flat(r.as_slice())).collect());
            }
        }
        for band in &g.bands {
            let rings: Vec<Vec<P2>> = band.iter().map(|r| points(r.as_slice())).collect();
            let cut = region.cut_bands(&rings);
            if !cut.is_empty() {
                dst.bands
                    .push(cut.iter().map(|r| flat(r.as_slice())).collect());
            }
        }
        for [x, y] in g.dots.as_chunks::<2>().0 {
            if region.shows([*x, *y]) {
                dst.dots.extend([*x, *y]);
            }
        }
        for mut run in g.texts {
            let (s, c) = run.rotation.sin_cos();
            let along = [c * run.width, s * run.width];
            let up = [-s * run.height, c * run.height];
            let a = run.at;
            let corners = [
                a,
                [a[0] + along[0], a[1] + along[1]],
                [a[0] + along[0] + up[0], a[1] + along[1] + up[1]],
                [a[0] + up[0], a[1] + up[1]],
            ];
            match region.covers_box(&corners) {
                Some(true) => dst.texts.push(run),
                Some(false) => {}
                None => {
                    run.clips.push(RunClip {
                        ring: region.flat_ring(),
                        inverted: region.inverted,
                    });
                    dst.texts.push(run);
                }
            }
        }
        for wipeout in &g.wipeouts {
            for ring in region.cut_rings(&[points(wipeout)]) {
                dst.wipeouts.push(flat(&ring));
            }
        }
        for mut gradient in g.gradients {
            let rings: Vec<Vec<P2>> = gradient
                .rings
                .iter()
                .map(|r| points(r.as_slice()))
                .collect();
            let cut = region.cut_rings(&rings);
            if !cut.is_empty() {
                gradient.rings = cut.iter().map(|r| flat(r.as_slice())).collect();
                dst.gradients.push(gradient);
            }
        }
    }
}

/// A line type's pattern as drawn: its elements in the space's lengths,
/// and a complex line type's shapes and texts (mitcad#4903).
struct Dashes {
    pattern: Vec<f64>,
    period: f64,
    marks: Vec<complex_linetype::Mark>,
}

fn flat(points: &[P2]) -> Vec<f64> {
    points.iter().flat_map(|p| [p[0], p[1]]).collect()
}

fn lerp(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn dist(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// How many segments draw a turn of `sweep` radians on a radius within
/// `tolerance`.
pub(crate) fn segments(radius: f64, sweep: f64, tolerance: f64) -> usize {
    if !(radius.is_finite() && radius > 0.0 && sweep.is_finite()) {
        return 1;
    }
    let step = if tolerance >= radius {
        FRAC_PI_2
    } else {
        2.0 * (1.0 - tolerance / radius).acos()
    };
    let n = (sweep.abs() / step.max(1e-6)).ceil();
    (n as usize).clamp(1, MAX_SEGMENTS)
}

/// A curve as a polyline within `tolerance`.
fn tessellate(curve: &Curve2, tolerance: f64) -> Vec<P2> {
    tessellate_in(curve, tolerance, None)
}

/// [`tessellate`], a spline's parts that do not reach `window` as chords
/// outside it.
fn tessellate_in(curve: &Curve2, tolerance: f64, window: Option<&Rect>) -> Vec<P2> {
    let (t0, t1) = curve.domain();
    let count = match curve {
        Curve2::Line { a, b } => return vec![*a, *b],
        Curve2::Nurbs(n) => return spline::points(n, tolerance, window),
        Curve2::Circle { radius, .. } | Curve2::Arc { radius, .. } => {
            segments(*radius, t1 - t0, tolerance)
        }
        Curve2::Ellipse { major, minor, .. } | Curve2::EllipticalArc { major, minor, .. } => {
            segments(major.max(*minor), t1 - t0, tolerance)
        }
    };
    let count = if curve.is_closed() {
        count.max(8)
    } else {
        count
    };
    (0..=count)
        .map(|i| curve.point(t0 + (t1 - t0) * i as f64 / count as f64))
        .collect()
}

/// Curves joined into one ring of points.
fn ring_of(curves: &[Curve2], tolerance: f64, map: &Affine) -> Vec<P2> {
    // Each curve turned to go on from the one before it (mitcad#4746).
    chain_runs(
        curves
            .iter()
            .map(|c| {
                tessellate(c, tolerance)
                    .into_iter()
                    .map(|p| map.apply(p))
                    .collect()
            })
            .collect(),
    )
}

/// Dashes a polyline: the dash pattern starts `phase` into its period at
/// the first point. Dashes go to `lines`, dots to `dots`.
fn dash_polyline(
    points: &[P2],
    dashes: &Dashes,
    phase: f64,
    lines: &mut Vec<Vec<f64>>,
    dots: &mut Vec<f64>,
) {
    let pattern = &dashes.pattern;
    let n = pattern.len();
    if points.len() < 2 || n == 0 {
        return;
    }
    // Where the phase falls in the pattern; `partial` when inside an
    // entry, not at its start.
    let mut k = 0;
    let mut left = pattern[0].abs();
    let mut into = phase.rem_euclid(dashes.period);
    let mut partial = false;
    while into > 0.0 {
        if into < left {
            left -= into;
            partial = true;
            break;
        }
        into -= left;
        k = (k + 1) % n;
        left = pattern[k].abs();
    }
    let on = |k: usize| pattern[k] > 0.0;
    // A dash of no length (where a pattern's element ends on the curve's
    // end, give or take rounding) is not drawn.
    let shortest = 1e-9 * dashes.period;
    let push = |run: &[P2], lines: &mut Vec<Vec<f64>>| {
        if run.len() >= 2 && length(run) > shortest {
            lines.push(flat(run));
        }
    };
    let mut run: Vec<P2> = Vec::new();
    let begin = |k: usize, at: P2, run: &mut Vec<P2>, dots: &mut Vec<f64>| {
        run.clear();
        if pattern[k] > 0.0 {
            run.push(at);
        } else if pattern[k] == 0.0 {
            dots.extend([at[0], at[1]]);
        }
    };
    // A complex line type's shapes and texts at the start of their
    // entries (mitcad#4903), along the segment from `a` to `b`.
    let mark = |k: usize, at: P2, a: P2, b: P2, lines: &mut Vec<Vec<f64>>, dots: &mut Vec<f64>| {
        let len = dist(a, b);
        if dashes.marks.is_empty() || len.is_nan() || len <= 0.0 {
            return;
        }
        let dir = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
        for m in dashes.marks.iter().filter(|m| m.dash == k) {
            for stroke in m.placed(at, dir) {
                match stroke.as_slice() {
                    [] => {}
                    [p] => dots.extend(p),
                    _ => lines.push(flat(&stroke)),
                }
            }
        }
    };
    if !partial && let Some(w) = points.windows(2).find(|w| dist(w[0], w[1]) > 0.0) {
        mark(k, points[0], w[0], w[1], lines, dots);
    }
    if left > 0.0 || pattern[k] == 0.0 {
        begin(k, points[0], &mut run, dots);
        if pattern[k] == 0.0 {
            left = 0.0;
        }
    } else if on(k) {
        run.push(points[0]);
    }
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = dist(a, b);
        if len <= 0.0 || len.is_nan() {
            continue;
        }
        let mut t = 0.0;
        // At most a few elements a period: the guard only stops a
        // pattern without length, which has none.
        let mut guard = 0usize;
        while t < len {
            if left <= 0.0 {
                let here = lerp(a, b, t / len);
                if on(k) {
                    push(&run, lines);
                }
                run.clear();
                k = (k + 1) % n;
                left = pattern[k].abs();
                begin(k, here, &mut run, dots);
                mark(k, here, a, b, lines, dots);
                guard += 1;
                if guard > 4 * n + 1_000_000 {
                    return;
                }
                continue;
            }
            let step = left.min(len - t);
            t += step;
            left -= step;
            if on(k) {
                run.push(lerp(a, b, (t / len).min(1.0)));
            }
        }
    }
    if on(k) {
        push(&run, lines);
    }
}

/// Where a segment with a width is dashed (mitcad#6196): the fractions along
/// it each dash runs between and those of its dots, the pattern `phase`
/// into its period at the segment's start. `points` are its middle's, evenly
/// spaced along the segment.
fn dash_spans(points: &[P2], dashes: &Dashes, phase: f64) -> (Vec<(f64, f64)>, Vec<f64>) {
    let mut reached = Vec::with_capacity(points.len());
    let mut total = 0.0;
    reached.push(total);
    for w in points.windows(2) {
        total += dist(w[0], w[1]);
        reached.push(total);
    }
    if reached.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    // The pattern laid along a ruler as long as the segment.
    let plain = Dashes {
        pattern: dashes.pattern.clone(),
        period: dashes.period,
        marks: Vec::new(),
    };
    let (mut lines, mut dots) = (Vec::new(), Vec::new());
    dash_polyline(
        &[[0.0, 0.0], [total, 0.0]],
        &plain,
        phase,
        &mut lines,
        &mut dots,
    );
    let steps = (reached.len() - 1) as f64;
    let fraction = |at: f64| {
        let i = reached
            .partition_point(|r| *r <= at)
            .clamp(1, reached.len() - 1);
        let (a, b) = (reached[i - 1], reached[i]);
        let part = if b > a {
            ((at - a) / (b - a)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        ((i - 1) as f64 + part) / steps
    };
    let spans = lines
        .iter()
        .filter(|l| l.len() >= 4)
        .map(|l| (fraction(l[0]), fraction(l[l.len() - 2])))
        .collect();
    let bars = dots
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| fraction(p[0]))
        .collect();
    (spans, bars)
}

/// A ring turned counter-clockwise; None when it has no area.
fn counter_clockwise(mut ring: Vec<P2>) -> Option<Vec<P2>> {
    let o = *ring.first()?;
    let area: f64 = ring
        .windows(2)
        .map(|w| {
            cross(
                [w[0][0] - o[0], w[0][1] - o[1]],
                [w[1][0] - o[0], w[1][1] - o[1]],
            )
        })
        .sum();
    if !area.is_finite() || area == 0.0 {
        return None;
    }
    if area < 0.0 {
        ring.reverse();
    }
    Some(ring)
}

/// The length of a polyline.
fn length(points: &[P2]) -> f64 {
    points.windows(2).map(|w| dist(w[0], w[1])).sum()
}

// --- The renderer -------------------------------------------------------------

struct Renderer<'a> {
    /// The drawing, for the dimensions drawn by the layout (mitcad#4745).
    drafting: &'a Drafting,
    /// The space drawn.
    space: SpaceId,
    tables: &'a Tables,
    header: &'a Header,
    spec: &'a ViewSpec,
    pixel: f64,
    /// The space is a sheet's paper space (millimetres).
    paper: bool,
    /// Millimetres per drawing unit, which a paper space's patterns take.
    unit_mm: f64,
    /// Layer 0, which a block's entities on it draw on the reference's.
    layer0: Option<Handle>,
    /// The block edited in place in this space (mitcad#4747): its
    /// working entities drawn as they are, the reference it was opened
    /// through hidden, everything else faded.
    editing: Option<&'a crate::blocks::BlockEdit>,
    /// A model space viewport on a sheet whose paper space has a block or
    /// an external reference edited in place (mitcad#6121): all it shows
    /// is beside the edit, so drawn faded.
    beside_edit: bool,
    /// The annotation scale factor the view shows annotative objects at
    /// (mitcad#4901): a viewport's, the model space's current one, 1 on
    /// paper.
    view_annotation: f64,
    /// The current annotation scale's factor, by the scale list, for
    /// `$MSLTSCALE`.
    annotation: f64,
    /// The drawing's Asian code page (`$DWGCODEPAGE`), which a text
    /// style's big font's codes are in (mitcad#4903).
    text_encoding: Option<BigEncoding>,
    /// A plot's pens (mitcad#4749): the plot style table and line weights
    /// applied, the layers not plotted left out, nothing faded; None on
    /// screen.
    plot: Option<&'a PlotPens>,
    /// The pens are a sheet's shown with its plot styles (mitcad#5225):
    /// the rest as the screen draws it.
    display: bool,
    /// A polyline with a width is drawn with the line along its middle too
    /// (mitcad#6196): a highlight's or a preview's, which is filled
    /// see-through.
    middle_lines: bool,
}

impl<'a> Renderer<'a> {
    fn new(drafting: &'a Drafting, space: &SpaceId, spec: &'a ViewSpec, pixel: f64) -> Self {
        Renderer {
            drafting,
            space: space.clone(),
            tables: &drafting.tables,
            header: &drafting.header,
            spec,
            pixel,
            paper: matches!(space, SpaceId::Paper(_)),
            unit_mm: drafting.mm_per_unit(&SpaceId::Model),
            layer0: drafting.tables.layers.by_name("0").map(|l| l.handle),
            editing: drafting
                .tables
                .block_edit
                .as_ref()
                .filter(|edit| edit.space() == *space),
            beside_edit: false,
            view_annotation: drafting.view_annotation_factor(space, spec.viewport_scale),
            annotation: drafting.annotation_factor(),
            text_encoding: text_encoding(&drafting.header),
            plot: None,
            display: false,
            middle_lines: false,
        }
    }

    /// The layer an entity draws on: a block's entity on layer 0 on the
    /// reference's.
    fn layer_of(&self, entity: &Entity, inherit: &Inherit) -> Handle {
        match inherit.layer {
            Some(outer) if Some(entity.common.layer) == self.layer0 => outer,
            _ => entity.common.layer,
        }
    }

    fn pen(&self, entity: &Entity, layer: Option<&Layer>, inherit: &Inherit) -> Pen {
        let common = &entity.common;
        let color = match common.color {
            Color::ByLayer => layer.and_then(|l| own_rgb(l.color)),
            Color::ByBlock => inherit.color,
            own => own_rgb(own),
        };
        let weight_of = |w: Lineweight| match w {
            Lineweight::Hundredths(h) => f64::from(h) / 100.0,
            _ => DEFAULT_WEIGHT,
        };
        let weight = match common.lineweight {
            Lineweight::ByLayer => match layer.map(|l| l.lineweight) {
                Some(w) => weight_of(w),
                None => DEFAULT_WEIGHT,
            },
            Lineweight::ByBlock => inherit.weight,
            own => weight_of(own),
        };
        let alpha = match common.transparency {
            Transparency::ByLayer => layer.and_then(|l| l.alpha),
            Transparency::ByBlock => inherit.alpha,
            Transparency::Alpha(a) => Some(a),
        }
        .filter(|a| *a < 255);
        let linetype = match common.linetype {
            LinetypeRef::ByLayer => layer.map(|l| l.linetype),
            LinetypeRef::ByBlock => inherit.linetype,
            LinetypeRef::Handle(h) => Some(h),
        };
        let index = match common.color {
            Color::ByLayer => layer.map_or(7, |l| color_index(l.color)),
            Color::ByBlock => inherit.index,
            own => color_index(own),
        };
        let style = match common.plot_style {
            PlotStyleRef::ByLayer => layer.map(|l| l.plot_style),
            PlotStyleRef::ByBlock => inherit.style,
            PlotStyleRef::Default => None,
            PlotStyleRef::Handle(h) => Some(h),
        }
        .filter(|h| !h.is_none());
        // A plot draws a locked layer as it is.
        let on_screen = self.plot.is_none() || self.display;
        let faded = on_screen && (inherit.locked || layer.is_some_and(|l| l.locked));
        Pen {
            color,
            weight,
            alpha,
            linetype,
            faded,
            index,
            style,
        }
    }

    /// The dash pattern an entity of this pen is drawn with, in the
    /// space's lengths; None for a continuous line.
    fn dashes(&self, pen: &Pen, entity_scale: f64) -> Option<Dashes> {
        // A plot style's own line type (mitcad#4749): its pattern on paper,
        // in the pen's widths (at least a quarter millimetre).
        if let Some(plot) = self.plot
            && let Some(fixed) = plot.fixed_linetype(pen.color, pen.index, pen.style)
        {
            return self.fixed_dashes(fixed, pen.weight);
        }
        let linetype = self.tables.linetypes.get(pen.linetype?)?;
        if linetype.pattern.is_empty() || linetype.pattern.iter().all(|d| *d >= 0.0) {
            return None;
        }
        let scale = if self.paper {
            self.header.ltscale * entity_scale * self.unit_mm
        } else {
            self.header
                .dash_scale_with(entity_scale, self.spec.viewport_scale, self.annotation)
        };
        if !(scale.is_finite() && scale > 0.0) {
            return None;
        }
        let pattern: Vec<f64> = linetype.pattern.iter().map(|d| d * scale).collect();
        let period: f64 = pattern.iter().map(|d| d.abs()).sum();
        // Too fine to see: continuous.
        if period.is_nan() || period <= 2.0 * self.pixel {
            return None;
        }
        let marks = complex_linetype::marks(linetype, self.tables, scale);
        Some(Dashes {
            pattern,
            period,
            marks,
        })
    }

    /// A plot style's fixed line type's dashes: `pattern` in line widths
    /// of `weight` millimetres on paper, in the space's lengths (a paper
    /// space's millimetres, a viewport's model lengths by its scale).
    fn fixed_dashes(&self, pattern: &[f64], weight: f64) -> Option<Dashes> {
        if pattern.iter().all(|d| *d >= 0.0) {
            return None;
        }
        let width = if weight.is_finite() {
            weight.max(0.25)
        } else {
            0.25
        };
        let unit = if self.unit_mm.is_finite() && self.unit_mm > 0.0 {
            self.unit_mm
        } else {
            1.0
        };
        let per_mm = if self.paper {
            1.0
        } else {
            match self.spec.viewport_scale {
                Some(vs) if vs.is_finite() && vs > 0.0 => 1.0 / (vs * unit),
                _ => 1.0 / unit,
            }
        };
        let pattern: Vec<f64> = pattern.iter().map(|d| d * width * per_mm).collect();
        let period: f64 = pattern.iter().map(|d| d.abs()).sum();
        if period.is_nan() || period <= 2.0 * self.pixel {
            return None;
        }
        Some(Dashes {
            pattern,
            period,
            marks: Vec::new(),
        })
    }

    /// Draws an entity into the tile, mapped by `map` (a block's).
    fn entity(
        &self,
        entity: &Entity,
        map: &Affine,
        inherit: &Inherit,
        depth: usize,
        out: &mut TileBuilder,
    ) {
        // An annotative object as the view's annotation scale shows it.
        let shown = crate::annotation::shown(entity, self.view_annotation);
        let entity: &Entity = &shown;
        let layer_handle = self.layer_of(entity, inherit);
        let layer = self.tables.layers.get(layer_handle);
        if !entity.common.visible
            || layer.is_some_and(|l| l.frozen || l.off)
            || self.spec.frozen_layers.contains(&layer_handle)
            || (self.plot.is_some() && !self.display && layer.is_some_and(|l| !l.plot))
        {
            return;
        }
        let mut pen = self.pen(entity, layer, inherit);
        if depth == 0
            && let Some(edit) = self.editing
        {
            if edit.reference == Some(entity.handle) {
                return;
            }
            pen.faded |= !edit.is_working(entity.handle);
        }
        pen.faded |= self.beside_edit;
        match &entity.kind {
            EntityKind::Insert(insert) => {
                let child = Inherit {
                    color: pen.color,
                    weight: pen.weight,
                    alpha: pen.alpha,
                    linetype: pen.linetype,
                    layer: Some(layer_handle),
                    locked: pen.faded,
                    index: pen.index,
                    style: pen.style,
                };
                let clip = entity.common.xclip.as_deref();
                self.insert(insert, clip, map, &child, depth, out);
                let group = self.group_of(&pen, out);
                // Its clip boundary's frame (mitcad#5215), as the drawing's
                // clip frame setting shows it, in the reference's pen.
                if let Some(clip) = clip
                    && crate::xref::clip::clip_frame(self.header).drawn(self.plot.is_some())
                    && let Some(def) = self.tables.blocks.get(insert.block)
                {
                    let copy = insert_map(insert, def.base, 0, 0).then(map);
                    if let Some(region) = Region::of(clip, |p| copy.apply(p)) {
                        let mut ring = region.ring.clone();
                        if let Some(first) = ring.first().copied() {
                            ring.push(first);
                        }
                        group.lines.push(flat(&ring));
                    }
                }
                // Each attribute in its text style's font (mitcad#4744).
                for a in insert.attributes.iter().filter(|a| !a.invisible) {
                    let text = Text {
                        at: a.at,
                        align_at: None,
                        height: a.height,
                        text: a.text.clone(),
                        rotation: a.rotation,
                        width_factor: 1.0,
                        oblique: 0.0,
                        style: a.style,
                        halign: 0,
                        valign: 0,
                        flags: 0,
                    };
                    self.text_into(&text, map, group);
                }
                return;
            }
            EntityKind::Dimension(_) | EntityKind::ArcDimension(_) => {
                // Its block of lines, arrows and text, as the file drew
                // it; without one it is drawn by the sheets' dimension
                // drawing (mitcad#4745, `render/dimension.rs`).
                let block =
                    crate::dimension::style::dimension_of(&entity.kind).and_then(|d| d.block);
                if let Some(block) = block
                    && let Some(def) = self.tables.blocks.get(block)
                    && depth < MAX_DEPTH
                {
                    let child = Inherit {
                        color: pen.color,
                        weight: pen.weight,
                        alpha: pen.alpha,
                        linetype: pen.linetype,
                        layer: Some(layer_handle),
                        locked: pen.faded,
                        index: pen.index,
                        style: pen.style,
                    };
                    let shift = Affine {
                        e: -def.base[0],
                        f: -def.base[1],
                        ..Affine::IDENTITY
                    };
                    self.block(def, &shift.then(map), &child, depth + 1, out);
                    return;
                }
                self.dimension(entity, map, &pen, out);
                return;
            }
            // An attribute's definition shows its tag outside a block;
            // inside one, the references' attributes are drawn instead, and
            // a constant one's value (mitcad#4747), unless invisible.
            EntityKind::AttDef(a) if depth > 0 && !shows_in_block(a) => return,
            // Multileaders and tables (mitcad#4744): lines, arrows, texts
            // and blocks of their own.
            EntityKind::MLeader(m) => {
                self.mleader(m, map, &pen, layer_handle, depth, out);
                return;
            }
            EntityKind::Table(t) => {
                self.table(t, map, &pen, layer_handle, depth, out);
                return;
            }
            // An image's pixels for the app, its frame and a missing
            // file's path; a PDF underlay's page as its paths
            // (mitcad#5219, `render/underlay.rs`).
            EntityKind::Image(i) => {
                self.image(i, map, &pen, out);
                return;
            }
            EntityKind::PdfUnderlay(u) => {
                if u.flags & crate::kinds::UNDERLAY_SHOWN != 0 {
                    self.pdf_underlay(u, map, &pen, out);
                }
                return;
            }
            // A multiline text with a background mask (mitcad#5222): the
            // mask over what was drawn before it, the text over the mask.
            EntityKind::MText(m) if m.mask.is_some() => {
                self.masked_mtext(m, map, &pen, out);
                return;
            }
            _ => {}
        }
        let dashes = self.dashes(&pen, entity.common.linetype_scale);
        let tolerance = 0.5 * self.pixel / map.stretch().max(1e-12);
        let window = &self.spec.window;
        let header = self.header;
        let pixel = self.pixel;
        let group = self.group_of(&pen, out);
        let stroke = |points: Vec<P2>, group: &mut PenGroup| {
            stroke_into(points, dashes.as_ref(), 0.0, group);
        };
        match &entity.kind {
            EntityKind::Text(t) => {
                self.text_into(t, map, group);
            }
            EntityKind::AttDef(a) if depth > 0 => {
                self.text_into(&a.text, map, group);
            }
            EntityKind::AttDef(a) => {
                let mut tag = a.text.clone();
                tag.text = a.tag.clone();
                self.text_into(&tag, map, group);
            }
            EntityKind::MText(m) => {
                self.mtext_into(m, map, group);
            }
            EntityKind::Leader(l) => {
                self.leader_into(l, map, group);
            }
            EntityKind::Point(p) => {
                let height = self.spec.view_height.unwrap_or(window.height());
                point_figure(map.apply(p.at), header, height, pixel, group);
            }
            EntityKind::Hatch(h) => {
                self.hatch(h, map, tolerance, &pen, group);
            }
            EntityKind::Solid(s) | EntityKind::Trace(s) => {
                let [a, b, c, d] = s.corners;
                let ring: Vec<P2> = [a, b, d, c].iter().map(|p| map.apply(*p)).collect();
                group.fills.push(vec![flat(&ring)]);
            }
            EntityKind::Polyline(p) if crate::wide::is_wide(p) => {
                self.wide_polyline(p, map, tolerance, dashes.as_ref(), group);
            }
            // Its line type's pattern runs on over the vertices as one
            // (mitcad#6468).
            EntityKind::Polyline(p)
                if p.linetype_gen && p.vertices.len() > 1 && dashes.is_some() =>
            {
                dashed_through(p, map, tolerance, dashes.as_ref(), group);
            }
            // Its boundary, or its whole frame while not clipped
            // (mitcad#5316).
            EntityKind::Wipeout(w) => {
                if w.boundary.len() >= 3 {
                    let ring: Vec<P2> = w.hidden().iter().map(|p| map.apply(*p)).collect();
                    group.wipeouts.push(flat(&ring));
                }
            }
            kind => match kind.outline() {
                Outline::Curves { curves, .. } => {
                    // What the window shows, in the curves' coordinates, for
                    // the splines; a dashed one is followed all along, so
                    // that its dashes stay where they are as the view moves.
                    let has_spline = curves.iter().any(|c| matches!(c, Curve2::Nurbs(_)));
                    let local = (has_spline && dashes.is_none())
                        .then(|| {
                            let seen = window.inflate(WINDOW_MARGIN * pixel);
                            map.inverse().and_then(|inv| inv.rect(&seen))
                        })
                        .flatten();
                    for c in &curves {
                        let points: Vec<P2> = tessellate_in(c, tolerance, local.as_ref())
                            .into_iter()
                            .map(|p| map.apply(p))
                            .collect();
                        stroke(points, group);
                    }
                }
                Outline::Area { boundary, .. } => {
                    for c in &boundary {
                        let points: Vec<P2> = tessellate(c, tolerance)
                            .into_iter()
                            .map(|p| map.apply(p))
                            .collect();
                        stroke(points, group);
                    }
                }
                Outline::Polygon(points) => {
                    if let Some(first) = points.first().copied() {
                        let mut closed: Vec<P2> = points.iter().map(|p| map.apply(*p)).collect();
                        closed.push(map.apply(first));
                        stroke(closed, group);
                    }
                }
                Outline::Point(p) => {
                    let p = map.apply(p);
                    group.dots.extend([p[0], p[1]]);
                }
                Outline::Infinite {
                    base,
                    direction,
                    ray,
                } => {
                    let base = map.apply(base);
                    let direction = map.vector(direction);
                    if let Some((a, b)) = clip_line(base, direction, ray, window) {
                        stroke(vec![a, b], group);
                    }
                }
                Outline::Nothing => {}
            },
        }
    }

    /// A polyline with a width (mitcad#6196, [`crate::wide`]): the area it
    /// covers, a dashed one's by its dashes along each segment's middle (a
    /// dot a line across it). A segment narrower than a pixel is its line.
    fn wide_polyline(
        &self,
        p: &Polyline,
        map: &Affine,
        tolerance: f64,
        dashes: Option<&Dashes>,
        group: &mut PenGroup,
    ) {
        let segments = crate::wide::segments(p);
        let mut rings: Vec<Vec<P2>> = Vec::new();
        // Whether each segment is filled up to its start and its end, where
        // its corners join it to the next.
        let mut filled = vec![[false; 2]; segments.len()];
        // How far the segments before this one reach: where its pattern goes
        // on when it runs over the vertices (mitcad#6468).
        let mut reached = 0.0;
        for (s, ends) in segments.iter().zip(&mut filled) {
            let middle: Vec<P2> = s
                .middle(tolerance)
                .into_iter()
                .map(|q| map.apply(q))
                .collect();
            let phase = if p.linetype_gen { reached } else { 0.0 };
            reached += length(&middle);
            let wide = s.widest() * map.stretch() >= self.pixel;
            if !wide || self.middle_lines {
                stroke_into(middle.clone(), dashes, phase, group);
            }
            if !wide {
                continue;
            }
            let Some(d) = dashes.filter(|d| length(&middle) / d.period <= MAX_PERIODS) else {
                s.band(0.0, 1.0, tolerance, &mut rings);
                *ends = [true, true];
                continue;
            };
            let (spans, bars) = dash_spans(&middle, d, phase);
            for (from, to) in spans {
                s.band(from, to, tolerance, &mut rings);
                ends[0] |= from <= 1e-9;
                ends[1] |= to >= 1.0 - 1e-9;
            }
            for at in bars {
                let [a, b] = s.across(at);
                group.lines.push(flat(&[map.apply(a), map.apply(b)]));
            }
            // A complex line type's shapes and texts alone.
            if !d.marks.is_empty() {
                let marks = Dashes {
                    pattern: d.pattern.iter().map(|v| -v.abs()).collect(),
                    period: d.period,
                    marks: d.marks.clone(),
                };
                dash_polyline(&middle, &marks, phase, &mut group.lines, &mut group.dots);
            }
        }
        for (i, j, ring) in crate::wide::joints(&segments, p.closed) {
            if filled[i][1] && filled[j][0] {
                rings.push(ring);
            }
        }
        let band: Vec<Vec<f64>> = rings
            .into_iter()
            .filter_map(|r| counter_clockwise(r.into_iter().map(|q| map.apply(q)).collect()))
            .map(|r| flat(&r))
            .collect();
        if !band.is_empty() {
            group.bands.push(band);
        }
    }

    /// The tile's group of a pen.
    fn group_of<'t>(&self, pen: &Pen, out: &'t mut TileBuilder) -> &'t mut PenGroup {
        if let Some(plot) = self.plot {
            let (color, weight) = plot.pen(pen.color, pen.index, pen.style, pen.weight);
            if self.display {
                // On the screen the weights show as `$LWDISPLAY` says.
                let weight = weight.filter(|_| self.header.lwdisplay);
                return out.group(color, weight, pen.shown_alpha());
            }
            return out.group(color, weight, pen.alpha);
        }
        let weight = (self.header.lwdisplay && pen.weight > 0.0).then_some(pen.weight);
        out.group(pen.color, weight, pen.shown_alpha())
    }

    /// A block reference's copies, each cut by its clip boundary
    /// (mitcad#5215) when it has one that cuts.
    fn insert(
        &self,
        insert: &Insert,
        clip: Option<&XClip>,
        map: &Affine,
        child: &Inherit,
        depth: usize,
        out: &mut TileBuilder,
    ) {
        if depth >= MAX_DEPTH {
            return;
        }
        let Some(def) = self.tables.blocks.get(insert.block) else {
            return;
        };
        let columns = insert.columns.max(1);
        let rows = insert.rows.max(1);
        let one = u64::from(columns) * u64::from(rows) > u64::from(MAX_INSTANCES);
        // Drawn as its first copy only when there are so many: they are a
        // fill of the screen, not a drawing.
        let (columns, rows) = if one { (1, 1) } else { (columns, rows) };
        for col in 0..columns {
            for row in 0..rows {
                let copy = insert_map(insert, def.base, col, row).then(map);
                let region = clip
                    .filter(|c| c.cuts())
                    .and_then(|c| Region::of(c, |p| copy.apply(p)));
                match region {
                    None => self.block(def, &copy, child, depth + 1, out),
                    Some(region) => {
                        let mut part = TileBuilder::default();
                        self.block(def, &copy, child, depth + 1, &mut part);
                        merge_cut(out, part, &region);
                    }
                }
            }
        }
    }

    /// A block's entities mapped by `map`: those its window shows, found
    /// through the block's own index.
    fn block(
        &self,
        def: &crate::tables::BlockDef,
        map: &Affine,
        child: &Inherit,
        depth: usize,
        out: &mut TileBuilder,
    ) {
        let Some(bounds) = def.entities.bounds() else {
            return;
        };
        let Some(placed) = map.rect(&bounds) else {
            return;
        };
        if !placed.intersects(&self.spec.window) || placed.size() < self.pixel {
            return;
        }
        let Some(local_window) = map.inverse().and_then(|inv| inv.rect(&self.spec.window)) else {
            return;
        };
        let local_pixel = self.pixel / map.stretch().max(1e-12);
        let shown = def.entities.view(&local_window, local_pixel);
        for chunk in &shown.chunks {
            for entity in &chunk.entities {
                self.entity(entity, map, child, depth, out);
            }
        }
    }

    /// A text run from its start, baseline direction, height and width in
    /// the entity's coordinates, mapped; None when it is smaller than a
    /// pixel.
    fn run(
        &self,
        map: &Affine,
        at: P2,
        along: P2,
        height: f64,
        width: f64,
        text: &str,
    ) -> Option<TextRun> {
        if text.trim().is_empty() || !(height.is_finite() && height > 0.0) {
            return None;
        }
        let up = [-along[1] * height, along[0] * height];
        let start = map.apply(at);
        let top = map.apply([at[0] + up[0], at[1] + up[1]]);
        let end = map.apply([at[0] + along[0] * width, at[1] + along[1] * width]);
        let height = dist(start, top);
        if height < self.pixel {
            return None;
        }
        Some(TextRun {
            at: start,
            height,
            rotation: (end[1] - start[1]).atan2(end[0] - start[0]),
            width: dist(start, end),
            text: text.to_string(),
            font: String::new(),
            oblique: 0.0,
            mirror: 0,
            bold: false,
            italic: false,
            clips: Vec::new(),
        })
    }

    /// A hatch: filled when solid, else its pattern's lines cut to its
    /// loops (filled when they are denser than the screen shows).
    fn hatch(&self, h: &Hatch, map: &Affine, tolerance: f64, pen: &Pen, group: &mut PenGroup) {
        let rings: Vec<Vec<P2>> = h
            .loops
            .iter()
            .map(|l| ring_of(&loop_curves(&l.boundary), tolerance, map))
            .filter(|r| r.len() >= 3)
            .collect();
        if rings.is_empty() {
            return;
        }
        if let Some(g) = &h.gradient {
            // A plot's style table applied to each of its colors as to a
            // solid fill's (mitcad#5034): chosen by the color's own index
            // and the hatch's plot style name.
            let plotted = |color: Option<[u8; 3]>, index: u8| match self.plot {
                Some(plot) => plot.color(color, index, pen.style),
                None => color,
            };
            let fill = gradient_fill(g, &rings, map, group.color.as_deref(), &plotted);
            group.gradients.push(fill);
            return;
        }
        let fill = |group: &mut PenGroup| {
            group
                .fills
                .push(rings.iter().map(|r| flat(r)).collect::<Vec<_>>());
        };
        if h.solid || h.pattern.eq_ignore_ascii_case("SOLID") || h.pattern_lines.is_empty() {
            fill(group);
            return;
        }
        let edges: Vec<(P2, P2)> = rings
            .iter()
            .flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()])))
            .collect();
        let Some(bounds) = Rect::of_points(rings.iter().flatten().copied()) else {
            return;
        };
        // The part of it the window shows: only its lines are made, so that
        // a large hatch zoomed in has its few lines (mitcad#6468).
        let window = self.spec.window.inflate(WINDOW_MARGIN * self.pixel);
        let seen = bounds.intersection(&window);
        for family in &h.pattern_lines {
            let dir_local = [family.angle.cos(), family.angle.sin()];
            let dir = map.vector(dir_local);
            let dir_len = dir[0].hypot(dir[1]);
            if dir_len <= 0.0 || dir_len.is_nan() {
                continue;
            }
            let dir = [dir[0] / dir_len, dir[1] / dir_len];
            let normal = [-dir[1], dir[0]];
            let base = map.apply(family.base);
            let offset = map.vector(family.offset);
            let spacing = offset[0] * normal[0] + offset[1] * normal[1];
            if spacing.abs() <= 0.0 || spacing.is_nan() {
                continue;
            }
            // Lines nearer than the screen shows are a fill, wherever the
            // window lies.
            if spacing.abs() < 1.5 * self.pixel {
                fill(group);
                return;
            }
            let Some(seen) = &seen else {
                continue;
            };
            // The family's lines across what is seen of the loops' bounds.
            let along_normal = |p: P2| (p[0] - base[0]) * normal[0] + (p[1] - base[1]) * normal[1];
            let corners = seen.corners();
            let lo = corners
                .iter()
                .map(|p| along_normal(*p))
                .fold(f64::INFINITY, f64::min);
            let hi = corners
                .iter()
                .map(|p| along_normal(*p))
                .fold(f64::NEG_INFINITY, f64::max);
            let (k0, k1) = {
                let a = lo / spacing;
                let b = hi / spacing;
                (a.min(b).ceil(), a.max(b).floor())
            };
            if k1 - k0 > MAX_HATCH_LINES {
                fill(group);
                return;
            }
            // The edges that reach one of these lines.
            let reach = spacing.abs();
            let near: Vec<&(P2, P2)> = edges
                .iter()
                .filter(|(p, q)| {
                    let (a, b) = (along_normal(*p), along_normal(*q));
                    a.max(b) >= lo - reach && a.min(b) <= hi + reach
                })
                .collect();
            let dashes = {
                // As long as the map makes lengths along these lines: in
                // a reference of unequal scales each direction has its
                // own (mitcad#6492).
                let pattern: Vec<f64> = family.dashes.iter().map(|d| d * dir_len).collect();
                let period: f64 = pattern.iter().map(|d| d.abs()).sum();
                (!pattern.is_empty()
                    && period > 2.0 * self.pixel
                    && pattern.iter().any(|d| *d < 0.0))
                .then_some(Dashes {
                    pattern,
                    period,
                    marks: Vec::new(),
                })
            };
            let mut k = k0;
            while k <= k1 {
                let origin = [base[0] + offset[0] * k, base[1] + offset[1] * k];
                k += 1.0;
                let Some((from, to)) = line_span(origin, dir, false, &window) else {
                    continue;
                };
                let mut ts: Vec<f64> = near
                    .iter()
                    .filter_map(|(p, q)| {
                        let d = [q[0] - p[0], q[1] - p[1]];
                        let denom = cross(dir, d);
                        if denom.abs() < 1e-15 {
                            return None;
                        }
                        let po = [p[0] - origin[0], p[1] - origin[1]];
                        let u = cross(po, dir) / denom;
                        (0.0..1.0).contains(&u).then_some(cross(po, d) / denom)
                    })
                    .collect();
                ts.sort_by(f64::total_cmp);
                for pair in ts.as_chunks::<2>().0 {
                    let (t0, t1) = (pair[0].max(from), pair[1].min(to));
                    if t0 > t1 {
                        continue;
                    }
                    let a = [origin[0] + dir[0] * t0, origin[1] + dir[1] * t0];
                    let b = [origin[0] + dir[0] * t1, origin[1] + dir[1] * t1];
                    match &dashes {
                        Some(d) => {
                            // The dashes start at the line's own origin,
                            // which `offset` moved along the line already
                            // (a staggered pattern, mitcad#6483): a line cut
                            // at the window goes on where the whole one
                            // would be in its pattern.
                            let phase = t0;
                            dash_polyline(&[a, b], d, phase, &mut group.lines, &mut group.dots);
                        }
                        None => group.lines.push(flat(&[a, b])),
                    }
                }
            }
        }
    }
}

/// A hatch's gradient as a view paints it (mitcad#4746): its colors
/// resolved (a color by layer or by block is the pen's), one color's
/// second the shade or tint of it, each of its own then through
/// `plotted` (a plot's style table by the color and its index,
/// mitcad#5034; the color itself on screen).
fn gradient_fill(
    g: &Gradient,
    rings: &[Vec<P2>],
    map: &Affine,
    pen: Option<&str>,
    plotted: &dyn Fn(Option<[u8; 3]>, u8) -> Option<[u8; 3]>,
) -> GradientFill {
    let mut colors: Vec<(Option<[u8; 3]>, u8)> = g
        .colors
        .iter()
        .map(|c| (own_rgb(*c), color_index(*c)))
        .collect();
    if g.one_color {
        colors.truncate(1);
        if let Some(&(first, index)) = colors.first() {
            colors.push((first.map(|c| tinted(c, g.tint)), index));
        }
    }
    while colors.len() < 2 {
        colors.push(colors.first().copied().unwrap_or((None, 7)));
    }
    // A color by layer or by block is the pen's, which a plot has
    // already given its style.
    let rgbs: Vec<Option<[u8; 3]>> = colors
        .into_iter()
        .map(|(c, index)| c.and_then(|c| plotted(Some(c), index)))
        .collect();
    let d = map.vector([g.angle.cos(), g.angle.sin()]);
    GradientFill {
        rings: rings.iter().map(|r| flat(r)).collect(),
        kind: g.name.to_ascii_lowercase(),
        angle: d[1].atan2(d[0]),
        shift: g.shift,
        colors: rgbs
            .into_iter()
            .map(|c| {
                c.map(|[r, green, b]| format!("#{r:02x}{green:02x}{b:02x}"))
                    .or_else(|| pen.map(str::to_string))
            })
            .collect(),
    }
}

/// A color shaded towards black (`tint` below 0.5) or tinted towards
/// white (above).
fn tinted(c: [u8; 3], tint: f64) -> [u8; 3] {
    let t = if tint.is_finite() {
        tint.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let (target, amount) = if t < 0.5 {
        (0.0, 1.0 - 2.0 * t)
    } else {
        (255.0, 2.0 * t - 1.0)
    };
    c.map(|v| {
        let v = f64::from(v);
        (v + (target - v) * amount).round().clamp(0.0, 255.0) as u8
    })
}

/// A polyline without a width into a group, its pattern running on over
/// its vertices as one (mitcad#6468): a dash goes round a corner. One of
/// more periods than a curve is dashed with goes segment by segment, each
/// from where the one before it ended in the pattern.
fn dashed_through(
    p: &Polyline,
    map: &Affine,
    tolerance: f64,
    dashes: Option<&Dashes>,
    group: &mut PenGroup,
) {
    let runs: Vec<Vec<P2>> = crate::wide::segments(p)
        .iter()
        .map(|s| {
            let middle = s.middle(tolerance);
            middle.into_iter().map(|q| map.apply(q)).collect()
        })
        .collect();
    let whole: f64 = runs.iter().map(|r| length(r)).sum();
    if dashes.is_none_or(|d| whole / d.period <= MAX_PERIODS) {
        let mut points: Vec<P2> = Vec::new();
        for run in runs {
            // Each segment starts where the one before it ended.
            points.extend(run.into_iter().skip(usize::from(!points.is_empty())));
        }
        stroke_into(points, dashes, 0.0, group);
        return;
    }
    let mut reached = 0.0;
    for run in runs {
        let next = reached + length(&run);
        stroke_into(run, dashes, reached, group);
        reached = next;
    }
}

/// A polyline into a group: dashed by its pattern, `phase` into its period
/// at the start, or whole.
fn stroke_into(points: Vec<P2>, dashes: Option<&Dashes>, phase: f64, group: &mut PenGroup) {
    if points.len() < 2 {
        return;
    }
    match dashes {
        Some(d) if length(&points) / d.period <= MAX_PERIODS => {
            dash_polyline(&points, d, phase, &mut group.lines, &mut group.dots);
        }
        _ => group.lines.push(flat(&points)),
    }
}

/// The drawing's Asian code page (`$DWGCODEPAGE`), None for a code page of
/// single bytes.
fn text_encoding(header: &Header) -> Option<BigEncoding> {
    header
        .other("$DWGCODEPAGE")
        .and_then(|v| v.groups.first())
        .and_then(|g| BigEncoding::from_codepage(&g.1))
}

/// A point's figure by `$PDMODE` and `$PDSIZE`: a dot (0), nothing (1), a
/// plus (2), a cross (3) or a tick up (4), with a circle (32) or a square
/// (64) round it; a dot alone when it would be smaller than a pixel.
fn point_figure(at: P2, header: &Header, view_height: f64, pixel: f64, group: &mut PenGroup) {
    let size = header.point_size(view_height);
    let half = size / 2.0;
    let mode = header.pdmode;
    if !(half.is_finite() && half > pixel) {
        if mode & 7 != 1 || mode & 96 != 0 {
            group.dots.extend([at[0], at[1]]);
        }
        return;
    }
    let line = |a: P2, b: P2, group: &mut PenGroup| group.lines.push(flat(&[a, b]));
    let [x, y] = at;
    match mode & 7 {
        0 => group.dots.extend([x, y]),
        2 => {
            line([x - half, y], [x + half, y], group);
            line([x, y - half], [x, y + half], group);
        }
        3 => {
            line([x - half, y - half], [x + half, y + half], group);
            line([x - half, y + half], [x + half, y - half], group);
        }
        4 => line([x, y], [x, y + half], group),
        _ => {}
    }
    if mode & 32 != 0 {
        let circle = Curve2::Circle {
            center: at,
            radius: half,
            start: 0.0,
        };
        group.lines.push(flat(&tessellate(&circle, 0.5 * pixel)));
    }
    if mode & 64 != 0 {
        group.lines.push(flat(&[
            [x - half, y - half],
            [x + half, y - half],
            [x + half, y + half],
            [x - half, y + half],
            [x - half, y - half],
        ]));
    }
}

/// The part of a line without end (or a ray from `base`) in `window`.
fn clip_line(base: P2, direction: P2, ray: bool, window: &Rect) -> Option<(P2, P2)> {
    let (t0, t1) = line_span(base, direction, ray, window)?;
    let at = |t: f64| [base[0] + direction[0] * t, base[1] + direction[1] * t];
    Some((at(t0), at(t1)))
}

/// The parameters (in `direction`s from `base`) between which a line
/// without end, or a ray, lies in `window`.
fn line_span(base: P2, direction: P2, ray: bool, window: &Rect) -> Option<(f64, f64)> {
    let mut t0 = if ray { 0.0 } else { f64::NEG_INFINITY };
    let mut t1 = f64::INFINITY;
    let sides = [
        (-direction[0], base[0] - window.min[0]),
        (direction[0], window.max[0] - base[0]),
        (-direction[1], base[1] - window.min[1]),
        (direction[1], window.max[1] - base[1]),
    ];
    for (p, q) in sides {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            t0 = t0.max(t);
        } else {
            t1 = t1.min(t);
        }
    }
    (t0.is_finite() && t1.is_finite() && t0 <= t1).then_some((t0, t1))
}

/// Whether an attribute definition of a block shows in its references: a
/// constant, visible one shows its value (mitcad#4747).
fn shows_in_block(a: &crate::kinds::AttDef) -> bool {
    a.modes & crate::blocks::ATTRIBUTE_CONSTANT != 0
        && a.modes & crate::blocks::ATTRIBUTE_INVISIBLE == 0
}

// A complex line type's shapes and texts (mitcad#4903).
mod complex_linetype;

#[cfg(test)]
mod tests;

// --- Highlights (mitcad#4739) ----------------------------------------------------

/// The most selected entities a highlight draws; past them a selection is
/// counted, not drawn, so that a large selection costs no more than a view.
pub const HIGHLIGHT_LIMIT: usize = 10_000;

/// What a view paints over the selected entities.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Highlight {
    /// Their lines, fills, dots and texts as the view draws them, in one
    /// group: the view paints it in its selection color.
    pub group: PenGroup,
    /// How many were drawn.
    pub drawn: usize,
    /// Whether some that the window shows were left out (past
    /// [`HIGHLIGHT_LIMIT`]).
    pub more: bool,
}

/// The selected entities of a space that the window shows, drawn as the
/// view draws them for a highlight. A selection of up to
/// [`HIGHLIGHT_LIMIT`] is walked; a larger one is looked up for the
/// entities the window shows (the space's spatial index). None when the
/// drawing has no such space.
pub fn render_selected(
    drafting: &Drafting,
    space: &SpaceId,
    spec: &ViewSpec,
    selection: &crate::select::Selection,
) -> Option<Highlight> {
    if selection.len() <= HIGHLIGHT_LIMIT {
        return render_entities(drafting, space, spec, selection.handles());
    }
    let store = drafting.space(space)?;
    let pixel = if spec.pixel.is_finite() && spec.pixel > 0.0 {
        spec.pixel
    } else {
        spec.window.width().max(spec.window.height()).max(1e-9) / 1000.0
    };
    let mut renderer = Renderer::new(drafting, space, spec, pixel);
    renderer.middle_lines = true;
    let mut out = TileBuilder::default();
    let mut more = false;
    'chunks: for chunk in &store.view(&spec.window, pixel).chunks {
        for entity in &chunk.entities {
            if !selection.contains(entity.handle) {
                continue;
            }
            if out.entities >= HIGHLIGHT_LIMIT {
                more = true;
                break 'chunks;
            }
            out.entities += 1;
            renderer.entity(entity, &Affine::IDENTITY, &Inherit::TOP, 0, &mut out);
        }
    }
    let drawn = out.entities;
    let mut group = PenGroup::default();
    for g in out.groups {
        group.lines.extend(g.lines);
        group.fills.extend(g.fills);
        group.bands.extend(g.bands);
        group.dots.extend(g.dots);
        group.texts.extend(g.texts);
    }
    Some(Highlight { group, drawn, more })
}

/// The entities of a space with these handles that the window shows, at
/// most [`HIGHLIGHT_LIMIT`], drawn as the view draws them in one group: a
/// selection's highlight, a live preview's entities (mitcad#5542). None
/// when the drawing has no such space.
pub fn render_entities(
    drafting: &Drafting,
    space: &SpaceId,
    spec: &ViewSpec,
    handles: &[Handle],
) -> Option<Highlight> {
    use crate::rect::Extent;
    use crate::store::StoreItem;
    let store = drafting.space(space)?;
    let pixel = if spec.pixel.is_finite() && spec.pixel > 0.0 {
        spec.pixel
    } else {
        spec.window.width().max(spec.window.height()).max(1e-9) / 1000.0
    };
    let mut renderer = Renderer::new(drafting, space, spec, pixel);
    renderer.middle_lines = true;
    let mut out = TileBuilder::default();
    let mut more = false;
    for h in handles {
        let Some(entity) = store.get(*h) else {
            continue;
        };
        let shown = match entity.extent() {
            Extent::Rect(r) => r.intersects(&spec.window),
            Extent::Unbounded => true,
            Extent::Empty => false,
        };
        if !shown {
            continue;
        }
        if out.entities >= HIGHLIGHT_LIMIT {
            more = true;
            break;
        }
        out.entities += 1;
        renderer.entity(entity, &Affine::IDENTITY, &Inherit::TOP, 0, &mut out);
    }
    let drawn = out.entities;
    let mut group = PenGroup::default();
    for g in out.groups {
        group.lines.extend(g.lines);
        group.fills.extend(g.fills);
        group.bands.extend(g.bands);
        group.dots.extend(g.dots);
        group.texts.extend(g.texts);
    }
    Some(Highlight { group, drawn, more })
}

// Texts, multileaders and tables (mitcad#4744).
pub(crate) mod annotation;

// Dimensions without a block, by the sheets' dimension drawing
// (mitcad#4745).
mod dimension;

// Annotational dimensional constraints, drawn as dimensions (mitcad#4753).
mod constraints;
pub use constraints::{CONSTRAINTS_TOKEN, constraints_token};

// Raster images and PDF underlays (mitcad#5219).
mod underlay;
pub use underlay::ImagePaint;
pub(crate) use underlay::inside as inside_ring;

// Splines divided by the view's tolerance (mitcad#6468).
mod spline;

// Dashed hatch patterns in references of unequal scales (mitcad#6492).
#[cfg(test)]
mod hatch_scale_tests;

// Polylines with a width (mitcad#6196).
#[cfg(test)]
mod wide_tests;

// Staggered hatch patterns (mitcad#6483).
#[cfg(test)]
mod hatch_stagger_tests;
