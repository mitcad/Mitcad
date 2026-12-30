// SPDX-License-Identifier: MIT
// Port patch 6826 (mitcad#6826): the limits of the walk over the tip of a surface
// of revolution (port patch 6246), each derived in the patch's header.
//
// The dome of an ellipse, 3 across and 2 high, is cut by a plane along its axis
// 0.3 from it, and the edge between the two is rounded with 0.3, so that the ball
// touches the dome at its tip. Here is a case on either side of each limit a body
// can reach. What lies inside is built, and right; what lies outside is not taken
// by the patch, and there it only must not give a wrong body that passes for a
// right one.
//
// - A tip pointed a little: up to a slope of 4.9e-6 it is smooth within 1e-7.
//   Before, up to 5e-7.
// - The seam turned a little out of the contact's direction: the ends of the edges
//   that meet at the tip were taken for one up to 0.036 degrees apart, and the
//   outline kept the wrong piece of the dome: a volume of 38.07, not valid. Now
//   they are where they move no point by more than the vertex's tolerance.
// - The dome cut off a little past the tip: the contact ends at the tip up to the
//   builder's tolerance, 1e-4. Before, up to a thousandth of its length.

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
#include <BRep_Tool.hxx>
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
constexpr double kAcross = 3.0;
constexpr double kHigh = 2.0;

// The dome, its tip on the last side of its surface.
//
// `beside`: the ellipse's axis lies that far beside the turning axis, so that the
// dome is pointed at its tip, by a slope of 2/9 of it. `turn`: the seam's turn from
// x > 0, in degrees.
TopoDS_Shape whole_dome(double beside, double turn) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Pnt rim(kAcross - beside, 0.0, 0.0);
  const double end = std::acos(beside / kAcross);
  const gp_Pnt tip(0.0, 0.0, kHigh * std::sin(end));
  const gp_Elips ellipse(gp_Ax2(gp_Pnt(-beside, 0.0, 0.0), gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), kAcross,
                         kHigh);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(ellipse, 0.0, end).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(centre, rim).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(tip, centre).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  const gp_Ax1 axis(centre, gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape dome = BRepPrimAPI_MakeRevol(half, axis).Shape();
  if (turn == 0.0) {
    return dome;
  }
  gp_Trsf turned;
  turned.SetRotation(axis, turn * kHalfPi / 90.0);
  return BRepBuilderAPI_Transform(dome, turned, true).Shape();
}

// The dome's part from the plane x = -0.3 on, and up to y = `past`.
TopoDS_Shape cut_dome(const TopoDS_Shape& dome, double past = 5.0) {
  return BRepAlgoAPI_Common(dome, BRepPrimAPI_MakeBox(gp_Pnt(-kWall, -5.0, -5.0), gp_Pnt(20.0, past, 5.0)).Shape())
      .Shape();
}

// The edge between the dome and the plane x = -0.3: its ends lie in that plane,
// well apart along y (the one a second plane leaves there stands upright), and its
// middle well away from the flat end.
TopoDS_Edge edge_of(const TopoDS_Shape& body) {
  TopoDS_Edge found;
  int count = 0;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(body, TopAbs_EDGE, edges);
  for (int i = 1; i <= edges.Extent(); ++i) {
    const TopoDS_Edge edge = TopoDS::Edge(edges(i));
    double from = 0.0;
    double to = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, from, to);
    if (curve.IsNull()) {
      continue;
    }
    const gp_Pnt first = curve->Value(from);
    const gp_Pnt middle = curve->Value(0.5 * (from + to));
    const gp_Pnt last = curve->Value(to);
    if (std::abs(first.X() + kWall) < 1e-6 && std::abs(last.X() + kWall) < 1e-6 &&
        std::abs(middle.X() + kWall) < 1e-6 && std::abs(middle.Z()) > 0.5 && std::abs(first.Y() - last.Y()) > 0.5) {
      found = edge;
      ++count;
    }
  }
  CHECK(count == 1);
  return found;
}

// The volume of the body with that edge rounded, integrated to 1e-10 (port test
// 6246 says why); below zero where there is none or it is not valid.
double rounded(const TopoDS_Shape& body, double radius) {
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.Add(radius, edge_of(body));
  try {
    OCC_CATCH_SIGNALS
    fillet.Build();
  } catch (const Standard_Failure&) {
    return -1.0;
  }
  if (!fillet.IsDone() || !port::valid(fillet.Shape())) {
    return -1.0;
  }
  GProp_GProps props;
  BRepGProp::VolumeProperties(fillet.Shape(), props, 1e-10, true);
  return props.Mass();
}

double whole_rounded() {
  const double volume = rounded(cut_dome(whole_dome(0.0, 0.0)), kWall);
  CHECK(volume > 0.0);
  return volume;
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

// Inside a limit: built, and right. Outside it: no rounding, or the right one.
void check(const char* what, double at, bool inside, double got, double want) {
  std::printf("%s %g: volume %.7f (below zero: none), right %.7f\n", what, at, got, want);
  CHECK(std::abs(got - want) < 2e-6 || (!inside && got < 0.0));
}

// The limit is a slope of 4.9e-6: the ellipse's axis 2.2e-5 beside the turning one.
// The volumes are compared with the curve through those of radii whose contacts
// pass the tip at a distance.
void test_a_pointed_tip() {
  for (const double beside : {2.0e-5, 2.4e-5}) {
    const TopoDS_Shape body = cut_dome(whole_dome(beside, 0.0));
    const std::vector<double> radii = {0.27, 0.28, 0.29, 0.31, 0.33, 0.34};
    std::vector<double> volumes;
    for (const double radius : radii) {
      volumes.push_back(rounded(body, radius));
      CHECK(volumes.back() > 0.0);
    }
    check("a tip pointed by a slope of", beside * 2.0 / 9.0, beside < 2.2e-5, rounded(body, kWall),
          through(radii, volumes, kWall));
  }
}

// With the seam at 90 degrees the contact runs along it; turned from there it
// parts from the contact at the tip by that angle. The volume does not depend on
// where the seam lies.
void test_the_seam_turned() {
  const double want = whole_rounded();
  for (const double turn : {0.001, 0.03}) {
    check("the seam turned by", turn, true, rounded(cut_dome(whole_dome(0.0, 90.0 + turn)), kWall), want);
  }
}

// (The dome is the same on either side of the tip, and what a plane so little
// past it adds grows evenly.)
void test_ending_past_the_tip() {
  const TopoDS_Shape dome = whole_dome(0.0, 0.0);
  const double half = 0.5 * whole_rounded();
  const double far_past = 4e-3;
  const double section = (rounded(cut_dome(dome, far_past), kWall) - half) / far_past;
  for (const double past : {9e-5, 1.1e-4, 5e-4}) {
    check("cut off past the tip by", past, past > 1e-4, rounded(cut_dome(dome, past), kWall), half + section * past);
  }
}

} // namespace

MITCAD_PORT_TEST("6826", test_a_pointed_tip);
MITCAD_PORT_TEST("6826", test_the_seam_turned);
MITCAD_PORT_TEST("6826", test_ending_past_the_tip);
