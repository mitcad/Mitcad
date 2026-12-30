// SPDX-License-Identifier: MIT
// Port patch 7102: one of the two arcs of a boss's foot rounded up to the
// curved ridge both end at.
//
// A flat top of radius 20 with a cone falling away from its rim, a boss of
// radius 8 standing on the rim: its foot is an arc on the top and one on the
// cone, which meet at the rim. One arc is rounded or chamfered, the other
// left sharp. Port patch 7037 ends the blend over a straight ridge, in a
// plane; the rim lies in none that stands along the boss. Without this patch
// no arc was built at a slope of 6 degrees, and at 16 the rounding on the top
// ran out short of the rim. With it the surface that stands on the rim along
// the boss closes the end.
//
// The volume a rounding adds is that under the ball that rolls along the arc,
// up to that surface, integrated without OCCT.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Tool.hxx>
#include <NCollection_Map.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kDegree = 0.017453292519943295;
constexpr double kRim    = 20.0;
constexpr double kBoss   = 8.0;
constexpr double kOuter  = 44.0;

enum class Side { top, cone, both };

const char* name_of(Side side) { return side == Side::top ? "top" : side == Side::cone ? "cone" : "both"; }

// The boss on the rim, its axis at `axis` from the rim's, its seam at `seam`
// degrees from the outward direction.
TopoDS_Shape boss_on_rim(double slope, double seam, double axis) {
  const double height = (kOuter - kRim) * std::tan(slope * kDegree);
  const gp_Dir up(0.0, 0.0, 1.0);
  const gp_Dir from(std::cos(seam * kDegree), std::sin(seam * kDegree), 0.0);
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(kOuter, kRim, height).Shape();
  const TopoDS_Shape boss =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(axis, 0.0, 0.3), up, from), kBoss, height + 15.0).Shape();
  return BRepAlgoAPI_Fuse(cone, boss).Shape();
}

std::vector<TopoDS_Edge> foot_of(const TopoDS_Shape& body, double slope, double axis, Side side) {
  return port::edges_where(body, [&](const gp_Pnt& mid) {
    const double out = std::hypot(mid.X(), mid.Y());
    const double floor = (kOuter - std::max(out, kRim)) * std::tan(slope * kDegree);
    return std::abs(std::hypot(mid.X() - axis, mid.Y()) - kBoss) < 1e-4 && std::abs(mid.Z() - floor) < 1e-4
           && (side == Side::both || (out < kRim) == (side == Side::top));
  });
}

// The edges rounded or chamfered as MitCad selects them: the contours stop
// where their edges turn unless the next edge is given too.
template <class Maker>
void add_all(Maker& maker, const std::vector<TopoDS_Edge>& edges, double size) {
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> given;
  for (const TopoDS_Edge& edge : edges) {
    given.Add(edge);
  }
  maker.StopChainsAtTurns(given);
  for (const TopoDS_Edge& edge : edges) {
    if (maker.Contour(edge) == 0) {
      maker.Add(size, edge);
    }
  }
}

// The volume the dressup of the edges adds; 0 where it does not give one
// valid solid.
double added_along(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& foot, double size, bool round) {
  CHECK(!foot.empty());
  TopoDS_Shape result;
  if (round) {
    BRepFilletAPI_MakeFillet fillet(body);
    add_all(fillet, foot, size);
    result = port::built(fillet, "fillet");
  } else {
    BRepFilletAPI_MakeChamfer chamfer(body);
    chamfer.SetTangentEdges(true);
    add_all(chamfer, foot, size);
    result = port::built(chamfer, "chamfer");
  }
  const bool   ok     = port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  const double volume = ok ? port::volume_of(result) - port::volume_of(body) : 0.0;
  std::printf("  %s, tolerance %.2g\n", ok ? "one valid solid" : "not one valid solid",
              ok ? port::max_tolerance(result) : 0.0);
  CHECK(ok);
  return volume;
}

double added(double slope, double seam, Side side, double size, bool round, double axis = kRim) {
  const TopoDS_Shape body   = boss_on_rim(slope, seam, axis);
  const double       volume = added_along(body, foot_of(body, slope, axis, side), size, round);
  std::printf("%s %g, a slope of %g, seam at %g, axis at %g, %s: %.6f added\n", round ? "rounding" : "chamfer",
              size, slope, seam, axis, name_of(side), volume);
  return volume;
}

// Each arc alone, and the two together what both rounded at once add.
void check_each_arc(double slope, double seam, double top, double cone) {
  const double on_top  = added(slope, seam, Side::top, 1.0, true);
  const double on_cone = added(slope, seam, Side::cone, 1.0, true);
  const double both    = added(slope, seam, Side::both, 1.0, true);
  CHECK(std::abs(on_top - top) < 2e-3 * top);
  CHECK(std::abs(on_cone - cone) < 2e-3 * cone);
  CHECK(std::abs(on_top + on_cone - both) < 0.01 * both);
}

void test_one_arc_rounded_at_a_curved_ridge() {
  check_each_arc(3.0, 0.0, 4.81291, 5.72580);
  check_each_arc(6.0, 0.0, 4.81291, 5.22730);
  check_each_arc(6.0, 100.0, 4.81291, 5.22730);
  check_each_arc(16.0, 0.0, 4.81291, 3.88060);
  check_each_arc(16.0, 180.0, 4.81291, 3.88060);
}

// The foot crossing the rim at 23 degrees (the axis at 13), 33 (14) and 34
// (27). At 14 and 27 the top's rounding ends in a full circle on the wall,
// whose parameter there may be a turn away.
void test_foot_crossing_the_ridge_at_a_shallow_angle() {
  const auto near = [](double volume, double wanted) { CHECK(std::abs(volume - wanted) < 2e-3 * wanted); };
  near(added(16.0, 0.0, Side::top, 1.0, true, 13.0), 8.6176);
  near(added(16.0, 0.0, Side::cone, 1.0, true, 13.0), 1.2314);
  near(added(16.0, 0.0, Side::top, 1.0, true, 14.0), 7.7822);
  near(added(6.0, 0.0, Side::top, 1.0, true, 27.0), 1.6428);
  near(added(6.0, 0.0, Side::cone, 1.0, true, 27.0), 8.7380);
}

void test_sizes_at_a_curved_ridge() {
  CHECK(std::abs(added(6.0, 0.0, Side::top, 0.5, true) - 1.18944) < 2e-3 * 1.18944);
  CHECK(std::abs(added(6.0, 0.0, Side::top, 2.0, true) - 19.68706) < 2e-3 * 19.68706);
}

void test_one_arc_chamfered_at_a_curved_ridge() {
  const double both  = added(6.0, 0.0, Side::both, 1.0, false);
  const double alone = added(6.0, 0.0, Side::top, 1.0, false) + added(6.0, 0.0, Side::cone, 1.0, false);
  CHECK(std::abs(alone - both) < 0.01 * both);
}

// A floor with a boss on its curved ridge: `wall` is the distance of a point
// from the boss's side, `on_top` whether it lies on the floor's top.
template <class Wall, class OnTop>
void check_two_arcs(const char* what, const TopoDS_Shape& floor, const TopoDS_Shape& boss, Wall&& wall,
                    OnTop&& on_top) {
  const TopoDS_Shape body = BRepAlgoAPI_Fuse(floor, boss).Shape();
  const auto foot = [&](Side side) {
    std::vector<TopoDS_Edge> found;
    for (const TopoDS_Edge& edge : port::edges_where(body, [&](const gp_Pnt& mid) {
           return std::abs(wall(mid)) < 1e-3 && (side == Side::both || on_top(mid) == (side == Side::top));
         })) {
      // (Not the boss's own edges: they rise above the floor or go below it.)
      TopoDS_Vertex first, last;
      TopExp::Vertices(edge, first, last);
      const double from = BRep_Tool::Pnt(first).Z(), to = BRep_Tool::Pnt(last).Z();
      if (std::min(from, to) > 0.5 && std::max(from, to) < 8.0) {
        found.push_back(edge);
      }
    }
    return found;
  };
  const double top  = added_along(body, foot(Side::top), 1.0, true);
  const double cone = added_along(body, foot(Side::cone), 1.0, true);
  const double both = added_along(body, foot(Side::both), 1.0, true);
  std::printf("%s: the arc on the top %.6f, on the cone %.6f, both at once %.6f added\n", what, top, cone, both);
  CHECK(top > 0.0 && cone > 0.0);
  CHECK(std::abs(top + cone - both) < 0.01 * both);
}

// The closing surface where it is no upright cylinder: a tapered boss, a
// domed one (no straight line on its wall), a flat wall across the rim, and
// a rim that is an ellipse (the top tilted by 3 degrees).
void test_other_walls_and_rims() {
  const gp_Dir       up(0.0, 0.0, 1.0);
  const TopoDS_Shape cone   = BRepPrimAPI_MakeCone(kOuter, kRim, (kOuter - kRim) * std::tan(6.0 * kDegree)).Shape();
  const auto         on_top = [](const gp_Pnt& p) { return std::hypot(p.X(), p.Y()) < kRim; };
  const gp_Ax2       at_rim(gp_Pnt(kRim, 0.0, 0.3), up);
  check_two_arcs("a tapered boss", cone, BRepPrimAPI_MakeCone(at_rim, 8.5, 6.0, 20.0).Shape(),
                 [](const gp_Pnt& p) { return std::hypot(p.X() - kRim, p.Y()) - 8.5 + (p.Z() - 0.3) * 0.125; }, on_top);
  check_two_arcs("a domed boss", cone, BRepPrimAPI_MakeSphere(gp_Pnt(kRim, 0.0, 4.0), 8.5).Shape(),
                 [](const gp_Pnt& p) { return p.Distance(gp_Pnt(kRim, 0.0, 4.0)) - 8.5; }, on_top);
  check_two_arcs("a flat wall", cone,
                 BRepPrimAPI_MakeBox(gp_Pnt(12.0, -7.0, 0.3), gp_Pnt(28.0, 7.0, 20.3)).Shape(),
                 [](const gp_Pnt& p) { return p.Y() - 7.0; }, on_top);

  const double tilt = std::tan(3.0 * kDegree);
  gp_Trsf      turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 5.0), gp_Dir(1.0, 0.0, 0.0)), 3.0 * kDegree);
  const TopoDS_Shape above = BRepBuilderAPI_Transform(
    BRepPrimAPI_MakeBox(gp_Pnt(-60.0, -60.0, 5.0), gp_Pnt(60.0, 60.0, 35.0)).Shape(), turn, true).Shape();
  const TopoDS_Shape high = BRepPrimAPI_MakeCone(kOuter, 4.0, 40.0 * std::tan(12.0 * kDegree)).Shape();
  check_two_arcs("an ellipse for a rim", BRepAlgoAPI_Cut(high, above).Shape(),
                 BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(20.5, 0.0, 0.3), up), kBoss, 20.0).Shape(),
                 [](const gp_Pnt& p) { return std::hypot(p.X() - 20.5, p.Y()) - kBoss; },
                 [tilt](const gp_Pnt& p) { return std::abs(p.Z() - 5.0 - p.Y() * tilt) < 1e-4; });
}

} // namespace

MITCAD_PORT_TEST("7102", test_one_arc_rounded_at_a_curved_ridge);
MITCAD_PORT_TEST("7102", test_foot_crossing_the_ridge_at_a_shallow_angle);
MITCAD_PORT_TEST("7102", test_sizes_at_a_curved_ridge);
MITCAD_PORT_TEST("7102", test_one_arc_chamfered_at_a_curved_ridge);
MITCAD_PORT_TEST("7102", test_other_walls_and_rims);
