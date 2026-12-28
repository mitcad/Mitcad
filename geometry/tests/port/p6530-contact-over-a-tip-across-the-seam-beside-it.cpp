// SPDX-License-Identifier: MIT
// Port patch 6530 (mitcad#6530): a rounding whose contact line runs over a tip
// of a closed surface of revolution and crosses the seam a hair beside it.
//
// The egg-shaped body of port test 6497 (half an ellipse, 3 across and 2 high to
// either side, turned round its axis), cut by a plane that leans by 20 degrees,
// 0.3 beside the axis at the upper tip; the round edge between the two is rounded
// with the radius whose contact runs over that tip. The contact leaves the tip at
// 90 degrees and bends: with the seam a hair past that direction it crosses the
// seam beside the tip, at 90.01 degrees 0.012 along the edge from it. The piece
// between the two, within 0.00001 of the seam all along, was taken for a contact
// along the seam: bodies that were not valid. The body's upper half, a dome with
// one tip, had no rounding with the seam a hair past the contact's direction:
// a contact over its tip was held to cross the seam nowhere else.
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
// The ball touches the body at its tip: 0.3 cos 20 / (1 - sin 20 degrees).
constexpr double kOverTheTip = 0.4284444020;
// The walk's approximation, as in port test 6497.
constexpr double kNear = 5e-6;

enum class Body { Egg, Dome };

// The body with its seam turned by `degrees` (at 0 it lies at x > 0, on the
// side kept), from the plane x = -0.3 on, which leans by `kLean` degrees round
// its line at the upper tip's height.
TopoDS_Shape cut_body(Body kind, double degrees) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Elips ellipse(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 3.0, 2.0);
  const gp_Pnt tip(0.0, 0.0, 2.0);
  BRepBuilderAPI_MakeWire wire;
  if (kind == Body::Egg) {
    wire.Add(BRepBuilderAPI_MakeEdge(ellipse, -kPi / 2.0, kPi / 2.0).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(tip, gp_Pnt(0.0, 0.0, -2.0)).Edge());
  } else {
    wire.Add(BRepBuilderAPI_MakeEdge(ellipse, 0.0, kPi / 2.0).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(tip, centre).Edge());
    wire.Add(BRepBuilderAPI_MakeEdge(centre, gp_Pnt(3.0, 0.0, 0.0)).Edge());
  }
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  const gp_Ax1 axis(centre, gp_Dir(0.0, 0.0, 1.0));
  gp_Trsf turn;
  turn.SetRotation(axis, degrees * kPi / 180.0);
  const TopoDS_Shape whole = BRepPrimAPI_MakeRevol(half, axis).Shape();
  const TopoDS_Shape turned = BRepBuilderAPI_Transform(whole, turn, true).Shape();
  const gp_Pnt corner(-kWall, -5.0, -5.0);
  gp_Trsf leaning;
  leaning.SetRotation(gp_Ax1(gp_Pnt(-kWall, 0.0, 2.0), gp_Dir(0.0, 1.0, 0.0)), kLean * kPi / 180.0);
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(corner, 20.0, 10.0, 10.0).Shape();
  return BRepAlgoAPI_Common(turned, BRepBuilderAPI_Transform(box, leaning, true).Shape()).Shape();
}

// The volume of the body rounded along the edge between the plane and the round
// face, integrated to 1e-10 (port test 6344 says why); below zero where there is
// no body or it is not valid.
double rounded(Body kind, double degrees) {
  const TopoDS_Shape body = cut_body(kind, degrees);
  const double turn = kLean * kPi / 180.0;
  // (Not the dome's straight edge between the plane and its flat bottom.)
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [kind, turn](const gp_Pnt& middle) {
    return std::abs((middle.X() + kWall) * std::cos(turn) - (middle.Z() - 2.0) * std::sin(turn)) < 1e-6
           && (kind == Body::Egg || middle.Z() > 1e-3);
  });
  CHECK(!edges.empty());
  const TopoDS_Shape shape = port::rounded(body, {edges.front()}, kOverTheTip);
  if (!port::valid(shape)) {
    return -1.0;
  }
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

// Each place of the seam against the seam at 90 degrees, along the contact's
// direction at the tip.
void seam_at(Body kind, const std::vector<double>& places) {
  const double want = rounded(kind, 90.0);
  CHECK(want > 0.0);
  for (const double degrees : places) {
    const double got = rounded(kind, degrees);
    std::printf("the seam at %g degrees: volume %.7f, at 90 degrees %.7f\n", degrees, got, want);
    CHECK(std::abs(got - want) < kNear);
  }
}

void test_seam_a_hair_past_the_contact() { seam_at(Body::Egg, {90.001, 90.003, 90.005, 90.01, 90.02, 90.05}); }
void test_seam_a_hair_past_the_contact_on_the_other_side() { seam_at(Body::Egg, {-90.01, -90.05}); }
// Right before: the crossing farther from the seam, and none.
void test_seam_farther_past_or_before_the_contact() { seam_at(Body::Egg, {90.1, 89.99, -90.1, -89.99}); }
void test_a_dome_with_one_tip() { seam_at(Body::Dome, {90.001, 90.01, 90.05, 90.3, -90.01, -90.05, -90.5}); }

} // namespace

MITCAD_PORT_TEST("6530", test_seam_a_hair_past_the_contact);
MITCAD_PORT_TEST("6530", test_seam_a_hair_past_the_contact_on_the_other_side);
MITCAD_PORT_TEST("6530", test_seam_farther_past_or_before_the_contact);
MITCAD_PORT_TEST("6530", test_a_dome_with_one_tip);
