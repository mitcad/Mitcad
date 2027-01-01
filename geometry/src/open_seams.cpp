// SPDX-License-Identifier: MIT
#include "open_seams.hpp"

#include <cmath>

#include <BRepAdaptor_Curve.hxx>
#include <BRepTools_History.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_CurveType.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Precision.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_XY.hxx>

namespace mitcad::geometry::detail {

namespace {

// Whether the face's surface meets itself along the edge without being closed
// there by its own word: the edge's two curves in u and v lie most of the
// surface's range apart. Never so on a periodic surface.
bool meets_at_open_ends(const TopoDS_Edge& edge, const TopoDS_Face& face) {
  if (!BRep_Tool::IsClosed(edge, face)) {
    return false;
  }
  double first = 0.0;
  double last = 0.0;
  const occ::handle<Geom2d_Curve> one = BRep_Tool::CurveOnSurface(edge, face, first, last);
  const occ::handle<Geom2d_Curve> two =
      BRep_Tool::CurveOnSurface(TopoDS::Edge(edge.Reversed()), face, first, last);
  if (one.IsNull() || two.IsNull()) {
    return false;
  }
  const gp_XY apart = one->Value(first).XY() - two->Value(first).XY();
  TopLoc_Location at;
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face, at);
  while (const auto trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  return std::abs(apart.X()) > std::abs(apart.Y())
             ? std::abs(apart.X()) > 0.5 * (u1 - u0) && !surface->IsUClosed()
             : std::abs(apart.Y()) > 0.5 * (v1 - v0) && !surface->IsVClosed();
}

// Whether the merge would make a spline of this edge and the next one (it
// joins lines and circles as such, with their pieces' curves in u and v).
bool is_spline(const TopoDS_Edge& edge) {
  if (BRep_Tool::Degenerated(edge)) {
    return false;
  }
  const BRepAdaptor_Curve curve(edge);
  return (curve.GetType() == GeomAbs_BSplineCurve || curve.GetType() == GeomAbs_BezierCurve) && curve.NbPoles() > 2;
}

} // namespace

KeptShapes vertices_beside_open_seams(const TopoDS_Shape& shape) {
  KeptShapes keep;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    KeptShapes on_seam;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      if (meets_at_open_ends(edge, face)) {
        for (TopExp_Explorer v(edge, TopAbs_VERTEX); v.More(); v.Next()) {
          on_seam.Add(v.Current());
        }
      }
    }
    if (on_seam.IsEmpty()) {
      continue;
    }
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      TopoDS_Vertex from;
      TopoDS_Vertex to;
      TopExp::Vertices(edge, from, to);
      if (from.IsNull() || to.IsNull() || on_seam.Contains(from) == on_seam.Contains(to) || !is_spline(edge)) {
        continue;
      }
      keep.Add(on_seam.Contains(from) ? to : from);
    }
  }
  return keep;
}

void KeepingOperation::simplify_result(const KeptShapes& keep) {
  if (HasErrors()) {
    return;
  }
  m_made = myShape;
  m_curves.emplace(myShape);
  if (!myHistory.IsNull()) {
    m_made_history = new BRepTools_History(*myHistory);
  }
  if (keep.IsEmpty()) {
    SimplifyResult();
    return;
  }
  // (BRepAlgoAPI_BuilderAlgo::SimplifyResult, with the shapes to keep)
  ShapeUpgrade_UnifySameDomain unify(myShape, true, true, true);
  unify.SetLinearTolerance(myFuzzyValue);
  unify.SetAngularTolerance(Precision::Angular());
  unify.SetSafeInputMode(myNonDestructive);
  unify.AllowInternalEdges(false);
  unify.KeepShapes(keep);
  unify.Build();
  myShape = unify.Shape();
  mySimplifierHistory = unify.History();
  if (myFillHistory) {
    myHistory->Merge(mySimplifierHistory);
  }
}

void KeepingOperation::undo_simplify() {
  if (!m_curves || m_curves->restored()) {
    return;
  }
  m_curves->restore();
  myShape = m_made;
  myHistory = m_made_history;
  mySimplifierHistory.Nullify();
}

} // namespace mitcad::geometry::detail
