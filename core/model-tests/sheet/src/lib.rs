// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): Sheet
//! metal: faces and flanges, rules, flat patterns and what the sheet-metal
//! UI asks.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod sheet_edges_tests;
mod sheet_flat_tests;
mod sheet_more_tests;
mod sheet_profile_tests;
mod sheet_tests;
mod sheet_ui_tests;
// A Bill of Materials' Kind and BOM Structure, the Sheet Metal list and
// Flat Pattern parts on cut sheets (mitcad#1980).
mod bom_kind_tests;
// Sheet process profiles and allowance methods (mitcad#1939).
mod sheet_process_tests;
// The Hem command's forms: flat, open and rolled hems (mitcad#2112).
mod sheet_bend_table_tests;
mod sheet_hem_tests;
// The rules' version flag of the corner relief at flange corners
// (mitcad#2342).
mod sheet_corner_flag_tests;
// Flat Patterns nested on a cut sheet and cut with a plasma torch
// (mitcad#2553).
mod cut_sheet_cutting_tests;
// Beads pressed into a sheet along sketch lines (mitcad#2645).
mod sheet_bead_tests;
// Library forms punched at points of a panel (mitcad#3121).
mod sheet_punch_tests;
// Sheet Cut to a plane (mitcad#2675).
mod sheet_cut_plane_tests;
// Bend tables and unfold equations as allowance methods (mitcad#3122).
mod sheet_bend_allowance_tests;
// Sheet Parts options: picked flange sizes, corner shapes, double bend
// shapes and Corner Chamfer by distance and angle (mitcad#3125).
mod sheet_options_tests;
// Contour Flange on an edge of a sheet (mitcad#3127).
mod sheet_contour_flange_tests;
// The order the bends are made in: Bend Order (mitcad#3124).
mod sheet_bend_order_tests;
// The walls an Extrude cut leaves in sheet metal (mitcad#3088).
mod sheet_walls_tests;
// Corner Seam and Rip on an existing sheet (mitcad#3123).
mod sheet_seam_tests;
// Contour Flange's centred wall, Two Sides and Symmetric widths, several
// chains and New Component (mitcad#3317).
mod sheet_contour_options_tests;
// Punch's forms of components and vertices as points (mitcad#3265).
mod sheet_punch_form_tests;
// A sheet metal body's and component's computed Thickness, and a property
// that follows the parameter that drives it (mitcad#4504).
mod sheet_thickness_4504_tests;
// Sheet Cut projected along the sketch's normal (mitcad#6262).
mod sheet_cut_projected_6262_tests;
// Failed features of every type that changes a body block the sheets they
// were to change (mitcad#6463).
mod sheet_failed_change_6463_tests;
// Fold along a curved line of a sheet of board (mitcad#6787).
mod sheet_curved_fold_6787_tests;
// The bodies a failed Thicken thickens and a failed Combine cuts with are not
// blocked (mitcad#6843).
mod sheet_failed_left_out_6843_tests;
// The stages between a sheet's flat pattern and its finished shape
// (mitcad#6759).
mod sheet_folding_tests;
// Sheet rules kept in libraries (mitcad#6984).
mod sheet_rules_library_6984_tests;
// Contour Flange measured by Tangent Length, a line's own reading and
// Position (mitcad#7307).
mod sheet_contour_tangent_7307_tests;
// Jog: a step in a sheet along a sketch line (mitcad#7240).
mod sheet_jog_7240_tests;
// Cut sheets in one system with Nest Parts: the kerf from the Sheet Rules,
// further sheets, offcuts, lengths that follow parameters (mitcad#7222).
mod cut_sheet_system_7222_tests;
// A component's Manufacturing Method and the Sheet Rules' limits for the
// Manufacturing Check (mitcad#7292).
mod manufacturing_method_7292_tests;
// Solids that are plates made sheet parts, and their saw plan.
mod sheet_parts_detected_tests;
