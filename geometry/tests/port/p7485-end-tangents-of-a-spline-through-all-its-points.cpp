// SPDX-License-Identifier: MIT
// Port patch 7485 (mitcad#7485): points that no spline with fewer poles than
// points approximates get a cubic through all of them, whose tangent at each
// end comes from a Bezier curve through the nine points nearest to it. That
// curve was solved with the points' parameters on the whole spline, a small
// part of its range, and the solve's failure was not read. (The OCCT lab's
// case 7485-*.)
//
// test_end_tangents_of_bent_points: 101 points along a line and along an arc,
// straight or round at the ends and bent to and fro between them. The spline
// leaves and arrives along the line or the arc, as fast as its parameter, the
// chord length, asks. The same with ends so uneven that the nine-point solve
// fails over its own range too.
// test_tangent_where_a_closed_surface_meets_itself: the other caller, the
// tangents of a periodic surface through points round a cylinder.
// test_solve_without_pivots_is_not_done: the solve itself.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <AppDef_BSpParLeastSquareOfMyBSplGradientOfBSplineCompute.hxx>
#include <AppDef_MultiLine.hxx>
#include <AppParCurves_Constraint.hxx>
#include <Approx_ParametrizationType.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <GeomAPI_PointsToBSplineSurface.hxx>
#include <GeomAbs_Shape.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <math_Vector.hxx>

#include "port_test.hpp"

namespace {

// Between the points bent to and fro, by 2 mm.
double bend(int i, int from, int to) {
  if (i < from || i > to) {
    return 0.0;
  }
  return i % 2 == 0 ? -2.0 : 2.0;
}

// The spline through the points leaves along `first` and arrives along
// `last`, each at the chord length per unit of its parameter.
void check_ends(const char* what, const std::vector<gp_Pnt>& points, const gp_Dir& first, const gp_Dir& last,
                double speed_tolerance) {
  const int                  count = static_cast<int>(points.size());
  NCollection_Array1<gp_Pnt> array(1, count);
  double                     length = 0.0;
  for (int i = 1; i <= count; ++i) {
    array(i) = points[static_cast<std::size_t>(i - 1)];
    length += i > 1 ? array(i).Distance(array(i - 1)) : 0.0;
  }
  const GeomAPI_PointsToBSpline fit(array, 3, 8, GeomAbs_C2, 1.0e-3);
  CHECK(fit.IsDone());
  if (!fit.IsDone()) {
    return;
  }
  const occ::handle<Geom_BSplineCurve>& curve = fit.Curve();
  // Through all the points: a cubic with two poles more than points.
  CHECK(curve->NbPoles() == count + 2);
  gp_Pnt start, end;
  gp_Vec leaves, arrives;
  curve->D1(curve->FirstParameter(), start, leaves);
  curve->D1(curve->LastParameter(), end, arrives);
  std::printf("%s: %.3g and %.3g rad off, %.6f and %.6f of the length\n", what, leaves.Angle(gp_Vec(first)),
              arrives.Angle(gp_Vec(last)), leaves.Magnitude() / length, arrives.Magnitude() / length);
  CHECK(leaves.Angle(gp_Vec(first)) < 1.0e-5);
  CHECK(arrives.Angle(gp_Vec(last)) < 1.0e-5);
  CHECK_NEAR_TOL(leaves.Magnitude(), length, speed_tolerance);
  CHECK_NEAR_TOL(arrives.Magnitude(), length, speed_tolerance);
}

void test_end_tangents_of_bent_points() {
  std::vector<gp_Pnt> line, arc, uneven;
  for (int i = 0; i <= 100; ++i) {
    line.emplace_back(1.33 * i, bend(i, 20, 80), 0.0);
    const double angle  = 0.005 * i * test::kPi;
    const double radius = 80.0 + bend(i, 20, 80);
    arc.emplace_back(radius * std::cos(angle), radius * std::sin(angle), 0.0);
  }
  check_ends("line", line, gp_Dir(1, 0, 0), gp_Dir(1, 0, 0), 1.0e-6);
  check_ends("arc", arc, gp_Dir(0, 1, 0), gp_Dir(-1, 0, 0), 1.0e-3);

  // Eight points of the arc within 0.0007 mm of the start, 2 mm to the ninth.
  for (int i = 0; i <= 7; ++i) {
    const double angle = 0.0001 * i / 80.0;
    uneven.emplace_back(80.0 * std::cos(angle), 80.0 * std::sin(angle), 0.0);
  }
  for (int i = 1; i <= 60; ++i) {
    const double angle  = i * test::kPi / 120.0;
    const double radius = 80.0 + bend(i, 20, 40);
    uneven.emplace_back(radius * std::cos(angle), radius * std::sin(angle), 0.0);
  }
  check_ends("uneven", uneven, gp_Dir(0, 1, 0), gp_Dir(-1, 0, 0), 1.0e-3);
}

void test_tangent_where_a_closed_surface_meets_itself() {
  // 400 points round a cylinder of radius 10, four rows; the periodic surface
  // closes by itself. The nine at its start take a fiftieth of its range.
  constexpr int              round = 400;
  NCollection_Array2<gp_Pnt> points(1, round, 1, 4);
  for (int i = 1; i <= round; ++i) {
    const double angle = 2.0 * test::kPi * (i - 1) / round;
    for (int j = 1; j <= 4; ++j) {
      points(i, j) = gp_Pnt(10.0 * std::cos(angle), 10.0 * std::sin(angle), 5.0 * (j - 1));
    }
  }
  GeomAPI_PointsToBSplineSurface fit;
  fit.Init(points, Approx_ChordLength, 3, 8, GeomAbs_C2, 1.0e-3, true);
  CHECK(fit.IsDone());
  if (!fit.IsDone()) {
    return;
  }
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  fit.Surface()->Bounds(u1, u2, v1, v2);
  gp_Pnt at;
  gp_Vec along_u, along_v;
  fit.Surface()->D1(u1, v1, at, along_u, along_v);
  std::printf("closed: %.3g rad off\n", along_u.Angle(gp_Vec(0, 1, 0)));
  CHECK(at.Distance(gp_Pnt(10, 0, 0)) < 1.0e-6);
  CHECK(along_u.Angle(gp_Vec(0, 1, 0)) < 1.0e-5);
}

void test_solve_without_pivots_is_not_done() {
  NCollection_Array1<gp_Pnt> points(1, 9);
  for (int i = 1; i <= 9; ++i) {
    points(i) = gp_Pnt(1.33 * (i - 1), 0.0, 0.0);
  }
  const AppDef_MultiLine line(points);
  const auto             done_over = [&line](double range) {
    AppDef_BSpParLeastSquareOfMyBSplGradientOfBSplineCompute solve(line, 1, 9, AppParCurves_PassPoint,
                                                                   AppParCurves_PassPoint, 9);
    math_Vector parameters(1, 9);
    for (int i = 1; i <= 9; ++i) {
      parameters(i) = range * (i - 1) / 8.0;
    }
    solve.Perform(parameters);
    return solve.IsDone();
  };
  CHECK(done_over(1.0));
  CHECK(!done_over(0.01));
}

} // namespace

MITCAD_PORT_TEST("7485", test_end_tangents_of_bent_points);
MITCAD_PORT_TEST("7485", test_tangent_where_a_closed_surface_meets_itself);
MITCAD_PORT_TEST("7485", test_solve_without_pivots_is_not_done);
