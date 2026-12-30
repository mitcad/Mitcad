// SPDX-License-Identifier: MIT
// Port patch 7122 (mitcad#7122), its crossings of section lines: two of them
// that lie in each other's zone are not taken for one.
//
// A cylinder of radius r along y and a torus of radii 6 and 1 about z, both
// on the plane z = 0, cross there in two points: x = -r and
// y = 5 +- sqrt(36 - (5 + r)^2). For r = 0.9998 they are 0.098 mm apart, and
// at a tolerance of 1e-4 mm the surfaces are not told apart for 0.157 mm
// round each. All the lines were ended in one of the two, and none came near
// the other. It is the corner between foot roundings of 0.9998 and 1
// (geometry.fillet_unequal_torus_corner), here with both surfaces as
// B-splines, which are walked as two parametric surfaces.
//
// Expected: lines end next to both points, within a fifteenth of the zone (the
// walk stops up to 0.0052 mm from them). Beside the case: radii on both sides
// of it, and r = 0.999, whose points are 0.219 mm apart, farther than a zone:
// there the lines end in the points themselves, as at any crossing.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <GeomAPI_IntSS.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// How far the nearest end of a curve is from the point.
double nearest_end(const GeomAPI_IntSS& section, const gp_Pnt& point) {
  double nearest = 1.0e9;
  for (int i = 1; i <= section.NbLines(); ++i) {
    const occ::handle<Geom_Curve> curve = section.Line(i);
    nearest = std::min({nearest, point.Distance(curve->Value(curve->FirstParameter())),
                        point.Distance(curve->Value(curve->LastParameter()))});
  }
  return nearest;
}

void check_crossings(double radius, double within) {
  constexpr double kBottom = -1.5707963267948966; // the torus's lowest circle, in its second parameter
  const occ::handle<Geom_CylindricalSurface> cylinder =
    new Geom_CylindricalSurface(
      gp_Ax3(gp_Pnt(-radius, 0.0, radius), gp_Dir(0.0, 1.0, 0.0), gp_Dir(0.0, 0.0, -1.0)), radius);
  const occ::handle<Geom_ToroidalSurface> torus =
    new Geom_ToroidalSurface(gp_Ax3(gp_Pnt(5.0, 5.0, 1.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(-1.0, 0.0, 0.0)), 6.0, 1.0);
  const occ::handle<Geom_BSplineSurface> first = GeomConvert::SurfaceToBSplineSurface(
    new Geom_RectangularTrimmedSurface(cylinder, -0.9, 0.9, 3.0, 7.0));
  const occ::handle<Geom_BSplineSurface> second = GeomConvert::SurfaceToBSplineSurface(
    new Geom_RectangularTrimmedSurface(torus, -0.4, 0.4, kBottom - 0.9, kBottom + 0.9));

  const GeomAPI_IntSS section(first, second, 1.0e-4);
  CHECK(section.IsDone());
  if (!section.IsDone()) {
    return;
  }
  const double aside = std::sqrt(36.0 - (5.0 + radius) * (5.0 + radius));
  const double above = nearest_end(section, gp_Pnt(-radius, 5.0 + aside, 0.0));
  const double below = nearest_end(section, gp_Pnt(-radius, 5.0 - aside, 0.0));
  std::printf("radius %.5f, points %.4f mm apart: %d curves, their ends %.2e and %.2e mm from the points\n",
              radius, 2.0 * aside, section.NbLines(), above, below);
  CHECK(above < within);
  CHECK(below < within);
}

void test_two_crossings_in_one_zone_are_not_one() {
  check_crossings(0.9998, 0.01);
  check_crossings(0.99985, 0.01);
  check_crossings(0.9997, 0.01);
  check_crossings(0.999, 1.0e-6);
}

} // namespace

MITCAD_PORT_TEST("7122", test_two_crossings_in_one_zone_are_not_one);
