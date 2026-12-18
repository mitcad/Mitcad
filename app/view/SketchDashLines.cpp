// SPDX-License-Identifier: MIT
#include "view/SketchDashLines.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <utility>

#include <AIS_DisplayMode.hxx>
#include <BRepAdaptor_Curve.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Graphic3d_ArrayOfPoints.hxx>
#include <Graphic3d_ArrayOfSegments.hxx>
#include <Graphic3d_Group.hxx>
#include <Precision.hxx>
#include <Prs3d_Drawer.hxx>
#include <Prs3d_LineAspect.hxx>
#include <Prs3d_PointAspect.hxx>
#include <Standard_Failure.hxx>
#include <StdPrs_WFShape.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Wire.hxx>

#include "view/HiddenEdgeLines.hpp"

namespace mitcad {

SketchDashLines::SketchDashLines(const TopoDS_Shape& shape) : SketchEntityShape(shape) {}

bool SketchDashLines::setDash(SketchDash dash, double insetShare) {
  const double share = insetShare > 0.0 && std::isfinite(insetShare) ? insetShare : 0.0;
  if (dash == m_dash && (dash == SketchDash::Solid || share == m_insetShare)) {
    m_insetShare = share;
    return false;
  }
  m_dash = dash;
  m_insetShare = share;
  return true;
}

bool SketchDashLines::setPeriod(double period) {
  if (period == m_period) {
    return false;
  }
  m_period = period;
  return m_dash != SketchDash::Solid;
}

void SketchDashLines::appendEdge(const TopoDS_Edge& edge, Run& run) {
  std::vector<gp_Pnt> points = edgePolyline(edge);
  if (points.size() < 2) {
    return;
  }
  // Along the wire: a reversed edge's polyline from its last point.
  if (edge.Orientation() == TopAbs_REVERSED) {
    std::reverse(points.begin(), points.end());
  }
  std::vector<double> along(points.size(), 0.0);
  for (std::size_t i = 1; i < points.size(); ++i) {
    along[i] = along[i - 1] + points[i - 1].Distance(points[i]);
  }
  // The edge's own length (its chords fall short of a curve's), so that
  // the overlay, which measures the sketch's curve, cuts the same pieces.
  try {
    const BRepAdaptor_Curve curve(edge);
    scaleAlong(along, GCPnts_AbscissaPoint::Length(curve));
  } catch (const Standard_Failure&) {
    // No curve to measure (a mesh's edge): its polyline's length.
  }
  const double offset = run.along.empty() ? 0.0 : run.along.back();
  // The edge's first point is the run's last one.
  const std::size_t skip = run.points.empty() ? 0 : 1;
  for (std::size_t i = skip; i < points.size(); ++i) {
    run.points.push_back(points[i]);
    run.along.push_back(offset + along[i]);
  }
}

void SketchDashLines::addRun(Run&& run) {
  if (run.points.size() < 2 || !(run.along.back() > 0.0)) {
    return;
  }
  run.closed = run.points.size() > 2 && run.points.front().Distance(run.points.back()) <= Precision::Confusion();
  m_runs.push_back(std::move(run));
}

void SketchDashLines::makeRuns() {
  if (m_runsMade) {
    return;
  }
  m_runsMade = true;
  const TopoDS_Shape& shape = Shape();
  if (shape.IsNull()) {
    return;
  }
  for (TopExp_Explorer wires(shape, TopAbs_WIRE); wires.More(); wires.Next()) {
    const TopoDS_Wire& wire = TopoDS::Wire(wires.Current());
    Run run;
    bool chained = false;
    for (BRepTools_WireExplorer edges(wire); edges.More(); edges.Next()) {
      appendEdge(edges.Current(), run);
      chained = true;
    }
    if (chained) {
      addRun(std::move(run));
      continue;
    }
    // Edges that do not chain: each a run.
    for (TopExp_Explorer edges(wire, TopAbs_EDGE); edges.More(); edges.Next()) {
      Run own;
      appendEdge(TopoDS::Edge(edges.Current()), own);
      addRun(std::move(own));
    }
  }
  for (TopExp_Explorer edges(shape, TopAbs_EDGE, TopAbs_WIRE); edges.More(); edges.Next()) {
    Run run;
    appendEdge(TopoDS::Edge(edges.Current()), run);
    addRun(std::move(run));
  }
}

std::size_t SketchDashLines::dashSegments(std::vector<gp_Pnt>& segments) {
  makeRuns();
  const double inset = m_insetShare * m_period;
  std::vector<std::vector<gp_Pnt>> pieces;
  for (const Run& run : m_runs) {
    const double length = run.along.back();
    const std::vector<DashSpan> spans =
        insetDashSpans(sketchDashSpans(m_dash, length, m_period, run.closed), inset, length);
    cutAlong(
        run.points, run.along, spans,
        [](const gp_Pnt& a, const gp_Pnt& b, double t) { return gp_Pnt(a.XYZ() + (b.XYZ() - a.XYZ()) * t); },
        pieces);
  }
  // Each piece's segments, none without length (a wide line's quad needs a
  // direction).
  for (const std::vector<gp_Pnt>& piece : pieces) {
    for (std::size_t i = 1; i < piece.size(); ++i) {
      if (piece[i - 1].SquareDistance(piece[i]) > 0.0) {
        segments.push_back(piece[i - 1]);
        segments.push_back(piece[i]);
      }
    }
  }
  return pieces.size();
}

void SketchDashLines::computeSegments(std::vector<gp_Pnt>& segments) {
  // What its wireframe draws (Compute below) for its sketch batch
  // (mitcad#5257): a solid line's polylines, else its pattern's pieces.
  m_pieces = 0;
  if (m_dash == SketchDash::Solid) {
    SketchEntityShape::computeSegments(segments);
    return;
  }
  const std::size_t before = segments.size();
  const std::size_t pieces = dashSegments(segments);
  if (segments.size() > before) {
    m_pieces = pieces;
  }
}

void SketchDashLines::Compute(const occ::handle<PrsMgr_PresentationManager>& manager,
                              const occ::handle<Prs3d_Presentation>& presentation, const int mode) {
  if (mode == kBatchedMode) {
    // Drawn by its sketch batch (mitcad#5257): what it draws taken there.
    SketchEntityShape::Compute(manager, presentation, mode);
    return;
  }
  m_pieces = 0;
  if (m_dash == SketchDash::Solid || mode != AIS_WireFrame) {
    AIS_Shape::Compute(manager, presentation, mode);
    return;
  }
  std::vector<gp_Pnt> segments;
  const std::size_t pieces = dashSegments(segments);
  const occ::handle<Prs3d_Drawer>& drawer = Attributes();
  if (!segments.empty() && segments.size() <= static_cast<std::size_t>(std::numeric_limits<int>::max())) {
    occ::handle<Graphic3d_ArrayOfSegments> lines = new Graphic3d_ArrayOfSegments(static_cast<int>(segments.size()));
    for (const gp_Pnt& point : segments) {
      lines->AddVertex(point);
    }
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(drawer->WireAspect()->Aspect());
    group->AddPrimitiveArray(lines);
    m_pieces = pieces;
  }
  // The free vertices, as AIS_Shape draws them.
  const occ::handle<Graphic3d_ArrayOfPoints> points = StdPrs_WFShape::AddVertexes(Shape(), drawer->VertexDrawMode());
  if (!points.IsNull()) {
    const occ::handle<Graphic3d_Group> group = presentation->NewGroup();
    group->SetGroupPrimitivesAspect(drawer->PointAspect()->Aspect());
    group->AddPrimitiveArray(points);
  }
}

} // namespace mitcad
