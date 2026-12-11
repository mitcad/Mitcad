// SPDX-License-Identifier: MIT
// Port patch 4174: a closed rounding along a circle whose walked blend lies
// on a torus about the circle's axis is that torus (mitcad#4174).
//
// A boss of radius 10 and 4 high stands on a plate (its foot at z = 0). Its
// rim is rounded with 5, more than the boss is high: the ball touches the
// top and rolls on the boss's foot edge, its centre on the circle of radius
// a = 10 - sqrt(24) at z = -1 (at 5 from the top and from the foot edge),
// and the rounding is the torus of radii a and 5 about the boss's axis,
// down to the foot edge (the boss's side is consumed). Then the foot edge,
// between that torus and the plate, is rounded with 1: the ball touches the
// plate and the torus, its centre at z = 1 on the circle of radius
// a + sqrt(32) (at 6 from the first torus's tube centre), and the foot
// rounding is the torus of radii a + sqrt(32) and 1.
//
// Before the patch both were walked and stored as their approximations
// (rational B-spline surfaces, degree 10 along the rim): OCCT's analytic
// fillets need a plane with a cylinder or a cone (or two coaxial cylinders
// and cones, port patch 0500), and the ball rolling on an edge is always
// walked. The stored designs these come from have the tori.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;

// The integral of sqrt(r^2 - x^2) from 0 to x.
double root_integral(double r, double x) {
  return 0.5 * x * std::sqrt(std::max(0.0, r * r - x * x)) + 0.5 * r * r * std::asin(x / r);
}

// The plate (30 square, 2 thick, its top at z = 0) and the boss on it.
TopoDS_Shape boss_on_plate() {
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-15.0, -15.0, -2.0), 30.0, 30.0, 2.0).Shape();
  const TopoDS_Shape boss  = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()), 10.0, 4.0).Shape();
  return BRepAlgoAPI_Fuse(plate, boss).Shape();
}

// The boss's circle edge of radius 10 at height z.
std::vector<TopoDS_Edge> circle_at(const TopoDS_Shape& body, double z) {
  return port::edges_where(body, [z](const gp_Pnt& p) {
    return std::abs(p.Z() - z) < 1e-7 && std::abs(std::hypot(p.X(), p.Y()) - 10.0) < 1e-7;
  });
}

// The torus of a face, null if its surface is no torus.
occ::handle<Geom_ToroidalSurface> torus_of(const TopoDS_Face& face) {
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
        occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  return occ::down_cast<Geom_ToroidalSurface>(surface);
}

// The faces of the result whose surface is a torus of minor radius r about
// the z axis with its tube centres at height zc: their number, the major
// radius of the last one.
int tori(const TopoDS_Shape& shape, double r, double zc, double& major) {
  int count = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const occ::handle<Geom_ToroidalSurface> torus = torus_of(TopoDS::Face(f.Current()));
    if (torus.IsNull() || std::abs(torus->MinorRadius() - r) > 1e-9) {
      continue;
    }
    const gp_Ax3& axes = torus->Position();
    if (!axes.Direction().IsParallel(gp::DZ(), 1e-9) || std::abs(axes.Location().X()) > 1e-7 ||
        std::abs(axes.Location().Y()) > 1e-7 || std::abs(axes.Location().Z() - zc) > 1e-7) {
      continue;
    }
    major = torus->MajorRadius();
    ++count;
  }
  return count;
}

// Any face of the shape on a B-spline surface.
bool has_bspline(const TopoDS_Shape& shape) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    occ::handle<Geom_Surface> surface = BRep_Tool::Surface(TopoDS::Face(f.Current()));
    if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
          occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
      surface = trimmed->BasisSurface();
    }
    if (surface->DynamicType() == STANDARD_TYPE(Geom_BSplineSurface)) {
      return true;
    }
  }
  return false;
}

// The volume a rim rounding of radius R (greater than the boss's height 4,
// at most 10) takes from the boss: the ball's centre at z = 4 - R, at R
// from the foot edge (10, 0): radius a = 10 - sqrt(R^2 - (R - 4)^2). In the
// meridian the region between the arc and the boss's corner, z from 0 to 4,
// rho from a + sqrt(R^2 - (z - 4 + R)^2) to 10; turned about the axis.
double rim_take(double R, double& a) {
  const double h = R - 4.0; // the centre's depth below the foot
  a              = 10.0 - std::sqrt(R * R - h * h);
  // pi * integral over z of (100 - (a + sqrt(R^2 - s^2))^2), s = z + h.
  const double s0 = h, s1 = 4.0 + h;
  const double integral = (100.0 - a * a - R * R) * (s1 - s0) + (s1 * s1 * s1 - s0 * s0 * s0) / 3.0 -
                          2.0 * a * (root_integral(R, s1) - root_integral(R, s0));
  return kPi * integral;
}

void check_rim(double R) {
  const TopoDS_Shape body = boss_on_plate();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> rim = circle_at(body, 4.0);
  CHECK(rim.size() == 1);
  const TopoDS_Shape result = port::rounded(body, rim, R);
  CHECK(!result.IsNull());
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  // The boss's side consumed, the rounding in its place.
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE));
  double       a     = 0.0;
  const double take  = rim_take(R, a);
  double       major = 0.0;
  const int    found = tori(result, R, 4.0 - R, major);
  const double taken = port::volume_of(body) - port::volume_of(result);
  std::printf("boss rim rounded %.1f: %d torus faces, major radius %.9f (exact %.9f), takes %.7f (exact %.7f), "
              "B-spline faces %d\n",
              R, found, major, a, taken, take, has_bspline(result) ? 1 : 0);
  CHECK(found == 1);
  CHECK(std::abs(major - a) <= 1e-7);
  CHECK(!has_bspline(result));
  CHECK(std::abs(taken - take) <= 1e-5);
}

void test_boss_rim_rolling_on_its_foot() {
  check_rim(5.0);
  check_rim(4.5);
}

void test_boss_foot_after_its_rim() {
  const TopoDS_Shape body = boss_on_plate();
  const TopoDS_Shape rim  = port::rounded(body, circle_at(body, 4.0), 5.0);
  CHECK(port::valid(rim));
  const std::vector<TopoDS_Edge> foot = circle_at(rim, 0.0);
  CHECK(foot.size() == 1);
  const TopoDS_Shape result = port::rounded(rim, foot, 1.0);
  CHECK(!result.IsNull());
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(rim, TopAbs_FACE) + 1);
  // The ball touching the plate (centre at z = 1) and the rim's torus
  // (radii a and 5, tube centres at z = -1) from outside: its centre at 6
  // from the tube's, radius rc = a + sqrt(32); it meets the torus at
  // z = 2/3. In the meridian the region from z = 0 to 2/3 between the
  // torus's arc and the ball's, turned about the axis.
  const double a  = 10.0 - std::sqrt(24.0);
  const double rc = a + std::sqrt(32.0);
  const double zt = 2.0 / 3.0;
  const double integral = (rc * rc - a * a - 24.0) * zt + 2.0 * zt * zt -
                          2.0 * rc * (root_integral(1.0, zt - 1.0) - root_integral(1.0, -1.0)) -
                          2.0 * a * (root_integral(5.0, zt + 1.0) - root_integral(5.0, 1.0));
  const double add       = kPi * integral;
  double       majorRim  = 0.0;
  double       majorFoot = 0.0;
  const int    rims      = tori(result, 5.0, -1.0, majorRim);
  const int    feet      = tori(result, 1.0, 1.0, majorFoot);
  const double added     = port::volume_of(result) - port::volume_of(rim);
  std::printf("boss foot rounded 1 after its rim: %d rim and %d foot tori, foot major radius %.9f (exact %.9f), "
              "adds %.7f (exact %.7f)\n",
              rims, feet, majorFoot, rc, added, add);
  CHECK(rims == 1);
  CHECK(std::abs(majorRim - a) <= 1e-7);
  CHECK(feet == 1);
  CHECK(std::abs(majorFoot - rc) <= 1e-7);
  CHECK(!has_bspline(result));
  CHECK(std::abs(added - add) <= 1e-5);
}

// The rim rounded with 3 (less than the boss's height): OCCT's analytic
// plane/cylinder fillet, a torus of radii 7 and 3, as before the patch.
void test_boss_rim_on_its_side() {
  const TopoDS_Shape body   = boss_on_plate();
  const TopoDS_Shape result = port::rounded(body, circle_at(body, 4.0), 3.0);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 1);
  double major = 0.0;
  CHECK(tori(result, 3.0, 1.0, major) == 1);
  CHECK(std::abs(major - 7.0) <= 1e-9);
}

} // namespace

MITCAD_PORT_TEST("4174", test_boss_rim_rolling_on_its_foot);
MITCAD_PORT_TEST("4174", test_boss_foot_after_its_rim);
MITCAD_PORT_TEST("4174", test_boss_rim_on_its_side);
