// SPDX-License-Identifier: MIT
// A rounding whose ball rolls off the narrow strip beside its edge, over an
// earlier rounding tangent beyond it, and comes to rest on the hole's wall
// (mitcad#3106).
//
// A ring revolved about z from the section (r, z): (4, 0), (10, 0),
// (10, 3), (5.5, 6), (4, 6): a hole of radius 4, a flat top 1.5 wide and a
// cone from the top's outer rim down to the outer cylinder. The hole's rim
// (r 4, z 6) is rounded with 1 first: the top is left a strip 0.5 wide
// (r 5 to 5.5), going on tangentially into that rounding, which goes on
// tangentially into the hole's wall at z 5. The top's outer rim (r 5.5,
// z 6), convex between the strip and the cone, is then rounded with 2 and
// with 1.8: the rounding reaches 0.61 and 0.55 along the strip, wider than
// it; the ball cannot touch the earlier rounding of radius 1 (it curves
// away faster than the ball) and comes to rest on the hole's wall. In the
// section, the ball's centre lies at r 4 + R and at the radius from the
// cone: z = (31.5 - R (3 + sqrt(29.25))) / 4.5. The strip and the earlier
// rounding are taken away whole and the ring's top comes down to the ball's
// top. The volume taken away is that of the section between the hole's
// wall from the ball's contact up, the earlier rounding's arc, the strip,
// the cone down to the ball's contact and the ball's arc, revolved
// (Pappus: 2 pi times the integral of r over it).
//
// Before, the strip's plane was continued past its far edge and the
// earlier rounding grown out to meet the rounding on it: a valid body, but
// a rounding of another shape (on the reported design 2 mm³ taken away
// where the file takes 53).
//
// Each: one valid closed solid without a note, the rounding's face named
// after the edge and lying at the radius from the ball's centre circle,
// the earlier rounding gone, and the volume the exact one within 1e-5 (the
// rounding's face is an approximation within 1e-5 mm of the walked ball).

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <functional>
#include <string>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_CurveType.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Circ.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/revolve.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kHole = 4.0;   // the hole's radius
constexpr double kOuter = 10.0; // the outer cylinder's radius
constexpr double kFoot = 3.0;   // where the cone meets the outer cylinder
constexpr double kRim = 5.5;    // the top's outer rim
constexpr double kTop = 6.0;    // the top
constexpr double kFirst = 1.0;  // the hole's rim rounded first

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

bool closed(const TopoDS_Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer solid(shape, TopAbs_SOLID); solid.More(); solid.Next()) {
    ++solids;
    for (TopExp_Explorer shell(solid.Current(), TopAbs_SHELL); shell.More(); shell.Next()) {
      if (!BRep_Tool::IsClosed(shell.Current())) {
        return false;
      }
    }
  }
  return solids == 1;
}

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

ShapePtr ring() {
  Region section;
  section.name = "r{c1,c2,c3,c4,c5}";
  Loop loop;
  loop.segments.push_back(line("c1", kHole, 0.0, kOuter, 0.0));
  loop.segments.push_back(line("c2", kOuter, 0.0, kOuter, kFoot));
  loop.segments.push_back(line("c3", kOuter, kFoot, kRim, kTop));
  loop.segments.push_back(line("c4", kRim, kTop, kHole, kTop));
  loop.segments.push_back(line("c5", kHole, kTop, kHole, 0.0));
  section.loops.push_back(loop);
  RevolveSpec spec;
  spec.feature = "F1";
  spec.frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  spec.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  spec.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  spec.regions = {section};
  spec.axis = gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0));
  spec.angle1 = 2.0 * kPi;
  return revolve(spec);
}

// The name of the circle edge of radius `radius` at height `z`.
std::string circle_edge(const Shape& body, double radius, double z) {
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(TopoDS::Edge(body.edge(e)));
    if (curve.GetType() != GeomAbs_Circle) {
      continue;
    }
    const gp_Circ circle = curve.Circle();
    if (std::abs(circle.Radius() - radius) < 1e-6 && std::abs(circle.Location().Z() - z) < 1e-6) {
      return body.edge_name(e);
    }
  }
  return {};
}

int face_holding(const Shape& shape, const std::string& name) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& held : shape.face_names(f)) {
      if (held == name || held.compare(0, name.size() + 1, name + "#") == 0) {
        return f;
      }
    }
  }
  return -1;
}

// The integral of r^2 / 2 dz along the curve p(t), t from 0 to 1 (Simpson):
// summed round the section's boundary, the integral of r over the section.
double moment_along(const std::function<gp_Pnt2d(double)>& p) {
  constexpr int kSteps = 4000;
  const auto f = [&](double t, double h) {
    const gp_Pnt2d a = p(t - h);
    const gp_Pnt2d b = p(t + h);
    const gp_Pnt2d m = p(t);
    return 0.5 * m.X() * m.X() * (b.Y() - a.Y()) / (2.0 * h);
  };
  const double h = 1.0 / kSteps;
  double sum = 0.0;
  for (int i = 0; i <= kSteps; ++i) {
    const double t = std::min(std::max(i * h, 1e-7), 1.0 - 1e-7);
    const double w = (i == 0 || i == kSteps) ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
    sum += w * f(t, 1e-7);
  }
  return sum * h / 3.0;
}

gp_Pnt2d along(const gp_Pnt2d& a, const gp_Pnt2d& b, double t) {
  return gp_Pnt2d(a.X() + t * (b.X() - a.X()), a.Y() + t * (b.Y() - a.Y()));
}

gp_Pnt2d on_arc(const gp_Pnt2d& centre, double radius, double from, double to, double t) {
  const double angle = from + t * (to - from);
  return gp_Pnt2d(centre.X() + radius * std::cos(angle), centre.Y() + radius * std::sin(angle));
}

void rounded_at(double r) {
  const ShapePtr body = ring();
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const std::string hole_rim = circle_edge(*body, kHole, kTop);
  CHECK(!hole_rim.empty());
  if (hole_rim.empty()) {
    return;
  }
  ShapePtr first;
  try {
    first = fillet("F2", *body, {hole_rim}, kFirst);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the hole's rim: fails: %s\n", error.what());
    CHECK(false);
    return;
  }
  const std::string outer_rim = circle_edge(*first, kRim, kTop);
  CHECK(!outer_rim.empty());
  if (outer_rim.empty()) {
    return;
  }
  ShapePtr made;
  try {
    made = fillet("F3", *first, {outer_rim}, r);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "rounding %g: fails: %s\n", r, error.what());
    CHECK(false);
    return;
  }
  CHECK(made != nullptr);
  if (!made) {
    return;
  }
  const TopoDS_Shape& shape = made->occt();
  CHECK(closed(shape));
  CHECK(BRepCheck_Analyzer(shape).IsValid());
  for (const std::string& note : made->notes()) {
    std::fprintf(stderr, "rounding %g: note: %s\n", r, note.c_str());
  }
  CHECK(made->notes().empty());
  CHECK(face_holding(*made, "F2:fillet(" + hole_rim + ")") < 0);

  // The ball in the section: its centre, its contacts on the hole's wall
  // and on the cone.
  const double length = std::sqrt(29.25);
  const gp_Pnt2d centre(kHole + r, (31.5 - r * (3.0 + length)) / 4.5);
  const gp_Pnt2d on_wall(kHole, centre.Y());
  const gp_Pnt2d on_cone(centre.X() + r * 3.0 / length, centre.Y() + r * 4.5 / length);
  const int rounding = face_holding(*made, "F3:fillet(" + outer_rim + ")");
  CHECK(rounding >= 0);
  if (rounding >= 0) {
    const BRepAdaptor_Surface surface(TopoDS::Face(made->face(rounding)));
    double worst = 0.0;
    for (int i = 1; i < 10; ++i) {
      for (int j = 0; j <= 10; ++j) {
        const double u = surface.FirstUParameter() + (surface.LastUParameter() - surface.FirstUParameter()) * i / 10.0;
        const double v = surface.FirstVParameter() + (surface.LastVParameter() - surface.FirstVParameter()) * j / 10.0;
        const gp_Pnt p = surface.Value(u, v);
        const double rho = std::hypot(p.X(), p.Y());
        worst = std::max(worst, std::abs(std::hypot(rho - centre.X(), p.Z() - centre.Y()) - r));
      }
    }
    std::printf("rounding %g: its face up to %.3g off the ball\n", r, worst);
    CHECK(worst < 1e-4);
  }

  // The section taken away, round its boundary: up the hole's wall, the
  // earlier rounding's arc, the strip, down the cone, the ball's arc back.
  const gp_Pnt2d wall_top(kHole, kTop - kFirst);
  const gp_Pnt2d first_centre(kHole + kFirst, kTop - kFirst);
  const gp_Pnt2d strip_start(kHole + kFirst, kTop);
  const gp_Pnt2d strip_end(kRim, kTop);
  const double cone_angle = std::atan2(on_cone.Y() - centre.Y(), on_cone.X() - centre.X());
  const double moment =
      moment_along([&](double t) { return along(on_wall, wall_top, t); }) +
      moment_along([&](double t) { return on_arc(first_centre, kFirst, kPi, 0.5 * kPi, t); }) +
      moment_along([&](double t) { return along(strip_start, strip_end, t); }) +
      moment_along([&](double t) { return along(strip_end, on_cone, t); }) +
      moment_along([&](double t) { return on_arc(centre, r, cone_angle, kPi, t); });
  const double before = volume_of(first->occt());
  const double after = volume_of(shape);
  const double exact = before - 2.0 * kPi * std::abs(moment);
  std::printf("rounding %g: volume %.6f -> %.6f, exact %.6f\n", r, before, after, exact);
  CHECK_NEAR_TOL(after, exact, 1e-5);
}

void rounded_at_2() { rounded_at(2.0); }
void rounded_at_1_8() { rounded_at(1.8); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_rolled_past_strip) {
  test::guarded("outer rim rounded at 2", test::rounded_at_2);
  test::guarded("outer rim rounded at 1.8", test::rounded_at_1_8);
  if (test::failures == 0) {
    std::puts("test_fillet_rolled_past_strip: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
