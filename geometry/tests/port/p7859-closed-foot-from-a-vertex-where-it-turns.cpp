// SPDX-License-Identifier: MIT
// Port patch 7859: a closed chain rounded from a vertex where it turns by a
// slight angle (mitcad#7859).
//
// A round boss of radius 10 stands across the round ridge between two flat
// cones, a circle of radius 100, both arcs of its foot rounded with 1.5. The
// foot turns by a few degrees where it crosses the ridge and is walked as one
// closed chain, which starts at the edge named first: each of them here. A boss
// across a straight valley between two planes is the second shape, valid without
// the patch too.
//
// Without the patch the contact on the outer cone ran back over itself at the
// ridge where the chain started there, and the body was not valid: across cones
// of 8 and 3 degrees with the boss's seam above the outer cone's.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kDegree = 0.017453292519943295;
constexpr double kBoss   = 10.0;  // the boss's radius
constexpr double kRidge  = 100.0; // the round ridge's
constexpr double kRadius = 1.5;   // of the roundings

TopoDS_Shape joined(const TopoDS_Shape& a, const TopoDS_Shape& b) {
  if (a.IsNull() || b.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Fuse fuse(a, b);
  return fuse.IsDone() && !fuse.HasErrors() ? fuse.Shape() : TopoDS_Shape();
}

// The boss about the upright line at x, from z0 to z1, its seam at `seam`
// degrees from the x axis.
TopoDS_Shape boss(double x, double z0, double z1, double seam) {
  const gp_Dir from(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0);
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, 0, z0), gp_Dir(0, 0, 1), from), kBoss, z1 - z0).Shape();
}

// Two cones that fall outwards by `inner` and `outer` degrees and meet in the
// circle of radius 100 at z = 0, on a round plate, the boss on that circle.
TopoDS_Shape boss_across_round_ridge(double inner, double outer, double seam) {
  const double rise = 50.0 * std::tan(inner * kDegree);
  const double fall = 50.0 * std::tan(outer * kDegree);
  const auto   at   = [](double z) { return gp_Ax2(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1)); };
  const TopoDS_Shape top   = BRepPrimAPI_MakeCone(at(0.0), kRidge, 50.0, rise).Shape();
  const TopoDS_Shape skirt = BRepPrimAPI_MakeCone(at(-fall), 150.0, kRidge, fall).Shape();
  const TopoDS_Shape plate = BRepPrimAPI_MakeCylinder(at(-fall - 20.0), 150.0, 20.0).Shape();
  return joined(joined(joined(top, skirt), plate), boss(kRidge, -5.0, 25.0, seam));
}

// A block whose top rises by `left` and `right` degrees from the y axis, the
// boss in the middle of that valley.
TopoDS_Shape boss_across_valley(double left, double right, double seam) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-40, -40, -30));
  outline.Add(gp_Pnt(-40, -40, 40.0 * std::tan(left * kDegree)));
  outline.Add(gp_Pnt(0, -40, 0));
  outline.Add(gp_Pnt(40, -40, 40.0 * std::tan(right * kDegree)));
  outline.Add(gp_Pnt(40, -40, -30));
  outline.Close();
  const TopoDS_Shape block =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire(), true).Face(), gp_Vec(0, 80, 0)).Shape();
  return joined(block, boss(0.0, -10.0, 20.0, seam));
}

// The foot rounded all round, from each of its edges on in turn: each time one
// valid solid of the volume `wanted`.
void check_from_each_edge(const TopoDS_Shape& body, double x, double wanted, const char* what) {
  CHECK(port::valid(body));
  if (body.IsNull()) {
    return;
  }
  std::vector<TopoDS_Edge> foot = port::edges_where(body, [x](const gp_Pnt& p) {
    return std::abs(std::hypot(p.X() - x, p.Y()) - kBoss) < 1e-6 && p.Z() < 6.0;
  });
  CHECK(foot.size() >= 3);
  for (std::size_t first = 0; first < foot.size(); ++first) {
    const TopoDS_Shape result = port::rounded(body, foot, kRadius);
    const bool         right  = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
    const double       volume = result.IsNull() ? 0.0 : port::volume_of(result);
    std::printf("%s, from edge %zu of %zu: %.4f mm3%s\n", what, first + 1, foot.size(), volume,
                right ? "" : ", not one valid solid");
    CHECK(right);
    CHECK(std::abs(volume - wanted) <= 1.0);
    std::rotate(foot.begin(), foot.begin() + 1, foot.end());
  }
}

void test_foot_of_a_boss_across_a_round_ridge() {
  // The reported body: the boss's seam above the outer cone's.
  check_from_each_edge(boss_across_round_ridge(8, 3, 0), kRidge, 1680669.59, "cones of 8 and 3 degrees");
  // Turning the other way.
  check_from_each_edge(boss_across_round_ridge(3, 8, 0), kRidge, 1819222.03, "cones of 3 and 8 degrees");
  // Just past the angle from which the vertex counts as a turn, and just short of it.
  check_from_each_edge(boss_across_round_ridge(3.1, 3, 0), kRidge, 1601570.91, "cones of 3.1 and 3 degrees");
  check_from_each_edge(boss_across_round_ridge(3.05, 3, 0), kRidge, 1600769.52, "cones of 3.05 and 3 degrees");
}

void test_foot_of_a_boss_across_a_straight_valley() {
  check_from_each_edge(boss_across_valley(2, 3, 0), 0.0, 203847.50, "a valley of 2 and 3 degrees");
}

} // namespace

MITCAD_PORT_TEST("7859", test_foot_of_a_boss_across_a_round_ridge);
MITCAD_PORT_TEST("7859", test_foot_of_a_boss_across_a_straight_valley);
