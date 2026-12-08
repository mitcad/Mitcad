// SPDX-License-Identifier: MIT
// Measure's sketch curves (mitcad#3702, framework/MeasureCurves.hpp): a
// line's and a reversed line's Start, End and direction, and their angle in
// a sketch; an arc over 180 degrees with its sweep and its ends; a full
// circle closed; an elliptical arc's radii and ends; a spline's end
// tangents along Start to End; a polyline's ends; the circle a pick stands
// for, none for edges of two circles; a tilted sketch's frame, where an
// occurrence places it, turning directions without moving them; and the
// chain rules: an open chain's order and its ends oriented by the picked
// curve, a loop from the picked curve on, a branch or a gap not ordered,
// and a 3D sketch's chain through shared point ids that stops at a branch
// and ignores ends that only lie at one place.
#include "UnitTests.hpp"
#include "framework/MeasureCurves.hpp"

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRep_Builder.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Ellipse.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax2.hxx>
#include <gp_Elips.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "measure_curves.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

constexpr double kPi = 3.141592653589793;

bool same(const gp_Pnt& a, const gp_Pnt& b) { return a.Distance(b) < 1e-9; }
bool same(const std::optional<gp_Pnt>& a, const gp_Pnt& b) { return a && same(*a, b); }
bool along(const std::optional<gp_Dir>& d, const gp_Dir& expected) {
  return d && d->IsEqual(expected, 1e-9);
}
bool equal(double a, double b) { return std::abs(a - b) < 1e-9; }

void lines() {
  const auto facts = mitcad::measureCurveFacts(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 0), gp_Pnt(3, 4, 0)).Edge());
  CHECK(facts && facts->kind == mitcad::MeasureCurveKind::Line);
  CHECK(facts && !facts->closed && equal(facts->length, 5.0));
  CHECK(facts && same(facts->start, gp_Pnt(0, 0, 0)) && same(facts->end, gp_Pnt(3, 4, 0)));
  CHECK(facts && along(facts->startDirection, gp_Dir(0.6, 0.8, 0)) && along(facts->endDirection, gp_Dir(0.6, 0.8, 0)));
  // A reversed line: from its own start, pointing back; its angle past 180.
  const auto reversed = mitcad::measureCurveFacts(BRepBuilderAPI_MakeEdge(gp_Pnt(3, 4, 0), gp_Pnt(0, 0, 0)).Edge());
  CHECK(reversed && same(reversed->start, gp_Pnt(3, 4, 0)) && same(reversed->end, gp_Pnt(0, 0, 0)));
  CHECK(reversed && along(reversed->startDirection, gp_Dir(-0.6, -0.8, 0)));
  CHECK(equal(mitcad::sketchLineAngle(gp_Vec(0.6, 0.8, 0)), std::atan2(0.8, 0.6) * 180.0 / kPi));
  CHECK(equal(mitcad::sketchLineAngle(gp_Vec(-0.6, -0.8, 0)), 180.0 + std::atan2(0.8, 0.6) * 180.0 / kPi));
  CHECK(equal(mitcad::sketchLineAngle(gp_Vec(0, -1, 0)), 270.0));
  CHECK(equal(mitcad::sketchLineAngle(gp_Vec(1, -1e-14, 0)), 0.0));
  CHECK(equal(mitcad::sketchLineAngle(gp_Vec(0, 0, 1)), 0.0));
}

void circles() {
  const Handle(Geom_Circle) circle = new Geom_Circle(gp_Ax2(gp_Pnt(1, 2, 0), gp_Dir(0, 0, 1)), 5.0);
  // An arc over 180 degrees: 270 of them from 0.
  const auto arc = mitcad::measureCurveFacts(BRepBuilderAPI_MakeEdge(circle, 0.0, 1.5 * kPi).Edge());
  CHECK(arc && arc->kind == mitcad::MeasureCurveKind::Circle && !arc->closed);
  CHECK(arc && equal(arc->sweep, 1.5 * kPi) && equal(arc->radius, 5.0) && same(arc->center, gp_Pnt(1, 2, 0)));
  CHECK(arc && same(arc->start, gp_Pnt(6, 2, 0)) && same(arc->end, gp_Pnt(1, -3, 0)));
  CHECK(arc && along(arc->startDirection, gp_Dir(0, 1, 0)) && along(arc->endDirection, gp_Dir(1, 0, 0)));
  CHECK(arc && equal(arc->length, 5.0 * 1.5 * kPi));
  const auto full = mitcad::measureCurveFacts(BRepBuilderAPI_MakeEdge(circle).Edge());
  CHECK(full && full->closed && !full->start && !full->startDirection && equal(full->sweep, 2.0 * kPi));
  // The circle a pick stands for: the edge's, also of a compound of edges
  // on one circle, none of edges of two circles or of a line.
  CHECK(mitcad::circleOf(BRepBuilderAPI_MakeEdge(circle, 0.0, 1.0).Edge()).has_value());
  BRep_Builder builder;
  TopoDS_Compound halves;
  builder.MakeCompound(halves);
  builder.Add(halves, BRepBuilderAPI_MakeEdge(circle, 0.0, kPi).Edge());
  builder.Add(halves, BRepBuilderAPI_MakeEdge(circle, kPi, 2.0 * kPi).Edge());
  const auto one = mitcad::circleOf(halves);
  CHECK(one && same(one->Location(), gp_Pnt(1, 2, 0)));
  TopoDS_Compound two;
  builder.MakeCompound(two);
  builder.Add(two, BRepBuilderAPI_MakeEdge(circle, 0.0, kPi).Edge());
  builder.Add(two, BRepBuilderAPI_MakeEdge(gp_Circ(gp_Ax2(gp_Pnt(20, 0, 0), gp_Dir(0, 0, 1)), 5.0)).Edge());
  CHECK(!mitcad::circleOf(two));
  CHECK(!mitcad::circleOf(BRepBuilderAPI_MakeEdge(gp_Pnt(0, 0, 0), gp_Pnt(1, 0, 0)).Edge()));
}

void ellipses() {
  const Handle(Geom_Ellipse) ellipse = new Geom_Ellipse(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 8.0, 3.0);
  const auto arc = mitcad::measureCurveFacts(BRepBuilderAPI_MakeEdge(ellipse, 0.0, kPi / 2.0).Edge());
  CHECK(arc && arc->kind == mitcad::MeasureCurveKind::Ellipse && !arc->closed);
  CHECK(arc && equal(arc->majorRadius, 8.0) && equal(arc->minorRadius, 3.0));
  CHECK(arc && same(arc->start, gp_Pnt(8, 0, 0)) && same(arc->end, gp_Pnt(0, 3, 0)));
  const auto whole = mitcad::measureCurveFacts(BRepBuilderAPI_MakeEdge(ellipse).Edge());
  CHECK(whole && whole->closed && !whole->start);
}

void splines() {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles.SetValue(1, gp_Pnt(0, 0, 0));
  poles.SetValue(2, gp_Pnt(10, 10, 0));
  poles.SetValue(3, gp_Pnt(20, -10, 0));
  poles.SetValue(4, gp_Pnt(30, 0, 5));
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 1.0);
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities.SetValue(1, 4);
  multiplicities.SetValue(2, 4);
  const Handle(Geom_BSplineCurve) spline = new Geom_BSplineCurve(poles, knots, multiplicities, 3);
  const auto facts = mitcad::measureCurveFacts(BRepBuilderAPI_MakeEdge(spline).Edge());
  CHECK(facts && facts->kind == mitcad::MeasureCurveKind::Spline && !facts->closed);
  CHECK(facts && same(facts->start, gp_Pnt(0, 0, 0)) && same(facts->end, gp_Pnt(30, 0, 5)));
  // The clamped ends' tangents run along the first and the last legs, the
  // one arriving at End too.
  CHECK(facts && along(facts->startDirection, gp_Dir(1, 1, 0)));
  CHECK(facts && along(facts->endDirection, gp_Dir(10, 10, 5)));
}

void polylines() {
  BRepBuilderAPI_MakePolygon polygon;
  polygon.Add(gp_Pnt(0, 0, 0));
  polygon.Add(gp_Pnt(1, 0, 0));
  polygon.Add(gp_Pnt(1, 1, 0));
  const auto facts = mitcad::measureCurveFacts(polygon.Wire());
  CHECK(facts && facts->kind == mitcad::MeasureCurveKind::Polyline && !facts->closed);
  CHECK(facts && equal(facts->length, 2.0));
  CHECK(facts && same(facts->start, gp_Pnt(0, 0, 0)) && same(facts->end, gp_Pnt(1, 1, 0)));
  CHECK(facts && !facts->startDirection);
  CHECK(!mitcad::measureCurveFacts(BRepBuilderAPI_MakeVertex(gp_Pnt(0, 0, 0)).Vertex()));
  CHECK(!mitcad::measureCurveFacts(TopoDS_Shape()));
}

void frames() {
  // A sketch on a plane turned 30 degrees about X, its occurrence moved by
  // (100, 0, 0): its X along the design's, its Y up the slope.
  const double c = std::cos(kPi / 6.0);
  const double s = std::sin(kPi / 6.0);
  gp_Trsf placement;
  placement.SetTranslation(gp_Vec(100, 0, 0));
  const mitcad::MeasureFrame frame =
      mitcad::sketchMeasureFrame(gp_Pnt(0, 0, 0), gp_Vec(1, 0, 0), gp_Vec(0, -s, c), placement);
  CHECK(frame.sketch);
  // The sketch's point (10, 20) lies at (110, 20 cos 30, 20 sin 30).
  CHECK(same(frame.point(gp_Pnt(110, 20 * c, 20 * s)), gp_Pnt(10, 20, 0)));
  // A direction turns without moving.
  CHECK(frame.direction(gp_Vec(0, c, s)).IsEqual(gp_Vec(0, 1, 0), 1e-9, 1e-9));
  const auto axes = frame.axes();
  CHECK(axes[0].IsEqual(gp_Vec(1, 0, 0), 1e-9, 1e-9));
  CHECK(axes[1].IsEqual(gp_Vec(0, c, s), 1e-9, 1e-9));
  CHECK(axes[2].IsEqual(gp_Vec(0, -s, c), 1e-9, 1e-9));
  // The design's own: nothing changes.
  const mitcad::MeasureFrame design;
  CHECK(!design.sketch && same(design.point(gp_Pnt(1, 2, 3)), gp_Pnt(1, 2, 3)));
  // Axes that make no frame: the design's.
  CHECK(!mitcad::sketchMeasureFrame(gp_Pnt(), gp_Vec(0, 0, 1), gp_Vec(0, 0, 1), gp_Trsf()).sketch);
}

void chains() {
  using Link = mitcad::MeasureChainLink;
  // Three connected lines p1-p2, p3-p2 (drawn the other way), p3-p4.
  const std::vector<Link> open = {{QStringLiteral("c1"), QStringLiteral("p1"), QStringLiteral("p2")},
                                  {QStringLiteral("c2"), QStringLiteral("p3"), QStringLiteral("p2")},
                                  {QStringLiteral("c3"), QStringLiteral("p3"), QStringLiteral("p4")}};
  auto order = mitcad::orderMeasureChain(open, QStringLiteral("c1"));
  CHECK(order.ordered && !order.loop);
  CHECK(order.curves == QStringList({QStringLiteral("c1"), QStringLiteral("c2"), QStringLiteral("c3")}));
  CHECK(order.start == QStringLiteral("p1") && order.end == QStringLiteral("p4"));
  // Picked by its middle line, passed from its own start (p3) to its end
  // (p2): the chain runs the other way.
  order = mitcad::orderMeasureChain(open, QStringLiteral("c2"));
  CHECK(order.curves == QStringList({QStringLiteral("c3"), QStringLiteral("c2"), QStringLiteral("c1")}));
  CHECK(order.start == QStringLiteral("p4") && order.end == QStringLiteral("p1"));
  // A loop of four, from the picked curve on.
  const std::vector<Link> loop = {{QStringLiteral("c1"), QStringLiteral("p1"), QStringLiteral("p2")},
                                  {QStringLiteral("c2"), QStringLiteral("p2"), QStringLiteral("p3")},
                                  {QStringLiteral("c3"), QStringLiteral("p3"), QStringLiteral("p4")},
                                  {QStringLiteral("c4"), QStringLiteral("p4"), QStringLiteral("p1")}};
  order = mitcad::orderMeasureChain(loop, QStringLiteral("c3"));
  CHECK(order.ordered && order.loop && order.start.isEmpty());
  CHECK(order.curves ==
        QStringList({QStringLiteral("c3"), QStringLiteral("c4"), QStringLiteral("c1"), QStringLiteral("c2")}));
  // A branch and a gap are no path.
  std::vector<Link> branch = open;
  branch.push_back({QStringLiteral("c4"), QStringLiteral("p2"), QStringLiteral("p5")});
  CHECK(!mitcad::orderMeasureChain(branch, QStringLiteral("c1")).ordered);
  const std::vector<Link> gap = {{QStringLiteral("c1"), QStringLiteral("p1"), QStringLiteral("p2")},
                                 {QStringLiteral("c2"), QStringLiteral("p3"), QStringLiteral("p4")}};
  CHECK(!mitcad::orderMeasureChain(gap, QStringLiteral("c1")).ordered);
}

void spatialChains() {
  using Curve = mitcad::MeasureSpatialCurve;
  // c1-c2-c3 through p2 and p3; c4 ends where c3 ends (p4) and c5 too: a
  // branch at p4; c6 starts at p9, which lies where p1 lies but is not it;
  // c7 is construction geometry at p2; c8 a reference curve.
  const std::vector<Curve> curves = {
      {QStringLiteral("c1"), QStringLiteral("p1"), QStringLiteral("p2"), false, true},
      {QStringLiteral("c2"), QStringLiteral("p2"), QStringLiteral("p3"), false, true},
      {QStringLiteral("c3"), QStringLiteral("p3"), QStringLiteral("p4"), false, true},
      {QStringLiteral("c4"), QStringLiteral("p4"), QStringLiteral("p5"), false, true},
      {QStringLiteral("c5"), QStringLiteral("p4"), QStringLiteral("p6"), false, true},
      {QStringLiteral("c6"), QStringLiteral("p9"), QStringLiteral("p10"), false, true},
      {QStringLiteral("c7"), QStringLiteral("p2"), QStringLiteral("p11"), true, true},
      {QStringLiteral("c8"), QString(), QString(), false, false},
  };
  const QStringList chain = mitcad::spatialMeasureChain(curves, QStringLiteral("c1"));
  CHECK(chain.size() == 3 && chain.contains(QStringLiteral("c2")) && chain.contains(QStringLiteral("c3")));
  CHECK(!chain.contains(QStringLiteral("c4")) && !chain.contains(QStringLiteral("c6")) &&
        !chain.contains(QStringLiteral("c7")));
  CHECK(mitcad::spatialMeasureChain(curves, QStringLiteral("c6")) == QStringList({QStringLiteral("c6")}));
  CHECK(mitcad::spatialMeasureChain(curves, QStringLiteral("c8")) == QStringList({QStringLiteral("c8")}));
}

int measureCurvesTests() {
  lines();
  circles();
  ellipses();
  splines();
  polylines();
  frames();
  chains();
  spatialChains();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(measureCurvesTests);
