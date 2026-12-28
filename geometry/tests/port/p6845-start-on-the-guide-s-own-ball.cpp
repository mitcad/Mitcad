// SPDX-License-Identifier: MIT
// Port patch 6845 (mitcad#6845): a walk guided along the balls' centres
// (patches 6599 and 6748) starts on the guide's own ball.
//
// A round bar along z that narrows from a radius of 23 at z = -30 to 2 at
// z = 60, its narrow end cut off by a plane through (0, 0, 30) tilted by -60
// degrees about y. The balls' centres round the slanted end's rim run along a
// small closed curve, and each of its normal planes passes it twice: it holds
// the guide's own ball and another one on the curve's other side. Without the
// patch the walk's first section was searched from the edge: with 12.9 to
// 13.2 it was the other ball's, the walk followed that one round and jumped
// where the rim closed, and no surface could be made of its sections; with
// 12.5, 12.8 and 13.5 it was the guide's own. With the patch each of them is
// one valid solid, every point of the rounding on a ball that touches the
// slanted plane and the round side, and the volume falls evenly from each
// radius to the next.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepTools.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi    = 3.14159265358979323846;
constexpr double kWide  = 23.0;  // the bar's radius at its lower end
constexpr double kThin  = 2.0;   // and at its upper one
constexpr double kFoot  = -30.0; // where the bar starts
constexpr double kLong  = 90.0;  // and how long it is
constexpr double kTop   = 30.0;  // where the slanted plane meets the bar's axis
constexpr double kSlant = -60.0 * kPi / 180.0; // the slanted plane's tilt

// The slanted plane's normal, away from the bar's lower end.
gp_Dir slant() {
  return gp_Dir(std::sin(kSlant), 0.0, std::cos(kSlant));
}

double above_slant(const gp_Pnt& p) {
  return gp_Vec(gp_Pnt(0.0, 0.0, kTop), p).Dot(gp_Vec(slant()));
}

// How far inside the bar's round side a point lies, square to the side.
double inside_side(const gp_Pnt& p) {
  const double taper  = (kWide - kThin) / kLong;
  const double radius = kWide - taper * (p.Z() - kFoot);
  return (radius - std::hypot(p.X(), p.Y())) / std::sqrt(1.0 + taper * taper);
}

TopoDS_Shape bar() {
  const TopoDS_Shape whole =
      BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, kFoot), gp_Dir(0.0, 0.0, 1.0)), kWide, kThin, kLong).Shape();
  const gp_Dir along(0.0, 1.0, 0.0);
  const gp_Vec up(slant().Crossed(along));
  const gp_Pnt corner = gp_Pnt(0.0, 0.0, kTop).Translated((gp_Vec(along) + up) * -200.0);
  return BRepAlgoAPI_Cut(whole, BRepPrimAPI_MakeBox(gp_Ax2(corner, slant(), along), 400.0, 400.0, 200.0).Shape())
      .Shape();
}

// The slanted plane's edge on the bar's round side.
std::vector<TopoDS_Edge> rim(const TopoDS_Shape& body) {
  return port::edges_where(
      body, [](const gp_Pnt& mid) { return std::abs(above_slant(mid)) < 1e-6 && std::abs(inside_side(mid)) < 1e-6; });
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
    if (surface.GetType() == GeomAbs_Plane || surface.GetType() == GeomAbs_Cone) {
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
          best = std::min(best, std::max(std::abs(above_slant(c) + radius), std::abs(inside_side(c) - radius)));
        }
        worst = std::max(worst, best);
      }
    }
  }
  return worst;
}

void test_start_on_the_guide_s_own_ball() {
  const TopoDS_Shape body = bar();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = rim(body);
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  double before_radius = 0.0;
  double before_volume = 0.0;
  for (const double radius : {12.5, 12.8, 12.9, 13.0, 13.1, 13.2, 13.5}) {
    const TopoDS_Shape result = port::rounded(body, edges, radius);
    CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
    if (result.IsNull()) {
      std::printf("%g: not done\n", radius);
      before_radius = 0.0;
      continue;
    }
    int          surfaces = 0;
    const double off      = off_the_balls(result, radius, surfaces);
    const double volume   = port::volume_of(result);
    // (What a millimetre more takes away.)
    const double rate = before_radius > 0.0 ? (before_volume - volume) / (radius - before_radius) : 0.0;
    std::printf("%g: %d faces, %d of the rounding, within %.3g of the balls, volume %.4f, %.2f less per mm, largest "
                "tolerance %.3g\n",
                radius, port::count_of(result, TopAbs_FACE), surfaces, off, volume, rate, port::max_tolerance(result));
    CHECK(surfaces >= 1);
    // (The fillet's approximation tolerance is 1e-4.)
    CHECK(off < 1e-3);
    if (before_radius > 0.0) {
      CHECK(volume < before_volume);
      // (Evenly: 724 per mm from 12.5 to 12.8, 759 from 12.8 to 13.5.)
      CHECK(rate > 700.0 && rate < 800.0);
    }
    before_radius = radius;
    before_volume = volume;
  }
}

} // namespace

MITCAD_PORT_TEST("6845", test_start_on_the_guide_s_own_ball);
