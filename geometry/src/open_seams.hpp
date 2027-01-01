// SPDX-License-Identifier: MIT
#pragma once

// The merge of faces and edges after a boolean, beside a seam at which a
// surface's two ends lie apart (W-367). Internal to the geometry library.
//
// A pipe's side can be one B-spline that goes on past the full turn, by a
// millionth of it: its ends lie 0.00001 mm apart, so OCCT does not call it
// closed, though the face has its seam and is closed there. A point on that
// seam has two places in the surface's u and v. Two spline edges that OCCT's
// merge (ShapeUpgrade_UnifySameDomain) makes one get no curve in u and v from
// their pieces, but one projected from their 3D curve, and where it ends on
// the seam it can end at the wrong place, a full turn off: the face's outline
// is open there and the body not valid.

#include <optional>

#include <BOPAlgo_Operation.hxx>
#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepTools_History.hxx>
#include <NCollection_Map.hxx>
#include <Standard_Handle.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>

#include "unmerged_curves.hpp"

namespace mitcad::geometry::detail {

using KeptShapes = NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>;

// The far ends of the spline edges that end on such a seam: at these vertices
// the merge must not make two edges one, so that each edge at the seam keeps
// its own curve in u and v. Empty for a shape without such a seam, as nearly
// all are.
KeptShapes vertices_beside_open_seams(const TopoDS_Shape& shape);

// A boolean whose result is simplified as SimplifyResult() does it, `keep`
// left in it, which OCCT's own takes no list for, and which can take that back.
class KeepingOperation : public BRepAlgoAPI_BooleanOperation {
public:
  explicit KeepingOperation(BOPAlgo_Operation operation) {
    SetOperation(operation);
  }

  void simplify_result(const KeptShapes& keep);

  // The result and its history as they were before simplify_result, which
  // writes into the edges the two share (UnmergedCurves). For a merge that
  // threw or broke the result, whose shape is then not to be used.
  void undo_simplify();

  // Before undo_simplify: the result as it was made, and what the merge made
  // of it (null where the merge threw).
  const TopoDS_Shape& made() const { return m_made; }
  const occ::handle<BRepTools_History>& merge_history() const { return mySimplifierHistory; }

private:
  TopoDS_Shape m_made;
  occ::handle<BRepTools_History> m_made_history;
  std::optional<UnmergedCurves> m_curves;
};

} // namespace mitcad::geometry::detail
