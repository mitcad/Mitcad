// SPDX-License-Identifier: MIT
// Measure's wire over the view (mitcad#2989, view/MeasurementWire.hpp): an
// ordinary distance is a line with two end marks, between model vertices
// as between sketch points; a point that is not finite gets no line. A
// wire with an edge without a curve (the edge OCCT's curve adaptor throws
// on) is drawn and logged from its usable parts, never thrown: the edge is
// left out, and the log counts what it could not read.
#include "UnitTests.hpp"
#include "view/MeasurementWire.hpp"

#include <cstdio>
#include <limits>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRep_Builder.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Pnt.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "measurement_wire.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

int edgeCount(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer edges(shape, TopAbs_EDGE); edges.More(); edges.Next()) {
    ++count;
  }
  return count;
}

// The vertices on no edge: the end marks.
int markCount(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer vertices(shape, TopAbs_VERTEX, TopAbs_EDGE); vertices.More(); vertices.Next()) {
    ++count;
  }
  return count;
}

TopoDS_Compound dimension(const gp_Pnt& p, const gp_Pnt& q) {
  TopoDS_Compound drawn;
  BRep_Builder builder;
  builder.MakeCompound(drawn);
  mitcad::addMeasurementDimension(builder, drawn, p, q);
  return drawn;
}

// An edge between two vertices without a 3D curve or a curve on a surface.
TopoDS_Edge edgeWithoutCurve() {
  BRep_Builder builder;
  TopoDS_Edge edge;
  builder.MakeEdge(edge);
  TopoDS_Vertex start = BRepBuilderAPI_MakeVertex(gp_Pnt(0, 0, 0)).Vertex();
  TopoDS_Vertex end = BRepBuilderAPI_MakeVertex(gp_Pnt(10, 0, 0)).Vertex();
  start.Orientation(TopAbs_FORWARD);
  end.Orientation(TopAbs_REVERSED);
  builder.Add(edge, start);
  builder.Add(edge, end);
  return edge;
}

// Two model vertices 120 mm apart, and two sketch points as the sketch
// test's corners: a line and two marks, the line's ends in the log.
void ordinaryDistances() {
  const TopoDS_Compound vertices = dimension(gp_Pnt(0, 0, 0), gp_Pnt(120, 0, 0));
  CHECK(edgeCount(vertices) == 1);
  CHECK(markCount(vertices) == 2);
  int marks = -1;
  CHECK(mitcad::measurementWireLines(vertices, marks) == QStringLiteral("from 0.000,0.000,0.000 to 120.000,0.000,0.000"));
  CHECK(marks == 2);
  int leftOut = -1;
  const TopoDS_Shape usable = mitcad::usableMeasurementWire(vertices, leftOut);
  CHECK(leftOut == 0);
  CHECK(usable.IsSame(vertices));

  const TopoDS_Compound points = dimension(gp_Pnt(-60, -35, 0), gp_Pnt(60, -35, 0));
  CHECK(mitcad::measurementWireLines(points, marks) ==
        QStringLiteral("from -60.000,-35.000,0.000 to 60.000,-35.000,0.000"));
  CHECK(marks == 2);
  CHECK(!mitcad::measurementSegment(gp_Pnt(-60, -35, 0), gp_Pnt(60, -35, 0)).IsNull());
}

// A point that is not finite: no line; the other point's mark.
void pointsNotFinite() {
  const double nan = std::numeric_limits<double>::quiet_NaN();
  const double inf = std::numeric_limits<double>::infinity();
  const TopoDS_Compound one = dimension(gp_Pnt(1, 2, 3), gp_Pnt(nan, 0, 0));
  CHECK(edgeCount(one) == 0);
  CHECK(markCount(one) == 1);
  const TopoDS_Compound none = dimension(gp_Pnt(inf, 0, 0), gp_Pnt(0, nan, 0));
  CHECK(edgeCount(none) == 0);
  CHECK(markCount(none) == 0);
  CHECK(mitcad::measurementSegment(gp_Pnt(0, 0, 0), gp_Pnt(inf, 0, 0)).IsNull());
}

// The reported case's path: an edge without a curve in the wire.
void edgeWithoutCurveLeftOut() {
  const TopoDS_Edge bare = edgeWithoutCurve();
  // The failure the viewer met: OCCT's curve adaptor throws on it.
  bool threw = false;
  try {
    const BRepAdaptor_Curve curve(bare);
    (void)curve;
  } catch (const Standard_Failure&) {
    threw = true;
  }
  CHECK(threw);
  CHECK(!mitcad::usableWireEdge(bare));

  TopoDS_Compound wire = dimension(gp_Pnt(0, 0, 0), gp_Pnt(120, 0, 0));
  BRep_Builder builder;
  builder.Add(wire, bare);
  int marks = -1;
  bool logThrew = false;
  QString lines;
  try {
    lines = mitcad::measurementWireLines(wire, marks);
  } catch (const Standard_Failure&) {
    logThrew = true;
  }
  CHECK(!logThrew);
  CHECK(lines == QStringLiteral("from 0.000,0.000,0.000 to 120.000,0.000,0.000; 1 unusable edges"));
  CHECK(marks == 2);

  int leftOut = -1;
  const TopoDS_Shape usable = mitcad::usableMeasurementWire(wire, leftOut);
  CHECK(leftOut == 1);
  CHECK(!usable.IsNull());
  CHECK(edgeCount(usable) == 1);
  CHECK(markCount(usable) == 2);
  CHECK(mitcad::measurementWireLines(usable, marks) == QStringLiteral("from 0.000,0.000,0.000 to 120.000,0.000,0.000"));
  CHECK(marks == 2);

  // Nothing usable: nothing to draw.
  TopoDS_Compound only;
  builder.MakeCompound(only);
  builder.Add(only, bare);
  CHECK(mitcad::usableMeasurementWire(only, leftOut).IsNull());
  CHECK(leftOut == 1);
  CHECK(mitcad::measurementWireLines(TopoDS_Shape(), marks) == QStringLiteral("none"));
  CHECK(marks == 0);
}

int measurementWireTests() {
  ordinaryDistances();
  pointsNotFinite();
  edgeWithoutCurveLeftOut();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(measurementWireTests);
