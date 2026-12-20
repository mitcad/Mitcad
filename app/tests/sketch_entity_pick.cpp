// SPDX-License-Identifier: MIT
// Where a click picks a sketch entity (the UI tests' "Sketch entity ... at"
// lines, MainWindow::inputActivated) and an edge without a curve
// (mitcad#5659, GitHub mitcad/Mitcad#1782): Extrude's start read a pick
// place from a sketch display edge that had neither a 3D curve nor a curve
// on a surface, and the kernel's exception aborted the app. Such an edge,
// alone or first in a text's compound, and a degenerated one, give no
// place and throw nothing; a curve, a curve only on a plane and a point
// give theirs; the places along a curve are tried in their order when the
// middle is covered; edgesHaveCurves tells such a shape from the others.
// Where that edge came from (mitcad#5725): a line shorter than the kernel's
// precision, which sketchLineEdge no longer builds.
#include "UnitTests.hpp"
#include "sketch/SketchEntityPick.hpp"

#include <cstdio>
#include <limits>
#include <optional>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_Plane.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* what, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_entity_pick.cpp:%d: check failed: %s\n", line, what);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::sketch::edgesHaveCurves;
using mitcad::sketch::sketchEntityPickPoint;

const auto everywhere = [](const gp_Pnt&) { return true; };

bool closeTo(const std::optional<gp_Pnt>& at, const gp_Pnt& wanted) {
  return at && at->Distance(wanted) <= 1e-9;
}

// An edge as the report's: its two ends, no curve of any kind.
TopoDS_Edge curvelessEdge() {
  BRep_Builder builder;
  TopoDS_Edge edge;
  builder.MakeEdge(edge);
  TopoDS_Vertex start = BRepBuilderAPI_MakeVertex(gp_Pnt(0.0, 0.0, 0.0)).Vertex();
  TopoDS_Vertex end = BRepBuilderAPI_MakeVertex(gp_Pnt(10.0, 0.0, 0.0)).Vertex();
  start.Orientation(TopAbs_FORWARD);
  end.Orientation(TopAbs_REVERSED);
  builder.Add(edge, start);
  builder.Add(edge, end);
  return edge;
}

void curvelessTests() {
  const TopoDS_Edge bare = curvelessEdge();
  CHECK(!edgesHaveCurves(bare));
  bool threw = false;
  std::optional<gp_Pnt> at;
  try {
    at = sketchEntityPickPoint(bare, everywhere);
  } catch (const Standard_Failure&) {
    threw = true;
  }
  CHECK(!threw);
  CHECK(!at);

  // A text's outline whose first edge has no curve: no place, no throw.
  BRep_Builder builder;
  TopoDS_Compound text;
  builder.MakeCompound(text);
  builder.Add(text, bare);
  builder.Add(text, BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 5.0, 0.0), gp_Pnt(10.0, 5.0, 0.0)).Edge());
  CHECK(!edgesHaveCurves(text));
  threw = false;
  try {
    at = sketchEntityPickPoint(text, everywhere);
  } catch (const Standard_Failure&) {
    threw = true;
  }
  CHECK(!threw);
  CHECK(!at);

  // A degenerated edge loses its 3D curve.
  TopoDS_Edge degenerated = BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(1.0, 0.0, 0.0)).Edge();
  builder.Degenerated(degenerated, true);
  CHECK(!edgesHaveCurves(degenerated));
  threw = false;
  try {
    at = sketchEntityPickPoint(degenerated, everywhere);
  } catch (const Standard_Failure&) {
    threw = true;
  }
  CHECK(!threw);
  CHECK(!at);

  // Nothing to pick: no place.
  CHECK(!sketchEntityPickPoint(TopoDS_Shape(), everywhere));
  CHECK(edgesHaveCurves(TopoDS_Shape()));
  TopoDS_Compound empty;
  builder.MakeCompound(empty);
  CHECK(!sketchEntityPickPoint(empty, everywhere));
}

void placeTests() {
  // A line from (0, 0, 0) to (10, 0, 0): its middle when nothing covers it.
  const TopoDS_Edge line = BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(10.0, 0.0, 0.0)).Edge();
  CHECK(edgesHaveCurves(line));
  CHECK(closeTo(sketchEntityPickPoint(line, everywhere), gp_Pnt(5.0, 0.0, 0.0)));
  // The middle covered: 40 % along.
  const auto notMiddle = [](const gp_Pnt& p) { return p.Distance(gp_Pnt(5.0, 0.0, 0.0)) > 1e-6; };
  CHECK(closeTo(sketchEntityPickPoint(line, notMiddle), gp_Pnt(4.0, 0.0, 0.0)));
  // Only beyond 75 % clear: 80 % along, the last tried.
  const auto farEnd = [](const gp_Pnt& p) { return p.X() > 7.5; };
  CHECK(closeTo(sketchEntityPickPoint(line, farEnd), gp_Pnt(8.0, 0.0, 0.0)));
  // Nothing clear: the middle.
  const auto nowhere = [](const gp_Pnt&) { return false; };
  CHECK(closeTo(sketchEntityPickPoint(line, nowhere), gp_Pnt(5.0, 0.0, 0.0)));

  // A curve only on a plane (no 3D curve): picked on it.
  const occ::handle<Geom_Plane> plane = new Geom_Plane(gp_Ax3());
  const occ::handle<Geom2d_Line> onPlane = new Geom2d_Line(gp_Pnt2d(0.0, 2.0), gp_Dir2d(1.0, 0.0));
  const TopoDS_Edge pcurveOnly = BRepBuilderAPI_MakeEdge(onPlane, plane, 0.0, 10.0).Edge();
  CHECK(edgesHaveCurves(pcurveOnly));
  CHECK(closeTo(sketchEntityPickPoint(pcurveOnly, everywhere), gp_Pnt(5.0, 2.0, 0.0)));

  // A point: its place.
  const TopoDS_Vertex point = BRepBuilderAPI_MakeVertex(gp_Pnt(1.0, 2.0, 3.0)).Vertex();
  CHECK(edgesHaveCurves(point));
  CHECK(closeTo(sketchEntityPickPoint(point, everywhere), gp_Pnt(1.0, 2.0, 3.0)));
}

// Where mitcad#5659's edge without a curve came from (mitcad#5725): a line
// whose ends are no farther apart than the kernel's precision (1e-7 mm),
// as a trim or a fillet leaves of a line whose ends met. The sketch display
// built its edge with the kernel's two-point edge maker, which made it a
// degenerated edge without a curve and reported it done; the display only
// left out lines up to 1e-9 mm long. sketchLineEdge builds no such edge.
void shortLineTests() {
  const gp_Pnt origin(0.0, 0.0, 0.0);
  // 50 nm along X: the kernel's own edge has no curve (if a later OCCT
  // keeps its line, this check is the one to change).
  const gp_Pnt close(5e-8, 0.0, 0.0);
  BRepBuilderAPI_MakeEdge raw(origin, close);
  CHECK(raw.IsDone());
  if (raw.IsDone()) {
    CHECK(BRep_Tool::Degenerated(raw.Edge()));
    CHECK(!edgesHaveCurves(raw.Edge()));
  }
  // The display's line: none, for that line and every shorter one.
  CHECK(mitcad::sketch::sketchLineEdge(origin, close).IsNull());
  CHECK(mitcad::sketch::sketchLineEdge(origin, gp_Pnt(1e-7, 0.0, 0.0)).IsNull());
  CHECK(mitcad::sketch::sketchLineEdge(origin, gp_Pnt(5e-9, 0.0, 0.0)).IsNull());
  CHECK(mitcad::sketch::sketchLineEdge(origin, origin).IsNull());
  const double notANumber = std::numeric_limits<double>::quiet_NaN();
  CHECK(mitcad::sketch::sketchLineEdge(origin, gp_Pnt(notANumber, 0.0, 0.0)).IsNull());
  // Just longer than the precision: a line with its curve, picked at its
  // middle.
  const TopoDS_Shape shortest = mitcad::sketch::sketchLineEdge(origin, gp_Pnt(0.0, 3e-7, 0.0));
  CHECK(!shortest.IsNull());
  CHECK(edgesHaveCurves(shortest));
  CHECK(closeTo(sketchEntityPickPoint(shortest, everywhere), gp_Pnt(0.0, 1.5e-7, 0.0)));
  // An ordinary line: its curve from end to end.
  const TopoDS_Shape line = mitcad::sketch::sketchLineEdge(gp_Pnt(1.0, 2.0, 0.0), gp_Pnt(11.0, 2.0, 0.0));
  CHECK(!line.IsNull() && line.ShapeType() == TopAbs_EDGE);
  CHECK(edgesHaveCurves(line));
  CHECK(closeTo(sketchEntityPickPoint(line, everywhere), gp_Pnt(6.0, 2.0, 0.0)));
}

} // namespace

int sketchEntityPickTests() {
  failures = 0;
  curvelessTests();
  placeTests();
  shortLineTests();
  return failures;
}
MITCAD_UNIT_TEST(sketchEntityPickTests);
