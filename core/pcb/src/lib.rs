// SPDX-License-Identifier: MIT
//! Printed circuit boards from `.kicad_pcb` files (mitcad#2648): the
//! board's outline and thickness, its holes, its footprints with their
//! placements, properties, 3D models and courtyards, and the copper,
//! silkscreen and solder mask artwork of its outer sides with their texts
//! (mitcad#2847, mitcad#3192) and the fonts it embeds, in millimetres with
//! y up. No geometry kernel: the model builds the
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
pub use text::{
    BoardText, FIRST_LINE_HEIGHT, GlyphOutline, HAlign, Knockout, LINE_PITCH, OUTLINE_EM,
    STROKE_LINE_PITCH, TextBox, TextGlyphs, VAlign, knockout, text_areas, text_box_areas, wrapped,
};

mod board;
pub use board::{
    Board, DEFAULT_THICKNESS, Drawn, Drill, Footprint, HoleChoice, Model3d, OutlineSource, Pad,
    PadKind, Via, copper, holes, mask, outline_areas, parse_board, parse_board_with,
    separate_holes, silkscreen,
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
pub use layer::{CORNER_SNAP, LayerPart, knockout_parts, layer_parts};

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
/// (mitcad#2847, no third-party design), saved by the board program
/// (mitcad#3141): a footprint turned 30 degrees with a pad turned 45
/// more, one on the bottom with a turned 3D model, texts kept upright, of
/// two lines, with variables, mirrored, knockout, in a box and on the
/// copper (see the README's "The conventions board").
pub const CONVENTIONS_BOARD: &str = include_str!("../testdata/conventions.kicad_pcb");

/// The project file beside the conventions board (mitcad#3141): its text
/// variables, one of which a text of the board names.
pub const CONVENTIONS_PROJECT: &str = include_str!("../testdata/conventions.kicad_pro");

// The fonts a board file embeds (mitcad#3192).
mod embedded;
pub use embedded::{EmbeddedFont, MAX_EMBEDDED_FONT};

/// A board written for the tests of its markings (mitcad#3192, no
/// third-party design): texts on both sides' silkscreen, a hidden label,
/// artwork on both sides' solder mask (a text among it), two footprints
/// that are only artwork on the bottom's mask, and a part whose 3D model
/// is missing (see the README's "The markings board").
pub const MARKINGS_BOARD: &str = include_str!("../testdata/markings.kicad_pcb");

/// A board written for the tests of its texts' fonts (mitcad#3192, no
/// third-party design; `testdata/make_fonts_board.py` wrote it): a text in
/// a font the file embeds (a font of five capitals made for the tests), one
/// in a font the test kernel has installed and one in a font no computer
/// has (see the README's "The fonts board").
pub const FONTS_BOARD: &str = include_str!("../testdata/fonts.kicad_pcb");

#[cfg(test)]
mod tests;

// Model paths' variables from MitCad's folders and the board editor's
// common settings (mitcad#3110).
#[cfg(test)]
mod variables_tests;

// The markings of mitcad#3192: the solder mask's artwork, the footprints that
// are only artwork and the fonts a board file embeds.
#[cfg(test)]
mod markings_tests;

/// A board written for the tests of the stand-ins of footprints without a
/// model and of the parts left out of the bill of materials (mitcad#3193,
/// no third-party design): footprints whose outline is an L-shaped
/// courtyard, only a fabrication outline, only a silkscreen outline beside
/// a pin mark, a courtyard that crosses itself, a slot turned with its
/// footprint and one turned on its own; a part with a model, a bottom
/// capacitor left out of the bill of materials with a model, one without,
/// and a logo only of the board (see the README's "The stand-ins board").
pub const STAND_INS_BOARD: &str = include_str!("../testdata/stand_ins.kicad_pcb");

// The stand-ins' outlines and the parts left out of the bill of materials
// (mitcad#3193).
#[cfg(test)]
mod stand_in_tests;
