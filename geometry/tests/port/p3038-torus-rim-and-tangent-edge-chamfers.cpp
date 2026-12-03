// SPDX-License-Identifier: MIT
// Port patch 3038: chamfers left by mitcad#2970 (mitcad#3038).
//
// (1) The upper half of a torus of 500 by 0.5 about z: the inner rim of its
// flat face chamfered 0.1 across the face and 0.05 down the tube failed
// ("PerformSurf : Fail of approximation!"). The walk's steps, 22 mm on the
// 499.5 rim, put the straight line between two of its sections 0.12 inside
// the arc, past the middle between the chamfer's contact on the face and
// the second solution of its distance equation in the hole; the
// approximation's section search took that one, and the surface, 0.15 off,
// had no orientation. The section is now solved again from the contacts the
// walked tangents give (a cubic Hermite interpolation).
//
// (2) A chamfer across the tangent edge between a rounding and the face it
// runs into: OCCT took no such edge ("There are no suitable edges for
// chamfer or fillet"); with SetTangentEdges it is taken, the contour of the
// one closed edge closes, and the side the material lies on is found from
// how the faces bend away from their common tangent plane. A cylinder and a
// cone frustum with their top rims rounded, and a sphere cut at z = 720 and
// rounded 96, chamfered on the rounding and past it onto the sphere.
//
// Each result is one valid solid, and what it takes away is the section
// between the bevel's chord and the faces (an arc of the tube, the
// rounding and the sphere, each taken as a polygon of 4000 sides) swept
// round z (Pappus).

#include <cmath>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

using Point = std::pair<double, double>; // (distance from z, z)

// What sweeping the closed polygon round z takes: its area times the path
// of its centroid (Pappus), 2 pi times its first moment about z.
double swept(const std::vector<Point>& polygon) {
  double moment = 0.0;
  for (std::size_t i = 0; i < polygon.size(); ++i) {
    const Point& a     = polygon[i];
    const Point& b     = polygon[(i + 1) % polygon.size()];
    const double cross = a.first * b.second - b.first * a.second;
    moment += (a.first + b.first) * cross;
  }
  return std::abs(2.0 * test::kPi * moment / 6.0);
}

// The arc about c of radius r from angle t0 to t1, appended to `to`.
void append_arc(std::vector<Point>& to, Point c, double r, double t0, double t1) {
  constexpr int kSides = 4000;
  for (int i = 0; i <= kSides; ++i) {
    const double t = t0 + (t1 - t0) * i / kSides;
    to.emplace_back(c.first + r * std::cos(t), c.second + r * std::sin(t));
  }
}

// The planar face of `shape` lying in the plane z = `z`.
TopoDS_Face flat_at(const TopoDS_Shape& shape, double z) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(it.Current()));
    if (surface.GetType() == GeomAbs_Plane && std::abs(surface.Plane().Axis().Direction().Z()) > 1.0 - 1e-9 &&
        std::abs(surface.Plane().Location().Z() - z) < 1e-6) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

// The edges of `shape` in the plane z = `z` whose middle lies at distance
// rho from z (any distance with rho < 0).
std::vector<TopoDS_Edge> edges_at(const TopoDS_Shape& shape, double z, double rho = -1.0) {
  return port::edges_where(shape, [z, rho](const gp_Pnt& m) {
    return std::abs(m.Z() - z) < 1e-6 && (rho < 0.0 || std::abs(std::hypot(m.X(), m.Y()) - rho) < 1e-6);
  });
}

// The chamfer of `edge`, d1 across `face` and d2 across the other face,
// with tangent edges taken or not; a null shape when it fails.
TopoDS_Shape chamfered(const TopoDS_Shape& body, const TopoDS_Edge& edge, const TopoDS_Face& face, double d1,
                       double d2, bool tangent = true) {
  BRepFilletAPI_MakeChamfer chamfer(body);
  chamfer.SetTangentEdges(tangent);
  chamfer.Add(d1, d2, edge, face);
  if (chamfer.NbContours() == 0) {
    return TopoDS_Shape();
  }
  return port::built(chamfer, "chamfer");
}

void check_taken(const char* what, const TopoDS_Shape& body, const TopoDS_Shape& result, double expected) {
  const bool ok = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
  }
  CHECK(ok);
  if (!ok) {
    return;
  }
  const double taken = port::volume_of(body) - port::volume_of(result);
  std::printf("%s: took %.6f, expected %.6f\n", what, taken, expected);
  CHECK(std::abs(taken - expected) <= 1e-4 * expected);
}

// (1) Each rim of the half torus's flat face, and both together.
void test_torus_rims_chamfered() {
  constexpr double kMajor = 500.0, kMinor = 0.5, kAcross = 0.1, kDown = 0.05;
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()), kMajor, kMinor).Shape();
  const TopoDS_Shape box   = BRepPrimAPI_MakeBox(gp_Pnt(-600.0, -600.0, 0.0), 1200.0, 1200.0, 10.0).Shape();
  const TopoDS_Shape half  = BRepAlgoAPI_Common(torus, box).Shape();
  const TopoDS_Face  flat  = flat_at(half, 0.0);
  const std::vector<TopoDS_Edge> inner = edges_at(half, 0.0, kMajor - kMinor);
  const std::vector<TopoDS_Edge> outer = edges_at(half, 0.0, kMajor + kMinor);
  CHECK(!flat.IsNull() && inner.size() == 1 && outer.size() == 1);
  if (flat.IsNull() || inner.size() != 1 || outer.size() != 1) {
    return;
  }
  const double turn = 2.0 * std::asin(kDown / (2.0 * kMinor)); // the chord down the tube
  std::vector<Point> in{{kMajor - kMinor + kAcross, 0.0}};
  append_arc(in, {kMajor, 0.0}, kMinor, test::kPi, test::kPi - turn);
  std::vector<Point> out{{kMajor + kMinor - kAcross, 0.0}};
  append_arc(out, {kMajor, 0.0}, kMinor, 0.0, turn);
  check_taken("inner rim", half, chamfered(half, inner.front(), flat, kAcross, kDown, false), swept(in));
  check_taken("outer rim", half, chamfered(half, outer.front(), flat, kAcross, kDown, false), swept(out));
  BRepFilletAPI_MakeChamfer both(half);
  both.Add(kAcross, kDown, inner.front(), flat);
  both.Add(kAcross, kDown, outer.front(), flat);
  check_taken("both rims", half, port::built(both, "both rims"), swept(in) + swept(out));
}

// (2) A cylinder of 1.5 by 4 rounded 0.15 at its top: the edge between the
// top and the rounding chamfered 0.3 across the top and 0.15 down the
// rounding (a chord: 60 degrees of its arc), and 0.1 both ways; without
// SetTangentEdges the edge is not taken.
void test_cylinder_rounding_chamfered() {
  const TopoDS_Shape cylinder =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()), 1.5, 4.0).Shape();
  const TopoDS_Shape body = port::rounded(cylinder, edges_at(cylinder, 4.0), 0.15);
  CHECK(port::valid(body));
  const TopoDS_Face              top  = flat_at(body, 4.0);
  const std::vector<TopoDS_Edge> edge = edges_at(body, 4.0);
  CHECK(!top.IsNull() && edge.size() == 1);
  if (top.IsNull() || edge.size() != 1) {
    return;
  }
  CHECK(chamfered(body, edge.front(), top, 0.3, 0.15, false).IsNull());
  std::vector<Point> section{{1.05, 4.0}};
  append_arc(section, {1.35, 3.85}, 0.15, test::kPi / 2.0, test::kPi / 2.0 - 2.0 * std::asin(0.5));
  check_taken("cylinder", body, chamfered(body, edge.front(), top, 0.3, 0.15), swept(section));
  std::vector<Point> equal{{1.25, 4.0}};
  append_arc(equal, {1.35, 3.85}, 0.15, test::kPi / 2.0, test::kPi / 2.0 - 2.0 * std::asin(0.1 / 0.3));
  check_taken("cylinder, equal", body, chamfered(body, edge.front(), top, 0.1, 0.1), swept(equal));
}

// A cone frustum of 2 to 1 by 3 rounded 0.1 at its top, chamfered 0.2
// across the top and 0.1 down the rounding.
void test_cone_rounding_chamfered() {
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()), 2.0, 1.0, 3.0).Shape();
  const TopoDS_Shape body = port::rounded(cone, edges_at(cone, 3.0), 0.1);
  CHECK(port::valid(body));
  const TopoDS_Face              top  = flat_at(body, 3.0);
  const std::vector<TopoDS_Edge> edge = edges_at(body, 3.0);
  CHECK(!top.IsNull() && edge.size() == 1);
  if (top.IsNull() || edge.size() != 1) {
    return;
  }
  // The ball's centre: 0.1 below the top and 0.1 inside the side, which
  // leans in by atan(1/3).
  const double lean = std::atan2(1.0, 3.0);
  const Point  centre{1.0 + 0.1 / 3.0 - 0.1 / std::cos(lean), 2.9};
  std::vector<Point> section{{centre.first - 0.2, 3.0}};
  append_arc(section, centre, 0.1, test::kPi / 2.0, test::kPi / 2.0 - 2.0 * std::asin(0.5));
  check_taken("cone", body, chamfered(body, edge.front(), top, 0.2, 0.1), swept(section));
}

// A sphere of 1200 cut at z = 720 (a flat of 960), its rim rounded with 96
// (the rounding spans 55.6 degrees, a chord of 89.5): chamfered 192 across
// the flat and 60 down the rounding, and 96 down, which reaches past the
// rounding onto the sphere.
void test_sphere_rounding_chamfered() {
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, 0.0), 1200.0).Shape();
  const TopoDS_Shape box    = BRepPrimAPI_MakeBox(gp_Pnt(-1300.0, -1300.0, -1300.0), 2600.0, 2600.0, 2020.0).Shape();
  const TopoDS_Shape cap    = BRepAlgoAPI_Common(sphere, box).Shape();
  const TopoDS_Shape body   = port::rounded(cap, edges_at(cap, 720.0), 96.0);
  CHECK(port::valid(body));
  const TopoDS_Face              top  = flat_at(body, 720.0);
  const std::vector<TopoDS_Edge> edge = edges_at(body, 720.0);
  CHECK(!top.IsNull() && edge.size() == 1);
  if (top.IsNull() || edge.size() != 1) {
    return;
  }
  const Point centre{std::sqrt(1104.0 * 1104.0 - 624.0 * 624.0), 624.0}; // the ball's
  const Point rim{centre.first, 720.0};
  std::vector<Point> on{{rim.first - 192.0, 720.0}};
  append_arc(on, centre, 96.0, test::kPi / 2.0, test::kPi / 2.0 - 2.0 * std::asin(60.0 / 192.0));
  check_taken("sphere, on the rounding", body, chamfered(body, edge.front(), top, 192.0, 60.0), swept(on));
  // Past the rounding: its contact with the sphere, then the point of the
  // sphere 96 from the rim (bisection along the sphere's meridian).
  const double contact = std::atan2(centre.second, centre.first);
  double       lo = 0.0, hi = contact;
  for (int i = 0; i < 200; ++i) {
    const double mid = 0.5 * (lo + hi);
    if (std::hypot(1200.0 * std::cos(mid) - rim.first, 1200.0 * std::sin(mid) - rim.second) > 96.0) {
      lo = mid;
    } else {
      hi = mid;
    }
  }
  const double       end = std::atan2(1200.0 * std::sin(contact) - centre.second,
                                      1200.0 * std::cos(contact) - centre.first);
  std::vector<Point> past{{rim.first - 192.0, 720.0}};
  append_arc(past, centre, 96.0, test::kPi / 2.0, end);
  append_arc(past, {0.0, 0.0}, 1200.0, contact, 0.5 * (lo + hi));
  check_taken("sphere, past the rounding", body, chamfered(body, edge.front(), top, 192.0, 96.0), swept(past));
}

} // namespace

MITCAD_PORT_TEST("3038", test_torus_rims_chamfered);
MITCAD_PORT_TEST("3038", test_cylinder_rounding_chamfered);
MITCAD_PORT_TEST("3038", test_cone_rounding_chamfered);
MITCAD_PORT_TEST("3038", test_sphere_rounding_chamfered);
