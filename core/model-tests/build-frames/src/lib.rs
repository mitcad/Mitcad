// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): BUILD:
//! frames, framed components, placement, closing, sides and ends, offsets,
//! two-point and tilted members, face starts and junctions.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

mod close_tests;
mod face_start_tests;
mod frame_component_tests;
mod frame_tests;
mod junction_tests;
mod place_tests;
mod side_end_tests;
mod side_offset_tests;
mod tilt_tests;
mod two_points_tests;
// A BUILD part's options (mitcad#801).
mod options_tests;
// Corner connectors of a frame and their nuts (mitcad#1115).
mod connector_corner_tests;
// The middle of a free stretch of a side (mitcad#1401).
mod side_gap_tests;
// A length to a picked face plus an offset (mitcad#1630).
mod to_face_tests;
// Removing a profile others are placed on (mitcad#1811).
mod remove_placed_on_tests;
// Side snaps in line with the frame's other profiles (mitcad#1886).
mod side_lineup_tests;
// Moving what a STEP import brought into a frame (mitcad#1647).
mod move_imported_tests;
// Ends that meet and their shared miter (mitcad#1940).
mod end_meets_tests;
// Profiles along sketch lines (mitcad#1965).
mod lines_tests;
// A part started on another body's face along its normal (mitcad#2000).
mod face_normal_tests;
// A profile centred across a side with two slots (mitcad#2002).
mod side_middle_tests;
// A BUILD part's Kind (mitcad#1980) and BOM Structure (mitcad#1985).
mod bom_kind_tests;
// A part's automatic name follows its designation; Press Pull on its free
// end edits its length (mitcad#2030).
mod auto_name_tests;
// Offset and Rotate at any angle on a plane or a face, edited with
// Placement (mitcad#2046).
mod ground_offset_tests;
// Drags leave placed parts at their Offset, a carriage's travel limits and
// joints named after the parts they join (mitcad#2088).
mod drag_travel_tests;
// Joint conditions of profiles along sketch lines (mitcad#2200).
mod joint_conditions_tests;
// Profiles in parallel, long faces in contact (mitcad#2201).
mod parallel_tests;
// A BUILD part of a source not for print services (mitcad#2214).
mod print_service_build_tests;
// Group identical parts in the Bill of Materials' views (mitcad#2215).
mod bom_group_view_tests;
// End caps of tubes and profiles (mitcad#2243).
mod end_cap_tests;
// End caps of closed sections of any shape (mitcad#2270).
mod end_cap_outline_tests;
// A part on a plane or a face follows it when it moves (mitcad#2286).
mod plane_follow_tests;
// Two carriages joined by a Rigid joint or a Rigid Group move together
// (mitcad#2274).
mod carriages_together_tests;
// Weld symbols proposed from BUILD's joints on a drawing (mitcad#2350).
mod weld_proposal_tests;
// A connector's fasteners in its holes over slots (mitcad#3653).
mod connector_holes_tests;
// A connector's side and slot: Flip and Slot (mitcad#3654).
mod connector_side_slot_tests;
// Carriages in a rigid group across levels follow the first (mitcad#4036).
mod carriages_across_levels_4036_tests;
// Mount Component: any component on a profile, its holes linked into it
// (mitcad#4345).
mod mount_component_4345_tests;
// Mount Component's Rivet nut holes in a tube's wall (mitcad#4373).
mod mount_rivet_nut_4373_tests;
// Mount Component follow-up: the slot nut of the profile's system, a
// repeated set edited as one (mitcad#4374).
mod mount_component_4374_tests;
// A mount edited later from its features: build_mounts names what it
// made, the preview of a mounted component, null clears (mitcad#4533).
mod mount_edit_4533_tests;
// A mount dissolved into separate features before one of them is edited
// on its own (mitcad#4578).
mod mount_dissolve_4578_tests;
// What a mount's timeline cell holds besides its own features: its
// component's setup frames, a copy's features (mitcad#4578).
mod mount_cell_4578_tests;
// Mount Component's Count and Spacing: the preview of a repeat's copies
// (mitcad#4606).
mod mount_repeat_4606_tests;
// A shaft mounted into a hole by Mount Component (mitcad#4605).
mod mount_shaft_4605_tests;
// Profiles along sketch lines as one frame: one component, one folded
// timeline group, size and part swapped for all members (mitcad#5579).
mod line_frame_5579_tests;
// A sketch's region as a profile's section: Custom Sketch Profile
// (mitcad#5762).
mod sketch_section_5762_tests;
// A frame along sketch lines' corners edited as one and previewed with
// their cut ends (mitcad#5893).
mod line_frame_5893_tests;
// A frame along sketch lines saved and opened again after Delete Frame and
// a Corners edit (mitcad#5983).
mod line_frame_5983_tests;
// Mount Component's default face is the one with the mount holes, its
// holes those of that face (mitcad#6095).
mod mount_face_holes_6095_tests;
// A library profile with text options: its material and its rows in the cut
// list and the parts list (mitcad#6280).
mod text_options_6280_tests;
// The room between a connector's fasteners (mitcad#3655).
mod connector_clearance_tests;
// A pin held by its shaft mount frame mounted on a hole mount frame
// (mitcad#6398).
mod hole_frame_shaft_6398_tests;
// A member's option given in `parameters` takes its table row's other
// values, section and standard as the row's name does (mitcad#6281).
mod row_options_6281_tests;
// A part's standard and suppliers' articles in the parts list are those of
// the row it is made in (mitcad#6303).
mod row_articles_6303_tests;
// Where the End A and End B a From choice names are, for the marks the
// Build panels draw there (mitcad#6293).
mod from_ends_6293_tests;
// The corners of a frame whose section is a sketch's region follow that
// sketch; another section or a library's component for it (mitcad#6248).
mod section_joints_6248_tests;
// The Build tab's own grounding while Ground first component is on
// (mitcad#6108).
mod own_grounding_6108_tests;
// A frame along sketch lines, placed or edited, that is cancelled after its
// first step leaves the design and the user's Redo step (mitcad#6778).
mod line_frame_redo_6778_tests;
// A region under an Equation Curve as a profile's section after a parameter
// change without a sketch edit (mitcad#6210).
mod equation_section_6210_tests;
// Mount Component with a hole past an end of its profile, a repeat's copy's
// or the first's, refused in words that say so (mitcad#7311).
mod mount_past_end_7311_tests;

// The mounts of one operation, one taken out of it, dissolved and removed
// one by one and all (mitcad#7328).
mod mount_sets_7328_tests;

// Piping: a component's ends read, kept and copied, what fits an end, a
// line's places, pipes to an end or a face, edits, flange sets, the lists
// (mitcad#7161).
mod piping_7161_tests;
// Shafts mounted into holes in such an operation (mitcad#7457).
mod mount_shaft_series_7457_tests;
// Piping: options outside the table's rows, the order they are asked in, the
// wall of the pipe, bolts by their standard, a loose flange's set and an end
// joined at its stop (mitcad#7429).
mod piping_7429_tests;

// Mount Component on a flat face of any solid body: its place, whose its holes
// are, holes that are there and what does not fit (mitcad#6892); its files
// (mitcad#7709): targets, existing holes, references and copies.
mod mount_on_face_tests;
// Piping: a component asked for that does not fit the picked end is refused
// and not replaced (mitcad#7645).
mod piping_7645_tests;
// Ways of joining profiles as real library parts: their parts, the holes of
// both profiles, and the cut list's codes for them (mitcad#7472).
mod connection_7472_tests;

// Placed profiles made from another library part in their places, and the
// cut list that loses none (mitcad#7465).
mod part_swap_7465_tests;
// Modeled Threads in Piping: offered, placed, kept and changed by an edit.
mod piping_threads_tests;
// Align picked at the preview's points: each point on the line with its own
// alignment (mitcad#7752).
mod align_points_7752_tests;
// Profiles along sketch lines joined to ones placed earlier (mitcad#7751).
mod line_join_7751_tests;
// Components, bodies, features and Build operations deleted at once
// (mitcad#7845).
mod delete_set_7845_tests;
// Parts named by the standards of the region they were placed for
// (mitcad#7938).
mod standards_region_7938_tests;
// Steel frames (mitcad#7286): base plates, end plates, splice plates and
// gussets; ends coped to other members; all the welds of a frame at once.
mod cope_tests;
mod frame_plate_tests;
mod frame_weld_tests;
// Ends of several profiles trimmed to one face (mitcad#8196).
mod trim_tests;
