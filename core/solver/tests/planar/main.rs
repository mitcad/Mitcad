// SPDX-License-Identifier: MIT
//! The planar sketch solver: constraints, drags, analysis and robustness.
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names; a file no binary declares fails
//! repo.rust-test-groups. The ctests run each test in a process of its
//! own (core/cargo-tests.cmake), so a test sets up all it needs itself.

mod analysis;
mod arc_sweep_3389;
mod bench;
mod common;
mod constraints;
mod drag;
mod ellipse_joins;
mod ellipse_line_tangent_4623;
mod ellipse_round_tangent_3235;
mod elliptical_arc_moved_ends_2408;
mod equal_spacing;
mod handle_tips_6707;
mod offset_points;
mod pattern;
mod perpendicular_rounds;
mod perpendicular_spline_3902;
mod perpendicular_spline_pick_3946;
mod radial_rows_2693;
mod robustness;
mod sketches;
mod spline_handles_3619;
mod stalled_directions_6365;
mod symmetric_about_3394;
mod symmetric_about_drag_3455;
mod tangent_contact_places_6247;
mod tangent_contact_sides_6145;
mod tangent_inside_3901;
mod tangent_inside_circle_3971;
mod tangent_offset_3847;
mod tangent_spline_shared_8057;
