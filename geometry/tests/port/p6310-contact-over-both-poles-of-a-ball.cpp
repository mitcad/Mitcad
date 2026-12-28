// SPDX-License-Identifier: MIT
// Port patch 6310 (mitcad#6310): a rounding whose contact line runs over both
// poles of a whole ball.
//
// A ball of 3 is cut by a plane along its axis 0.3 from it, and the round edge
// between the two is rounded. With 0.3 the rolling ball touches the ball on the
// circle through both its poles, with 0.29 and 0.31 on a circle close beside
// them. With 0.3 there was no rounding wherever the seam lay, and with 0.31 and
// the seam on the kept side the body was not valid (its volume -48.4).
//
// The rounded body is one turned round the axis square to the plane, so its
// volume is known; it does not depend on where the seam lies.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kBall = 3.0;
constexpr double kWall = 0.3;
// The walk's approximation: the volumes lie within 1e-5 of the exact ones; one
// radius from the next moves them by 2e-4 and more.
constexpr double kNear = 3e-5;

// The ball with its seam turned by `degrees` (at 0 it lies at x > 0, on the
// side kept), from the plane x = -0.3 on.
TopoDS_Shape cut_ball(double degrees) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), degrees * kPi / 180.0);
  const TopoDS_Shape turned = BRepBuilderAPI_Transform(BRepPrimAPI_MakeSphere(kBall).Shape(), turn, true).Shape();
  const gp_Pnt corner(-kWall, -5.0, -5.0);
  return BRepAlgoAPI_Common(turned, BRepPrimAPI_MakeBox(corner, 20.0, 10.0, 10.0).Shape()).Shape();
}

// The edge between the plane and the ball: one, or with the seam on the side
// cut away two that go on into one another.
std::vector<TopoDS_Edge> round_edge(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& middle) { return std::abs(middle.X() + kWall) < 1e-6; });
}

// The volume of the ball rounded with `radius`: from the plane to the contact a
// piece of a ring, from there on the ball.
double exact_volume(double radius) {
  const double centre = radius - kWall;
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

void rounded_with(double radius) {
  const double want = exact_volume(radius);
  for (const double degrees : {0.0, 90.0, 180.0, 270.0}) {
    const TopoDS_Shape body = cut_ball(degrees);
    const std::vector<TopoDS_Edge> edges = round_edge(body);
    CHECK(!edges.empty());
    const TopoDS_Shape rounded = port::rounded(body, {edges.front()}, radius);
    const bool is_valid = port::valid(rounded);
    const double got = is_valid ? port::volume_of(rounded) : -1.0;
    std::printf("radius %.4f, the seam at %g degrees: volume %.7f, exact %.7f\n", radius, degrees, got, want);
    CHECK(is_valid);
    CHECK(std::abs(got - want) < kNear);
    for (TopExp_Explorer face(rounded, TopAbs_FACE); is_valid && face.More(); face.Next()) {
      CHECK(port::area_of(face.Current()) > 1e-3);
    }
  }
}

void test_beside_both_poles_029() { rounded_with(0.29); }
void test_over_both_poles_030() { rounded_with(0.3); }
void test_beside_both_poles_031() { rounded_with(0.31); }

// Within a ten thousandth of the poles, on either side of them.
void test_close_to_both_poles() {
  rounded_with(0.2999);
  rounded_with(0.3001);
}

} // namespace

MITCAD_PORT_TEST("6310", test_beside_both_poles_029);
MITCAD_PORT_TEST("6310", test_over_both_poles_030);
MITCAD_PORT_TEST("6310", test_beside_both_poles_031);
MITCAD_PORT_TEST("6310", test_close_to_both_poles);
