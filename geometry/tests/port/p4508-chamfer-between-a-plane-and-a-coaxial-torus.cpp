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
//
// The joined cut (ChFi3d_JoinedCut, mitcad#4645): the slab with a notch
// whose wall is extruded along z from a profile of degree 5 in two pieces, a
// curve and a straight line tangent to it at a knot of multiplicity 5, the
// parameter running ten times as fast on the line (as a fitted curve
// continued by a line). The chamfer's cone ends on that wall, and its cut
// crosses the knot: GeomInt gives it in two lines meeting there.
// ChFi3d_ComputeCurves took neither and walked the cut, and the walk's smooth
// approximation missed the knot: the cut 3.9e-3 mm off the wall for an equal
// distance 1 and 0.038 mm for 1.6 at 40 degrees, the corners' vertices as
// loose. Joined, the cut lies on the cone and the wall within 1e-5.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <ElSLib.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_List.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Cone.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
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

// The notch wall's profile in the top's plane: degree 5, a curve (its first
// span) and a straight line (its second) tangent at the knot 1 of
// multiplicity 5 at (25.5, 0), the line's poles ten times as far apart as the
// curve's last two: the parameter runs ten times as fast on the line.
occ::handle<Geom_BSplineCurve> wall_profile() {
  const gp_XY knot(25.5, 0.0);
  const gp_XY along = gp_XY(1.0, 0.2) / std::hypot(1.0, 0.2);
  NCollection_Array1<gp_Pnt> poles(1, 11);
  const gp_XY curve[] = {gp_XY(18.0, -2.5), gp_XY(20.5, -1.8), gp_XY(22.5, -1.0), gp_XY(24.9, -0.2),
                         knot - along * 0.1};
  for (int i = 0; i < 5; ++i) {
    poles(i + 1) = gp_Pnt(curve[i].X(), curve[i].Y(), kTop);
  }
  for (int i = 0; i < 6; ++i) {
    const gp_XY p = knot + along * static_cast<double>(i);
    poles(i + 6) = gp_Pnt(p.X(), p.Y(), kTop);
  }
  NCollection_Array1<double> knots(1, 3);
  NCollection_Array1<int> mults(1, 3);
  knots(1) = 0.0;
  knots(2) = 1.0;
  knots(3) = 2.0;
  mults(1) = 6;
  mults(2) = 5;
  mults(3) = 6;
  return new Geom_BSplineCurve(poles, knots, mults, 5);
}

// The convex slab of the tests above, turned so that the torus's seam lies
// away from the notch, with the notch cut: a prism from the top down to the
// bottom (so that the wall's edge on the top is the profile itself) over the
// profile closed by three lines on its side away from the axis.
TopoDS_Shape notched_slab(const occ::handle<Geom_BSplineCurve>& profile) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 0.75 * test::kPi);
  const TopoDS_Shape body = BRepBuilderAPI_Transform(slab(false), turn, true).Shape();
  const gp_Pnt start = profile->StartPoint();
  const gp_Pnt end = profile->EndPoint();
  BRepBuilderAPI_MakePolygon closing(end, gp_Pnt(end.X(), -12.0, kTop), gp_Pnt(start.X(), -12.0, kTop), start);
  BRepBuilderAPI_MakeWire wire(BRepBuilderAPI_MakeEdge(profile).Edge());
  wire.Add(closing.Wire());
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape notch = BRepPrimAPI_MakePrism(base, gp_Vec(0.0, 0.0, kBottom - kTop)).Shape();
  return BRepAlgoAPI_Cut(body, notch).Shape();
}

void check_joined_cut(Kind kind) {
  std::printf("the cone's cut by a wall extruded from a profile in two pieces, %s\n",
              kind == Kind::Equal ? "an equal distance 1" : "1.6 on the top at 40 degrees");
  const occ::handle<Geom_BSplineCurve> profile = wall_profile();
  const TopoDS_Shape body = notched_slab(profile);
  CHECK(port::valid(body) && port::count_of(body, TopAbs_SOLID) == 1);
  const double body_tolerance = port::max_tolerance(body);
  std::printf("  the body's largest tolerance %.2e\n", body_tolerance);
  CHECK(body_tolerance < 1e-4);
  const double re = edge_radius();
  // The top's outer circle, in two arcs (the torus's seam splits it), one
  // tangent chain: one of them chamfered.
  const std::vector<TopoDS_Edge> edges = port::edges_where(body, [re](const gp_Pnt& p) {
    return std::abs(p.Z() - kTop) < 1e-9 && std::abs(std::hypot(p.X(), p.Y()) - re) < 1e-6;
  });
  CHECK(!edges.empty());
  TopoDS_Face top;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface s(TopoDS::Face(f.Current()));
    if (s.GetType() == GeomAbs_Plane && std::abs(s.Plane().Location().Z() - kTop) < 1e-9 &&
        s.Plane().Axis().Direction().IsParallel(gp_Dir(0.0, 0.0, 1.0), 1e-12)) {
      top = TopoDS::Face(f.Current());
    }
  }
  CHECK(!top.IsNull());
  if (edges.empty() || top.IsNull()) {
    return;
  }
  BRepFilletAPI_MakeChamfer chamfer(body);
  if (kind == Kind::Equal) {
    chamfer.Add(1.0, edges[0]);
  } else {
    chamfer.AddDA(1.6, 40.0 * test::kPi / 180.0, edges[0], top);
  }
  const TopoDS_Shape result = port::built(chamfer, "chamfer");
  CHECK(port::valid(result));
  if (!port::valid(result)) {
    return;
  }
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);

  // The cut: the edge between a cone and the wall.
  NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher> faces_of;
  TopExp::MapShapesAndAncestors(result, TopAbs_EDGE, TopAbs_FACE, faces_of);
  int cuts = 0;
  for (int i = 1; i <= faces_of.Extent(); ++i) {
    TopoDS_Face cone_face;
    TopoDS_Face wall_face;
    for (const TopoDS_Shape& f : faces_of(i)) {
      const BRepAdaptor_Surface s(TopoDS::Face(f));
      if (s.GetType() == GeomAbs_Cone) {
        cone_face = TopoDS::Face(f);
      } else if (s.GetType() == GeomAbs_SurfaceOfExtrusion) {
        wall_face = TopoDS::Face(f);
      }
    }
    if (cone_face.IsNull() || wall_face.IsNull()) {
      continue;
    }
    ++cuts;
    const TopoDS_Edge& cut = TopoDS::Edge(faces_of.FindKey(i));
    const gp_Cone cone = BRepAdaptor_Surface(cone_face).Cone();
    const occ::handle<Geom_Surface> wall = BRep_Tool::Surface(wall_face);
    double first = 0.0, last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(cut, first, last);
    CHECK(!curve.IsNull() && !wall.IsNull());
    if (curve.IsNull() || wall.IsNull()) {
      continue;
    }
    // Its ends on either side of the knot: the cut crosses it.
    const auto profile_parameter = [&profile](const gp_Pnt& p) {
      GeomAPI_ProjectPointOnCurve on(gp_Pnt(p.X(), p.Y(), kTop), profile);
      return on.NbPoints() > 0 ? on.LowerDistanceParameter() : -1.0;
    };
    const double u0 = profile_parameter(curve->Value(first));
    const double u1 = profile_parameter(curve->Value(last));
    std::printf("  the cut's ends at the profile's parameters %.4f and %.4f (its knot 1)\n", u0, u1);
    CHECK(std::min(u0, u1) > 0.0 && std::min(u0, u1) < 1.0 && std::max(u0, u1) > 1.0);
    double off_cone = 0.0;
    double off_wall = 0.0;
    const int n = 40;
    for (int k = 0; k <= n; ++k) {
      const gp_Pnt p = curve->Value(first + (last - first) * k / n);
      double u = 0.0, v = 0.0;
      ElSLib::Parameters(cone, p, u, v);
      off_cone = std::max(off_cone, ElSLib::Value(u, v, cone).Distance(p));
      GeomAPI_ProjectPointOnSurf on(p, wall);
      off_wall = std::max(off_wall, on.NbPoints() > 0 ? on.LowerDistance() : 1.0);
    }
    std::printf("  the cut off the cone %.2e, off the wall %.2e, its tolerance %.2e\n", off_cone, off_wall,
                BRep_Tool::Tolerance(cut));
    CHECK(off_cone < 1e-5);
    CHECK(off_wall < 1e-5);
    CHECK(BRep_Tool::Tolerance(cut) < 1e-4);
    // Its corners as tight as the body's edges they end.
    for (TopExp_Explorer v(cut, TopAbs_VERTEX); v.More(); v.Next()) {
      const double t = BRep_Tool::Tolerance(TopoDS::Vertex(v.Current()));
      std::printf("  a corner's tolerance %.2e\n", t);
      CHECK(t <= std::max(1e-5, 1.5 * body_tolerance));
    }
  }
  CHECK(cuts == 1);
}

void test_cone_cut_by_a_wall_in_pieces_is_joined() {
  check_joined_cut(Kind::Equal);
  check_joined_cut(Kind::DistanceAngle);
}

} // namespace

MITCAD_PORT_TEST("4508", test_chamfer_on_a_convex_torus_is_a_cone);
MITCAD_PORT_TEST("4508", test_chamfer_on_a_concave_torus_is_a_cone);
MITCAD_PORT_TEST("4508", test_cone_cut_by_a_wall_in_pieces_is_joined);
