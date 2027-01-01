// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api: CAM (mitcad#1013):
//! setups, operations and machines kept with the design, their tool
//! libraries, toolpaths computed from faces, sketch profiles and points,
//! out-of-date marks, the G-code of a setup in millimetres and inches,
//! the design file's `cam` section and the machine library's files, on
//! the mock kernel.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

/// Held by a test while it sets the user's CAM library folder (one
/// folder for the whole process).
pub(crate) static USER_LIBRARY: std::sync::Mutex<()> = std::sync::Mutex::new(());

mod cam_tests;

// The Ramp Feedrate (RF1).
mod ramp_feed_tests;

// The stock simulation (mitcad#1013, phase 3).
mod simulate_tests;

// Turning on a lathe (mitcad#1869).
mod turn_drill_tests;
mod turning_tests;

// Live tools on a lathe with a C axis (mitcad#2067).
mod live_tests;

// The mill-turn's Y axis, B head, sub-spindle, 3D stock and wrapped
// sketches (mitcad#2319).
mod axes_tests;

// Live tools on the sub-spindle and its machine data (mitcad#2375).
mod sub_live_tests;

// The sub-spindle's body and moving zones, a control that mirrors only Z
// there, the main spindle's operations after it (mitcad#2392).
mod sub_body_tests;

// The sub-spindle drawn in Simulate, the turret's body against it, its own
// profile (mitcad#2405).
mod sub_turret_tests;

// The fixed and moving zones and the turret drawn in Simulate, the
// turret's body against the main chuck and the fixed zones, a body per
// station (mitcad#2412).
mod turret_tests;

// Manual G-code in a lathe setup's program (mitcad#2506).
mod manual_tests;

// A turning tool's and a boring bar's insert and holder (mitcad#2502).
mod insert_tests;

// The holder library: milling tools' holders by name (TL6a).
mod holder_library_tests;

// What Simulate's player draws for each operation's tool (S4a).
mod tool_bodies_tests;

// Turn Roughing into undercuts: its Plunge choice, the G71 kept for the
// roughing without one, the finish after it (mitcad#2549).
mod rough_plunge_tests;

// A sketch text refused as a CAM outline, with Explode Text named; the
// curves it makes cut (mitcad#2588).
mod text_outline_2588_tests;
// A Contour's finishing passes and finish feedrate (the Passes heading).
mod finishing_passes_tests;
// Turn Roughing and Turn Finishing within limits along Z, the spun target
// of a mill-turn setup (mitcad#2629).
mod spun_limits_2629_tests;
// A lathe setup's work zero along the spindle axis with its Origin Z
// (mitcad#2761).
mod work_zero_2761_tests;
// Reverse Z on a lathe setup: the part turned from its other end
// (mitcad#2763).
mod reverse_z_2763_tests;
// A limit in X on Turn Roughing, Turn Finishing and Turn Facing (GitHub
// mitcad/Mitcad#834).
mod x_limit_834_tests;
// The entry at a turning limit towards the face for a tool without its
// insert and holder: refused in words, never straight down (mitcad#2760).
mod turn_entry_2760_tests;
// Points profiles of a lathe setup that Turn Roughing and Turn Finishing
// follow, a bar turned without bodies (mitcad#2766).
mod points_profile_2766_tests;
// A points profile's copy and eye leave the toolpaths up to date; only the
// profile an operation follows counts for it (mitcad#2767).
mod points_profile_2767_tests;
// Turn Threading from the thread table and the picked face: depths by
// form, partial-profile inserts, tapered threads (mitcad#2782, GitHub
// mitcad/Mitcad#852).
mod threading_2782_tests;
// A lathe setup without bodies end to end: facing, the stepped pin, a
// tube's bore, the post and Simulate in 3D on an empty design
// (mitcad#2816).
mod bar_only_2816_tests;
// A points profile deleted: refused naming its operations while they follow
// it; the edit keeps the toolpaths up to date (mitcad#2817).
mod points_profile_2817_tests;
// Rest Machining from the earlier operations of its setup or a chosen
// one, by the stock as they cut it (mitcad#2821).
mod rest_2821_tests;
// Posts of the user's own and the changed lines of a repeat post
// (mitcad#2838).
mod my_post_2838_tests;
// Adaptive Clearing's maximum engagement; no stepover for it or Rest
// Machining (mitcad#2824, GitHub mitcad/Mitcad#880).
mod adaptive_engagement_2824_tests;
// Each failed operation of a Generate marked with its reason until its
// inputs change; a setup's own failure kept as the setup's (mitcad#2841).
mod generate_failures_2841_tests;
// Haas mills on the classic control and the example Mini Mill
// (mitcad#2901).
mod haas_pre_ngc_2901_tests;
// A setup that cannot be computed for want of a machine gives its error in
// cam_setups, as one whose work is not found does (mitcad#2891).
mod setup_error_2891_tests;
// Duplicate: a copy of an operation right after it, to change and use
// again (mitcad#3019).
mod duplicate_3019_tests;
// A Contour's ramp down the contour: kept, generated, posted, simulated,
// cleared and refused (mitcad#3017, GitHub mitcad/Mitcad#1028).
mod contour_ramp_3017_tests;
// A Contour's outlines each on its own side, flipped by their arrows
// (mitcad#3018).
mod contour_sides_3018_tests;
// Post Process of some of a setup's operations: their moves from the whole
// program, a lathe finish without its roughing as moves (mitcad#2806).
mod post_selection_2806_tests;
// Select Chain: the loop of edges round the level face beside a picked
// edge, `cam_edge_chain` (mitcad#3013).
mod edge_chain_3013_tests;
// A mill setup's work axes: the orientation (Z and X, Z and Y, X and Y),
// a Y pick and a flip of each given axis (mitcad#3012, GitHub
// mitcad/Mitcad#1024).
mod mill_axes_3012_tests;
// A Contour's leads and tangential extension beside an open outline
// checked against the setup's bodies (mitcad#3079).
mod open_contour_part_3079_tests;
// The ramp down the contour and flipped outlines beside open outlines
// (mitcad#3045).
mod open_contour_3045_tests;
// Router Edge milling: a Router Edge's cut run with its own router bit
// (mitcad#2604, step 7).
mod router_edge_2604_tests;
// Insert Tip Radius on Turn Threading and the partial-profile depth
// without a standard; old operations keep their programs (mitcad#3641,
// GitHub mitcad/Mitcad#1253).
mod threading_3641_tests;
// Parts nested on stock sheets, a setup and a PDF page per sheet
// (mitcad#3362).
mod nest_3362_tests;
// What Simulate reads beside the drawn moves: the work offset, each drawn
// move's source move, the sub-spindle's program moves, a mill's tool
// stick-out and spindle nose (mitcad#3629, GitHub mitcad/Mitcad#1210).
mod simulate_readout_3629_tests;
// Router Edge milling on each nested copy, and parts linked from two
// projects nested together (mitcad#3698).
mod nest_3698_tests;
// 2D Chamfer: a chamfer mill's cone on the top edge, checked against the
// setup's bodies.
mod chamfer_2d_tests;
// More milling tool kinds: kept, put, and refused by the operations
// that do not use them yet.
mod milling_tool_kinds_tests;
// The speeds and feeds calculator: stock material, a tool's speeds per
// material, and `cam_cutting_calculate`.
mod cutting_calculator_tests;
mod playback_tests;
// The post gate (H8).
mod post_gate_h8_tests;
// A Contour's Entry Positions, lead kinds and Lead-Out (LK5a).
mod entry_positions_tests;
mod timeline_tests;
// The machine's table (FX1).
mod table_fx1_tests;
// A setup's fixtures (FX2).
mod fixture_library_tests;
mod fixtures_fx2_tests;
// Drilling hops along the retract height (B1).
mod drill_hops_b1_tests;
mod operation_notes_b4_tests;
// A fixed-size box as the stock (idea I6a).
mod stock_fixed_i6_tests;
// Whether a setup chose its program units (mitcad#5152).
mod program_units_5152_tests;
// The checks of a setup with a failed operation (mitcad#5405).
mod checks_partial_5405_tests;
// A 3-axis operation's Boundary of curved faces: the area they cover seen
// from above (mitcad#5415).
mod boundary_faces_5415_tests;
// Its Boundary of edges at any height, the tool inside, on or outside it.
mod boundary_edges_tests;
// A Contour's holding tabs laid out by their spacing (mitcad#5661).
mod tab_spacing_5661_tests;
// A Contour's holding tabs placed at picked points, and triangular ones
// (mitcad#6197).
mod placed_tabs_6197_tests;
// Picked sketch curves that cross themselves or each other, or stay open,
// left out in words while the valid outlines are cut (mitcad#5835).
mod curve_picks_5835_tests;
// V-Carve: a V-bit along the centre line of closed outlines, as deep as
// they are wide (mitcad#5828).
mod v_carve_5828_tests;
// A V-Carve's picked sketch curves: invalid outlines left out in words,
// the valid areas carved (mitcad#5917).
mod v_carve_curve_picks_5917_tests;
// V-Carve's clearance tools as operations of their own, Corner Sharpen
// and the end mill offered for a pointed bit's floor (mitcad#5834).
mod v_carve_5834_tests;
// V-Carve of text and whole sketches: letters named, typed text, Edit as
// Sketch (mitcad#5836).
mod v_carve_5836_tests;
// Inlay: the pocket and the piece of one sketch, each in its setup
// (mitcad#8015).
mod inlay_8015_tests;
// Texture: seeded strokes over an area or along picked curves (GitHub #2036).
mod texture_2036_tests;
// Waterline Finishing's Ramp down a block with a draft angle, through
// Generate, the post and Simulate (mitcad#6016).
mod waterline_ramp_6016_tests;
// Horizontal Finishing: the level areas of a stepped part each finished at
// its height after 3D Roughing (mitcad#6015).
mod horizontal_finish_6015_tests;
// Round Finishing: a spiral or radii over a dome, simulated, its picked
// center followed (mitcad#6017).
mod round_finish_6017_tests;
// Slope Finishing: rows on shallow ground, levels round the walls.
mod slope_finish_tests;
// The font of a V-Carve's typed text: a font file kept with its letters, no
// font and a family that is not installed (mitcad#6177).
mod v_carve_font_file_6177_tests;
// RichAuto's DSP hand controllers as a milling post (mitcad#6457).
mod richauto_6457_tests;
// MitCad's TwoTrees TTC6050 with its post: a tool at a time, and the way back
// to the work zero checked (mitcad#8002).
mod twotrees_8002_tests;
// Centroid's CNC12 control as a milling post, and its copy as a post of your
// own (GitHub #1976, #2027).
mod centroid_acorn_tests;
// A nest's copies stay on their sheets when their body goes into an
// existing component placed otherwise (mitcad#6512).
mod nest_moved_6512_tests;
// Trace: lines cut on their center or beside them, a V-bit's Line Width and
// single-line text.
mod trace_tests;
// Thread Milling: a hole's own thread or one chosen, inside and outside,
// its depth Turn Threading's.
mod thread_mill_tests;
// Deburr: every sharp edge a chamfer mill reaches, only the picked or all but
// them, clear of the fixtures, and what is left in words.
mod deburr_below_tests;
mod deburr_tests;
// Adaptive Clearing's Rest Machining and Predrill Positions.
mod adaptive_predrill_tests;
mod adaptive_rest_tests;
// A Cancel while an operation is planned.
mod cancel_6616_tests;
// `cam_toolpaths` with `"moves": false`: the counts in the lists' place, no
// findings, the rest as in the full answer (mitcad#6622).
mod toolpaths_moves_6622_tests;
// What CAM setups, operations and nests pick in a placed component follows
// Make Unique and the moves (mitcad#6507).
mod placed_picks_6507_tests;
// Work zeros and axes, images and the source of gravity on sketches and
// construction geometry stay where they were when a component takes in the
// part they are in (mitcad#6669).
mod taken_in_picks_6669_tests;
// The points of the operations on such a part's sketches and construction
// points do too, on a nest's sheet with the part's copies (mitcad#6681).
mod taken_in_points_6681_tests;
// A rack changer's own moves checked before Post Process and in Simulate
// (mitcad#6620).
mod rack_changer_6620_tests;
// Copies of operations and setups that follow each other, pasted in the
// design and into another one (mitcad#6618).
mod paste_6618_tests;
// A turning operation put into another setup leaves its points profile
// behind (mitcad#6638).
mod points_profile_6638_tests;
// What puts a toolpath out of date: a parameter behind any of its values, a
// body it is made from though it was not picked (mitcad#6617).
mod out_of_date_6617_tests;
// A turning operation edited into another lathe setup follows the points
// profile named there, with that lathe's tool (mitcad#6641).
mod points_profile_6641_tests;
// Setups and operations in the design's dependencies: from a sketch, a
// parameter and a fixture to them and back, and a deletion's impact
// (mitcad#7223).
mod dependencies_7223_tests;
// Comments on setups, operations and toolpath patterns (mitcad#7223).
mod comments_7223_tests;
// Pieces of the stock cut free with nothing holding them, told by Simulate
// and holding no post (mitcad#7308).
mod loose_pieces_7308_tests;
// The threads of the setup's bodies from the design's own resolver: linked
// and library parts, copies at another size, Thread features, and where an
// operation's thread is not the model's (mitcad#7221).
mod model_threads_7221_tests;
// The CNC items in the user's library and the project's, and the cutters a
// design command can take (mitcad#7226).
mod cnc_places_7226_tests;
// A setup's stock is a material of the design, from the body or picked by
// hand, and designs from before keep their speeds (mitcad#7215).
mod stock_material_7215_tests;
// A nest's lengths as expressions, and what puts its layout out of date
// (mitcad#7222).
mod nest_lengths_7222_tests;
// Adaptive clearings of areas too large for their load to be measured say so,
// once (mitcad#7840).
mod adaptive_large_7840_tests;
// A fixed-size stock without bodies: 2D milling from a sketch alone
// (mitcad#8005).
mod sketch_stock_8005_tests;
// A round bar as a mill's stock, upright or lying (GitHub #2061).
mod round_bar_2061_tests;
// A Facing with a face mill, its ways down clear of the stock (mitcad#8001).
mod facing_face_mill_8001_tests;
// A setup's Sanity Check before posting, and the saved file against the
// program it reviewed (mitcad#8011).
mod sanity_check_8011_tests;

// Slot Feedrate and Feed Reduction (mitcad#8014).
#[cfg(test)]
mod slot_feed_8014_tests;
