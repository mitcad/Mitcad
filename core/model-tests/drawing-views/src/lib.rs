// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): Drawing
//! views: features, following the model, picks and annotations on views.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod drawing_annotation_tests;
mod feature_tests;
mod follow_up_tests;
mod model_follow_tests;
mod pick_tests;
// Dimension spacing (mitcad#1173).
mod spacing_tests;
// Dimensions whose picks choose their type (mitcad#1272).
mod chosen_dimension_tests;
// The model's items in views, Model Items and kept ones (mitcad#1406).
mod model_items_tests;
// Widths and patterns of edges and bodies in a view (mitcad#1546).
mod line_style_tests;
// A center pattern's bolt circle and center lines as picks (mitcad#1693).
mod bolt_circle_tests;
// A radius on a fillet seen from the side (mitcad#1694).
mod fillet_radius_tests;
// Dimensions to a curved face's outline and its extreme points, and a
// section's label dragged (mitcad#1909).
mod silhouette_tests;
// A drawing's dimensioning standard, ISO or ASME (mitcad#2047).
mod standard_tests;
// A drawing's own hole callouts (mitcad#2054).
mod hole_callout_tests;
// A base view of a sheet-metal body's Flat Pattern (mitcad#2280).
mod flat_pattern_view_tests;
// Weld symbols by ISO 2553 and AWS A2.4 (mitcad#2350).
mod weld_symbol_tests;
// Weld symbols from the model's welds (mitcad#2644).
mod model_weld_symbol_tests;
// A section's extent: of the whole plane or limited to its line
// (mitcad#2479).
mod section_extent_tests;
// Views and annotations hidden on a sheet, and the sheets' contents for
// the Drawings card (mitcad#2620).
mod hidden_items_tests;
// ASME's radius and diameter callouts on a shoulder and short vertical
// dimensions on an elbow (mitcad#2621).
mod asme_leader_tests;
// Cosmetic weld beads on drawing views (mitcad#2745).
mod weld_bead_tests;
// The pick list of a press held still on a view (mitcad#3190).
mod pick_list_tests;
// Diameter, radius and angle picks on edges and faces stored as splines
// (mitcad#3178: a folded sheet's).
mod sheet_pick_tests;
// A plain click takes only what the view draws; a held press lists the
// rest (mitcad#3175).
mod click_drawn_tests;
// A section's letters dragged on their parent's cutting line, a half
// section along the line, and new sections cut along their line by the
// drawing's settings (mitcad#3466).
mod section_letter_tests;
// A local section of a view: an in-place cut within a boundary and a
// depth (mitcad#3519).
mod local_section_tests;
// One automatic centreline per axis of a stepped shaft and its bore
// (mitcad#3526).
mod stepped_axis_tests;
// A plain click takes hidden and tangent lines only where the view draws
// them; a held press lists them (mitcad#3499).
mod click_hidden_tests;
// Ordinate series from one origin and along either axis (mitcad#3566).
mod ordinate_series_tests;
// A local section's boundary drawn as a thin line: freehand, spline,
// straight or sketched (mitcad#3589).
mod local_section_boundary_tests;
// Orient In: a base view of one occurrence in its component's own axes or
// the assembly's (mitcad#3661).
mod view_frame_tests;
// Edge break symbols by ISO 13715 (mitcad#3793).
mod edge_break_symbol_tests;
// A local section's depth picked on a view across it: an edge, an axis or
// a hole's centre, kept and followed, and its boundary drawn again in
// place (mitcad#3854).
mod local_section_depth_tests;
// Offset and angled sections, a section line drawn again and its arrows
// moved (mitcad#3954).
mod section_path_tests;
// Cross-sections beside section views, removed or revolved (mitcad#3892).
mod cross_section_tests;
// A cross hole whose ends are no circles, seen from the side and cut along
// its axis in a section and its detail (mitcad#4047).
mod cross_hole_tests;
// Where an edge extension's lines cross, as a dimension's point
// (mitcad#4117; reference/drawing-annotations.md, "Picks of drawn lines").
mod extension_crossing_tests;
// Surface finish symbols on an edge's extension line, square to their
// edge, turned and on the sheet (mitcad#4170).
mod finish_symbol_tests;
// Snap to Grid: views on the sheet's grid, annotations on their view's
// (mitcad#4137).
mod grid_snap_tests;
// Tangent Near and Tangent Far of circles and arcs for a dimension from a
// straight edge (mitcad#4285).
mod tangent_tests;
// The ends of center marks' lines and of centerlines as a dimension's
// points (mitcad#4289).
mod center_end_tests;
// Auto on the two outlines of a round face seen from the side: its
// diameter, written with Ø (mitcad#4356).
mod round_outline_tests;
// A drawing's View Label Height for its views' labels and their section
// and detail letters (mitcad#4360).
mod label_height_tests;
// Edges a detail view's circle cuts: dimensions from the ends it draws and
// the points where it cuts them (mitcad#4411).
mod detail_cut_tests;
// A drawing's Extension Line Gap and extension lines from a marked hole
// centre (mitcad#4359).
mod extension_gap_tests;
// A thread's lines as a dimension's pick, written as its designation
// (mitcad#4573).
mod thread_dimension_tests;
// A shaded sheet's view content reused by its key and a dragged balloon's
// preview (mitcad#4558).
mod shaded_reuse_4558_tests;
// Where two edges a view draws cross, as a dimension's point
// (mitcad#4626; reference/drawing-annotations.md, "Picks on drawing views").
mod edge_crossing_tests;
// Breaks in line with the parent: Inherit Break, a break's sides by
// number and the Break's snaps (mitcad#4712).
mod inherit_break_4712_tests;
// A Flat Pattern view's Flip: each side of the same blank in its own view
// (mitcad#4696).
mod flat_pattern_flip_4696_tests;
// An angle on an Edge Extension's line or a drawn Line follows the part
// and the view (mitcad#4612).
mod angle_follow_4612_tests;
// Thread Symbols, each view's own: thread conventions off in new
// isometric and shaded views (mitcad#4690).
mod thread_symbols_4690_tests;
// Snap to Grid for view labels, section and detail letters and the clicks
// of Line, Arc, Break and Detail View (mitcad#4635).
mod grid_picks_tests;
// A balloon dragged among a dozen others: its preview at each place, the
// drop as the last one with the grid off, on and bypassed, one Undo step
// (mitcad#4620).
mod balloon_drag_4620_tests;
// A Flat Pattern view turned to its other side (Flip, or the body's Seen
// From changed) carries its details along (mitcad#4781).
mod flat_pattern_flip_follow_4781_tests;
// A drawing's Line Widths: ISO 128, ASME Y14.2 or its own, on the sheet
// and in every export (mitcad#4683).
mod line_widths_4683_tests;
// Re-attach for every annotation on a view: its settings and place kept,
// its own pick answered by drawing_pick (mitcad#4574).
mod reattach_4574_tests;
// What is drawn in a Flat Pattern view and its local sections mirrored
// with it when it turns to its other side (mitcad#4827).
mod flat_pattern_flip_drawn_4827_tests;
// A view's picks kept between picks, the hidden lines of the bodies near a
// pick, failed projections not asked again (mitcad#4888).
mod pick_reuse_4888_tests;
// A drawn line's ends on a hole's axis, dimensions to a drawn line and its
// ends (mitcad#5003).
mod view_line_axis_5003_tests;
// A view's picks' build a cancel stopped, finished by the next
// (mitcad#5041).
mod pick_build_cancel_5041_tests;
// Auxiliary views square to a straight edge of their parent: the true
// shape of an inclined face, a secondary view of an oblique one
// (mitcad#5184).
mod auxiliary_view_5184_tests;
// Re-attach with the type reset to Auto and to another view of the
// sheet (mitcad#5246).
mod reattach_5246_tests;
// A bend's inner arc picked as its radius where a cut wrapped over the
// bend meets it in curves that are no circles (mitcad#5409).
mod bend_arc_5409_tests;
// A centerline between circles seen edge on: halfway between their drawn
// lines (mitcad#5416).
mod centerline_edge_on_5416_tests;
// A linear dimension parallel or perpendicular to a reference edge
// (mitcad#5429).
mod edge_direction_5429_tests;
// The line across a thread's end as a dimension's pick: a linear
// dimension of the thread's length (mitcad#5472).
mod thread_end_5472_tests;
// A partial cosmetic taper pipe thread's lines and dimension from where
// it starts, over its cone (mitcad#5546).
mod taper_thread_span_5546_tests;
// Previews of views being placed: drawing_view_preview's place, scale,
// box and lines as add_drawing_view then places the view (mitcad#5931).
mod view_preview_5931_tests;
// Snap to Grid for a new view's placing click and a viewing arrow's drag
// (mitcad#5970).
mod grid_place_5970_tests;
// An angle on a circle seen edge on, the straight line the view draws
// (mitcad#6126).
mod angle_edge_on_6126_tests;
// A circle seen tilted, an ellipse: no circle seen edge on for the hover's
// words, and a centerline runs through its center (mitcad#6139).
mod centerline_tilted_6139_tests;
// A circle or an arc seen tilted picked and marked on the ellipse the view
// draws (mitcad#6148).
mod tilted_circle_pick_6148_tests;
// An angle on a free-form edge the view draws as a straight line, its chord
// (mitcad#6832).
mod angle_free_form_6832_tests;
// A Circle or an Arc drawn in a view dimensioned: its diameter or radius,
// its center and tangent points, following the model (mitcad#6705).
mod circle_dimension_6705_tests;
// Hole callouts on shaft grooves (mitcad#6397).
mod shaft_groove_callout_tests;
// Hide Edge and Show Edge…: one edge left out of one view and brought back,
// and a closed edge that runs out over an arc and back, picked, dimensioned
// and hidden as any other (mitcad#6952).
mod hide_edge_6952_tests;
// A section view's depth behind the cut, its line on the parent, and
// angled sections of more than one bend (mitcad#6983).
mod section_depth_6983_tests;
// A projected view made a base view and a base view a projected one, with
// what is on them (mitcad#6966).
mod convert_view_6966_tests;
// Section views of more than one leg shaded, picked and dimensioned leg by
// leg, an angled section's where the view draws them turned (mitcad#6999).
mod section_legs_6999_tests;
// Bodies a straight or a limited section leaves whole, shaded, picked and
// dimensioned whole on both sides of its plane (mitcad#7007).
mod section_whole_7007_tests;
// Weld beads, weld symbols and the model's annotations on a body a section
// leaves whole, on both sides of its planes (mitcad#7008).
mod section_beads_7008_tests;
// The color of a shaded section ends at its depth, its plane and the ends of
// a limited one's line, in the middle of a face's triangles (mitcad#7142).
mod section_shading_7142_tests;
// The color of a shaded view ends along a local section's boundary and at
// its plane, in the middle of a face's triangles (mitcad#7142).
mod local_section_shading_7142_tests;
// One step of an explode view alone on a drawing view, in the order the
// design is put together (mitcad#7285).
mod explode_step_7285_tests;
// A drafting command's point on a sheet: the views' points and the sheet's
// grid, and a placed symbol picked beside the sheet's own items
// (mitcad#7453).
mod drafting_sheet_snaps_7453_tests;
// A click beside a hole's corner in a section picks the corner, one farther
// in the hole's circle seen edge on (mitcad#7653).
mod edge_on_corner_7653_tests;
// The corners where a round seen from the side ends: an arc's line seen edge
// on, a round face's outline (mitcad#7745).
mod round_corner_7745_tests;
// The near and the far side of each of two circles or arcs, chosen apart and
// measured along the dimension's direction (mitcad#7829).
mod tangent_sides_7829_tests;
