// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): Components
//! and occurrences, reparenting, Move Features into a Component, body
//! transfer and the design policy.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod body_transfer_tests;
mod component_tests;
mod move_features_tests;
mod policy_tests;
mod reparent_tests;
// Features of independent components evaluated in parallel (mitcad#842).
mod parallel_recompute_tests;
// Save Component as Design (mitcad#1057).
mod save_component_tests;
// Transparent bodies and occurrences (mitcad#1093).
mod transparency_tests;

// Read-only bill-of-materials grouping (mitcad#1176).
mod bom_tests;
// Find Repeated Parts (mitcad#1277).
mod repeated_parts_tests;

// A linked component shown by its envelope (mitcad#1271).
mod link_envelope_tests;

// An Envelope's source through copies and reparenting (mitcad#1276).
mod envelope_source_tests;

// Linked designs read again: on opening and while open (mitcad#1416).
mod link_update_tests;
// A design linked from outside the project, copied into it (mitcad#1719).
mod link_copy_tests;
// Folders of the Bodies folder (mitcad#1802).
mod body_folder_tests;
// New content under hidden parents shows them (mitcad#1995).
mod hidden_parents_tests;
// Folders of a component's occurrences, a Bodies folder's renamed
// (mitcad#2103).
mod occurrence_folder_tests;
// The order of occurrences among their siblings (mitcad#2104).
mod occurrence_order_tests;
// Assembly cuts: linked and multiply placed components machined in an
// assembly only (mitcad#2131).
mod assembly_cut_tests;
// Selection sets: named links to bodies, occurrences and features
// (mitcad#2192).
mod selection_set_tests;
// An extrude whose operation an edit changes takes the features on its
// geometry along (mitcad#2185).
mod operation_follow_tests;
// Copies keep the light bulbs of their sketches (mitcad#2449).
mod copy_light_bulbs_tests;
// Construction sets: named Browser groups that collect new sketches,
// construction geometry and surface bodies while active (mitcad#2514).
mod construction_set_tests;
// The empty component of a file an import did not find, filled later by
// Locate Missing File (mitcad#2658).
mod missing_file_tests;
// The color chosen for a component in the Browser (mitcad#3134).
mod component_color_tests;
// A Combine Cut across the components of an assembly (mitcad#3176).
mod combine_assembly_cut_tests;
// A Combine Cut of Target Bodies picked one by one (mitcad#3230).
mod combine_target_bodies_tests;
// Point to Point across components: a plate placed against another
// component's body (mitcad#3409).
mod move_across_components_tests;
// A component row's Selectable: a whole occurrence left out of the view's
// picks (mitcad#3292).
mod selectability_tests;
// The Timeline features that insert, move or join what is picked in the
// 3D view: the placement_features query (mitcad#3536).
mod placement_features_3536_tests;
// Editing the Bill of Materials: row owners, their cells and a body's own
// Part number (mitcad#3538).
mod bom_edit_3538_tests;

// Design presets at creation and after: a Component design's root start,
// the presets read live and from closed files, and their conflicts
// (mitcad#3547).
mod design_preset_3547_tests;
// Construction planes moved into a component placed differently, by the
// Browser's menu, its drag and the Timeline (mitcad#3413).
mod move_planes_3413_tests;

// Save as Single Body: an assembly's or an occurrence's visible solids as
// one body of a design of its own (mitcad#3421).
mod single_body_3421_tests;

// Pocket Insert: the seated part and its target cut are one timeline edit.
mod pocket_insert_3672_tests;

// Discard History: a component's bodies without the features that made
// them, with Flatten (mitcad#3720).
mod discard_history_3720_tests;

// Copied features keep their names: Paste New, Make Unique and a design
// inserted as a copy (mitcad#3831).
mod copied_names_3831_tests;

// Component and body names given by text formulas, followed when what
// they read changes (mitcad#3861).
mod name_formulas_3861_tests;

// Clone Body: a body's copy as a component of its own, and each body's
// own timeline (mitcad#3834).
mod clone_body_3834_tests;

// New content joins an active isolation in its command's undo step
// (mitcad#4050).
mod isolated_new_content_4050_tests;

// Copy and Paste of bodies between designs, and Insert as a Copy of
// chosen parts (mitcad#4094).
mod body_paste_4094_tests;

// A posed component keeps its as-built shape: a cut from another component
// travels with it (mitcad#4340).
mod posed_cut_4340_tests;

// A placement's rotation angle with its unit, and its refusals naming
// the field (mitcad#4403).
mod transform_input_4403_tests;

// A Combine cut, a Pocket Insert and a Mirror or pattern of an owner-only
// cut keep their results when an occurrence their explicit scope does not
// name moves (mitcad#4766).
mod explicit_scope_clients_4766_tests;

// Occurrences placed together in one step, as one at a time would place
// them (mitcad#4857).
mod occurrence_moves_4857_tests;

// Copies that keep sharing the components placed below them that nothing
// makes differ (mitcad#4905).
mod shared_copies_4905_tests;

// Why a copy that shares the components below it copies one of them
// (mitcad#4979).
mod shared_copies_4979_tests;

// A project's design policy in an open design, and own presets
// (mitcad#4973).
mod project_policy_4973_tests;

// Copies that share a component whose occurrences a captured position
// places alike in every copy, and keep apart those placed differently
// (mitcad#5174).
mod shared_copies_5174_tests;

// Undo and redo under a project's enforced design policy, and
// create_component with the presets the project stores (mitcad#5176).
mod project_policy_5176_tests;

// A copy made for a reference's context shares a component placed alike
// and keeps apart one placed differently (mitcad#5339).
mod shared_copies_5339_tests;

// Point to Point's Origin Middle follows a Rigid Group inserted before the
// move and a change of its members (mitcad#5642).
mod move_middle_group_5642_tests;

// Pocket Insert's Keep Appearances: the pocket keeps the part's look
// (mitcad#5763).
mod pocket_insert_keep_appearances_5763_tests;

// Ground first component: a new design's Component1:1 and the first
// component placed in an empty root start grounded (mitcad#6033).
mod ground_first_component_6033_tests;

// A named component's first body takes the component's name and follows
// its renames (mitcad#5791).
mod component_body_names_5791_tests;

// The first component inserted into an empty assembly, grounded as the
// base (mitcad#5831).
mod first_ground_5831_tests;

// Own presets stored under a name a built-in preset has taken since: kept
// under a new name (mitcad#5953).
mod stored_preset_names_5953_tests;

// New Component in Its Own File: an empty component with the Component
// preset written as a design of its own and linked, one undo step
// (mitcad#6002).
mod new_component_file_6002_tests;

// An inserted first component told as grounded with the preference Ground
// first component on and off (mitcad#6175).
mod first_ground_preference_6175_tests;

// Linked designs read with the document's result store (mitcad#6131).
mod linked_store_6131_tests;

// The link of a design without bodies yet, read again: still without, its
// first body, and a design that lost its bodies (mitcad#6191).
mod empty_link_update_6191_tests;

// A copy of a component within the design takes the results of what it
// copies (mitcad#5920).
mod shared_copies_5920_tests;

// The material a previewed cut removes, body by body: what the view marks
// red (mitcad#6251).
mod removed_material_6251_tests;
