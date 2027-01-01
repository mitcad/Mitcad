// SPDX-License-Identifier: MIT
//! Raster images and PDF underlays (mitcad#5219): images attached by
//! their files (a definition per file, shared by its images), clipped by
//! a boundary (a rectangle or a polygon, kept inside or outside), their
//! brightness, contrast and fade adjusted and their transparency turned
//! on; pages of PDF files attached as underlays, drawn as their vectors,
//! clipped, faded, their contrast lowered, shown in one color, their
//! layers turned off one by one and snapped to.
//!
//! The files are found as external references' are: a stored path
//! relative to the drawing's (or the design's) folder, else as it is, else
//! the file's name in that folder. Reading an image's pixels is the app's
//! (it draws them); here only an image file's header is read
//! ([`image_info`]). A PDF page is read by MitCad's own reader
//! ([`pdf_page`]), and kept with the drawing's definition
//! ([`crate::styles::PdfDef`]), so that it draws without its file.

pub mod image_file;
pub(crate) mod pdf_file;
pub mod pdf_page;
pub mod samples;
#[cfg(test)]
mod tests;

pub use image_file::{ImageInfo, image_info};
pub use pdf_page::{page_count, read_page};

// A PDF page's texts, images, shadings, clipping paths and dashes
// (mitcad#5319).
pub(crate) mod pdf_clip;
pub(crate) mod pdf_color;
pub(crate) mod pdf_font;
pub(crate) mod pdf_function;
pub mod pdf_image;
pub(crate) mod pdf_shading;
#[cfg(test)]
mod tests_5319;

pub use pdf_image::{image_dir, image_file, set_image_dir};

// A PDF underlay converted to entities (mitcad#8119).
mod convert;

pub use convert::{Converted, MAX_CONVERTED, convert_pdf};

use std::path::{Path, PathBuf};

use mitcad_geom2d::geometry::{P2, sub};
use serde::{Deserialize, Serialize};

use crate::entity::{EntityKind, is_default};
use crate::handle::Handle;
use crate::kinds::{
    Image, PdfUnderlay, UNDERLAY_CLIPPED, UNDERLAY_INVERTED, UNDERLAY_MONOCHROME, clip_polygon,
};
use crate::raw::{Attached, RawGroup, XData};
use crate::space::{Drafting, SpaceId};
use crate::styles::{ImageDef, PdfDef};
use crate::xref::XrefFiles;

// --- A PDF page as MitCad read it ------------------------------------------------------

/// A layer (an optional content group) of a PDF file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfLayer {
    pub name: String,
    /// The file shows it (its default configuration's).
    pub on: bool,
}

/// A path of a PDF page, in millimetres from the page's lower left
/// corner as the page is shown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfPath {
    /// Its layer, by its index in [`PdfPage::layers`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<u32>,
    /// The color it is stroked in; None not stroked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<[u8; 3]>,
    /// The color it is filled with; None not filled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<[u8; 3]>,
    /// A fill by the even-odd rule (else non-zero, drawn even-odd).
    #[serde(default, skip_serializing_if = "is_default")]
    pub even_odd: bool,
    /// The stroke's width, millimetres on the page.
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: f64,
    /// Its parts, each flat points `x0, y0, x1, y1, …`; a closed one
    /// repeats its first point.
    pub parts: Vec<Vec<f64>>,
}

/// A page of a PDF file as MitCad read it: its size, its file's layers
/// and its paths.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PdfPage {
    /// Its width and height in millimetres as shown.
    #[serde(default)]
    pub size: [f64; 2],
    /// How many pages the file has.
    #[serde(default, skip_serializing_if = "is_default")]
    pub pages: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<PdfLayer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<PdfPath>,
    /// Texts of the page, which are not drawn (their font is one MitCad
    /// does not read, mitcad#5319).
    #[serde(default, skip_serializing_if = "is_default")]
    pub texts: usize,
    /// Images of the page, which are not drawn (their coding is one
    /// MitCad does not read).
    #[serde(default, skip_serializing_if = "is_default")]
    pub images: usize,
    /// The page had more points than an underlay keeps: the paths after
    /// them were left out.
    #[serde(default, skip_serializing_if = "is_default")]
    pub truncated: bool,
    /// A key of its content, for the views' tiles.
    #[serde(default, skip_serializing_if = "is_default")]
    pub key: u64,
    /// Its texts drawn in a font MitCad has, where the file does not
    /// embed theirs, and the insertion points of those drawn as their
    /// glyphs' outlines among the paths (mitcad#5319).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<PdfText>,
    /// Its images (mitcad#5319).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rasters: Vec<PdfImage>,
    /// Shadings of the page, which are not drawn (mitcad#5319).
    #[serde(default, skip_serializing_if = "is_default")]
    pub shadings: usize,
    /// Why what is not drawn is not, in words (each once).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<String>,
}

fn cap_height() -> f64 {
    0.7
}

/// A text of a PDF page (mitcad#5319): one shown string, or its part up
/// to a gap the page puts in it, in millimetres on the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfText {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<u32>,
    /// It is drawn before the page's path of this index.
    #[serde(default, skip_serializing_if = "is_default")]
    pub order: u32,
    /// The start of its baseline.
    pub at: [f64; 2],
    /// From its start to its end along its baseline (its advance).
    pub along: [f64; 2],
    /// Its font size's height from its baseline up.
    pub up: [f64; 2],
    pub text: String,
    /// Its font's name (without a subset's tag).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub font: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub italic: bool,
    /// The height of its font's capitals, a share of its size.
    #[serde(default = "cap_height")]
    pub cap: f64,
    pub color: [u8; 3],
    /// Drawn as its glyphs' outlines among the page's paths (the file
    /// embeds its font): kept for its insertion point.
    #[serde(default, skip_serializing_if = "is_default")]
    pub outlined: bool,
    /// The page's paths that draw its letters, by their indices: the first
    /// and the one after the last (mitcad#8119). None for a text not drawn
    /// as outlines, and in a page read before MitCad kept them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyphs: Option<[u32; 2]>,
    /// The file does not name some of its letters: `text` lacks them.
    #[serde(default, skip_serializing_if = "is_default")]
    pub unnamed: bool,
    /// The page's clip it is drawn within: rings, flat points, even-odd;
    /// empty when the page does not clip it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clip: Vec<Vec<f64>>,
}

/// An image of a PDF page (mitcad#5319), placed in millimetres on the
/// page, with its pixels as a PNG or JPEG file's bytes in base 64.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfImage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<u32>,
    /// It is drawn before the page's path of this index.
    #[serde(default, skip_serializing_if = "is_default")]
    pub order: u32,
    /// The outer corner of its lower left pixel.
    pub at: [f64; 2],
    /// Its whole width along its rows.
    pub u: [f64; 2],
    /// Its whole height up its columns.
    pub v: [f64; 2],
    pub pixels: [u32; 2],
    /// Its bytes are a JPEG file's (else a PNG file's).
    #[serde(default, skip_serializing_if = "is_default")]
    pub jpeg: bool,
    /// It has transparent pixels.
    #[serde(default, skip_serializing_if = "is_default")]
    pub alpha: bool,
    /// The SHA-256 of its bytes, its file's name in the cache.
    pub id: String,
    pub data: String,
    /// The page's clip it is drawn within, as a text's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clip: Vec<Vec<f64>>,
}

impl PdfPage {
    /// Whether the page was not read (a definition whose file was never
    /// found).
    pub fn is_empty(&self) -> bool {
        self.size == [0.0, 0.0]
            && self.paths.is_empty()
            && self.layers.is_empty()
            && self.runs.is_empty()
            && self.rasters.is_empty()
    }

    /// Whether an underlay shows a path's layer: the file shows it and
    /// the underlay has not turned it off.
    pub fn shows(&self, layer: Option<u32>, off: &[String]) -> bool {
        let Some(l) = layer.and_then(|i| self.layers.get(i as usize)) else {
            return true;
        };
        let turned_off = off.iter().any(|o| o == &l.name);
        let turned_on = off
            .iter()
            .any(|o| o.strip_prefix('+') == Some(l.name.as_str()));
        if l.on { !turned_off } else { turned_on }
    }

    /// What the page leaves out, in words; None when it draws whole.
    /// Only what is still not drawn is counted (mitcad#5319): texts in a
    /// font MitCad does not read, images of a coding it does not read,
    /// shadings it cannot paint, and why.
    pub fn left_out_note(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.texts > 0 {
            parts.push(count(self.texts, "text", "texts"));
        }
        if self.images > 0 {
            parts.push(count(self.images, "image", "images"));
        }
        if self.shadings > 0 {
            parts.push(count(self.shadings, "shading", "shadings"));
        }
        if parts.is_empty() && !self.truncated {
            return None;
        }
        let mut note = String::new();
        if !parts.is_empty() {
            let one = self.texts + self.images + self.shadings == 1;
            let listed = match parts.len() {
                1 => parts[0].clone(),
                n => format!("{} and {}", parts[..n - 1].join(", "), parts[n - 1]),
            };
            note = format!(
                "the PDF page’s {listed} {} not drawn",
                if one { "is" } else { "are" }
            );
            if !self.reasons.is_empty() {
                note.push_str(" (");
                note.push_str(&self.reasons.join("; "));
                note.push(')');
            }
        }
        if self.truncated {
            if !note.is_empty() {
                note.push_str("; ");
            }
            note.push_str(
                "the page has more lines than an underlay keeps: the last ones are not drawn",
            );
        }
        Some(note)
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

// --- Files -----------------------------------------------------------------------------

/// The file a stored path names: relative to the folder, else as it is,
/// else its name in the folder (a drawing moved with its files). None
/// when none is there.
pub fn find_file(stored: &str, files: &XrefFiles) -> Option<PathBuf> {
    let file = files.file(stored);
    if file.is_file() {
        return Some(file);
    }
    let name = stored
        .rsplit(['/', '\\'])
        .next()
        .filter(|n| !n.is_empty())?;
    let beside = files.folder.as_ref()?.join(name);
    beside.is_file().then_some(beside)
}

/// A file's name without its folder and extension, for a definition's
/// name.
fn base_name(stored: &str) -> String {
    let name = stored.rsplit(['/', '\\']).next().unwrap_or(stored);
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);
    if stem.is_empty() {
        "image".to_string()
    } else {
        stem.to_string()
    }
}

fn same_path(a: &str, b: &str) -> bool {
    let norm = |p: &str| p.replace('\\', "/").to_lowercase();
    norm(a) == norm(b)
}

/// A name no entry of a table has yet: the name, else with ` (2)`, ….
fn unique_name(name: &str, taken: &[String]) -> String {
    let free = |n: &str| !taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    if free(name) {
        return name.to_string();
    }
    (2..)
        .map(|i| format!("{name} ({i})"))
        .find(|n| free(n))
        .unwrap_or_else(|| name.to_string())
}

// --- Attaching -------------------------------------------------------------------------

/// Where and how large an attached image or page is placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placing {
    /// Its lower left corner.
    pub at: P2,
    /// A factor of its size.
    pub scale: f64,
    /// Radians, counter-clockwise.
    pub rotation: f64,
}

impl Default for Placing {
    fn default() -> Self {
        Placing {
            at: [0.0, 0.0],
            scale: 1.0,
            rotation: 0.0,
        }
    }
}

fn check_placing(p: &Placing) -> Result<(), String> {
    if !(p.at[0].is_finite() && p.at[1].is_finite() && p.rotation.is_finite()) {
        return Err("The insertion point or the rotation is no number.".to_string());
    }
    if !(p.scale.is_finite() && p.scale > 0.0) {
        return Err("The scale must be a number greater than 0.".to_string());
    }
    Ok(())
}

/// An image's width in its space's unit at scale 1: its real size where
/// the file names its resolution and the space has a unit, else one unit
/// (as the format's other programs place an image of no resolution).
fn image_width(d: &Drafting, space: &SpaceId, info: &ImageInfo) -> f64 {
    let unit_mm = match space {
        SpaceId::Model => d.header.units.mm_per_unit(),
        SpaceId::Paper(_) => Some(1.0),
    };
    match (info.dpi, unit_mm) {
        (Some([x, _]), Some(mm)) if x > 0.0 && mm > 0.0 => {
            f64::from(info.pixels[0]) / x * 25.4 / mm
        }
        _ => 1.0,
    }
}

/// Attaches an image: its file's definition (the one the drawing has for
/// the path, else a new one) and an image placed by its lower left corner,
/// scale and rotation, on the space's current layer. `stored` is the path
/// as the drawing names the file. Returns the image's handle.
pub fn attach_image(
    d: &mut Drafting,
    space: &SpaceId,
    stored: &str,
    info: &ImageInfo,
    place: &Placing,
) -> Result<Handle, String> {
    check_placing(place)?;
    if d.space(space).is_none() {
        return Err("The sheet is not in the drawing.".to_string());
    }
    let [w_px, h_px] = info.pixels;
    if w_px == 0 || h_px == 0 {
        return Err("The image has no pixels.".to_string());
    }
    let found = d
        .tables
        .image_defs
        .iter()
        .find(|e| same_path(&e.path, stored))
        .map(|e| e.handle);
    let definition = match found {
        Some(h) => h,
        None => {
            let handle = d.next_handle();
            let name = unique_name(
                &base_name(stored),
                &d.tables
                    .image_defs
                    .iter()
                    .map(|e| e.name.clone())
                    .collect::<Vec<_>>(),
            );
            let (pixel_size, resolution_units) = match info.dpi {
                Some([x, y]) if x > 0.0 && y > 0.0 => ([1.0 / x, 1.0 / y], 5),
                _ => ([1.0, 1.0], 0),
            };
            d.tables_mut().image_defs.insert(ImageDef {
                handle,
                name,
                path: stored.to_string(),
                pixels: [f64::from(w_px), f64::from(h_px)],
                pixel_size,
                loaded: true,
                resolution_units,
                found: String::new(),
                attached: Default::default(),
            });
            handle
        }
    };
    let width = image_width(d, space, info) * place.scale;
    let pixel = width / f64::from(w_px);
    // Pixels not square by the file's resolution keep their shape.
    let aspect = match info.dpi {
        Some([x, y]) if x > 0.0 && y > 0.0 => x / y,
        _ => 1.0,
    };
    let (s, c) = place.rotation.sin_cos();
    let u = [pixel * c, pixel * s];
    let v = [-pixel * aspect * s, pixel * aspect * c];
    let image = Image {
        at: place.at,
        u,
        v,
        size: [f64::from(w_px), f64::from(h_px)],
        definition,
        reactor: Handle::NONE,
        // Shown, shown when not aligned with the screen, clipped by its
        // whole rectangle.
        display: 7,
        clipping: false,
        brightness: 50,
        contrast: 50,
        fade: 0,
        clip_type: 1,
        clip: full_clip(w_px, h_px),
        clip_inverted: false,
    };
    let common = d.new_common();
    d.add(space, common, EntityKind::Image(Box::new(image)))
        .ok_or_else(|| "The sheet is not in the drawing.".to_string())
}

/// An image's clip boundary of its whole rectangle, in pixels.
fn full_clip(w: u32, h: u32) -> Vec<P2> {
    vec![[-0.5, -0.5], [f64::from(w) - 0.5, f64::from(h) - 0.5]]
}

/// Attaches a page of a PDF file as an underlay: the definition the
/// drawing has for the path and page, else a new one with the page read
/// (`content`), and an underlay placed by the page's lower left corner,
/// scale and rotation, on the current layer. Returns its handle.
pub fn attach_pdf(
    d: &mut Drafting,
    space: &SpaceId,
    stored: &str,
    page: usize,
    content: PdfPage,
    place: &Placing,
) -> Result<Handle, String> {
    check_placing(place)?;
    if d.space(space).is_none() {
        return Err("The sheet is not in the drawing.".to_string());
    }
    if page == 0 {
        return Err("The pages are numbered from 1.".to_string());
    }
    let page_text = page.to_string();
    let found = d
        .tables
        .pdf_defs
        .iter()
        .find(|e| same_path(&e.path, stored) && e.page == page_text)
        .map(|e| e.handle);
    let size = content.size;
    let definition = match found {
        Some(h) => {
            if let Some(def) = d.tables_mut().pdf_defs.get_mut(h) {
                def.content = content;
            }
            h
        }
        None => {
            let handle = d.next_handle();
            let name = unique_name(
                &format!("{} - {page}", base_name(stored)),
                &d.tables
                    .pdf_defs
                    .iter()
                    .map(|e| e.name.clone())
                    .collect::<Vec<_>>(),
            );
            d.tables_mut().pdf_defs.insert(PdfDef {
                handle,
                name,
                path: stored.to_string(),
                page: page_text,
                content,
                attached: Default::default(),
            });
            handle
        }
    };
    let underlay = PdfUnderlay {
        definition,
        at: place.at,
        scale: [place.scale, place.scale],
        rotation: place.rotation,
        flags: crate::kinds::UNDERLAY_SHOWN,
        contrast: 100,
        fade: 0,
        clip: Vec::new(),
        layers_off: Vec::new(),
        unit_mm: d.mm_per_unit(space),
        page: size,
    };
    let common = d.new_common();
    d.add(space, common, EntityKind::PdfUnderlay(Box::new(underlay)))
        .ok_or_else(|| "The sheet is not in the drawing.".to_string())
}

/// Every space's and block's entities that a predicate picks, removed;
/// how many.
fn remove_everywhere(d: &mut Drafting, pick: impl Fn(&EntityKind) -> bool) -> usize {
    let mut removed = 0;
    let mut spaces = vec![SpaceId::Model];
    spaces.extend(d.papers.keys().cloned().map(SpaceId::Paper));
    for id in &spaces {
        let handles: Vec<Handle> = d
            .space(id)
            .map(|s| {
                s.iter()
                    .filter(|e| pick(&e.kind))
                    .map(|e| e.handle)
                    .collect()
            })
            .unwrap_or_default();
        if let Some(store) = d.space_mut(id) {
            removed += store.remove_many(&handles).len();
        }
    }
    let blocks: Vec<Handle> = d
        .tables
        .blocks
        .iter()
        .filter(|b| b.entities.iter().any(|e| pick(&e.kind)))
        .map(|b| b.handle)
        .collect();
    for b in blocks {
        if let Some(block) = d.tables_mut().blocks.get_mut(b) {
            let handles: Vec<Handle> = block
                .entities
                .iter()
                .filter(|e| pick(&e.kind))
                .map(|e| e.handle)
                .collect();
            removed += block.entities.remove_many(&handles).len();
        }
    }
    removed
}

/// Remembers where the file of the images of a stored path is on this
/// computer (an attached file, as the caller found it), for the views.
pub fn remember_found(d: &mut Drafting, stored: &str, file: &Path) {
    let defs: Vec<Handle> = d
        .tables
        .image_defs
        .iter()
        .filter(|e| same_path(&e.path, stored))
        .map(|e| e.handle)
        .collect();
    for h in defs {
        if let Some(def) = d.tables_mut().image_defs.get_mut(h) {
            def.found = file.to_string_lossy().into_owned();
            def.loaded = true;
        }
    }
}

/// Detaches an image's file: its definition and every image of it, in
/// every space and block. Returns how many images were removed; refused
/// for a definition the drawing does not have.
pub fn detach_image(d: &mut Drafting, definition: Handle) -> Result<usize, String> {
    if !d.tables.image_defs.contains(definition) {
        return Err("The drawing has no such image file attached.".to_string());
    }
    let removed = remove_everywhere(
        d,
        |k| matches!(k, EntityKind::Image(i) if i.definition == definition),
    );
    d.tables_mut().image_defs.remove(definition);
    Ok(removed)
}

/// Detaches a PDF page: its definition and every underlay of it.
pub fn detach_pdf(d: &mut Drafting, definition: Handle) -> Result<usize, String> {
    if !d.tables.pdf_defs.contains(definition) {
        return Err("The drawing has no such PDF page attached.".to_string());
    }
    let removed = remove_everywhere(
        d,
        |k| matches!(k, EntityKind::PdfUnderlay(u) if u.definition == definition),
    );
    d.tables_mut().pdf_defs.remove(definition);
    Ok(removed)
}

// --- Clipping --------------------------------------------------------------------------

/// A change of an image's or an underlay's clip.
#[derive(Clone, Debug, PartialEq)]
pub enum ClipEdit {
    /// The boundary it has, applied.
    On,
    /// The boundary kept, not applied.
    Off,
    /// The boundary removed: it shows whole.
    Delete,
    /// What is outside the boundary kept instead of what is inside (and
    /// back).
    Invert,
    /// A new boundary, in the space's coordinates: two opposite corners
    /// of a rectangle, or a polygon of three points or more; `inverted`
    /// keeps what is outside it.
    Boundary { points: Vec<P2>, inverted: bool },
}

/// A point of an image's space in its pixels (DXF's clip coordinates: the
/// first pixel's center at 0, 0, rows down); None for an image of no
/// area.
pub fn image_pixel(i: &Image, p: P2) -> Option<P2> {
    let det = i.u[0] * i.v[1] - i.u[1] * i.v[0];
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let d = sub(p, i.at);
    let a = (d[0] * i.v[1] - d[1] * i.v[0]) / det;
    let b = (i.u[0] * d[1] - i.u[1] * d[0]) / det;
    Some([a - 0.5, i.size[1] - 0.5 - b])
}

/// A point of an image's pixels in its space.
pub fn image_point(i: &Image, px: P2) -> P2 {
    let a = px[0] + 0.5;
    let b = i.size[1] - 0.5 - px[1];
    [
        i.at[0] + i.u[0] * a + i.v[0] * b,
        i.at[1] + i.u[1] * a + i.v[1] * b,
    ]
}

/// An image's clip boundary in its space, a closed polygon (no repeated
/// point); None when it is not clipped.
pub fn image_clip_ring(i: &Image) -> Option<Vec<P2>> {
    if !i.clipping || i.clip.len() < 2 {
        return None;
    }
    let ring: Vec<P2> = if i.clip_type == 1 || i.clip.len() == 2 {
        let [a, b] = [i.clip[0], i.clip[1]];
        vec![a, [b[0], a[1]], b, [a[0], b[1]]]
    } else {
        let mut ring = i.clip.clone();
        if ring.len() > 3 && ring.first() == ring.last() {
            ring.pop();
        }
        ring
    };
    Some(ring.into_iter().map(|p| image_point(i, p)).collect())
}

/// An underlay's clip boundary in its space; None when it is not
/// clipped.
pub fn underlay_clip_ring(u: &PdfUnderlay) -> Option<Vec<P2>> {
    if !u.clipped() {
        return None;
    }
    let own = clip_polygon(&u.clip)?;
    Some(own.into_iter().map(|p| u.place(p)).collect())
}

fn check_boundary(points: &[P2]) -> Result<(), String> {
    if points.len() < 2
        || points
            .iter()
            .any(|p| !(p[0].is_finite() && p[1].is_finite()))
    {
        return Err("A clip boundary needs two corners or three points or more.".to_string());
    }
    let ring = clip_polygon(points)
        .ok_or_else(|| "A clip boundary needs two corners or three points or more.".to_string())?;
    let mut area = 0.0;
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        area += a[0] * b[1] - b[0] * a[1];
    }
    if area.abs() < 1e-12 {
        return Err("The clip boundary has no area.".to_string());
    }
    Ok(())
}

/// Applies a clip change to an image or an underlay of a space; refused
/// in words for another entity or a boundary of no area.
pub fn clip(d: &mut Drafting, space: &SpaceId, h: Handle, edit: &ClipEdit) -> Result<(), String> {
    let Some(entity) = d.space(space).and_then(|s| s.get(h)) else {
        return Err("The image is not in the space.".to_string());
    };
    let mut changed = (**entity).clone();
    match &mut changed.kind {
        EntityKind::Image(i) => clip_image(i, edit)?,
        EntityKind::PdfUnderlay(u) => clip_underlay(u, edit)?,
        _ => return Err("Only images and PDF underlays are clipped here.".to_string()),
    }
    d.place(&mut changed);
    if let Some(store) = d.space_mut(space) {
        store.replace(changed);
    }
    Ok(())
}

fn clip_image(i: &mut Image, edit: &ClipEdit) -> Result<(), String> {
    match edit {
        ClipEdit::On => {
            if i.clip.len() < 2 {
                return Err("The image has no clip boundary to turn on.".to_string());
            }
            i.clipping = true;
            i.display |= 4;
        }
        ClipEdit::Off => {
            i.clipping = false;
            i.display &= !4;
        }
        ClipEdit::Delete => {
            i.clipping = false;
            i.display &= !4;
            i.clip_type = 1;
            i.clip = full_clip(i.size[0] as u32, i.size[1] as u32);
            i.clip_inverted = false;
        }
        ClipEdit::Invert => {
            if !i.clipping {
                return Err("The image is not clipped.".to_string());
            }
            i.clip_inverted = !i.clip_inverted;
        }
        ClipEdit::Boundary { points, inverted } => {
            check_boundary(points)?;
            let mut pixels = Vec::with_capacity(points.len());
            for p in points {
                pixels
                    .push(image_pixel(i, *p).ok_or_else(|| "The image has no area.".to_string())?);
            }
            if pixels.len() == 2 {
                let [a, b] = [pixels[0], pixels[1]];
                i.clip_type = 1;
                i.clip = vec![
                    [a[0].min(b[0]), a[1].min(b[1])],
                    [a[0].max(b[0]), a[1].max(b[1])],
                ];
            } else {
                i.clip_type = 2;
                if pixels.first() != pixels.last() {
                    pixels.push(pixels[0]);
                }
                i.clip = pixels;
            }
            i.clipping = true;
            i.display |= 4;
            i.clip_inverted = *inverted;
        }
    }
    Ok(())
}

fn clip_underlay(u: &mut PdfUnderlay, edit: &ClipEdit) -> Result<(), String> {
    match edit {
        ClipEdit::On => {
            if u.clip.len() < 2 {
                return Err("The underlay has no clip boundary to turn on.".to_string());
            }
            u.flags |= UNDERLAY_CLIPPED;
        }
        ClipEdit::Off => u.flags &= !UNDERLAY_CLIPPED,
        ClipEdit::Delete => {
            u.flags &= !(UNDERLAY_CLIPPED | UNDERLAY_INVERTED);
            u.clip.clear();
        }
        ClipEdit::Invert => {
            if !u.clipped() {
                return Err("The underlay is not clipped.".to_string());
            }
            u.flags ^= UNDERLAY_INVERTED;
        }
        ClipEdit::Boundary { points, inverted } => {
            check_boundary(points)?;
            let mut own = Vec::with_capacity(points.len());
            for p in points {
                own.push(
                    u.unplace(*p)
                        .ok_or_else(|| "The underlay has a scale of 0.".to_string())?,
                );
            }
            if own.len() == 2 {
                let [a, b] = [own[0], own[1]];
                own = vec![
                    [a[0].min(b[0]), a[1].min(b[1])],
                    [a[0].max(b[0]), a[1].max(b[1])],
                ];
            }
            u.clip = own;
            u.flags |= UNDERLAY_CLIPPED;
            if *inverted {
                u.flags |= UNDERLAY_INVERTED;
            } else {
                u.flags &= !UNDERLAY_INVERTED;
            }
        }
    }
    Ok(())
}

// --- Adjusting -------------------------------------------------------------------------

/// A change of images' or underlays' look; what is None is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Adjust {
    /// An image's brightness, 0 to 100.
    pub brightness: Option<u8>,
    /// An image's contrast 0 to 100; an underlay's 20 to 100.
    pub contrast: Option<u8>,
    /// An image's fade 0 to 100; an underlay's 0 to 80.
    pub fade: Option<u8>,
    /// An underlay drawn in one color.
    pub monochrome: Option<bool>,
}

fn check_range(name: &str, v: Option<u8>, low: u8, high: u8) -> Result<(), String> {
    match v {
        Some(v) if v < low || v > high => {
            Err(format!("The {name} is a number from {low} to {high}."))
        }
        _ => Ok(()),
    }
}

/// Adjusts the images and underlays among the handles of a space (the
/// rest left as they are); returns how many changed. Refused in words for
/// a value out of its range, which differs for images and underlays.
pub fn adjust(
    d: &mut Drafting,
    space: &SpaceId,
    handles: &[Handle],
    a: &Adjust,
) -> Result<usize, String> {
    let Some(store) = d.space(space) else {
        return Err("The sheet is not in the drawing.".to_string());
    };
    let kinds: Vec<(Handle, bool)> = handles
        .iter()
        .filter_map(|h| {
            store.get(*h).and_then(|e| match &e.kind {
                EntityKind::Image(_) => Some((*h, true)),
                EntityKind::PdfUnderlay(_) => Some((*h, false)),
                _ => None,
            })
        })
        .collect();
    if kinds.iter().any(|(_, image)| *image) {
        check_range("brightness", a.brightness, 0, 100)?;
        check_range("contrast", a.contrast, 0, 100)?;
        check_range("fade", a.fade, 0, 100)?;
    }
    if kinds.iter().any(|(_, image)| !*image) {
        check_range("contrast of a PDF underlay", a.contrast, 20, 100)?;
        check_range("fade of a PDF underlay", a.fade, 0, 80)?;
    }
    let Some(store) = d.space_mut(space) else {
        return Ok(0);
    };
    let mut changed = 0;
    for (h, _) in kinds {
        store.modify(h, |e| match &mut e.kind {
            EntityKind::Image(i) => {
                if let Some(v) = a.brightness {
                    i.brightness = v;
                }
                if let Some(v) = a.contrast {
                    i.contrast = v;
                }
                if let Some(v) = a.fade {
                    i.fade = v;
                }
            }
            EntityKind::PdfUnderlay(u) => {
                if let Some(v) = a.contrast {
                    u.contrast = v;
                }
                if let Some(v) = a.fade {
                    u.fade = v;
                }
                match a.monochrome {
                    Some(true) => u.flags |= UNDERLAY_MONOCHROME,
                    Some(false) => u.flags &= !UNDERLAY_MONOCHROME,
                    None => {}
                }
            }
            _ => {}
        });
        changed += 1;
    }
    Ok(changed)
}

/// Turns the transparency of the images among the handles on or off
/// (`transparency`); returns how many images there were.
pub fn set_transparency(d: &mut Drafting, space: &SpaceId, handles: &[Handle], on: bool) -> usize {
    let Some(store) = d.space_mut(space) else {
        return 0;
    };
    let mut changed = 0;
    for h in handles {
        let is_image = store
            .get(*h)
            .is_some_and(|e| matches!(e.kind, EntityKind::Image(_)));
        if !is_image {
            continue;
        }
        store.modify(*h, |e| {
            if let EntityKind::Image(i) = &mut e.kind {
                if on {
                    i.display |= 8;
                } else {
                    i.display &= !8;
                }
            }
        });
        changed += 1;
    }
    changed
}

/// Turns a layer of an underlay's page on or off (`ulayers`); refused in
/// words for a layer its page does not have.
pub fn set_underlay_layer(
    d: &mut Drafting,
    space: &SpaceId,
    h: Handle,
    layer: &str,
    on: bool,
) -> Result<(), String> {
    let Some(EntityKind::PdfUnderlay(u)) = d.space(space).and_then(|s| s.get(h)).map(|e| &e.kind)
    else {
        return Err("The entity is no PDF underlay.".to_string());
    };
    let Some(def) = d.tables.pdf_defs.get(u.definition) else {
        return Err("The underlay’s PDF page is not in the drawing.".to_string());
    };
    let Some(found) = def
        .content
        .layers
        .iter()
        .find(|l| l.name.eq_ignore_ascii_case(layer.trim()))
    else {
        return Err(format!("The PDF page has no layer “{}”.", layer.trim()));
    };
    let (name, shown_by_file) = (found.name.clone(), found.on);
    let Some(store) = d.space_mut(space) else {
        return Ok(());
    };
    store.modify(h, |e| {
        if let EntityKind::PdfUnderlay(u) = &mut e.kind {
            let plus = format!("+{name}");
            u.layers_off.retain(|l| l != &name && l != &plus);
            // A layer the file shows is listed when turned off, one it
            // hides with `+` when turned on.
            match (shown_by_file, on) {
                (true, false) => u.layers_off.push(name.clone()),
                (false, true) => u.layers_off.push(plus),
                _ => {}
            }
        }
    });
    Ok(())
}

// --- Snapping to a page ------------------------------------------------------------------

/// The most segments of a page the object snaps look at near the pointer.
const MAX_SNAP_SEGMENTS: usize = 4096;

/// The texts of an underlay's page near a rectangle of its space, for the
/// object snaps (`PDFOSNAP`, mitcad#5319): the insertion points (the
/// starts of their baselines) of those its layers show and its clip
/// keeps, and the edges of the boxes of those drawn in a font MitCad has
/// (a text drawn as its glyphs' outlines is snapped to as its paths are),
/// in its space.
pub fn text_snaps(
    u: &PdfUnderlay,
    tables: &crate::tables::Tables,
    near: &crate::rect::Rect,
) -> (Vec<(P2, P2)>, Vec<P2>) {
    let mut edges = Vec::new();
    let mut inserts = Vec::new();
    let Some(page) = tables
        .pdf_defs
        .get(u.definition)
        .map(|d| &d.content)
        .filter(|c| !c.is_empty())
    else {
        return (edges, inserts);
    };
    let unit = if u.unit_mm > 0.0 && u.unit_mm.is_finite() {
        u.unit_mm
    } else {
        1.0
    };
    let clip = underlay_clip_ring(u);
    let inverted = u.flags & UNDERLAY_INVERTED != 0;
    let kept = |p: P2| match &clip {
        Some(ring) => crate::render::inside_ring(ring, p) != inverted,
        None => true,
    };
    let place = |p: [f64; 2]| u.place([p[0] / unit, p[1] / unit]);
    let page_kept = |t: &PdfText, p: [f64; 2]| {
        if t.clip.is_empty() {
            return true;
        }
        let rings: Vec<Vec<P2>> = t
            .clip
            .iter()
            .map(|r| r.as_chunks::<2>().0.to_vec())
            .collect();
        rings.iter().filter(|r| pdf_clip::inside_ring(r, p)).count() % 2 == 1
    };
    for t in &page.runs {
        if !page.shows(t.layer, &u.layers_off) || !page_kept(t, t.at) {
            continue;
        }
        let at = place(t.at);
        if near.contains(at) && kept(at) {
            inserts.push(at);
        }
        if t.outlined || edges.len() >= MAX_SNAP_SEGMENTS {
            continue;
        }
        let rise = [t.up[0] * t.cap, t.up[1] * t.cap];
        let corners = [
            t.at,
            [t.at[0] + t.along[0], t.at[1] + t.along[1]],
            [
                t.at[0] + t.along[0] + rise[0],
                t.at[1] + t.along[1] + rise[1],
            ],
            [t.at[0] + rise[0], t.at[1] + rise[1]],
        ];
        for k in 0..4 {
            let (a, b) = (place(corners[k]), place(corners[(k + 1) % 4]));
            let box_near = crate::rect::Rect::new(a, b).intersects(near);
            if box_near && kept([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]) {
                edges.push((a, b));
            }
        }
    }
    (edges, inserts)
}

/// The geometry of an underlay's page near a rectangle of its space, for
/// the object snaps (`PDFOSNAP`): the segments of its shown paths that
/// meet the rectangle (those its clip keeps), and the centres of its
/// closed parts that are circles, in its space.
pub fn snap_geometry(
    u: &PdfUnderlay,
    tables: &crate::tables::Tables,
    near: &crate::rect::Rect,
) -> (Vec<(P2, P2)>, Vec<P2>) {
    let mut segments = Vec::new();
    let mut centres = Vec::new();
    let Some(page) = tables
        .pdf_defs
        .get(u.definition)
        .map(|d| &d.content)
        .filter(|c| !c.is_empty())
    else {
        return (segments, centres);
    };
    let unit = if u.unit_mm > 0.0 && u.unit_mm.is_finite() {
        u.unit_mm
    } else {
        1.0
    };
    // The rectangle on the page, in millimetres.
    let corners = [
        near.min,
        [near.max[0], near.min[1]],
        near.max,
        [near.min[0], near.max[1]],
    ];
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for c in corners {
        let Some(p) = u.unplace(c) else {
            return (segments, centres);
        };
        for k in 0..2 {
            lo[k] = lo[k].min(p[k] * unit);
            hi[k] = hi[k].max(p[k] * unit);
        }
    }
    let meets = |a: P2, b: P2| {
        a[0].min(b[0]) <= hi[0]
            && a[0].max(b[0]) >= lo[0]
            && a[1].min(b[1]) <= hi[1]
            && a[1].max(b[1]) >= lo[1]
    };
    let clip = underlay_clip_ring(u);
    let inverted = u.flags & UNDERLAY_INVERTED != 0;
    let kept = |p: P2| match &clip {
        Some(ring) => crate::render::inside_ring(ring, p) != inverted,
        None => true,
    };
    let place = |x: f64, y: f64| u.place([x / unit, y / unit]);
    for path in &page.paths {
        if !page.shows(path.layer, &u.layers_off) {
            continue;
        }
        for part in &path.parts {
            let points: Vec<P2> = part.as_chunks::<2>().0.to_vec();
            for w in points.windows(2) {
                if segments.len() >= MAX_SNAP_SEGMENTS {
                    return (segments, centres);
                }
                if !meets(w[0], w[1]) {
                    continue;
                }
                let (a, b) = (place(w[0][0], w[0][1]), place(w[1][0], w[1][1]));
                let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                if kept(mid) {
                    segments.push((a, b));
                }
            }
            if let Some(c) = circle_centre(&points) {
                let at = place(c[0], c[1]);
                if near.contains(at) && kept(at) {
                    centres.push(at);
                }
            }
        }
    }
    (segments, centres)
}

/// The centre of a closed part that is a circle (eight points or more, all
/// as far from their middle within 1 %).
fn circle_centre(points: &[P2]) -> Option<P2> {
    if points.len() < 9 || points.first() != points.last() {
        return None;
    }
    let ring = &points[..points.len() - 1];
    let n = ring.len() as f64;
    let c = [
        ring.iter().map(|p| p[0]).sum::<f64>() / n,
        ring.iter().map(|p| p[1]).sum::<f64>() / n,
    ];
    let radii: Vec<f64> = ring
        .iter()
        .map(|p| (p[0] - c[0]).hypot(p[1] - c[1]))
        .collect();
    let mean = radii.iter().sum::<f64>() / n;
    (mean > 0.0 && radii.iter().all(|r| (r - mean).abs() <= 0.01 * mean)).then_some(c)
}

/// The application of MitCad's own extended data on a PDF underlay in a
/// DXF file: the page layers turned off (`ulayers`).
pub const UNDERLAY_APP: &str = "MITCAD";

/// The marker of the layers' list in [`UNDERLAY_APP`]'s extended data.
const LAYERS_OFF: &str = "ULAYERS";

/// An underlay's page layers turned off as extended data for a file.
pub fn layers_off_xdata(u: &PdfUnderlay) -> XData {
    let mut groups = vec![RawGroup(1000, LAYERS_OFF.to_string())];
    groups.extend(u.layers_off.iter().map(|l| RawGroup(1000, l.clone())));
    XData {
        app: UNDERLAY_APP.to_string(),
        groups,
    }
}

/// The page layers turned off that a file's underlay carries in
/// [`UNDERLAY_APP`]'s extended data, taken out of it (the rest kept).
pub fn take_layers_off(attached: &mut Attached) -> Vec<String> {
    let Some(at) = attached.xdata.iter().position(|x| {
        x.app.eq_ignore_ascii_case(UNDERLAY_APP)
            && x.groups.first().is_some_and(|g| g.1 == LAYERS_OFF)
    }) else {
        return Vec::new();
    };
    let x = attached.xdata.remove(at);
    x.groups
        .into_iter()
        .skip(1)
        .filter(|g| g.0 == 1000)
        .map(|g| g.1)
        .collect()
}

// --- Loading the files ----------------------------------------------------------------

/// What loading a drawing's images and PDF pages found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loaded {
    /// Images whose files were not found.
    pub images_missing: usize,
    /// PDF pages read.
    pub pages_read: usize,
    /// PDF pages whose files were not found or did not read.
    pub pages_missing: usize,
    /// Notes in words.
    pub notes: Vec<String>,
}

/// Reads the drawing's PDF pages from their files (found by
/// [`find_file`]), sets each underlay's page size and unit, marks the
/// image definitions whose files are there, and says what was not found:
/// for a drawing just read from a file.
pub fn load_files(d: &mut Drafting, files: &XrefFiles) -> Loaded {
    let mut out = Loaded::default();
    let defs: Vec<(Handle, String)> = d
        .tables
        .image_defs
        .iter()
        .map(|e| (e.handle, e.path.clone()))
        .collect();
    let mut missing_defs = Vec::new();
    for (h, path) in defs {
        let file = find_file(&path, files);
        let found = file.is_some();
        if let Some(def) = d.tables_mut().image_defs.get_mut(h) {
            def.loaded = found;
            def.found = file
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        if !found {
            missing_defs.push(h);
        }
    }
    if !missing_defs.is_empty() {
        out.images_missing = count_images(d, &missing_defs);
        if out.images_missing > 0 {
            out.notes.push(format!(
                "{} not found: {} drawn as a frame with the file’s path",
                count(out.images_missing, "image’s file was", "images’ files were"),
                if out.images_missing == 1 {
                    "it is"
                } else {
                    "they are"
                }
            ));
        }
    }
    let pages: Vec<(Handle, String, String)> = d
        .tables
        .pdf_defs
        .iter()
        .map(|e| (e.handle, e.path.clone(), e.page.clone()))
        .collect();
    for (h, path, page) in pages {
        let number = page.trim().parse::<usize>().unwrap_or(1).max(1);
        let read = find_file(&path, files)
            .ok_or_else(|| "its file was not found".to_string())
            .and_then(|f| std::fs::read(&f).map_err(|e| e.to_string()))
            .and_then(|bytes| read_page(bytes, number));
        match read {
            Ok(content) => {
                out.pages_read += 1;
                if let Some(note) = content.left_out_note() {
                    out.notes.push(note);
                }
                let size = content.size;
                if let Some(def) = d.tables_mut().pdf_defs.get_mut(h) {
                    def.content = content;
                }
                set_page_sizes(d, h, size);
            }
            Err(e) => {
                out.pages_missing += 1;
                out.notes.push(format!(
                    "a PDF underlay’s page could not be read ({e}): it is drawn as a frame"
                ));
            }
        }
    }
    out
}

/// How many images of the definitions the drawing has.
fn count_images(d: &Drafting, defs: &[Handle]) -> usize {
    let is = |k: &EntityKind| matches!(k, EntityKind::Image(i) if defs.contains(&i.definition));
    let in_spaces: usize = std::iter::once(&d.model)
        .chain(d.papers.values())
        .map(|s| s.iter().filter(|e| is(&e.kind)).count())
        .sum();
    let in_blocks: usize = d
        .tables
        .blocks
        .iter()
        .map(|b| b.entities.iter().filter(|e| is(&e.kind)).count())
        .sum();
    in_spaces + in_blocks
}

/// Sets the page size of a definition's underlays in every space (their
/// unit taken from their space, as read from a file).
fn set_page_sizes(d: &mut Drafting, def: Handle, size: [f64; 2]) {
    let mut spaces = vec![SpaceId::Model];
    spaces.extend(d.papers.keys().cloned().map(SpaceId::Paper));
    for id in spaces {
        let unit_mm = d.mm_per_unit(&id);
        let handles: Vec<Handle> = d
            .space(&id)
            .map(|s| {
                s.iter()
                    .filter(
                        |e| matches!(&e.kind, EntityKind::PdfUnderlay(u) if u.definition == def),
                    )
                    .map(|e| e.handle)
                    .collect()
            })
            .unwrap_or_default();
        if let Some(store) = d.space_mut(&id) {
            store.modify_many(&handles, |e| {
                if let EntityKind::PdfUnderlay(u) = &mut e.kind {
                    u.page = size;
                    // A file's underlay has its file's unit (the reader's);
                    // one without a unit takes its space's.
                    if u.unit_mm <= 0.0 || !u.unit_mm.is_finite() {
                        u.unit_mm = unit_mm;
                    }
                }
            });
        }
    }
}

// --- The list ---------------------------------------------------------------------------

/// An attached image file or PDF page, as `drafting_images` lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Attachment {
    /// `image` or `pdf`.
    pub kind: &'static str,
    /// Its definition's handle.
    pub handle: String,
    pub name: String,
    /// The path as the drawing names it.
    pub path: String,
    /// Its file is there.
    pub found: bool,
    /// A PDF's page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// An image's size in pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pixels: Option<[f64; 2]>,
    /// A PDF page's layers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<String>,
    /// Its images or underlays in the spaces.
    pub placed: Vec<Placed>,
}

/// An image or underlay placed, as `drafting_images` lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Placed {
    pub handle: String,
    /// `model` or the sheet's key.
    pub space: String,
    pub at: P2,
    /// Its clip: `none`, `on`, `off`; inverted or not.
    pub clip: &'static str,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub clip_inverted: bool,
    /// The clip boundary in the space (a closed polygon).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub boundary: Vec<P2>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brightness: Option<u8>,
    pub contrast: u8,
    pub fade: u8,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub transparent: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub monochrome: bool,
    /// An underlay's page layers turned off.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layers_off: Vec<String>,
}

fn space_name(id: &SpaceId) -> String {
    match id {
        SpaceId::Model => "model".to_string(),
        SpaceId::Paper(k) => k.clone(),
    }
}

/// The drawing's attached image files and PDF pages with their images
/// and underlays; `files` finds the files (None: each `found` is the
/// definition's loaded flag, a PDF's whether its page was read).
pub fn attachments(d: &Drafting, files: Option<&XrefFiles>) -> Vec<Attachment> {
    let mut spaces = vec![SpaceId::Model];
    spaces.extend(d.papers.keys().cloned().map(SpaceId::Paper));
    let mut out = Vec::new();
    for def in d.tables.image_defs.iter() {
        let found = files.map_or(def.loaded, |f| find_file(&def.path, f).is_some());
        let mut placed = Vec::new();
        for id in &spaces {
            for e in d.space(id).into_iter().flat_map(|s| s.iter()) {
                if let EntityKind::Image(i) = &e.kind
                    && i.definition == def.handle
                {
                    let whole = full_clip(i.size[0] as u32, i.size[1] as u32);
                    let boundary = if i.clip.len() >= 2 && i.clip != whole {
                        let probe = Image {
                            clipping: true,
                            ..(**i).clone()
                        };
                        image_clip_ring(&probe).unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    placed.push(Placed {
                        handle: e.handle.hex(),
                        space: space_name(id),
                        at: i.at,
                        clip: if i.clipping {
                            "on"
                        } else if boundary.is_empty() {
                            "none"
                        } else {
                            "off"
                        },
                        clip_inverted: i.clip_inverted,
                        boundary,
                        brightness: Some(i.brightness),
                        contrast: i.contrast,
                        fade: i.fade,
                        transparent: i.display & 8 != 0,
                        monochrome: false,
                        layers_off: Vec::new(),
                    });
                }
            }
        }
        out.push(Attachment {
            kind: "image",
            handle: def.handle.hex(),
            name: def.name.clone(),
            path: def.path.clone(),
            found,
            page: None,
            pixels: Some(def.pixels),
            layers: Vec::new(),
            placed,
        });
    }
    for def in d.tables.pdf_defs.iter() {
        let found = files.map_or(!def.content.is_empty(), |f| {
            find_file(&def.path, f).is_some()
        });
        let mut placed = Vec::new();
        for id in &spaces {
            for e in d.space(id).into_iter().flat_map(|s| s.iter()) {
                if let EntityKind::PdfUnderlay(u) = &e.kind
                    && u.definition == def.handle
                {
                    let boundary = clip_polygon(&u.clip)
                        .map(|r| r.into_iter().map(|p| u.place(p)).collect())
                        .unwrap_or_default();
                    placed.push(Placed {
                        handle: e.handle.hex(),
                        space: space_name(id),
                        at: u.at,
                        clip: if u.clipped() {
                            "on"
                        } else if u.clip.is_empty() {
                            "none"
                        } else {
                            "off"
                        },
                        clip_inverted: u.flags & UNDERLAY_INVERTED != 0,
                        boundary,
                        brightness: None,
                        contrast: u.contrast,
                        fade: u.fade,
                        transparent: false,
                        monochrome: u.flags & UNDERLAY_MONOCHROME != 0,
                        layers_off: u.layers_off.clone(),
                    });
                }
            }
        }
        out.push(Attachment {
            kind: "pdf",
            handle: def.handle.hex(),
            name: def.name.clone(),
            path: def.path.clone(),
            found,
            page: Some(def.page.clone()),
            pixels: None,
            layers: def.content.layers.iter().map(|l| l.name.clone()).collect(),
            placed,
        });
    }
    out
}
