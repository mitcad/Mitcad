// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): Section
//! analyses, Measure, plane geometry, measurement objects and the
//! annotations grown from them.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod analysis_tests;
mod annotation_tests;
mod image_reference_tests;
mod measure_tests;
mod measurement_tests;
mod plane_geometry_tests;
// Material and process notes (mitcad#1049).
mod body_note_tests;
// Physical Properties' boxes, counts and component scopes (mitcad#1095).
mod physical_properties_tests;
// Comments pinned to the model for an AI agent (mitcad#1119).
mod comment_tests;
// The Notebook: its pages, their to-dos and links (mitcad#8137).
mod notebook_tests;
// Section Analysis through a pick: a round face, a circular or straight
// edge (mitcad#1769).
mod section_pick_tests;
// Draft Analysis kept in the document and its query (mitcad#2166).
mod draft_analysis_tests;
// Point clouds and Point Cloud Deviation (mitcad#2240).
mod point_cloud_tests;
// Decals: images put on faces, following them (mitcad#2244).
mod decal_tests;
// Point cloud tools: align, filter, reconstruct (mitcad#2516).
mod point_cloud_tools_tests;
// Minimum Radius kept in the document and its query (mitcad#2518).
mod min_radius_tests;
// Minimum Distance kept in the document and its query (mitcad#2519).
mod minimum_distance_tests;
// Surface quality analyses: Zebra, Curvature Map, Isocurve Analysis and
// Environment Map kept in the document and their query (mitcad#2517).
mod surface_analysis_tests;
// Curvature combs of sketch curves and edges (mitcad#2520).
mod curvature_comb_tests;
// Accessibility Analysis kept in the document and its query (mitcad#2638).
mod accessibility_analysis_tests;
// Interference checks kept in the document and run again by their name
// (mitcad#2664).
mod interference_analysis_tests;
// Thickness Analysis kept in the document and its query (mitcad#2639).
mod thickness_analysis_tests;
// Interference where the design places the bodies (mitcad#2685).
mod interference_placement_tests;
// Trace Image: an image reference traced into a sketch's curves
// (mitcad#2674).
mod image_trace_tests;
// Check Geometry's query (mitcad#3113).
mod check_geometry_tests;

// The bodies within a distance of a placed body, for Show Surrounding
// Bodies (mitcad#3114).
mod surrounding_bodies_tests;

// Survey point clouds: full imports kept on disk, reopened without their
// scan, Terrain Volume and Extract Contours (mitcad#3363).
mod survey_point_cloud_tests;
// Annotations scoped to the bodies the model view shows and to the
// feature being edited (mitcad#3248).
mod annotation_scope_tests;
// A survey larger than a memory cap, sampled and whole, with this crate's
// counting allocator (mitcad#3434).
mod survey_large_file_tests;
// Curvature Comb of 3D sketch curves, the tightest bends, the radius limit,
// Read Radius and the kept analysis (mitcad#3636).
mod curvature_comb_3636_tests;
// Measure's live readout: a pick's click placed where the pick is measured
// (mitcad#3551).
mod measure_click_3551_tests;
// Measure's Smallest radius of curvature: a curve that stands still has
// undefined curvature (mitcad#3702).
mod curvature_comb_3702_tests;
// Symmetry Check kept in the document and its query (mitcad#3867).
mod symmetry_check_tests;
// The sketch's section snaps: each body's section kept and a read the next
// edit cancels continued by the next one (mitcad#4098).
mod section_read_4098_tests;
// Measured Parameter: a value Measure measures kept in a read-only
// parameter later features use (mitcad#4708).
mod measured_parameter_4708_tests;
// Measured Parameter while a sub-component is active: picks' paths from
// the feature's component (mitcad#4787).
mod measured_parameter_4787_tests;
// The sketch's section read gives way to an edit while a body's section
// runs long, the section going on past the cancel
// (mitcad#4163).
mod section_read_4163_tests;
// Measured Parameter of Measure's Axis and Maximum distances, following a
// moved hole (mitcad#5597).
mod measured_parameter_5597_tests;
// Measured Parameter of several faces' boundary and of a sheet's Flat
// Pattern boundary (mitcad#5629).
mod measured_parameter_5629_tests;
// Measured Parameter of one face's boundary, a point's X, Y and Z and a
// pair's Δx, Δy and Δz (mitcad#6005).
mod measured_parameter_6005_tests;
// Mass property overrides in Physical Properties, the Center of Mass
// marker, Property Sets and the bill of materials (mitcad#5822).
mod mass_override_5822_tests;
// Surface Type Analysis: faces by the type of their surface, kept, saved
// and queried (mitcad#5960).
mod surface_type_tests;
// Airflow studies: estimated, solved, drawn and cancelled (mitcad#6076).
mod airflow_study_tests;
// A parameter's range of a flow study: its steps on copies of the design,
// failures and a stop on the way (mitcad#6123).
mod simulation_range_tests;
// A simulation study's load cases, forces by geometry, reactions and the mesh
// before the solve (mitcad#6149).
mod simulation_loads_6149_tests;
// Measure on a single open edge of a surface body (mitcad#6374).
mod measure_open_edge_6374_tests;
// Wood in a simulation study: what its numbers assume, in Check, the results
// and the report.
mod simulation_wood_tests;
// Drop studies: estimated, solved, shown over time and reported
// (mitcad#6432).
mod simulation_drop_6432_tests;
// Interference pairs whose overlap could not be computed (mitcad#6392).
mod interference_uncomputed_6392_tests;
// Mating cosmetic threads in the interference check (mitcad#6575).
mod thread_joints_6575_tests;
// Leaders on edited rims and walls (mitcad#6677).
mod leaders_on_rims_6677_tests;
// Rubber in a simulation study: its law from a curve, the stretch, the force
// over the movement and the words beside them (mitcad#6434).
mod simulation_rubber_tests;
// Modelled threads and the cones at threads' ends there (mitcad#6703).
mod thread_ends_6703_tests;
// A body taken off a simulation study with its own settings (mitcad#7014).
mod simulation_bodies_off_7014_tests;
// The threads on pattern and mirror copies of a linked body (mitcad#6615).
mod thread_joint_copies_6615_tests;
// Cooling studies: estimated, solved, drawn, their coefficients given to a
// thermal study, and refused (mitcad#6431).
mod cooling_study_tests;
// A nonlinear study's kept load steps while it is solved (mitcad#6969).
mod simulation_live_steps_tests;
// Measure of a sketch's curves and points in the measure query
// (mitcad#6968).
mod measure_sketch_pick_6968_tests;
// Modelled threads on copies of a body moved before it was copied
// (mitcad#7036).
mod thread_moved_copies_7036_tests;
// The agreed study on a reference mesher's stored mesh of a body
// (mitcad#7318).
mod simulation_reference_mesh_7318_tests;
// Image references and decals in model_render's pictures (mitcad#7204).
mod render_images_7204_tests;
// The threads and the print direction of a linked design's one component
// placed away from its origin (mitcad#7255).
mod thread_joint_placed_7255_tests;
// A study made again under a deleted one's name, and a copied one, start
// without results (mitcad#7414).
mod study_made_again_7414_tests;
// Tolerance stacks kept in the document and their query (mitcad#7237).
mod tolerance_stack_tests;
// Manufacturing Check: components by their methods, the limits' sources,
// what is not worked out again, and the kept check (mitcad#7292).
mod manufacturing_check_7292_tests;
// Overlaps accepted as meant, and those that grew (mitcad#7242).
mod accepted_overlaps_7242_tests;
// Modelled threads in bodies scaled after them or joined to others
// (mitcad#7416).
mod threads_in_scaled_bodies_7416_tests;
// The measure query stopped by its job's cancel (mitcad#7910).
mod measure_stopped_7910_tests;
// Silhouette Curve from a Draft Analysis' bodies and pull (mitcad#8108).
mod draft_silhouette_8108_tests;
// A result along a path in studies with results on their bodies' mesh
// (mitcad#8145).
mod simulation_path_8145_tests;
// One solve shown averaged and by element, and an element's nodes read
// (mitcad#8205).
mod simulation_averaging_8205_tests;
// Which bodies a simulation study's glyphs are worked out from, and how often
// (mitcad#8221).
mod simulation_glyphs_8221_tests;
