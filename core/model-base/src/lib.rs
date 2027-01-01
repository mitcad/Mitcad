// SPDX-License-Identifier: MIT
//! The base of the Mitcad model (mitcad#777): the [`Kernel`] trait with the
//! data it takes and gives, and the plain data and helpers of the model
//! that need nothing of its core: ids and topological names, profiles,
//! datums, transforms, sweep and surface specifications, parameters,
//! properties, configurations, appearances and render settings, the
//! recompute monitor, fingerprints, SHA-256 and Base64, the ISO 286 fits.
//!
//! `mitcad-model` re-exports the modules here at their old paths
//! (`mitcad_model::kernel`, `mitcad_model::topo`, …), so code above the
//! model names them as before; the helpers the model, the sketch and the
//! mock kernel share with the base are under [`internal`] (mitcad#811).
//! An edit in the model's core does not recompile this crate; the mock
//! kernel (`mitcad-model-testkit`) builds on it alone.

// Parameter expressions and the print settings' key map, at the paths the
// modules here name them by (`crate::expr`, `crate::print_keys`).
use mitcad_expr as expr;
use mitcad_print_keys as print_keys;

pub mod analysis;
// Appearances: physically based looks of bodies (mitcad#46).
pub mod appearance;
pub(crate) mod base64;
// Bodies from their boundaries and from triangles (the IFC import,
// mitcad#273).
pub mod boundary;
// Configuration tables (mitcad#64).
pub mod configurations;
// Points and ends of the kernel's 3D curves and of sweep paths.
pub mod curves;
pub mod datum;
// What the kernel works out for drawings: projected views and round holes
// (mitcad#471).
pub mod drawing_view;
// Which leg of an aligned section shows a point, and what lies beyond a
// section's depth (mitcad#6983).
mod section_depth;
// What each leg of a section's cutting line shows, and where the view draws
// it (mitcad#6999).
pub mod section_legs;
// The data of data exchange the kernel reads and writes.
pub mod exchange;
// Deterministic result versions (P7d).
pub(crate) mod fingerprint;
pub mod ids;
// Items other Mitcad crates use; not part of this crate's API (mitcad#811).
pub mod internal;
// ISO 286 fit codes of tolerances (mitcad#702).
pub mod iso286;
pub mod kernel;
// Material classes of materials and appearances (mitcad#655, mitcad#1102).
pub mod material_class;
// Progress and cancellation of recomputes (P7).
pub mod monitor;
// Occurrence paths and links to other components' geometry (mitcad#780).
pub mod occurrence;
pub mod parameters;
pub mod profile;
// Typed property sets (mitcad#496).
pub mod properties;
// Render settings of the document (mitcad#47).
pub mod render_settings;
// Named profile segments (gears and pulleys, mitcad#472) and points along
// segments.
pub mod segments;
// Design files' content hashes (P12a).
pub(crate) mod sha256;
// The sheet metal kernel operations' material charts (mitcad#242).
pub mod sheet_charts;
// Surface modelling: surface bodies and their features (mitcad#455).
pub mod surface_modelling;
// Patch, Stitch and Thicken (mitcad#456).
pub mod surfaces;
// Sweeps, lofts, pipes, coils, ribs and webs (F3).
pub mod sweeps;
pub mod topo;
pub mod transform;
// Values in commands and the model's command error (mitcad#780).
pub mod values;
// The sizes of image files from their headers (image references,
// mitcad#782).
pub mod image_header;
// Where the generic code for a kernel is compiled: tables of functions
// (W-156).
pub mod instances;
// Readers of files the user chose, run in the application: a panic of
// theirs is their error (mitcad#922).
pub mod reader_guard;

pub use kernel::{Kernel, KernelError};
// Design files' content hashes (P12a).
pub use sha256::Sha256;
// Notices and their severity levels: error, warning, information
// (mitcad#1040).
pub mod notice;
pub use notice::{Notice, NoticeLevel};
// The preview a design file carries for file managers (mitcad#1539).
pub mod design_preview;
// Sketches on cylindrical and conical faces: the face's development and
// the map between the sketch and the face (mitcad#1768).
pub mod developed;
// Flex: flexible items routed through the model (mitcad#1713).
pub mod flex;
// Flex drape: a Flex item let hang, the chain it hangs as (mitcad#1713).
pub mod flex_drape;
// Surface quality analyses: curvature at a face mesh's vertices and the
// faces' iso curves (mitcad#2517).
pub mod surface_quality;
// Kernel calls given up by a Cancel or the time limit (mitcad#1917), the
// kernel's part given as hooks (mitcad#4444).
pub mod abandon;
// Ratios entered and shown as percentages (mitcad#6183).
pub mod ratio;
// Solids given face by face with the edges their faces share: a board
// folded along a curved line (mitcad#6787).
pub mod exact_body;
// What a design shows in groups that no view can show together: a few parts
// placed absurdly far from the rest (mitcad#7093).
pub mod far_groups;
// What the kernel interface reads from the geometry kernel's texts.
#[cfg(test)]
mod kernel_tests;
// The 3D annotations of STEP AP242 files (mitcad#7236).
pub mod step_annotations;
// The numbers of a tolerance stack, and ISO 2768-1 general tolerances
// (mitcad#7237).
pub mod iso2768;
pub mod tolerance_stack;
// A dimension's own tolerance: an annotation's, a sketch dimension's, a
// hole's diameter's (mitcad#8219).
pub mod tolerance;
