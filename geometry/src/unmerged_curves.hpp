// SPDX-License-Identifier: MIT
#pragma once

// Undoing what OCCT's face merge writes into the result it is given
// (mitcad#7449, W-367). Internal to the geometry library.

#include <vector>

#include <BRep_CurveRepresentation.hxx>
#include <BRep_GCurve.hxx>
#include <BRep_TEdge.hxx>
#include <BRep_TVertex.hxx>
#include <Standard_Handle.hxx>
#include <TopoDS_Shape.hxx>

namespace mitcad::geometry::detail {

// The curves of a result's edges as they are before its faces are merged
// (mitcad#7449). The merge works on copies of the faces and edges it changes
// (SetSafeInputMode), but it heals each face whose edges it joined, and that
// moves the outlines of a face on a periodic surface by whole periods, each
// outline on its own and in place on the edges it shares with the result
// (ShapeFix_Wire::FixShifted). A fillet weld's bead has such a face on the
// pipe a branch stands on, a ring round the branch's foot over the line where
// the pipe's surface closes: the ring's outer outline was moved a turn away
// from its inner one, and neither the merged union nor the one it was made
// from was valid any more, though OCCT's union was right. restore() puts each
// edge's curves, their ranges and its tolerance back, and each vertex's
// tolerance: for a result whose merged form is not taken. (The merge replaces
// an edge's curve by a new one in the edge's list and leaves the old one as it
// is.)
class UnmergedCurves {
public:
  explicit UnmergedCurves(const TopoDS_Shape& shape);

  // Once; the merged result is then not to be used.
  void restore();
  bool restored() const { return m_restored; }

private:
  struct Curve {
    occ::handle<BRep_CurveRepresentation> curve;
    occ::handle<BRep_GCurve> ranged; // the same, where it has a range
    double first = 0.0;
    double last = 0.0;
  };
  struct Stored {
    occ::handle<BRep_TEdge> edge;
    double tolerance = 0.0;
    std::vector<Curve> curves;
  };
  struct Corner {
    occ::handle<BRep_TVertex> vertex;
    double tolerance = 0.0;
  };
  std::vector<Stored> m_edges;
  std::vector<Corner> m_vertices;
  bool m_restored = false;
};

} // namespace mitcad::geometry::detail
