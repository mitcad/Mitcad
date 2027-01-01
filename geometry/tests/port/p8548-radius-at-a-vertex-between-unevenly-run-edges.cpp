// SPDX-License-Identifier: MIT
// Port patch 8548 (W-548): a rounding whose radius changes along edges that meet smoothly and
// whose curves run through their parameters unevenly. The guide joined from the curves matches
// their speeds where they meet, so the vertex between them lay elsewhere in it than along the
// edges, where the radii are given: a radius given there stood somewhere else.

#include <cmath>
#include <cstdio>
#include <vector>

#include <Approx_CurvilinearParameter.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAdaptor_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "port_test.hpp"

namespace {

TopoDS_Edge segment(const gp_Pnt& a, const gp_Pnt& b) { return BRepBuilderAPI_MakeEdge(a, b).Edge(); }

// For `skew`: the curve run by its length.
constexpr double kByLength = 2.0;

// The parabola of three poles, run through as t = (1 + skew) s - skew s^2 or by its length: the
// same curve in every case.
TopoDS_Edge parabola(const gp_Pnt& a, const gp_Pnt& b, const gp_Pnt& c, double skew) {
  const gp_XYZ one = (b.XYZ() - a.XYZ()) * 2.0, two = a.XYZ() - b.XYZ() * 2.0 + c.XYZ();
  const double p = skew == kByLength ? 1.0 : 1.0 + skew, q = 1.0 - p;
  const gp_XYZ power[5] = {a.XYZ(), one * p, one * q + two * (p * p), two * (2.0 * p * q), two * (q * q)};
  const double choose[5] = {1.0, 4.0, 6.0, 4.0, 1.0};
  const double from[5][5] = {{1, 0, 0, 0, 0}, {1, 1, 0, 0, 0}, {1, 2, 1, 0, 0}, {1, 3, 3, 1, 0}, {1, 4, 6, 4, 1}};
  NCollection_Array1<gp_Pnt> poles(1, 5);
  for (int i = 0; i < 5; ++i) {
    gp_XYZ pole(0, 0, 0);
    for (int k = 0; k <= i; ++k) {
      pole += power[k] * (from[i][k] / choose[k]);
    }
    poles(i + 1) = gp_Pnt(pole);
  }
  const occ::handle<Geom_BezierCurve> curve = new Geom_BezierCurve(poles);
  if (skew == kByLength) {
    Approx_CurvilinearParameter even(new GeomAdaptor_Curve(curve), 1e-7, GeomAbs_C2, 14, 100);
    CHECK(even.HasResult() && even.MaxError3d() < 1e-6);
    return BRepBuilderAPI_MakeEdge(even.Curve3d()).Edge();
  }
  return BRepBuilderAPI_MakeEdge(curve).Edge();
}

// A body 20 deep under the outline in the plane x = 0; its edges on that plane beyond y = 5
// are the ones to round.
struct Body {
  TopoDS_Shape             shape;
  std::vector<TopoDS_Edge> sides;
};

Body under(const std::vector<TopoDS_Edge>& outline) {
  BRepBuilderAPI_MakeWire wire;
  for (const TopoDS_Edge& edge : outline) {
    wire.Add(edge);
  }
  Body body;
  body.shape = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire(), true).Face(), gp_Vec(-20, 0, 0)).Shape();
  // (The sides meet smoothly, and the body says so, as an extrusion's does.)
  BRepLib::EncodeRegularity(body.shape, 1e-6);
  return body;
}

// A wing's end: a front of two straight edges, and two half parabolas that meet square to the
// depth at the tail, where they bend with a radius of 0.02.
Body wing(double upper, double lower) {
  const double half = 1.11, front = 0.31, depth = 31.0;
  const gp_Pnt nose(0, 0, 0), top(0, front, half), tail(0, depth, 0), bottom(0, front, -half);
  Body body = under({segment(nose, top), parabola(top, gp_Pnt(0, depth, 0.5 * half), tail, upper),
                     parabola(tail, gp_Pnt(0, depth, -0.5 * half), bottom, lower), segment(bottom, nose)});
  body.sides = port::edges_where(body.shape, [](const gp_Pnt& p) { return p.X() > -1e-9 && p.Y() > 1.0; });
  return body;
}

// A plate whose far side is one arch of two half parabolas that meet at its middle.
Body arch(double left, double right) {
  const gp_Pnt a(0, 0, 0), b(0, 0, 40), c(0, 20, 40), d(0, 26, 20), e(0, 20, 0);
  Body body = under({segment(a, b), segment(b, c), parabola(c, gp_Pnt(0, 26, 30), d, left),
                     parabola(d, gp_Pnt(0, 26, 10), e, right), segment(e, a)});
  body.sides = port::edges_where(body.shape, [](const gp_Pnt& p) { return p.X() > -1e-9 && p.Y() > 20.5; });
  return body;
}

// The two sides rounded in one contour, from `outer` at its ends to `inner` where they meet,
// level at each: what it takes from the body, below zero where it is not one valid solid.
double taken(const Body& body, double outer, double inner) {
  CHECK(body.sides.size() == 2 && port::valid(body.shape));
  if (body.sides.size() != 2) {
    return -1.0;
  }
  BRepFilletAPI_MakeFillet fillet(body.shape);
  fillet.Add(outer, outer, body.sides.front());
  CHECK(fillet.NbContours() == 1 && fillet.NbEdges(1) == 2);
  if (fillet.NbContours() != 1 || fillet.NbEdges(1) != 2) {
    return -1.0;
  }
  for (int edge = 1; edge <= 2; ++edge) {
    NCollection_Array1<gp_Pnt2d> radii(1, 9);
    for (int k = 0; k <= 8; ++k) {
      const double u = k / 8.0, w = edge == 1 ? u : 1.0 - u; // (w: from an end to the middle)
      radii(k + 1) = gp_Pnt2d(u, outer + (inner - outer) * w * w * (3.0 - 2.0 * w));
    }
    fillet.SetRadius(radii, 1, edge);
  }
  const TopoDS_Shape made = port::built(fillet, "fillet");
  if (!port::valid(made) || port::count_of(made, TopAbs_SOLID) != 1) {
    return -1.0;
  }
  return port::volume_of(body.shape) - port::volume_of(made);
}

void test_radius_at_the_tail_of_a_wing() {
  const double even = taken(wing(kByLength, kByLength), 0.95, 0.01);
  std::printf("wing, by length: %.6f\n", even);
  CHECK(even > 1.0);
  for (const double skew : {0.0, 0.2, 0.55, -0.55}) {
    const double uneven = taken(wing(skew, skew), 0.95, 0.01);
    std::printf("wing, skew %g: %.6f\n", skew, uneven);
    CHECK(std::abs(uneven - even) < 1e-3);
  }
}

void test_radius_at_the_middle_of_an_arch() {
  for (const double inner : {4.0, 1.0}) {
    const double even = taken(arch(kByLength, kByLength), 2.0, inner);
    std::printf("arch, 2 to %g, by length: %.6f\n", inner, even);
    CHECK(even > 1.0);
    for (const double skew : {0.0, 0.55, -0.55}) {
      const double uneven = taken(arch(skew, skew), 2.0, inner);
      std::printf("arch, 2 to %g, skew %g: %.6f\n", inner, skew, uneven);
      CHECK(std::abs(uneven - even) < 1e-3 * even);
    }
  }
}

MITCAD_PORT_TEST("8548", test_radius_at_the_tail_of_a_wing);
MITCAD_PORT_TEST("8548", test_radius_at_the_middle_of_an_arch);

} // namespace
