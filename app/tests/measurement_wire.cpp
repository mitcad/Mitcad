// SPDX-License-Identifier: MIT
// Measure's wire over the view (mitcad#2989, view/MeasurementWire.hpp): an
// ordinary distance is a line with two end marks, between model vertices
// as between sketch points; coincident and nearly coincident points are a
// zero distance with one mark; a point that is not finite gets no line. A
// wire with an edge without a curve (the edge OCCT's curve adaptor throws
// on) is drawn and logged from its usable parts, never thrown: the edge,
// an infinite one and a vertex off every finite coordinate are left out,
// and the log counts what it could not read.
#include "UnitTests.hpp"
#include "view/MeasurementWire.hpp"

#include <cstdio>
#include <limits>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRep_Builder.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_Plane.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Lin.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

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

// A zero distance: one mark, no line, also where the points are a
// fraction of OCCT's confusion distance apart.
void coincidentPoints() {
  const TopoDS_Compound same = dimension(gp_Pnt(10, 20, 30), gp_Pnt(10, 20, 30));
  CHECK(edgeCount(same) == 0);
  CHECK(markCount(same) == 1);
  int marks = -1;
  CHECK(mitcad::measurementWireLines(same, marks) == QStringLiteral("none"));
  CHECK(marks == 1);

  const TopoDS_Compound nearly = dimension(gp_Pnt(10, 20, 30), gp_Pnt(10 + 5e-8, 20, 30));
  CHECK(edgeCount(nearly) == 0);
  CHECK(markCount(nearly) == 1);
  CHECK(mitcad::measurementSegment(gp_Pnt(10, 20, 30), gp_Pnt(10 + 5e-8, 20, 30)).IsNull());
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

// An infinite line and a mark off every finite coordinate are left out
// too; an edge with only a curve on a surface stays.
void otherUnusableParts() {
  const TopoDS_Edge infinite = BRepBuilderAPI_MakeEdge(gp_Lin(gp::Origin(), gp::DX())).Edge();
  CHECK(!mitcad::usableWireEdge(infinite));

  const occ::handle<Geom_Plane> plane = new Geom_Plane(gp_Pln());
  const occ::handle<Geom2d_Line> line = new Geom2d_Line(gp_Pnt2d(0, 0), gp_Dir2d(1, 0));
  const TopoDS_Edge onSurface = BRepBuilderAPI_MakeEdge(line, plane, 0.0, 10.0).Edge();
  CHECK(mitcad::usableWireEdge(onSurface));

  TopoDS_Compound wire = dimension(gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 25));
  BRep_Builder builder;
  TopoDS_Vertex lost;
  builder.MakeVertex(lost, gp_Pnt(std::numeric_limits<double>::quiet_NaN(), 0, 0), 1e-7);
  builder.Add(wire, lost);
  builder.Add(wire, infinite);
  int leftOut = -1;
  const TopoDS_Shape usable = mitcad::usableMeasurementWire(wire, leftOut);
  CHECK(leftOut == 2);
  CHECK(edgeCount(usable) == 1);
  CHECK(markCount(usable) == 2);
}

int measurementWireTests() {
  ordinaryDistances();
  coincidentPoints();
  pointsNotFinite();
  edgeWithoutCurveLeftOut();
  otherUnusableParts();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(measurementWireTests);
