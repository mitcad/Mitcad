// SPDX-License-Identifier: MIT
#pragma once

// Why a boolean's result is invalid, in words (mitcad#3157). OCCT's checker
// names what is wrong (a face's outline that does not close, two outlines
// of a face that cross each other, a shell that faces the wrong way); the
// boolean says it in words and, where it can tell from how the result and
// its operands lie, what made it so:
//   - a body that came to the operation with an edge far off its faces
//     (its tolerance above kWidenedOperand), the tool body within that
//     tolerance of it: an earlier step left the body so (a variable
//     rounding ended at a notch), and the faces' crossings are lost in it;
//   - the result's edges widened far beyond the modelling tolerance: the
//     tool body meets the body so closely or at so shallow an angle (a
//     wall thinner than the tolerance left beside a hole) that the
//     geometry kernel widened the edges where they meet until they cover
//     each other, and the faces there no longer fit together;
//   - the tool body runs along the seam of a body's face within kAlongSeam
//     (tool_along_seam): OCCT takes the seam for an edge lying on the
//     tool's face and builds the faces on both sides of it wrong, where the
//     same cut with the seam turned away is right (looked at before the
//     widened edges below, which it leaves where it does; the boolean
//     first makes such an operation again with the seam of a face that
//     goes round an axis moved away from the tool, moved_seams.hpp,
//     mitcad#3678, and says this only where that fails too; a notch
//     crossing a spline plate's side 1e-6 mm past its closing point,
//     refused so since mitcad#3620, is built since port patch 3638);
//   - the face it is about closes on itself (a cylinder, a torus, the side
//     of a closed outline's extrusion) and the tool body meets its seam or
//     comes within kNearSeam of it: the crossing lies on or right beside
//     the line where the face's surface closes, where the face's outline
//     then does not close up or crosses itself.
// Where neither holds, the words say what is wrong with the result and no
// more. The checker's finding, the widened tolerance and the distance go
// to the detail; the place is painted.

#include <functional>
#include <string>
#include <vector>

#include <TopoDS_Shape.hxx>

#include "util.hpp"

namespace mitcad::geometry::detail {

// A result's edge or vertex tolerance (mm) above which, and above ten times
// the operands' largest and the fuzzy value the operation was made with
// (which widens tolerances up to it on purpose), the result's edges count
// as widened.
inline constexpr double kWidenedTolerance = 1e-3;

// How near (mm) the tool body comes to a face's seam to be said to meet it
// there: the import's geometric tolerance (mitcad#224).
inline constexpr double kNearSeam = 1e-2;

// An edge tolerance (mm) of an operand above which an earlier step left the
// edge far off its faces (as inflated_vertices takes a vertex's).
inline constexpr double kWidenedOperand = 1.0;

// How near (mm) the tool body runs along a face's seam for the geometry
// kernel to fail there: twenty times its modelling tolerance
// (Precision::Confusion()). In the stress corpus a hole leaving a wall of
// 1e-7 mm on a rounded cylinder's seam and notches 1e-6 mm clear of a
// spline plate's seam were refused; the hole leaving 1e-4 mm and the
// notches 1e-5 mm clear cut.
inline constexpr double kAlongSeam = 2e-6;

// The steps at which a seam's points are tried against the tool body.
inline constexpr int kSeamSteps = 32;

// The cause of `finding` in the result `result` of a boolean of `inputs`
// (the operands as the operation got them, the tool body last) made with
// the fuzzy value `fuzzy` (0 for an exact one).
InvalidCause invalid_boolean_cause(const CheckFinding& finding, const TopoDS_Shape& result,
                                   const std::vector<TopoDS_Shape>& inputs, double fuzzy = 0.0);

// (mitcad#4249) The share of the smallest operand's size (the diagonal of
// its box) above which a vertex tolerance of a boolean's result is out of
// all proportion to the bodies.
inline constexpr double kStretchedShare = 0.1;

// The largest vertex tolerance of a boolean's result `result` of
// `operands` made with the fuzzy value `fuzzy` (0 for an exact one) where
// it is out of all proportion to them, else 0: above kStretchedShare of the
// smallest operand's size and above kWidenedTolerance, ten times the
// operands' largest vertex and edge tolerances and ten times the fuzzy
// value. Such a vertex joins corners that lie far apart into one, and the
// checker passes it (mitcad#4249: a box notch flush with the top of an
// extruded spline merged its four top corners into one vertex of 150 mm
// tolerance, the top face left with two edges; the shell of it then did
// not close up).
double stretched_vertex(const TopoDS_Shape& result, const std::vector<TopoDS_Shape>& operands, double fuzzy = 0.0);

// For the traces: the face `finding` is about, with its surface's type, its
// range and area and every edge's ends in the face's parameters and in space
// (an end that does not meet the next edge's start is where its wire is
// open), a line at a time to `tell`. Nothing where it is about no face.
void tell_finding(const CheckFinding& finding, const std::function<void(const std::string&)>& tell);

// For the traces: the edges of `shape` that one face alone uses, where it is
// open, with their ends; the first twelve and how many more there are.
void tell_free_edges(const TopoDS_Shape& shape, const std::function<void(const std::string&)>& tell);
// (mitcad#4417) What is wrong with an operation's result in words, from the
// checker's `finding` alone (as a boolean's refusal says it where it can
// tell no cause: "an edge of the result does not lie on its faces"), and
// the place to paint: for an operation that has no operands to look at
// (a fillet whose result the checker rejects was refused with the bare
// "fillet produced an invalid shape"). Empty words where the checker's
// status has none of its own.
InvalidCause invalid_result_cause(const CheckFinding& finding);

} // namespace mitcad::geometry::detail
