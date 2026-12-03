// SPDX-License-Identifier: MIT
#include "view/MeasurementWire.hpp"

#include <cmath>
#include <vector>

#include <QStringList>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Surface.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>

namespace mitcad {

namespace {

// A number of a measurement guide's log: three decimals, never "-0.000".
QString wireNumber(double value) { return QString::number(std::abs(value) < 5e-4 ? 0.0 : value, 'f', 3); }

QString wirePoint(const gp_Pnt& p) {
  return QStringLiteral("%1,%2,%3").arg(wireNumber(p.X()), wireNumber(p.Y()), wireNumber(p.Z()));
}

// Whether a vertex has a point and it is finite.
bool usableVertex(const TopoDS_Vertex& vertex) {
  try {
    return !vertex.IsNull() && finitePoint(BRep_Tool::Pnt(vertex));
  } catch (const Standard_Failure&) {
    return false;
  }
}

bool finiteParameter(double value) { return std::isfinite(value) && !Precision::IsInfinite(value); }

} // namespace

bool finitePoint(const gp_Pnt& p) { return std::isfinite(p.X()) && std::isfinite(p.Y()) && std::isfinite(p.Z()); }

TopoDS_Edge measurementSegment(const gp_Pnt& p, const gp_Pnt& q) {
  if (!finitePoint(p) || !finitePoint(q) || p.Distance(q) <= Precision::Confusion()) {
    return TopoDS_Edge();
  }
  try {
    BRepBuilderAPI_MakeEdge maker(p, q);
    if (!maker.IsDone()) {
      return TopoDS_Edge();
    }
    const TopoDS_Edge edge = maker.Edge();
    return usableWireEdge(edge) ? edge : TopoDS_Edge();
  } catch (const Standard_Failure&) {
    return TopoDS_Edge();
  }
}

void addMeasurementDimension(BRep_Builder& builder, TopoDS_Compound& drawn, const gp_Pnt& p, const gp_Pnt& q) {
  const TopoDS_Edge line = measurementSegment(p, q);
  if (!line.IsNull()) {
    builder.Add(drawn, line);
    builder.Add(drawn, BRepBuilderAPI_MakeVertex(p).Vertex());
    builder.Add(drawn, BRepBuilderAPI_MakeVertex(q).Vertex());
  } else if (finitePoint(p)) {
    // A zero distance: one mark where the points coincide.
    builder.Add(drawn, BRepBuilderAPI_MakeVertex(p).Vertex());
  } else if (finitePoint(q)) {
    builder.Add(drawn, BRepBuilderAPI_MakeVertex(q).Vertex());
  }
}

bool usableWireEdge(const TopoDS_Edge& edge) {
  if (edge.IsNull()) {
    return false;
  }
  try {
    if (BRep_Tool::Degenerated(edge)) {
      return false;
    }
    double first = 0.0;
    double last = 0.0;
    TopLoc_Location location;
    if (BRep_Tool::Curve(edge, location, first, last).IsNull()) {
      occ::handle<Geom2d_Curve> pcurve;
      occ::handle<Geom_Surface> surface;
      BRep_Tool::CurveOnSurface(edge, pcurve, surface, location, first, last);
      if (pcurve.IsNull() || surface.IsNull()) {
        return false;
      }
    }
    if (!finiteParameter(first) || !finiteParameter(last) || !(last > first)) {
      return false;
    }
    const BRepAdaptor_Curve curve(edge);
    return finitePoint(curve.Value(curve.FirstParameter())) && finitePoint(curve.Value(curve.LastParameter()));
  } catch (const Standard_Failure&) {
    return false;
  }
}

TopoDS_Shape usableMeasurementWire(const TopoDS_Shape& shape, int& leftOut) {
  leftOut = 0;
  if (shape.IsNull()) {
    return shape;
  }
  std::vector<TopoDS_Shape> kept;
  for (TopExp_Explorer edges(shape, TopAbs_EDGE); edges.More(); edges.Next()) {
    if (usableWireEdge(TopoDS::Edge(edges.Current()))) {
      kept.push_back(edges.Current());
    } else {
      ++leftOut;
    }
  }
  for (TopExp_Explorer vertices(shape, TopAbs_VERTEX, TopAbs_EDGE); vertices.More(); vertices.Next()) {
    if (usableVertex(TopoDS::Vertex(vertices.Current()))) {
      kept.push_back(vertices.Current());
    } else {
      ++leftOut;
    }
  }
  if (leftOut == 0) {
    return shape;
  }
  if (kept.empty()) {
    return TopoDS_Shape();
  }
  TopoDS_Compound usable;
  BRep_Builder builder;
  builder.MakeCompound(usable);
  for (const TopoDS_Shape& part : kept) {
    builder.Add(usable, part);
  }
  return usable;
}

QString measurementWireLines(const TopoDS_Shape& shape, int& marks) {
  QStringList lines;
  marks = 0;
  if (shape.IsNull()) {
    return QStringLiteral("none");
  }
  int others = 0;
  int unusable = 0;
  for (TopExp_Explorer edges(shape, TopAbs_EDGE); edges.More(); edges.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(edges.Current());
    if (!usableWireEdge(edge)) {
      ++unusable;
      continue;
    }
    try {
      const BRepAdaptor_Curve curve(edge);
      if (curve.GetType() != GeomAbs_Line) {
        ++others;
        continue;
      }
      lines << QStringLiteral("from %1 to %2")
                   .arg(wirePoint(curve.Value(curve.FirstParameter())), wirePoint(curve.Value(curve.LastParameter())));
    } catch (const Standard_Failure&) {
      ++unusable;
    }
  }
  if (others > 0) {
    lines << QStringLiteral("%1 other edges").arg(others);
  }
  if (unusable > 0) {
    lines << QStringLiteral("%1 unusable edges").arg(unusable);
  }
  for (TopExp_Explorer vertices(shape, TopAbs_VERTEX, TopAbs_EDGE); vertices.More(); vertices.Next()) {
    ++marks;
  }
  return lines.isEmpty() ? QStringLiteral("none") : lines.join(QStringLiteral("; "));
}

} // namespace mitcad
