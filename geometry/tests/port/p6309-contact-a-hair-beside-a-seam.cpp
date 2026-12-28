// SPDX-License-Identifier: MIT
// Port patch 6309 (mitcad#6309): a rounding whose contact line runs a hair
// beside the seam of a revolved face, near it but not along it.
//
// A dome (an ellipse, 3 across and 2 high, turned round its axis) and a ball
// of 3 between 60 degrees south and north, bodies of port test 6270, are cut
// by a plane along their axis 0.3 from it, and an edge between the two is
// rounded. With the body's seam turned by 90 or 270 degrees the contact of a
// rounding of 0.3 lies along the seam, and that of a radius 1e-5 to 1e-4 from
// it as far beside the seam. The walk took the contact's end there for the
// seam's vertex while the contact did not lie along
// the seam: no rounding, or a body that was not valid (118.748 instead of
// 62.954). Along the seam is within 1e-5: the radii 0.3000089 and 0.300009 lie
// just within and just past it.
//
// The ball is cut above a plane at 1 only, and its face goes round below that
// step with the seam its own: the edge at the step crosses the seam as far
// before its end as the contact runs beside it. The seam's piece kept below
// the step is the longer one; the corner kept the shorter.
//
// A cylinder of 3 cut by the same plane has the exact blend, not a walked one.
// Its contact, nearer the seam than 1e-5, was taken along the seam while its
// ends lay beside the vertices on the rims (22.762 instead of 63.665).
//
// The volumes lie on the curve through those of radii farther from 0.3.

#include <cmath>
#include <cstddef>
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

enum class Kind { Dome, BallWithStep, Cylinder };

const gp_Ax1 kAxis(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));

// The dome; its seam lies at x > 0, as the ball's does.
TopoDS_Shape dome() {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Pnt rim(3.0, 0.0, 0.0);
  const gp_Pnt tip(0.0, 0.0, 2.0);
  const gp_Elips ellipse(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 3.0, 2.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(ellipse, 0.0, kHalfPi).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(centre, rim).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(tip, centre).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  return BRepPrimAPI_MakeRevol(half, kAxis).Shape();
}

TopoDS_Shape whole(Kind kind) {
  if (kind == Kind::Dome) {
    return dome();
  }
  if (kind == Kind::Cylinder) {
    return BRepPrimAPI_MakeCylinder(3.0, 4.0).Shape();
  }
  return BRepPrimAPI_MakeSphere(3.0, -kHalfPi * 2.0 / 3.0, kHalfPi * 2.0 / 3.0).Shape();
}

// The body with its seam turned by `degrees`, from the plane x = -0.3 on; the
// ball is cut above 1 only, a step, and its face keeps its seam.
TopoDS_Shape cut_body(Kind kind, double degrees) {
  gp_Trsf turn;
  turn.SetRotation(kAxis, degrees * kHalfPi / 90.0);
  const TopoDS_Shape turned = BRepBuilderAPI_Transform(whole(kind), turn, true).Shape();
  if (kind == Kind::BallWithStep) {
    const gp_Pnt step(-20.0, -5.0, 1.0);
    return BRepAlgoAPI_Cut(turned, BRepPrimAPI_MakeBox(step, 20.0 - kWall, 10.0, 10.0).Shape()).Shape();
  }
  const gp_Pnt corner(-kWall, -5.0, -5.0);
  return BRepAlgoAPI_Common(turned, BRepPrimAPI_MakeBox(corner, 20.0, 10.0, 10.0).Shape()).Shape();
}

// The edges between the plane x = -0.3 and the revolved face, on the side of
// `y`. The dome has one, over the tip and both sides of the axis: a fitted
// curve, its middle a little off y = 0, taken for either side.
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
    if (in_plane && !flat && (kind == Kind::Dome || middle.Y() * y > 0.0)) {
      found.push_back(edge);
    }
  }
  return found;
}

// The volume, integrated to 1e-10. With port::volume_of's 1e-9 a dome's came out
// 3e-6 from that of its mirror image, more than the 2e-6 it is compared within.
double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-10, true);
  return props.Mass();
}

// The volume of the body with the edge on the side of `y` rounded; below zero
// where there is no valid body.
double rounded_volume(Kind kind, double degrees, double y, double radius) {
  const TopoDS_Shape body = cut_body(kind, degrees);
  const std::vector<TopoDS_Edge> edges = edges_at(kind, body, y);
  CHECK(edges.size() == 1);
  const TopoDS_Shape rounded = port::rounded(body, edges, radius);
  return port::valid(rounded) ? volume_of(rounded) : -1.0;
}

// The value at `x` of the polynomial through the points.
double through(const std::vector<double>& xs, const std::vector<double>& ys, double x) {
  double sum = 0.0;
  for (std::size_t i = 0; i < xs.size(); ++i) {
    double term = ys[i];
    for (std::size_t j = 0; j < xs.size(); ++j) {
      if (j != i) {
        term *= (x - xs[j]) / (xs[i] - xs[j]);
      }
    }
    sum += term;
  }
  return sum;
}

// The seam at 90 and at 270 degrees, there on the side of `y` the contact runs
// beside it.
void on_the_curve(const char* what, Kind kind) {
  const std::vector<double> beside = {0.27, 0.28, 0.29, 0.31, 0.33, 0.34};
  for (const double y : {1.0, -1.0}) {
    const double degrees = y > 0.0 ? 90.0 : 270.0;
    std::vector<double> volumes;
    for (const double radius : beside) {
      volumes.push_back(rounded_volume(kind, degrees, y, radius));
      CHECK(volumes.back() > 0.0);
    }
    for (const double radius :
         {0.2999, 0.29999, 0.3000089, 0.300009, 0.3001}) {
      const double got = rounded_volume(kind, degrees, y, radius);
      const double want = through(beside, volumes, radius);
      std::printf("%s, the seam at %g degrees, radius %.7f: volume %.7f, on the curve %.7f\n", what, degrees, radius,
                  got, want);
      CHECK(std::abs(got - want) < 2e-6);
    }
  }
}

void test_the_ball_with_a_high_step() { on_the_curve("the ball with a high step", Kind::BallWithStep); }

void test_the_dome_the_tip_last() { on_the_curve("the dome", Kind::Dome); }

void test_the_cylinder() { on_the_curve("the cylinder", Kind::Cylinder); }

} // namespace
MITCAD_PORT_TEST("6309", test_the_ball_with_a_high_step);
MITCAD_PORT_TEST("6309", test_the_dome_the_tip_last);
MITCAD_PORT_TEST("6309", test_the_cylinder);
