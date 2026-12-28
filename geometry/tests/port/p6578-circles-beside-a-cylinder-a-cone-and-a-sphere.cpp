// SPDX-License-Identifier: MIT
// Port patch 6578: the p-curve of a circle just beside a cylinder, a cone or
// a sphere. The approximation fits points and tangents; the tangents were the
// surface's at the point under the circle and contradicted the points by the
// distance over the radius, so that a circle 0.017 mm beside a cylinder of
// radius 10 got a p-curve of 1000 pieces, with 7002 poles. With the patch
// they are the derivatives at the circle's own points, as port patch 6423
// takes them beside a torus.

#include <algorithm>
#include <cmath>

#include <BOPTools_AlgoTools2D.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <Geom2dAdaptor_Curve.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_CurveType.hxx>
#include <Geom_Circle.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_SphericalSurface.hxx>
#include <Geom_Surface.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kRadius = 10.0;
constexpr double kConeAngle = 0.5;

enum class Kind { Cylinder, Cone, Sphere };

const Kind kKinds[] = {Kind::Cylinder, Kind::Cone, Kind::Sphere};

const char* name_of(Kind kind) {
  return kind == Kind::Cylinder ? "cylinder" : kind == Kind::Cone ? "cone" : "sphere";
}

occ::handle<Geom_Surface> surface_of(Kind kind, const gp_Ax3& frame) {
  switch (kind) {
    case Kind::Cylinder:
      return new Geom_CylindricalSurface(frame, kRadius);
    case Kind::Cone:
      return new Geom_ConicalSurface(frame, kConeAngle, kRadius);
    case Kind::Sphere:
      break;
  }
  return new Geom_SphericalSurface(frame, kRadius);
}

// A vector and a point given in the surface's frame.
gp_Vec along(const gp_Ax3& frame, double x, double y, double z) {
  return x * gp_Vec(frame.XDirection()) + y * gp_Vec(frame.YDirection()) + z * gp_Vec(frame.Direction());
}

gp_Pnt at(const gp_Ax3& frame, double x, double y, double z) {
  return frame.Location().Translated(along(frame, x, y, z));
}

// The distance of a point from the whole surface.
double from_surface(Kind kind, const gp_Ax3& frame, const gp_Pnt& point) {
  const gp_Vec offset(frame.Location(), point);
  const double rho = std::hypot(offset.Dot(gp_Vec(frame.XDirection())), offset.Dot(gp_Vec(frame.YDirection())));
  const double height = offset.Dot(gp_Vec(frame.Direction()));
  switch (kind) {
    case Kind::Cylinder:
      return std::abs(rho - kRadius);
    case Kind::Cone:
      return std::abs((rho - kRadius) * std::cos(kConeAngle) - height * std::sin(kConeAngle));
    case Kind::Sphere:
      break;
  }
  return std::abs(std::hypot(rho, height) - kRadius);
}

// The axes of a conic about (x, 0, z) in a plane tilted by `tilt` about the
// frame's Y direction.
gp_Ax2 tilted(const gp_Ax3& frame, double x, double z, double tilt) {
  return gp_Ax2(at(frame, x, 0.0, z), gp_Dir(along(frame, -std::sin(tilt), 0.0, std::cos(tilt))),
                gp_Dir(along(frame, std::cos(tilt), 0.0, std::sin(tilt))));
}

// A circle whose largest distance from the surface is |beside|: on a cylinder
// and a cone the surface's own circle, tilted by as much as that takes; on a
// sphere a circle of the sphere that much larger, in a plane tilted by 0.4.
occ::handle<Geom_Circle> circle_beside(Kind kind, const gp_Ax3& frame, double beside) {
  switch (kind) {
    case Kind::Cylinder:
      return new Geom_Circle(tilted(frame, 0.0, 0.0, std::acos(1.0 - std::abs(beside) / kRadius)), kRadius);
    case Kind::Cone:
      return new Geom_Circle(tilted(frame, 0.0, 0.0, beside / (kRadius * std::sin(kConeAngle))), kRadius);
    case Kind::Sphere:
      break;
  }
  const double lift = 3.0;
  const double large = kRadius + beside;
  return new Geom_Circle(tilted(frame, -lift * std::sin(0.4), lift * std::cos(0.4), 0.4),
                         std::sqrt(large * large - lift * lift));
}

// The number of poles of a B-spline p-curve, trimmed or not; 0 for another.
int poles_of(const occ::handle<Geom2d_Curve>& pcurve) {
  const Geom2dAdaptor_Curve adaptor(pcurve);
  return adaptor.GetType() == GeomAbs_BSplineCurve ? adaptor.NbPoles() : 0;
}

// The p-curve as the boolean makes it for an edge of tolerance 1e-7: fewer
// than 20 poles for an arc of 1.2 rad, and point by point no more than 1e-4 mm
// farther from the circle than the surface is.
void check_beside(Kind kind, const gp_Ax3& frame, const char* frame_name, double beside) {
  const occ::handle<Geom_Surface> surface = surface_of(kind, frame);
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  BRepBuilderAPI_MakeFace maker(surface, u0, u1, std::max(v0, -8.0), std::min(v1, 8.0), 1e-7);
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return;
  }
  const occ::handle<Geom_Circle> circle = circle_beside(kind, frame, beside);
  const double ranges[][2] = {{0.3, 1.5}, {2.0, 3.2}, {3.6, 4.8}, {0.0, 2.0 * kPi}};
  for (const auto& range : ranges) {
    occ::handle<Geom2d_Curve> pcurve;
    double tolerance = 1e-7;
    try {
      OCC_CATCH_SIGNALS
      BOPTools_AlgoTools2D::MakePCurveOnFace(maker.Face(), circle, range[0], range[1], pcurve, tolerance);
    } catch (const Standard_Failure& failure) {
      std::fprintf(stderr, "the p-curve: %s\n", failure.what());
      pcurve.Nullify();
    }
    CHECK(!pcurve.IsNull());
    if (pcurve.IsNull()) {
      continue;
    }
    double over = -1.0;
    double farthest = 0.0;
    for (int i = 0; i <= 40; ++i) {
      const double t = range[0] + (range[1] - range[0]) * i / 40.0;
      const gp_Pnt2d uv = pcurve->Value(t);
      const gp_Pnt point = circle->Value(t);
      const double distance = from_surface(kind, frame, point);
      over = std::max(over, surface->Value(uv.X(), uv.Y()).Distance(point) - distance);
      farthest = std::max(farthest, distance);
    }
    std::printf("%s (%s), circle %g beside, %.1f to %.1f: %d poles, %.3e mm over the surface's %.3e\n", name_of(kind),
                frame_name, beside, range[0], range[1], poles_of(pcurve), over, farthest);
    // (A whole circle that lies on the sphere has 58)
    const bool whole = range[1] - range[0] > 6.0;
    CHECK(poles_of(pcurve) > 0 && poles_of(pcurve) < (whole ? 60 : 20));
    CHECK(over < 1e-4);
    // (The circle is as far beside the surface as the test means)
    CHECK(farthest < 1.05 * std::abs(beside) + 1e-9);
  }
}

void test_circles_beside() {
  const gp_Ax3 upright(gp_Pnt(3.0, 4.0, 5.0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0));
  const gp_Ax3 oblique(gp_Pnt(3.0, 4.0, 5.0), gp_Dir(1, 2, 3), gp_Dir(3, 0, -1));
  gp_Ax3 left_handed = oblique;
  left_handed.YReverse();
  for (const Kind kind : kKinds) {
    for (const double beside : {0.0002, -0.0002, 0.017, -0.017}) {
      check_beside(kind, upright, "upright", beside);
    }
    check_beside(kind, oblique, "oblique", 0.017);
    check_beside(kind, left_handed, "left-handed", 0.017);
  }
}

} // namespace

MITCAD_PORT_TEST("6578", test_circles_beside);
