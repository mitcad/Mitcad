// SPDX-License-Identifier: MIT
// Port patch 7149: both arcs of a boss's foot chamfered at once where the foot
// crosses the rim aslant.
//
// The body of port patch 7131, a flat top of radius 20 with a cone falling
// away from its rim and a boss of radius 8, its axis now inside the rim. The
// contact of the cone's bevel on the cone comes to the rim only past the end
// of its arc, by the bevel's distance over the tangent of the angle between
// foot and rim. The bevel was walked on only as far as the two contacts on the
// boss need to meet, and ended short of the rim, on no edge: "compute of
// chamfer failed".
//
// The volume both bevels at once add is that of the two arcs chamfered each
// alone, which overlap by next to nothing.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <NCollection_Map.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kDegree = 0.017453292519943295;
constexpr double kRim    = 20.0;
constexpr double kBoss   = 8.0;
constexpr double kOuter  = 44.0;

double fall(double degrees) { return std::tan(degrees * kDegree); }

// The boss's axis at `at` from the top's.
TopoDS_Shape boss_near_rim(double slope, double at) {
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(kOuter, kRim, (kOuter - kRim) * fall(slope)).Shape();
  const gp_Ax2       axis(gp_Pnt(at, 0.0, 0.3), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0));
  return BRepAlgoAPI_Fuse(cone, BRepPrimAPI_MakeCylinder(axis, kBoss, 40.0).Shape()).Shape();
}

// The foot's arc on the top (1), on the cone (2) or both (0).
std::vector<TopoDS_Edge> foot(const TopoDS_Shape& body, double slope, double at, int side) {
  return port::edges_where(body, [&](const gp_Pnt& mid) {
    const double out   = std::hypot(mid.X(), mid.Y());
    const double floor = (kOuter - std::max(out, kRim)) * fall(slope);
    return std::abs(std::hypot(mid.X() - at, mid.Y()) - kBoss) < 1e-4 && std::abs(mid.Z() - floor) < 1e-4
           && (side == 0 || (out < kRim) == (side == 1));
  });
}

// The volume the edges' chamfer adds, the edges selected as MitCad does; 0
// where it does not give one valid closed solid.
double added(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double distance) {
  CHECK(!edges.empty());
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  chamfer.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(distance, edge);
    }
  }
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  const bool         ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  CHECK(ok);
  if (!ok) {
    return 0.0;
  }
  CHECK(port::max_tolerance(result) < 0.02);
  return port::volume_of(result) - port::volume_of(body);
}

void check_foot(double slope, double at, double distance) {
  const TopoDS_Shape body = boss_near_rim(slope, at);
  const double       top  = added(body, foot(body, slope, at, 1), distance);
  const double       side = added(body, foot(body, slope, at, 2), distance);
  const double       both = added(body, foot(body, slope, at, 0), distance);
  std::printf("a slope of %g, the axis at %g, chamfered by %g: the arc on the top %.6f, on the cone %.6f, "
              "together %.6f, both at once %.6f\n",
              slope, at, distance, top, side, top + side, both);
  CHECK(top > 0.0 && side > 0.0);
  CHECK(std::abs(top + side - both) < 0.01 * both);
}

void test_the_axis_inside_the_rim() {
  check_foot(6.0, 17.0, 1.0);
  check_foot(16.0, 17.0, 1.0);
  check_foot(16.0, 14.0, 1.0);
}

// So slight a rim counts as tangent for a contour, which ran on over it before
// port patch 6953 and was built so; since then it stops there, and the bevel's
// guide ended short of the rim as at 6 and 16 degrees (mitcad#7390).
void test_a_rim_of_three_degrees() {
  check_foot(3.0, 17.0, 1.0);
}

// As before: on the rim and outside it.
void test_the_axis_on_the_rim_and_outside() {
  check_foot(16.0, 20.0, 1.0);
  check_foot(16.0, 23.0, 1.0);
}

} // namespace

MITCAD_PORT_TEST("7149", test_the_axis_inside_the_rim);
MITCAD_PORT_TEST("7149", test_a_rim_of_three_degrees);
MITCAD_PORT_TEST("7149", test_the_axis_on_the_rim_and_outside);
