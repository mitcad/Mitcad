// SPDX-License-Identifier: MIT
// Port patch 6608: the p-curve on a cylinder, a cone or a sphere of a circle
// parallel to the surface's own circles but about another axis.
// ProjLib_Cylinder, ProjLib_Cone and ProjLib_Sphere looked at the direction
// of the circle's axis alone and gave each a straight p-curve along U: with
// the axis 0.017 mm beside the surface's, a line up to 0.017 mm off the
// circle, also where the circle all but touches the surface.
//
// With the patch the line is kept only where it follows the circle, as port
// patch 6423 has it on a torus; else the circle is projected point by point.
// The surface's own circles keep their line, also on a flat cone and near a
// sphere's pole with an error in their height: the line's V, taken from the
// height alone, magnified that error there.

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

enum class Kind { Cylinder, Cone, Sphere };

struct Quadric {
  Kind kind;
  gp_Ax3 frame;
  double angle; // a cone's half angle
};

const char* name_of(Kind kind) {
  return kind == Kind::Cylinder ? "cylinder" : kind == Kind::Cone ? "cone" : "sphere";
}

occ::handle<Geom_Surface> surface_of(const Quadric& quadric) {
  switch (quadric.kind) {
    case Kind::Cylinder:
      return new Geom_CylindricalSurface(quadric.frame, kRadius);
    case Kind::Cone:
      return new Geom_ConicalSurface(quadric.frame, quadric.angle, kRadius);
    case Kind::Sphere:
      break;
  }
  return new Geom_SphericalSurface(quadric.frame, kRadius);
}

// The radius of the surface's own circle at a height, negative past a cone's
// apex.
double radius_at(const Quadric& quadric, double height) {
  switch (quadric.kind) {
    case Kind::Cylinder:
      return kRadius;
    case Kind::Cone:
      return kRadius + height * std::tan(quadric.angle);
    case Kind::Sphere:
      break;
  }
  return std::sqrt(kRadius * kRadius - height * height);
}

gp_Pnt at(const gp_Ax3& frame, double x, double y, double z) {
  return frame.Location().Translated(x * gp_Vec(frame.XDirection()) + y * gp_Vec(frame.YDirection()) +
                                     z * gp_Vec(frame.Direction()));
}

// The distance of a point from the surface; on a cone, from its line on the
// point's own side of the axis, past the apex on the other.
double from_surface(const Quadric& quadric, const gp_Pnt& point) {
  const gp_Vec offset(quadric.frame.Location(), point);
  const double rho =
      std::hypot(offset.Dot(gp_Vec(quadric.frame.XDirection())), offset.Dot(gp_Vec(quadric.frame.YDirection())));
  const double height = offset.Dot(gp_Vec(quadric.frame.Direction()));
  switch (quadric.kind) {
    case Kind::Cylinder:
      return std::abs(rho - kRadius);
    case Kind::Cone: {
      const double signed_rho = radius_at(quadric, height) < 0.0 ? -rho : rho;
      return std::abs((signed_rho - kRadius) * std::cos(quadric.angle) - height * std::sin(quadric.angle));
    }
    case Kind::Sphere:
      break;
  }
  return std::abs(std::hypot(rho, height) - kRadius);
}

// A circle as large as the surface's own at `height`, parallel to it, its
// axis `beside` away from the surface's and its plane `raised` above that
// height; `down` turns it about the opposite direction.
occ::handle<Geom_Circle> flat_circle(const Quadric& quadric, double height, double beside, double raised, bool down) {
  const gp_Ax3& frame = quadric.frame;
  const gp_Pnt centre = at(frame, beside * std::cos(0.7), beside * std::sin(0.7), height + raised);
  const gp_Dir axis = down ? frame.Direction().Reversed() : frame.Direction();
  return new Geom_Circle(gp_Ax2(centre, axis, frame.XDirection()), std::abs(radius_at(quadric, height)));
}

struct Projected {
  bool done = false;
  bool line = false;
  int poles = 0;         // of a B-spline, 0 for another curve
  double over = 0.0;     // the most it lies farther from the circle than the surface does
  double farthest = 0.0; // the circle's largest distance from the surface
};

// The p-curve as the boolean makes it for an edge of tolerance 1e-7, against
// the circle at 41 points with the ends among them.
Projected project(const Quadric& quadric, const occ::handle<Geom_Circle>& circle, double first, double last) {
  Projected result;
  const occ::handle<Geom_Surface> surface = surface_of(quadric);
  double u0 = 0.0, u1 = 0.0, v0 = 0.0, v1 = 0.0;
  surface->Bounds(u0, u1, v0, v1);
  BRepBuilderAPI_MakeFace maker(surface, u0, u1, std::max(v0, -40.0), std::min(v1, 40.0), 1e-7);
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    return result;
  }
  occ::handle<Geom2d_Curve> pcurve;
  double tolerance = 1e-7;
  try {
    OCC_CATCH_SIGNALS
    BOPTools_AlgoTools2D::MakePCurveOnFace(maker.Face(), circle, first, last, pcurve, tolerance);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the p-curve: %s\n", failure.what());
    pcurve.Nullify();
  }
  CHECK(!pcurve.IsNull());
  if (pcurve.IsNull()) {
    return result;
  }
  result.done = true;
  const Geom2dAdaptor_Curve adaptor(pcurve);
  result.line = adaptor.GetType() == GeomAbs_Line;
  result.poles = adaptor.GetType() == GeomAbs_BSplineCurve ? adaptor.NbPoles() : 0;
  for (int i = 0; i <= 40; ++i) {
    const double t = first + (last - first) * i / 40.0;
    const gp_Pnt2d uv = pcurve->Value(t);
    const gp_Pnt point = circle->Value(t);
    const double distance = from_surface(quadric, point);
    const double over = surface->Value(uv.X(), uv.Y()).Distance(point) - distance;
    result.over = i == 0 ? over : std::max(result.over, over);
    result.farthest = std::max(result.farthest, distance);
  }
  return result;
}

gp_Ax3 upright() {
  return gp_Ax3(gp_Pnt(3.0, 4.0, 5.0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0));
}

gp_Ax3 oblique(bool left_handed) {
  gp_Ax3 frame(gp_Pnt(3.0, 4.0, 5.0), gp_Dir(1, 2, 3), gp_Dir(3, 0, -1));
  if (left_handed) {
    frame.YReverse();
  }
  return frame;
}

void check_beside(const Quadric& quadric, double height, double beside, bool down) {
  const occ::handle<Geom_Circle> circle = flat_circle(quadric, height, beside, 0.0, down);
  const double ranges[][2] = {{0.3, 1.5}, {2.0, 3.2}, {3.6, 4.8}, {0.0, 2.0 * kPi}};
  for (const auto& range : ranges) {
    const Projected result = project(quadric, circle, range[0], range[1]);
    if (!result.done) {
      continue;
    }
    std::printf("%s, height %g, axis %g beside%s, %.1f to %.1f: %d poles, %.3e mm over the surface's %.3e\n",
                name_of(quadric.kind), height, beside, down ? ", down" : "", range[0], range[1], result.poles,
                result.over, result.farthest);
    CHECK(result.over < 1e-4);
    CHECK(!result.line);
    // (A whole circle takes more: up to 62 on the cone)
    CHECK(result.poles > 0 && result.poles < (range[1] - range[0] > 6.0 ? 100 : 20));
    // (The circle is as near the surface as the test means)
    CHECK(result.farthest < 1.05 * beside);
  }
}

// About an axis 0.002, 0.017 and 0.2 mm beside the surface's.
void test_circles_about_another_axis() {
  for (const double beside : {0.002, 0.017, 0.2}) {
    for (const double height : {0.0, 5.0}) {
      check_beside({Kind::Cylinder, upright(), 0.0}, height, beside, false);
      check_beside({Kind::Cone, upright(), 0.5}, height, beside, false);
      check_beside({Kind::Sphere, upright(), 0.0}, height, beside, false);
    }
    // Past the cone's apex, on its other sheet
    check_beside({Kind::Cone, upright(), 0.5}, -30.0, beside, false);
  }
  for (const Kind kind : {Kind::Cylinder, Kind::Cone, Kind::Sphere}) {
    check_beside({kind, oblique(false), 0.5}, 5.0, 0.017, true);
    check_beside({kind, oblique(true), 0.5}, 5.0, 0.017, false);
  }
}

// A short arc of a circle of radius 25 that touches the surface's circle of
// 10 from outside: the line went along the far side of the surface, up to 50
// mm off. Two such p-curves on a cylinder made the exact union of
// geometry.suite.boolean's test_join_of_a_pad_flush_with_tangent_walls lose
// 59 mm3.
void test_arc_touching_from_outside() {
  for (const Kind kind : {Kind::Cylinder, Kind::Cone, Kind::Sphere}) {
    const Quadric quadric{kind, upright(), 0.5};
    const double large = 25.0;
    const double apart = kRadius + large;
    const gp_Pnt centre = at(quadric.frame, apart * std::cos(0.7), apart * std::sin(0.7), 0.0);
    const occ::handle<Geom_Circle> circle =
        new Geom_Circle(gp_Ax2(centre, quadric.frame.Direction(), quadric.frame.XDirection()), large);
    const double touching = 0.7 + kPi;
    const Projected result = project(quadric, circle, touching - 1e-3, touching + 1e-3);
    if (!result.done) {
      continue;
    }
    std::printf("%s, an arc of 25 touching from outside: %d poles, %.3e mm over the surface's %.3e\n", name_of(kind),
                result.poles, result.over, result.farthest);
    CHECK(result.over < 1e-4);
    CHECK(!result.line);
    CHECK(result.farthest < 1e-4);
  }
}

void check_own(const Quadric& quadric, double height, double beside, double raised, bool down, double most) {
  const occ::handle<Geom_Circle> circle = flat_circle(quadric, height, beside, raised, down);
  for (const double last : {1.4, 0.2 + 2.0 * kPi}) {
    const Projected result = project(quadric, circle, 0.2, last);
    if (!result.done) {
      continue;
    }
    std::printf("%s, own circle at %.9g, axis %g beside, %g raised%s, to %.1f: %s, %.3e mm over the surface's %.3e\n",
                name_of(quadric.kind), height, beside, raised, down ? ", down" : "", last,
                result.line ? "a line" : "no line", result.over, result.farthest);
    CHECK(result.line);
    CHECK(result.over < most);
  }
}

// About the surface's own axis, on it or a little above: a line, no more than
// 1e-7 mm farther from the circle than the surface.
void test_own_circles_keep_their_line() {
  for (const double raised : {0.0, 1e-7, -1e-5}) {
    for (const double height : {0.0, 5.0, -8.0}) {
      check_own({Kind::Cylinder, upright(), 0.0}, height, 0.0, raised, false, 1e-7);
      check_own({Kind::Cone, upright(), 0.5}, height, 0.0, raised, false, 1e-7);
      check_own({Kind::Sphere, upright(), 0.0}, height, 0.0, raised, false, 1e-7);
    }
    check_own({Kind::Cone, upright(), 0.5}, -30.0, 0.0, raised, false, 1e-7);
  }
  for (const Kind kind : {Kind::Cylinder, Kind::Cone, Kind::Sphere}) {
    check_own({kind, oblique(false), 0.5}, 5.0, 0.0, 0.0, true, 1e-7);
    check_own({kind, oblique(true), 0.5}, 5.0, 0.0, 0.0, false, 1e-7);
  }
  // Where the height alone gives no V: a cone 0.001 rad from flat (1e-6 mm
  // of height are 1e-3 mm along it), and circles of the sphere beside its
  // pole, the last one above it
  check_own({Kind::Cone, upright(), 0.5 * kPi - 1e-3}, 0.0, 0.0, 1e-6, false, 1e-7);
  check_own({Kind::Sphere, upright(), 0.0}, kRadius * std::cos(1e-3), 0.0, 1e-7, false, 1e-7);
  check_own({Kind::Sphere, upright(), 0.0}, kRadius * std::cos(1e-4), 0.0, 1e-7, false, 1e-7);
  // The axis off by a rounding error's size, less than the 1e-4 mm allowed
  for (const Kind kind : {Kind::Cylinder, Kind::Cone, Kind::Sphere}) {
    check_own({kind, upright(), 0.5}, 5.0, 1e-5, 0.0, false, 1e-4);
  }
}

} // namespace

MITCAD_PORT_TEST("6608", test_circles_about_another_axis);
MITCAD_PORT_TEST("6608", test_arc_touching_from_outside);
MITCAD_PORT_TEST("6608", test_own_circles_keep_their_line);
