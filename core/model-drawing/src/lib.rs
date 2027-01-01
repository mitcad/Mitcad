// SPDX-License-Identifier: MIT
//! The drawing layout and writers of Mitcad (mitcad#471, mitcad#707), a
//! crate of its own above the model (mitcad#777): orthographic views of
//! bodies with hidden lines removed, their dimensions and annotations,
//! hole tables and parts lists, a frame and a title block from a sheet
//! template on a sheet, written as PDF, SVG, DXF or DWG (the
//! `export_drawing` command and the drawings kept in the design,
//! `model-api/src/drawing.rs` and `drawings.rs`, reference/drawing-views.md).
//!
//! The kernel projects the views (`Kernel::project_view`) and finds the
//! round holes (`Kernel::round_holes`); this crate lays them out on the
//! sheet ([`compose`]) and writes the files ([`svg`], [`pdf`], [`dxf`],
//! [`dwg`]) without any geometry library. Detail views and breaks cut the
//! projected lines in the view's plane ([`clip`]).
//!
//! What a design keeps of a drawing (its definition, [`def`], with the
//! stored annotations, tables and templates) stays in the model
//! (`mitcad_model::drawing`), which every design file reads; this crate
//! re-exports all of it under the same paths, so `mitcad_model_drawing::…`
//! names everything of drawings, and adds the layout to the modules
//! [`annotate`], [`tables`] and [`template`].

pub mod annotate;
// B-splines cut and turned exactly (mitcad#853).
pub mod bspline;
pub mod clip;
pub mod compose;
// Details smaller than the pen as sharp corners, threads by ISO 6410
// (mitcad#1112).
pub mod convention;
// Cut sheets: flat parts' outlines at 1:1 as DXF and SVG (mitcad#853).
pub mod cut_sheet;
pub mod dwg;
pub mod dxf;
pub mod pdf;
// A title block's images as PDF images (mitcad#1625).
pub mod pdf_image;
pub mod sheet;
// Dimensions snapped to the spacing of the one placed before
// (mitcad#1173).
pub mod spacing;
pub mod svg;
// A title block's SVG images as paths for PDF, DXF and DWG (mitcad#1627).
pub mod svg_image;
pub mod tables;
pub mod template;
// Weld symbols by ISO 2553 and AWS A2.4 (mitcad#2350).
pub mod weld;
// Shaded views' faces lit in their bodies' colours (mitcad#2660).
pub mod shade;
// Each body's own section hatching (mitcad#3135).
pub mod hatching;
// Drawing annotations in colors of their own on the sheet and in the
// files (mitcad#3188).
#[cfg(test)]
mod annotation_color_tests;
// A center mark's and a centerline's ends and pattern set by hand
// (mitcad#3466).
#[cfg(test)]
mod center_reach_tests;
// A view's automatic centrelines of a stepped shaft and its bore, one
// chain line per axis (mitcad#3526).
#[cfg(test)]
mod centerline_axis_tests;
// Parts nested on stock sheets for a CNC router and the job's PDF
// (mitcad#3362).
pub mod nesting;
// Edge break symbols by ISO 13715 (mitcad#3793).
pub mod edge_break;
// A sheet template made from a DWG or DXF drawing of one, or a template
// file holding such a drawing (mitcad#3855, Import Template…).
pub mod template_import;
// Hangul on sheets, in the PDF, the SVG and the DXF, and the KS drafting
// coverage (mitcad#4011).
#[cfg(test)]
mod hangul_ks_tests;
// A drawing's Decimal Separator, point or comma, in the numbers the
// layout writes (mitcad#4118).
#[cfg(test)]
mod decimal_separator_4118_tests;
// A Korean note's text style in the DXF and DWG files names a font with
// Hangul (mitcad#4020); test-only by its own `#![cfg(test)]`.
mod hangul_export_tests;
// A cylindrical or conical face laid flat as Export Face as DXF writes it
// (mitcad#4131).
pub mod developed_face;
// Snap to Grid (mitcad#4137).
pub mod grid;
// A drawing's Extension Line Gap and extension lines from a marked hole
// centre (mitcad#4359).
#[cfg(test)]
mod extension_gap_4359_tests;
// An angle dimension's sector chosen by its placing click and Flip to
// Supplementary Angle (mitcad#4500).
#[cfg(test)]
mod angle_sector_4500_tests;
// An angle on a circle seen edge on, the straight line the view draws
// (mitcad#6126).
#[cfg(test)]
mod angle_edge_on_6126_tests;
// A shaded view's faces painted so that the nearest face shows at each
// point (mitcad#5141).
pub mod shade_order;
#[cfg(test)]
mod shade_order_5141_tests;
// A planar face's own outline as Export Face as DXF's This face only
// writes it (mitcad#5281).
pub mod face_outline;
// A tangent edge through a point where another ends on it drawn whole
// (mitcad#5396).
#[cfg(test)]
mod tangent_run_on_5396_tests;
// Bold, Italic and Underline of drawn texts, and custom tables filled by
// hand on a sheet (mitcad#5430).
pub mod custom_table;
// A page of the Notebook on a sheet (mitcad#8137).
pub mod notebook_page;
#[cfg(test)]
mod text_style_5430_tests;

// A linear dimension parallel or perpendicular to a reference edge
// (mitcad#5429).
#[cfg(test)]
mod edge_direction_5429_tests;
// A sheet's 2D drafting as plotted, its viewports through the drafting
// renderer with the sheet's plot settings, for the PDF and SVG writers
// (mitcad#4749).
pub mod plot;
#[cfg(test)]
mod plot_tests;
// A hatch's gradient plotted as the Model tab paints it, for the PDF and
// SVG writers (mitcad#5034).
pub mod plot_gradient;
#[cfg(test)]
mod plot_gradient_tests;
// A 2D drafting image plotted in PDF and SVG (mitcad#5219).
pub mod plot_image;
#[cfg(test)]
mod plot_image_tests;
// BMP, GIF and TIFF images decoded for PDF plots (mitcad#5318).
#[cfg(test)]
mod plot_image_5318_tests;
mod raster_files;
// Fax-coded TIFF images in several strips or tiles decoded, JPEG-coded
// TIFF images in strips joined into one JPEG stream, for PDF plots
// (mitcad#5332).
#[cfg(test)]
mod plot_image_5332_tests;
mod raster_fax;
mod tiff_jpeg;
// JPEG-coded TIFF images in tiles (or in strips that cannot be joined) as
// a tile's image object in its cell, CMYK ones as `/DeviceCMYK`, for PDF
// plots (mitcad#5349).
#[cfg(test)]
mod plot_image_5349_tests;

// A table docked to the sheet's frame or title block (mitcad#5473).
pub mod table_dock;
// A circle seen tilted: the ellipse the view draws (mitcad#6148).
pub mod seen_ellipse;
#[cfg(test)]
mod seen_ellipse_6148_tests;
// Inspection balloons, fiducials and the PDF's fillable inspection fields
// (mitcad#6963).
pub mod inspection;
#[cfg(test)]
mod inspection_6963_tests;
mod pdf_form;
// A hole callout's pitch circle and the placeholders of its Replace Value
// (mitcad#6706).
pub mod hole_words;
// Parts on sheets cut from edge to edge, for a table or panel saw.
pub mod straight_cuts;
// A saw plan's sheets as pages with their cuts in words.
pub mod saw_pages;

use std::sync::Arc;

use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

// The model's drawing definitions, the command's options and the view
// types the kernel works out, under the paths they had in the model.
pub use mitcad_model::drawing::*;

// --- Views projected before -------------------------------------------------

/// How many projections (and shadings) [`ProjectionCache`] keeps.
const CACHED_PROJECTIONS: usize = 64;
/// How many bodies' edges and round faces it keeps: one per body a sheet
/// shows, so a bound of its own, well above the views' (mitcad#717: a
/// sheet of more than 64 bodies threw them out on every draw). A body's
/// older versions go when a new one is kept (mitcad#718), so this bounds
/// bodies, not versions.
const CACHED_GEOMETRIES: usize = 4096;
/// How many placed bodies' round holes it keeps (hole tables and the
/// automatic annotations, mitcad#718).
const CACHED_HOLES: usize = 1024;
/// How many answers of one body on one section, detail or broken view it
/// keeps (what a parts list counts and a pick's cut faces, mitcad#722):
/// one per body and view, so a bound of its own like the geometries', and
/// apart from the views' projections, which they would push out.
const CACHED_BODY_VIEWS: usize = 4096;

type Entries<T> = std::sync::Mutex<std::collections::VecDeque<(u128, std::sync::Arc<T>)>>;
/// Bodies' geometries, each with its body's own key and its version's.
type BodyEntries = std::sync::Mutex<
    std::collections::VecDeque<(u128, u128, std::sync::Arc<annotate::BodyGeometry>)>,
>;

/// Views the kernel projected (and shaded views' faces), by the
/// fingerprint of what they show and how (the bodies' shape versions and
/// placements, the view's spec), so that asking for a drawing again
/// projects only what changed (mitcad#707). Separate from modelling
/// results: drawing changes no state. The least recently used go first.
#[derive(Default)]
#[doc(hidden)]
pub struct ProjectionCache {
    inner: Entries<ViewProjection>,
    shading: Entries<Shading>,
    /// The bodies' named edges and round faces (annotations, mitcad#707
    /// phase 2), by body and shape version; each with the body's own key,
    /// so that a new version replaces the old one.
    geometry: BodyEntries,
    /// A placed body's round holes with their threads, by body, shape
    /// version, placement and threads; found without a warning (a failure
    /// is tried again, mitcad#722).
    holes: Entries<Holes>,
    /// A body's volume, by body and shape version (a title block's mass,
    /// mitcad#707 phase 4).
    volumes: Entries<f64>,
    /// How large a nest's copy is on its sheet (mitcad#7222): length, width
    /// and thickness, by body, shape version and placement there; what
    /// tells whether the nest is out of date.
    copy_sizes: Entries<[f64; 3]>,
    /// What one body shows on a section, a detail or a broken view, by
    /// body, shape version, placement, view spec, circle and breaks
    /// (mitcad#722).
    body_views: Entries<BodyInView>,
    /// Cut sheets' parts worked out (mitcad#853), by body, shape version,
    /// placement and the face chosen.
    part_views: Entries<cut_sheet::PartView>,
    /// The silhouettes of a body's curved faces seen along one direction
    /// (mitcad#1909), by body, shape version and direction: what a view's
    /// picks are found on beside its edges, worked out once per view
    /// direction rather than on every move of the pointer.
    silhouettes: Entries<Silhouettes>,
    /// The `threads` query's answer with the recompute it was asked after
    /// (mitcad#1112: every view draws its threads by convention, and
    /// measuring a modelled thread's face is slow, mitcad#878).
    threads: std::sync::Mutex<Option<(u64, std::sync::Arc<serde_json::Value>)>>,
    /// Linked drawing views drawn from their designs' files (mitcad#3661),
    /// by the file's text, the drawing, the view and the scale: reading and
    /// working out a linked design is slow, so a sheet drawn again, or a
    /// linked view moved, reads it only after the file changed.
    linked: Entries<LinkedDrawn>,
    /// What a view's picks are found among (mitcad#4888: its bodies'
    /// edges, round faces and silhouettes as it sees them), by the view's
    /// projection, its bodies' shape versions and placements and its spec:
    /// worked out once per view rather than on every pick of an annotation
    /// tool's hover and click. Of the api's own type, which this crate
    /// does not know.
    picks: Entries<PickData>,
    /// The hidden and tangent lines of the bodies a view shows near a pick
    /// (mitcad#4888, `drawing_pick`'s hidden and tangent lines of
    /// mitcad#3499), by those bodies' shape versions and placements and the
    /// view's spec: apart from the views' projections, which they would
    /// push out. With the grid they are found on by where they lie
    /// (mitcad#5041), of the api's own type.
    near_lines: Entries<PickData>,
    /// Why a projection failed (mitcad#4888), by the key it would have been
    /// kept by: a projection that fails is not asked of the kernel again
    /// until what it shows changes. A cancelled one is not kept.
    failed: Entries<String>,
    /// A view's picks as far as a cancel let their build go (mitcad#5041:
    /// the job preparing them gives way to a click), by the view's picks'
    /// key: the next build goes on from there. Of the api's own type.
    partial_picks: Entries<PickData>,
}

/// How many linked drawing views [`ProjectionCache`] keeps.
const CACHED_LINKED: usize = 64;
/// How many views' picks [`ProjectionCache`] keeps (mitcad#4888).
const CACHED_PICKS: usize = 16;
/// How many projections of bodies near a pick it keeps (mitcad#4888).
const CACHED_NEAR_LINES: usize = 256;
/// How many failed projections it remembers (mitcad#4888).
const CACHED_FAILED: usize = 256;
/// How many views' picks stopped by a cancel it keeps (mitcad#5041).
const CACHED_PARTIAL_PICKS: usize = 4;

/// A view's picks as the api works them out (mitcad#4888), kept by
/// [`ProjectionCache`] without this crate knowing their type.
#[doc(hidden)]
pub type PickData = dyn std::any::Any + Send + Sync;

/// A linked drawing view drawn in its own design (mitcad#3661): its
/// groups (its lines, label, dimensions and annotations) with its anchor at
/// the sheet's origin, their box, and the view's words as its design names
/// it.
#[derive(Debug, Clone, PartialEq)]
#[doc(hidden)]
pub struct LinkedDrawn {
    pub groups: Vec<sheet::Group>,
    pub bounds: compose::Bounds,
    /// Its drawing's name now.
    pub drawing: String,
    /// The view's kind (`base`, `section`, …) and its label, if any.
    pub kind: String,
    pub label: Option<String>,
    /// A model space view's number (mitcad#5591, mitcad#6105): a `base` view
    /// of its drawing's 2D model space, named Model Space View N; None for
    /// the other views.
    pub model_space: Option<u32>,
    /// The index of the sheet of its drawing that holds it.
    pub sheet: usize,
    /// The scale it was drawn at.
    pub scale: f64,
    /// That scale as an architectural scale (mitcad#5188), `5/8" =
    /// 1'-0"`: the one chosen for it on the sheet that shows it, else its
    /// view's own in its drawing; None for a ratio.
    pub scale_notation: Option<String>,
    /// Its sheet's warnings about this view, as its design gives them.
    pub warnings: Vec<String>,
    /// The model strokes its design leaves off `groups` where the view is
    /// shaded with Edges off (mitcad#4720, [`compose::Composed::kept_strokes`]),
    /// for the line work of the DXF and the DWG of the sheet that shows it.
    pub kept_strokes: Vec<compose::KeptStrokes>,
}

/// What one body shows on a section, a detail or a broken view, from its
/// own projection there: whether any line of it is left (a parts list
/// counts it, mitcad#718) and its cut faces as the view shows them (picks
/// on a section's cut faces).
#[derive(Debug, Clone, Default, PartialEq)]
#[doc(hidden)]
pub struct BodyInView {
    pub seen: bool,
    pub cuts: Vec<CutFace>,
}

/// A shaded view's faces: polygons in view coordinates, each with its
/// gradient in its body's colour (mitcad#2660), the farthest first.
#[doc(hidden)]
pub type Shading = Vec<(Vec<P2>, shade::Gradient)>;

/// A body's curved faces with their silhouettes seen along one direction
/// (mitcad#1909), in the body's coordinates.
#[doc(hidden)]
pub type Silhouettes = Vec<(
    mitcad_model::topo::FaceName,
    Vec<mitcad_model::kernel::Curve3>,
)>;

/// A placed body's round holes.
pub(crate) type Holes = Vec<compose::HoleInput>;

fn cached<T: ?Sized>(entries: &Entries<T>, key: u128) -> Option<std::sync::Arc<T>> {
    // Least recently used first: a hit moves to the back.
    let mut entries = entries.lock().ok()?;
    let i = entries.iter().position(|(k, _)| *k == key)?;
    let entry = entries.remove(i)?;
    let value = std::sync::Arc::clone(&entry.1);
    entries.push_back(entry);
    Some(value)
}

fn keep<T: ?Sized>(entries: &Entries<T>, key: u128, value: std::sync::Arc<T>, limit: usize) {
    if let Ok(mut entries) = entries.lock() {
        entries.retain(|(k, _)| *k != key);
        entries.push_back((key, value));
        while entries.len() > limit {
            entries.pop_front();
        }
    }
}

impl ProjectionCache {
    pub fn projection(&self, key: u128) -> Option<std::sync::Arc<ViewProjection>> {
        cached(&self.inner, key)
    }

    pub fn keep_projection(&self, key: u128, value: std::sync::Arc<ViewProjection>) {
        keep(&self.inner, key, value, CACHED_PROJECTIONS);
    }

    pub fn shading(&self, key: u128) -> Option<std::sync::Arc<Shading>> {
        cached(&self.shading, key)
    }

    pub fn keep_shading(&self, key: u128, value: std::sync::Arc<Shading>) {
        keep(&self.shading, key, value, CACHED_PROJECTIONS);
    }

    /// A linked drawing view drawn before (mitcad#3661).
    pub fn linked_view(&self, key: u128) -> Option<std::sync::Arc<LinkedDrawn>> {
        cached(&self.linked, key)
    }

    pub fn keep_linked_view(&self, key: u128, value: std::sync::Arc<LinkedDrawn>) {
        keep(&self.linked, key, value, CACHED_LINKED);
    }

    pub fn geometry(&self, key: u128) -> Option<std::sync::Arc<annotate::BodyGeometry>> {
        let mut entries = self.geometry.lock().ok()?;
        let i = entries.iter().position(|(_, k, _)| *k == key)?;
        let entry = entries.remove(i)?;
        let value = std::sync::Arc::clone(&entry.2);
        entries.push_back(entry);
        Some(value)
    }

    /// Keeps a body's geometry (`body`: the body's own key, `key`: its
    /// version's), throwing out the body's older versions.
    pub fn keep_geometry(
        &self,
        body: u128,
        key: u128,
        value: std::sync::Arc<annotate::BodyGeometry>,
    ) {
        if let Ok(mut entries) = self.geometry.lock() {
            entries.retain(|(b, k, _)| *b != body && *k != key);
            entries.push_back((body, key, value));
            while entries.len() > CACHED_GEOMETRIES {
                entries.pop_front();
            }
        }
    }

    /// How many bodies' geometries it keeps.
    pub fn geometries(&self) -> usize {
        self.geometry.lock().map_or(0, |e| e.len())
    }

    pub fn holes(&self, key: u128) -> Option<std::sync::Arc<Holes>> {
        cached(&self.holes, key)
    }

    pub fn keep_holes(&self, key: u128, value: std::sync::Arc<Holes>) {
        keep(&self.holes, key, value, CACHED_HOLES);
    }

    pub fn volume(&self, key: u128) -> Option<f64> {
        cached(&self.volumes, key).map(|v| *v)
    }

    pub fn keep_volume(&self, key: u128, volume: f64) {
        keep(
            &self.volumes,
            key,
            std::sync::Arc::new(volume),
            CACHED_GEOMETRIES,
        );
    }

    pub fn copy_size(&self, key: u128) -> Option<[f64; 3]> {
        cached(&self.copy_sizes, key).map(|s| *s)
    }

    pub fn keep_copy_size(&self, key: u128, size: [f64; 3]) {
        keep(
            &self.copy_sizes,
            key,
            std::sync::Arc::new(size),
            CACHED_GEOMETRIES,
        );
    }

    pub fn body_view(&self, key: u128) -> Option<std::sync::Arc<BodyInView>> {
        cached(&self.body_views, key)
    }

    pub fn keep_body_view(&self, key: u128, value: std::sync::Arc<BodyInView>) {
        keep(&self.body_views, key, value, CACHED_BODY_VIEWS);
    }

    pub fn part_view(&self, key: u128) -> Option<std::sync::Arc<cut_sheet::PartView>> {
        cached(&self.part_views, key)
    }

    pub fn keep_part_view(&self, key: u128, value: std::sync::Arc<cut_sheet::PartView>) {
        keep(&self.part_views, key, value, CACHED_BODY_VIEWS);
    }

    pub fn silhouettes(&self, key: u128) -> Option<std::sync::Arc<Silhouettes>> {
        cached(&self.silhouettes, key)
    }

    pub fn keep_silhouettes(&self, key: u128, value: std::sync::Arc<Silhouettes>) {
        keep(&self.silhouettes, key, value, CACHED_BODY_VIEWS);
    }

    /// The `threads` query's answer kept after the recompute `recompute`.
    pub fn threads(&self, recompute: u64) -> Option<std::sync::Arc<serde_json::Value>> {
        let kept = self.threads.lock().ok()?;
        kept.as_ref()
            .filter(|(r, _)| *r == recompute)
            .map(|(_, v)| std::sync::Arc::clone(v))
    }

    pub fn keep_threads(&self, recompute: u64, value: std::sync::Arc<serde_json::Value>) {
        if let Ok(mut kept) = self.threads.lock() {
            *kept = Some((recompute, value));
        }
    }

    /// A view's picks worked out before (mitcad#4888).
    pub fn pick_data(&self, key: u128) -> Option<std::sync::Arc<PickData>> {
        cached(&self.picks, key)
    }

    pub fn keep_pick_data(&self, key: u128, value: std::sync::Arc<PickData>) {
        keep(&self.picks, key, value, CACHED_PICKS);
    }

    /// How many views' picks it keeps.
    pub fn pick_views(&self) -> usize {
        self.picks.lock().map_or(0, |e| e.len())
    }

    /// A view's picks as far as a cancel let their build go (mitcad#5041).
    pub fn partial_picks(&self, key: u128) -> Option<std::sync::Arc<PickData>> {
        cached(&self.partial_picks, key)
    }

    pub fn keep_partial_picks(&self, key: u128, value: std::sync::Arc<PickData>) {
        keep(&self.partial_picks, key, value, CACHED_PARTIAL_PICKS);
    }

    /// The hidden and tangent lines of bodies near a pick (mitcad#4888),
    /// as the api keeps them (mitcad#5041: with their grid).
    pub fn near_lines(&self, key: u128) -> Option<std::sync::Arc<PickData>> {
        cached(&self.near_lines, key)
    }

    pub fn keep_near_lines(&self, key: u128, value: std::sync::Arc<PickData>) {
        keep(&self.near_lines, key, value, CACHED_NEAR_LINES);
    }

    /// Why the projection kept by `key` failed (mitcad#4888), when it did.
    pub fn failed_projection(&self, key: u128) -> Option<String> {
        cached(&self.failed, key).map(|why| why.as_ref().clone())
    }

    pub fn keep_failed_projection(&self, key: u128, why: String) {
        keep(&self.failed, key, std::sync::Arc::new(why), CACHED_FAILED);
    }

    /// How many views' projections it keeps.
    pub fn projections(&self) -> usize {
        self.inner.lock().map_or(0, |e| e.len())
    }

    /// How many bodies' answers on partial views it keeps.
    pub fn body_views(&self) -> usize {
        self.body_views.lock().map_or(0, |e| e.len())
    }
}

/// The drawing views a document projected before (mitcad#707), kept in
/// its side cache (mitcad#777: [`Document::side_cache`]).
pub trait DrawingCache {
    /// The drawing views projected before.
    fn drawing_cache(&self) -> Arc<ProjectionCache>;
}

impl<K: Kernel> DrawingCache for Document<K> {
    fn drawing_cache(&self) -> Arc<ProjectionCache> {
        self.side_cache()
    }
}

/// Items other Mitcad crates use; not part of this crate's API.
///
/// The JSON api (`mitcad-model-api`) keeps the projections and body views
/// a drawing works out, and lays out hole callouts and sketch dimensions
/// with these helpers (mitcad#811).
pub mod internal {
    pub use crate::compose::{
        CalloutStyle, HoleInput, HoleText, hole_callout, hole_text, sketch_dimension,
    };
    pub use crate::{BodyInView, LinkedDrawn, ProjectionCache, Shading, Silhouettes};
}
