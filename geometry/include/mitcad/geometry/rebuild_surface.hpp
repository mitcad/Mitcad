// SPDX-License-Identifier: MIT
#pragma once

// Rebuild Surface (mitcad#6976): B-spline faces of a surface body fitted
// again with fewer control points, or with a chosen degree and number of
// spans, within a tolerance. The input is not changed. Lengths are
// millimetres.

#include <string>
#include <vector>

#include <gp_Pnt.hxx>

#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/surfaces.hpp"

namespace mitcad::geometry {

// How the faces are rebuilt.
struct SurfaceRebuild {
  // The farthest a rebuilt face may lie from the face it was, more than 0.
  double tolerance = 0.02;
  // The degree both ways (kLeastRebuildDegree to kMostRebuildDegree) and
  // the spans each way (1 to kMostRebuildSpans); degree 0: automatic, the
  // fewest control points found within the tolerance.
  int degree = 0;
  int spans_u = 0;
  int spans_v = 0;
  // What a face keeps at its edges, so that it meets its neighbours as it
  // did, those of other bodies too: G0 its edges, G1 also its tangent
  // plane there, G2 also its curvature across them.
  Continuity continuity = Continuity::G1;
};

inline constexpr int kLeastRebuildDegree = 2;
inline constexpr int kMostRebuildDegree = 7;
inline constexpr int kMostRebuildSpans = 200;

// How far a rebuilt face's edges lie from the edges they were at most
// (within the tolerance too, when that is less), and what its tangent
// plane may turn (radians) and its curvature across change (a share of the
// larger one, or of 1 / the face's size where both are flatter) along them
// for a continuity to be kept: half of what the faces are sewn within, and
// half of what Continuity Analysis allows by default (edge_continuity.hpp),
// so that two rebuilt neighbours still meet.
inline constexpr double kRebuiltEdge = 5.0e-4;
inline constexpr double kRebuiltTurn = 8.5e-4;
inline constexpr double kRebuiltBending = 1.0e-2;

// What became of a face.
enum class RebuildOutcome {
  Rebuilt,
  OtherSurface, // no B-spline: it has no control points to reduce
  Fewest,       // it has the fewest control points a face can have
  NoneWithin,   // no fewer control points stay within the tolerance and keep the edges
};

struct RebuiltFace {
  std::string face; // its name
  RebuildOutcome outcome = RebuildOutcome::OtherSurface;
  // The control points along U and V, before and after (the same for a
  // face that stayed; 0 for another surface type).
  int before_u = 0;
  int before_v = 0;
  int after_u = 0;
  int after_v = 0;
  // The largest distance between the face as it was and as rebuilt,
  // measured between the two faces both ways, and where it is.
  double deviation = 0.0;
  gp_Pnt at;
};

struct RebuiltSurface {
  ShapePtr body;
  std::vector<RebuiltFace> faces; // of the faces asked for, in the body's order
};

// The surface body with its B-spline faces among `faces` (references;
// every face when empty) fitted again: over the same parameters, by least
// squares, their corners and the derivatives across their edges that the
// continuity asks held. The faces keep their names; the body's faces are
// sewn again. Faces of other surface types stay as they are, and so does,
// in the automatic way, a face for which no fewer control points will do.
//
// Refused in words (placed_error): a solid; a B-spline face that is not
// bounded by its surface's parameter range alone (a trimmed one); a face
// that the chosen degree and spans take past the tolerance or off its
// edges' continuity; and, in the automatic way, when no face could be
// rebuilt and not every one has the fewest control points already.
RebuiltSurface rebuild_surface(const Shape& body, const std::vector<std::string>& faces,
                               const SurfaceRebuild& rebuild);

} // namespace mitcad::geometry
