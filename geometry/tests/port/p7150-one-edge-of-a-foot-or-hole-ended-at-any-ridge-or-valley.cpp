// SPDX-License-Identifier: MIT
// Port patch 7150: one of the two edges of a boss's foot across a ridge, or
// of a hole's mouth across a valley, chamfered or rounded alone.
//
// Port patches 7037 and 7102 end the dressup of one arc of a foot over the
// ridge. Three kinds of it still ended short of the ridge, or were not built
// (the first is mended in 7102 itself by now):
//
// - a floor square to the boss (a flat top), where the dressup's contacts
//   are circles, with the seam of the boss's cylinder on that floor or at
//   the ridge's end;
// - the same turned inside out: a hole down through a valley, its two edges
//   convex and the valley concave. One bevel took 146 mm3 away where it
//   should take 13, and the checker accepted the body;
// - the seam between the vertex and the place where the blend leaves its
//   floor, or just before the vertex (0.1 to 0.3 mm from it here).
//
// The two edges dressed each alone overlap by next to nothing, so that their
// volumes together are that of both at once.
//
// And what stays as it was: a plate's rim that kinks inwards by 1.4 degrees,
// both its edges given, is one chain, and the blend runs on over the kink.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <functional>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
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
constexpr double kRim    = 20.0;
constexpr double kBoss   = 8.0;
constexpr double kOuter  = 44.0;
constexpr double kRidge  = 20.0; // the straight ridge's height
constexpr double kBase   = -10.0; // the straight floor's foot, below the block a hole goes through

double fall(double degrees) { return std::tan(degrees * kDegree); }

// A floor of two sides that meet at a ridge: its solid, its height over a
// point, whether the point is on the first side, and where the boss or the
// hole stands on the ridge.
struct Floor {
  TopoDS_Shape                       solid;
  std::function<double(double, double)> height;
  std::function<bool(double, double)>   first;
  double                             at = 0.0;
};

// A flat top of radius 20, a cone falling away from its rim.
Floor rim(double slope) {
  Floor floor;
  floor.solid  = BRepPrimAPI_MakeCone(kOuter, kRim, (kOuter - kRim) * fall(slope)).Shape();
  floor.height = [slope](double x, double y) {
    return (kOuter - std::max(std::hypot(x, y), kRim)) * fall(slope);
  };
  floor.first = [](double x, double y) { return std::hypot(x, y) < kRim; };
  floor.at    = kRim;
  return floor;
}

// A straight ridge along x, falling by `a` degrees at y < 0, by `b` at y > 0.
Floor roof(double a, double b) {
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-kOuter, -kOuter, kBase));
  outline.Add(gp_Pnt(-kOuter, kOuter, kBase));
  outline.Add(gp_Pnt(-kOuter, kOuter, kRidge - kOuter * fall(b)));
  outline.Add(gp_Pnt(-kOuter, 0.0, kRidge));
  outline.Add(gp_Pnt(-kOuter, -kOuter, kRidge - kOuter * fall(a)));
  outline.Close();
  Floor floor;
  floor.solid =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Shape(), gp_Vec(2.0 * kOuter, 0.0, 0.0)).Shape();
  floor.height = [a, b](double, double y) { return kRidge - std::abs(y) * fall(y < 0.0 ? a : b); };
  floor.first  = [](double, double y) { return y < 0.0; };
  return floor;
}

TopoDS_Shape cylinder(const Floor& floor, double z, double seam) {
  const gp_Dir from(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0);
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(floor.at, 0.0, z), gp_Dir(0.0, 0.0, 1.0), from), kBoss, 60.0).Shape();
}

// A boss standing on the floor's ridge.
TopoDS_Shape with_boss(const Floor& floor, double seam) {
  return BRepAlgoAPI_Fuse(floor.solid, cylinder(floor, 0.3, seam)).Shape();
}

// The same turned inside out: the floor's print in a block, a hole down
// through it where the boss stood.
TopoDS_Shape with_hole(const Floor& floor, double seam) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-40.0, -40.0, -5.0), gp_Pnt(40.0, 40.0, 30.0)).Shape();
  return BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(block, floor.solid).Shape(), cylinder(floor, -10.0, seam)).Shape();
}

// The edges on the first side (1), on the second (2) or on both (0).
std::vector<TopoDS_Edge> edges_on(const TopoDS_Shape& body, const Floor& floor, int side) {
  return port::edges_where(body, [&](const gp_Pnt& mid) {
    return std::abs(std::hypot(mid.X() - floor.at, mid.Y()) - kBoss) < 1e-4
           && std::abs(mid.Z() - floor.height(mid.X(), mid.Y())) < 1e-4
           && (side == 0 || floor.first(mid.X(), mid.Y()) == (side == 1));
  });
}

enum class Kind { Bevel, Round };

// The change of volume of the edges' dressup, the edges selected as MitCad
// does; 0 where it does not give one valid closed solid.
double changed(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, Kind kind, double size) {
  CHECK(!edges.empty());
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  TopoDS_Shape result;
  if (kind == Kind::Bevel) {
    BRepFilletAPI_MakeChamfer chamfer(body);
    chamfer.SetTangentEdges(true);
    chamfer.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (chamfer.Contour(edge) == 0) {
        chamfer.Add(size, edge);
      }
    }
    result = port::built(chamfer, "chamfer");
  } else {
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : edges) {
      if (fillet.Contour(edge) == 0) {
        fillet.Add(size, edge);
      }
    }
    result = port::built(fillet, "fillet");
  }
  const bool ok = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  CHECK(ok);
  if (!ok) {
    return 0.0;
  }
  CHECK(port::max_tolerance(result) < 0.02);
  return port::volume_of(result) - port::volume_of(body);
}

// Each edge alone against both at once; `sign` 1 for a boss's foot, which
// gains material, -1 for a hole.
void check(const char* what, const TopoDS_Shape& body, const Floor& floor, int sign, Kind kind, double size = 1.0) {
  const double first  = changed(body, edges_on(body, floor, 1), kind, size);
  const double second = changed(body, edges_on(body, floor, 2), kind, size);
  const double both   = changed(body, edges_on(body, floor, 0), kind, size);
  std::printf("%s, %s by %g: the first edge %.6f, the second %.6f, together %.6f, both at once %.6f\n", what,
              kind == Kind::Bevel ? "chamfered" : "rounded", size, first, second, first + second, both);
  CHECK(sign * first > 0.0 && sign * second > 0.0 && sign * both > 0.0);
  CHECK(std::abs(first + second - both) <= 0.01 * std::abs(both));
}

// The boss's seam on the cone, near the rim and on the top.
void test_foot_on_a_rim_wherever_the_seam_lies() {
  for (const double seam : {0.0, 100.0, 180.0}) {
    check("a foot on a rim of 16 degrees", with_boss(rim(16.0), seam), rim(16.0), 1, Kind::Bevel);
  }
  check("a foot on a rim of 6 degrees, the seam on the top", with_boss(rim(6.0), 180.0), rim(6.0), 1, Kind::Bevel);
  check("a foot on a rim of 16 degrees, the seam on the top", with_boss(rim(16.0), 180.0), rim(16.0), 1, Kind::Round);
}

// The seam at the ridge's end, and away from it.
void test_foot_across_a_ridge_flat_on_one_side() {
  for (const double slope : {6.0, 16.0}) {
    for (const double seam : {0.0, 45.0}) {
      check("a foot across a ridge flat on one side", with_boss(roof(0.0, slope), seam), roof(0.0, slope), 1,
            Kind::Bevel);
    }
  }
  check("a foot across a ridge flat on one side", with_boss(roof(0.0, 16.0), 0.0), roof(0.0, 16.0), 1, Kind::Round);
}

void test_hole_across_a_straight_valley() {
  check("a hole across a valley of 0 and 6 degrees", with_hole(roof(0.0, 6.0), 0.0), roof(0.0, 6.0), -1, Kind::Bevel);
  check("a hole across a valley of 0 and 16 degrees", with_hole(roof(0.0, 16.0), 0.0), roof(0.0, 16.0), -1,
        Kind::Bevel);
  check("a hole across a valley of 3 and 16 degrees", with_hole(roof(3.0, 16.0), 0.0), roof(3.0, 16.0), -1,
        Kind::Bevel);
  check("a hole across a valley of 3 and 16 degrees, the seam away", with_hole(roof(3.0, 16.0), 45.0), roof(3.0, 16.0),
        -1, Kind::Bevel);
  check("a hole across a valley of 3 and 16 degrees", with_hole(roof(3.0, 16.0), 0.0), roof(3.0, 16.0), -1,
        Kind::Round);
}

void test_hole_across_a_round_valley() {
  for (const double slope : {3.0, 6.0, 16.0}) {
    check("a hole across a round valley", with_hole(rim(slope), 0.0), rim(slope), -1, Kind::Bevel);
  }
  check("a hole across a round valley, the seam on the flat side", with_hole(rim(16.0), 180.0), rim(16.0), -1,
        Kind::Bevel);
  check("a hole across a round valley", with_hole(rim(16.0), 0.0), rim(16.0), -1, Kind::Round);
}

// The foot's vertices lie at 101.5 degrees from the outward direction and at
// 258.5, the places where the blends leave the floor at 103 and 257. (Both
// bevels at once are not right with the seam there, mitcad#7160: each alone
// against its volume with the seam elsewhere.)
void test_seam_beside_the_vertex() {
  const Floor        floor     = rim(16.0);
  const TopoDS_Shape elsewhere = with_boss(floor, 0.0);
  const double       first     = changed(elsewhere, edges_on(elsewhere, floor, 1), Kind::Bevel, 1.0);
  const double       second    = changed(elsewhere, edges_on(elsewhere, floor, 2), Kind::Bevel, 1.0);
  for (const double seam : {101.0, 102.0, 104.0, 260.0}) {
    const TopoDS_Shape body = with_boss(floor, seam);
    check("a foot on a rim, the seam beside the vertex", body, floor, 1, Kind::Round);
    const double one = changed(body, edges_on(body, floor, 1), Kind::Bevel, 1.0);
    const double two = changed(body, edges_on(body, floor, 2), Kind::Bevel, 1.0);
    std::printf("the seam at %g, chamfered: the first edge %.6f, the second %.6f, with it at 0 %.6f and %.6f\n", seam,
                one, two, first, second);
    CHECK(std::abs(one - first) <= 1e-3 * first);
    CHECK(std::abs(two - second) <= 1e-3 * second);
  }
}

// A plate 1 thick, 40 long, its far side kinking inwards by 1.4 degrees in the
// middle: the top's two edges there, both given, are one contour. (A contour
// of each, ended at the kink, failed on a design's plate.)
void test_rim_that_kinks_inwards_is_one_chain() {
  const double               rise = 20.0 * fall(0.7);
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-20.0, -10.0, 0.0));
  outline.Add(gp_Pnt(20.0, -10.0, 0.0));
  outline.Add(gp_Pnt(20.0, rise, 0.0));
  outline.Add(gp_Pnt(0.0, 0.0, 0.0));
  outline.Add(gp_Pnt(-20.0, rise, 0.0));
  outline.Close();
  const TopoDS_Shape plate =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Shape(), gp_Vec(0.0, 0.0, 1.0)).Shape();
  const std::vector<TopoDS_Edge> edges = port::edges_where(plate, [](const gp_Pnt& mid) {
    return std::abs(mid.Z() - 1.0) < 1e-6 && std::abs(std::abs(mid.X()) - 10.0) < 1e-6 && mid.Y() > -1.0;
  });
  CHECK(edges.size() == 2);
  if (edges.size() != 2) {
    return;
  }
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  constexpr double kSize  = 0.263;
  const double     length = 40.0 / std::cos(0.7 * kDegree);

  BRepFilletAPI_MakeChamfer chamfer(plate);
  chamfer.SetTangentEdges(true);
  chamfer.StopChainsAtTurns(given);
  chamfer.Add(kSize, edges[0]);
  CHECK(chamfer.NbContours() == 1 && chamfer.Contour(edges[1]) == 1);
  const TopoDS_Shape bevelled = port::built(chamfer, "chamfer");
  CHECK(port::valid(bevelled) && port::count_of(bevelled, TopAbs_SOLID) == 1);

  BRepFilletAPI_MakeFillet fillet(plate);
  fillet.StopChainsAtTurns(given);
  fillet.Add(kSize, edges[0]);
  CHECK(fillet.NbContours() == 1 && fillet.Contour(edges[1]) == 1);
  const TopoDS_Shape rounded = port::built(fillet, "fillet");
  CHECK(port::valid(rounded) && port::count_of(rounded, TopAbs_SOLID) == 1);
  if (bevelled.IsNull() || rounded.IsNull()) {
    return;
  }

  // The section taken away along the whole rim.
  const double before = port::volume_of(plate);
  const double bevel  = 0.5 * kSize * kSize * length;
  const double filled = (1.0 - 0.25 * 180.0 * kDegree) * kSize * kSize * length;
  std::printf("a rim that kinks inwards: the bevel takes %.6f away of %.6f, the rounding %.6f of %.6f\n",
              before - port::volume_of(bevelled), bevel, before - port::volume_of(rounded), filled);
  CHECK(std::abs(before - port::volume_of(bevelled) - bevel) <= 0.01 * bevel);
  CHECK(std::abs(before - port::volume_of(rounded) - filled) <= 0.01 * filled);
}

} // namespace

MITCAD_PORT_TEST("7150", test_foot_on_a_rim_wherever_the_seam_lies);
MITCAD_PORT_TEST("7150", test_foot_across_a_ridge_flat_on_one_side);
MITCAD_PORT_TEST("7150", test_hole_across_a_straight_valley);
MITCAD_PORT_TEST("7150", test_hole_across_a_round_valley);
MITCAD_PORT_TEST("7150", test_seam_beside_the_vertex);
MITCAD_PORT_TEST("7150", test_rim_that_kinks_inwards_is_one_chain);
