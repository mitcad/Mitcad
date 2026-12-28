// SPDX-License-Identifier: MIT
// Port patch 6599 (mitcad#6599): a closed rim whose own normal planes turn
// back past the rolling ball is walked along the balls' centres.
//
// A round bar of radius 10 whose end is cut off by a tilted plane, and a
// round pocket with a slanted floor: the slanted end's rim, one closed
// ellipse, is rounded alone. At its sharp tip its radius of curvature is half
// the bar's at 60 degrees, and the ball's contacts lie 3.6 radii from the
// edge there: without patch 6599 the bar's rim at 60 degrees ended in a
// segmentation violation with 2, failed with 4 and 6 (no surface of its
// sections), and stopped part of the way with 8. With it: one valid solid each, every
// point of the rounding on a ball that touches the slanted plane and the
// round side, all the way round, and the bar's volume the one under the
// slanted plane and the highest ball, integrated apart from OCCT. A ball as wide as the bar or wider fits
// nowhere: the fillet is not done, and no signal is raised.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepTools.hxx>
#include <OSD_Signal.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi  = 3.14159265358979323846;
constexpr double kBar = 10.0; // the bar's radius
constexpr double kTop = 30.0; // where the slanted plane meets the bar's axis

// The slanted plane's normal, away from the bar's lower end.
gp_Dir slant(double degrees) {
  const double a = degrees * kPi / 180.0;
  return gp_Dir(std::sin(a), 0.0, std::cos(a));
}

// The part of the bar along z (from z = -60 to 100) before the slanted
// plane, or beyond it.
TopoDS_Shape bar(double degrees, bool beyond) {
  const gp_Dir       out = slant(degrees);
  const gp_Dir       along(0.0, 1.0, 0.0);
  const gp_Vec       up(out.Crossed(along));
  const gp_Pnt       corner = gp_Pnt(0.0, 0.0, kTop).Translated((gp_Vec(along) + up) * -200.0);
  const TopoDS_Shape half   = BRepPrimAPI_MakeBox(gp_Ax2(corner, out, along), 400.0, 400.0, 200.0).Shape();
  const TopoDS_Shape whole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -60.0), gp_Dir(0.0, 0.0, 1.0)), kBar, 160.0).Shape();
  if (beyond) {
    return BRepAlgoAPI_Common(whole, half).Shape();
  }
  return BRepAlgoAPI_Cut(whole, half).Shape();
}

// A block with a round pocket from above, its floor the slanted plane.
TopoDS_Shape pocket(double degrees) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-20.0, -20.0, -20.0), gp_Pnt(20.0, 20.0, 80.0)).Shape();
  return BRepAlgoAPI_Cut(block, bar(degrees, true)).Shape();
}

double above_slant(const gp_Pnt& p, double degrees) {
  return gp_Vec(gp_Pnt(0.0, 0.0, kTop), p).Dot(gp_Vec(slant(degrees)));
}

// The slanted plane's one closed edge.
std::vector<TopoDS_Edge> rim(const TopoDS_Shape& body, double degrees) {
  return port::edges_where(body, [degrees](const gp_Pnt& mid) {
    return std::abs(above_slant(mid, degrees)) < 1e-6 && std::hypot(mid.X(), mid.Y()) < kBar + 1e-6;
  });
}

// The rounding's largest distance from the balls: from each of its points
// the radius along the normal to the ball's centre, `side` radii beyond the
// slanted plane (-1: before it) and a radius inside the round side. The
// centres' reach across the bar in x: from -reach to reach all round.
double off_the_balls(const TopoDS_Shape& result, double degrees, double radius, double side, int& surfaces,
                     double& reach) {
  double worst = 0.0, low = 0.0, high = 0.0;
  surfaces = 0;
  for (TopExp_Explorer ex(result, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face         face = TopoDS::Face(ex.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() == GeomAbs_Plane || surface.GetType() == GeomAbs_Cylinder) {
      continue;
    }
    ++surfaces;
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (int i = 0; i <= 80; ++i) {
      for (int j = 0; j <= 80; ++j) {
        gp_Pnt p;
        gp_Vec du, dv;
        surface.D1(u0 + (u1 - u0) * i / 80.0, v0 + (v1 - v0) * j / 80.0, p, du, dv);
        gp_Vec normal = du.Crossed(dv);
        if (normal.Magnitude() < 1e-12) {
          continue;
        }
        normal.Normalize();
        double best = 1e100, x = 0.0;
        for (const double way : {1.0, -1.0}) {
          const gp_Pnt c   = p.Translated(normal * (way * radius));
          const double off = std::max(std::abs(above_slant(c, degrees) - side * radius),
                                      std::abs(std::hypot(c.X(), c.Y()) - (kBar - radius)));
          if (off < best) {
            best = off;
            x    = c.X();
          }
        }
        worst = std::max(worst, best);
        low   = std::min(low, x);
        high  = std::max(high, x);
      }
    }
  }
  reach = std::min(-low, high);
  return worst;
}

struct Rounding {
  double radius;
  double volume; // the result's, 0 where it was not integrated
};

void check_rounded(const char* name, const TopoDS_Shape& body, double degrees, double side, int faces,
                   const std::vector<Rounding>& roundings) {
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_FACE) == faces);
  const std::vector<TopoDS_Edge> edges = rim(body, degrees);
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  const double before = port::volume_of(body);
  double       taken  = 0.0;
  for (const Rounding& rounding : roundings) {
    const double radius = rounding.radius;
    char what[96];
    std::snprintf(what, sizeof what, "%s at %g degrees, %g", name, degrees, radius);
    const TopoDS_Shape result = port::rounded(body, edges, radius);
    CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
    if (result.IsNull()) {
      std::printf("%s: not done\n", what);
      continue;
    }
    int          surfaces = 0;
    double       reach    = 0.0;
    const double off      = off_the_balls(result, degrees, radius, side, surfaces, reach);
    const double change   = side * (port::volume_of(result) - before);
    std::printf("%s: %d faces, within %.3g of the balls, their centres to %.6f, volume by %.6f, largest tolerance %.3g\n",
                what, port::count_of(result, TopAbs_FACE), off, reach, change, port::max_tolerance(result));
    CHECK(port::count_of(result, TopAbs_FACE) == faces + 1);
    CHECK(surfaces == 1);
    // (The fillet's approximation tolerance is 1e-4.)
    CHECK(off < 1e-3);
    CHECK_NEAR_TOL(reach, kBar - radius, 1e-2);
    if (rounding.volume > 0.0) {
      CHECK(std::abs(port::volume_of(result) - rounding.volume) < 0.5);
    }
    // A rim rounded wider loses (a pocket's gains) more.
    CHECK(change > taken);
    taken = change;
  }
}

void test_slanted_bar() {
  check_rounded("a bar", bar(60.0, false), 60.0, -1.0, 3, {{1.0, 0.0}, {2.0, 28082.3}, {4.0, 0.0}, {6.0, 0.0}, {8.0, 25495.3}, {9.9, 0.0}});
}

void test_less_slanted_bar() {
  check_rounded("a bar", bar(30.0, false), 30.0, -1.0, 3, {{2.0, 0.0}, {8.0, 27242.2}});
}

void test_pocket_with_a_slanted_floor() {
  check_rounded("a pocket", pocket(60.0), 60.0, 1.0, 8, {{2.0, 0.0}, {6.0, 0.0}});
}

void test_no_ball_fits() {
  const TopoDS_Shape             body  = bar(60.0, false);
  const std::vector<TopoDS_Edge> edges = rim(body, 60.0);
  CHECK(edges.size() == 1);
  for (const double radius : {10.0, 12.0}) {
    bool signalled = false, done = false;
    try {
      OCC_CATCH_SIGNALS
      BRepFilletAPI_MakeFillet fillet(body);
      fillet.Add(radius, edges.front());
      fillet.Build();
      done = fillet.IsDone();
    } catch (const OSD_Signal& signal) {
      std::printf("radius %g: a signal: %s\n", radius, signal.what());
      signalled = true;
    } catch (const Standard_Failure& failure) {
      std::printf("radius %g: %s\n", radius, failure.what());
    }
    CHECK(!signalled);
    CHECK(!done);
  }
}

} // namespace

MITCAD_PORT_TEST("6599", test_slanted_bar);
MITCAD_PORT_TEST("6599", test_less_slanted_bar);
MITCAD_PORT_TEST("6599", test_pocket_with_a_slanted_floor);
MITCAD_PORT_TEST("6599", test_no_ball_fits);
