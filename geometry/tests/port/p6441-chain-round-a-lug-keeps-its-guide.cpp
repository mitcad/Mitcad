// SPDX-License-Identifier: MIT
// Port patch 6441 (mitcad#6441): the walk of a rounding between two analytic
// pieces on one line, round a lug or a notch between them, keeps the spine
// as its guide.
//
// A plate whose lower outline (in x and z, along y) leaves the line z = 0 on
// a foot arc, goes round a lug below it (or up round a notch) on an arc and
// comes back to the line on the other foot arc, all tangent. Its side is one
// plane through that line, tilted 5 degrees either way, so that only the
// pieces along the line are analytic and the arcs are walked. The side's
// lower edge (five tangent edges) is rounded with 1 and 2.
//
// Patch 1440 read the fold of the guide with the mid-point of the ball's
// contacts on the straight way between the two end balls, 1.5 to 2.1 here
// (at the balls 0.05 to 0.3), and gave the walk a straight guide across the
// lug: without patch 6441 "the walk drags" and the fillet is not done. With
// it: valid, and every point of the walked surfaces on the rolling ball.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <limits>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kEnd = 30.0; // the plate's ends at x = -kEnd and kEnd

struct Outline {
  const char* name;
  double side;   // 1: a lug below z = 0, -1: a notch above it
  double middle; // the radius of the lug's or notch's arc
  double foot;   // the radius of the arcs beside it
  double past;   // how far each arc goes on past a quarter, degrees
  double top;    // the plate's height
};

struct Body {
  TopoDS_Shape shape;
  gp_Pnt       middle; // the arcs' centres, the feet's at x = -foot.X() too
  gp_Pnt       foot;
};

// The point at `degrees` (from +x towards +z) on the circle about `centre`.
gp_Pnt on_circle(const gp_Pnt& centre, double radius, double degrees) {
  const double a = degrees * kPi / 180.0;
  return gp_Pnt(centre.X() + radius * std::cos(a), centre.Y(), centre.Z() + radius * std::sin(a));
}

TopoDS_Edge arc(const gp_Pnt& centre, double radius, double from, double to) {
  return BRepBuilderAPI_MakeEdge(GC_MakeArcOfCircle(on_circle(centre, radius, from),
                                                    on_circle(centre, radius, 0.5 * (from + to)),
                                                    on_circle(centre, radius, to))
                                     .Value())
      .Edge();
}

// The plate from y = -30 to its side: the plane through the line y = 0,
// z = 0, its normal turned by `tilt` degrees from +y towards +z.
Body plate(const Outline& o, double tilt) {
  const double past = o.past * kPi / 180.0;
  const double y    = -30.0;
  Body         body;
  body.foot   = gp_Pnt((o.middle + o.foot) * std::cos(past), y, -o.side * o.foot);
  body.middle = gp_Pnt(0.0, y, body.foot.Z() - o.side * (o.middle + o.foot) * std::sin(past));
  const gp_Pnt left(-body.foot.X(), y, body.foot.Z());
  // The left foot arc from the line (straight above or below its centre) to
  // the middle arc, which passes the lug's lowest point or the notch's top.
  const double at_line = 90.0 * o.side;
  const double joint   = -o.past * o.side;
  const gp_Pnt a(-kEnd, y, 0.0), b(kEnd, y, 0.0), c(kEnd, y, o.top), d(-kEnd, y, o.top);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(a, on_circle(left, o.foot, at_line)).Edge());
  wire.Add(arc(left, o.foot, at_line, joint));
  wire.Add(arc(body.middle, o.middle, 180.0 - o.past * o.side, 360.0 + o.past * o.side - (o.side < 0.0 ? 360.0 : 0.0)));
  wire.Add(arc(body.foot, o.foot, 180.0 + o.past * o.side, at_line + (o.side < 0.0 ? 360.0 : 0.0)));
  wire.Add(BRepBuilderAPI_MakeEdge(on_circle(body.foot, o.foot, at_line), b).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(b, c).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(c, d).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(d, a).Edge());
  if (!wire.IsDone()) {
    return body;
  }
  const TopoDS_Face  section = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape bar     = BRepPrimAPI_MakePrism(section, gp_Vec(0.0, 60.0, 0.0)).Shape();
  const double       t       = tilt * kPi / 180.0;
  const gp_Dir       out(0.0, std::cos(t), std::sin(t));
  // (A box on the side's plane, 100 to each side of the line and outwards.)
  const gp_Dir       along(1.0, 0.0, 0.0);
  const gp_Dir       up     = out.Crossed(along);
  const gp_Pnt       corner = gp_Pnt(0.0, 0.0, 0.0).Translated((gp_Vec(along) + gp_Vec(up)) * -100.0);
  const TopoDS_Shape beyond = BRepPrimAPI_MakeBox(gp_Ax2(corner, out, along), 200.0, 200.0, 100.0).Shape();
  BRepAlgoAPI_Cut cut(bar, beyond);
  if (cut.IsDone()) {
    body.shape = cut.Shape();
  }
  return body;
}

// The largest distance of the walked surfaces from the rolling ball: from
// each of their points the radius along the normal to the ball's centre,
// which lies the radius inside the side and beside one of the arcs.
double off_the_ball(const TopoDS_Shape& result, const Outline& o, const Body& body, double tilt, double radius,
                    int& surfaces) {
  const double t     = tilt * kPi / 180.0;
  double       worst = 0.0;
  surfaces           = 0;
  for (TopExp_Explorer ex(result, TopAbs_FACE); ex.More(); ex.Next()) {
    const TopoDS_Face         face = TopoDS::Face(ex.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_BSplineSurface) {
      continue;
    }
    ++surfaces;
    double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    for (int i = 0; i <= 4; ++i) {
      for (int j = 0; j <= 40; ++j) {
        gp_Pnt p;
        gp_Vec du, dv;
        surface.D1(u0 + (u1 - u0) * i / 4.0, v0 + (v1 - v0) * j / 40.0, p, du, dv);
        gp_Vec normal = du.Crossed(dv);
        if (normal.Magnitude() < 1e-12) {
          continue;
        }
        normal.Normalize();
        double best = std::numeric_limits<double>::infinity();
        for (const double way : {1.0, -1.0}) {
          const gp_Pnt c      = p.Translated(normal * (way * radius));
          const double inside = std::abs(-(c.Y() * std::cos(t) + c.Z() * std::sin(t)) - radius);
          const double middle = std::abs(std::hypot(c.X(), c.Z() - body.middle.Z()) - (o.middle - o.side * radius));
          double       beside = middle;
          for (const double x : {body.foot.X(), -body.foot.X()}) {
            beside = std::min(beside, std::abs(std::hypot(c.X() - x, c.Z() - body.foot.Z()) - (o.foot + o.side * radius)));
          }
          best = std::min(best, std::max(inside, beside));
        }
        worst = std::max(worst, best);
      }
    }
  }
  return worst;
}

void check_outline(const Outline& o) {
  for (const double tilt : {5.0, -5.0}) {
    const Body body = plate(o, tilt);
    CHECK(port::valid(body.shape));
    CHECK(port::count_of(body.shape, TopAbs_FACE) == 10);
    if (!port::valid(body.shape)) {
      continue;
    }
    const double before = port::volume_of(body.shape);
    double       taken[2] = {0.0, 0.0};
    for (const int radius : {1, 2}) {
      const std::string what =
          std::string(o.name) + ", tilted " + std::to_string(static_cast<int>(tilt)) + ", " + std::to_string(radius);
      // The side's lower edge left of the lug; its tangent chain is the rest.
      const std::vector<TopoDS_Edge> edges = port::edges_where(body.shape, [](const gp_Pnt& mid) {
        return std::abs(mid.Y()) < 1e-6 && std::abs(mid.Z()) < 1e-6 && mid.X() < -1.0;
      });
      CHECK(edges.size() == 1);
      if (edges.size() != 1) {
        continue;
      }
      BRepFilletAPI_MakeFillet fillet(body.shape);
      fillet.Add(radius, edges.front());
      CHECK(fillet.NbContours() == 1 && fillet.NbEdges(1) == 5);
      const TopoDS_Shape result = port::built(fillet, what.c_str());
      CHECK(port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1);
      if (result.IsNull()) {
        continue;
      }
      int          surfaces = 0;
      const double off      = off_the_ball(result, o, body, tilt, radius, surfaces);
      taken[radius - 1]     = before - port::volume_of(result);
      const double tolerance = port::max_tolerance(result);
      std::printf("%s: %d faces, %d walked, within %.3g of the ball, takes %.6f, the largest tolerance %.17g\n",
                  what.c_str(), port::count_of(result, TopAbs_FACE), surfaces, off, taken[radius - 1], tolerance);
      CHECK(port::count_of(result, TopAbs_FACE) == 15);
      CHECK(surfaces == 3);
      // (The fillet's approximation tolerance is 1e-4; 1.1e-5 in the lab.)
      CHECK(off < 1e-4);
      // (The rounding's vertices have the walk's 3D tolerance, 1e-4 up to
      // rounding, as in p4255; its edges 1.5e-5 at most in the lab.)
      CHECK(tolerance <= 1e-4 * (1.0 + 1e-12));
    }
    // The outline turns as far one way as the other, so that what the
    // rounding takes grows with the square of the radius.
    CHECK(taken[0] > 1.0);
    CHECK_NEAR_TOL(taken[1], 4.0 * taken[0], 1e-3);
  }
}

void test_round_a_lug() {
  check_outline({"a lug past its half circle", 1.0, 10.0, 2.0, 14.5, 6.0});
}

void test_round_a_notch() {
  check_outline({"a notch", -1.0, 5.0, 4.0, 10.0, 25.0});
}

} // namespace

MITCAD_PORT_TEST("6441", test_round_a_lug);
MITCAD_PORT_TEST("6441", test_round_a_notch);
