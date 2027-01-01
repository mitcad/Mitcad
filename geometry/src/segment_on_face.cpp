// SPDX-License-Identifier: MIT
#include "mitcad/geometry/segment_on_face.hpp"

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>

namespace mitcad::geometry {
namespace {

// How far from the face a place still is on it, mm.
constexpr double kOnFace = 1e-6;

std::optional<bool> place_on_face(const TopoDS_Shape& faces, const gp_Pnt& at) {
  const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(at).Vertex();
  const BRepExtrema_DistShapeShape distance(vertex, faces);
  if (!distance.IsDone()) {
    return std::nullopt;
  }
  return distance.Value() <= kOnFace;
}

} // namespace

std::optional<bool> segment_on_face(const TopoDS_Shape& faces, const gp_Pnt& a, const gp_Pnt& b) {
  try {
    TopExp_Explorer pieces(faces, TopAbs_FACE);
    if (!pieces.More()) {
      return std::nullopt;
    }
    for (; pieces.More(); pieces.Next()) {
      TopLoc_Location location;
      if (BRep_Tool::Surface(TopoDS::Face(pieces.Current()), location).IsNull()) {
        return std::nullopt; // a mesh body's triangles
      }
    }
    // The ends first: they say no at once for most segments that leave it.
    for (const gp_Pnt& end : {a, b}) {
      const std::optional<bool> on = place_on_face(faces, end);
      if (!on || !*on) {
        return on;
      }
    }
    const double length = a.Distance(b);
    if (length <= kOnFace) {
      return true;
    }
    BRepBuilderAPI_MakeEdge edge(a, b);
    if (!edge.IsDone()) {
      return std::nullopt;
    }
    NCollection_List<TopoDS_Shape> object;
    NCollection_List<TopoDS_Shape> tool;
    object.Append(edge.Edge());
    for (TopExp_Explorer face(faces, TopAbs_FACE); face.More(); face.Next()) {
      tool.Append(face.Current());
    }
    BRepAlgoAPI_Common common;
    common.SetArguments(object);
    common.SetTools(tool);
    common.SetNonDestructive(true); // the model's face stays as it is
    common.SetFuzzyValue(kOnFace);
    common.Build();
    if (!common.IsDone() || common.HasErrors()) {
      return std::nullopt;
    }
    // What of the segment is on the face, as long as the segment: an end may
    // be over the boundary by the tolerance.
    GProp_GProps on;
    BRepGProp::LinearProperties(common.Shape(), on);
    return on.Mass() >= length - 4.0 * kOnFace;
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

} // namespace mitcad::geometry
