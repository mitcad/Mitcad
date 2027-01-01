// SPDX-License-Identifier: MIT
// Port patch 7160: both arcs of a boss's foot across a rim, or of a hole's
// mouth across a round valley, chamfered at once with the wall's seam beside
// the place where they cross it.
//
// The bodies are those of port patch 7131: a flat top of radius 20 with a cone
// falling away from its rim, a boss of radius 8 on the rim; or the same turned
// inside out, a hole on the rim of a dish. The foot crosses the rim at 101.5
// and 258.5 degrees from the outward direction. Where the wall's seam lies is
// of no account to the shape, so each body is held against the one with its
// seam at 0, on the cone and far from the rim.
//
// - The seam on the flat top's arc, 1.7 to 12 degrees past the rim: the two
//   contacts on the wall cross past the end of the flat side's, a short piece
//   there, and were not prolonged far enough to be found: not built.
// - The seam within a degree of the second crossing, at 16 degrees: the cut of
//   the cone's bevel by the flat top, 0.006 mm long, ran back on itself: not
//   valid.
//
// Port patches 8307 (W-307), each over some hundredths of a degree of the seam:
//
// - 3 degrees, the seam at 98.59: the boolean made the foot's edge from the
//   seam to the rim 4.2e-4 mm off the wall, the chamfer's guide followed it,
//   and the two bevels' ends on the rim did not meet: not built.
// - The contacts cross less than 0.001 mm beside the seam: the seam was cut at
//   the crossing and once more beside it: not valid.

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
constexpr double kWall   = 8.0;
constexpr double kOuter  = 44.0;

enum class Wall { Boss, Hole };

double fall(double degrees) { return std::tan(degrees * kDegree); }

TopoDS_Shape made(Wall wall, double slope, double seam) {
  const double       top  = (kOuter - kRim) * fall(slope);
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(kOuter, kRim, top).Shape();
  const gp_Dir       from(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0);
  const gp_Ax2       axis(gp_Pnt(kRim, 0.0, wall == Wall::Boss ? 0.3 : -5.0), gp_Dir(0.0, 0.0, 1.0), from);
  const TopoDS_Shape round = BRepPrimAPI_MakeCylinder(axis, kWall, 40.0).Shape();
  if (wall == Wall::Boss) {
    return BRepAlgoAPI_Fuse(cone, round).Shape();
  }
  // (The block's floor lies above the cone's, so that one solid is left.)
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -30.0, 0.1), gp_Pnt(30.0, 30.0, top + 20.0)).Shape();
  return BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(block, cone).Shape(), round).Shape();
}

// What the chamfer of the wall's two arcs at once adds or takes away; 0 where
// it does not give one valid solid.
double changed(Wall wall, double slope, double distance, double seam) {
  const TopoDS_Shape             body = made(wall, slope, seam);
  const std::vector<TopoDS_Edge> arcs = port::edges_where(body, [slope](const gp_Pnt& mid) {
    const double floor = (kOuter - std::max(std::hypot(mid.X(), mid.Y()), kRim)) * fall(slope);
    return std::abs(std::hypot(mid.X() - kRim, mid.Y()) - kWall) < 1e-4 && std::abs(mid.Z() - floor) < 1e-4;
  });
  CHECK(arcs.size() >= 2); // (three where the seam cuts one)
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given; // (a chain ends where it turns)
  for (const TopoDS_Edge& arc : arcs) {
    given.Add(arc);
  }
  chamfer.StopChainsAtTurns(given);
  for (const TopoDS_Edge& arc : arcs) {
    if (chamfer.Contour(arc) == 0) {
      chamfer.Add(distance, arc);
    }
  }
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  if (!port::valid(result) || port::count_of(result, TopAbs_SOLID) != 1) {
    return 0.0;
  }
  CHECK(port::max_tolerance(result) < 0.02);
  return std::abs(port::volume_of(result) - port::volume_of(body));
}

void same_wherever_the_seam_lies(Wall wall, double slope, double distance, const std::vector<double>& seams) {
  const double far = changed(wall, slope, distance, 0.0);
  CHECK(far > 0.0);
  for (const double seam : seams) {
    const double near = changed(wall, slope, distance, seam);
    std::printf("%s, slope %g, chamfered by %g, seam at %g: %.6f mm3; at 0: %.6f\n", wall == Wall::Boss ? "boss" : "hole",
                slope, distance, seam, near, far);
    CHECK(std::abs(near - far) <= 1e-3 * far);
  }
}

// The reported places.
void test_foot_with_the_seam_beside_the_rim() {
  for (const double slope : {6.0, 16.0}) {
    same_wherever_the_seam_lies(Wall::Boss, slope, 1.0, {101.0, 103.0, 107.0, 110.0, 115.0, 258.0});
  }
}

// At 25 degrees by 2 the contacts cross 0.106 rad past the end of one, farther
// than the 0.1 by which a long contact was prolonged; by 1, 0.5 and at 3
// degrees they cross nearer.
void test_other_sizes_and_slopes() {
  same_wherever_the_seam_lies(Wall::Boss, 16.0, 0.5, {103.0, 106.0});
  same_wherever_the_seam_lies(Wall::Boss, 16.0, 2.0, {105.0, 120.0, 240.0});
  same_wherever_the_seam_lies(Wall::Boss, 3.0, 1.0, {102.0});
  same_wherever_the_seam_lies(Wall::Boss, 25.0, 1.0, {104.0, 250.0});
  same_wherever_the_seam_lies(Wall::Boss, 25.0, 2.0, {104.0, 250.0});
}

// 0.006 mm of the flat top's outline at the second crossing, the seam on
// either side of it.
void test_short_cut_over_the_rim() {
  same_wherever_the_seam_lies(Wall::Boss, 16.0, 1.0, {257.7, 258.4, 258.5, 258.6});
}

void test_mouth_with_the_seam_beside_the_valley() {
  same_wherever_the_seam_lies(Wall::Hole, 16.0, 1.0, {104.0, 110.0});
  same_wherever_the_seam_lies(Wall::Hole, 6.0, 1.0, {258.0, 258.8});
}

// The foot's edges on the slope as the boolean makes them, without a chamfer: on
// the wall and on the cone, and no wider than such a section is elsewhere.
void test_foot_s_edges_lie_on_the_wall() {
  for (const Wall wall : {Wall::Boss, Wall::Hole}) {
    for (const double seam : {98.585, 98.59, 98.6}) {
      const TopoDS_Shape             body = made(wall, 3.0, seam);
      const std::vector<TopoDS_Edge> arcs = port::edges_where(body, [](const gp_Pnt& mid) {
        const double out = std::hypot(mid.X(), mid.Y());
        return out > kRim + 1e-3 && std::abs(std::hypot(mid.X() - kRim, mid.Y()) - kWall) < 1e-2
               && std::abs(mid.Z() - (kOuter - out) * fall(3.0)) < 1e-2;
      });
      CHECK(!arcs.empty());
      double off = 0.0, widest = 0.0;
      for (const TopoDS_Edge& arc : arcs) {
        double                        first = 0.0, last = 0.0;
        const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(arc, first, last);
        for (int i = 0; i <= 200; ++i) {
          const gp_Pnt at = curve->Value(first + (last - first) * i / 200.0);
          off             = std::max(off, std::abs(std::hypot(at.X() - kRim, at.Y()) - kWall));
          off             = std::max(off, std::abs(at.Z() - (kOuter - std::hypot(at.X(), at.Y())) * fall(3.0)));
        }
        widest = std::max(widest, BRep_Tool::Tolerance(arc));
      }
      std::printf("%s, slope 3, seam at %g: the foot's edges %.1e mm off, tolerance %.1e\n",
                  wall == Wall::Boss ? "boss" : "hole", seam, off, widest);
      CHECK(off < 1e-5);
      CHECK(widest < 1e-5);
    }
  }
}

void test_bevels_ending_apart_on_the_rim() {
  same_wherever_the_seam_lies(Wall::Boss, 3.0, 1.0, {98.58, 98.585, 98.59, 98.6});
  same_wherever_the_seam_lies(Wall::Hole, 3.0, 1.0, {98.59});
}

// By 0.5 the contacts cross at 101.3530 degrees, by 1 at 101.1689, and mirrored.
void test_contacts_crossing_beside_the_seam() {
  same_wherever_the_seam_lies(Wall::Boss, 6.0, 0.5, {101.3475, 101.35, 258.65});
  same_wherever_the_seam_lies(Wall::Hole, 6.0, 0.5, {101.35});
  same_wherever_the_seam_lies(Wall::Boss, 6.0, 1.0, {101.166});
}

} // namespace

MITCAD_PORT_TEST("7160", test_foot_with_the_seam_beside_the_rim);
MITCAD_PORT_TEST("7160", test_other_sizes_and_slopes);
MITCAD_PORT_TEST("7160", test_short_cut_over_the_rim);
MITCAD_PORT_TEST("7160", test_mouth_with_the_seam_beside_the_valley);
MITCAD_PORT_TEST("7160", test_foot_s_edges_lie_on_the_wall);
MITCAD_PORT_TEST("7160", test_bevels_ending_apart_on_the_rim);
MITCAD_PORT_TEST("7160", test_contacts_crossing_beside_the_seam);
