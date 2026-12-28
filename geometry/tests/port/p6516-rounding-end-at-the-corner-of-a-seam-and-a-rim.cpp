// SPDX-License-Identifier: MIT
// Port patch 6516 (mitcad#6516): a rounding whose contact ends in the corner
// in which the seam of a face meets its rim, or a hair beside it, at either
// end of the edge.
//
// A half ball of 3, revolved from a quarter circle, is cut by a plane along
// its axis 0.3 from it, and the edge between the two is rounded. The seam is
// turned to where the contact on the ball meets the ball's bottom rim, and
// 0.001, 0.01 and 0.1 degrees (5e-5, 5e-4 and 5e-3) to both sides of it.
// At one end of the edge there was no rounding, at the other a body that was
// not valid, about twice the volume. The seam runs from there under the
// rounding; with the ball kept on the other side, up to a wall at 2, it runs
// into the part that stays, and is cut where the contact crosses it.
//
// The ball that rolls along the edge touches the half ball and the plane with
// its centre on a circle about the axis square to the plane: the rounded body
// is half of a body turned round that axis, so its volume is known, and does
// not depend on the seam.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kBall = 3.0;
constexpr double kWall = 0.3;

// The half ball, revolved up to its tip, its seam `degrees` from x > 0.
TopoDS_Shape half_ball(double degrees) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Circ circle(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), kBall);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(circle, 0.0, 0.5 * kPi).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(centre, gp_Pnt(kBall, 0.0, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, kBall), centre).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  const gp_Ax1 axis(centre, gp_Dir(0.0, 0.0, 1.0));
  gp_Trsf turn;
  turn.SetRotation(axis, degrees * kPi / 180.0);
  return BRepBuilderAPI_Transform(BRepPrimAPI_MakeRevol(half, axis).Shape(), turn).Shape();
}

// It from x = `first` on, 20 long.
TopoDS_Shape cut_half_ball(double degrees, double first) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(first, -5.0, -5.0), 20.0, 10.0, 10.0).Shape();
  return BRepAlgoAPI_Common(half_ball(degrees), box).Shape();
}

// It rounded with `radius` along its edge in the plane x = `wall`; its volume,
// -1 where there is no valid body.
double rounded_volume(const TopoDS_Shape& body, double wall, double radius) {
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [wall](const gp_Pnt& middle) {
    return std::abs(middle.X() - wall) < 1e-6 && std::abs(middle.Z()) > 0.5;
  });
  CHECK(edges.size() == 1U);
  if (edges.size() != 1U) {
    return -1.0;
  }
  const TopoDS_Shape result = port::rounded(body, {edges.front()}, radius);
  return port::valid(result) ? port::volume_of(result) : -1.0;
}

// Where the contact on the ball lies along x: the rolling ball's centre is at
// x = r - kWall, and the contact on the line from the ball's centre through it.
double contact_x(double r) { return (r - kWall) * kBall / (kBall - r); }

// The turn, in degrees, at which that contact meets the bottom rim.
double turn_at_the_rim(double r) { return std::acos(contact_x(r) / kBall) * 180.0 / kPi; }

// The rounded body's volume. Turned round the x axis: from the plane to the
// contact on the ball the rounding's circle, its centre `out` from the axis,
// then the ball.
double exact_volume(double r) {
  const double centre = r - kWall;
  const double out = std::sqrt((kBall - r) * (kBall - r) - centre * centre);
  const double contact = contact_x(r);
  // The integral of (out + sqrt(r^2 - s^2))^2 over s, the place along the
  // axis from the rounding's centre.
  const auto turned = [r, out](double s) {
    const double y = std::sqrt(std::max(0.0, r * r - s * s));
    const double angle = std::asin(std::clamp(s / r, -1.0, 1.0));
    return out * out * s + out * (s * y + r * r * angle) + r * r * s - s * s * s / 3.0;
  };
  const double rounding = turned(contact - centre) - turned(-r);
  const double rest = kBall * kBall * (kBall - contact) - (kBall * kBall * kBall - contact * contact * contact) / 3.0;
  return 0.5 * kPi * (rounding + rest);
}

// The seam `beside` degrees past the contact's end on the side y > 0 (side 1)
// or y < 0 (side -1).
void rounded_up_to_the_corner(int side, double radius, double beside) {
  // (A body of its own: a rounding may raise tolerances of its body.)
  const TopoDS_Shape body = cut_half_ball(side * (turn_at_the_rim(radius) + beside), -kWall);
  const double volume = rounded_volume(body, -kWall, radius);
  std::printf("radius %g, the seam %g degrees beside the contact's end at %s: volume %.7f, exact %.7f\n", radius,
              beside, side > 0 ? "y > 0" : "y < 0", volume, exact_volume(radius));
  CHECK(std::abs(volume - exact_volume(radius)) < 5e-5);
}

void rounded_beside_the_corner(int side) {
  for (const double radius : {0.98, 1.0, 1.01, 1.2}) {
    for (const double beside : {-0.1, -0.01, -0.001, 0.0, 0.001, 0.01, 0.1}) {
      rounded_up_to_the_corner(side, radius, beside);
    }
  }
}

void test_the_seam_where_the_contact_starts() { rounded_beside_the_corner(1); }

void test_the_seam_where_the_contact_ends() { rounded_beside_the_corner(-1); }

// Just inside and just outside the patch's limits (mitcad#7181), `place` mm
// along the rim: 1e-7, to which a contact's side of the seam is told; 4e-7,
// within which of the corner a crossing is the corner itself; and the
// classification's 1e-4, within which a contact counts as on the seam.
constexpr double kLimits[] = {0.9e-7, 1.1e-7, 3.9e-7, 4.1e-7, 0.95e-4, 1.05e-4};

double degrees_along_the_rim(double place) { return place / kBall * 180.0 / kPi; }

void test_the_seam_at_the_limits() {
  for (const int side : {1, -1}) {
    for (const double place : kLimits) {
      for (const double to : {-1.0, 1.0}) {
        rounded_up_to_the_corner(side, 1.2, to * degrees_along_the_rim(place));
      }
    }
  }
}

// A rounding hardly wider than the plane is from the axis: its contact runs
// nearly along the seam and stays within the classification's tolerance of it
// for long. The walk ended on the seam where the contact was clearly beside
// it, or went over it from there (at 1.5e-4 with 0.4).
void test_the_seam_nearly_along_the_contact() {
  for (const int side : {1, -1}) {
    for (const double place : {-1.5e-4, -9e-5, -1e-5, -1.5e-6, -5e-7, -3e-7, 5e-7, 9e-5}) {
      for (const double radius : {0.35, 0.4}) {
        rounded_up_to_the_corner(side, radius, degrees_along_the_rim(place));
      }
    }
  }
}

// The ball kept up to a wall at 2, its edge there rounded with 0.5: the
// contact lies at x = 1.5 / 2.5 of 3, and the seam runs from the corner into
// the part that stays. The volume is that with the seam away from the rounding.
void test_a_seam_that_stays() {
  constexpr double wall = 2.0;
  constexpr double radius = 0.5;
  const double away = rounded_volume(cut_half_ball(180.0, wall - 20.0), wall, radius);
  CHECK(away > 0.0);
  const double turn = std::acos((wall - radius) / (kBall - radius)) * 180.0 / kPi;
  std::vector<double> places{-0.01, -0.002, -0.001, -0.0001, -0.00005, 0.0, 0.001, 0.01};
  for (const double place : kLimits) {
    places.push_back(-degrees_along_the_rim(place));
    places.push_back(degrees_along_the_rim(place));
  }
  for (const int side : {1, -1}) {
    for (const double beside : places) {
      const double volume = rounded_volume(cut_half_ball(side * (turn + beside), wall - 20.0), wall, radius);
      std::printf("a seam that stays, %g degrees beside the contact's end at %s: volume %.7f, away %.7f\n", beside,
                  side > 0 ? "y > 0" : "y < 0", volume, away);
      CHECK(std::abs(volume - away) < 5e-5);
    }
  }
}

}  // namespace

MITCAD_PORT_TEST("6516", test_the_seam_where_the_contact_starts);
MITCAD_PORT_TEST("6516", test_the_seam_where_the_contact_ends);
MITCAD_PORT_TEST("6516", test_a_seam_that_stays);
MITCAD_PORT_TEST("6516", test_the_seam_at_the_limits);
MITCAD_PORT_TEST("6516", test_the_seam_nearly_along_the_contact);
