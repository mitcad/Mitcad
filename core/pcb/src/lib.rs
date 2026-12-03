// SPDX-License-Identifier: MIT
//! Printed circuit boards from `.kicad_pcb` files (mitcad#2648): the
//! board's outline and thickness, its holes, its footprints with their
//! placements, properties, 3D models and courtyards, and the copper and
//! silkscreen of its outer sides with their texts (mitcad#2847), in
//! millimetres with y up. No geometry kernel: the model builds the
//! board's design from this, laying the texts out with the kernel's
//! fonts (`core/model/src/document/board_design.rs`).
//!
//! See the [README](../README.md) for the coordinates and what is read.

pub mod sexpr;

mod geom;
pub use geom::{
    Affine, Area, JOIN_TOLERANCE, Loop, P2, STROKE_TOLERANCE, Seg, chain, nest, unbridged_areas,
};

mod text;
pub use text::{BoardText, GlyphOutline, HAlign, LINE_PITCH, TextGlyphs, VAlign, text_areas};

mod board;
pub use board::{
    Board, DEFAULT_THICKNESS, Drawn, Drill, Footprint, HoleChoice, Model3d, Pad, PadKind, Via,
    copper, holes, outline_areas, parse_board, separate_holes, silkscreen,
};

mod models;
pub use models::{ModelFile, ModelSearch, PathVariables, find_model, find_model_in, subfolders};

// The board editor's common settings' path variables (mitcad#3110).
mod editor_settings;
pub use editor_settings::{
    EDITOR_SETTINGS_FILE, editor_settings_files, editor_variables, read_settings_file,
    settings_variables,
};

mod layer;
pub use layer::{CORNER_SNAP, LayerPart, layer_parts};

/// A synthetic board written for MitCad (MIT, mitcad#3143; no
/// third-party design): three tracks on the top copper (mitcad#3006), a
/// straight track, the arc track that bends it by 60° and the straight
/// track after it, in an 8 × 5 mm outline. The corners of the bands that
/// meet at the two joints are computed some 1e-7 mm apart, as the corners
/// of such a joint were when the kernel's union of them lost a whole
/// track.
pub const ARC_JOINT_BOARD: &str = include_str!("../testdata/arc_joint.kicad_pcb");

/// A board written for the tests (no third-party design): a rounded
/// outline with a round cutout, two resistors on the top, a two-pin
/// header on the bottom, two mounting holes, a via, a track and a
/// silkscreen line, curve and texts (see the README's "The sample
/// board").
pub const SAMPLE_BOARD: &str = include_str!("../testdata/sample.kicad_pcb");

/// A board written for the tests of the file's placement conventions
/// (mitcad#2847, no third-party design): a footprint turned 30 degrees
/// with a pad turned 45 more, one on the bottom with a turned 3D model,
/// texts kept upright, of two lines, with variables, mirrored, knockout,
/// in a box and on the copper (see the README's "The conventions board").
pub const CONVENTIONS_BOARD: &str = include_str!("../testdata/conventions.kicad_pcb");

#[cfg(test)]
mod tests;

// Model paths' variables from MitCad's folders and the board editor's
// common settings (mitcad#3110).
#[cfg(test)]
mod variables_tests;
