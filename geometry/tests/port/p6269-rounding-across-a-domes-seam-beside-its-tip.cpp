// SPDX-License-Identifier: MIT
// Port patch 6269 (mitcad#6269): a rounding whose contact line crosses the
// seam of a revolved dome a little beside the dome's tip.
//
// The dome of an ellipse, 3 across and 2 high, is cut by a plane along its
// axis 0.3 from it, and the edge between the two is rounded. A radius of
// 0.312 to 0.36 takes the contact past the tip at 0.012 to 0.06 on the
// kept side, across the seam where that lies there. For some of these radii
// the seam's piece on the wrong side of the crossing was kept (a volume of
// -9.2 instead of 21.5), for others there was no rounding; with the seam on
// the side cut away the same happened at 0.28, whose contact passes the
// tip on that side.
//
// Near the tip the contact's turn on the dome's surface changes by up to half
// a turn within one step of the walk, and the step's root lay whole turns on:
// the step left the face across the seam's other use, which cuts the seam the
// other way round, or came back into the face, and the walk went over the
// seam unseen.
//
// The volume a rounding leaves is a smooth function of its radius, and by the
// dome's symmetry the same for either tip and wherever the seam lies: the
// volumes are compared with the curve through those of radii that were right
// before, and those of a half ball with its seam turned with the ones where
// the contact does not cross it.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHalfPi = 3.14159265358979323846 / 2.0;
constexpr double kWall = 0.3;

// The dome, its tip on the last side of its surface (tip_last: the ellipse
// runs up to the axis) or on the first one (it runs from it: the mirror
// image). Its seam lies at x > 0.
TopoDS_Shape whole_dome(bool tip_last) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Pnt rim(3.0, 0.0, 0.0);
  const gp_Pnt tip(0.0, 0.0, tip_last ? 2.0 : -2.0);
  const gp_Elips ellipse(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 3.0, 2.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(ellipse, tip_last ? 0.0 : -kHalfPi, tip_last ? kHalfPi : 0.0).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(centre, rim).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(tip, centre).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  return BRepPrimAPI_MakeRevol(half, gp_Ax1(centre, gp_Dir(0.0, 0.0, 1.0))).Shape();
}

// The dome's part from the plane x = `wall` on, to the side of the axis: with
// the seam (wall < 0), or without it (wall > 0), where the seam cuts the edge
// between the two in two.
TopoDS_Shape cut(const TopoDS_Shape& dome, double wall) {
  const gp_Pnt corner(wall < 0.0 ? wall : wall - 20.0, -5.0, -5.0);
  return BRepAlgoAPI_Common(dome, BRepPrimAPI_MakeBox(corner, 20.0, 10.0, 10.0).Shape()).Shape();
}

// A half ball of 3, revolved up to its tip, its seam `degrees` from x > 0.
TopoDS_Shape half_ball(double degrees) {
  const gp_Pnt centre(0.0, 0.0, 0.0);
  const gp_Circ circle(gp_Ax2(centre, gp_Dir(0.0, -1.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 3.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(circle, 0.0, kHalfPi).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(centre, gp_Pnt(3.0, 0.0, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 3.0), centre).Edge());
  const TopoDS_Face half = BRepBuilderAPI_MakeFace(gp_Pln(centre, gp_Dir(0.0, -1.0, 0.0)), wire.Wire()).Face();
  const gp_Ax1 axis(centre, gp_Dir(0.0, 0.0, 1.0));
  gp_Trsf turn;
  turn.SetRotation(axis, degrees * kHalfPi / 90.0);
  return BRepBuilderAPI_Transform(BRepPrimAPI_MakeRevol(half, axis).Shape(), turn).Shape();
}

// The volume left by rounding the edge between the dome and the plane, in one
// piece or in two that meet on the seam; below zero where there is no rounding
// or it is not valid. On a copy: a rounding may raise tolerances of its body.
double rounded_volume(const TopoDS_Shape& original, double wall, double radius) {
  const TopoDS_Shape body = BRepBuilderAPI_Copy(original).Shape();
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [wall](const gp_Pnt& middle) {
    return std::abs(middle.X() - wall) < 1e-6 && std::abs(middle.Z()) > 0.5;
  });
  CHECK(edges.size() == 1U || edges.size() == 2U);
  if (edges.empty()) {
    return -1.0;
  }
  const TopoDS_Shape result = port::rounded(body, {edges.front()}, radius);
  return port::valid(result) ? port::volume_of(result) : -1.0;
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

void on_the_curve(bool tip_last, double wall, const std::vector<double>& radii) {
  const std::vector<double> right = {0.305, 0.318, 0.34, 0.38, 0.42};
  const TopoDS_Shape kept = cut(whole_dome(tip_last), -kWall);
  std::vector<double> volumes;
  for (const double radius : right) {
    volumes.push_back(rounded_volume(kept, -kWall, radius));
    CHECK(volumes.back() > 0.0);
  }
  const TopoDS_Shape body = cut(whole_dome(tip_last), wall);
  for (const double radius : radii) {
    const double got = rounded_volume(body, wall, radius);
    const double want = through(right, volumes, radius);
    std::printf("the tip %s, the seam %s, radius %g: volume %.7f, on the curve %.7f\n", tip_last ? "last" : "first",
                wall < 0.0 ? "kept" : "cut away", radius, got, want);
    CHECK(std::abs(got - want) < 5e-6);
  }
}

// The radii that failed.
void the_seam_kept(bool tip_last) {
  on_the_curve(tip_last, -kWall, {0.312, 0.315, 0.32, 0.321, 0.323, 0.325, 0.35, 0.36});
}

// 0.28 failed; past 0.3 the contact does not cross the seam.
void the_seam_cut_away(bool tip_last) { on_the_curve(tip_last, kWall, {0.312, 0.32, 0.35}); }

void crossing_on_the_side_cut_away(bool tip_last) {
  const TopoDS_Shape kept = cut(whole_dome(tip_last), -kWall);
  const TopoDS_Shape away = cut(whole_dome(tip_last), kWall);
  for (const double radius : {0.27, 0.28, 0.29}) {
    const double got = rounded_volume(away, kWall, radius);
    const double want = rounded_volume(kept, -kWall, radius);
    std::printf("the tip %s, the seam cut away, radius %g: volume %.7f, with it kept %.7f\n",
                tip_last ? "last" : "first", radius, got, want);
    CHECK(want > 0.0);
    CHECK(std::abs(got - want) < 5e-6);
  }
}

void test_the_seam_kept_the_tip_last() { the_seam_kept(true); }
void test_the_seam_kept_the_tip_first() { the_seam_kept(false); }

void test_the_seam_cut_away_the_tip_last() {
  the_seam_cut_away(true);
  crossing_on_the_side_cut_away(true);
}

void test_the_seam_cut_away_the_tip_first() {
  the_seam_cut_away(false);
  crossing_on_the_side_cut_away(false);
}

// A second body: a half ball, its seam turned so that the contact crosses it
// on its way to the tip, near it and after it, or not at all (180 degrees).
// 0.347 with the seam at -40 failed.
void test_a_half_ball_with_its_seam_turned() {
  const TopoDS_Shape beside = cut(half_ball(180.0), -kWall);
  for (const double radius : {0.313, 0.347, 0.353}) {
    const double want = rounded_volume(beside, -kWall, radius);
    CHECK(want > 0.0);
    for (const double degrees : {-40.0, 0.0, 25.0, 70.0}) {
      const double got = rounded_volume(cut(half_ball(degrees), -kWall), -kWall, radius);
      std::printf("a half ball, the seam at %g, radius %g: volume %.7f, not crossed %.7f\n", degrees, radius, got, want);
      CHECK(std::abs(got - want) < 5e-5);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("6269", test_the_seam_kept_the_tip_last);
MITCAD_PORT_TEST("6269", test_the_seam_kept_the_tip_first);
MITCAD_PORT_TEST("6269", test_the_seam_cut_away_the_tip_last);
MITCAD_PORT_TEST("6269", test_the_seam_cut_away_the_tip_first);
MITCAD_PORT_TEST("6269", test_a_half_ball_with_its_seam_turned);
