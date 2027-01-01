// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): the curve
//! tools: Intersection Curve, Helix Curve, a surface Helix, Isoparametric
//! Curve, Blend Curve, 3D Equation Curve, Curve on Face and Offset Curve.
//!
//! Split from `features-profile` so that cargo compiles the two in
//! parallel (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

// Intersection Curve: a 3D curve from two sketches, a path (mitcad#1405).
mod intersection_curve_tests;
// The curve tools: Helix Curve, Intersection Curve of faces and bodies, a
// surface Helix of sketch curves (mitcad#1777).
mod curve_tools_tests;
// Isoparametric Curve: a face's u or v curves as 3D curves (mitcad#2522).
mod isoparametric_curve_tests;
// Blend Curve: a 3D curve between two sketch curve ends (mitcad#3116).
mod blend_curve_tests;
// Blend Curve from the ends of model edges (mitcad#3118).
mod blend_curve_edges_3118_tests;
// 3D Equation Curve: a feature curve of formulas x(t), y(t), z(t)
// (mitcad#3222).
mod equation_curve_3222_tests;
// A 3D Equation Curve that crosses itself refused as a Pipe or Sweep
// path or a Loft rail (mitcad#3513).
mod equation_curve_crossing_3513_tests;
// The same through a Move's copy or a projected sketch curve, and a Pipe
// wider than the curve comes to itself (mitcad#3579).
mod equation_curve_paths_3579_tests;
// The near pass along a part of a Pipe's path, and a Sweep whose profile
// is wider around the path than the curve comes to itself (mitcad#3590).
mod equation_curve_parts_3590_tests;
// Curve on Face, Offset Curve and an Intersection Curve of a plane and a
// body (mitcad#3532).
mod curves_on_faces_3532_tests;
// Composite Curve: curves of sketches, edges and curve features joined
// into one curve (mitcad#3866).
mod composite_curve_3866_tests;
// Composite Curve as a Loft's rail and center line, Pattern on Path's
// path, a Sweep's rails and in Intersect; the join tolerance's two sides,
// a crossing and ends too close to tell (mitcad#3904).
mod composite_curve_consumers_3904_tests;
// Blend Curve from open edges of surface bodies (mitcad#4096).
mod blend_curve_free_edges_4096_tests;
// Curve on Face edited like a spline, its ends held Coincident, Tangent or
// Curvature at other curves (mitcad#4145).
mod curve_on_face_ends_4145_tests;
// Curve Through Points: a spline or a straight path with corner radii
// through construction points, without a sketch (mitcad#4130).
mod curve_through_points_4130_tests;
// Curve on Face's ends at curves and points of another component, linked
// through the occurrence they were picked at (mitcad#4183).
mod curve_on_face_linked_ends_4183_tests;
// Project and the Sketch tab's Blend Curve take open edges of surface
// bodies (mitcad#4138).
mod project_free_edge_4138_tests;
// Blend Curve from the ends of curve features: a Helix Curve's start, a
// moved one's, a growing one's pieces (mitcad#4332).
mod blend_curve_feature_ends_4332_tests;
// Curve on Face's preview reports where its held ends lie, for the panel's
// markers of the first and the last point (mitcad#4413).
mod curve_on_face_held_ends_4413_tests;
// Curve on Face across several faces meeting at edges, one curve
// (mitcad#4640).
mod curve_on_faces_4640_tests;
// A Curve on Face over several faces carried through Copy, Move to
// Component, Save as Component, Reparent, Replace Component and Reorient
// Design (mitcad#4725).
mod curve_on_faces_carried_4725_tests;
// Projected Curve: sketch curves projected onto faces or bodies along the
// sketch's normal or a picked direction, one way or both (mitcad#4962).
mod projected_curve_4962_tests;
// Straight curve features as lines, points and sketch circles for
// Coordinate System, and its Y Axis (mitcad#5478).
mod frame_picks_5478_tests;
// An Intersection Curve in several runs apart: kept in order, one kept by a
// Keep Point, refused in words where one curve is needed (mitcad#6788).
mod intersection_curve_runs_6788_tests;
// Projected Curve normal to the faces, each point to its nearest, and curve
// features as its curves (mitcad#6977).
mod projected_curve_normal_6977_tests;
// Silhouette Curve: where faces turn away from a direction or have a draft
// angle along it, joined over their shared edges (mitcad#7003).
mod silhouette_curve_7003_tests;
// Blend Curve and Curve on Face at either end of each open run of a curve in
// several runs apart (mitcad#8128).
mod curve_runs_8128_tests;
// A Helix Curve cut back from its ends, each measured in one of four ways
// (mitcad#8169).
mod helix_setbacks_8169_tests;
