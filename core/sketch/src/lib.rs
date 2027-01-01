// SPDX-License-Identifier: MIT
//! The general sketch (`docs/architecture.md`): entities, geometric
//! constraints and dimensions in sketch plane coordinates (millimetres,
//! radians), solved by `mitcad-solver`, and the profile regions their curves
//! bound.
//!
//! - Entities ([`Entity`]): points, and curves that refer to points (lines,
//!   circles, arcs, ellipses, elliptical arcs, B-splines by control points,
//!   splines through fit points). Curves sharing a point are joined there.
//!   Points and curves share one id space per sketch: `p<n>` and `c<n>`.
//!   Flags: `construction` (left out of profiles), `fixed` (the solver does
//!   not move it), `reference` (projected model geometry), and for lines
//!   `centerline` (in profiles, unlike construction lines).
//! - Constraints ([`Constraint`]) and dimensions ([`Dimension`]) share the
//!   id space `k<n>`. A driving dimension's value is a parameter; a driven
//!   one only measures. Either can be inactive (mitcad#721): kept and shown,
//!   but left out of the solve until it is activated.
//! - Stored positions are the last solved ones and the start of every
//!   solve, so the same definition and values always give the same
//!   geometry (`solve.rs`).
//! - Profile regions (`regions.rs`): the non-construction curves are cut at
//!   their intersections into segments, and the faces of that planar
//!   arrangement, with their holes, are the regions. Segment and region
//!   keys (see [`mitcad_model_base::topo`]) name them from curve ids only.
//!
//! This crate sits below the model's core (mitcad#780), which re-exports it
//! as `mitcad_model::sketch`; the sketch feature's definition is [`def`]
//! (`mitcad_model::features::sketch`). What needs the document (the
//! feature's references and checks against the timeline, its evaluation,
//! the sources of linked projections) stays in the model.

// The base modules under the names the sketch code has always used.
use mitcad_expr as expr;
use mitcad_model_base::tolerance::Tolerance;
use mitcad_model_base::{
    datum, ids, kernel, occurrence, parameters, profile, topo, transform, values,
};

// The sketch feature's definition and evaluated output (mitcad#780).
pub mod def;
#[cfg(test)]
mod developed_plane_1768_tests;
pub mod edit;
// The plain 2D geometry lives in `mitcad-geom2d` (mitcad#4730), under the
// paths the sketch and its callers have always used.
pub use mitcad_geom2d::geometry;
pub use mitcad_geom2d::intersect;
// Regions with many holes cut into triangles (mitcad#6759).
pub use mitcad_geom2d::region_triangles;
pub mod legacy;
pub mod modify;
pub mod project;
pub mod regions;
pub mod solve;
pub mod tools;
// A DXF drawing into a sketch (U6).
pub mod dxf;
// Patterns, offsets and text (P3, P4).
pub mod offset;
pub mod pattern;
pub mod text;
// Font files, shaping and both directions of text, SVG drawings
// (mitcad#473).
pub mod fonts;
pub mod svg;
#[cfg(test)]
mod svg_read_tests;
// QR codes (mitcad#473).
pub mod code;
#[cfg(test)]
mod code_tests;
// Equal spacing (mitcad#221).
pub mod spacing;
// Duplicate and overlapping projected curves (mitcad#232).
pub mod cleanup;
// Projected curves that no longer match their source (mitcad#252).
pub mod stale;
// Points that become one (mitcad#259, mitcad#260).
pub mod points;
// Projected geometry into ordinary sketch geometry (mitcad#257).
pub mod convert;
// The sketch's own axes as entities for constraints and dimensions
// (mitcad#500).
pub mod axes;
// Copy, Cut and Paste of sketch geometry (mitcad#788).
pub mod clipboard;
// A sketch's place on its plane: offset, move, rotation and flip
// (mitcad#787, Redefine Sketch Plane).
pub mod placement;
// Items other Mitcad crates use; not part of this crate's API (mitcad#811).
pub mod internal;
// Insert Point on a spline: a fit point, or a control point by knot
// insertion (mitcad#836); Remove Point, its pair (mitcad#2326).
pub mod spline_points;
// Scaling a sketch, and the first dimension that scales it (mitcad#860).
pub mod scale;
// Constraints a drawing tool adds automatically, only when safe
// (mitcad#1024).
pub mod auto;
// Driven dimensions used by driving dimensions of their own sketch, solved
// in stages (mitcad#1116).
pub mod driven;
// Project Again of a linked projection that stopped following its source,
// its constraints and dimensions carried over (mitcad#1303).
pub mod again;
// Sketch Fillet at corners of arcs (mitcad#1192); its geometry is in
// `mitcad-geom2d` (mitcad#4730). A Swept Flange's path is rounded with it
// (mitcad#6926).
pub use mitcad_geom2d::fillet;
// The closed loop a double-click on a curve selects (mitcad#1541).
pub mod loops;
// 3D sketches: points and lines in a support-relative frame, solved by the
// spatial system, and their edits (mitcad#1521).
pub mod spatial;
pub mod spatial_edit;
#[cfg(test)]
mod spatial_tests;
// Its 3D relations and dimensions of mitcad#1661.
#[cfg(test)]
mod spatial_relations_tests;
// A planar sketch turned into a 3D sketch in place (mitcad#1544).
pub mod spatial_convert;
#[cfg(test)]
mod spatial_convert_tests;
// The sketch plane of a 3D sketch as a planar sketch: its profile regions,
// the planar records a converted sketch keeps, and a 3D sketch back to 2D
// (mitcad#1550).
pub mod spatial_planar;
#[cfg(test)]
mod spatial_planar_tests;
// Copy, Cut and Paste of 3D sketch geometry, and of planar sketch geometry
// into a 3D sketch (mitcad#1661).
pub mod spatial_clipboard;
// Conflicting constraints in words, and the blocking ones of a refused
// edit (mitcad#1566).
pub mod conflict;
// The order a sketch's items were made in, for sketch mode's list
// (mitcad#1492).
pub mod order;
// The work steps that made a sketch's items, for sketch mode's list
// (mitcad#1750).
pub mod steps;
// A linked projection whose source edge was merged with, or split from,
// edges on the same curve (mitcad#1784).
pub mod successor;
// The point inputs of a drawing command as written: the points they
// became, and coordinates written as expressions of parameters
// (mitcad#1897).
pub mod inputs;
// Texts moved and copied with Move/Copy (mitcad#1911).
pub mod text_move;
// The same for a 3D sketch's drawing commands (mitcad#1912).
pub mod spatial_inputs;
// Auto Constrain: the relations a sketch has, then dimensions for what is
// left free (mitcad#2019).
pub mod auto_constrain;
// Blend Curve: a spline joining two curve ends with tangent or curvature
// continuity, attached to them (mitcad#2107).
pub mod blend;
// Sketch blocks: named geometry and its instances (mitcad#2110).
pub mod block;
// Explode Text and the outlines of a sketch's DXF export (mitcad#2163).
pub mod text_explode;
// The outline set: the areas Extrude and Revolve start with, a plate less
// its holes (mitcad#2194).
pub mod outlines;
// Insert Points (mitcad#2232): point files into sketches, their
// least-squares spline fit, and the cubic B-spline helpers the fit shares
// with the mesh tools' surface fit (in `mitcad-geom2d`, mitcad#6408).
pub use mitcad_geom2d::bspline;
pub mod point_file;
pub mod point_fit;
// Conic curves: two ends, a shoulder point and Rho (mitcad#2236).
pub mod conic;
#[cfg(test)]
mod conic_tests;
// Equation curves: formulas of the design's parameters kept beside the
// fit point spline they place (mitcad#2237).
pub mod equation;
// Construction planes, axes and points projected into and intersected with
// a sketch's plane (mitcad#3238).
pub mod datum_project;
// Projections of the assembly around a design edited in place, linked to
// the assembly's file, and Freeze Projection (mitcad#3496).
pub mod assembly_projection;
// Projection Link of projected geometry turned off and on (mitcad#3836).
pub mod projection_link;
#[cfg(test)]
mod projection_link_3836_tests;
// A free edge of a surface body as a projection's source (mitcad#4138).
pub mod free_edge_source;
// Mirror and patterns of a 3D sketch (mitcad#4707).
pub mod spatial_pattern;
#[cfg(test)]
mod spatial_pattern_4707_tests;
// Airfoil sections: the definition and the evaluator the sketch's airfoil
// and the wing share (mitcad#6183).
pub mod airfoil;
// Airfoils drawn in a sketch from their values, edited as one object
// (mitcad#6184).
pub mod sketch_airfoil;
#[cfg(test)]
mod sketch_airfoil_6184_tests;
// Curves in space: where they meet, their pieces (mitcad#6979).
pub mod space_curve;
#[cfg(test)]
mod space_curve_6979_tests;
#[cfg(test)]
mod spatial_cut_6979_tests;

// A refusal or note of a sketch edit that names the sketch's ids
// (mitcad#1612, `docs/ui-conventions.md` "What a message says"): `said`
// in plain words for a person, `named` with the ids (`c3`, `p7`, `k5`)
// for agents and the log, as one text (`FeatureError::text` of
// `mitcad_model_base::notice`; the same as the 2D geometry's refusals,
// mitcad#4730).
pub(crate) use mitcad_geom2d::said;

#[cfg(test)]
mod tests;
// Equal spacing (mitcad#221).
#[cfg(test)]
mod spacing_tests;
// Regions of many loops (mitcad#678).
#[cfg(test)]
mod face_bounded_tests;
#[cfg(test)]
mod regions_tests;
// Offsets add an independent set of constraints (mitcad#1171).
#[cfg(test)]
mod offset_tests;
// Offsets past a short piece's radius of curvature (mitcad#1938).
#[cfg(test)]
mod offset_fold_tests;
// Letters' profiles: references between outlines moved apart, and glyph
// contours that bound no profile (mitcad#1993).
#[cfg(test)]
mod text_regions_1993_tests;
// A text in a frame wrapped to the frame's width (mitcad#2029).
#[cfg(test)]
mod text_wrap_2029_tests;
// Break and Split at Point (mitcad#2108).
#[cfg(test)]
mod break_tests;
// Sketch blocks (mitcad#2110).
#[cfg(test)]
mod block_tests;
// The outline set of nested and crossing loops (mitcad#2194).
#[cfg(test)]
mod outlines_tests;
// Extend to Meet (mitcad#2178).
#[cfg(test)]
mod extend_meet_tests;
// The face's edges and automatic outline do not split an own area
// (mitcad#2197).
#[cfg(test)]
mod own_area_2197_tests;
// Insert Points' reader, airfoils and fit (mitcad#2232).
#[cfg(test)]
mod point_file_tests;
// The automatic boundaries of a face sketch make no crossing (mitcad#2233).
#[cfg(test)]
mod outline_set_2233_tests;
// The free ends of an offset's results stay where they are dragged
// (mitcad#2277).
#[cfg(test)]
mod offset_free_ends_2277_tests;
// Points held on derived offsets of splines and ellipses (mitcad#2278).
pub mod offset_hold;
#[cfg(test)]
mod offset_hold_2278_tests;
// Projected elliptical arcs that followed their source solve where they
// are (mitcad#2408).
#[cfg(test)]
mod followed_ellipse_2408_tests;
// Curves of the automatic face outline chosen to bound profiles
// (mitcad#2551).
pub mod boundary;
#[cfg(test)]
mod boundary_2551_tests;
// Tangent handles of fit point splines (mitcad#2627): a fit point's own
// tangent, set as it is placed or by dragging its handle.
pub mod spline_tangents;
#[cfg(test)]
mod spline_tangents_2627_tests;
// Extend to Meet with projected picks, named by their order, and their
// conversion (mitcad#2840).
#[cfg(test)]
mod meet_projected_2840_tests;
// Trace Image: traced paths fitted into lines, arcs, circles and splines
// (mitcad#2674).
pub mod trace_fit;
#[cfg(test)]
mod trace_fit_2674_tests;
// The face's leftover bounded by the outline projected when the sketch was
// made is no part of the outline set while the drawn curves bound an area:
// a circle drawn inside the face is no hole (mitcad#2903).
#[cfg(test)]
mod outline_set_2903_tests;
// A text's stored edges: several pieces of a glyph contour one profile
// segment (mitcad#2930).
#[cfg(test)]
mod text_edges_2930_tests;
// A projection of a part of its source curve (mitcad#2921).
#[cfg(test)]
mod curve_part_2921_tests;
// Trim of a circle's cap cut off by a chord held on it (mitcad#2788).
#[cfg(test)]
mod trim_cap_2788_tests;
// Deleting a projected point keeps the lines drawn from it (mitcad#3182).
#[cfg(test)]
mod delete_projected_3182_tests;
// An offset outward around a whole loop of the automatic face outline makes
// the loop bound profiles, so the band is one (mitcad#3184).
#[cfg(test)]
mod offset_band_3184_tests;
// An arc's sweep as a dimension, also 180 degrees and more (mitcad#3389).
#[cfg(test)]
mod arc_angle_3389_tests;
// A placed radius made a diameter and back (mitcad#3213, GitHub
// mitcad/Mitcad#792): its value scaled, the uses of its parameter kept.
pub mod size_switch;
// A sketch's origin chosen on its plane: a face's centre, a vertex, an
// edge's centre or a construction point (mitcad#3204, GitHub
// mitcad/Mitcad#775).
pub mod origin;
// A line's or an arc's midpoint as a constraint's point, `c4:mid`
// (mitcad#3356, GitHub mitcad/Mitcad#1049).
#[cfg(test)]
mod midpoint_refs_3356_tests;
// Symmetry about a centre point: `axis` a point (mitcad#3394, GitHub
// mitcad/Mitcad#1137).
#[cfg(test)]
mod symmetry_center_3394_tests;
// A glyph's overlapping strokes merged into the outline of the area the
// font fills, before the profile arrangement (mitcad#3465, GitHub
// mitcad/Mitcad#1175).
mod text_overlap;
#[cfg(test)]
mod text_overlap_3465_tests;
// A letter's curves that cross again a hair beyond the corner they meet at
// (mitcad#8065, GitHub mitcad/Mitcad#2132).
#[cfg(test)]
mod text_corner_crossings_8065_tests;
// Mirror holds each point's symmetry once; Auto Fix rewrites what it wrote
// before (mitcad#3491, GitHub mitcad/Mitcad#1180).
pub mod mirror_holds;
#[cfg(test)]
mod mirror_holds_3491_tests;
// Projected curves far from the sketch's origin stay distinct and new
// edges there come in (mitcad#3422, GitHub mitcad/Mitcad#1155).
#[cfg(test)]
mod project_far_3422_tests;
// Pieces of projections and sections joined and grouped (mitcad#389).
#[cfg(test)]
mod project_pieces_389_tests;
// A text in a frame that aligns by its outlines wraps by them too: the
// `.f3d` file's frame fitted to its letters keeps them on one line
// (mitcad#3554).
#[cfg(test)]
mod text_wrap_ink_3554_tests;
// A text drawn with the design's own outlines in place of the installed
// font's (mitcad#3875).
#[cfg(test)]
mod text_own_3875_tests;
// Geometry hanging on an offset's corner moves with it in the seed
// (mitcad#3554).
#[cfg(test)]
mod offset_carry_3554_tests;
// One sketch dimension label per independent exact-offset distance
// (mitcad#3468, GitHub mitcad/Mitcad#1179).
pub mod offset_labels;
#[cfg(test)]
mod offset_labels_3468_tests;
// Convert to Curve: a path of joined pieces replaced by one smooth
// spline within a tolerance (mitcad#3633).
pub mod to_curve;
#[cfg(test)]
mod to_curve_3633_tests;
// Its options: mixed paths, Keep Originals, Maximum Control Points, sharp
// corners and end conditions (mitcad#4133).
#[cfg(test)]
mod to_curve_4133_tests;
// Constraints and dimensions on fit point spline handles (mitcad#3619,
// cloud report #1259).
pub mod spline_handles;
#[cfg(test)]
mod spline_handles_3619_tests;
// A relation of two handles of one spline through a merge (mitcad#6584).
#[cfg(test)]
mod spline_handles_6584_tests;
// Merge Regions, Trim and Break on a spline whose own two ends meet
// (mitcad#6888).
#[cfg(test)]
mod trim_met_ends_6888_tests;
// Trim and Break cut at the sketch points lying on a curve, as their
// preview does (mitcad#3681, cloud report #1325).
#[cfg(test)]
mod trim_pieces_3681_tests;
// Trim, Break and Split at Point of a Fit Point Spline whose tangent handles
// are constrained or dimensioned (mitcad#6891).
#[cfg(test)]
mod trim_spline_handles_6891_tests;
// A profile's exact area and centre agree with the arrangement's
// (mitcad#3714, GitHub mitcad/Mitcad#1288).
#[cfg(test)]
mod profile_area_3714_tests;
// Printable Circle: a circle with a pointed cap for holes printed lying
// down, its Diameter and Cap Angle driving (mitcad#3791, GitHub
// mitcad/Mitcad#1305).
pub mod printable_circle;
// Offset joins a curve end to another one an active Coincident holds when
// the two keep a point each, as at a linked projection's end (mitcad#3832,
// GitHub mitcad/Mitcad#1336).
pub mod offset_joins;
#[cfg(test)]
mod offset_joins_3832_tests;
// A point held at a distance from a projected line's end keeps its side
// when the line moves far (mitcad#3766).
#[cfg(test)]
mod followed_point_distance_3766_tests;
// Circles and arcs tangent to derived offsets of splines and ellipses
// (mitcad#3847, GitHub mitcad/Mitcad#1339).
#[cfg(test)]
mod offset_tangent_3847_tests;
// Offset's Maintain Source Construction Mode: construction curves offset
// as construction curves (mitcad#3835, GitHub mitcad/Mitcad#1335).
pub(crate) mod offset_construction;
#[cfg(test)]
mod offset_construction_3835_tests;
// A full circle's inside tangent distance stores the side of the line its
// cap is on (mitcad#3971).
#[cfg(test)]
mod tangent_circle_cap_3971_tests;
// A spline leaving a line tangentially at their shared end meets it once,
// and the profile regions keep the spline whole (mitcad#3888).
#[cfg(test)]
mod tangent_touch_3888_tests;
// Profile regions where a circle touches an ellipse, crosses it shallowly
// or keeps apart (mitcad#3744, GitHub mitcad/Mitcad#1304).
#[cfg(test)]
mod ellipse_contact_3744_tests;
// Derived offsets with sharp outer corners, a spline's offset run on along
// its end tangent, as imported offsets of chains with a spline have them
// (mitcad#3977).
#[cfg(test)]
mod offset_sharp_3977_tests;
// Rectangular Pattern's Distance Type: Spacing, Extent and Fit to Extent
// with a Minimum Gap (mitcad#3957, GitHub mitcad/Mitcad#1360).
pub mod pattern_fit;
#[cfg(test)]
mod pattern_fit_3957_tests;
// Sharp derived offsets of a chain with an elliptical arc (mitcad#4014).
#[cfg(test)]
mod offset_sharp_4014_tests;
// A dragged ellipse rim changes the radius its held points leave free
// (mitcad#3899, GitHub mitcad/Mitcad#1348).
#[cfg(test)]
mod ellipse_rim_drag_3899_tests;
// A followed projection is solved in the steps of the sketch's size first;
// the finer steps of a short aligned distance only where those turn it
// round (mitcad#4248, GitHub mitcad/Mitcad#1475).
#[cfg(test)]
mod followed_steps_4248_tests;
// A point a projection made for itself stays when curves joined to it go
// (mitcad#4128).
#[cfg(test)]
mod remove_own_point_4128_tests;

// Trim and Extend change only the clicked curve of a mirrored pair: a
// symmetry of the whole curve keeps holding its old extent (mitcad#4239,
// GitHub mitcad/Mitcad#1469).
#[cfg(test)]
mod trim_mirror_4239_tests;

// A sketch text's height, place, angle and spacing as parameters
// (mitcad#4328).
pub mod text_numbers;
#[cfg(test)]
mod text_numbers_4328_tests;

// A Coincident of a point with a circle, an arc or an ellipse puts the point
// at the place on the curve nearest where it stood, the curve held still
// (mitcad#4497, GitHub mitcad/Mitcad#1458).
mod round_coincident;

// Insert DXF joins two loose curve ends a hundredth of a micrometre apart
// (mitcad#4514, GitHub mitcad/Mitcad#1562).
#[cfg(test)]
mod dxf_loose_ends_4514_tests;

// Auto Constrain dimensions the free tangents of fit point splines
// (mitcad#4567, GitHub mitcad/Mitcad#1597).
#[cfg(test)]
mod auto_constrain_handles_4567_tests;

// Dimensions from the midpoint of a line or an arc, `c4:mid`: a slot's
// middle and its rounded ends' tips (mitcad#4587).
#[cfg(test)]
mod midpoint_dimensions_4587_tests;

// Project Sketch Again: a whole sketch's projection brought up to date with
// the sketch, or with another earlier sketch in its place (mitcad#4678,
// GitHub mitcad/Mitcad#1615).
pub mod whole_again;

// Insert DXF makes a drawing's splines in the form the geometry kernel can
// build: a knot repeated more than the degree joined or split (mitcad#4682,
// GitHub mitcad/Mitcad#1611).
mod dxf_spline;
#[cfg(test)]
mod dxf_spline_4682_tests;

// Constraints and dimensions on the control polygon segments of control
// point splines (mitcad#4706, GitHub mitcad/Mitcad#1584).
pub mod polygon_segments;
#[cfg(test)]
mod polygon_segments_4706_tests;
// Points on segments and segments on one line (mitcad#6573, GitHub
// mitcad/Mitcad#1920).
#[cfg(test)]
mod polygon_segments_6573_tests;

// Splines a sketch saved in a form the geometry kernel cannot build (Insert
// DXF before mitcad#4682) made in the form it builds when the design
// loads, and why the kernel refuses a spline in words (mitcad#4817).
pub mod kernel_splines;
#[cfg(test)]
mod kernel_splines_4817_tests;
// Regions of dense polyline drawings: thousands of segments (mitcad#4885,
// GitHub mitcad/Mitcad#1285).
#[cfg(test)]
mod regions_dense_4885_tests;
// A 3D sketch's Mirror and patterns (mitcad#5038, after mitcad#4707): arc
// copies ending at one point, deleted copies kept deleted.
#[cfg(test)]
mod spatial_pattern_5038_tests;
// An entity looked up by its id in a dense drawing (mitcad#4966).
#[cfg(test)]
mod entity_lookup_4966_tests;
// An arc slot repeats nothing: its tangents hold its end caps equal
// (mitcad#5076).
#[cfg(test)]
mod arc_slot_5076_tests;
// The 3D sketch's refusals name curves, relations and dimensions by their
// ids, without their kinds (mitcad#5071).
#[cfg(test)]
mod spatial_lead_ins_5071_tests;
// A text on a path placed across the curve at four heights: Vertical
// Alignment Middle centers it on the curve (mitcad#5231).
#[cfg(test)]
mod text_path_valign_5231_tests;
// A closed SVG path whose last piece ends a hundredth of a micrometre short
// of its start ends there, with no line that short back (mitcad#5169).
#[cfg(test)]
mod svg_closing_gap_5169_tests;
// Linked Convert to Curve and Edit Convert to Curve (mitcad#4153, GitHub
// mitcad/Mitcad#1372).
pub mod curve_fits;
#[cfg(test)]
mod curve_fits_4153_tests;
// Auto Constrain holds every fit point spline tangent, and a handle drag
// keeps to its handle dimensions (mitcad#4728).
#[cfg(test)]
mod auto_constrain_held_handles_4728_tests;
// The pieces of a letter that dips into a circle meet the circle's arcs
// exactly, with no sliver at a cut next to a joint (mitcad#5497).
#[cfg(test)]
mod text_dip_regions_5497_tests;
// A joint separated again: Delete of its Coincident marker, Split at Point
// at it, `sketch.separate_point` (mitcad#5551).
pub mod separate;
#[cfg(test)]
mod separate_point_5551_tests;
// Simplify Spline: a spline's points that its shape does not need removed
// within a tolerance (mitcad#5550, GitHub mitcad/Mitcad#1373).
pub mod simplify_spline;
#[cfg(test)]
mod simplify_spline_5550_tests;
// A drawing's entities made construction geometry, center lines and
// construction points as the caller says (mitcad#5190).
#[cfg(test)]
mod dxf_roles_5190_tests;

// Edit Text's Line Spacing, Width Scale (%), Frame Margin and Fit to Frame,
// and a text frame turned by an angle dimension (mitcad#5708).
#[cfg(test)]
mod text_layout_5708_tests;
// Trim and Break of an offset's source circle where its helper line meets
// it keep the cut, the helper and the offset (mitcad#5704).
#[cfg(test)]
mod trim_offset_helper_5704_tests;

// Sketch Fillet at the corners of an arc tied to its copy by a symmetry
// of the whole curves: the copy stays joined and can be rounded too
// (mitcad#5730).
#[cfg(test)]
mod fillet_mirror_5730_tests;

// An SVG drawing's box and preview lines, which Insert SVG's corner handles
// drag (mitcad#5709, GitHub mitcad/Mitcad#1784).
#[cfg(test)]
mod svg_place_preview_5709_tests;
// The open ends of the profile curves, which Show Open Ends marks
// (mitcad#5753, GitHub mitcad/Mitcad#1810).
#[cfg(test)]
mod open_ends_5753_tests;
// A triangle of 3e-9 mm² beside a half ring stays a region of a sketch on
// a face (mitcad#5975).
#[cfg(test)]
mod own_area_sliver_5975_tests;

// Sketch repair for imported outlines: Join Open Ends, Close with a Line,
// Remove Duplicates, Merge Regions, Fit to Lines and Arcs, Check Sketch and
// Clean Up (mitcad#5835).
#[cfg(test)]
mod merge_points_6467_tests;
pub mod repair;
#[cfg(test)]
mod repair_5835_tests;
// A Fit Point Spline's own ends with tangents of their own (mitcad#6586).
#[cfg(test)]
mod repair_6586_tests;
// Those ends and their Coincident go with a spline fitted (mitcad#6870).
#[cfg(test)]
mod repair_6870_tests;
pub mod repair_check;
pub mod repair_fit;
pub mod repair_merge;
// A loop with one sharp corner stays joined at it when fitted
// (mitcad#6872).
#[cfg(test)]
mod repair_6872_tests;

// Regions picked together found again together after a change: the pieces
// of a slot that a crossing arc cuts (mitcad#5891, GitHub
// mitcad/Mitcad#1837).
#[cfg(test)]
mod regions_together_5891_tests;
// Of two overlapping lines turned apart, the one that goes on past the
// shared piece bounds the regions there (mitcad#6087).
#[cfg(test)]
mod overlapping_lines_6087_tests;

// Horizontal and vertical distances with a stored direction instead of
// signed and unsigned ones, and angles taken modulo a whole turn
// (mitcad#5804).
pub mod directions;
#[cfg(test)]
mod directions_5804_tests;

// Points at trimmed inner corners of derived offsets (mitcad#5533).
#[cfg(test)]
mod offset_hold_5533_tests;

// Sketch blocks made for and updated from the Symbol Library (mitcad#6225).
pub mod symbol_blocks;

// A spline handle's tip as a point, and handles with lines, circles and
// arcs (mitcad#6707, GitHub mitcad/Mitcad#1931).
#[cfg(test)]
mod handle_tips_6707_tests;

// The profile curves' ends that touch a curve without being attached to it
// (mitcad#7657, GitHub mitcad/Mitcad#2050).
pub mod touching_ends;
#[cfg(test)]
mod touching_ends_7657_tests;

use std::collections::BTreeMap;
use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::ids::BodyUid;
use crate::ids::{EntityUid, IdError};
use crate::topo::TopoName;
use mitcad_model_base::internal::ids::parse_number;

/// A constraint or dimension of a sketch, written `k<n>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConstraintUid(pub u32);

impl fmt::Display for ConstraintUid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "k{}", self.0)
    }
}

impl std::str::FromStr for ConstraintUid {
    type Err = IdError;

    fn from_str(text: &str) -> Result<Self, IdError> {
        parse_number(text, "k")
            .map(ConstraintUid)
            .ok_or_else(|| IdError::new("constraint", text, "k<number>"))
    }
}

mitcad_model_base::internal::ids::string_serde!(ConstraintUid, "a constraint id like \"k3\"");

/// A reference to a point (`p<n>`) or a curve (`c<n>`); in the point
/// slots of Coincident, Horizontal and Vertical of two points and Symmetry
/// also the midpoint of a line or an arc (`c<n>:mid`, mitcad#3356): a
/// position the curve gives, no entity of its own, which follows the curve
/// and goes with it. There, and in the distances between points and from a
/// line, also the tip of a fit point spline's tangent handle
/// (`c<n>:p<n>:after`, mitcad#6707), a position the spline gives. Elsewhere
/// (and in [`std::str::FromStr`]) only points and curves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Ref {
    Point(EntityUid),
    Curve(EntityUid),
    /// The midpoint of a line or an arc (mitcad#3356): its uid is the
    /// curve's.
    Mid(EntityUid),
    /// The tip of a tangent handle (mitcad#6707): its uid is the spline's.
    /// [`ConstraintKind::refs`] and [`DimensionKind::refs`] never give one:
    /// they name its spline and its fit point instead, which it goes with.
    Tip(spline_handles::HandleRef),
}

impl Ref {
    /// The entity it names: a midpoint's curve, a handle tip's spline.
    pub fn uid(self) -> EntityUid {
        match self {
            Self::Point(uid) | Self::Curve(uid) | Self::Mid(uid) => uid,
            Self::Tip(h) => h.curve,
        }
    }

    /// The tangent handle whose tip it is (mitcad#6707), if it is one.
    pub fn tip(self) -> Option<spline_handles::HandleRef> {
        match self {
            Self::Tip(h) => Some(h),
            _ => None,
        }
    }

    /// The entities it depends on: itself, or a handle tip's spline and
    /// fit point (mitcad#6707).
    fn entities(self) -> Vec<Self> {
        match self {
            Self::Tip(h) => handle_refs(h),
            r => vec![r],
        }
    }

    /// The same reference on copies: every id it names through `map`.
    pub fn remapped(self, map: impl Fn(EntityUid) -> EntityUid) -> Self {
        match self {
            Self::Point(uid) => Self::Point(map(uid)),
            Self::Curve(uid) => Self::Curve(map(uid)),
            Self::Mid(uid) => Self::Mid(map(uid)),
            Self::Tip(h) => Self::Tip(h.remapped(map)),
        }
    }

    /// A point entity (not a midpoint).
    pub fn is_point(self) -> bool {
        matches!(self, Self::Point(_))
    }

    /// The midpoint of a curve (mitcad#3356).
    pub fn is_mid(self) -> bool {
        matches!(self, Self::Mid(_))
    }

    /// Why it does not name the entity of its id, which is a curve where it
    /// names a point or a point where it names a curve: a whole message
    /// for each (mitcad#4840).
    pub(crate) fn wrong_kind(self) -> String {
        if self.is_point() {
            format!("{self} is a curve where a point goes")
        } else {
            format!("{self} is a point where a curve goes")
        }
    }

    /// A position: a point, a curve's midpoint (mitcad#3356) or a handle's
    /// tip (mitcad#6707).
    pub fn is_position(self) -> bool {
        !matches!(self, Self::Curve(_))
    }

    /// The same kind of reference to `uid` (a copy's, a renamed one's); a
    /// handle's tip keeps its fit point ([`Ref::remapped`] maps both).
    pub fn with_uid(self, uid: EntityUid) -> Self {
        match self {
            Self::Point(_) => Self::Point(uid),
            Self::Curve(_) => Self::Curve(uid),
            Self::Mid(_) => Self::Mid(uid),
            Self::Tip(h) => Self::Tip(spline_handles::HandleRef { curve: uid, ..h }),
        }
    }

    /// The point entity it names, if it names one (not a midpoint).
    pub fn point(self) -> Option<EntityUid> {
        match self {
            Self::Point(uid) => Some(uid),
            _ => None,
        }
    }

    /// A reference that may also be a midpoint (`c4:mid`, mitcad#3356) or a
    /// handle's tip (`c4:p3:after`, mitcad#6707).
    pub fn parse_with_mid(text: &str) -> Result<Self, IdError> {
        match text.strip_suffix(MID_SUFFIX).map(EntityUid::parse_curve) {
            Some(Ok(curve)) => Ok(Self::Mid(curve)),
            Some(Err(_)) => Err(IdError::new("entity", text, "c<number>:mid")),
            None if text.contains(':') => text.parse().map(Self::Tip),
            None => text.parse(),
        }
    }
}

/// What a midpoint's id adds to its curve's: `c4:mid` (mitcad#3356).
const MID_SUFFIX: &str = ":mid";

impl fmt::Display for Ref {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Point(uid) => write!(f, "p{}", uid.0),
            Self::Curve(uid) => write!(f, "c{}", uid.0),
            Self::Mid(uid) => write!(f, "c{}{MID_SUFFIX}", uid.0),
            Self::Tip(h) => h.fmt(f),
        }
    }
}

impl std::str::FromStr for Ref {
    type Err = IdError;

    fn from_str(text: &str) -> Result<Self, IdError> {
        if let Some(n) = parse_number(text, "p") {
            Ok(Self::Point(EntityUid(n)))
        } else if let Some(n) = parse_number(text, "c") {
            Ok(Self::Curve(EntityUid(n)))
        } else {
            Err(IdError::new("entity", text, "p<number> or c<number>"))
        }
    }
}

mitcad_model_base::internal::ids::string_serde!(Ref, "an entity like \"p3\" or \"c4\"");

/// A constraint's point slot (mitcad#3356): a point `"p3"`, the midpoint
/// of a line or an arc `"c4:mid"`, or a handle's tip `"c4:p3:after"`
/// (mitcad#6707).
#[doc(hidden)]
pub mod point_ref_serde {
    use super::Ref;
    use crate::ids::IdError;

    pub fn serialize<S: serde::Serializer>(r: &Ref, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(r)
    }

    pub fn parse(text: &str) -> Result<Ref, IdError> {
        match Ref::parse_with_mid(text) {
            Ok(r) if r.is_position() => Ok(r),
            _ => Err(IdError::new(
                "point",
                text,
                "p<number>, c<number>:mid or a handle",
            )),
        }
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Ref, D::Error> {
        let text: String = serde::Deserialize::deserialize(d)?;
        parse(&text).map_err(serde::de::Error::custom)
    }
}

/// A constraint's slot for a point or a curve that also takes the midpoint
/// of a line or an arc (mitcad#3356) or a handle's tip (mitcad#6707):
/// `"p3"`, `"c4"`, `"c4:mid"` or `"c4:p3:after"`.
#[doc(hidden)]
pub mod entity_ref_serde {
    use super::Ref;

    pub fn serialize<S: serde::Serializer>(r: &Ref, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(r)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Ref, D::Error> {
        let text: String = serde::Deserialize::deserialize(d)?;
        Ref::parse_with_mid(&text).map_err(serde::de::Error::custom)
    }
}

/// Point ids in files and commands: `"p3"`.
#[doc(hidden)]
pub mod point_serde {
    use crate::ids::{EntityUid, IdError};
    use mitcad_model_base::internal::ids::parse_number;

    pub fn serialize<S: serde::Serializer>(id: &EntityUid, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("p{}", id.0))
    }

    pub fn parse(text: &str) -> Result<EntityUid, IdError> {
        parse_number(text, "p")
            .map(EntityUid)
            .ok_or_else(|| IdError::new("point", text, "p<number>"))
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<EntityUid, D::Error> {
        let text: String = serde::Deserialize::deserialize(d)?;
        parse(&text).map_err(serde::de::Error::custom)
    }
}

/// Lists of point ids: `["p3", "p4"]`.
pub(crate) mod points_serde {
    use serde::Deserialize;

    use crate::ids::EntityUid;

    pub fn serialize<S: serde::Serializer>(ids: &[EntityUid], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(ids.iter().map(|id| format!("p{}", id.0)))
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<EntityUid>, D::Error> {
        let names = Vec::<String>::deserialize(d)?;
        names
            .iter()
            .map(|n| super::point_serde::parse(n).map_err(serde::de::Error::custom))
            .collect()
    }
}

/// Lists of entity ids: `["c3", "p4"]`.
pub(crate) mod uids_serde {
    use serde::Deserialize;

    use super::Ref;
    use crate::ids::EntityUid;

    pub fn serialize<S: serde::Serializer>(ids: &[Ref], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(ids.iter().map(ToString::to_string))
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Ref>, D::Error> {
        let names = Vec::<String>::deserialize(d)?;
        names
            .iter()
            .map(|n| n.parse().map_err(serde::de::Error::custom))
            .collect()
    }

    #[allow(dead_code)]
    pub fn uids(refs: &[Ref]) -> Vec<EntityUid> {
        refs.iter().map(|r| r.uid()).collect()
    }
}

use mitcad_model_base::internal::ids::curve_serde;

/// Lists of curve ids: `["c3", "c4"]`.
#[doc(hidden)]
pub mod curves_serde {
    use serde::Deserialize;

    use crate::ids::EntityUid;

    pub fn serialize<S: serde::Serializer>(ids: &[EntityUid], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(ids.iter().map(|id| format!("c{}", id.0)))
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<EntityUid>, D::Error> {
        Vec::<String>::deserialize(d)?
            .iter()
            .map(|n| EntityUid::parse_curve(n).map_err(serde::de::Error::custom))
            .collect()
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// The geometry of an entity. Positions are the last solved ones.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum EntityKind {
    Point {
        at: [f64; 2],
    },
    Line {
        #[serde(with = "point_serde")]
        start: EntityUid,
        #[serde(with = "point_serde")]
        end: EntityUid,
        /// A centre line: in profiles (unlike construction lines), the
        /// default axis of a revolve.
        #[serde(default, skip_serializing_if = "is_false")]
        centerline: bool,
    },
    Circle {
        #[serde(with = "point_serde")]
        center: EntityUid,
        radius: f64,
        /// Where the circle starts, counter-clockwise from the sketch x
        /// axis (radians): the seam of the cylinder it makes, and where a
        /// text along it starts. Zero unless an import set it (a circle
        /// drawn here starts on the x axis).
        #[serde(default, rename = "start_angle", skip_serializing_if = "is_zero")]
        start: f64,
    },
    /// Counter-clockwise from `start` to `end` around `center`.
    Arc {
        #[serde(with = "point_serde")]
        center: EntityUid,
        #[serde(with = "point_serde")]
        start: EntityUid,
        #[serde(with = "point_serde")]
        end: EntityUid,
    },
    /// `major` is the end point of the major axis.
    Ellipse {
        #[serde(with = "point_serde")]
        center: EntityUid,
        #[serde(with = "point_serde")]
        major: EntityUid,
        minor_radius: f64,
    },
    /// Counter-clockwise in the ellipse parameter from `start` to `end`.
    EllipticalArc {
        #[serde(with = "point_serde")]
        center: EntityUid,
        #[serde(with = "point_serde")]
        major: EntityUid,
        minor_radius: f64,
        #[serde(with = "point_serde")]
        start: EntityUid,
        #[serde(with = "point_serde")]
        end: EntityUid,
    },
    /// A B-spline by its control points. Empty `weights` is non-rational,
    /// empty `knots` a clamped uniform knot vector on [0, 1].
    Spline {
        degree: u32,
        #[serde(with = "points_serde")]
        control: Vec<EntityUid>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        weights: Vec<f64>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        knots: Vec<f64>,
    },
    /// A cubic spline through fit points (chord-length parameters).
    /// `closed` (mitcad#783): it runs on from the last point back to the
    /// first (listed once, at least three) and is smooth (C2) through it:
    /// one closed curve without ends, like a circle.
    ///
    /// `tangents` (mitcad#2627): the fit points with a tangent of their
    /// own (a Bezier-style handle), each listed once; the others' tangents
    /// are automatic. None in older designs, whose splines keep their shape.
    FittedSpline {
        #[serde(with = "points_serde")]
        points: Vec<EntityUid>,
        #[serde(default, skip_serializing_if = "is_false")]
        closed: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        tangents: Vec<spline_tangents::FitTangent>,
    },
    /// A conic (mitcad#2236) from `start` to `end`, its end tangents
    /// meeting at the shoulder `apex`, shaped by `rho` (0 < rho < 1: 0.5 a
    /// parabola, less an ellipse, more a hyperbola). Exactly the rational
    /// quadratic Bezier with control points `start`, `apex`, `end` and
    /// weights 1, `rho / (1 - rho)`, 1 ([`conic`]). `rho` is the last
    /// value: a sketch whose conic follows a parameter
    /// ([`def::SketchDef::conic_rhos`]) sets it from there.
    Conic {
        #[serde(with = "point_serde")]
        start: EntityUid,
        #[serde(with = "point_serde")]
        end: EntityUid,
        #[serde(with = "point_serde")]
        apex: EntityUid,
        rho: f64,
    },
}

impl EntityKind {
    pub fn is_point(&self) -> bool {
        matches!(self, Self::Point { .. })
    }

    /// The type name in files and commands.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Point { .. } => "point",
            Self::Line { .. } => "line",
            Self::Circle { .. } => "circle",
            Self::Arc { .. } => "arc",
            Self::Ellipse { .. } => "ellipse",
            Self::EllipticalArc { .. } => "elliptical_arc",
            Self::Spline { .. } => "spline",
            Self::FittedSpline { .. } => "fitted_spline",
            Self::Conic { .. } => "conic",
        }
    }

    /// The points a curve refers to: line `[start, end]`, circle
    /// `[center]`, arc `[center, start, end]`, ellipse `[center, major]`,
    /// elliptical arc `[center, major, start, end]`, splines their control
    /// or fit points, a conic `[start, apex, end]` (its control points).
    pub fn points(&self) -> Vec<EntityUid> {
        match self {
            Self::Point { .. } => Vec::new(),
            Self::Line { start, end, .. } => vec![*start, *end],
            Self::Circle { center, .. } => vec![*center],
            Self::Arc { center, start, end } => vec![*center, *start, *end],
            Self::Ellipse { center, major, .. } => vec![*center, *major],
            Self::EllipticalArc {
                center,
                major,
                start,
                end,
                ..
            } => vec![*center, *major, *start, *end],
            Self::Spline { control, .. } => control.clone(),
            Self::FittedSpline { points, .. } => points.clone(),
            Self::Conic {
                start, end, apex, ..
            } => vec![*start, *apex, *end],
        }
    }

    /// The start and end points of an open curve (a closed fitted spline
    /// has none).
    pub fn ends(&self) -> Option<(EntityUid, EntityUid)> {
        match self {
            Self::Line { start, end, .. }
            | Self::Arc { start, end, .. }
            | Self::EllipticalArc { start, end, .. }
            | Self::Conic { start, end, .. } => Some((*start, *end)),
            Self::Spline { control: p, .. }
            | Self::FittedSpline {
                points: p,
                closed: false,
                ..
            } => Some((*p.first()?, *p.last()?)),
            _ => None,
        }
    }

    /// Replaces a point reference.
    pub fn replace_point(&mut self, old: EntityUid, new: EntityUid) {
        let swap = |p: &mut EntityUid| {
            if *p == old {
                *p = new;
            }
        };
        match self {
            Self::Point { .. } => {}
            Self::Line { start, end, .. } => {
                swap(start);
                swap(end);
            }
            Self::Circle { center, .. } => swap(center),
            Self::Arc { center, start, end } => {
                swap(center);
                swap(start);
                swap(end);
            }
            Self::Ellipse { center, major, .. } => {
                swap(center);
                swap(major);
            }
            Self::EllipticalArc {
                center,
                major,
                start,
                end,
                ..
            } => {
                swap(center);
                swap(major);
                swap(start);
                swap(end);
            }
            Self::Spline {
                control: points, ..
            } => {
                points.iter_mut().for_each(swap);
            }
            // A fit point's own tangent goes with it (mitcad#2627).
            Self::FittedSpline {
                points, tangents, ..
            } => {
                points.iter_mut().for_each(swap);
                for t in tangents.iter_mut() {
                    swap(&mut t.point);
                }
            }
            Self::Conic {
                start, end, apex, ..
            } => {
                swap(start);
                swap(end);
                swap(apex);
            }
        }
    }
}

/// One of the sketch's own axes (mitcad#500): `"x"` or `"y"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SketchAxis {
    X,
    Y,
}

impl SketchAxis {
    /// The axis's unit direction in the sketch plane.
    pub fn direction(self) -> [f64; 2] {
        match self {
            Self::X => [1.0, 0.0],
            Self::Y => [0.0, 1.0],
        }
    }
}

/// A sketch entity.
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    pub id: EntityUid,
    pub kind: EntityKind,
    /// Left out of profile regions.
    pub construction: bool,
    /// Not moved by the solver.
    pub fixed: bool,
    /// Projected or included model geometry.
    pub reference: bool,
    /// The sketch's own x or y axis (mitcad#500): the fixed construction
    /// line along it that constraints and dimensions refer to, and that
    /// line's far end point (see [`axes`]). The app draws the axis across
    /// the view instead of the line.
    pub axis: Option<SketchAxis>,
}

impl Entity {
    pub fn new(id: EntityUid, kind: EntityKind) -> Self {
        Self {
            id,
            kind,
            construction: false,
            fixed: false,
            reference: false,
            axis: None,
        }
    }

    pub fn point(id: EntityUid, at: [f64; 2]) -> Self {
        Self::new(id, EntityKind::Point { at })
    }

    pub fn is_point(&self) -> bool {
        self.kind.is_point()
    }

    /// The entity as a reference: `p<n>` or `c<n>`.
    pub fn as_ref(&self) -> Ref {
        if self.is_point() {
            Ref::Point(self.id)
        } else {
            Ref::Curve(self.id)
        }
    }
}

/// The file and command form: `{"id": "c3", "type": "line", "start": "p1",
/// "end": "p2", "construction": true}`.
#[derive(Serialize)]
struct EntityOut<'a> {
    id: Ref,
    #[serde(flatten)]
    kind: &'a EntityKind,
    #[serde(skip_serializing_if = "is_false")]
    construction: bool,
    #[serde(skip_serializing_if = "is_false")]
    fixed: bool,
    #[serde(skip_serializing_if = "is_false")]
    reference: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    axis: Option<SketchAxis>,
}

impl Serialize for Entity {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        EntityOut {
            id: self.as_ref(),
            kind: &self.kind,
            construction: self.construction,
            fixed: self.fixed,
            reference: self.reference,
            axis: self.axis,
        }
        .serialize(serializer)
    }
}

/// Takes the common fields out of an object; the rest is the item's kind.
fn take_field(map: &mut Map<String, Value>, field: &str) -> Option<Value> {
    map.remove(field)
}

fn take_flag<E: serde::de::Error>(map: &mut Map<String, Value>, field: &str) -> Result<bool, E> {
    match take_field(map, field) {
        None => Ok(false),
        Some(Value::Bool(b)) => Ok(b),
        Some(_) => Err(E::custom(format!("\"{field}\" must be true or false"))),
    }
}

impl<'de> Deserialize<'de> for Entity {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut map = Map::deserialize(deserializer)?;
        let id: Ref = match take_field(&mut map, "id") {
            Some(Value::String(text)) => text.parse().map_err(D::Error::custom)?,
            Some(_) => return Err(D::Error::custom("\"id\" must be a string")),
            None => return Err(D::Error::missing_field("id")),
        };
        let construction = take_flag(&mut map, "construction")?;
        let fixed = take_flag(&mut map, "fixed")?;
        let reference = take_flag(&mut map, "reference")?;
        let axis: Option<SketchAxis> = match take_field(&mut map, "axis") {
            None => None,
            Some(value) => Some(
                serde_json::from_value::<SketchAxis>(value)
                    .map_err(|_| D::Error::custom("\"axis\" must be \"x\" or \"y\""))?,
            ),
        };
        let kind: EntityKind =
            serde_json::from_value(Value::Object(map)).map_err(D::Error::custom)?;
        if id.is_point() != kind.is_point() {
            // A whole message for each, the entity's kind no value
            // (mitcad#5071).
            let n = id.uid().0;
            return Err(D::Error::custom(if kind.is_point() {
                format!("{id} names a point: its id is p{n}")
            } else {
                format!("{id} names a curve: its id is c{n}")
            }));
        }
        Ok(Self {
            id: id.uid(),
            kind,
            construction,
            fixed,
            reference,
            axis,
        })
    }
}

/// A geometric constraint (`GeometricConstraints` in .f3d designs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConstraintKind {
    /// A point at another point, or on a curve (the infinite line, the full
    /// circle or ellipse of an arc, or the spline). Either point may be the
    /// midpoint of a line or an arc (`c4:mid`, mitcad#3356).
    Coincident {
        #[serde(with = "point_ref_serde")]
        point: Ref,
        #[serde(with = "entity_ref_serde")]
        entity: Ref,
    },
    Horizontal {
        #[serde(with = "curve_serde")]
        line: EntityUid,
    },
    Vertical {
        #[serde(with = "curve_serde")]
        line: EntityUid,
    },
    /// Two points level; either may be the midpoint of a line or an arc
    /// (mitcad#3356).
    HorizontalPoints {
        #[serde(with = "point_ref_serde")]
        a: Ref,
        #[serde(with = "point_ref_serde")]
        b: Ref,
    },
    /// Two points plumb; either may be a midpoint (mitcad#3356).
    VerticalPoints {
        #[serde(with = "point_ref_serde")]
        a: Ref,
        #[serde(with = "point_ref_serde")]
        b: Ref,
    },
    Parallel {
        #[serde(with = "curve_serde")]
        a: EntityUid,
        #[serde(with = "curve_serde")]
        b: EntityUid,
    },
    /// `at` (mitcad#3946): with a spline or a curve a derived offset
    /// computes, the parameter on that curve of the place where it was
    /// picked. Where the line and the curve share no point (an end, a fit
    /// point, a point held on both), the right angle is kept where the line
    /// crosses the curve nearest the curve's point at `at`, or at that point
    /// when the line crosses the curve nowhere. Without it (older designs
    /// and a pick from the selection) where the curve comes nearest to
    /// crossing the line at right angles (mitcad#3902). Ignored for other
    /// curves.
    Perpendicular {
        #[serde(with = "curve_serde")]
        a: EntityUid,
        #[serde(with = "curve_serde")]
        b: EntityUid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<f64>,
    },
    Collinear {
        #[serde(with = "curve_serde")]
        a: EntityUid,
        #[serde(with = "curve_serde")]
        b: EntityUid,
    },
    /// `at` (mitcad#783): the point it applies at, an end of the curves
    /// (each curve's end there, else its nearer end), so that a curve can
    /// be tangent at both ends; `a` and `b` are then the same spline when
    /// both its ends are at `at` (smooth where it closes). Without it (all
    /// older designs) at the point the curves share, or the nearest ends.
    Tangent {
        #[serde(with = "curve_serde")]
        a: EntityUid,
        #[serde(with = "curve_serde")]
        b: EntityUid,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "point_opt_serde"
        )]
        at: Option<EntityUid>,
    },
    /// Curvature continuity (G2) where a spline joins another curve; `at`
    /// as a tangent's.
    Smooth {
        #[serde(with = "curve_serde")]
        a: EntityUid,
        #[serde(with = "curve_serde")]
        b: EntityUid,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "point_opt_serde"
        )]
        at: Option<EntityUid>,
    },
    /// Equal length (lines), radius (circles, arcs) or minor radius
    /// (ellipses and elliptical arcs).
    Equal {
        #[serde(with = "curve_serde")]
        a: EntityUid,
        #[serde(with = "curve_serde")]
        b: EntityUid,
    },
    Concentric {
        #[serde(with = "curve_serde")]
        a: EntityUid,
        #[serde(with = "curve_serde")]
        b: EntityUid,
    },
    Midpoint {
        #[serde(with = "point_serde")]
        point: EntityUid,
        #[serde(with = "curve_serde")]
        curve: EntityUid,
    },
    /// Two points, or two curves of one type, mirrored about a line.
    /// `radii` (two circles or arcs; default true): their radii are made
    /// equal too. False when other constraints or dimensions already fix
    /// both radii (mitcad#865): `sketch.add_constraint` then mirrors only
    /// the positions (the centres, an arc's end directions), so that it
    /// does not over-constrain the sketch. A point may be the midpoint of a
    /// line or an arc (mitcad#3356).
    ///
    /// `axis` a point (`p3`, or a midpoint `c4:mid`) instead of a line
    /// (mitcad#3394): symmetric about that centre, half a turn apart, the
    /// centre the middle of the two points (of each pair of the curves'
    /// defining points: a line's ends as they are nearest, an arc's start
    /// with the other's start).
    ///
    /// `centres` (two arcs about a line; default true): false leaves the
    /// arcs' centres to other constraints (mitcad#3491): the end of `a` and
    /// the start of `b` mirrored, and the end of `b` in the mirrored
    /// direction of `a`'s start, as the whole Symmetry holds them. Mirror
    /// writes it for a copied arc whose centre the copy of another arc
    /// holds already (an offset's arc shares its source's centre).
    Symmetric {
        #[serde(with = "entity_ref_serde")]
        a: Ref,
        #[serde(with = "entity_ref_serde")]
        b: Ref,
        #[serde(with = "entity_ref_serde")]
        axis: Ref,
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        radii: bool,
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        centres: bool,
    },
    /// Equal spacing (mitcad#221): the successive intervals between the
    /// anchors, in their stored order, are equal, measured as `mode` says.
    /// An anchor is a point, the centre of a circle or an arc, or the
    /// midpoint of a line (`p3`, `c4`); at least three. `direction` is the
    /// line an `along` spacing measures along. The common spacing is free
    /// unless a `spacing` dimension drives it.
    EqualSpacing {
        anchors: Vec<Ref>,
        mode: SpacingMode,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "curve_opt_serde"
        )]
        direction: Option<EntityUid>,
    },
    // Tangent handles of fit point splines (mitcad#3619): each handle is
    // the line from its fit point to its tip.
    /// A handle level.
    HandleHorizontal { handle: spline_handles::HandleRef },
    /// A handle plumb.
    HandleVertical { handle: spline_handles::HandleRef },
    /// A handle along a line (or a sketch axis) or another handle.
    HandleParallel {
        handle: spline_handles::HandleRef,
        to: spline_handles::HandleTo,
    },
    /// A handle at right angles to a line or another handle.
    HandlePerpendicular {
        handle: spline_handles::HandleRef,
        to: spline_handles::HandleTo,
    },
    /// A handle as long as another handle (not the two sides of one fit
    /// point, which share its tangent) or as a line (mitcad#6707).
    HandleEqual {
        a: spline_handles::HandleRef,
        b: spline_handles::HandleTo,
    },
    // Control polygon segments of control point splines (mitcad#4706):
    // each segment is the line between two consecutive control points.
    /// A segment level.
    SegmentHorizontal {
        segment: polygon_segments::SegmentRef,
    },
    /// A segment plumb.
    SegmentVertical {
        segment: polygon_segments::SegmentRef,
    },
    /// A segment along a line (or a sketch axis) or another segment.
    SegmentParallel {
        segment: polygon_segments::SegmentRef,
        to: polygon_segments::SegmentTo,
    },
    /// A segment at right angles to a line or another segment.
    SegmentPerpendicular {
        segment: polygon_segments::SegmentRef,
        to: polygon_segments::SegmentTo,
    },
    /// A segment as long as a line or another segment.
    SegmentEqual {
        segment: polygon_segments::SegmentRef,
        to: polygon_segments::SegmentTo,
    },
    /// A point on a segment (mitcad#6573), as a point on a line: on the
    /// infinite line through its two control points. The point may be the
    /// midpoint of a line or an arc.
    SegmentCoincident {
        #[serde(with = "point_ref_serde")]
        point: Ref,
        segment: polygon_segments::SegmentRef,
    },
    /// A point at the middle of a segment (mitcad#6573).
    SegmentMidpoint {
        #[serde(with = "point_serde")]
        point: EntityUid,
        segment: polygon_segments::SegmentRef,
    },
    /// A segment on one line with a line (or a sketch axis) or another
    /// segment (mitcad#6573).
    SegmentCollinear {
        segment: polygon_segments::SegmentRef,
        to: polygon_segments::SegmentTo,
    },
    // Tangent handles with other geometry (mitcad#6707).
    /// A handle on one line with a line (or a sketch axis) or another
    /// handle.
    HandleCollinear {
        handle: spline_handles::HandleRef,
        to: spline_handles::HandleTo,
    },
    /// A handle's line tangent to a circle or an arc.
    HandleTangent {
        handle: spline_handles::HandleRef,
        #[serde(with = "curve_serde")]
        curve: EntityUid,
    },
}

/// What the intervals of an equal spacing measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpacingMode {
    /// Successive x intervals.
    Horizontal,
    /// Successive y intervals.
    Vertical,
    /// Successive intervals projected on the direction of a line.
    Along,
    /// The distances between successive anchors.
    PointToPoint,
}

impl SpacingMode {
    /// Whether the intervals are measured along a direction (signed),
    /// not as distances.
    pub fn directional(self) -> bool {
        self != Self::PointToPoint
    }
}

/// An optional curve id: `"c4"`.
#[doc(hidden)]
pub mod curve_opt_serde {
    use crate::ids::EntityUid;

    pub fn serialize<S: serde::Serializer>(
        id: &Option<EntityUid>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        match id {
            Some(id) => s.serialize_str(&id.curve_name()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Option<EntityUid>, D::Error> {
        let text: Option<String> = serde::Deserialize::deserialize(d)?;
        text.map(|t| EntityUid::parse_curve(&t).map_err(serde::de::Error::custom))
            .transpose()
    }
}

/// An optional point id: `"p3"` (a tangent's point, mitcad#783).
pub(crate) mod point_opt_serde {
    use super::point_serde;

    use crate::ids::EntityUid;

    pub fn serialize<S: serde::Serializer>(
        id: &Option<EntityUid>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        match id {
            Some(id) => point_serde::serialize(id, s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Option<EntityUid>, D::Error> {
        let text: Option<String> = serde::Deserialize::deserialize(d)?;
        text.map(|t| point_serde::parse(&t).map_err(serde::de::Error::custom))
            .transpose()
    }
}

impl ConstraintKind {
    /// A tangent where the curves meet, without a point of its own.
    pub fn tangent(a: EntityUid, b: EntityUid) -> Self {
        Self::Tangent { a, b, at: None }
    }

    /// A Perpendicular without a picked place (mitcad#3946).
    pub fn perpendicular(a: EntityUid, b: EntityUid) -> Self {
        Self::Perpendicular { a, b, at: None }
    }

    /// A point at another point or on a curve.
    pub fn coincident(point: EntityUid, entity: Ref) -> Self {
        Self::Coincident {
            point: Ref::Point(point),
            entity,
        }
    }

    /// Two points level.
    pub fn horizontal_points(a: EntityUid, b: EntityUid) -> Self {
        Self::HorizontalPoints {
            a: Ref::Point(a),
            b: Ref::Point(b),
        }
    }

    /// Two points plumb.
    pub fn vertical_points(a: EntityUid, b: EntityUid) -> Self {
        Self::VerticalPoints {
            a: Ref::Point(a),
            b: Ref::Point(b),
        }
    }

    /// Whether it names the midpoint of a curve (mitcad#3356).
    pub fn names_mid(&self) -> bool {
        self.refs().iter().any(|r| r.is_mid())
    }

    /// Whether it holds something at the middle of `curve`: a Midpoint
    /// constraint on it, or a constraint that names its midpoint
    /// (mitcad#3356). A change of the curve's extent moves that middle.
    pub fn holds_middle_of(&self, curve: EntityUid) -> bool {
        match self {
            Self::Midpoint { curve: m, .. } => *m == curve,
            _ => self.refs().contains(&Ref::Mid(curve)),
        }
    }

    /// The entities it refers to: of a handle, or a handle's tip as a point
    /// (mitcad#6707), its spline and its fit point.
    pub fn refs(&self) -> Vec<Ref> {
        self.operands()
            .into_iter()
            .flat_map(Ref::entities)
            .collect()
    }

    /// [`ConstraintKind::refs`] with a handle's tip in a point slot as
    /// itself ([`Ref::Tip`], mitcad#6707).
    pub(crate) fn operands(&self) -> Vec<Ref> {
        use ConstraintKind::*;
        let p = Ref::Point;
        let c = Ref::Curve;
        match self {
            Coincident { point, entity } => vec![*point, *entity],
            Horizontal { line } | Vertical { line } => vec![c(*line)],
            HorizontalPoints { a, b } | VerticalPoints { a, b } => vec![*a, *b],
            Parallel { a, b }
            | Perpendicular { a, b, .. }
            | Collinear { a, b }
            | Equal { a, b }
            | Concentric { a, b } => vec![c(*a), c(*b)],
            // A spline smooth where it closes names it once (mitcad#783).
            Tangent { a, b, at } | Smooth { a, b, at } => {
                let mut refs = vec![c(*a)];
                if a != b {
                    refs.push(c(*b));
                }
                refs.extend(at.map(p));
                refs
            }
            Midpoint { point, curve } => vec![p(*point), c(*curve)],
            Symmetric { a, b, axis, .. } => vec![*a, *b, *axis],
            EqualSpacing {
                anchors, direction, ..
            } => anchors
                .iter()
                .copied()
                .chain(direction.map(Ref::Curve))
                .collect(),
            // A handle names its spline and its fit point (mitcad#3619).
            HandleHorizontal { handle } | HandleVertical { handle } => handle_refs(*handle),
            HandleParallel { handle, to }
            | HandlePerpendicular { handle, to }
            | HandleCollinear { handle, to }
            | HandleEqual { a: handle, b: to } => {
                let mut refs = handle_refs(*handle);
                refs.extend(handle_to_refs(*to));
                refs
            }
            HandleTangent { handle, curve } => {
                let mut refs = handle_refs(*handle);
                refs.push(c(*curve));
                refs
            }
            // A segment names its spline and its two points (mitcad#4706).
            SegmentHorizontal { segment } | SegmentVertical { segment } => segment_refs(*segment),
            SegmentParallel { segment, to }
            | SegmentPerpendicular { segment, to }
            | SegmentEqual { segment, to }
            | SegmentCollinear { segment, to } => {
                let mut refs = segment_refs(*segment);
                refs.extend(segment_to_refs(*to));
                refs
            }
            // The point first (mitcad#6573).
            SegmentCoincident { point, segment } => {
                let mut refs = vec![*point];
                refs.extend(segment_refs(*segment));
                refs
            }
            SegmentMidpoint { point, segment } => {
                let mut refs = vec![p(*point)];
                refs.extend(segment_refs(*segment));
                refs
            }
        }
    }

    /// Whether it names one item twice, so that it says nothing: what a
    /// merge or a removed duplicate can leave. Two segments of one spline
    /// both name the spline, and next to each other the control point
    /// between them, and are still two (mitcad#6573); so are the tangent
    /// handles of two fit points of one spline, or of two splines that
    /// share a fit point (mitcad#6584). A handle's tip in a point slot counts
    /// as its handle (mitcad#6707).
    pub(crate) fn names_twice(&self) -> bool {
        let handles = self.handles();
        if !handles.is_empty() {
            let coincident = matches!(self, Self::Coincident { .. });
            return spline_handles::names_twice(&self.operands(), &handles, coincident);
        }
        polygon_segments::names_twice(&self.refs(), &self.segments(), &handles)
    }

    /// The control polygon segments it names (mitcad#4706).
    pub fn segments(&self) -> Vec<polygon_segments::SegmentRef> {
        use ConstraintKind::*;
        match self {
            SegmentHorizontal { segment }
            | SegmentVertical { segment }
            | SegmentCoincident { segment, .. }
            | SegmentMidpoint { segment, .. } => vec![*segment],
            SegmentParallel { segment, to }
            | SegmentPerpendicular { segment, to }
            | SegmentEqual { segment, to }
            | SegmentCollinear { segment, to } => {
                std::iter::once(*segment).chain(to.segment()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The handles it names (mitcad#3619), also those whose tip it names as
    /// a point (mitcad#6707).
    pub fn handles(&self) -> Vec<spline_handles::HandleRef> {
        use ConstraintKind::*;
        match self {
            HandleHorizontal { handle }
            | HandleVertical { handle }
            | HandleTangent { handle, .. } => vec![*handle],
            HandleParallel { handle, to }
            | HandlePerpendicular { handle, to }
            | HandleCollinear { handle, to }
            | HandleEqual { a: handle, b: to } => {
                std::iter::once(*handle).chain(to.handle()).collect()
            }
            _ => self.tips(),
        }
    }

    /// The handles whose tip it names as a point (mitcad#6707).
    pub fn tips(&self) -> Vec<spline_handles::HandleRef> {
        self.operands().into_iter().filter_map(Ref::tip).collect()
    }

    /// The handles it takes as a line, for which the solve puts a line in
    /// their place (mitcad#6707): Collinear and Tangent.
    pub(crate) fn handle_lines(&self) -> Vec<spline_handles::HandleRef> {
        match self {
            Self::HandleCollinear { .. } | Self::HandleTangent { .. } => self.handles(),
            _ => Vec::new(),
        }
    }

    pub fn type_name(&self) -> String {
        serde_json::to_value(self).expect("serializes")["type"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constraint {
    pub id: ConstraintUid,
    pub kind: ConstraintKind,
    /// Whether the solver applies it (mitcad#721): an inactive constraint
    /// is kept and shown, but constrains nothing until it is activated.
    pub active: bool,
    /// Why it is inactive, when something says (an import: "not met in the
    /// imported file"); None for an active one.
    pub inactive_reason: Option<String>,
}

impl Constraint {
    /// An active constraint.
    pub fn new(id: ConstraintUid, kind: ConstraintKind) -> Self {
        Self {
            id,
            kind,
            active: true,
            inactive_reason: None,
        }
    }
}

#[derive(Serialize)]
struct ConstraintOut<'a> {
    id: ConstraintUid,
    #[serde(flatten)]
    kind: &'a ConstraintKind,
    #[serde(skip_serializing_if = "is_true")]
    active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    inactive_reason: Option<&'a str>,
}

impl Serialize for Constraint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        ConstraintOut {
            id: self.id,
            kind: &self.kind,
            active: self.active,
            inactive_reason: inactive_reason(self.active, &self.inactive_reason),
        }
        .serialize(serializer)
    }
}

fn take_id<E: serde::de::Error>(map: &mut Map<String, Value>) -> Result<ConstraintUid, E> {
    match take_field(map, "id") {
        Some(Value::String(text)) => text.parse().map_err(E::custom),
        Some(_) => Err(E::custom("\"id\" must be a string")),
        None => Err(E::missing_field("id")),
    }
}

/// The `active` flag and the `inactive_reason` of a constraint or dimension
/// (mitcad#721): active unless `"active": false`; a reason only goes with
/// an inactive one.
fn take_active<E: serde::de::Error>(
    map: &mut Map<String, Value>,
) -> Result<(bool, Option<String>), E> {
    let active = match take_field(map, "active") {
        None => true,
        Some(Value::Bool(b)) => b,
        Some(_) => return Err(E::custom("\"active\" must be true or false")),
    };
    let reason = match take_field(map, "inactive_reason") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text),
        Some(_) => return Err(E::custom("\"inactive_reason\" must be a string")),
    };
    Ok((active, reason.filter(|r| !active && !r.is_empty())))
}

/// The reason written with an item: only an inactive one's.
fn inactive_reason(active: bool, reason: &Option<String>) -> Option<&str> {
    reason.as_deref().filter(|_| !active)
}

impl<'de> Deserialize<'de> for Constraint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut map = Map::deserialize(deserializer)?;
        let id = take_id(&mut map)?;
        let (active, inactive_reason) = take_active(&mut map)?;
        let kind = serde_json::from_value(Value::Object(map)).map_err(D::Error::custom)?;
        Ok(Self {
            id,
            kind,
            active,
            inactive_reason,
        })
    }
}

/// What a dimension measures (`SketchDimensions` in .f3d designs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum DimensionKind {
    /// Distance between two points (an aligned distance). Either may be
    /// the midpoint of a line or an arc (`c4:mid`, mitcad#4587), as in the
    /// other distances between points below.
    Distance {
        #[serde(with = "point_ref_serde")]
        a: Ref,
        #[serde(with = "point_ref_serde")]
        b: Ref,
    },
    /// The offset `b.x - a.x` between two points in sketch axes, or
    /// `a.x - b.x` when `reversed` (mitcad#5804): the side `b` is on is
    /// stored, so that a value (an expression such as `r * cos(a)`) that
    /// turns negative puts `b` on the other side of `a`, and none is
    /// refused for its sign. `signed` says the direction is stored: every
    /// dimension the model makes or settles has it, and files write it.
    /// Without it (designs saved before mitcad#5804, imports, a command
    /// that does not give it) the side is read once from the stored
    /// positions ([`SketchDef::settle_directions`]); until then the solver
    /// holds the size on the side `b` is (the unsigned dimension of
    /// earlier versions).
    HorizontalDistance {
        #[serde(with = "point_ref_serde")]
        a: Ref,
        #[serde(with = "point_ref_serde")]
        b: Ref,
        #[serde(default, skip_serializing_if = "is_false")]
        signed: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        reversed: bool,
    },
    /// The offset `b.y - a.y` (`a.y - b.y` when `reversed`), as
    /// [`DimensionKind::HorizontalDistance`].
    VerticalDistance {
        #[serde(with = "point_ref_serde")]
        a: Ref,
        #[serde(with = "point_ref_serde")]
        b: Ref,
        #[serde(default, skip_serializing_if = "is_false")]
        signed: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        reversed: bool,
    },
    /// Distance of a point (or the midpoint of a line or an arc,
    /// mitcad#4587) from a line (its infinite extension).
    PointLineDistance {
        #[serde(with = "point_ref_serde")]
        point: Ref,
        #[serde(with = "curve_serde")]
        line: EntityUid,
    },
    /// Distance between parallel lines (an offset dimension).
    LineDistance {
        #[serde(with = "curve_serde")]
        a: EntityUid,
        #[serde(with = "curve_serde")]
        b: EntityUid,
    },
    Length {
        #[serde(with = "curve_serde")]
        line: EntityUid,
    },
    /// The gap between a circle or arc and a line it does not cross: the
    /// distance of its centre from the line (its infinite extension) minus
    /// its radius; with `side` far (mitcad#2451), to the circle's far side:
    /// that distance plus the radius; with `side` inside (mitcad#3901), for
    /// a line that cuts the circle: the radius minus that distance, the
    /// depth of the circle's near side across the line from its centre.
    TangentDistance {
        #[serde(with = "curve_serde")]
        circle: EntityUid,
        #[serde(with = "curve_serde")]
        line: EntityUid,
        #[serde(default, skip_serializing_if = "TangentSide::is_outside")]
        side: TangentSide,
        /// With `side` inside on a full circle (mitcad#3971): the side of
        /// the line its cap is on, kept when a depth past the radius takes
        /// the centre across the line too. Written when the dimension is
        /// placed or its value is set; None for an arc (its middle tells)
        /// and in a sketch stored without it (the cap away from the
        /// centre, as before).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cap: Option<LineSide>,
    },
    /// The gap between two concentric circles or arcs (mitcad#445): the
    /// difference of their radii, on the side `b` is when it is added.
    ConcentricDistance {
        #[serde(with = "curve_serde")]
        a: EntityUid,
        #[serde(with = "curve_serde")]
        b: EntityUid,
    },
    /// Angle between two lines, 0 to 180 degrees (mitcad#296): between the
    /// rays `±(a's end - start)` and `±(b's end - start)`, reversed where
    /// `reverse_a` or `reverse_b` is true, which bound the sector of the
    /// four the lines' extensions make that it measures. With neither
    /// given (sketches from before), the angle between the directions or
    /// its supplement, whichever is closer to the value where the lines are
    /// when the sketch is solved; see [`DimensionKind::angle_side`].
    Angle {
        #[serde(with = "curve_serde")]
        a: EntityUid,
        #[serde(with = "curve_serde")]
        b: EntityUid,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reverse_a: Option<bool>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reverse_b: Option<bool>,
    },
    Radius {
        #[serde(with = "curve_serde")]
        curve: EntityUid,
    },
    Diameter {
        #[serde(with = "curve_serde")]
        curve: EntityUid,
    },
    ArcLength {
        #[serde(with = "curve_serde")]
        arc: EntityUid,
    },
    MajorRadius {
        #[serde(with = "curve_serde")]
        ellipse: EntityUid,
    },
    MinorRadius {
        #[serde(with = "curve_serde")]
        ellipse: EntityUid,
    },
    /// Twice the distance of a point or a parallel line from a centre line
    /// (the diameter of a revolved body).
    LinearDiameter {
        #[serde(with = "curve_serde")]
        axis: EntityUid,
        entity: Ref,
    },
    /// The common spacing of an equal spacing constraint (mitcad#221): every
    /// interval of it, measured as the constraint measures them. One per
    /// constraint; it goes with the constraint.
    Spacing { constraint: ConstraintUid },
    /// The gap between two circles or arcs at their nearest sides
    /// (mitcad#1540): outside each other (`side` outside, the default) the
    /// distance of their centres minus both radii; one within the other
    /// (`side` inside) the larger radius minus the smaller one minus the
    /// distance of the centres. With `side` far (mitcad#2451) between
    /// their far sides, the outer tangents: the distance of the centres
    /// plus both radii; with `near_far` from `a`'s near side to `b`'s far
    /// side: the distance minus `a`'s radius plus `b`'s.
    TangentCircleDistance {
        #[serde(with = "curve_serde")]
        a: EntityUid,
        #[serde(with = "curve_serde")]
        b: EntityUid,
        #[serde(default, skip_serializing_if = "TangentSide::is_outside")]
        side: TangentSide,
    },
    /// The gap between a circle or arc and a point at the circle's nearest
    /// side (mitcad#1540): for a point outside it (`side` outside, the
    /// default) its distance from the centre minus the radius; for one
    /// inside (`side` inside) the radius minus that distance. With the
    /// centre of another circle as the point, the distance from one
    /// circle's side to the other's centre. With `side` far (mitcad#2451),
    /// from the circle's far side: the distance plus the radius.
    TangentPointDistance {
        #[serde(with = "curve_serde")]
        circle: EntityUid,
        #[serde(with = "point_serde")]
        point: EntityUid,
        #[serde(default, skip_serializing_if = "TangentSide::is_outside")]
        side: TangentSide,
    },
    /// An arc's sweep (mitcad#3389): the angle from its start to its end,
    /// counter-clockwise as the arc runs, more than 0 and less than 360
    /// degrees; unlike a [`DimensionKind::Angle`] between lines, also 180
    /// degrees and more.
    ArcAngle {
        #[serde(with = "curve_serde")]
        arc: EntityUid,
    },
    // Tangent handles of fit point splines (mitcad#3619).
    /// A handle's length from its fit point to its tip.
    HandleLength { handle: spline_handles::HandleRef },
    /// The angle from a handle (fit point to tip) to a line's direction
    /// (start to end, reversed with `reverse`; a sketch axis is a line) or
    /// to another handle, 0 to 180 degrees.
    HandleAngle {
        handle: spline_handles::HandleRef,
        to: spline_handles::HandleTo,
        #[serde(default, skip_serializing_if = "is_false")]
        reverse: bool,
    },
    // Control polygon segments of control point splines (mitcad#4706).
    /// A segment's length between its two control points.
    SegmentLength {
        segment: polygon_segments::SegmentRef,
    },
    /// The angle from a segment (its first control point to its second) to
    /// a line's direction (start to end, reversed with `reverse`; a sketch
    /// axis is a line) or to another segment's, 0 to 180 degrees.
    SegmentAngle {
        segment: polygon_segments::SegmentRef,
        to: polygon_segments::SegmentTo,
        #[serde(default, skip_serializing_if = "is_false")]
        reverse: bool,
    },
}

/// The spline and the fit point a handle names (mitcad#3619).
fn handle_refs(h: spline_handles::HandleRef) -> Vec<Ref> {
    vec![Ref::Curve(h.curve), Ref::Point(h.point)]
}

/// The spline and the two control points a segment names (mitcad#4706).
fn segment_refs(s: polygon_segments::SegmentRef) -> Vec<Ref> {
    vec![Ref::Curve(s.curve), Ref::Point(s.a), Ref::Point(s.b)]
}

/// What a segment relation refers to, as references (mitcad#4706).
fn segment_to_refs(to: polygon_segments::SegmentTo) -> Vec<Ref> {
    match to {
        polygon_segments::SegmentTo::Curve(line) => vec![Ref::Curve(line)],
        polygon_segments::SegmentTo::Segment(s) => segment_refs(s),
    }
}

/// What a handle relation refers to, as references (mitcad#3619).
fn handle_to_refs(to: spline_handles::HandleTo) -> Vec<Ref> {
    match to {
        spline_handles::HandleTo::Line(line) => vec![Ref::Curve(line)],
        spline_handles::HandleTo::Handle(h) => handle_refs(h),
    }
}

/// Which gap a tangent dimension measures (mitcad#1540): between things
/// outside each other, or with one inside the circle; or to a circle's far
/// side (mitcad#2451).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TangentSide {
    /// To the near side (the nearest gap); not written.
    #[default]
    Outside,
    /// One inside the circle (`tangent_circle_distance`,
    /// `tangent_point_distance`).
    Inside,
    /// To the far side of each circle: the centre distance plus the radius
    /// (or both radii); any tangent dimension (mitcad#2451).
    Far,
    /// From `a`'s near side to `b`'s far side (`tangent_circle_distance`
    /// only, mitcad#2451).
    NearFar,
}

impl TangentSide {
    pub fn is_outside(&self) -> bool {
        *self == Self::Outside
    }

    pub fn inside(self) -> bool {
        self == Self::Inside
    }

    pub fn far(self) -> bool {
        self == Self::Far
    }

    /// Whether the side is far for the first circle and the second
    /// (`tangent_circle_distance`).
    pub fn far_pair(self) -> (bool, bool) {
        match self {
            Self::Far => (true, true),
            Self::NearFar => (false, true),
            Self::Outside | Self::Inside => (false, false),
        }
    }
}

/// A side of a line, looking along it from its start to its end
/// (mitcad#3971): where the cap of an inside tangent distance on a full
/// circle is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineSide {
    Left,
    Right,
}

impl LineSide {
    /// The side `q` is on of the line from `a` to `b`; None on the line.
    pub fn of(q: [f64; 2], a: [f64; 2], b: [f64; 2]) -> Option<Self> {
        let across = (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
        if across > 0.0 {
            Some(Self::Left)
        } else if across < 0.0 {
            Some(Self::Right)
        } else {
            None
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// How a dimension value must be: positive, not negative, an angle, or any
/// finite number (a signed distance).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueRange {
    Positive,
    NotNegative,
    Angle,
    Signed,
    /// An arc's sweep: more than 0 and less than 360 degrees (mitcad#3389).
    Sweep,
}

impl DimensionKind {
    /// The entities it refers to, as [`ConstraintKind::refs`].
    pub fn refs(&self) -> Vec<Ref> {
        self.operands()
            .into_iter()
            .flat_map(Ref::entities)
            .collect()
    }

    /// [`DimensionKind::refs`] with a handle's tip in a point slot as
    /// itself ([`Ref::Tip`], mitcad#6707).
    pub(crate) fn operands(&self) -> Vec<Ref> {
        use DimensionKind::*;
        let p = Ref::Point;
        let c = Ref::Curve;
        match self {
            Distance { a, b } | HorizontalDistance { a, b, .. } | VerticalDistance { a, b, .. } => {
                vec![*a, *b]
            }
            PointLineDistance { point, line } => vec![*point, c(*line)],
            LineDistance { a, b } | Angle { a, b, .. } | ConcentricDistance { a, b } => {
                vec![c(*a), c(*b)]
            }
            TangentDistance { circle, line, .. } => vec![c(*circle), c(*line)],
            Length { line } => vec![c(*line)],
            Radius { curve } | Diameter { curve } => vec![c(*curve)],
            ArcLength { arc } | ArcAngle { arc } => vec![c(*arc)],
            MajorRadius { ellipse } | MinorRadius { ellipse } => vec![c(*ellipse)],
            LinearDiameter { axis, entity } => vec![c(*axis), *entity],
            // Its entities are its constraint's.
            Spacing { .. } => Vec::new(),
            TangentCircleDistance { a, b, .. } => vec![c(*a), c(*b)],
            TangentPointDistance { circle, point, .. } => vec![c(*circle), p(*point)],
            // Tangent handles (mitcad#3619).
            HandleLength { handle } => handle_refs(*handle),
            HandleAngle { handle, to, .. } => {
                let mut refs = handle_refs(*handle);
                refs.extend(handle_to_refs(*to));
                refs
            }
            // Control polygon segments (mitcad#4706).
            SegmentLength { segment } => segment_refs(*segment),
            SegmentAngle { segment, to, .. } => {
                let mut refs = segment_refs(*segment);
                refs.extend(segment_to_refs(*to));
                refs
            }
        }
    }

    /// Its point slots that may name the midpoint of a line or an arc
    /// (mitcad#4587): the ends of the distances between points and the
    /// point of a point to line distance.
    pub fn positions_mut(&mut self) -> Vec<&mut Ref> {
        use DimensionKind::*;
        match self {
            Distance { a, b } | HorizontalDistance { a, b, .. } | VerticalDistance { a, b, .. } => {
                vec![a, b]
            }
            PointLineDistance { point, .. } => vec![point],
            _ => Vec::new(),
        }
    }

    /// Whether it measures from the midpoint of a curve (mitcad#4587).
    pub fn names_mid(&self) -> bool {
        self.refs().iter().any(|r| r.is_mid())
    }

    /// Whether it measures from the middle of `curve` (mitcad#4587): a
    /// change of the curve's extent moves that middle.
    pub fn holds_middle_of(&self, curve: EntityUid) -> bool {
        self.refs().contains(&Ref::Mid(curve))
    }

    /// The handles it names (mitcad#3619), also those whose tip it measures
    /// from (mitcad#6707).
    pub fn handles(&self) -> Vec<spline_handles::HandleRef> {
        match self {
            Self::HandleLength { handle } => vec![*handle],
            Self::HandleAngle { handle, to, .. } => {
                std::iter::once(*handle).chain(to.handle()).collect()
            }
            _ => self.tips(),
        }
    }

    /// The handles whose tip it measures from (mitcad#6707).
    pub fn tips(&self) -> Vec<spline_handles::HandleRef> {
        self.operands().into_iter().filter_map(Ref::tip).collect()
    }

    /// The control polygon segments it names (mitcad#4706).
    pub fn segments(&self) -> Vec<polygon_segments::SegmentRef> {
        match self {
            Self::SegmentLength { segment } => vec![*segment],
            Self::SegmentAngle { segment, to, .. } => {
                std::iter::once(*segment).chain(to.segment()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Whether it names one item twice, as [`ConstraintKind::names_twice`].
    pub(crate) fn names_twice(&self) -> bool {
        let handles = self.handles();
        if !handles.is_empty() {
            return spline_handles::names_twice(&self.operands(), &handles, false);
        }
        polygon_segments::names_twice(&self.refs(), &self.segments(), &handles)
    }

    /// The type name, also the last part of the dimension's value slot
    /// (`dimensions[k3].diameter`).
    pub fn type_name(&self) -> &'static str {
        use DimensionKind::*;
        match self {
            Distance { .. } => "distance",
            HorizontalDistance { .. } => "horizontal_distance",
            VerticalDistance { .. } => "vertical_distance",
            PointLineDistance { .. } => "point_line_distance",
            LineDistance { .. } => "line_distance",
            TangentDistance { .. } => "tangent_distance",
            ConcentricDistance { .. } => "concentric_distance",
            Length { .. } => "length",
            Angle { .. } => "angle",
            Radius { .. } => "radius",
            Diameter { .. } => "diameter",
            ArcLength { .. } => "arc_length",
            MajorRadius { .. } => "major_radius",
            MinorRadius { .. } => "minor_radius",
            LinearDiameter { .. } => "linear_diameter",
            Spacing { .. } => "spacing",
            TangentCircleDistance { .. } => "tangent_circle_distance",
            TangentPointDistance { .. } => "tangent_point_distance",
            ArcAngle { .. } => "arc_angle",
            HandleLength { .. } => "handle_length",
            HandleAngle { .. } => "handle_angle",
            SegmentLength { .. } => "segment_length",
            SegmentAngle { .. } => "segment_angle",
        }
    }

    /// Whether its value is an angle (an angle between lines, an arc's
    /// sweep), which scaling the sketch leaves as it is.
    pub fn is_angular(&self) -> bool {
        matches!(
            self,
            Self::Angle { .. }
                | Self::ArcAngle { .. }
                | Self::HandleAngle { .. }
                | Self::SegmentAngle { .. }
        )
    }

    /// An angle dimension's side (mitcad#296): whether it measures from
    /// `a`'s reversed direction and whether to `b`'s reversed one. None for
    /// one without a side (it takes the angle closer to its value) and for
    /// the other kinds.
    pub fn angle_side(&self) -> Option<[bool; 2]> {
        match self {
            Self::Angle {
                reverse_a,
                reverse_b,
                ..
            } if reverse_a.is_some() || reverse_b.is_some() => {
                Some([reverse_a.unwrap_or(false), reverse_b.unwrap_or(false)])
            }
            _ => None,
        }
    }

    pub fn range(&self) -> ValueRange {
        use DimensionKind::*;
        match self {
            // Any finite value (mitcad#5804): a negative one puts the
            // point on the other side.
            HorizontalDistance { .. } | VerticalDistance { .. } => ValueRange::Signed,
            PointLineDistance { .. }
            | LineDistance { .. }
            | TangentDistance { .. }
            | ConcentricDistance { .. }
            | TangentCircleDistance { .. }
            | TangentPointDistance { .. } => ValueRange::NotNegative,
            Angle { .. } | HandleAngle { .. } | SegmentAngle { .. } => ValueRange::Angle,
            ArcAngle { .. } => ValueRange::Sweep,
            _ => ValueRange::Positive,
        }
    }
}

/// A dimension: driving with a parameter as its value, or driven.
#[derive(Debug, Clone, PartialEq)]
pub struct Dimension<P> {
    pub id: ConstraintUid,
    pub kind: DimensionKind,
    /// The parameter of a driving dimension; None for a driven one.
    pub value: Option<P>,
    /// The read-only reference parameter of a driven dimension: the value
    /// it measures (mitcad#231). None for a driving one, and for a driven
    /// one until the document gives it one.
    pub reference: Option<P>,
    /// Where the value is shown, in sketch coordinates.
    pub text: Option<[f64; 2]>,
    /// Whether the solver applies it (mitcad#721): an inactive driving
    /// dimension keeps its value but drives nothing, an inactive driven one
    /// measures nothing, until it is activated.
    pub active: bool,
    /// Why it is inactive, when something says; None for an active one.
    pub inactive_reason: Option<String>,
    /// A radius made a diameter or a diameter a radius (mitcad#3213,
    /// [`crate::edit::SketchEdit::set_diameter`]) whose driving expression
    /// the switch wrapped in `2 * (…)` or `0.5 * (…)`: switching back takes
    /// that factor off again instead of adding another. A new value set
    /// for the dimension clears it.
    pub switched: bool,
    /// Its own tolerance (mitcad#8219), millimetres or degrees, as an
    /// annotation's: shown with its value and in the drawing views that
    /// retrieve it. The solver never reads it.
    pub tolerance: Option<Tolerance>,
}

impl<P> Dimension<P> {
    /// An active dimension: driving with `value`, driven without.
    pub fn new(id: ConstraintUid, kind: DimensionKind, value: Option<P>) -> Self {
        Self {
            id,
            kind,
            value,
            reference: None,
            text: None,
            active: true,
            inactive_reason: None,
            switched: false,
            tolerance: None,
        }
    }

    pub fn is_driven(&self) -> bool {
        self.value.is_none()
    }

    /// The slot of its value: `dimensions[k3].diameter`.
    pub fn slot(&self) -> String {
        format!("dimensions[{}].{}", self.id, self.kind.type_name())
    }

    /// Gives `f` the value and the reference with their slot, in the order
    /// of [`Dimension::map_value`], without copying the dimension.
    pub fn visit_value(&self, f: &mut dyn FnMut(&str, &P)) {
        for value in self.value.iter().chain(&self.reference) {
            f(&self.slot(), value);
        }
    }

    pub fn map_value<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<Dimension<Q>, E> {
        Ok(Dimension {
            id: self.id,
            kind: self.kind.clone(),
            value: match &self.value {
                Some(value) => Some(f(&self.slot(), value)?),
                None => None,
            },
            reference: match &self.reference {
                Some(reference) => Some(f(&self.slot(), reference)?),
                None => None,
            },
            text: self.text,
            active: self.active,
            inactive_reason: self.inactive_reason.clone(),
            switched: self.switched,
            tolerance: self.tolerance.clone(),
        })
    }
}

#[derive(Serialize)]
struct DimensionOut<'a, P> {
    id: ConstraintUid,
    #[serde(flatten)]
    kind: &'a DimensionKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<&'a P>,
    #[serde(skip_serializing_if = "is_false")]
    driven: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reference: Option<&'a P>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "is_true")]
    active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    inactive_reason: Option<&'a str>,
    #[serde(skip_serializing_if = "is_false")]
    switched: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    tolerance: Option<&'a Tolerance>,
}

impl<P: Serialize> Serialize for Dimension<P> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        DimensionOut {
            id: self.id,
            kind: &self.kind,
            value: self.value.as_ref(),
            driven: self.value.is_none(),
            reference: self.reference.as_ref(),
            text: self.text,
            active: self.active,
            inactive_reason: inactive_reason(self.active, &self.inactive_reason),
            switched: self.switched && self.value.is_some(),
            tolerance: self.tolerance.as_ref(),
        }
        .serialize(serializer)
    }
}

impl<'de, P: Deserialize<'de>> Deserialize<'de> for Dimension<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut map = Map::deserialize(deserializer)?;
        let id = take_id(&mut map)?;
        let driven = take_flag(&mut map, "driven")?;
        let value = take_field(&mut map, "value")
            .map(|v| P::deserialize(v).map_err(D::Error::custom))
            .transpose()?;
        let reference = take_field(&mut map, "reference")
            .map(|v| P::deserialize(v).map_err(D::Error::custom))
            .transpose()?;
        let text = take_field(&mut map, "text")
            .map(|v| serde_json::from_value::<[f64; 2]>(v).map_err(D::Error::custom))
            .transpose()?;
        let (active, inactive_reason) = take_active(&mut map)?;
        let switched = take_flag(&mut map, "switched")?;
        let tolerance = take_field(&mut map, "tolerance")
            .map(|v| serde_json::from_value::<Tolerance>(v).map_err(D::Error::custom))
            .transpose()?;
        let kind: DimensionKind =
            serde_json::from_value(Value::Object(map)).map_err(D::Error::custom)?;
        if let Some(tolerance) = &tolerance {
            tolerance
                .check(!kind.is_angular())
                .map_err(|e| D::Error::custom(format!("{id}: {e}")))?;
        }
        match (driven, &value) {
            (true, Some(_)) => Err(D::Error::custom(format!(
                "{id}: a driven dimension has no \"value\""
            ))),
            (false, Some(_)) if reference.is_some() => Err(D::Error::custom(format!(
                "{id}: a driving dimension has no \"reference\""
            ))),
            (false, None) => Err(D::Error::custom(format!(
                "{id}: a driving dimension needs a \"value\" (or \"driven\": true)"
            ))),
            _ => Ok(Self {
                id,
                kind,
                value,
                reference,
                text,
                active,
                inactive_reason,
                switched: switched && !driven,
                tolerance,
            }),
        }
    }
}

/// A curve or point of a sketch, named by the sketch's uid and the
/// entity's id (mitcad#904): `F5/c3`, `F5/p2` in messages; in a
/// definition and in commands `{"sketch": "F5", "curve": "c3"}` or
/// `{"sketch": "F5", "point": "p2"}`, as the references to geometry write
/// them. The ids of a sketch's entities stay with them across its edits,
/// so the name keeps naming the same curve while the sketch changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SketchEntityRef {
    pub sketch: crate::ids::FeatureUid,
    pub entity: Ref,
}

impl fmt::Display for SketchEntityRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.sketch, self.entity)
    }
}

impl std::str::FromStr for SketchEntityRef {
    type Err = IdError;

    fn from_str(text: &str) -> Result<Self, IdError> {
        let wrong = || IdError::new("sketch entity", text, "F<number>/c<number> or /p<number>");
        let (sketch, entity) = text.split_once('/').ok_or_else(wrong)?;
        Ok(Self {
            sketch: sketch.parse().map_err(|_| wrong())?,
            entity: entity.parse().map_err(|_| wrong())?,
        })
    }
}

impl SketchEntityRef {
    /// `{"sketch": "F5", "curve": "c3"}` or `{"sketch": "F5", "point": "p2"}`.
    pub fn to_json(&self) -> Value {
        let key = if self.entity.is_point() {
            "point"
        } else {
            "curve"
        };
        let mut map = Map::new();
        map.insert("sketch".to_owned(), Value::String(self.sketch.to_string()));
        map.insert(key.to_owned(), Value::String(self.entity.to_string()));
        Value::Object(map)
    }

    /// From [`SketchEntityRef::to_json`]'s form: a sketch and one of
    /// `curve` and `point`, nothing else.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let Value::Object(map) = value else {
            return Err(format!(
                "a sketch entity is {{\"sketch\": \"F5\", \"curve\": \"c3\"}} or \
                 {{\"sketch\": \"F5\", \"point\": \"p2\"}}, not {value}"
            ));
        };
        if let Some(key) = map
            .keys()
            .find(|k| !matches!(k.as_str(), "sketch" | "curve" | "point"))
        {
            return Err(format!("a sketch entity has no field \"{key}\""));
        }
        let text = |key: &str| -> Result<Option<&str>, String> {
            match map.get(key) {
                None => Ok(None),
                Some(Value::String(s)) => Ok(Some(s.as_str())),
                Some(other) => Err(format!("\"{key}\" is a text, not {other}")),
            }
        };
        let sketch: crate::ids::FeatureUid = text("sketch")?
            .ok_or_else(|| "a sketch entity needs its \"sketch\"".to_owned())?
            .parse()
            .map_err(|e| format!("{e}"))?;
        let entity = match (text("curve")?, text("point")?) {
            (Some(curve), None) => Ref::Curve(
                parse_number(curve, "c")
                    .map(EntityUid)
                    .ok_or_else(|| format!("\"curve\" is c<number>, not {curve}"))?,
            ),
            (None, Some(point)) => Ref::Point(
                parse_number(point, "p")
                    .map(EntityUid)
                    .ok_or_else(|| format!("\"point\" is p<number>, not {point}"))?,
            ),
            _ => {
                return Err(
                    "a sketch entity names one \"curve\" or one \"point\" of its sketch".to_owned(),
                );
            }
        };
        Ok(Self { sketch, entity })
    }
}

impl Serialize for SketchEntityRef {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_json().serialize(s)
    }
}

impl<'de> Deserialize<'de> for SketchEntityRef {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(d)?;
        Self::from_json(&value).map_err(D::Error::custom)
    }
}

/// What a linked projection follows: model geometry by its topological
/// name (an edge, a face or a vertex), or a curve or point of an earlier
/// sketch (mitcad#904), or the curve of an Intersection Curve
/// (mitcad#1405). In a definition the first is its name's text, as in
/// every earlier version, the second the object form of
/// [`SketchEntityRef`], the third `{"feature": "F5"}`; a construction
/// plane, axis or point (mitcad#3238) `{"datum": "F5"}` or `{"datum":
/// "xy"}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ProjectionSource {
    Topo(TopoName),
    Sketch(SketchEntityRef),
    /// An Intersection Curve's curve (mitcad#1405); in text `F5/curve`.
    Curve(crate::ids::FeatureUid),
    /// A construction plane, axis or point (mitcad#3238): its guide line or
    /// point ([`datum_project::datum_curves`]); in text `F5/datum` or
    /// `xy/datum`.
    Datum(datum_project::DatumSource),
    /// A free edge of a surface body (mitcad#4138), which has no name: by
    /// its opening and a point on it, `{"free_edges": {"opening", "at"}}`
    /// with the projection's `body` ([`free_edge_source`]).
    FreeEdge(Box<free_edge_source::FreeEdgeSource>),
    /// The whole body the projection names in its `body` (mitcad#8213), as
    /// the outline of all it covers seen along the sketch's normal
    /// ([`mitcad_model_base::Kernel::body_outline`]); written
    /// `{"whole_body": true}`, in text `the whole body`.
    Body,
}

/// [`ProjectionSource::Body`] in text, as messages say it.
const WHOLE_BODY: &str = "the whole body";

impl ProjectionSource {
    /// The model geometry's name; None for a sketch's entity.
    pub fn topo(&self) -> Option<&TopoName> {
        match self {
            Self::Topo(name) => Some(name),
            Self::Sketch(_) | Self::Curve(_) | Self::Datum(_) | Self::FreeEdge(_) | Self::Body => {
                None
            }
        }
    }

    /// The sketch's entity; None for model geometry.
    pub fn sketch(&self) -> Option<&SketchEntityRef> {
        match self {
            Self::Topo(_) | Self::Curve(_) | Self::Datum(_) | Self::FreeEdge(_) | Self::Body => {
                None
            }
            Self::Sketch(entity) => Some(entity),
        }
    }

    /// The Intersection Curve whose curve it is (mitcad#1405); None for
    /// other sources.
    pub fn curve(&self) -> Option<crate::ids::FeatureUid> {
        match self {
            Self::Curve(feature) => Some(*feature),
            Self::Topo(_) | Self::Sketch(_) | Self::Datum(_) | Self::FreeEdge(_) | Self::Body => {
                None
            }
        }
    }

    /// The construction plane, axis or point (mitcad#3238); None for other
    /// sources.
    pub fn datum(&self) -> Option<datum_project::DatumSource> {
        match self {
            Self::Datum(datum) => Some(*datum),
            Self::Topo(_) | Self::Sketch(_) | Self::Curve(_) | Self::FreeEdge(_) | Self::Body => {
                None
            }
        }
    }

    /// The free edge of a surface body (mitcad#4138); None for other
    /// sources.
    pub fn free_edge(&self) -> Option<&free_edge_source::FreeEdgeSource> {
        match self {
            Self::FreeEdge(free) => Some(free),
            Self::Topo(_) | Self::Sketch(_) | Self::Curve(_) | Self::Datum(_) | Self::Body => None,
        }
    }
}

impl From<TopoName> for ProjectionSource {
    fn from(name: TopoName) -> Self {
        Self::Topo(name)
    }
}

impl From<SketchEntityRef> for ProjectionSource {
    fn from(entity: SketchEntityRef) -> Self {
        Self::Sketch(entity)
    }
}

impl PartialEq<TopoName> for ProjectionSource {
    fn eq(&self, other: &TopoName) -> bool {
        self.topo() == Some(other)
    }
}

impl fmt::Display for ProjectionSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Topo(name) => name.fmt(f),
            Self::Sketch(entity) => entity.fmt(f),
            Self::Curve(feature) => write!(f, "{feature}/curve"),
            Self::Datum(datum) => write!(f, "{datum}/datum"),
            Self::FreeEdge(free) => free.fmt(f),
            Self::Body => f.write_str(WHOLE_BODY),
        }
    }
}

impl std::str::FromStr for ProjectionSource {
    type Err = String;

    /// `F5/c3` a sketch's entity, `F5/curve` an Intersection Curve's curve
    /// (mitcad#1405), `F5/datum` or `xy/datum` a construction plane, axis or
    /// point (mitcad#3238), anything else a topological name.
    fn from_str(text: &str) -> Result<Self, String> {
        if text == WHOLE_BODY {
            return Ok(Self::Body);
        }
        if let Some(feature) = text.strip_suffix("/curve")
            && let Ok(feature) = feature.parse::<crate::ids::FeatureUid>()
        {
            return Ok(Self::Curve(feature));
        }
        if let Some(datum) = text
            .strip_suffix("/datum")
            .and_then(datum_project::DatumSource::parse)
        {
            return Ok(Self::Datum(datum));
        }
        if let Ok(entity) = text.parse::<SketchEntityRef>() {
            return Ok(Self::Sketch(entity));
        }
        text.parse::<TopoName>()
            .map(Self::Topo)
            .map_err(|e| e.to_string())
    }
}

impl Serialize for ProjectionSource {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Topo(name) => name.serialize(s),
            Self::Sketch(entity) => entity.serialize(s),
            Self::Curve(feature) => {
                let mut map = Map::new();
                map.insert("feature".to_owned(), Value::String(feature.to_string()));
                Value::Object(map).serialize(s)
            }
            Self::Datum(datum) => {
                let mut map = Map::new();
                map.insert("datum".to_owned(), Value::String(datum.to_string()));
                Value::Object(map).serialize(s)
            }
            // A free edge of a surface body (mitcad#4138).
            Self::FreeEdge(free) => {
                let mut map = Map::new();
                map.insert("free_edges".to_owned(), free.to_value());
                Value::Object(map).serialize(s)
            }
            // The whole of the projection's body (mitcad#8213).
            Self::Body => {
                let mut map = Map::new();
                map.insert("whole_body".to_owned(), Value::Bool(true));
                Value::Object(map).serialize(s)
            }
        }
    }
}

impl<'de> Deserialize<'de> for ProjectionSource {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        match Value::deserialize(d)? {
            Value::String(text) => text
                .parse::<TopoName>()
                .map(Self::Topo)
                .map_err(D::Error::custom),
            // An Intersection Curve's curve (mitcad#1405).
            Value::Object(map) if map.len() == 1 && map.contains_key("feature") => map["feature"]
                .as_str()
                .ok_or_else(|| D::Error::custom("\"feature\" is a feature's uid like \"F5\""))?
                .parse::<crate::ids::FeatureUid>()
                .map(Self::Curve)
                .map_err(D::Error::custom),
            // A construction plane, axis or point (mitcad#3238).
            Value::Object(map) if map.len() == 1 && map.contains_key("datum") => map["datum"]
                .as_str()
                .and_then(datum_project::DatumSource::parse)
                .map(Self::Datum)
                .ok_or_else(|| {
                    D::Error::custom(
                        "\"datum\" is a construction feature's uid like \"F5\" or an origin \
                         datum like \"xy\"",
                    )
                }),
            // A free edge of a surface body (mitcad#4138).
            Value::Object(mut map) if map.len() == 1 && map.contains_key("free_edges") => {
                let free = map.remove("free_edges").unwrap_or_default();
                free_edge_source::FreeEdgeSource::from_value(free)
                    .map(|free| Self::FreeEdge(Box::new(free)))
                    .map_err(D::Error::custom)
            }
            // The whole of the projection's body (mitcad#8213).
            Value::Object(map) if map.len() == 1 && map.contains_key("whole_body") => {
                if map["whole_body"] == Value::Bool(true) {
                    Ok(Self::Body)
                } else {
                    Err(D::Error::custom("\"whole_body\" is true or left out"))
                }
            }
            other => SketchEntityRef::from_json(&other)
                .map(Self::Sketch)
                .map_err(D::Error::custom),
        }
    }
}

/// Model geometry projected into the sketch whose entities follow the
/// source (a linked projection). Unlinked projections are plain
/// fixed reference entities and need no record; their persistent
/// `Entity::reference` flag preserves their projected origin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Projection {
    /// An edge, a face (its boundary edges) or a vertex; or a curve or
    /// point of an earlier sketch (mitcad#904).
    pub source: ProjectionSource,
    /// The body of the source; any body when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    /// The entities made from the source, in the order the kernel lists its
    /// curves.
    #[serde(with = "uids_serde")]
    pub entities: Vec<Ref>,
    /// Where the source is when it is geometry of another component
    /// (mitcad#100, `links.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<crate::occurrence::OccurrenceLink>,
    /// Its entities follow the source by geometry, each the fresh curve of
    /// its kind most like it (mitcad#232): projections made with Project
    /// since 0.4.1. Without it (files of earlier versions, imports) they
    /// follow only a source whose curves come back of the same kinds, in
    /// the same order and joined the same way (mitcad#249).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_geometry: bool,
    /// Section curves (mitcad#389): the entities are where the sketch's
    /// plane cuts the source, a face (every face of a name without `#k`),
    /// not the source projected onto it ([`mitcad_model_base::Kernel::section_curves`]);
    /// of an edge, the points where the plane crosses it
    /// ([`mitcad_model_base::Kernel::section_points`], mitcad#736).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub section: bool,
    /// Edges the source continues into, in order (mitcad#389): a curve the
    /// model splits into pieces (a thread's helix, an edge per turn) is one
    /// curve of the sketch, the projection of the edges joined end to end
    /// ([`project::join_curves`]). Each name gives one curve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<TopoName>,
    /// The source as an earlier feature left its body (mitcad#998): the
    /// body's shape right after that feature, not as the features after
    /// it changed it before the sketch (an import's: a FreeCAD sketch's
    /// external geometry on an earlier feature's face). Only with a body
    /// element (`source` a face, an edge or a vertex) and `body`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<crate::ids::FeatureUid>,
    /// The source face as it is seen along the sketch's normal
    /// (mitcad#1265): its outline, the boundary edges without the seams
    /// off the outline and its silhouettes, where a curved face turns away
    /// from the view ([`mitcad_model_base::Kernel::face_outline`]). Faces
    /// projected with Project since mitcad#1265 by a kernel that has
    /// outlines. Without it (files of earlier versions, imports, edges and
    /// vertices) the source's curves are its edges'
    /// ([`mitcad_model_base::Kernel::curves_of`]), as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outline: bool,
    /// The outline of the sketch's face that the sketch got when it was
    /// made (`sketch.create` with `project_face`, mitcad#2051), not one the
    /// user projected (mitcad#2197): like the face's own edges, its curves
    /// do not split an area the sketch's other curves close
    /// ([`crate::regions::own_area_regions`]). Project Again keeps it;
    /// Convert to Unlinked Sketch Geometry, which takes the projection
    /// away, drops it. Designs saved before the flag have none: their face outline
    /// counts as the user's (a Project of the face as the first step of an
    /// empty sketch looks the same in the file).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub automatic: bool,
    /// The curves of an automatic outline that the user chose to bound
    /// profiles (Profile Boundary, mitcad#2551): they count as the user's
    /// own curves, so that a circle of the outline inside an area the
    /// user's curves close (an inset of the outline) makes a hole in it.
    /// They stay curves of this projection and follow its source. Only
    /// with `automatic`; curves the projection no longer lists are left
    /// out.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "curves_serde")]
    pub boundaries: Vec<EntityUid>,
    /// The part of the source's curve the projection takes (mitcad#2921):
    /// from and to, as fractions of its parameter range (0 its start, 1 its
    /// end; a line's or a conic's also past them; [`project::curve_part`]),
    /// of an edge's one curve or of a chain's curve joined. A curve an import links to a piece of an edge: the
    /// file's own edge, which the replay's model makes a part of a longer
    /// one (a sweep whose side faces it splits elsewhere). Only with an
    /// edge source, not a section or an outline. Without it the whole
    /// curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<[f64; 2]>,
}

impl Projection {
    /// Leaves out of [`Projection::boundaries`] the curves it no longer
    /// lists (removed, converted or replaced by Project Again).
    pub fn keep_listed_boundaries(&mut self) {
        let listed: std::collections::BTreeSet<EntityUid> = self
            .entities
            .iter()
            .filter(|r| !r.is_point())
            .map(|r| r.uid())
            .collect();
        self.boundaries.retain(|c| listed.contains(c));
    }
}

/// A sketch text whose text is a text parameter's value (mitcad#664):
/// `{"text": "t5", "value": "Label"}` in a sketch's `text_values`. The
/// parameter is a text parameter of the document or the sketch's own one
/// for an expression (its slot is `texts[t5].text`); the text follows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextValue<P> {
    #[serde(with = "text_serde")]
    pub text: EntityUid,
    pub value: P,
}

impl<P> TextValue<P> {
    /// The slot of its value: `texts[t5].text`.
    pub fn slot(&self) -> String {
        format!("texts[t{}].text", self.text.0)
    }

    pub fn map_value<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<TextValue<Q>, E> {
        Ok(TextValue {
            text: self.text,
            value: f(&self.slot(), &self.value)?,
        })
    }
}

/// The Rho of a conic as a parameter (mitcad#2236): `{"curve": "c5",
/// "value": "rho1"}` in a sketch's `conic_rhos`. The parameter is the
/// conic's own one (its slot `conics[c5].rho`), whose value is a number or
/// an expression of other parameters; the solve takes the conic's Rho from
/// it, and the entity's `rho` keeps the last value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConicRho<P> {
    #[serde(with = "curve_serde")]
    pub curve: EntityUid,
    pub value: P,
}

impl<P> ConicRho<P> {
    /// The slot of its value: `conics[c5].rho`.
    pub fn slot(&self) -> String {
        format!("conics[c{}].rho", self.curve.0)
    }

    pub fn map_value<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<ConicRho<Q>, E> {
        Ok(ConicRho {
            curve: self.curve,
            value: f(&self.slot(), &self.value)?,
        })
    }
}

/// A mirrored conic and its original (mitcad#6468): `{"curve": "c8", "of":
/// "c5"}` in a sketch's `conic_links`. The copy takes its Rho from the
/// original, as an ellipse's copy keeps its minor radius equal; Rho is no
/// unknown of the solve, so no constraint can hold it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConicLink {
    /// The copy.
    #[serde(with = "curve_serde")]
    pub curve: EntityUid,
    /// The conic it was mirrored from.
    #[serde(with = "curve_serde")]
    pub of: EntityUid,
}

/// Text: the outlines of its characters' glyphs
/// bound profiles (`text.rs`). Lines are separated by `\n`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchText {
    #[serde(with = "text_serde")]
    pub id: EntityUid,
    pub text: String,
    /// The anchor: the start of the first line's baseline by default (see
    /// `align`, `valign`). Unused by a text in a frame or on a path.
    pub at: [f64; 2],
    /// The font size (its em) in millimetres.
    pub height: f64,
    /// Rotation from the sketch x axis, radians.
    #[serde(default)]
    pub angle: f64,
    /// The font family; empty for the bundled default font.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub font: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    /// Horizontal alignment: of the lines about the anchor, in the frame,
    /// or along the path.
    #[serde(default, skip_serializing_if = "TextAlign::is_default")]
    pub align: TextAlign,
    /// Vertical alignment about the anchor or in the frame.
    #[serde(default, skip_serializing_if = "TextVAlign::is_default")]
    pub valign: TextVAlign,
    /// Additional character spacing, percent of the font's.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub spacing: f64,
    /// A text in a frame (multi-line text): its corner, the corner
    /// along its x side and the corner along its y side, points of the
    /// sketch (the frame's construction rectangle), so the text follows
    /// the frame.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "points_serde")]
    pub frame: Vec<EntityUid>,
    /// A text along a curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<TextPath>,
    /// Mirrored left to right, or upside down (the flips).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_x: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_y: bool,
    /// `height` is the height of the capital letters (the font's
    /// em is that height over the font's capital height) and a text in a
    /// frame aligns vertically by them: its top is the capitals' top, its
    /// bottom the last baseline. Lines align by their outlines; several
    /// lines in a frame (without `pen_align`) align with each other by
    /// their advances and the block by the outlines of the lines that fit
    /// the frame (mitcad#3554). The `.f3d` import sets it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub cap_height: bool,
    /// A text in a frame breaks its lines at spaces to fit the frame's
    /// width (a word wider than the frame stays whole); with `cap_height`
    /// and without `pen_align` a line is measured by its outlines, which
    /// may overrun the frame by a twentieth of the em (mitcad#3554). The
    /// `.f3d` import sets it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub wrap: bool,
    /// The distance from one line's baseline to the next, mm; 0 for the
    /// font's (see `cap_height`). The `.ipt` import sets it from the
    /// baselines the file keeps (mitcad#414), Edit Text's Line Spacing
    /// otherwise (mitcad#5708).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub line_spacing: f64,
    /// Lines align by their pens (from the first character's pen position
    /// to the end of the last one's advance) also with `cap_height`, where
    /// they align by their outlines otherwise. The `.ipt` import sets it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pen_align: bool,
    /// The top of the lines (a frame's top, `valign` top or middle) is the
    /// first line's highest outline point, not the capitals' top (with
    /// `cap_height`) or the font's ascender. The `.ipt` import sets it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub ink_top: bool,
    /// The characters advance by their own widths, without the font's
    /// kerning between pairs of them. The `.f3d` import sets it for a text
    /// on a path (mitcad#1177: the file's characters along a path keep
    /// their widths, a pair of ones too).
    #[serde(default, skip_serializing_if = "is_false")]
    pub no_kerning: bool,
    /// The outlines a file stores for the text's characters (mitcad#416),
    /// used as their shapes while the font is not installed and the text
    /// is still the one they are the outlines of (`text.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyphs: Option<StoredGlyphs>,
    /// The font file the text's font comes from (mitcad#473), instead of
    /// an installed font: `font` is the file's family, and the outlines
    /// are stored in `glyphs`, so the design looks the same without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_file: Option<FontFile>,
    /// A code of the text's content instead of its characters (mitcad#473,
    /// `code.rs`): `height` is a module's size, `at` the lower left corner
    /// of the modules, turned by `angle`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<SketchCode>,
    /// The characters' width, percent of the font's (mitcad#5708): each
    /// glyph and its advance scaled along the baseline, so the wrap, the
    /// alignment, Fit on Path and the character spacing take the scaled
    /// widths. 100 (left out of the file): the font's.
    #[serde(
        default = "hundred_percent",
        skip_serializing_if = "is_hundred_percent"
    )]
    pub width_scale: f64,
    /// A text in a frame: the space kept free inside each of the frame's
    /// four sides, mm (mitcad#5708); its lines wrap and align in the frame
    /// less it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub frame_margin: f64,
    /// A text in a frame that would not fit it (less `frame_margin`) is
    /// laid out smaller until it does (mitcad#5708): its height and line
    /// spacing in proportion, never larger than `height`. Taller than the
    /// frame, or a line wider than it, counts.
    #[serde(default, skip_serializing_if = "is_false")]
    pub fit_frame: bool,
}

fn hundred_percent() -> f64 {
    100.0
}

fn is_hundred_percent(value: &f64) -> bool {
    *value == 100.0
}

/// A code a sketch text draws (mitcad#473).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SketchCode {
    #[serde(default)]
    pub kind: CodeKind,
    /// The error correction level.
    #[serde(default)]
    pub ecc: CodeEcc,
}

/// The kinds of codes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeKind {
    #[default]
    Qr,
}

/// A QR code's error correction: about 7, 15, 25 or 30 % of it may be
/// lost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodeEcc {
    L,
    #[default]
    M,
    Q,
    H,
}

/// A font file a text uses (mitcad#473; `fonts.rs`): where it was read and
/// what its licence says, kept with the design.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FontFile {
    /// The file's path when it was read (`.ttf`, `.otf`, `.ttc`, `.woff`
    /// or `.woff2`).
    pub path: String,
    /// The face in a collection.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub index: u32,
    /// The font's copyright and licence notes (its name table).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub licence: String,
    /// The file was chosen in this session (`text::use_font_file`), so it
    /// may be read again for a new string or style. A path read from a
    /// design file never is (mitcad#929): such a text needs its stored
    /// outlines, or the font file chosen again. Not saved, and not part of
    /// the equality: the same file whether chosen now or before.
    #[serde(skip)]
    pub chosen: bool,
}

impl PartialEq for FontFile {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path && self.index == other.index && self.licence == other.licence
    }
}

impl FontFile {
    /// The file's name, without its folder.
    pub fn name(&self) -> &str {
        self.path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(self.path.as_str())
    }
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

/// The glyph outlines a file stores with a text (mitcad#416): what the
/// characters of `text` look like in `font`, so a text keeps its shape on
/// a computer without that font. Lengths are in units of the text's
/// `height` (a glyph 0.7 high is 0.7 × `height` mm high), with the pen at
/// the origin on the baseline and y up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredGlyphs {
    /// The string, family and style they are the outlines of.
    pub text: String,
    pub font: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    /// One per character of `text`, newlines included.
    pub glyphs: Vec<StoredGlyph>,
    /// The font's vertical metrics in the same units, when they were
    /// stored (a font file's, mitcad#473): above and below the baseline
    /// and from one baseline to the next. Zero: not stored.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ascender: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub descender: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub line_spacing: f64,
    /// The design's own outlines (mitcad#3875): the letters the design
    /// file was made with, which the installed version of the font draws
    /// otherwise (a `.f3d` file's text, its outlines read from the file's
    /// bodies). Used whether the font is installed or not, while they fit
    /// the text; otherwise stored outlines stand in only for a font that is
    /// not installed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub own: bool,
    /// The outlines the file drew the text with, its own widths and
    /// spacing (mitcad#2930: an imported text whose file lays it out
    /// otherwise than the font would): they stand for the font even where
    /// it is installed, while they fit the text.
    #[serde(default, skip_serializing_if = "is_false")]
    pub as_drawn: bool,
}

/// One character's stored outline (see [`StoredGlyphs`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredGlyph {
    /// From its pen to the next character's.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub advance: f64,
    /// Closed contours of Bézier pieces (two control points for a line,
    /// three or four for a quadratic or cubic curve), each piece starting
    /// where the one before it ends.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contours: Vec<Vec<Vec<[f64; 2]>>>,
    /// Per contour, how many of its pieces in a row make one curve
    /// (mitcad#3875): a design's own outlines keep each of the file's
    /// edges, a B-spline of several spans, as one curve of the text (one
    /// face where it is extruded), its pieces joined. Empty, or a contour's
    /// runs that do not add up to its pieces: each piece a curve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<Vec<u32>>,
    /// Per contour, how many of its pieces make each edge of a profile
    /// face, in order (mitcad#2930: an imported text whose file made a
    /// letter's side face of several pieces): those pieces become one
    /// curve, smooth where they meet tangentially. Empty, or a contour's
    /// list empty: an edge per piece.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<Vec<usize>>,
}

impl StoredGlyphs {
    /// Whether they are the outlines of a text as it is now.
    pub fn fit(&self, text: &SketchText) -> bool {
        self.text == text.text
            && self.font == text.font
            && self.bold == text.bold
            && self.italic == text.italic
            && self.glyphs.len() == text.text.chars().count()
    }
}

impl SketchText {
    /// A one-line text at a point with the default options.
    pub fn new(id: EntityUid, text: &str, at: [f64; 2], height: f64) -> Self {
        Self {
            id,
            text: text.to_owned(),
            at,
            height,
            angle: 0.0,
            font: String::new(),
            bold: false,
            italic: false,
            align: TextAlign::default(),
            valign: TextVAlign::default(),
            spacing: 0.0,
            frame: Vec::new(),
            path: None,
            flip_x: false,
            flip_y: false,
            cap_height: false,
            wrap: false,
            line_spacing: 0.0,
            pen_align: false,
            ink_top: false,
            no_kerning: false,
            glyphs: None,
            font_file: None,
            code: None,
            width_scale: 100.0,
            frame_margin: 0.0,
            fit_frame: false,
        }
    }
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// Horizontal text alignment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Vertical text alignment: the first line's baseline at the anchor, or
/// the top, middle or bottom of the lines (their ascender and descender).
/// In a frame, `baseline` is `top`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextVAlign {
    #[default]
    Baseline,
    Bottom,
    Middle,
    Top,
}

impl TextVAlign {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// A text along a curve: on its left side (`above`, in the curve's
/// direction) or hanging below it from its top (the capitals' top with
/// `cap_height`, else the ascender); `fit` spreads the characters over the
/// whole curve. `valign` (mitcad#5231), when given, says instead which
/// height of the text is on the curve ([`TextPath::on_curve`]); `above` is
/// then not written.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "TextPathFields")]
pub struct TextPath {
    #[serde(with = "curve_serde")]
    pub curve: EntityUid,
    #[serde(skip_serializing_if = "is_true")]
    pub above: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub fit: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valign: Option<TextVAlign>,
}

impl TextPath {
    /// Which height of the text is on the curve (mitcad#5231): `valign`,
    /// else from `above` (the baseline, or hanging from the top).
    pub fn on_curve(&self) -> TextVAlign {
        self.valign.unwrap_or(if self.above {
            TextVAlign::Baseline
        } else {
            TextVAlign::Top
        })
    }
}

/// A [`TextPath`] as written: with `valign` given, `above` is dropped
/// (kept at its default), so that it is not written again (mitcad#5231).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TextPathFields {
    #[serde(with = "curve_serde")]
    curve: EntityUid,
    #[serde(default = "yes")]
    above: bool,
    #[serde(default)]
    fit: bool,
    #[serde(default)]
    valign: Option<TextVAlign>,
}

impl From<TextPathFields> for TextPath {
    fn from(f: TextPathFields) -> Self {
        Self {
            curve: f.curve,
            above: f.above || f.valign.is_some(),
            fit: f.fit,
            valign: f.valign,
        }
    }
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// Text ids: `"t7"`.
pub(crate) mod text_serde {
    use crate::ids::{EntityUid, IdError};
    use mitcad_model_base::internal::ids::parse_number;

    pub fn serialize<S: serde::Serializer>(id: &EntityUid, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("t{}", id.0))
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<EntityUid, D::Error> {
        let text: String = serde::Deserialize::deserialize(d)?;
        parse_number(&text, "t")
            .map(EntityUid)
            .ok_or_else(|| IdError::new("text", &text, "t<number>"))
            .map_err(serde::de::Error::custom)
    }
}

// Move/Copy of a 3D sketch's geometry by a rigid map (mitcad#6144).
pub mod spatial_move;
#[cfg(test)]
mod spatial_move_6144_tests;

// Whether a feature takes the same from two evaluations of a sketch
// (mitcad#5920).
pub mod gives_same;

// A solve kept with what it was made from, so that adding a constraint or a
// dimension solves the sketch twice, not five times (mitcad#6627).
pub mod known_solve;
#[cfg(test)]
mod known_solve_6627_tests;
// A linked projection of a square turned about its corner keeps its four
// corners (mitcad#7154).
#[cfg(test)]
mod project_turned_7154_tests;
// Which of the sketch's parameters its dimensions only use, by name
// (mitcad#7410).
pub mod parameter_links;

// A projection of edges stored as splines that run on circles
// (mitcad#7442).
#[cfg(test)]
mod project_recognised_7442_tests;

/// Point ids that denote the same source join when ordering an offset.
pub type OffsetPointAliases = BTreeMap<EntityUid, EntityUid>;

/// Looks up entities of a sketch by id.
pub struct EntityIndex<'a> {
    by_id: BTreeMap<EntityUid, &'a Entity>,
}

impl<'a> EntityIndex<'a> {
    pub fn new(entities: &'a [Entity]) -> Self {
        Self {
            by_id: entities.iter().map(|e| (e.id, e)).collect(),
        }
    }

    pub fn get(&self, id: EntityUid) -> Option<&'a Entity> {
        self.by_id.get(&id).copied()
    }

    /// The position of a point.
    pub fn point(&self, id: EntityUid) -> Option<[f64; 2]> {
        match self.get(id)?.kind {
            EntityKind::Point { at } => Some(at),
            _ => None,
        }
    }
}
