// SPDX-License-Identifier: MIT
// Port patch 6953: the foot of a boss rounded across the ridge it stands on.
//
// A roof (its ridge along x) with a boss of radius 20 across the ridge. The
// boss's foot is two arcs that meet at the ridge's ends; the seam of its
// cylinder starts at one of them, or lies between them. Both arcs are rounded
// or chamfered, the ridge left sharp.
//
// - Slopes of 3 degrees: the two blends meet in the ridge's plane, their
//   contacts on the cylinder at a point of the seam. Without the patch the
//   crossing at the ridge's other end was taken, and the body was wrong or
//   open.
// - Slopes of 2.5 and 1 degrees: the slopes meet within the tenth of a radian
//   that counts as tangent, and one blend ran on over the ridge. It is to
//   stop there as at a steeper one.
// - Slopes of 0.2 degrees and less: the two blends are all but tangent along
//   the whole curve they meet in, and the general intersection finds a piece of
//   it only.
// - Each arc in two edges that meet halfway, as a symmetric draft about x = 0
//   leaves them: it cuts the whole body there and joins it again.
// - Slopes of different angles, one of them flat too: the blends meet in a
//   plane that leans, their contacts beside the seam.
//
// - One of two arcs given, on a flat floor: a boss whose wall is two arcs of
//   radius 20 meeting at creases of 3 degrees. The contour runs on round the
//   whole foot, as no other contour takes the other arc.
// - Both given, the creases 0.00125 rad as walls fitted one by one meet, on a
//   flat floor and on a cylinder's side: they are no ridge, and one contour
//   runs round.
//
// The volume a rounding adds is that under the ball that rolls along one
// slope, over the ridge and along the other, integrated without OCCT
// (rounding_volume in geometry/tests/test_fillet_boss_foot_ridge.cpp; for two
// different slopes the mean of theirs). A chamfered body does not depend on
// where the seam lies: its volume with the seam at the ridge is compared with
// the one with the seam away from it.

#include <array>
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
#include <ShapeUpgrade_UnifySameDomain.hxx>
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

// The roof with its boss, the boss's seam at `seam` degrees from the ridge, its
// radius `wider` than kBoss.
TopoDS_Shape roof_with_boss(const Slopes& slopes, double seam, double wider) {
  BRepBuilderAPI_MakePolygon  outline;
  outline.Add(gp_Pnt(-kHalf, -kHalf, 0.0));
  outline.Add(gp_Pnt(-kHalf, kHalf, 0.0));
  outline.Add(gp_Pnt(-kHalf, kHalf, top_at(slopes, kHalf)));
  outline.Add(gp_Pnt(-kHalf, 0.0, kRidge));
  outline.Add(gp_Pnt(-kHalf, -kHalf, top_at(slopes, -kHalf)));
  outline.Close();
  const TopoDS_Shape roof =
    BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(outline.Wire()).Face(), gp_Vec(2.0 * kHalf, 0.0, 0.0)).Shape();
  const gp_Dir from(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0);
  const gp_Ax2 axis(gp_Pnt(0.0, 0.0, 2.0), gp_Dir(0.0, 0.0, 1.0), from);
  return BRepAlgoAPI_Fuse(roof, BRepPrimAPI_MakeCylinder(axis, kBoss + wider, 33.0).Shape()).Shape();
}

// The body cut at x = 0 and joined again, the edges left as they are cut.
TopoDS_Shape cut_and_joined(const TopoDS_Shape& body) {
  const TopoDS_Shape left  = BRepPrimAPI_MakeBox(gp_Pnt(-60.0, -60.0, -10.0), gp_Pnt(0.0, 60.0, 50.0)).Shape();
  const TopoDS_Shape right = BRepPrimAPI_MakeBox(gp_Pnt(0.0, -60.0, -10.0), gp_Pnt(60.0, 60.0, 50.0)).Shape();
  const TopoDS_Shape both =
    BRepAlgoAPI_Fuse(BRepAlgoAPI_Common(body, left).Shape(), BRepAlgoAPI_Common(body, right).Shape()).Shape();
  ShapeUpgrade_UnifySameDomain faces(both, false, true, false);
  faces.Build();
  return faces.Shape();
}

// The foot's edges: on the cylinder, their middles on a slope.
std::vector<TopoDS_Edge> foot_of(const TopoDS_Shape& body, const Slopes& slopes, double wider) {
  return port::edges_where(body, [&](const gp_Pnt& mid) {
    return std::abs(std::hypot(mid.X(), mid.Y()) - kBoss - wider) < 1e-4 && std::abs(mid.Z() - top_at(slopes, mid.Y())) < 1e-4;
  });
}

// The foot's edges all rounded or chamfered, as MitCad selects them: the
// contours stop where their edges turn unless the next edge is given too.
TopoDS_Shape dressed(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& foot, double size, bool round) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : foot) {
    given.Add(edge);
  }
  if (round) {
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.StopChainsAtTurns(given);
    for (const TopoDS_Edge& edge : foot) {
      if (fillet.Contour(edge) == 0) {
        fillet.Add(size, edge);
      }
    }
    return port::built(fillet, "fillet");
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(true);
  chamfer.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : foot) {
    if (chamfer.Contour(edge) == 0) {
      chamfer.Add(size, edge);
    }
  }
  return port::built(chamfer, "chamfer");
}

// The volume the foot's rounding (or chamfer) of `size` adds; 0 where it does
// not give one valid solid. (A seam between the arcs splits one of them.)
// `quartered`: each arc in two edges. `wider`: roof_with_boss. `worst`: the
// tolerance not to be reached, where it is not the usual one.
double added(const Slopes& slopes, double seam, double size, bool round, bool quartered = false, double wider = 0.0,
             double worst = 0.0) {
  const TopoDS_Shape             whole = roof_with_boss(slopes, seam, wider);
  const TopoDS_Shape             body  = quartered ? cut_and_joined(whole) : whole;
  const std::vector<TopoDS_Edge> foot = foot_of(body, slopes, wider);
  CHECK(port::valid(body));
  CHECK(foot.size() == (quartered ? 4u : seam == 0.0 ? 2u : 3u));
  const TopoDS_Shape result = dressed(body, foot, size, round);
  const bool         ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  const double       volume = ok ? port::volume_of(result) - port::volume_of(body) : 0.0;
  const double       loose  = ok ? port::max_tolerance(result) : 0.0;
  std::printf("%s %g, slopes %g and %g, seam at %g, %d edges: %s, %.6f added, tolerance %.2g\n",
              round ? "rounding" : "chamfer", size, slopes.front, slopes.back, seam, static_cast<int>(foot.size()),
              ok ? "one valid solid" : "not one valid solid", volume, loose);
  CHECK(ok);
  // (The two blends touch the cylinder, and so each other, where their
  // contacts cross. The curve they meet in ends there; the kernel's ran past
  // the point onto another branch, a vertex of up to 0.038 covering it.
  // Between slopes of different angles one of 0.015 is left.)
  const double limit = worst > 0.0 ? worst : slopes.front == slopes.back ? 0.01 : 0.03;
  if (loose >= limit) {
    // (With its number, for a platform whose whole log is not at hand.)
    std::fprintf(stderr, "check failed: %s %g, slopes %g and %g, seam at %g, %d edges: tolerance %.9g mm\n",
                 round ? "rounding" : "chamfer", size, slopes.front, slopes.back, seam, static_cast<int>(foot.size()),
                 loose);
  }
  CHECK(loose < limit);
  return volume;
}

void check_rounded(const Slopes& slopes, double radius, double wanted) {
  for (const double seam : {0.0, 45.0}) {
    const double volume = added(slopes, seam, radius, true);
    CHECK(std::abs(volume - wanted) < 2e-4 * wanted);
  }
}

void test_rounded() {
  check_rounded({3.0, 3.0}, 2.0, 102.03651);
  check_rounded({3.0, 3.0}, 0.5, 6.27709);
  check_rounded({3.0, 3.0}, 4.0, 416.69561);
}

void test_arcs_in_two_edges() {
  for (const auto& [slope, radius, wanted] :
       {std::array{3.0, 2.0, 102.03651}, std::array{3.0, 4.0, 416.69561}, std::array{1.0, 2.0, 107.44136}}) {
    const double volume = added({slope, slope}, 0.0, radius, true, true);
    CHECK(std::abs(volume - wanted) < 2e-4 * wanted);
  }
  const Slopes slopes{3.0, 3.0};
  const double plain = added(slopes, 0.0, 2.0, false);
  CHECK(std::abs(added(slopes, 0.0, 2.0, false, true) - plain) < 2e-5 * plain);
}

// (Where the line between the two blends turns off near its end hangs on the
// last digits: the boss's radius moved by them, some of these left a vertex of
// 0.020, which the unmoved one did on Windows alone, mitcad#7651.)
void test_radius_moved_by_last_digits() {
  for (const double wider : {-1e-13, 1e-12, -1e-11, 1e-10, -1e-9}) {
    const double volume = added({1.0, 1.0}, 0.0, 2.0, true, true, wider);
    CHECK(std::abs(volume - 107.44136) < 2e-4 * 107.44136);
  }
}

void test_rounded_over_a_slight_ridge() {
  check_rounded({2.5, 2.5}, 2.0, 103.35448);
  check_rounded({1.0, 1.0}, 2.0, 107.44136);
}

void test_rounded_over_a_faint_ridge() {
  check_rounded({0.2, 0.2}, 2.0, 109.70490);
  check_rounded({0.1, 0.1}, 2.0, 109.99204);
  check_rounded({0.05, 0.05}, 2.0, 110.13597);
}

void test_rounded_between_uneven_slopes() {
  check_rounded({3.0, 5.0}, 2.0, 99.50712);
  check_rounded({1.0, 2.0}, 2.0, 106.06787);
  check_rounded({0.0, 3.0}, 2.0, 106.15832);
}

// (Port patch 7956: the two blends end 0.0025 apart on the ridge, and the curve
// they meet in ran past the cylinder there too, a tolerance of 0.046. On a boss of
// 10 across 0 and 10 degrees they end 0.005 apart, and that was 0.022.)
void test_rounded_where_the_blends_end_apart_on_the_ridge() {
  check_rounded({0.0, 5.0}, 4.0, 423.26178);
  const double volume = added({0.0, 10.0}, 0.0, 2.0, true, false, 10.0 - kBoss, 0.001);
  CHECK(std::abs(volume - 49.99078) < 2e-4 * 49.99078);
}

// (The volume: the section between the ball, the floor and the wall swept
// round the two arcs.)
void test_one_arc_given_runs_round() {
  const double d    = kBoss * std::sin(1.5 * kDegree);
  const auto   wall = [&](double y) {
    return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, y, 2.0), gp_Dir(0.0, 0.0, 1.0)), kBoss, 30.0).Shape();
  };
  const TopoDS_Shape slab  = BRepPrimAPI_MakeBox(gp_Pnt(-40.0, -40.0, 0.0), gp_Pnt(40.0, 40.0, 5.0)).Shape();
  const TopoDS_Shape boss  = BRepAlgoAPI_Common(wall(d), wall(-d)).Shape();
  const TopoDS_Shape body  = BRepAlgoAPI_Fuse(slab, boss).Shape();
  const std::vector<TopoDS_Edge> front = port::edges_where(body, [&](const gp_Pnt& mid) {
    return std::abs(mid.Z() - 5.0) < 1e-6 && std::abs(mid.X()) < 1e-3 && std::abs(mid.Y() + kBoss - d) < 1e-3;
  });
  CHECK(port::valid(body));
  CHECK(front.size() == 1);
  const TopoDS_Shape result = dressed(body, front, 2.0, true);
  const bool         ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  const double       volume = ok ? port::volume_of(result) - port::volume_of(body) : 0.0;
  std::printf("one arc of two given on a flat floor: %s, %.6f added\n", ok ? "one valid solid" : "not one valid solid",
              volume);
  CHECK(ok);
  CHECK(std::abs(volume - 108.482) < 0.02);
}

// (A round boss's volumes: what no ball resting on the floor outside the boss
// covers, integrated without OCCT. The cylinder's side falls away from the
// wall and takes less than the flat floor. The walls' creases take a little
// off: the share of the circle the arcs leave out, 0.0004 of it.)
void test_fitted_walls_creases_are_no_ridge() {
  const double d    = kBoss * std::sin(0.5 * 0.00125);
  const auto   wall = [&](double y) {
    return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, y, 2.0), gp_Dir(0.0, 0.0, 1.0)), kBoss, 30.0).Shape();
  };
  const TopoDS_Shape slab = BRepPrimAPI_MakeBox(gp_Pnt(-40.0, -40.0, 0.0), gp_Pnt(40.0, 40.0, 5.0)).Shape();
  // (Its seam underneath.)
  const gp_Ax2       lying(gp_Pnt(-40.0, 0.0, -95.0), gp_Dir(1.0, 0.0, 0.0), gp_Dir(0.0, 0.0, -1.0));
  const TopoDS_Shape barrel = BRepPrimAPI_MakeCylinder(lying, 100.0, 80.0).Shape();
  for (const bool flat : {true, false}) {
    const TopoDS_Shape& floor      = flat ? slab : barrel;
    const double        wanted     = flat ? 110.28013 : 86.92050;
    double              volumes[2] = {0.0, 0.0};
    for (const bool creased : {false, true}) {
      const TopoDS_Shape boss = creased ? BRepAlgoAPI_Common(wall(d), wall(-d)).Shape() : wall(0.0);
      const TopoDS_Shape body = BRepAlgoAPI_Fuse(floor, boss).Shape();
      // (Not the boss's seams and creases, which run up its wall.)
      const std::vector<TopoDS_Edge> foot = port::edges_where(body, [&](const gp_Pnt& mid) {
        return std::abs(std::hypot(mid.X(), mid.Y()) - kBoss) < 0.02 && mid.Z() > 2.5 && mid.Z() < 5.001;
      });
      CHECK(port::valid(body));
      CHECK(!creased || foot.size() >= 2);
      NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
      for (const TopoDS_Edge& edge : foot) {
        given.Add(edge);
      }
      BRepFilletAPI_MakeFillet fillet(body);
      fillet.StopChainsAtTurns(given);
      for (const TopoDS_Edge& edge : foot) {
        if (fillet.Contour(edge) == 0) {
          fillet.Add(2.0, edge);
        }
      }
      const TopoDS_Shape result = port::built(fillet, "fillet");
      const bool         ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
      volumes[creased ? 1 : 0]  = ok ? port::volume_of(result) - port::volume_of(body) : 0.0;
      std::printf("%s boss, %d edges in %d contours: %s, %.6f added\n", creased ? "creased" : "round",
                  static_cast<int>(foot.size()), fillet.NbContours(), ok ? "one valid solid" : "not one valid solid",
                  volumes[creased ? 1 : 0]);
      CHECK(ok);
      CHECK(fillet.NbContours() == 1);
    }
    CHECK(std::abs(volumes[0] - wanted) < 2e-5 * wanted);
    CHECK(std::abs(volumes[1] - volumes[0]) < 1e-3 * volumes[0]);
  }
}

// (The volume on a flat floor, the section's area times the way of its
// centroid round the boss; the slopes fall away and take a little less.)
void test_chamfered() {
  const double d    = 2.0;
  const double flat = 2.0 * 180.0 * kDegree * (kBoss + d / 3.0) * 0.5 * d * d;
  for (const Slopes& slopes : {Slopes{3.0, 3.0}, Slopes{1.0, 1.0}, Slopes{3.0, 5.0}, Slopes{0.0, 3.0}}) {
    const double at_ridge = added(slopes, 0.0, d, false);
    const double away     = added(slopes, 45.0, d, false);
    CHECK(std::abs(at_ridge - away) < 2e-5 * flat);
    CHECK(at_ridge > 0.999 * flat && at_ridge < flat);
  }
}

} // namespace

MITCAD_PORT_TEST("6953", test_rounded);
MITCAD_PORT_TEST("6953", test_arcs_in_two_edges);
MITCAD_PORT_TEST("6953", test_rounded_over_a_slight_ridge);
MITCAD_PORT_TEST("6953", test_rounded_over_a_faint_ridge);
MITCAD_PORT_TEST("6953", test_rounded_between_uneven_slopes);
MITCAD_PORT_TEST("6953", test_rounded_where_the_blends_end_apart_on_the_ridge);
MITCAD_PORT_TEST("6953", test_one_arc_given_runs_round);
MITCAD_PORT_TEST("6953", test_fitted_walls_creases_are_no_ridge);
MITCAD_PORT_TEST("6953", test_chamfered);
MITCAD_PORT_TEST("6953", test_radius_moved_by_last_digits);
