// SPDX-License-Identifier: MIT
#include "view/HiddenEdgeLines.hpp"

#include <limits>
#include <utility>

#include <BRep_Tool.hxx>
#include <Graphic3d_ArrayOfPoints.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_Group.hxx>
#include <NCollection_IndexedMap.hxx>
#include <Poly_Polygon3D.hxx>
#include <Poly_PolygonOnTriangulation.hxx>
#include <Poly_Triangulation.hxx>
#include <Prs3d_Drawer.hxx>
#include <Prs3d_LineAspect.hxx>
#include <Prs3d_PointAspect.hxx>
#include <StdPrs_WFShape.hxx>
#include <TopExp.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>

#include "view/AnchoredDashes.hpp"
#include "view/ViewEdges.hpp"

namespace mitcad {

namespace {

// An edge's polyline where it is located: its own 3D polygon (a copy of
// ViewEdges carries the view's one), else the view's polyline of its curve
// (an edge drawn as it is), else its polygon on a mesh (a mesh body's).
// Nothing for a degenerated edge or one without any of them.
std::vector<gp_Pnt> edgePolyline(const TopoDS_Edge& edge) {
  std::vector<gp_Pnt> points;
  if (BRep_Tool::Degenerated(edge)) {
    return points;
  }
  TopLoc_Location location;
  occ::handle<Poly_Polygon3D> polygon = BRep_Tool::Polygon3D(edge, location);
  if (polygon.IsNull()) {
    polygon = viewEdgePolygon(edge); // already where the edge is located
    location = TopLoc_Location();
  }
  if (!polygon.IsNull()) {
    const NCollection_Array1<gp_Pnt>& nodes = polygon->Nodes();
    points.reserve(static_cast<std::size_t>(nodes.Length()));
    for (int i = nodes.Lower(); i <= nodes.Upper(); ++i) {
      points.push_back(location.IsIdentity() ? nodes(i) : nodes(i).Transformed(location.Transformation()));
    }
    return points;
  }
  occ::handle<Poly_PolygonOnTriangulation> onMesh;
  occ::handle<Poly_Triangulation> mesh;
  BRep_Tool::PolygonOnTriangulation(edge, onMesh, mesh, location);
  if (onMesh.IsNull() || mesh.IsNull()) {
    return points;
  }
  points.reserve(static_cast<std::size_t>(onMesh->NbNodes()));
  for (int i = 1; i <= onMesh->NbNodes(); ++i) {
    const int node = onMesh->Node(i);
    if (node < 1 || node > mesh->NbNodes()) {
      continue;
    }
    const gp_Pnt point = mesh->Node(node);
    points.push_back(location.IsIdentity() ? point : point.Transformed(location.Transformation()));
  }
  return points;
}

} // namespace

HiddenEdgeLines::HiddenEdgeLines(const TopoDS_Shape& drawn) : AIS_Shape(drawn) {
  if (drawn.IsNull()) {
    return;
  }
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(drawn, TopAbs_EDGE, edges);
  m_polylines.reserve(static_cast<std::size_t>(edges.Extent()));
  for (int i = 1; i <= edges.Extent(); ++i) {
    std::vector<gp_Pnt> polyline = edgePolyline(TopoDS::Edge(edges(i)));
    if (polyline.size() < 2) {
      continue;
    }
    m_length += polylineLength(polyline);
    m_polylines.push_back(std::move(polyline));
  }
}

bool HiddenEdgeLines::setPeriod(double period) {
  const double capped = cappedDashPeriod(period, m_length, kHiddenDashesMax);
  if (capped == m_period) {
    return false;
  }
  m_period = capped;
  return true;
}

void HiddenEdgeLines::Compute(const occ::handle<PrsMgr_PresentationManager>&,
                              const occ::handle<Prs3d_Presentation>& presentation, const int) {
  m_pieces = 0;
  const occ::handle<Prs3d_Drawer>& drawer = Attributes();
  std::vector<gp_Pnt> segments;
  for (const std::vector<gp_Pnt>& polyline : m_polylines) {
    appendAnchoredDashes(polyline, m_period, kHiddenDashOn, segments);
  }
  if (!segments.empty() && segments.size() <= static_cast<std::size_t>(std::numeric_limits<int>::max())) {
    occ::handle<Graphic3d_ArrayOfSegments> lines = new Graphic3d_ArrayOfSegments(static_cast<int>(segments.size()));
    for (const gp_Pnt& point : segments) {
      lines->AddVertex(point);
    }
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(drawer->WireAspect()->Aspect());
    group->AddPrimitiveArray(lines);
    m_pieces = segments.size() / 2;
  }
  // The free vertices, as the edges' presentation draws them in sight.
  const occ::handle<Graphic3d_ArrayOfPoints> vertices = StdPrs_WFShape::AddVertexes(Shape(), drawer->VertexDrawMode());
  if (!vertices.IsNull()) {
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(drawer->PointAspect()->Aspect());
    group->AddPrimitiveArray(vertices);
  }
}

} // namespace mitcad
