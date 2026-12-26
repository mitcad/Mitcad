// SPDX-License-Identifier: MIT
// Port patch 6070 (2D curve intersection, mitcad#6070): what the polygons of
// two curves and the curves of a tangency zone are asked over and over is
// worked out once. Nothing else changes: the parameters and the points are
// those of before.
//
// - IntCurve_ProjectionsOnPCurve gives for every point the parameter
//   Geom2dInt_TheProjPCurOfGInter::FindParameter gives: a wave of 41 poles
//   (its samples spread over 38 spans), points on both sides of it, near and
//   far, on its whole length and on a part of it, some past the part's ends.
// - Intf_InterferencePolygon2d passes over runs of segments that lie away:
//   two waves of 40 half turns cross once in each, found once each and in
//   place; moved apart by more than both are high they do not meet.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2dInt_GInter.hxx>
#include <Geom2dInt_TheProjPCurOfGInter.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <IntRes2d_IntersectionPoint.hxx>
#include <NCollection_Array1.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// A uniform cubic spline whose poles lie on `height` * sin(x + `phase`) +
// `lift`, `per_turn` of them on each turn of `turns`: between its ends a sine
// wave of the same phase, a little lower.
occ::handle<Geom2d_BSplineCurve> wave(int turns, int per_turn, double height, double phase, double lift) {
  const int                    count = turns * per_turn + 1;
  NCollection_Array1<gp_Pnt2d> poles(1, count);
  for (int i = 1; i <= count; ++i) {
    const double x = 2.0 * kPi * (i - 1) / per_turn;
    poles.SetValue(i, gp_Pnt2d(x, height * std::sin(x + phase) + lift));
  }
  const int                  spans = count - 3;
  NCollection_Array1<double> knots(1, spans + 1);
  NCollection_Array1<int>    multiplicities(1, spans + 1);
  for (int i = 1; i <= spans + 1; ++i) {
    knots.SetValue(i, i - 1.0);
    multiplicities.SetValue(i, i == 1 || i == spans + 1 ? 4 : 1);
  }
  return new Geom2d_BSplineCurve(poles, knots, multiplicities, 3);
}

void test_many_points_projected_as_one_by_one() {
  const Geom2dAdaptor_Curve curve(wave(5, 8, 1.0, 0.0, 0.0));
  const double              first = curve.FirstParameter();
  const double              last  = curve.LastParameter();
  struct Interval {
    double low, high;
  };
  for (const Interval& on :
       {Interval{first, last}, Interval{0.3 * last, 0.55 * last}, Interval{0.55 * last, 0.3 * last}}) {
    Geom2dInt_TheProjPCurOfGInter::Projections feet(curve, on.low, on.high);
    double                                     worst = 0.0;
    int                                        asked = 0;
    for (const double away : {-2.5, -0.1, -1.0e-3, 0.0, 0.1, 0.7, 4.0}) {
      for (int i = 0; i <= 200; ++i) {
        const double   at = first + (last - first) * i / 200.0;
        const gp_Pnt2d point(curve.Value(at).X() + 0.05, curve.Value(at).Y() + away);
        const double   one_by_one =
          Geom2dInt_TheProjPCurOfGInter::FindParameter(curve, point, on.low, on.high, 1.0e-9);
        worst = std::max(worst, std::abs(feet.Parameter(point) - one_by_one));
        ++asked;
      }
    }
    std::printf("%d points on [%.3f, %.3f]: the parameters differ by at most %.3g\n", asked, on.low, on.high, worst);
    CHECK(worst <= 1.0e-9);
  }
}

void test_waves_cross_once_in_each_half_turn() {
  constexpr int kTurns = 20;
  // sin(x) and 0.3 cos(x) meet where tan(x) = 0.3.
  const Geom2dAdaptor_Curve sine(wave(kTurns, 24, 1.0, 0.0, 0.0));
  const Geom2dAdaptor_Curve cosine(wave(kTurns, 24, 0.3, 0.5 * kPi, 0.0));
  const Geom2dInt_GInter    met(sine, cosine, 1.0e-7, 1.0e-7);
  CHECK(met.IsDone());
  if (!met.IsDone()) {
    return;
  }
  std::printf("the waves: %d points, %d segments\n", met.NbPoints(), met.NbSegments());
  CHECK(met.NbSegments() == 0);
  CHECK(met.NbPoints() == 2 * kTurns);
  std::vector<double> places;
  for (int i = 1; i <= met.NbPoints(); ++i) {
    places.push_back(met.Point(i).Value().X());
    CHECK(sine.Value(met.Point(i).ParamOnFirst()).Distance(cosine.Value(met.Point(i).ParamOnSecond())) <= 1.0e-7);
  }
  std::sort(places.begin(), places.end());
  // (The first and the last lie in the end spans, where the splines leave
  // the sine.)
  for (std::size_t i = 1; i + 1 < places.size(); ++i) {
    CHECK(std::abs(places[i] - std::atan(0.3) - kPi * static_cast<double>(i)) <= 1.0e-3);
  }

  const Geom2dAdaptor_Curve above(wave(kTurns, 24, 0.3, 0.5 * kPi, 1.5));
  const Geom2dInt_GInter    apart(sine, above, 1.0e-7, 1.0e-7);
  CHECK(apart.IsDone() && apart.NbPoints() == 0 && apart.NbSegments() == 0);
}

MITCAD_PORT_TEST("6070", test_many_points_projected_as_one_by_one);
MITCAD_PORT_TEST("6070", test_waves_cross_once_in_each_half_turn);

} // namespace
