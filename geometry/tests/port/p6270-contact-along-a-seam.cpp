// SPDX-License-Identifier: MIT
// Port patch 6270 (mitcad#6270): a rounding whose contact line lies along the
// seam of a revolved face.
//
// A dome (an ellipse, 3 across and 2 high, turned round its axis), a ball of 3
// between 60 degrees south and north and a cylinder of 3 are cut by a plane
// along their axis 0.3 from it, and an edge between the two is rounded with
// 0.3: the ball touches the revolved face where the plane through the axis
// meets it, a quarter turn from the cut's middle. With the body turned by 90
// or 270 degrees before the cut its seam lies there. The dome's seam bounds its
// face at two places, and the contact has to be given at the one that bounds
// the side kept: the dome had no rounding. The ball's face is cut in two at its
// seam, and no walk started on a contact that lies all along the edge between
// the two: its body was not valid (61.908 instead of 62.954).
//
// The ball with a step is cut above its plane at -1 only: its face goes round
// below the step and keeps the seam as its own, without reaching a tip.
//
// The volume does not depend on where the seam lies, so each is compared with
// the same body's whose seam lies elsewhere.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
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

constexpr double kHalfPi = 3.14159265358979323846 / 2.0;
constexpr double kWall = 0.3;

enum class Kind { DomeTipLast, DomeTipFirst, Ball, BallWithStep, Cylinder };

const gp_Ax1 kAxis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));

// The dome, its tip on the last or on the first side of its surface; its seam
// lies at x > 0, as the ball's and the cylinder's do.
TopoDS_Shape dome(bool tip_last) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Pnt rim(3.0, 0.0, 0.0);
  const gp_Pnt tip(0.0, 0.0, tip_last ? 2.0 : -2.0);
  const gp_Elips ellipse(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 3.0, 2.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(ellipse, tip_last ? 0.0 : -kHalfPi, tip_last ? kHalfPi : 0.0).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(centre, rim).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(tip, centre).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  return BRepPrimAPI_MakeRevol(half, kAxis).Shape();
}

TopoDS_Shape whole(Kind kind) {
  switch (kind) {
    case Kind::DomeTipLast:
      return dome(true);
    case Kind::DomeTipFirst:
      return dome(false);
    case Kind::Ball:
    case Kind::BallWithStep:
      return BRepPrimAPI_MakeSphere(3.0, -kHalfPi * 2.0 / 3.0, kHalfPi * 2.0 / 3.0).Shape();
    case Kind::Cylinder:
      break;
  }
  return BRepPrimAPI_MakeCylinder(3.0, 4.0).Shape();
}

// The body with its seam turned by `degrees`, from the plane x = -0.3 on.
TopoDS_Shape cut_body(Kind kind, double degrees) {
  gp_Trsf turn;
  turn.SetRotation(kAxis, degrees * kHalfPi / 90.0);
  const TopoDS_Shape turned = BRepBuilderAPI_Transform(whole(kind), turn, true).Shape();
  if (kind == Kind::BallWithStep) {
    const gp_Pnt step(-20.0, -5.0, -1.0);
    return BRepAlgoAPI_Cut(turned, BRepPrimAPI_MakeBox(step, 20.0 - kWall, 10.0, 10.0).Shape()).Shape();
  }
  const gp_Pnt corner(-kWall, -5.0, -5.0);
  return BRepAlgoAPI_Common(turned, BRepPrimAPI_MakeBox(corner, 20.0, 10.0, 10.0).Shape()).Shape();
}

// A dome has one edge between the plane and the revolved face, over both sides
// of the axis; the others have one on either side.
bool has_one_edge(Kind kind) { return kind == Kind::DomeTipLast || kind == Kind::DomeTipFirst; }

// The edges between the plane x = -0.3 and the revolved face, on the side of
// `y` where there is one on either side. The dome's edge is a fitted curve, its
// middle a little off y = 0 to one side or the other: it is taken for both.
std::vector<TopoDS_Edge> edges_at(Kind kind, const TopoDS_Shape& body, double y) {
  std::vector<TopoDS_Edge> found;
  for (const TopoDS_Edge& edge : port::edges_where(body, [](const gp_Pnt&) { return true; })) {
    double from = 0.0;
    double to = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, from, to);
    const gp_Pnt a = curve->Value(from);
    const gp_Pnt b = curve->Value(to);
    const gp_Pnt middle = curve->Value(0.5 * (from + to));
    const bool in_plane =
        std::abs(a.X() + kWall) < 1e-4 && std::abs(b.X() + kWall) < 1e-4 && std::abs(middle.X() + kWall) < 1e-4;
    const bool flat = std::abs(a.Z() - b.Z()) < 1e-6 && std::abs(a.Z() - middle.Z()) < 1e-6;
    if (in_plane && !flat && (has_one_edge(kind) || middle.Y() * y > 0.0)) {
      found.push_back(edge);
    }
  }
  return found;
}

// The volume, integrated to 1e-10 as in the OCCT lab: with port::volume_of's
// 1e-9 a dome's may come out 3e-6 from that of its mirror image, more than the
// 2e-6 it is compared within.
double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

// The volume of the body with the edge on the side of `y` rounded with `radius`;
// below zero where there is no valid body, or it has a face without area.
double rounded_volume(Kind kind, double degrees, double y, double radius) {
  const TopoDS_Shape body = cut_body(kind, degrees);
  const std::vector<TopoDS_Edge> edges = edges_at(kind, body, y);
  CHECK(edges.size() == 1);
  const TopoDS_Shape rounded = port::rounded(body, edges, radius);
  if (!port::valid(rounded)) {
    return -1.0;
  }
  for (TopExp_Explorer face(rounded, TopAbs_FACE); face.More(); face.Next()) {
    if (port::area_of(face.Current()) < 1e-3) {
      return -2.0;
    }
  }
  return volume_of(rounded);
}

// The seam at 90 and 270 degrees, the edge on either side of the axis (the
// dome has one over both): at 90 and y > 0 the contact bounds the last turns
// kept, at 270 and y < 0 the first ones.
void same_as_elsewhere(const char* what, Kind kind, double radius = kWall) {
  const double want = rounded_volume(kind, 0.0, 1.0, radius);
  CHECK(want > 0.0);
  for (const double degrees : {90.0, 270.0}) {
    for (const double y : {1.0, -1.0}) {
      if (has_one_edge(kind) && y < 0.0) {
        continue;
      }
      const double got = rounded_volume(kind, degrees, y, radius);
      std::printf("%s, radius %.7f, the seam at %g degrees, the edge at y %g: volume %.7f, elsewhere %.7f\n", what,
                  radius, degrees, y, got, want);
      CHECK(std::abs(got - want) < 2e-6);
    }
  }
}

void test_the_dome_the_tip_last() { same_as_elsewhere("the dome, the tip last", Kind::DomeTipLast); }
void test_the_dome_the_tip_first() { same_as_elsewhere("the dome, the tip first", Kind::DomeTipFirst); }
void test_the_ball() { same_as_elsewhere("the ball", Kind::Ball); }
void test_the_ball_with_a_step() { same_as_elsewhere("the ball with a step", Kind::BallWithStep); }

// The contact within a hair of the seam, on either side of it, lies along it too.
void test_a_hair_beside() {
  for (const double radius : {kWall - 1e-6, kWall + 1e-7, kWall + 1e-6}) {
    same_as_elsewhere("the ball", Kind::Ball, radius);
    same_as_elsewhere("the dome, the tip last", Kind::DomeTipLast, radius);
    same_as_elsewhere("the dome, the tip first", Kind::DomeTipFirst, radius);
  }
}

void test_the_cylinder() { same_as_elsewhere("the cylinder", Kind::Cylinder); }

} // namespace

MITCAD_PORT_TEST("6270", test_the_dome_the_tip_last);
MITCAD_PORT_TEST("6270", test_the_dome_the_tip_first);
MITCAD_PORT_TEST("6270", test_the_ball);
MITCAD_PORT_TEST("6270", test_the_cylinder);
MITCAD_PORT_TEST("6270", test_the_ball_with_a_step);
MITCAD_PORT_TEST("6270", test_a_hair_beside);
