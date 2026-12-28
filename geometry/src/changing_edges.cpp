// SPDX-License-Identifier: MIT
#include "changing_edges.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <map>
#include <memory>
#include <utility>

#include <BRepAdaptor_Curve.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepTools_ReShape.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <Precision.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt2d.hxx>

#include "vanishing_split.hpp"

namespace mitcad::geometry::detail {
namespace {

using Ancestors =
    NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

// How far two copies of one curve may lie apart at a parameter (mm, or the
// surface's own units for a curve on a face): copies are the same numbers.
constexpr double kSameCurve = 1.0e-9;
// The parameters two curves are compared at.
constexpr int kCompared = 9;
// Beyond a vertex's own tolerance, how far it may lie from a split point (mm).
constexpr double kAtPoint = 1.0e-6;

// Whether the curves run through the same points at the same parameters from
// `first` to `last`, both there.
template <class Curve>
bool same_curve(const occ::handle<Curve>& a, const occ::handle<Curve>& b, double first, double last) {
  if (a.IsNull() || b.IsNull()) {
    return false;
  }
  const auto reaches = [&](const occ::handle<Curve>& curve) {
    return curve->IsPeriodic() || (curve->FirstParameter() <= first + Precision::PConfusion() &&
                                   curve->LastParameter() >= last - Precision::PConfusion());
  };
  if (!reaches(a) || !reaches(b)) {
    return false;
  }
  if (a == b) {
    return true;
  }
  for (int i = 0; i < kCompared; ++i) {
    const double t = first + (last - first) * i / (kCompared - 1);
    if (a->Value(t).Distance(b->Value(t)) > kSameCurve) {
      return false;
    }
  }
  return true;
}

// The edge (forward) that `before` and `after` (forward, `before` ending at
// the vertex `after` starts at) are the pieces of, or null where they are not
// two pieces of one edge between the same two faces.
TopoDS_Edge whole_edge(const TopoDS_Edge& before, const TopoDS_Edge& after, const Ancestors& edge_faces) {
  double first = 0.0;
  double at_before = 0.0;
  double at_after = 0.0;
  double last = 0.0;
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(before, first, at_before);
  const occ::handle<Geom_Curve> other = BRep_Tool::Curve(after, at_after, last);
  if (std::abs(at_before - at_after) > Precision::PConfusion() || !same_curve(curve, other, first, last)) {
    return {};
  }
  const NCollection_List<TopoDS_Shape>& faces = edge_faces.FindFromKey(before);
  const NCollection_List<TopoDS_Shape>& others = edge_faces.FindFromKey(after);
  if (faces.Extent() != 2 || others.Extent() != 2) {
    return {};
  }
  for (const TopoDS_Shape& shape : faces) {
    if (!shape.IsSame(others.First()) && !shape.IsSame(others.Last())) {
      return {};
    }
    const TopoDS_Face& face = TopoDS::Face(shape);
    double from = 0.0;
    double to = 0.0;
    const occ::handle<Geom2d_Curve> on = BRep_Tool::CurveOnSurface(before, face, from, to);
    const occ::handle<Geom2d_Curve> other_on = BRep_Tool::CurveOnSurface(after, face, from, to);
    if (BRep_Tool::IsClosed(before, face) || BRep_Tool::IsClosed(after, face) ||
        !same_curve(on, other_on, first, last)) {
      return {};
    }
  }
  const TopoDS_Vertex start = TopExp::FirstVertex(before);
  const TopoDS_Vertex end = TopExp::LastVertex(after);
  if (start.IsNull() || end.IsNull()) {
    return {};
  }
  BRep_Builder builder;
  TopoDS_Edge whole = TopoDS::Edge(before.EmptyCopied());
  whole.Orientation(TopAbs_FORWARD);
  builder.Add(whole, start.Oriented(TopAbs_FORWARD));
  builder.Add(whole, end.Oriented(TopAbs_REVERSED));
  builder.Range(whole, first, last);
  builder.UpdateEdge(whole, std::max(BRep_Tool::Tolerance(before), BRep_Tool::Tolerance(after)));
  return whole;
}

// The shape with the two edges that end at `point` joined, `faces` moved to
// their images; false where no two pieces of one edge end there.
bool join_at(TopoDS_Shape& shape, std::vector<TopoDS_Shape>& faces, const gp_Pnt& point) {
  Ancestors vertex_edges;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_VERTEX, TopAbs_EDGE, vertex_edges);
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(shape, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  for (int i = 1; i <= vertex_edges.Extent(); ++i) {
    const TopoDS_Vertex& vertex = TopoDS::Vertex(vertex_edges.FindKey(i));
    const NCollection_List<TopoDS_Shape>& edges = vertex_edges.FindFromIndex(i);
    if (edges.Extent() != 2 ||
        BRep_Tool::Pnt(vertex).Distance(point) > BRep_Tool::Tolerance(vertex) + kAtPoint) {
      continue;
    }
    TopoDS_Edge before = TopoDS::Edge(edges.First().Oriented(TopAbs_FORWARD));
    TopoDS_Edge after = TopoDS::Edge(edges.Last().Oriented(TopAbs_FORWARD));
    if (BRep_Tool::Degenerated(before) || BRep_Tool::Degenerated(after)) {
      continue;
    }
    if (!TopExp::LastVertex(before).IsSame(vertex) || !TopExp::FirstVertex(after).IsSame(vertex)) {
      std::swap(before, after);
    }
    if (!TopExp::LastVertex(before).IsSame(vertex) || !TopExp::FirstVertex(after).IsSame(vertex)) {
      continue;
    }
    const TopoDS_Edge whole = whole_edge(before, after, edge_faces);
    if (whole.IsNull()) {
      continue;
    }
    const occ::handle<BRepTools_ReShape> reshape = new BRepTools_ReShape();
    reshape->Replace(before, whole);
    reshape->Remove(after);
    const TopoDS_Shape joined = reshape->Apply(shape);
    if (joined.IsNull()) {
      return false;
    }
    std::vector<TopoDS_Shape> images;
    for (const TopoDS_Shape& face : faces) {
      images.push_back(reshape->Value(face));
      if (images.back().IsNull()) {
        return false;
      }
    }
    shape = joined;
    faces = std::move(images);
    return true;
  }
  return false;
}

} // namespace

ChangingEdges split_changing_edges(const Shape& body, const std::set<int>& removed, std::string* why) {
  ChangingEdges out;
  Ancestors edge_faces;
  TopExp::MapShapesAndUniqueAncestors(body.occt(), TopAbs_EDGE, TopAbs_FACE, edge_faces);
  std::map<int, std::vector<double>> at;
  std::vector<gp_Pnt> points;
  for (int e = 0; e < body.edge_count(); ++e) {
    const TopoDS_Edge& edge = body.edge(e);
    if (BRep_Tool::Degenerated(edge) || !edge_faces.Contains(edge)) {
      continue;
    }
    const NCollection_List<TopoDS_Shape>& faces = edge_faces.FindFromKey(edge);
    if (faces.Extent() != 2 || removed.count(body.face_index(faces.First())) > 0 ||
        removed.count(body.face_index(faces.Last())) > 0) {
      continue;
    }
    std::vector<double> parameters =
        vanishing_parameters(edge, TopoDS::Face(faces.First()), TopoDS::Face(faces.Last()));
    if (parameters.empty()) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    for (const double t : parameters) {
      points.push_back(curve.Value(t));
    }
    at[e] = std::move(parameters);
  }
  if (at.empty()) {
    return out;
  }
  std::vector<TopoDS_Shape> images;
  ShapePtr shape = with_edges_split(body, at, images, why);
  if (!shape) {
    return out;
  }
  for (const int f : removed) {
    const int index = shape->face_index(images[static_cast<std::size_t>(f)]);
    if (index < 0) {
      if (why != nullptr) {
        *why = "a removed face is not on the split body";
      }
      return out;
    }
    out.removed.insert(index);
  }
  out.shape = std::move(shape);
  out.points = std::move(points);
  return out;
}

ShapePtr changing_edges_joined(const ShapePtr& wall, const std::vector<gp_Pnt>& points) {
  if (!wall || points.empty()) {
    return wall;
  }
  try {
    OCC_CATCH_SIGNALS
    TopoDS_Shape shape = wall->occt();
    std::vector<TopoDS_Shape> faces;
    for (int f = 0; f < wall->face_count(); ++f) {
      faces.push_back(wall->face(f));
    }
    bool any = false;
    for (const gp_Pnt& point : points) {
      any = join_at(shape, faces, point) || any;
    }
    if (!any || !BRepCheck_Analyzer(shape).IsValid()) {
      return wall;
    }
    std::vector<Shape::NamedFace> named;
    for (int f = 0; f < wall->face_count(); ++f) {
      named.push_back({faces[static_cast<std::size_t>(f)], wall->face_names(f)});
    }
    const std::shared_ptr<Shape> joined = std::make_shared<Shape>(shape, named);
    joined->copy_notes(*wall);
    return joined;
  } catch (const Standard_Failure&) {
    return wall;
  }
}

} // namespace mitcad::geometry::detail
