// SPDX-License-Identifier: MIT
// Port patch 3898: GeomFill_Gordon builds a network whose families mix arcs
// (rational) with straight lines, and a rational network whose weights at
// the contacts disagree meets its curves exactly (mitcad#3898).
//
// With OCCT alone, three networks of three curves each way, every curve
// crossing every curve of the other family once:
// - The reported one, over a block 100 x 70 x 60: one way an arc on the
//   front side y = -35 (from x = 50 to -50, z = 30 at its ends, 60 at its
//   top), a straight line across the top (y = 0, z = 60, from x = -50 to
//   50) and the same arc on the back side y = 35; crossing them, an arc on
//   the left side x = -50 (from y = 35 to -35, z = 30 at its ends, 60 at its
//   top), a straight line across the top (x = 0, z = 60, from y = 35 to
//   -35) and the same arc on the right side x = 50. Before the patch the
//   fit stopped with CurveCompatibilityFailed: each family mixes a rational
//   arc with a polynomial line. With it the fit is done and meets every
//   curve: within 1e-7 by the fit's own report, and the two lines within
//   1e-7 of the surface (projected).
// - Arcs of three heights one way (x from 0 to 20 at y = 0, 10 and 20, their
//   tops 2, 4 and 6 above their ends at z = 0), three straight lines across
//   them (x = 0, 10 and 20). Every family is compatible as it stands, but
//   the arcs' weights where the middle line crosses them differ (about
//   0.96, 0.86 and 0.74) while the surface's grid takes weights 1 there:
//   the condition the patch checks fails. Without the patch the fit is
//   expected done but off the middle line (the proof run shows by how
//   much); with it, within 1e-7.
// - The weights agree (two equal arcs across three lines, the shape of the
//   network mitcad#2333 tests): built before and with the patch alike,
//   within 1e-7.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <GC_MakeArcOfCircle.hxx>
#include <GC_MakeSegment.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomFill_Gordon.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

using Curves = NCollection_Array1<occ::handle<Geom_Curve>>;

occ::handle<Geom_Curve> arc(const gp_Pnt& from, const gp_Pnt& top, const gp_Pnt& to) {
  const occ::handle<Geom_Curve> curve(GC_MakeArcOfCircle(from, top, to).Value());
  return curve;
}

occ::handle<Geom_Curve> segment(const gp_Pnt& from, const gp_Pnt& to) {
  const occ::handle<Geom_Curve> curve(GC_MakeSegment(from, to).Value());
  return curve;
}

Curves three(const occ::handle<Geom_Curve>& a, const occ::handle<Geom_Curve>& b, const occ::handle<Geom_Curve>& c) {
  Curves curves(1, 3);
  curves(1) = a;
  curves(2) = b;
  curves(3) = c;
  return curves;
}

// The fit through the network; null when it is not done (its status and
// stage printed).
occ::handle<Geom_BSplineSurface> fitted(const Curves& profiles, const Curves& guides, const char* what) {
  GeomFill_Gordon gordon;
  gordon.Init(profiles, guides, 1.0e-3);
  try {
    OCC_CATCH_SIGNALS
    gordon.Perform();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: %s\n", what, failure.what());
    return nullptr;
  }
  const GeomFill_Gordon::BuildReport& report = gordon.Report();
  if (!gordon.IsDone()) {
    std::fprintf(stderr, "%s: not done (status %d at stage %d)\n", what, static_cast<int>(report.Status),
                 static_cast<int>(report.FailedStage));
    return nullptr;
  }
  const double off = std::max(report.MaxProfileDeviation, report.MaxGuideDeviation);
  std::printf("%s: done, the curves within %g by the fit's report\n", what, off);
  CHECK(!report.IsApproximate);
  CHECK(off <= 1.0e-7);
  return gordon.Surface();
}

// The largest distance from points along the curve to the surface (each
// point projected; the curve's ends left out, they lie on the surface's
// boundary).
double off_surface(const occ::handle<Geom_Curve>& curve, const occ::handle<Geom_BSplineSurface>& surface) {
  double worst = 0.0;
  const double first = curve->FirstParameter();
  const double last = curve->LastParameter();
  for (int i = 1; i < 20; ++i) {
    const gp_Pnt p = curve->Value(first + (last - first) * i / 20.0);
    GeomAPI_ProjectPointOnSurf on(p, surface);
    worst = std::max(worst, on.NbPoints() > 0 ? on.LowerDistance() : 1.0e9);
  }
  return worst;
}

void test_arcs_and_lines_over_a_block() {
  const occ::handle<Geom_Curve> one_way_line = segment(gp_Pnt(-50, 0, 60), gp_Pnt(50, 0, 60));
  const occ::handle<Geom_Curve> crossing_line = segment(gp_Pnt(0, 35, 60), gp_Pnt(0, -35, 60));
  const Curves profiles = three(arc(gp_Pnt(50, -35, 30), gp_Pnt(0, -35, 60), gp_Pnt(-50, -35, 30)), one_way_line,
                                arc(gp_Pnt(50, 35, 30), gp_Pnt(0, 35, 60), gp_Pnt(-50, 35, 30)));
  const Curves guides = three(arc(gp_Pnt(-50, 35, 30), gp_Pnt(-50, 0, 60), gp_Pnt(-50, -35, 30)), crossing_line,
                              arc(gp_Pnt(50, 35, 30), gp_Pnt(50, 0, 60), gp_Pnt(50, -35, 30)));
  const occ::handle<Geom_BSplineSurface> surface = fitted(profiles, guides, "arcs and lines over a block");
  CHECK(!surface.IsNull());
  if (surface.IsNull()) {
    return;
  }
  CHECK(off_surface(one_way_line, surface) <= 1.0e-7);
  CHECK(off_surface(crossing_line, surface) <= 1.0e-7);
}

void test_arcs_of_three_heights_across_lines() {
  const occ::handle<Geom_Curve> middle = segment(gp_Pnt(10, 0, 2), gp_Pnt(10, 20, 6));
  const Curves profiles = three(arc(gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 2), gp_Pnt(20, 0, 0)),
                                arc(gp_Pnt(0, 10, 0), gp_Pnt(10, 10, 4), gp_Pnt(20, 10, 0)),
                                arc(gp_Pnt(0, 20, 0), gp_Pnt(10, 20, 6), gp_Pnt(20, 20, 0)));
  const Curves guides =
      three(segment(gp_Pnt(0, 0, 0), gp_Pnt(0, 20, 0)), middle, segment(gp_Pnt(20, 0, 0), gp_Pnt(20, 20, 0)));
  const occ::handle<Geom_BSplineSurface> surface = fitted(profiles, guides, "arcs of three heights");
  CHECK(!surface.IsNull());
  if (surface.IsNull()) {
    return;
  }
  const double off = off_surface(middle, surface);
  std::printf("arcs of three heights: the middle line within %g of the surface\n", off);
  CHECK(off <= 1.0e-7);
}

void test_equal_arcs_across_lines() {
  const occ::handle<Geom_Curve> middle = segment(gp_Pnt(0, 10, 5), gp_Pnt(20, 10, 5));
  const Curves profiles = three(segment(gp_Pnt(0, 0, 0), gp_Pnt(20, 0, 0)), middle,
                                segment(gp_Pnt(0, 20, 0), gp_Pnt(20, 20, 0)));
  Curves arcs(1, 2);
  arcs(1) = arc(gp_Pnt(0, 0, 0), gp_Pnt(0, 10, 5), gp_Pnt(0, 20, 0));
  arcs(2) = arc(gp_Pnt(20, 0, 0), gp_Pnt(20, 10, 5), gp_Pnt(20, 20, 0));
  const occ::handle<Geom_BSplineSurface> surface = fitted(profiles, arcs, "equal arcs across lines");
  CHECK(!surface.IsNull());
  if (surface.IsNull()) {
    return;
  }
  CHECK(off_surface(middle, surface) <= 1.0e-7);
}

} // namespace

MITCAD_PORT_TEST("3898", test_arcs_and_lines_over_a_block);
MITCAD_PORT_TEST("3898", test_arcs_of_three_heights_across_lines);
MITCAD_PORT_TEST("3898", test_equal_arcs_across_lines);
