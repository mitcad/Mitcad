// SPDX-License-Identifier: MIT
// Port patch 7131: both arcs of a boss's foot chamfered at once across the
// ridge they meet at, their bevels' ends apart on it.
//
// A flat top of radius 20 with a cone falling away from its rim, a boss of
// radius 8 standing on the rim: its foot is an arc on the top and one on the
// cone. The two bevels reach the rim at different distances from the boss,
// the farther apart the steeper the cone. The corner cut the bevel that ends
// nearer to the boss by the other one, past the rim, where the two do not
// meet: "compute of chamfer failed" at a slope of 16 degrees. The bevel that
// ends farther away is the one cut by the other, before the rim.
//
// The volume both bevels at once add is that of the two arcs chamfered each
// alone (port patches 7037 and 7102), which overlap by next to nothing.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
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

// The boss, its axis on the rim, from the height `z` up, its seam at `seam`
// degrees from the outward direction.
TopoDS_Shape boss(double z, double seam) {
  const gp_Dir from(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0);
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kRim, 0.0, z), gp_Dir(0.0, 0.0, 1.0), from), kBoss, 40.0).Shape();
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

TopoDS_Shape cone(double slope) {
  return BRepPrimAPI_MakeCone(kOuter, kRim, (kOuter - kRim) * fall(slope)).Shape();
}

TopoDS_Shape boss_on_rim(double slope, double seam) {
  return BRepAlgoAPI_Fuse(cone(slope), boss(0.3, seam)).Shape();
}

// The foot's arc on the top (1), on the cone (2) or both (0).
std::vector<TopoDS_Edge> foot(const TopoDS_Shape& body, double slope, int side) {
  return port::edges_where(body, [&](const gp_Pnt& mid) {
    const double out   = std::hypot(mid.X(), mid.Y());
    const double floor = (kOuter - std::max(out, kRim)) * fall(slope);
    return std::abs(std::hypot(mid.X() - kRim, mid.Y()) - kBoss) < 1e-4 && std::abs(mid.Z() - floor) < 1e-4
           && (side == 0 || (out < kRim) == (side == 1));
  });
}

// Both arcs at once against the two alone. (The two alone with the boss's
// seam on the cone: with it on the top the arc there, alone, still ends
// short of the rim, mitcad#7150.)
void check_rim(double slope, double distance, const std::vector<double>& seams) {
  const TopoDS_Shape one_by_one = boss_on_rim(slope, 0.0);
  const double       top        = added(one_by_one, foot(one_by_one, slope, 1), distance);
  const double       side       = added(one_by_one, foot(one_by_one, slope, 2), distance);
  CHECK(top > 0.0 && side > 0.0);
  for (const double seam : seams) {
    const TopoDS_Shape body = boss_on_rim(slope, seam);
    const double       both = added(body, foot(body, slope, 0), distance);
    std::printf("a slope of %g, seam at %g, chamfered by %g: the arc on the top %.6f, on the cone %.6f, "
                "together %.6f, both at once %.6f\n",
                slope, seam, distance, top, side, top + side, both);
    CHECK(std::abs(top + side - both) < 0.01 * both);
  }
}

void test_both_arcs_chamfered_at_a_curved_ridge() {
  check_rim(6.0, 1.0, {0.0});
  check_rim(16.0, 1.0, {0.0, 100.0, 180.0});
}

// (The bevels end farther apart on the rim: 0.0016 by 1 at 16 degrees, 0.0038
// at 25.)
void test_sizes_and_slopes() {
  check_rim(16.0, 2.0, {0.0});
  check_rim(25.0, 1.0, {0.0});
}

// The same turned inside out: a hole of the boss's radius on the rim of the
// dish that the cone leaves in a block, its two arcs convex, the rim
// concave. The chamfer takes away what the boss's adds.
void test_hole_on_the_rim_of_a_dish() {
  const double       slope = 16.0;
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -30.0, 1.5), gp_Pnt(30.0, 30.0, 26.5)).Shape();
  const TopoDS_Shape dish  = BRepAlgoAPI_Cut(block, cone(slope)).Shape();
  const TopoDS_Shape holed = BRepAlgoAPI_Cut(dish, boss(-5.0, 0.0)).Shape();
  const TopoDS_Shape stood = boss_on_rim(slope, 0.0);
  const double       taken = -added(holed, foot(holed, slope, 0), 1.0);
  const double       given = added(stood, foot(stood, slope, 0), 1.0);
  std::printf("a hole on a dish's rim chamfered: %.6f taken away, the boss's foot %.6f added\n", taken, given);
  CHECK(taken > 0.0 && std::abs(taken - given) < 1e-3 * given);
}

} // namespace

MITCAD_PORT_TEST("7131", test_both_arcs_chamfered_at_a_curved_ridge);
MITCAD_PORT_TEST("7131", test_sizes_and_slopes);
MITCAD_PORT_TEST("7131", test_hole_on_the_rim_of_a_dish);
