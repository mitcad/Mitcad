// SPDX-License-Identifier: MIT
// What is computed of a shape again and again, kept by the shape's content
// (content_cache.hpp, mitcad#1801).
#include "content_cache.hpp"

#include <ios>
#include <sstream>

#include <BRep_CurveRepresentation.hxx>
#include <BRep_TEdge.hxx>
#include <BRep_Tool.hxx>
#include <BinTools.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>

#include "history.hpp"

namespace mitcad::geometry::detail {
namespace {

// The bytes of `copy`, an InputCopy: the same geometry and topology with
// new shapes, whose flags (checked, modified, free) are the same however
// the shape was used.
std::string written(const TopoDS_Shape& copy) {
  std::ostringstream stream(std::ios::out | std::ios::binary);
  BinTools::Write(copy, stream, true, false, BinTools_FormatVersion_VERSION_4);
  return stream ? stream.str() : std::string();
}

// Takes from an edge of a copy its curves on other surfaces than `surface`
// and its continuity across them. An edge without a curve in space keeps
// all: OCCT reads its place from any of them.
void keep_curves_on(const occ::handle<Geom_Surface>& surface, BRep_TEdge& edge) {
  using Curves = NCollection_List<occ::handle<BRep_CurveRepresentation>>;
  Curves& curves = edge.ChangeCurves();
  bool in_space = false;
  for (const occ::handle<BRep_CurveRepresentation>& curve : curves) {
    in_space = in_space || (curve->IsCurve3D() && !curve->Curve3D().IsNull());
  }
  if (!in_space) {
    return;
  }
  for (Curves::Iterator it(curves); it.More();) {
    const occ::handle<BRep_CurveRepresentation>& curve = it.Value();
    // (A seam's pair of curves is a regularity too: asked first as a curve.)
    const bool elsewhere =
        curve->IsCurveOnSurface() ? curve->Surface() != surface : static_cast<bool>(curve->IsRegularity());
    if (elsewhere) {
      curves.Remove(it);
    } else {
      it.Next();
    }
  }
}

} // namespace

std::string shape_bytes(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return {};
  }
  try {
    OCC_CATCH_SIGNALS
    return written(InputCopy(shape).shape());
  } catch (const Standard_Failure&) {
    return {};
  }
}

std::string face_bytes(const TopoDS_Face& face) {
  if (face.IsNull()) {
    return {};
  }
  try {
    OCC_CATCH_SIGNALS
    // (The copy's edges hold copies of the lists of their curves: taking
    // from them leaves the face as it is.)
    const TopoDS_Shape copy = InputCopy(face).shape();
    TopLoc_Location location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(copy), location);
    if (!surface.IsNull()) {
      for (TopExp_Explorer it(copy, TopAbs_EDGE); it.More(); it.Next()) {
        const occ::handle<BRep_TEdge> edge = occ::down_cast<BRep_TEdge>(it.Current().TShape());
        if (!edge.IsNull()) {
          keep_curves_on(surface, *edge);
        }
      }
    }
    return written(copy);
  } catch (const Standard_Failure&) {
    return {};
  }
}

} // namespace mitcad::geometry::detail
