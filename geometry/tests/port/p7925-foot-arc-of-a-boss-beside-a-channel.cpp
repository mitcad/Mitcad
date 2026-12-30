// SPDX-License-Identifier: MIT
// Port patch 7925: the foot arc of a boss beside a channel (mitcad#7925).
//
// A boss, 20 high, and a web 12 high from it to x = 40 (y from -9 to 9),
// joined, then a channel 10 wide and 9 deep cut along the web up to the boss;
// faces and edges merged after each boolean, the cutting body's too. The boss
// stands on the web's top in two arcs, one on each side of the channel. Each is
// rounded alone with 1.5.
//
// On a conical boss (radius 12 at its foot, 8 at its top) that rounding did not
// end, wherever the boss's seam lies. On a round boss (radius 10) it was refused
// where the seam ends at the arc's end at the channel, at 30 degrees, and the
// mirrored arc's, with the seam at -30 degrees, was not valid.
//
// The wanted volumes are the body's and what the rounding adds: its section in
// a plane through the boss's axis is the same all along the arc, so the sum over
// that section of the radius times the angle between y = 5 and y = 9 there:
// 2.763284 mm3 on the round boss and 1.850974 on the conical one.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GeomAPI_ExtremaCurveCurve.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Curve.hxx>
#include <Geom_Hyperbola.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi      = 3.14159265358979323846;
constexpr double kTop     = 12.0; // the web's top
constexpr double kChannel = 5.0;  // half the channel's width
constexpr double kRadius  = 1.5;

TopoDS_Shape merged(BRepAlgoAPI_BooleanOperation& operation) {
  if (!operation.IsDone() || operation.HasErrors()) {
    return TopoDS_Shape();
  }
  operation.SimplifyResult(true, true);
  return operation.Shape();
}

// The boss about the z axis, its seam at `degrees`.
TopoDS_Shape boss(bool conical, double degrees) {
  const double turn = degrees * kPi / 180.0;
  const gp_Ax2 axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(std::cos(turn), std::sin(turn), 0));
  if (conical) {
    return BRepPrimAPI_MakeCone(axes, 12.0, 8.0, 20.0).Shape();
  }
  return BRepPrimAPI_MakeCylinder(axes, 10.0, 20.0).Shape();
}

TopoDS_Shape boss_with_channelled_web(bool conical, double degrees) {
  const TopoDS_Shape box =
    BRepPrimAPI_MakeBox(gp_Pnt(5, -kChannel, 3), gp_Pnt(50, kChannel, kTop)).Shape();
  BRepAlgoAPI_Cut    end(box, boss(conical, 0.0));
  const TopoDS_Shape channel = merged(end);
  const TopoDS_Shape web     = BRepPrimAPI_MakeBox(gp_Pnt(0, -9, 0), gp_Pnt(40, 9, kTop)).Shape();
  BRepAlgoAPI_Fuse   join(web, boss(conical, degrees));
  const TopoDS_Shape whole = merged(join);
  if (channel.IsNull() || whole.IsNull()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut cut(whole, channel);
  return merged(cut);
}

void check_arcs(bool conical, double degrees, double wanted) {
  std::printf("%s boss, its seam at %.0f degrees\n", conical ? "conical" : "round", degrees);
  const TopoDS_Shape body = boss_with_channelled_web(conical, degrees);
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  CHECK(port::valid(body));
  const double before = port::volume_of(body);
  for (const double side : {1.0, -1.0}) {
    const auto arc = port::edges_where(body, [side](const gp_Pnt& p) {
      return std::abs(p.Z() - kTop) < 1e-6 && p.X() > 0.0 && p.X() < 9.0 && side * p.Y() > 5.5
             && side * p.Y() < 8.9;
    });
    // (Two edges where the seam cuts it in two.)
    CHECK(arc.size() == 1 || arc.size() == 2);
    if (arc.empty()) {
      continue;
    }
    const TopoDS_Shape result = port::rounded(body, arc, kRadius);
    const double       volume = result.IsNull() ? 0.0 : port::volume_of(result);
    std::printf("the arc at y %s 0: volume %.6f, wanted %.4f\n", side > 0.0 ? ">" : "<", volume, wanted);
    CHECK(!result.IsNull());
    if (!result.IsNull()) {
      CHECK(port::valid(result));
      CHECK(port::count_of(result, TopAbs_SOLID) == 1);
      CHECK(std::abs(volume - wanted) <= 1e-3);
    }
  }
  // The input as it was.
  CHECK(std::abs(port::volume_of(body) - before) <= 1e-9 * before);
}

// The seam at each arc's end at the channel (30, -30), 2 degrees past it (28, -28),
// inside an arc (45, -45), and opposite the web, where the round boss was right.
void test_foot_arcs_of_a_round_boss_beside_a_channel() {
  for (const double degrees : {30.0, -30.0, 28.0, -28.0, 45.0, -45.0, 180.0}) {
    check_arcs(false, degrees, 10372.4144);
  }
}

void test_foot_arcs_of_a_conical_boss_beside_a_channel() {
  for (const double degrees : {0.0, 90.0, 45.0}) {
    check_arcs(true, degrees, 10296.2269);
  }
}

// What the conical boss's rounding did not come back from, alone: the extrema of
// a circle (radius 10) and an unbounded hyperbola (4, 3) over a given range. They
// cross where 16 cosh(t)^2 + 9 sinh(t)^2 = 100.
void test_extrema_of_an_unbounded_hyperbola_over_a_range() {
  const gp_Ax2                  axes(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0));
  const occ::handle<Geom_Curve> circle    = new Geom_Circle(axes, 10.0);
  const occ::handle<Geom_Curve> hyperbola = new Geom_Hyperbola(axes, 4.0, 3.0);
  const double                  wanted    = std::acosh(std::sqrt(109.0 / 25.0));
  for (const bool swapped : {false, true}) {
    GeomAPI_ExtremaCurveCurve extrema;
    if (swapped) {
      extrema.Init(hyperbola, circle, 0.5, 3.0, 0.0, 2.0 * kPi);
    } else {
      extrema.Init(circle, hyperbola, 0.0, 2.0 * kPi, 0.5, 3.0);
    }
    CHECK(extrema.NbExtrema() > 0);
    if (extrema.NbExtrema() == 0) {
      continue;
    }
    double first = 0.0, second = 0.0;
    extrema.LowerDistanceParameters(first, second);
    std::printf("the crossing at %.9f, wanted %.9f\n", swapped ? first : second, wanted);
    CHECK(extrema.LowerDistance() <= 1e-6);
    CHECK(std::abs((swapped ? first : second) - wanted) <= 1e-6);
  }
}

} // namespace

MITCAD_PORT_TEST("7925", test_foot_arcs_of_a_round_boss_beside_a_channel);
MITCAD_PORT_TEST("7925", test_foot_arcs_of_a_conical_boss_beside_a_channel);
MITCAD_PORT_TEST("7925", test_extrema_of_an_unbounded_hyperbola_over_a_range);
