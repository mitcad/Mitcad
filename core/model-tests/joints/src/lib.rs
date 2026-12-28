// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): Joints, the
//! joint solver, motion studies, motion links and mount frames.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod flexible_nested_tests;
mod flexible_tests;
mod joint_poses_tests;
mod joint_solver_tests;
mod joint_tests;
mod loop_drag_tests;
mod motion_link_tests;
mod motion_tests;
mod mount_tests;
// Deleting a feature another occurrence is joined to (mitcad#1820).
mod delete_joined_feature_tests;
// An edit's preview with the joints after the edited one (mitcad#1860).
mod edit_preview_through_tests;

// The component a joint's picks belong in (mitcad#1856).
mod joint_holder_tests;
// Flexible subassemblies without joints of their own (mitcad#2016).
mod flexible_free_parts_tests;
// A new joint keeps what earlier joints hold where it is (mitcad#2199).
mod earlier_joint_kept_tests;
// Exploded views of assemblies (mitcad#2113).
mod explode_tests;
// Exploded views that follow the design, and Measure on them (mitcad#2328).
mod explode_follow_2328_tests;
// Explode views follow bodies moved into an existing component (mitcad#2572).
mod explode_destination_2572_tests;
// Gear Drive: planetary sets, trains, racks and bevel pairs with their
// joints and motion links (mitcad#2608).
mod gear_drive_tests;
// Mount frames whose pitch and cells follow the parameters (mitcad#2691).
mod mount_expression_tests;
// Joints into an occurrence given a copy of its component (mitcad#2705).
mod make_unique_joint_2705_tests;
// A slide that returns to its rest value when a drag lets go (mitcad#2812).
mod return_on_release_2812_tests;
// Gear Drive's housing, lists, edit in place and worm drive (mitcad#2827).
mod gear_drive_2827_tests;
// Gear Drive's crown drive, driven values kept by an edit and the worm's
// turn direction (mitcad#2932).
mod gear_drive_2932_tests;

// A grid mount frame's free height: parts too tall refused (mitcad#2912).
mod grid_height_2912_tests;
// Rigid Groups hold their members where they were made, also for the
// joints before them (mitcad#2946).
mod rigid_group_2946_tests;

// A unit a rigid joint holds to the origin stops a solve as a grounded one
// does (mitcad#3001).
mod held_by_rigid_3001_tests;

// Drive Joint's ring stops at a turn's limits: the joints query's
// evaluated limits and drives to a bound (mitcad#3098).
mod drive_limits_3098_tests;

// Drags checked against contact sets go on from their last preview and
// stop on a cancel (mitcad#3048).
mod contact_drag_3048_tests;

// A joint origin on a point aimed along an edge or an axis (mitcad#3185).
mod origin_direction_3185_tests;

// Rigid Groups hold their members in a flexible occurrence's own solve
// too (mitcad#3272).
mod rigid_group_flexible_3272_tests;
// A drag starts where the occurrences are shown, and its release keeps the
// preview (mitcad#3345).
mod drag_start_conflict_3345_tests;
// The release check of a drag reached on its own, flexed placements
// included (mitcad#3473).
mod drag_release_refused_3473_tests;
// A Rigid Joint made in the root moves only its moving side's top-level
// occurrence; a pattern's copies stay as their pattern places them
// (mitcad#3594).
mod independent_placements_3594_tests;
// Assembly Pose: occurrences posed for the session apart from the design
// (mitcad#3494).
mod assembly_pose_3494_tests;
// A grid's free height as a value of the parameters, and a linked design
// inserted again onto a grid with a height (mitcad#2949).
mod grid_height_param_2949_tests;
// A drag along a Planar joint of a block sketched on a face of the other
// keeps where it leaves it (mitcad#3596).
mod linked_sketch_drag_3596_tests;
// Positions of an assembly: projections that see a moving assembly in
// saved Positions, from one assembly definition (mitcad#3395).
mod assembly_positions_3395_tests;
// Constraint rows a later Move or captured position moves off are marked
// with it and warn on their sets (mitcad#3727).
mod constraint_moved_off_3727_tests;
// Positions of an assembly that keep the joint values inside flexible
// occurrences (mitcad#3705).
mod assembly_positions_flexible_3705_tests;
// An as-built slider along a picked straight edge or axis (mitcad#3856).
mod slide_direction_3856_tests;
// Constraint rows a later Move moves off, on linked occurrences: rows of the
// root on a component inside a linked design placed twice, and on a linked
// block (mitcad#3763).
mod constraint_moved_off_linked_3763_tests;
// Systems on mount frames, and grid boards placed edge to edge by Place
// Component's click on a board's edge (mitcad#3997).
mod mount_system_3997_tests;
// Joints, constraints and the holder question on parts of a linked design
// placed rigid or Flexible, and Pose Component's pointer to Flexible
// (mitcad#4005).
mod linked_flexible_holder_4005_tests;
// A later constraint set keeps the rows a Move moved off where the Move put
// them (mitcad#4006).
mod moved_off_later_solve_4006_tests;
// A rigid group of the root on the free parts of a Flexible placement of a
// linked design, for that placement alone; DOF and drag with it (mitcad#4009).
mod rigid_group_flexible_parts_4009_tests;
// A rigid group of the root across levels: a free part of a Flexible linked
// placement with a component of the root, or parts of two placements; DOF,
// drag and Move to Component with it (mitcad#4012).
mod rigid_group_across_levels_4012_tests;
// Drags toward the pointer's ray: the grabbed point where the joints let it
// lie nearest the ray (mitcad#4053).
mod pointer_ray_drag_4053_tests;
// Rigid groups across levels act as one: Move features carry their levels, and
// the holder question counts them by whole paths (mitcad#4036).
mod rigid_group_across_levels_4036_tests;
// A joint's X Offset and Y Offset beside Offset: a part slid along the
// joint's x and y, flush on two faces (mitcad#4298).
mod joint_side_offsets_4298_tests;
// Deleting a joint keeps the body its part brings into an automatic-scope
// cut: the cut leaves it whole and says so (mitcad#4329).
mod joint_delete_keeps_body_4329_tests;
// A constraint set moves only the parts on its own rows: one whose rows
// already hold moves nothing (mitcad#4315).
mod holding_set_not_solved_4315_tests;
// Joints drawn in the view by their eyes: a joint's row and its Joints
// folder (mitcad#4351).
mod joint_eye_4351_tests;
// Joints on two parts of a rigid placement that work against each other
// point to Flexible (mitcad#4701).
mod rigid_placement_conflict_4701_tests;
// Movement levels of components: the design policy's movement and the
// window's level limit kept moves (mitcad#5279).
mod movement_levels_5279_tests;
// A drag along joints, its undo and a Drive Joint edit keep the results of
// the dragged part's own cut and fillet, also from the result store
// (mitcad#5464).
mod drag_keeps_part_results_5464_tests;
// Joints and motion links named after their type, and renamed when an edit
// changes it (mitcad#5485).
mod kind_names_5485_tests;
// Origins on a point of a face, and offsets measured from faces
// (mitcad#5789).
mod offsets_from_faces_5789_tests;
// A row measured from faces at a distance keeps it: a box 5 mm from a
// linked plate's end follows the end through Update Link (mitcad#5927).
mod offset_kept_distance_5927_tests;
// Constraints between origin planes: a component's YZ aligned with another
// component's YZ and with the assembly's own (mitcad#6000).
mod origin_plane_constraints_6000_tests;
// Asking before keeping a change that moves components off assembly
// constraints that hold now (mitcad#5818).
mod constraint_questions_5818_tests;
// A sketch of a component that only a later joint places is edited where the
// joint has it (mitcad#6125).
mod held_sketch_placements_6125_tests;
// Geometry of another component taken into such a sketch: on the edge as
// shown, or refused in words (mitcad#6140).
mod moved_projection_6140_tests;
// Rings and keys placed on shaft grooves (mitcad#6397).
mod mount_groove_tests;
// A pin placed on another part's hole mount frame, and sized by the hole
// (mitcad#6398).
mod hole_frames_6398_tests;
// The degrees of freedom worked out again only when something they depend on
// changes, and the joints query without them (mitcad#6427).
mod dof_kept_6427_tests;

// Flexible occurrences made unique, and the studies and Positions that move
// their joints (mitcad#6507).
mod unique_flexible_6507_tests;

// Joints of threaded ends: their depth, the Gap and what the threads are to
// each other (mitcad#6756).
mod threaded_ends_6756_tests;

// Flatten of a sub-assembly placed twice with a flexible linked component in
// it (mitcad#6654).
mod flatten_flexible_6654_tests;

// Designs saved with an explode step whose direction or axis is taken from
// an occurrence that is gone (mitcad#6658).
mod explode_gone_axis_6658_tests;

// Explode views edited while a step's geometry is gone, and a direction
// outside the view's component refused in words (mitcad#6667).
mod explode_gone_edit_6667_tests;

// Explode steps whose distance or angle uses a parameter: renamed with it,
// and its delete refused (mitcad#6678).
mod explode_parameters_6678_tests;

// Explode views follow one of the bodies moved into a component, and go on
// turning about the same line (mitcad#6660).
mod explode_part_moved_6660_tests;

// A joint drag's step and an explode's frame read each occurrence a few
// times, not once for every other one (mitcad#6623).
mod lookups_6623_tests;

// Explode views leave what the destination of moved bodies had where it was,
// and a sketch moved alone changes no step (mitcad#6668).
mod explode_others_stay_6668_tests;

// The size of a component by the hole it is placed in, and a threaded end in
// an ordinary body (mitcad#6920).
mod holes_6920;
mod size_by_hole_6920_tests;
mod threaded_end_in_hole_6920_tests;
// Threaded holes in components scaled after their threads (mitcad#7249).
mod scaled_bodies_7249_tests;

// What a joint, a rename, a moved sub-assembly, Transparent and a folder do
// not evaluate again, and the degrees of freedom of a component that is not
// placed (mitcad#7018).
mod assembly_reuse_7018_tests;

// How much a recompute of an assembly's joints does, counted: unit lookups,
// joints read and the solver's runs (mitcad#7018).
mod joint_work_7018_tests;

// Bodies checked for interference over a joint's range or a motion study,
// and the checks kept with their motion (mitcad#7238).
mod interference_motion_7238_tests;

// The end of a component that fits the place picked (mitcad#7310).
mod frame_choice_7310_tests;

// The drags that posed components, taken back and made again in order with
// the design's own steps (mitcad#7378).
mod pose_history_7378_tests;

// Bolts found by a thread on a body that was joined to another (mitcad#7252).
mod joined_bolts_7252_tests;
