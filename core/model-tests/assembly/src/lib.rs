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
// Folders of the Sketches and Construction folders (mitcad#7754).
mod feature_folder_tests;
// New content under hidden parents shows them (mitcad#1995).
mod hidden_parents_tests;
// Folders of a component's occurrences, a Bodies folder's renamed
// (mitcad#2103).
mod occurrence_folder_tests;
// The order of occurrences among their siblings (mitcad#2104).
mod occurrence_order_tests;
// The order of a component's folders in the browser (mitcad#8211).
mod folder_order_tests;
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
// Paste New of components copied from another design (mitcad#8101).
mod component_paste_8101_tests;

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

// Copies of features that refer to other components: a weld, a mated
// spline, a reference of faces, 3D sketches (mitcad#6459).
mod copied_links_6459_tests;
// What features refer to in other components, followed by the commands
// that move it: 3D sketches, welds, mated splines, projections with
// Projection Link off (mitcad#6459).
mod moved_links_6459_tests;

// What reaches into an occurrence from outside follows it when it is made
// unique: links, patterns and mirrors of components (mitcad#6485).
mod unique_links_6485_tests;

// Make Unique and the component's own links, wood joints, Pocket Inserts
// and the looks of faces brought out of the occurrence (mitcad#6502).
mod unique_inside_6502_tests;

// What is kept beside the timeline follows an occurrence made unique:
// analyses, annotations, comments, decals, selection sets, plates, contact
// sets, point clouds, explode views, Isolate and drawings (mitcad#6505).
mod unique_beside_6505_tests;

// Image references, gravity, mass overrides and View › Show per occurrence
// follow Make Unique and the moves (mitcad#6507).
mod placed_stores_6507_tests;

// Display States follow Make Unique and the moves, and kinds hidden per
// occurrence Save Component as Design with Replace (mitcad#6508).
mod display_states_follow_6508_tests;

// Isolate, Display States, analyses, explode views, contact sets and
// annotations through Save Component as Design with Replace (mitcad#6512).
mod replaced_stores_6512_tests;

// Simulation studies follow Make Unique, the moves, Save Component as
// Design with Replace and Discard History (mitcad#6512).
mod studies_follow_6512_tests;

// Analyses follow Move Features into a Component, also into one placed
// otherwise (mitcad#6520).
mod moved_analyses_6520_tests;
// Unselectable items and shown origins follow the commands that move and
// copy parts, and a closed Bodies folder does not hide the parts a component
// takes in (mitcad#6520).
mod display_follows_6520_tests;

// Annotations follow Move Features into a Component, also into one placed
// otherwise (mitcad#6523).
mod moved_annotations_6523_tests;
// Where a sketch was made follows Make Unique, Reparent Occurrence and Move
// Features into a Component (mitcad#6523).
mod sketch_places_follow_6523_tests;

// Flatten keeps a linked component at each placement of the sub-assembly it
// is in, and one placed outside as it is (mitcad#6654).
mod flatten_twice_6654_tests;
// What is on the cut face of the second half of a split body after Discard
// History and Replace with a Link (mitcad#7689).
mod split_halves_7689_tests;

// Directions and coordinate systems of a part placed in a component and beside
// it follow the component when it takes the part in (mitcad#6659).
mod taken_in_placements_6659_tests;
// The own parameters of features deleted together that use each other's
// (mitcad#6722).
mod deleted_together_params_6722_tests;

// An explode step of one part and a study's load on a sketch area through
// Save Component as Design with Replace and Discard History (mitcad#6653).
mod taken_in_parts_6653_tests;

// Keep as Placement: a Move of components taken out of the timeline, its
// place kept as the components' own, and what refuses it (mitcad#6688).
mod fold_occurrence_move_6688_tests;
// Paste New of a component copied as its bodies keeps the stored properties
// of the component and of its bodies (mitcad#6739).
mod pasted_properties_6739_tests;

// The occurrence a move of bodies is seen at, its `context` (mitcad#6481).
mod move_context_6481_tests;

// What a copied component keeps besides its features: names, split pieces,
// sketch blocks, drawn items, sets and groups (mitcad#6935).
mod copy_keeps_6935_tests;

// When components were made and copied, in the timeline (mitcad#6671).
mod timeline_entries_6671_tests;
// A component with equation curves saved as a design, copied into another
// one and pasted: the parameters its formulas name come along (mitcad#6905).
mod copied_equation_curves_6905_tests;
// The same curves copied into a design with other default units keep their
// shape and follow their parameters (mitcad#6908).
mod copied_curve_units_6908_tests;

// The join tolerance of a copied design (mitcad#7119).
mod copy_tolerance_7119_tests;

// A body's grain direction and direction down onto the print bed through the
// features that move the body (mitcad#7673).
mod body_directions_7673_tests;

// A body's grain direction and direction down where a command takes the body
// into another component's coordinates (mitcad#7678).
mod turned_directions_7678_tests;

// The history of a component that took a body of the design in is discarded,
// or replaced by a link, and what read the body before stays (mitcad#7787).
mod came_in_bodies_7787_tests;

// The side a print bed face put down stays down on the body that a command
// makes of a body as it lies (mitcad#7680).
mod kept_bed_faces_7680_tests;

// Remove Component: a placement ended on the timeline (mitcad#8216).
mod remove_component_tests;
