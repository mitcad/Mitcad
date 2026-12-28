// SPDX-License-Identifier: MIT
// Port patch 6748 (mitcad#6748): the guide along the balls' centres (patch
// 6599) also where a side of the rim is more than one face, and on an open
// rim.
//
// A round bar of radius 10 whose end is cut off by a plane tilted by 60
// degrees. Its side made of two half cylinders (a circle drawn as two arcs,
// extruded), the rim is a chain of two half ellipses: without patch 6748 it
// failed with 2 (twisted) and with 4 and 8 (the walk stopped part of the
// way). Halved by a plane through its axis, the rim is one open half
// ellipse: with 8 its walk stopped part of the way. The ball fits all along
// both, as along the rim of the bar of one face: with the patch each is one
// valid solid, every point of the rounding on a ball that touches the
// slanted plane and the round side, all along the rim, its volume that of
// the bar of one face (half of it).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi    = 3.14159265358979323846;
constexpr double kBar   = 10.0;            // the bar's radius
constexpr double kTop   = 30.0;            // where the slanted plane meets the bar's axis
constexpr double kSlant = 60.0 * kPi / 180.0; // the slanted plane's tilt

// The slanted plane's normal, away from the bar's lower end.
gp_Dir slant() {
  return gp_Dir(std::sin(kSlant), 0.0, std::cos(kSlant));
}

double above_slant(const gp_Pnt& p) {
  return gp_Vec(gp_Pnt(0.0, 0.0, kTop), p).Dot(gp_Vec(slant()));
}

// The bar along z from z = -60 to the slanted plane, its side one face from
// each of `angles` (degrees, rising) round to the next.
TopoDS_Shape bar(const std::vector<double>& angles) {
  const gp_Circ           circle(gp_Ax2(gp_Pnt(0.0, 0.0, -60.0), gp_Dir(0.0, 0.0, 1.0)), kBar);
  BRepBuilderAPI_MakeWire wire;
  for (std::size_t i = 0; i < angles.size(); ++i) {
    const double from = angles[i] * kPi / 180.0;
    const double to   = i + 1 < angles.size() ? angles[i + 1] * kPi / 180.0 : angles[0] * kPi / 180.0 + 2.0 * kPi;
    wire.Add(BRepBuilderAPI_MakeEdge(circle, from, to).Edge());
  }
  const TopoDS_Face  end   = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape whole = BRepPrimAPI_MakePrism(end, gp_Vec(0.0, 0.0, 160.0)).Shape();
  const gp_Dir       along(0.0, 1.0, 0.0);
  const gp_Vec       up(slant().Crossed(along));
  const gp_Pnt       corner = gp_Pnt(0.0, 0.0, kTop).Translated((gp_Vec(along) + up) * -200.0);
  return BRepAlgoAPI_Cut(whole, BRepPrimAPI_MakeBox(gp_Ax2(corner, slant(), along), 400.0, 400.0, 200.0).Shape())
      .Shape();
}

// The half of the bar beyond the plane through its axis that faces `turn`
// degrees from the y axis: the rim's sharp tip lies at -x.
TopoDS_Shape half(const TopoDS_Shape& whole, double turn) {
  const double a = turn * kPi / 180.0;
  const gp_Dir out(-std::sin(a), std::cos(a), 0.0);
  const gp_Dir across(std::cos(a), std::sin(a), 0.0);
  const gp_Pnt corner = gp_Pnt(0.0, 0.0, -70.0).Translated(gp_Vec(across) * -20.0);
  // (The box's sides: 20 along `out` from the axis, 40 across, 140 up.)
  const gp_Ax2 place(corner, gp_Dir(0.0, 0.0, 1.0), across);
  const TopoDS_Shape keep = BRepPrimAPI_MakeBox(place, 40.0, 20.0, 140.0).Shape();
  CHECK(std::abs(gp_Vec(place.YDirection()).Dot(gp_Vec(out)) - 1.0) < 1e-12);
  return BRepAlgoAPI_Common(whole, keep).Shape();
}

// The slanted plane's edges on the bar's round side.
std::vector<TopoDS_Edge> rim(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& mid) {
    return std::abs(above_slant(mid)) < 1e-6 && std::abs(std::hypot(mid.X(), mid.Y()) - kBar) < 1e-6;
  });
}

// The rounding's largest distance from the balls: from each of its points
// the radius along the normal to the ball's centre, a radius before the
// slanted plane and a radius inside the round side.
double off_the_balls(const TopoDS_Shape& result, double radius, int& surfaces) {
  double worst = 0.0;
  surfaces     = 0;
  for (TopExp_Explorer ex(result, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face         face = TopoDS::Face(ex.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane || surface.GetType() == GeomAbs_Cylinder) {
      continue;
    }
    ++surfaces;
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (int i = 0; i <= 60; ++i) {
      for (int j = 0; j <= 60; ++j) {
        gp_Pnt p;
        gp_Vec du, dv;
        surface.D1(u0 + (u1 - u0) * i / 60.0, v0 + (v1 - v0) * j / 60.0, p, du, dv);
        gp_Vec normal = du.Crossed(dv);
        if (normal.Magnitude() < 1e-12) {
          continue;
        }
        normal.Normalize();
        double best = 1e100;
        for (const double way : {1.0, -1.0}) {
          const gp_Pnt c = p.Translated(normal * (way * radius));
          best           = std::min(best, std::max(std::abs(above_slant(c) + radius),
                                                   std::abs(std::hypot(c.X(), c.Y()) - (kBar - radius))));
        }
        worst = std::max(worst, best);
      }
    }
  }
  return worst;
}

// The volume of the bar of one face with its whole rim rounded.
double one_face_volume(double radius) {
  const TopoDS_Shape body  = bar({0.0});
  const auto         edges = rim(body);
  CHECK(edges.size() == 1);
  const TopoDS_Shape result = port::rounded(body, edges, radius);
  CHECK(port::valid(result));
  return result.IsNull() ? 0.0 : port::volume_of(result);
}

// `body`'s rim of `chain` edges rounded with each radius: `share` of the
// bar of one face.
void check_rounded(const char* name, const TopoDS_Shape& body, std::size_t chain, double share,
                   const std::vector<double>& radii) {
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = rim(body);
  CHECK(edges.size() == chain);
  if (edges.size() != chain) {
    return;
  }
  for (const double radius : radii) {
    const TopoDS_Shape result = port::rounded(body, edges, radius);
    CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
    if (result.IsNull()) {
      std::printf("%s, %g: not done\n", name, radius);
      continue;
    }
    int          surfaces = 0;
    const double off      = off_the_balls(result, radius, surfaces);
    const double volume   = port::volume_of(result);
    const double whole    = one_face_volume(radius);
    std::printf("%s, %g: %d faces, %d of the rounding, within %.3g of the balls, volume %.6f, of the bar of one face "
                "%.6f, largest tolerance %.3g\n",
                name, radius, port::count_of(result, TopAbs_FACE), surfaces, off, volume, share * whole,
                port::max_tolerance(result));
    CHECK(surfaces >= 1);
    // (The fillet's approximation tolerance is 1e-4.)
    CHECK(off < 1e-3);
    CHECK_NEAR_TOL(volume, share * whole, 0.05);
  }
}

void test_side_of_two_half_cylinders() {
  check_rounded("two half cylinders", bar({0.0, 180.0}), 2, 1.0, {1.0, 2.0, 4.0, 6.0, 8.0});
}

void test_side_of_faces_that_part_elsewhere() {
  check_rounded("two half cylinders, parted across", bar({90.0, 270.0}), 2, 1.0, {2.0, 8.0});
  check_rounded("three faces", bar({15.0, 130.0, 250.0}), 3, 1.0, {2.0, 8.0});
}

void test_open_rim() {
  check_rounded("half a bar", half(bar({0.0}), 0.0), 1, 0.5, {1.0, 2.0, 4.0, 6.0, 8.0});
}

void test_open_rim_of_two_faces() {
  // (The rim's sharp tip, where the two faces meet, in its middle: what the
  // same cut leaves of the whole bar rounded first. Wider than 4 the ball's
  // contact with the slanted plane lies beyond the cut all along.)
  const TopoDS_Shape body = half(bar({0.0, 180.0}), 90.0);
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = rim(body);
  CHECK(edges.size() == 2);
  for (const double radius : {2.0, 4.0}) {
    const TopoDS_Shape result = port::rounded(body, edges, radius);
    CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
    if (result.IsNull()) {
      std::printf("the sharp half, %g: not done\n", radius);
      continue;
    }
    int          surfaces = 0;
    const double off      = off_the_balls(result, radius, surfaces);
    const TopoDS_Shape whole = bar({0.0});
    const double       cut   = port::volume_of(half(port::rounded(whole, rim(whole), radius), 90.0));
    std::printf("the sharp half, %g: %d of the rounding, within %.3g of the balls, volume %.6f, of the rounded bar %.6f\n",
                radius, surfaces, off, port::volume_of(result), cut);
    CHECK(surfaces >= 1);
    CHECK(off < 1e-3);
    CHECK_NEAR_TOL(port::volume_of(result), cut, 0.05);
  }
}

} // namespace

MITCAD_PORT_TEST("6748", test_side_of_two_half_cylinders);
MITCAD_PORT_TEST("6748", test_side_of_faces_that_part_elsewhere);
MITCAD_PORT_TEST("6748", test_open_rim);
MITCAD_PORT_TEST("6748", test_open_rim_of_two_faces);
