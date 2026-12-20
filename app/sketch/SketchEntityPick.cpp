// SPDX-License-Identifier: MIT
// Where a click picks a sketch entity, whether its edges have curves
// (mitcad#5659) and a sketch line's edge (mitcad#5725): see
// SketchEntityPick.hpp.
#include "SketchEntityPick.hpp"

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepLib.hxx>
#include <BRep_Tool.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>

namespace mitcad::sketch {

bool edgesHaveCurves(const TopoDS_Shape& shape) {
  if (shape.IsNull()) {
    return true;
  }
  for (TopExp_Explorer edges(shape, TopAbs_EDGE); edges.More(); edges.Next()) {
    if (!BRep_Tool::IsGeometric(TopoDS::Edge(edges.Current()))) {
      return false;
    }
  }
  return true;
}

std::optional<gp_Pnt> sketchEntityPickPoint(const TopoDS_Shape& shape,
                                            const std::function<bool(const gp_Pnt&)>& clear) {
  if (shape.IsNull()) {
    return std::nullopt;
  }
  try {
    if (shape.ShapeType() == TopAbs_VERTEX) {
      return BRep_Tool::Pnt(TopoDS::Vertex(shape));
    }
    // A text is a compound of its outline edges: its first edge picks it.
    const TopExp_Explorer edges(shape, TopAbs_EDGE);
    if (!edges.More()) {
      return std::nullopt;
    }
    const TopoDS_Edge& edge = TopoDS::Edge(edges.Current());
    // An edge with neither a 3D curve nor a curve on a surface: the
    // adaptor below would throw (mitcad#5659).
    if (!BRep_Tool::IsGeometric(edge)) {
      return std::nullopt;
    }
    const BRepAdaptor_Curve curve(edge);
    const double first = curve.FirstParameter();
    const double last = curve.LastParameter();
    gp_Pnt at = curve.Value((first + last) / 2.0);
    for (const double fraction : {0.4, 0.6, 0.3, 0.7, 0.2, 0.8}) {
      if (!clear || clear(at)) {
        break;
      }
      const gp_Pnt other = curve.Value(first + (last - first) * fraction);
      if (clear(other)) {
        at = other;
      }
    }
    return at;
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

TopoDS_Shape sketchLineEdge(const gp_Pnt& start, const gp_Pnt& end) {
  // Not `<=`: a point that is not finite gives no distance either.
  if (!(start.Distance(end) > BRepLib::Precision())) {
    return TopoDS_Shape();
  }
  BRepBuilderAPI_MakeEdge maker(start, end);
  if (!maker.IsDone()) {
    return TopoDS_Shape();
  }
  const TopoDS_Edge& edge = maker.Edge();
  // Longer than the precision the kernel keeps its line, as checked here.
  return edgesHaveCurves(edge) ? TopoDS_Shape(edge) : TopoDS_Shape();
}

} // namespace mitcad::sketch
