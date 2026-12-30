// SPDX-License-Identifier: MIT
// Port patch 7501 (mitcad#7501): a rounding whose contact line runs over one
// pole of a ball, or one tip of another closed surface of revolution, where the
// seam leaves it in the contact's direction and the part kept lies beside it.
//
// A ball cut by a leaning plane is rounded along the round edge between the two
// with the radius whose contact runs over a pole: at 90 and 270 degrees the seam
// leaves the pole along that contact. The seam, the contact and the pole's side
// of the face end in one corner there, and the seam came into the kept cap's
// outline: a body with a whole ball too much volume, valid with the seam at 90.
//
// With a radius nearly the ball's own the plane square to the edge holds two
// balls that touch both faces. A walk that began at the one on the axis's other
// side was twisted all along, and there was no rounding.
//
// With the seam at 0 degrees, on the side kept, the round edge crosses it close
// beside the tip and the walk starts, and so ends, just past the tip (mitcad#7562;
// patch 7502): the ball had no rounding and the other body was not valid.
//
// The rounded ball is one turned round the direction square to the plane, so its
// volume is known; no volume depends on where the seam lies.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <GProp_GProps.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kBall = 30.0;
// The ticket's own limit; the volumes lie within 1e-4 of the exact ones.
constexpr double kNear = 2e-3;

double radians(double degrees) { return degrees * kPi / 180.0; }

// `whole` with its seam turned by `degrees` (at 0 it lies at x > 0), from the
// plane on that lies `from` along the direction leaning by `lean` degrees from
// the axis towards x.
TopoDS_Shape cut(const TopoDS_Shape& whole, double degrees, double lean, double from) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(centre, gp_Dir(0.0, 0.0, 1.0)), radians(degrees));
  gp_Trsf leaning;
  leaning.SetRotation(gp_Ax1(centre, gp_Dir(0.0, 1.0, 0.0)), radians(lean - 90.0));
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(from, -90.0, -90.0), 180.0, 180.0, 180.0).Shape();
  return BRepAlgoAPI_Common(BRepBuilderAPI_Transform(whole, turn, true).Shape(),
                            BRepBuilderAPI_Transform(box, leaning, true).Shape())
      .Shape();
}

// The volume of the cut body rounded along the edge in its plane, integrated to
// 1e-10; below zero where there is no body or it is not valid.
double rounded(const TopoDS_Shape& body, double lean, double from, double radius) {
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [lean, from](const gp_Pnt& middle) {
    return std::abs(middle.X() * std::sin(radians(lean)) + middle.Z() * std::cos(radians(lean)) - from) < 1e-6;
  });
  CHECK(!edges.empty());
  if (edges.empty()) {
    return -1.0;
  }
  const TopoDS_Shape shape = port::rounded(body, {edges.front()}, radius);
  if (!port::valid(shape)) {
    return -1.0;
  }
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

// The volume of the ball cut `distance` behind its centre and rounded with
// `radius`: a piece of a ring from the plane to the contact, from there the ball.
double exact_volume(double distance, double radius) {
  const double centre = radius - distance;
  const double ring = std::sqrt((kBall - radius) * (kBall - radius) - centre * centre);
  const double contact = centre * kBall / (kBall - radius);
  const auto part = [&](double s) {
    const double y = std::sqrt(std::max(radius * radius - s * s, 0.0));
    const double turn = std::asin(std::max(-1.0, std::min(1.0, s / radius)));
    return ring * ring * s + ring * (s * y + radius * radius * turn) + radius * radius * s - s * s * s / 3.0;
  };
  const double rest = kBall * kBall * (kBall - contact) - (kBall * kBall * kBall - contact * contact * contact) / 3.0;
  return kPi * (part(contact - centre) - part(-radius) + rest);
}

// The ball cut `distance` behind its centre, square to a direction leaning by
// `lean`, and rounded with the radius whose contact runs over a pole.
void ball(double distance, double lean, const std::vector<double>& places) {
  const double c = std::cos(radians(lean));
  const double radius = (distance + kBall * c) / (1.0 + c);
  const double want = exact_volume(distance, radius);
  const TopoDS_Shape whole = BRepPrimAPI_MakeSphere(kBall).Shape();
  for (const double degrees : places) {
    const double got = rounded(cut(whole, degrees, lean, -distance), lean, -distance, radius);
    std::printf("cut at %g leaning %g, the seam at %g degrees: volume %.6f, exact %.6f\n", distance, lean, degrees, got,
                want);
    CHECK(std::abs(got - want) < kNear);
  }
}

void test_seam_along_the_contact() { ball(20.0, 60.0, {90.0, 270.0}); }
// Just off the contact's direction, on either side of it, and on the part cut
// away: right before.
void test_seam_beside_the_contact() { ball(20.0, 60.0, {89.9, 90.1, 180.0}); }
// The part kept is the one the seam lies in: right before.
void test_seam_in_the_part_kept() { ball(20.0, 120.0, {90.0, 270.0}); }

// The start on the axis's other side: at 8.2 degrees the first place tried gave
// the right ball, at 8.3 and 8.5 the other one.
void test_start_on_the_edges_own_side() {
  ball(29.7, 8.2, {180.0});
  ball(29.7, 8.3, {180.0});
  ball(29.7, 8.5, {90.0, 180.0});
  ball(20.0, 30.0, {90.0});
}

// The walk starts 0.18 past the pole (mitcad#7562). With the plane at 20: right
// before.
void test_start_beside_the_pole() {
  ball(25.0, 30.0, {0.0});
  ball(20.0, 30.0, {0.0});
}

// Half an ellipse, 3 across and 2 high to either side, turned round its axis:
// its upper tip cut off and rounded with 0.3, against the seam on the side cut
// away. The ball that touches the tip touches the plane too. At 0 degrees the walk
// starts beside the tip, as on the ball (mitcad#7562).
void test_the_tip_of_an_egg() {
  constexpr double kLean = 50.0;
  constexpr double kRadius = 0.3;
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Elips ellipse(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 3.0, 2.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(ellipse, -kPi / 2.0, kPi / 2.0).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 2.0), gp_Pnt(0.0, 0.0, -2.0)).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  const TopoDS_Shape whole = BRepPrimAPI_MakeRevol(half, gp_Ax1(centre, gp_Dir(0.0, 0.0, 1.0))).Shape();
  const double from = std::cos(radians(kLean)) * (2.0 - kRadius) - kRadius;
  const double want = rounded(cut(whole, 180.0, kLean, from), kLean, from, kRadius);
  CHECK(want > 0.0);
  for (const double degrees : {0.0, 90.0, 270.0}) {
    const double got = rounded(cut(whole, degrees, kLean, from), kLean, from, kRadius);
    std::printf("egg, the seam at %g degrees: volume %.7f, at 180 degrees %.7f\n", degrees, got, want);
    CHECK(std::abs(got - want) < 1e-5);
  }
}

} // namespace

MITCAD_PORT_TEST("7501", test_seam_along_the_contact);
MITCAD_PORT_TEST("7501", test_seam_beside_the_contact);
MITCAD_PORT_TEST("7501", test_seam_in_the_part_kept);
MITCAD_PORT_TEST("7501", test_start_on_the_edges_own_side);
MITCAD_PORT_TEST("7501", test_start_beside_the_pole);
MITCAD_PORT_TEST("7501", test_the_tip_of_an_egg);
