// SPDX-License-Identifier: MIT
// Port patch 4679: the walked pieces of an open constant rounding between
// surfaces of revolution about one axis (a plane perpendicular to it, a
// cylinder, a cone, a torus about it), whose contacts are circles about the
// axis, are the torus about the circle of the ball's centres (mitcad#4679).
// Port patch 4174 makes this so for a closed rim walked in one piece; a
// stripe with ends, or one walked in several pieces, stayed the walk's
// approximation (a B-spline surface). A tangent chain of several edges is
// walked as one stripe, and its pieces along circles between such faces were
// approximated where the stored designs have the tori (mitcad#4679: a
// plate's rim rounding along a chain of nine edges, two of them arcs between
// a cone and a torus about one axis; the rounding of the short edges beside
// it afterwards left the body open on the approximations). The ball's
// centre is found exactly on the faces' profiles in the meridian (a line
// for the plane, a circle for the torus), so the torus has the exact radii.
//
// A slab (z from -4 to -0.5) inside the tube of a torus about the z axis
// (radii 15 and 11), its half y >= 0: the top's outer and inner rims are
// half circles ending on the plane y = 0. Each rim rounded with 1 alone:
// the ball touches the top (its centre at z = -1.5) and the torus from
// inside the tube (its centre at 10 from the tube's), so the rounding is the
// torus of radii 15 +- sqrt(97.75) and 1 about z at z = -1.5, and it takes
// the meridian region between the rim, the two contacts and the ball's arc
// turned half round z (Pappus). Then the half slab with its two end
// sections extruded 10 along -y: the outer rim goes on in straight edges
// tangent to it, and the chain line, arc, line rounded with 1 has the same
// torus between two analytic cylinders, taking that region turned half
// round z and extruded twice 10. In each case the fillet's history has the
// rounded edges generate the torus face.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <Geom_ToroidalSurface.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi    = 3.14159265358979323846;
constexpr double kMajor = 15.0;
constexpr double kMinor = 11.0;
constexpr double kTop   = -0.5;
constexpr double kR     = 1.0; // the rounding's radius

// The half slab inside the torus's tube, y >= 0.
TopoDS_Shape half_slab() {
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(gp_Ax2(gp::Origin(), gp::DZ()), kMajor, kMinor).Shape();
  const TopoDS_Shape box   = BRepPrimAPI_MakeBox(gp_Pnt(-30.0, 0.0, -4.0), 60.0, 30.0, kTop + 4.0).Shape();
  return BRepAlgoAPI_Common(torus, box).Shape();
}

// The half slab with its two end sections (its faces on y = 0) extruded 10
// along -y, the top one face.
TopoDS_Shape stadium() {
  const TopoDS_Shape slab = half_slab();
  TopoDS_Shape       body = slab;
  for (TopExp_Explorer f(slab, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane || !surface.Plane().Axis().Direction().IsParallel(gp::DY(), 1e-12) ||
        std::abs(surface.Plane().Location().Y()) > 1e-9) {
      continue;
    }
    body = BRepAlgoAPI_Fuse(body, BRepPrimAPI_MakePrism(face, gp_Vec(0.0, -10.0, 0.0)).Shape()).Shape();
  }
  ShapeUpgrade_UnifySameDomain unify(body, true, true, false);
  unify.Build();
  return unify.Shape();
}

// The top's rim edges at the distance rho from z (an arc's middle point, or
// a line's at that x).
std::vector<TopoDS_Edge> rim(const TopoDS_Shape& body, double rho) {
  return port::edges_where(body, [rho](const gp_Pnt& p) {
    return std::abs(p.Z() - kTop) < 1e-7 &&
           (std::abs(std::hypot(p.X(), p.Y()) - rho) < 1e-6 || (p.Y() < 0.0 && std::abs(std::abs(p.X()) - rho) < 1e-6));
  });
}

occ::handle<Geom_Surface> basis_of(const TopoDS_Face& face) {
  occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  if (const occ::handle<Geom_RectangularTrimmedSurface> trimmed =
        occ::down_cast<Geom_RectangularTrimmedSurface>(surface)) {
    surface = trimmed->BasisSurface();
  }
  return surface;
}

// The faces on a torus of minor radius kR about z with its tube centres at
// z = -1.5: their number, the major radius of the last one; and the number
// of B-spline faces.
int tori(const TopoDS_Shape& shape, double& major, int& bsplines) {
  int count = 0;
  bsplines  = 0;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const occ::handle<Geom_Surface> surface = basis_of(TopoDS::Face(f.Current()));
    if (surface->DynamicType() == STANDARD_TYPE(Geom_BSplineSurface)) {
      ++bsplines;
    }
    const occ::handle<Geom_ToroidalSurface> torus = occ::down_cast<Geom_ToroidalSurface>(surface);
    if (torus.IsNull() || std::abs(torus->MinorRadius() - kR) > 1e-9) {
      continue;
    }
    const gp_Ax3& axes = torus->Position();
    if (!axes.Direction().IsParallel(gp::DZ(), 1e-9) || std::abs(axes.Location().X()) > 1e-7 ||
        std::abs(axes.Location().Y()) > 1e-7 || std::abs(axes.Location().Z() - (kTop - kR)) > 1e-6) {
      continue;
    }
    major = torus->MajorRadius();
    ++count;
  }
  return count;
}

// A point of the meridian: distance from z, z.
using Point = std::pair<double, double>;

// The arc about c of radius r from angle t0 to t1, appended to `to`.
void append_arc(std::vector<Point>& to, Point c, double r, double t0, double t1) {
  constexpr int kSides = 4000;
  for (int i = 0; i <= kSides; ++i) {
    const double t = t0 + (t1 - t0) * i / kSides;
    to.emplace_back(c.first + r * std::cos(t), c.second + r * std::sin(t));
  }
}

// The closed polygon's area and the distance of its centroid from z.
void area_and_centroid(const std::vector<Point>& polygon, double& area, double& rho) {
  double a = 0.0, moment = 0.0;
  for (std::size_t i = 0; i < polygon.size(); ++i) {
    const Point& p     = polygon[i];
    const Point& q     = polygon[(i + 1) % polygon.size()];
    const double cross = p.first * q.second - q.first * p.second;
    a += cross;
    moment += (p.first + q.first) * cross;
  }
  area = 0.5 * a;
  rho  = moment / (6.0 * area);
  area = std::abs(area);
}

// The meridian region the rounding of the outer (sense 1) or inner (sense
// -1) rim takes, and the torus's major radius.
std::vector<Point> taken_region(double sense, double& major) {
  const double rhoE = kMajor + sense * std::sqrt(kMinor * kMinor - kTop * kTop);
  const double d    = kMinor - kR; // the ball's centre from the tube's
  const double zc   = kTop - kR;
  major             = kMajor + sense * std::sqrt(d * d - zc * zc);
  const Point c{kMajor, 0.0};
  const Point C{major, zc};
  // The angles about the tube's centre of the rim and of the contact on the
  // torus (on the line from the tube's centre through the ball's).
  const double tE = std::atan2(kTop, rhoE - kMajor);
  const double tT = std::atan2(zc, C.first - kMajor);
  std::vector<Point> region{{major, kTop}};
  append_arc(region, c, kMinor, tE, tT);
  // The ball's arc from the torus's contact to the top's, on the rim's side.
  const double tUp = sense > 0.0 ? kPi / 2.0 : -3.0 * kPi / 2.0;
  append_arc(region, C, kR, tT, tUp);
  return region;
}

void check(const char* what, const TopoDS_Shape& body, const TopoDS_Shape& result, double sense, double extruded,
           int added) {
  double                   major  = 0.0;
  const std::vector<Point> region = taken_region(sense, major);
  double                   area = 0.0, rho = 0.0;
  area_and_centroid(region, area, rho);
  const double expected = kPi * area * rho + extruded * area;
  const bool   ok       = !result.IsNull() && port::valid(result) && port::count_of(result, TopAbs_SOLID) == 1;
  if (!ok) {
    std::printf("%s: not one valid solid\n", what);
  }
  CHECK(ok);
  if (!ok) {
    return;
  }
  double       found    = 0.0;
  int          bsplines = 0;
  const int    count    = tori(result, found, bsplines);
  const double taken    = port::volume_of(body) - port::volume_of(result);
  std::printf("%s: %d torus faces, major radius %.9f (exact %.9f), B-spline faces %d, faces %d (before %d), "
              "takes %.7f (exact %.7f), tolerance %.1e\n",
              what, count, found, major, bsplines, port::count_of(result, TopAbs_FACE),
              port::count_of(body, TopAbs_FACE), taken, expected, port::max_tolerance(result));
  CHECK(count == 1);
  // (The ball's centre exact on the faces' profiles: the walk's fit alone
  // was a few 1e-6 off.)
  CHECK(std::abs(found - major) <= 1e-7);
  CHECK(bsplines == 0);
  CHECK(port::count_of(result, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + added);
  CHECK(std::abs(taken - expected) <= 1e-5 * expected);
}

// The history of the fillet that rounded the edges: each rounded edge
// generated the torus face. (The torus is a surface of its own in the
// fillet's data structure; the history pointed at the walked surface and the
// edges generated nothing, so that the rounding over slot mouths, port patch
// 1210, found no blend to prolong.)
void check_history(const char* what, BRepFilletAPI_MakeFillet& fillet, const std::vector<TopoDS_Edge>& edges) {
  // (The distinct torus faces: an edge next to the arc may list it too.)
  std::vector<TopoDS_Shape> generated;
  for (const TopoDS_Edge& edge : edges) {
    for (const TopoDS_Shape& shape : fillet.Generated(edge)) {
      if (shape.ShapeType() != TopAbs_FACE ||
          occ::down_cast<Geom_ToroidalSurface>(basis_of(TopoDS::Face(shape))).IsNull()) {
        continue;
      }
      bool seen = false;
      for (const TopoDS_Shape& other : generated) {
        seen = seen || other.IsSame(shape);
      }
      if (!seen) {
        generated.push_back(shape);
      }
    }
  }
  std::printf("%s: torus faces generated by the rounded edges %d\n", what, static_cast<int>(generated.size()));
  CHECK(generated.size() == 1);
}

// The edges rounded with kR, the result and the fillet's history checked.
void check_rounding(const char* what, const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& edges, double sense,
                    double extruded, int added) {
  BRepFilletAPI_MakeFillet fillet(body);
  for (const TopoDS_Edge& edge : edges) {
    fillet.Add(kR, edge);
  }
  const TopoDS_Shape result = port::built(fillet, what);
  check(what, body, result, sense, extruded, added);
  if (!result.IsNull()) {
    check_history(what, fillet, edges);
  }
}

void test_half_rims_rounded_alone() {
  const TopoDS_Shape body = half_slab();
  CHECK(port::valid(body));
  for (const double sense : {1.0, -1.0}) {
    const double                   rho   = kMajor + sense * std::sqrt(kMinor * kMinor - kTop * kTop);
    const std::vector<TopoDS_Edge> edges = rim(body, rho);
    CHECK(edges.size() == 1);
    const char* what = sense > 0.0 ? "half slab, outer rim rounded 1" : "half slab, inner rim rounded 1";
    check_rounding(what, body, edges, sense, 0.0, 1);
  }
}

void test_rim_in_a_chain_with_lines() {
  const TopoDS_Shape body = stadium();
  CHECK(port::valid(body));
  const std::vector<TopoDS_Edge> edges = rim(body, kMajor + std::sqrt(kMinor * kMinor - kTop * kTop));
  CHECK(edges.size() == 3);
  const char* what = "half slab with straight ends, outer chain rounded 1";
  check_rounding(what, body, edges, 1.0, 20.0, 3);
}

} // namespace

MITCAD_PORT_TEST("4679", test_half_rims_rounded_alone);
MITCAD_PORT_TEST("4679", test_rim_in_a_chain_with_lines);
