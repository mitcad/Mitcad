// SPDX-License-Identifier: MIT
// Port patch 7037: one of the two arcs of a boss's foot rounded up to the
// ridge both end at.
//
// The roof and the boss of port patch 6953's test: the ridge along x at
// z = 14, the boss of radius 20 across it, its foot two arcs that meet at the
// ridge's ends. One arc is rounded or chamfered, the other left sharp. Past
// the ridge the blend lies above the other slope everywhere, and that slope's
// plane, prolonged, cuts it only far along the arc. Without the patch the end
// was closed there or nowhere: an invalid body, a valid one 843 mm3 larger,
// or none. With it a plane face on the ridge closes the end.
//
// The volume a rounding adds is that under the ball that rolls along the
// arc's slope, up to the ridge's plane, integrated without OCCT.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <NCollection_Map.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kDegree = 0.017453292519943295;
constexpr double kBoss   = 20.0;
constexpr double kRidge  = 14.0;
constexpr double kHalf   = 44.0;

// The roof's slopes in degrees: at y < 0 and at y > 0.
struct Slopes {
  double front;
  double back;
};

double top_at(const Slopes& slopes, double y) {
  return kRidge - std::abs(y) * std::tan((y < 0.0 ? slopes.front : slopes.back) * kDegree);
}

TopoDS_Shape roof_of(const Slopes& slopes) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-kHalf, -kHalf, 0.0));
  outline.Add(gp_Pnt(-kHalf, kHalf, 0.0));
  outline.Add(gp_Pnt(-kHalf, kHalf, top_at(slopes, kHalf)));
  outline.Add(gp_Pnt(-kHalf, 0.0, kRidge));
  outline.Add(gp_Pnt(-kHalf, -kHalf, top_at(slopes, -kHalf)));
  outline.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(2.0 * kHalf, 0.0, 0.0)).Shape();
}

// The roof with its boss, the boss's seam at `seam` degrees from the ridge.
TopoDS_Shape roof_with_boss(const Slopes& slopes, double seam) {
  const gp_Dir from(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0);
  const gp_Ax2 axis(gp_Pnt(0.0, 0.0, 2.0), gp_Dir(0.0, 0.0, 1.0), from);
  return BRepAlgoAPI_Fuse(roof_of(slopes), BRepPrimAPI_MakeCylinder(axis, kBoss, 33.0).Shape()).Shape();
}

// The foot's edges at y > 0 (`side` 1), at y < 0 (-1) or all of them (0).
std::vector<TopoDS_Edge> foot_of(const TopoDS_Shape& body, const Slopes& slopes, int side) {
  return port::edges_where(body, [&](const gp_Pnt& mid) {
    return std::abs(std::hypot(mid.X(), mid.Y()) - kBoss) < 1e-4
           && std::abs(mid.Z() - top_at(slopes, mid.Y())) < 1e-4 && (side == 0 || (mid.Y() > 0.0) == (side > 0));
  });
}

// The edges rounded or chamfered as MitCad selects them: the contours stop
// where their edges turn unless the next edge is given too.
TopoDS_Shape dressed(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double size, bool round) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  if (round) {
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (fillet.Contour(edge) == 0) {
        fillet.Add(size, edge);
      }
    }
    return port::built(fillet, "fillet");
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  chamfer.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(size, edge);
    }
  }
  return port::built(chamfer, "chamfer");
}

// The volume the dressup of one side's arc (or both) adds; 0 where it does
// not give one valid solid.
double added(const Slopes& slopes, double seam, int side, double size, bool round) {
  const TopoDS_Shape             body = roof_with_boss(slopes, seam);
  const std::vector<TopoDS_Edge> foot = foot_of(body, slopes, side);
  CHECK(!foot.empty());
  const TopoDS_Shape result = dressed(body, foot, size, round);
  const bool         ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  const double       volume = ok ? port::volume_of(result) - port::volume_of(body) : 0.0;
  std::printf("%s %g, slopes %g and %g, seam at %g, side %d: %s, %.6f added, tolerance %.2g\n",
              round ? "rounding" : "chamfer", size, slopes.front, slopes.back, seam, side,
              ok ? "one valid solid" : "not one valid solid", volume, ok ? port::max_tolerance(result) : 0.0);
  CHECK(ok);
  return volume;
}

// Each arc of the foot alone, the seam at the ridge's end and away from it.
void check_each_arc(const Slopes& slopes, double radius, double front, double back) {
  for (const double seam : {0.0, 45.0}) {
    CHECK(std::abs(added(slopes, seam, -1, radius, true) - front) < 1e-3 * front);
    CHECK(std::abs(added(slopes, seam, 1, radius, true) - back) < 1e-3 * back);
  }
}

void test_one_arc_rounded() {
  check_each_arc({3.0, 3.0}, 2.0, 51.01828, 51.01828);
  check_each_arc({8.0, 8.0}, 2.0, 44.99870, 44.99870);
  check_each_arc({3.0, 3.0}, 0.5, 3.13855, 3.13855);
  check_each_arc({3.0, 3.0}, 4.0, 208.34798, 208.34798);
}

void test_one_arc_rounded_at_a_slight_ridge() {
  check_each_arc({2.5, 2.5}, 2.0, 51.67726, 51.67726);
  check_each_arc({1.0, 1.0}, 2.0, 53.72068, 53.72068);
}

void test_one_arc_rounded_between_uneven_slopes() {
  check_each_arc({3.0, 5.0}, 2.0, 51.01828, 48.48900);
  check_each_arc({0.0, 3.0}, 2.0, 55.14007, 51.01828);
}

void test_one_arc_chamfered() {
  for (const double slope : {3.0, 1.0}) {
    const Slopes slopes{slope, slope};
    const double both = added(slopes, 45.0, 0, 2.0, false);
    for (const int side : {-1, 1}) {
      CHECK(std::abs(added(slopes, 45.0, side, 2.0, false) - 0.5 * both) < 1e-3 * both);
    }
  }
}

// A square boss, its flat wall across the ridge: one of the wall's two foot
// edges, from the ridge to the boss's corner. The section's area times the
// edge's length.
void test_flat_wall() {
  for (const double slope : {3.0, 8.0}) {
    const Slopes       slopes{slope, slope};
    const TopoDS_Shape boss = BRepPrimAPI_MakeBox(gp_Pnt(-kBoss, -kBoss, 2.0), gp_Pnt(kBoss, kBoss, 35.0)).Shape();
    const TopoDS_Shape body = BRepAlgoAPI_Fuse(roof_of(slopes), boss).Shape();
    const double       wanted = 4.0 * (1.0 - 0.25 * 180.0 * kDegree) * kBoss / std::cos(slope * kDegree);
    for (const int side : {-1, 1}) {
      const std::vector<TopoDS_Edge> foot = port::edges_where(body, [&](const gp_Pnt& mid) {
        return std::abs(mid.X() - kBoss) < 1e-4 && std::abs(std::abs(mid.Y()) - 0.5 * kBoss) < 1e-4
               && (mid.Y() > 0.0) == (side > 0) && std::abs(mid.Z() - top_at(slopes, mid.Y())) < 1e-4;
      });
      CHECK(foot.size() == 1);
      const TopoDS_Shape result = dressed(body, foot, 2.0, true);
      CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
      const double volume = result.IsNull() ? 0.0 : port::volume_of(result) - port::volume_of(body);
      std::printf("a flat wall, slopes %g, side %d: %.6f added, %.6f wanted\n", slope, side, volume, wanted);
      CHECK(std::abs(volume - wanted) < 1e-3 * wanted);
    }
  }
}

// A boundary: a boss of two arcs on a flat floor, its walls meeting at convex
// creases of 3 degrees; `parted`: body and foot parted at x = 0. No ridge ends
// there: the contour of one edge runs on over both creases round the whole
// foot, as before (mitcad#2768). Added: the section under the ball swept along
// the arcs and turned about the creases.
void check_flat_floor(bool parted) {
  const double       turn = 3.0 * kDegree;
  const double       off  = kBoss * std::sin(0.5 * turn);
  const gp_Dir       up(0.0, 0.0, 1.0);
  const TopoDS_Shape front = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, off, 2.0), up), kBoss, 30.0).Shape();
  const TopoDS_Shape back  = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, -off, 2.0), up), kBoss, 30.0).Shape();
  const TopoDS_Shape floor = BRepPrimAPI_MakeBox(gp_Pnt(-40.0, -40.0, 0.0), gp_Pnt(40.0, 40.0, 5.0)).Shape();
  const TopoDS_Shape whole = BRepAlgoAPI_Fuse(floor, BRepAlgoAPI_Common(front, back).Shape()).Shape();
  const TopoDS_Shape left  = BRepPrimAPI_MakeBox(gp_Pnt(-60.0, -60.0, -10.0), gp_Pnt(0.0, 60.0, 50.0)).Shape();
  const TopoDS_Shape right = BRepPrimAPI_MakeBox(gp_Pnt(0.0, -60.0, -10.0), gp_Pnt(60.0, 60.0, 50.0)).Shape();
  const TopoDS_Shape halves =
    BRepAlgoAPI_Fuse(BRepAlgoAPI_Common(whole, left).Shape(), BRepAlgoAPI_Common(whole, right).Shape()).Shape();
  const TopoDS_Shape& body = parted ? halves : whole;
  const std::vector<TopoDS_Edge> foot = port::edges_where(body, [&](const gp_Pnt& mid) {
    return std::abs(mid.Z() - 5.0) < 1e-4 && mid.X() > -1.0 && mid.Y() < -1.0 && std::hypot(mid.X(), mid.Y()) < 21.0;
  });
  CHECK(foot.size() == 1);
  const TopoDS_Shape result = dressed(body, foot, 2.0, true);
  CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
  const double pi      = 180.0 * kDegree;
  const double section = 4.0 - pi;                                       // under a ball of radius 2 in a square corner
  const double middle  = 2.0 * (10.0 - 3.0 * pi) / (3.0 * (4.0 - pi));   // of the section, from the wall
  const double wanted  = section * ((2.0 * pi - 2.0 * turn) * (kBoss + middle) + 2.0 * turn * middle);
  const double volume  = result.IsNull() ? 0.0 : port::volume_of(result) - port::volume_of(body);
  std::printf("a foot with slight creases on a flat floor, %s: %.6f added, %.6f wanted\n",
              parted ? "parted" : "whole", volume, wanted);
  CHECK(std::abs(volume - wanted) < 1e-3 * wanted);
}

void test_flat_floor_runs_on() {
  check_flat_floor(false);
  check_flat_floor(true);
}

} // namespace

MITCAD_PORT_TEST("7037", test_one_arc_rounded);
MITCAD_PORT_TEST("7037", test_flat_floor_runs_on);
MITCAD_PORT_TEST("7037", test_flat_wall);
MITCAD_PORT_TEST("7037", test_one_arc_rounded_at_a_slight_ridge);
MITCAD_PORT_TEST("7037", test_one_arc_rounded_between_uneven_slopes);
MITCAD_PORT_TEST("7037", test_one_arc_chamfered);
