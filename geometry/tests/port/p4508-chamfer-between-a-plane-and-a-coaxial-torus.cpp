// SPDX-License-Identifier: MIT
// Port patch 4508: the chamfer of a circle where a plane meets a torus about
// the axis the plane is perpendicular to is a cone about that axis
// (ChFiKPart_MakeChamferCoaxial). Before, OCCT had analytic chamfers only
// between a plane and a plane, a cylinder or a cone; between a plane and a
// torus it walked the bevel and approximated it by a B-spline surface, where
// the .f3d files store the exact cone (mitcad#4508: a plate's end caps
// chamfered along its toroidal rim, the rounding of the chamfer's edges
// after it then slow and failing on the approximation).
//
// A slab 3.5 thick (z from -4 to -0.5) bounded by a torus about the z axis
// (major radius 15, minor 11): the slab's part inside the torus's tube (the
// tube convex from the body) and an annulus with the tube cut out of it (the
// tube concave from the body). The top's circle where it meets the torus
// chamfered with an equal distance, two distances and a distance on the top
// with an angle: one valid solid with one new face, a cone about the z axis
// through the contacts the walk defines (the points of the faces at the
// distances, as chords from the edge, in the meridian; for the angle, the
// point of the torus on the line from the top's contact at the angle to the
// top), and the material taken away exactly the region between the edge,
// the two contacts and the torus's arc swept about the axis (Pappus).
// The slab lies below the torus's equator, which is its surface's v seam:
// a body reaching across it has its toroidal band split there into two
// faces (the boolean splits a face at its surface's seam), and a contact
// past that split lies on the other face, which the analytic chamfer does
// not take (the walk builds it, as before).

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <ElSLib.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cone.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_XY.hxx>

#include "port_test.hpp"

namespace {

constexpr double kMajor = 15.0;
constexpr double kMinor = 11.0;
constexpr double kTop = -0.5;
constexpr double kBottom = -4.0;

// The slab inside the torus's tube (convex) or the annulus from radius 20 to
// 30 with the tube cut out (concave).
TopoDS_Shape slab(bool concave) {
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), kMajor, kMinor).Shape();
  if (!concave) {
    const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, -30.0, kBottom), 60.0, 60.0, kTop - kBottom).Shape();
    return BRepAlgoAPI_Common(torus, box).Shape();
  }
  const gp_Ax2 base(gp_Pnt(0.0, 0.0, kBottom), gp_Dir(0.0, 0.0, 1.0));
  const TopoDS_Shape annulus = BRepAlgoAPI_Cut(BRepPrimAPI_MakeCylinder(base, 30.0, kTop - kBottom).Shape(),
                                               BRepPrimAPI_MakeCylinder(base, 20.0, kTop - kBottom).Shape())
                                   .Shape();
  return BRepAlgoAPI_Cut(annulus, torus).Shape();
}

// The edge's radius: the top's circle on the torus's outer side.
double edge_radius() { return kMajor + std::sqrt(kMinor * kMinor - kTop * kTop); }

// The point of the torus's tube circle (in the meridian (rho, z)) at the
// chord d from E, below the top.
gp_XY tube_at_chord(const gp_XY& e, double d) {
  const gp_XY c(kMajor, 0.0);
  const gp_XY ec = c - e;
  const double a = ec.Modulus();
  const gp_XY ex = ec / a;
  const gp_XY ey(-ex.Y(), ex.X());
  const double x = (d * d - kMinor * kMinor + a * a) / (2.0 * a);
  const double h = std::sqrt(d * d - x * x);
  const gp_XY p1 = e + ex * x + ey * h;
  const gp_XY p2 = e + ex * x - ey * h;
  return p1.Y() < p2.Y() ? p1 : p2;
}

// The point where the ray from a along w first meets the tube circle.
gp_XY tube_along(const gp_XY& a, const gp_XY& w) {
  const gp_XY ca = a - gp_XY(kMajor, 0.0);
  const double b = w.Dot(ca);
  const double c = ca.SquareModulus() - kMinor * kMinor;
  const double s = -b - std::sqrt(b * b - c);
  return a + w * (s > 0.0 ? s : -b + std::sqrt(b * b - c));
}

// The volume the region P1 - E - (the tube's arc) - P2 sweeps about the
// axis: 2 pi times the integral of rho over it, by Green's theorem the
// integral of rho^2 / 2 dz round its boundary.
double swept_volume(const gp_XY& p1, const gp_XY& e, const gp_XY& p2) {
  const auto segment = [](const gp_XY& a, const gp_XY& b) {
    const double dr = b.X() - a.X();
    const double dz = b.Y() - a.Y();
    return 0.5 * dz * (a.X() * a.X() + a.X() * dr + dr * dr / 3.0);
  };
  double integral = segment(p1, e) + segment(p2, p1);
  const gp_XY c(kMajor, 0.0);
  const double t0 = std::atan2(e.Y() - c.Y(), e.X() - c.X());
  double t1 = std::atan2(p2.Y() - c.Y(), p2.X() - c.X());
  if (t1 - t0 > test::kPi) {
    t1 -= 2.0 * test::kPi;
  } else if (t0 - t1 > test::kPi) {
    t1 += 2.0 * test::kPi;
  }
  const int n = 4000; // Simpson's rule along the arc from E to P2
  double arc = 0.0;
  for (int i = 0; i <= n; ++i) {
    const double t = t0 + (t1 - t0) * i / n;
    const double rho = c.X() + kMinor * std::cos(t);
    const double dz = kMinor * std::cos(t) * (t1 - t0) / n;
    const double w = (i == 0 || i == n) ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    arc += w * 0.5 * rho * rho * dz;
  }
  integral += arc / 3.0;
  return 2.0 * test::kPi * std::abs(integral);
}

enum class Kind { Equal, TwoDistances, DistanceAngle };

void check_chamfer(bool concave, Kind kind) {
  const char* names[] = {"an equal distance", "two distances", "a distance and an angle"};
  std::printf("%s torus, %s\n", concave ? "concave" : "convex", names[static_cast<int>(kind)]);
  const TopoDS_Shape body = slab(concave);
  CHECK(port::valid(body) && port::count_of(body, TopAbs_SOLID) == 1);
  const double re = edge_radius();
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [re](const gp_Pnt& p) {
    return std::abs(p.Z() - kTop) < 1e-9 && std::abs(std::hypot(p.X(), p.Y()) - re) < 1e-6;
  });
  CHECK(edges.size() == 1);
  if (edges.size() != 1) {
    return;
  }
  TopoDS_Face top;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface s(TopoDS::Face(f.Current()));
    if (s.GetType() == GeomAbs_Plane && std::abs(s.Plane().Location().Z() - kTop) < 1e-9) {
      top = TopoDS::Face(f.Current());
    }
  }
  CHECK(!top.IsNull());

  // The contacts in the meridian: the top's at the distance into the top
  // (towards the material), the torus's below the edge.
  const gp_XY e(re, kTop);
  const double inward = concave ? 1.0 : -1.0;
  BRepFilletAPI_MakeChamfer chamfer(body);
  gp_XY p1;
  gp_XY p2;
  const double angle = 40.0 * test::kPi / 180.0;
  switch (kind) {
  case Kind::Equal:
    chamfer.Add(1.0, edges[0]);
    p1 = gp_XY(re + inward * 1.0, kTop);
    p2 = tube_at_chord(e, 1.0);
    break;
  case Kind::TwoDistances:
    chamfer.Add(1.2, 0.8, edges[0], top);
    p1 = gp_XY(re + inward * 1.2, kTop);
    p2 = tube_at_chord(e, 0.8);
    break;
  case Kind::DistanceAngle:
    chamfer.AddDA(1.6, angle, edges[0], top);
    p1 = gp_XY(re + inward * 1.6, kTop);
    p2 = tube_along(p1, gp_XY(-inward * std::cos(angle), -std::sin(angle)));
    break;
  }
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  CHECK(port::valid(result));
  if (!port::valid(result)) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 1);

  // One cone about the z axis through both contacts.
  int cones = 0;
  for (TopExp_Explorer f(result, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface s(TopoDS::Face(f.Current()));
    if (s.GetType() != GeomAbs_Cone) {
      continue;
    }
    ++cones;
    const gp_Cone cone = s.Cone();
    CHECK(cone.Axis().Direction().IsParallel(gp_Dir(0.0, 0.0, 1.0), 1e-12));
    CHECK(std::hypot(cone.Location().X(), cone.Location().Y()) < 1e-9);
    for (const gp_XY& p : {p1, p2}) {
      const gp_Pnt point(p.X(), 0.0, p.Y());
      double u = 0.0, v = 0.0;
      ElSLib::Parameters(cone, point, u, v);
      const double off = ElSLib::Value(u, v, cone).Distance(point);
      std::printf("  contact (%.6f, %.6f) off the cone %.2e\n", p.X(), p.Y(), off);
      CHECK(off < 1e-9);
    }
  }
  CHECK(cones == 1);

  const double taken = port::volume_of(body) - port::volume_of(result);
  const double expected = swept_volume(p1, e, p2);
  std::printf("  taken away %.9f, swept %.9f\n", taken, expected);
  CHECK(std::abs(taken - expected) <= 1e-6 * expected);
}

void test_chamfer_on_a_convex_torus_is_a_cone() {
  check_chamfer(false, Kind::Equal);
  check_chamfer(false, Kind::TwoDistances);
  check_chamfer(false, Kind::DistanceAngle);
}

void test_chamfer_on_a_concave_torus_is_a_cone() {
  check_chamfer(true, Kind::Equal);
  check_chamfer(true, Kind::TwoDistances);
  check_chamfer(true, Kind::DistanceAngle);
}

} // namespace

MITCAD_PORT_TEST("4508", test_chamfer_on_a_convex_torus_is_a_cone);
MITCAD_PORT_TEST("4508", test_chamfer_on_a_concave_torus_is_a_cone);
