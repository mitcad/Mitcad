// SPDX-License-Identifier: MIT
// Port patch 6986 (mitcad#6986): a rounding of a dome whose contact line crosses
// the dome's seam well beside the tip and then runs over the tip.
//
// The dome of port test 6530 (a quarter of an ellipse, 3 across and 2 high,
// turned round its axis), cut by a plane that leans by 20 degrees, 0.3 beside the
// axis at the tip; the round edge between the two is rounded with the radius
// whose contact runs over the tip. The contact leaves the tip at 90 degrees and
// bends: with the seam past that direction it crosses the seam 0.2 (at 90.5
// degrees) to 1.9 (at 95) from the axis. The walk stopped there, and the piece
// from the seam on could not be walked over the tip: no rounding with the seam at
// 90.5 to 92 degrees, a body that was not valid with it at 95. Rounded with a
// little less, the contact passes 0.0001 beside the tip and crosses the seam
// twice, there and farther out.
//
// The volume a rounding leaves does not depend on where the seam lies.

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
constexpr double kWall = 0.3;
constexpr double kLean = 20.0;
// The ball touches the dome at its tip: 0.3 cos 20 / (1 - sin 20 degrees).
constexpr double kOverTheTip = 0.4284444020;
// The walk's approximation, as in port test 6530.
constexpr double kNear = 5e-6;

// The dome with its seam turned by `degrees` (at 0 it lies at x > 0, on the side
// kept), from the plane x = -0.3 on, which leans by `kLean` degrees round its line
// at the tip's height.
TopoDS_Shape cut_dome(double degrees) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Pnt tip(0.0, 0.0, 2.0);
  const gp_Elips ellipse(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 3.0, 2.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(ellipse, 0.0, kPi / 2.0).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(tip, centre).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(centre, gp_Pnt(3.0, 0.0, 0.0)).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  const gp_Ax1 axis(centre, gp_Dir(0.0, 0.0, 1.0));
  gp_Trsf turn;
  turn.SetRotation(axis, degrees * kPi / 180.0);
  const TopoDS_Shape whole = BRepPrimAPI_MakeRevol(half, axis).Shape();
  const TopoDS_Shape turned = BRepBuilderAPI_Transform(whole, turn, true).Shape();
  gp_Trsf leaning;
  leaning.SetRotation(gp_Ax1(gp_Pnt(-kWall, 0.0, 2.0), gp_Dir(0.0, 1.0, 0.0)), kLean * kPi / 180.0);
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-kWall, -5.0, -5.0), 20.0, 10.0, 10.0).Shape();
  return BRepAlgoAPI_Common(turned, BRepBuilderAPI_Transform(box, leaning, true).Shape()).Shape();
}

// The volume of the dome rounded along the edge between the plane and the round
// face, integrated to 1e-10 (port test 6344 says why); below zero where there is
// no body or it is not valid.
double rounded(double degrees, double radius) {
  const TopoDS_Shape body = cut_dome(degrees);
  const double turn = kLean * kPi / 180.0;
  // (Not the straight edge between the plane and the flat bottom.)
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [turn](const gp_Pnt& middle) {
    return std::abs((middle.X() + kWall) * std::cos(turn) - (middle.Z() - 2.0) * std::sin(turn)) < 1e-6
           && middle.Z() > 1e-3;
  });
  CHECK(!edges.empty());
  const TopoDS_Shape shape = port::rounded(body, {edges.front()}, radius);
  if (!port::valid(shape)) {
    return -1.0;
  }
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

// Each place of the seam against the seam at 90 degrees, along the contact's
// direction at the tip.
void seam_at(const std::vector<double>& places, double radius = kOverTheTip) {
  const double want = rounded(90.0, radius);
  CHECK(want > 0.0);
  for (const double degrees : places) {
    const double got = rounded(degrees, radius);
    std::printf("the seam at %g degrees: volume %.7f, at 90 degrees %.7f\n", degrees, got, want);
    CHECK(std::abs(got - want) < kNear);
  }
}

// The walk stops on the seam before it gets to the tip.
void test_seam_crossed_before_the_tip() { seam_at({90.5, 91.0, 92.0, 95.0}); }
// On the other side it gets to the tip first: right before.
void test_seam_crossed_after_the_tip() { seam_at({-95.0}); }
void test_seam_crossed_twice_beside_the_tip() { seam_at({98.0}, 0.4283); }

} // namespace

MITCAD_PORT_TEST("6986", test_seam_crossed_before_the_tip);
MITCAD_PORT_TEST("6986", test_seam_crossed_after_the_tip);
MITCAD_PORT_TEST("6986", test_seam_crossed_twice_beside_the_tip);
