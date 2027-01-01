// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): The general
//! sketch: entities, constraints and dimensions, the sketch's axes and
//! plane, inactive constraints, one solve per edit, and new sketches on the
//! XZ plane.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md). Offsets, editing tools,
//! constraint tools, curves, patterns, points and texts are crates of their
//! own (`sketch-offset`, `sketch-edit`, `sketch-constraints`,
//! `sketch-curves`, `sketch-patterns`, `sketch-points`, `sketch-text`), so
//! that cargo compiles them in parallel (mitcad#2867).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod sketch_axes_tests;
mod sketch_inactive_tests;
mod sketch_solve_once_tests;
mod sketch_tests;
// Redefine Sketch Plane (mitcad#787).
mod sketch_plane_tests;
// A new sketch on the XZ origin plane is seen from the front; existing
// sketches keep their frames (mitcad#1060).
mod sketch_xz_front_1060_tests;
// Copy and paste of a planar sketch as a sketch of its own (mitcad#2904).
mod sketch_paste_2904_tests;
// Construction slots and arcs (mitcad#3321).
mod sketch_slot_construction_3321_tests;
// A sketch's origin chosen on its plane: a face's centre, a vertex, an
// edge's centre or a construction point (mitcad#3204).
mod sketch_origin_3204_tests;
// A sketch's own warnings acknowledged from the Sketch Palette: the sketch
// query's feature_warnings and warnings_acknowledged (mitcad#3956).
mod sketch_acknowledged_warnings_3956_tests;
// A drawing inserted into a new sketch keeps its curves after Finish Sketch,
// its splines in the form the geometry kernel builds (mitcad#4682).
mod sketch_dxf_finish_4682_tests;
// A dense drawing inserted: its profiles counted in the insert's answer,
// its regions in the sketch query (mitcad#4966).
mod sketch_dense_dxf_4966_tests;
// A sketch on a coordinate system or a joint origin keeps its frame with
// `upright`; its YZ and XZ planes as own frames follow it (mitcad#5469).
mod sketch_coordinate_system_5469_tests;
// A sketch's brief definition for the selection card and the timeline's
// tooltip: what it lies on, none of what it draws (mitcad#5495).
mod sketch_brief_definition_5495_tests;
// Horizontal and vertical distances with a stored direction, never refused
// for their sign; angles modulo a whole turn (mitcad#5804).
mod sketch_directions_5804_tests;
// Convert to 3D Sketch keeps the sketch's origin and its texts' formulas,
// and tells what it does not keep (mitcad#6467).
mod sketch_convert_keeps_6467_tests;
// A sketch dimension's own tolerance, stored, read back and scaled by a
// radius and diameter switch (mitcad#8219).
mod dimension_tolerances_8219_tests;
