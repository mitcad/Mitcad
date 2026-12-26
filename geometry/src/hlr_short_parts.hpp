// SPDX-License-Identifier: MIT
#pragma once

class HLRAlgo_EdgeStatus;
class HLRBRep_Algo;

namespace mitcad::geometry::detail {

// The shortest part of a circle's, an ellipse's or another periodic curve's
// edge the exact hidden-line removal's result is drawn from, in the curve's
// parameter (radians on a circle). OCCT builds a part as an edge of the whole
// curve (HLRBRep::MakeEdge, BRepLib_MakeEdge2d) and takes one shorter than
// 1e-7, or one whose end lies before its start, for a whole turn
// (ElCLib::AdjustPeriodic); twice that here, for the rounding of moving its
// ends into the curve's period.
constexpr double kShortestPart = 2e-7;

// The seen parts of the edge not longer than `shortest` joined to the hidden
// ones beside them, and the hidden parts not longer than it to the seen ones
// beside them. False when there are none: the status is then as it was.
bool join_short_parts(HLRAlgo_EdgeStatus& status, double shortest = kShortestPart);

// The short parts of the algorithm's edges on periodic curves joined to those
// beside them, after hiding and before its lines are extracted (mitcad#6790).
// Where an edge runs along the boundary of the face hiding it (a plate's
// rounded corner seen square: the far side's arc behind the near side's), the
// hiding ends a rounding error before or after the edge's end and leaves a
// part of no length there, which the extraction then drew as a whole circle.
// An edge no longer than that itself is not drawn. Returns the edges changed.
int join_short_parts(const HLRBRep_Algo& algo);

} // namespace mitcad::geometry::detail
