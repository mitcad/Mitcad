// SPDX-License-Identifier: MIT
// Port patch 6310 (mitcad#6310): a rounding whose contact line runs over both
// poles of a whole ball.
//
// A ball of 3 is cut by a plane along its axis 0.3 from it, and the round edge
// between the two is rounded. With 0.3 the rolling ball touches the ball on the
// circle through both its poles, with 0.31 on a circle close beside
// them. With 0.3 there was no rounding wherever the seam lay, and with 0.31 and
// the seam on the kept side the body was not valid (its volume -48.4).
//
// The rounded body is one turned round the axis square to the plane, so its
// volume is known; it does not depend on where the seam lies.
//
// So is a ball of 5 cut 0.8 from its axis (mitcad#7428), and one of 30 cut by a plane
// that leans, its contact over one pole only and near the point of the ball that the
// walk's coordinates are seen from.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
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
// A ball cut by a plane `wall` from its centre, square to a direction that leans by
// `lean` degrees from the poles' axis towards x > 0; the centre's side is kept.
struct Cut {
  double ball;
  double wall;
  double lean;
};
constexpr Cut kSmall = {3.0, 0.3, 90.0};
constexpr Cut kLarge = {5.0, 0.8, 90.0};
// The walk's approximation: the volumes lie within 1e-5 of the exact ones; one
// radius from the next moves them by 2e-4 and more.
constexpr double kNear = 3e-5;
constexpr double kNearLarge = 1e-4;

// The part kept, the ball's seam turned by `degrees` (at 0 it lies at x > 0).
TopoDS_Shape cut_ball(const Cut& cut, double degrees) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(centre, gp_Dir(0.0, 0.0, 1.0)), degrees * kPi / 180.0);
  const TopoDS_Shape turned = BRepBuilderAPI_Transform(BRepPrimAPI_MakeSphere(cut.ball).Shape(), turn, true).Shape();
  const double wide = 2.0 * cut.ball;
  const gp_Pnt corner(-cut.wall, -wide, -wide);
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(corner, 2.0 * wide, 2.0 * wide, 2.0 * wide).Shape();
  gp_Trsf leaning;
  leaning.SetRotation(gp_Ax1(centre, gp_Dir(0.0, 1.0, 0.0)), (cut.lean - 90.0) * kPi / 180.0);
  return BRepAlgoAPI_Common(turned, BRepBuilderAPI_Transform(box, leaning, true).Shape()).Shape();
}

// The edge between the plane and the ball: one, or with the seam on the side
// cut away two that go on into one another.
std::vector<TopoDS_Edge> round_edge(const TopoDS_Shape& body, const Cut& cut) {
  const double lean = cut.lean * kPi / 180.0;
  return port::edges_where(body, [&cut, lean](const gp_Pnt& middle) {
    return std::abs(middle.X() * std::sin(lean) + middle.Z() * std::cos(lean) + cut.wall) < 1e-6;
  });
}

// The volume of the ball rounded with `radius`: from the plane to the contact a
// piece of a ring, from there on the ball.
double exact_volume(const Cut& cut, double radius) {
  const double centre = radius - cut.wall;
  const double ring = std::sqrt((cut.ball - radius) * (cut.ball - radius) - centre * centre);
  const double contact = centre * cut.ball / (cut.ball - radius);
  const auto part = [&](double s) {
    const double y = std::sqrt(std::max(radius * radius - s * s, 0.0));
    const double turn = std::asin(std::max(-1.0, std::min(1.0, s / radius)));
    return ring * ring * s + ring * (s * y + radius * radius * turn) + radius * radius * s - s * s * s / 3.0;
  };
  const double cubes = cut.ball * cut.ball * cut.ball - contact * contact * contact;
  const double rest = cut.ball * cut.ball * (cut.ball - contact) - cubes / 3.0;
  return kPi * (part(contact - centre) - part(-radius) + rest);
}

void rounded_with(const Cut& cut, double radius, std::initializer_list<double> seams, double most) {
  const double want = exact_volume(cut, radius);
  for (const double degrees : seams) {
    const TopoDS_Shape body = cut_ball(cut, degrees);
    const std::vector<TopoDS_Edge> edges = round_edge(body, cut);
    CHECK(!edges.empty());
    const TopoDS_Shape rounded = port::rounded(body, {edges.front()}, radius);
    const bool is_valid = port::valid(rounded);
    const double got = is_valid ? port::volume_of(rounded) : -1.0;
    std::printf("a ball of %g cut at %g leaning %g, radius %.6g, the seam at %g degrees: volume %.7f, exact %.7f\n",
                cut.ball, cut.wall, cut.lean, radius, degrees, got, want);
    CHECK(is_valid);
    CHECK(std::abs(got - want) < most);
    for (TopExp_Explorer face(rounded, TopAbs_FACE); is_valid && face.More(); face.Next()) {
      CHECK(port::area_of(face.Current()) > 1e-3);
    }
  }
}

void small_ball(double radius) { rounded_with(kSmall, radius, {0.0, 90.0, 180.0, 270.0}, kNear); }

void test_over_both_poles_030() { small_ball(0.3); }
void test_beside_both_poles_031() { small_ball(0.31); }

// Within a ten thousandth of the poles, on either side of them.
void test_close_to_both_poles() {
  small_ball(0.2999);
  small_ball(0.3001);
}

// Another ball, cut at another part of its radius.
void test_a_larger_ball() {
  for (const double radius : {0.79, 0.8, 0.81}) {
    rounded_with(kLarge, radius, {0.0, 90.0}, kNearLarge);
  }
}

// The contact is a circle round the direction the plane is square to, as far from it
// as that leans from the poles' axis: it runs over one pole. The walk's coordinates
// are seen from the ball's point in that direction, and are right as near to it as 3
// degrees: 60 and 8.2 degrees. (No rounding is had nearer, of a ball cut nearer still
// to its far side.)
void over_one_pole(const Cut& cut, std::initializer_list<double> seams) {
  const double up = std::cos(cut.lean * kPi / 180.0);
  rounded_with(cut, (cut.wall + cut.ball * up) / (1.0 + up), seams, 2e-3);
}

void test_near_the_far_point() {
  over_one_pole({30.0, 20.0, 60.0}, {0.0, 180.0});
  // With the seam at 180 degrees there is a rounding at 8.2 but none from 8.5 to 12,
  // with these coordinates or the ones before them: nothing to hold on to.
  over_one_pole({30.0, 29.7, 8.2}, {0.0});
}

} // namespace

MITCAD_PORT_TEST("6310", test_over_both_poles_030);
MITCAD_PORT_TEST("6310", test_beside_both_poles_031);
MITCAD_PORT_TEST("6310", test_close_to_both_poles);
MITCAD_PORT_TEST("6310", test_a_larger_ball);
MITCAD_PORT_TEST("6310", test_near_the_far_point);
