// SPDX-License-Identifier: MIT
//! Printed circuit boards from `.kicad_pcb` files (mitcad#2648): the
//! board's outline and thickness, its holes, its footprints with their
//! placements, properties, 3D models and courtyards, and the copper and
//! silkscreen of its outer sides, in millimetres with y up. No geometry
//! kernel: the model builds the board's design from this
//! (`core/model/src/document/board_link.rs`).
//!
//! See the [README](../README.md) for the coordinates and what is read.

pub mod sexpr;

mod geom;
pub use geom::{Affine, Area, JOIN_TOLERANCE, Loop, P2, Seg, chain, nest};

mod board;
pub use board::{
    Board, DEFAULT_THICKNESS, Drawn, Drill, Footprint, HoleChoice, Model3d, Pad, PadKind, Via,
    copper, holes, outline_areas, parse_board, separate_holes, silkscreen,
};

mod models;
pub use models::{ModelFile, find_model};

/// A board written for the tests (no third-party design): a rounded
/// outline with a round cutout, two resistors on the top, a two-pin
/// header on the bottom, two mounting holes, a via, a track and a
/// silkscreen line (see the README's "The sample board").
pub const SAMPLE_BOARD: &str = include_str!("../testdata/sample.kicad_pcb");

#[cfg(test)]
mod tests;
