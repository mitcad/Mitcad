// SPDX-License-Identifier: MIT
// Port patch 6072 (mitcad#6072): a point projected from its neighbour's
// parameters is searched near them before the whole surface is.
//
// Healing and the stored body builder project an edge onto a face point
// after point (ShapeAnalysis_Surface::NextValueOfUV). From a point on a knot
// line of a B-spline surface whose knots have the degree's multiplicity,
// every step searched a grid of the whole surface, also where the surface
// is smooth, and so did every step whose Newton failed. The surfaces here:
// a smooth bicubic wave of 30 x 60 spans, its knots raised to multiplicity
// 3 (the same surface), and folds of two flat strips. Expected: points
// along a knot line and along the border are found without one search of
// the whole surface (counted), each in a small part of such a search's time
// (a control in the same process); a point is found
// on either side of a crease, also of one sharper than a right angle; and a
// point far from the one before still by the whole search.

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <vector>

#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <ShapeAnalysis_Surface.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr int kUSpans = 30;
constexpr int kVSpans = 60;
constexpr double kPrecision = 1e-4;

// A clamped bicubic surface of kUSpans x kVSpans spans of length 1, C2 as
// made, its inner knots then raised to multiplicity 3: the same surface,
// which counts as C0.
occ::handle<Geom_BSplineSurface> smooth_wave() {
  const auto knots_of = [](int spans, NCollection_Array1<double>& knots, NCollection_Array1<int>& multiplicities) {
    for (int i = 0; i <= spans; ++i) {
      knots.SetValue(i + 1, i);
      multiplicities.SetValue(i + 1, i == 0 || i == spans ? 4 : 1);
    }
  };
  NCollection_Array1<double> u_knots(1, kUSpans + 1);
  NCollection_Array1<double> v_knots(1, kVSpans + 1);
  NCollection_Array1<int> u_multiplicities(1, kUSpans + 1);
  NCollection_Array1<int> v_multiplicities(1, kVSpans + 1);
  knots_of(kUSpans, u_knots, u_multiplicities);
  knots_of(kVSpans, v_knots, v_multiplicities);
  NCollection_Array2<gp_Pnt> poles(1, kUSpans + 3, 1, kVSpans + 3);
  for (int i = 1; i <= kUSpans + 3; ++i) {
    for (int j = 1; j <= kVSpans + 3; ++j) {
      poles.SetValue(i, j, gp_Pnt(i, j, 2.0 * std::sin(0.7 * i) * std::cos(0.5 * j)));
    }
  }
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(poles, u_knots, v_knots, u_multiplicities, v_multiplicities, 3, 3);
  surface->IncreaseUMultiplicity(1, kUSpans + 1, 3);
  surface->IncreaseVMultiplicity(1, kVSpans + 1, 3);
  return surface;
}

// Two flat strips folded along x = 1, whose ridge lies `height` above their
// other edges, 10 long in y; u runs across the fold, 1 on it.
occ::handle<Geom_BSplineSurface> fold(double height) {
  NCollection_Array2<gp_Pnt> poles(1, 3, 1, 2);
  for (int j = 1; j <= 2; ++j) {
    const double y = 10.0 * (j - 1);
    poles.SetValue(1, j, gp_Pnt(0.0, y, 0.0));
    poles.SetValue(2, j, gp_Pnt(1.0, y, height));
    poles.SetValue(3, j, gp_Pnt(2.0, y, 0.0));
  }
  NCollection_Array1<double> u_knots(1, 3);
  NCollection_Array1<double> v_knots(1, 2);
  NCollection_Array1<int> u_multiplicities(1, 3);
  NCollection_Array1<int> v_multiplicities(1, 2);
  for (int i = 1; i <= 3; ++i) {
    u_knots.SetValue(i, i - 1.0);
    u_multiplicities.SetValue(i, i == 2 ? 1 : 2);
  }
  for (int j = 1; j <= 2; ++j) {
    v_knots.SetValue(j, j - 1.0);
    v_multiplicities.SetValue(j, 2);
  }
  return new Geom_BSplineSurface(poles, u_knots, v_knots, u_multiplicities, v_multiplicities, 1, 1);
}

using Clock = std::chrono::steady_clock;

double seconds_since(Clock::time_point started) {
  return std::chrono::duration<double>(Clock::now() - started).count();
}

// Before the patch: each of the steps took a whole search's time.
void test_points_along_a_knot_line_found_without_whole_searches() {
  const occ::handle<Geom_BSplineSurface> surface = smooth_wave();
  CHECK(surface->Continuity() == GeomAbs_C0);
  const occ::handle<ShapeAnalysis_Surface> analysis = new ShapeAnalysis_Surface(surface);
  // The control: whole searches, the first (which makes the grid) not timed.
  analysis->ValueOfUV(surface->Value(12.3, 20.7), kPrecision);
  constexpr int kSearches = 20;
  const Clock::time_point searching = Clock::now();
  for (int k = 0; k < kSearches; ++k) {
    analysis->ValueOfUV(surface->Value(3.1 + k, 40.3 - k), kPrecision);
  }
  const double search = seconds_since(searching) / kSearches;
  // Along an inner knot line, and along the surface's border.
  for (const double u : {12.0, 0.0}) {
    constexpr int kSteps = 120;
    gp_Pnt2d at(u, 0.0);
    double off = 0.0;
    double gap = 0.0;
    ShapeAnalysis_Surface::ThreadStepCounts() = ShapeAnalysis_Surface::StepCounts();
    const Clock::time_point stepping = Clock::now();
    for (int k = 1; k <= kSteps; ++k) {
      const double v = static_cast<double>(kVSpans) * k / kSteps;
      at = analysis->NextValueOfUV(at, surface->Value(u, v), kPrecision, 1e-3);
      off = std::max(off, at.Distance(gp_Pnt2d(u, v)));
      gap = std::max(gap, analysis->Gap());
    }
    const double step = seconds_since(stepping) / kSteps;
    const ShapeAnalysis_Surface::StepCounts counts = ShapeAnalysis_Surface::ThreadStepCounts();
    std::fprintf(stderr,
                 "u = %g: %d steps, %d whole searches; a step %.2g s, a whole search %.2g s; off by %.2g, gap %.2g\n",
                 u, counts.Steps, counts.Whole, step, search, off, gap);
    CHECK(counts.Steps == kSteps);
    CHECK(counts.Whole == 0);
    CHECK(off < 1e-6);
    CHECK(gap < 1e-7);
    CHECK(step < 0.25 * search);
  }
}

void test_points_on_both_sides_of_a_crease() {
  // The second fold's ridge is sharper than a right angle: from the ridge,
  // the way down to a point of one strip starts on the other too.
  for (const double height : {0.3, 3.0}) {
    const occ::handle<Geom_BSplineSurface> surface = fold(height);
    const occ::handle<ShapeAnalysis_Surface> analysis = new ShapeAnalysis_Surface(surface);
    for (const double u : {0.5, 1.5, 1.0}) {
      const gp_Pnt2d wanted(u, 0.6);
      const gp_Pnt2d found =
          analysis->NextValueOfUV(gp_Pnt2d(1.0, 0.5), surface->Value(wanted.X(), wanted.Y()), kPrecision, 1e-3);
      std::fprintf(stderr, "ridge %g, u = %g: found (%.9g, %.9g), gap %.2g\n", height, u, found.X(), found.Y(),
                   analysis->Gap());
      CHECK(found.Distance(wanted) < 1e-6);
      CHECK(analysis->Gap() < 1e-7);
    }
  }
}

// No point near the one before lies at the point asked for: the whole
// search finds it, as before the patch.
void test_a_point_far_away_is_found_by_the_whole_search() {
  const occ::handle<Geom_BSplineSurface> surface = smooth_wave();
  const occ::handle<ShapeAnalysis_Surface> analysis = new ShapeAnalysis_Surface(surface);
  const gp_Pnt2d wanted(27.4, 51.2);
  const gp_Pnt2d found =
      analysis->NextValueOfUV(gp_Pnt2d(2.0, 3.0), surface->Value(wanted.X(), wanted.Y()), kPrecision, 1e-3);
  CHECK(found.Distance(wanted) < 1e-6);
  CHECK(analysis->Gap() < 1e-6);
  // One off the surface keeps its true distance.
  const gp_Pnt p = surface->Value(12.0, 30.0);
  gp_Pnt2d ignored = analysis->NextValueOfUV(gp_Pnt2d(12.0, 29.0), gp_Pnt(p.X(), p.Y(), p.Z() + 0.5), kPrecision, 1e-3);
  const double stepped = analysis->Gap();
  ignored = analysis->ValueOfUV(gp_Pnt(p.X(), p.Y(), p.Z() + 0.5), kPrecision);
  (void)ignored;
  CHECK(std::abs(stepped - analysis->Gap()) < 1e-6);
}

} // namespace

MITCAD_PORT_TEST("6072", test_points_along_a_knot_line_found_without_whole_searches);
MITCAD_PORT_TEST("6072", test_points_on_both_sides_of_a_crease);
MITCAD_PORT_TEST("6072", test_a_point_far_away_is_found_by_the_whole_search);
