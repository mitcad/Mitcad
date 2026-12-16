// SPDX-License-Identifier: MIT
// A weighted tangent rounding whose rolling ball rolls off the narrow strip
// beside its edge and comes to rest on a face further on (mitcad#5074).
//
// The ring of geometry.fillet_rolled_past_strip (mitcad#3106): revolved
// about z from the section (r, z): (4, 0), (10, 0), (10, 3), (5.5, 6),
// (4, 6), the hole's rim rounded 1 first, which leaves the top a strip 0.5
// wide. The top's outer rim, a closed edge between the strip and the cone,
// is then rounded 2 at tangency weights 1.5 and 0.5: the rounding reaches
// 0.61 along the strip, wider than it. The chamfer at the contact distance
// cannot be
// built there, and the geometry kernel's rolling ball rests on the strip's
// far edge, where no conic is tangent to both faces. The rolling ball
// fillet with its own ways rolls off the strip onto the hole's wall
// (rolled_past.hpp): one closed blend round the ring, from the cone to the
// wall, whose surface is re-cut with the conics through its contacts
// (reweight_blends: the contact on a face other than the edge's own, the
// blend closing on its seam). Before, the weighted rounding had none of
// the rolling ball's ways and failed after its own (an imported design's
// suppressed rounding: 12 s a try, five times over). The rolling ball
// built for the re-cut keeps its walked faces (mitcad#5133): put on its
// torus first, as the outermost fillet's result is since mitcad#4927, the
// ring's closed blend was refused as no walked blend.
//
// The rounding's cross-section in the section plane is the conic from the
// ball's contact on the cone to its contact on the wall, tangent to both,
// its middle weight the weight times sin(phi / 2), phi the angle where the
// two lines meet. The volume taken away is the section between the wall
// from the contact up, the earlier rounding's arc, the strip, the cone down
// to the contact and the conic, revolved (Pappus): the volume checked
// within 1e-5, less than the circular rounding takes at 1.5, more at 0.5.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <functional>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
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
constexpr double kRadius = 2.0; // the outer rim's rounding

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

// The rational quadratic Bezier from `a` to `b` through the corner `c`,
// its middle weight `w`, at t.
gp_Pnt2d on_conic(const gp_Pnt2d& a, const gp_Pnt2d& c, const gp_Pnt2d& b, double w, double t) {
  const double b0 = (1.0 - t) * (1.0 - t);
  const double b1 = 2.0 * t * (1.0 - t) * w;
  const double b2 = t * t;
  const double sum = b0 + b1 + b2;
  return gp_Pnt2d((b0 * a.X() + b1 * c.X() + b2 * b.X()) / sum, (b0 * a.Y() + b1 * c.Y() + b2 * b.Y()) / sum);
}

void rounded_at_weight(double weight) {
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
  FilletSet set;
  set.edges = {outer_rim};
  set.size = FilletSize::Constant;
  set.radius = kRadius;
  set.weight = weight;
  ShapePtr made;
  try {
    made = fillet("F3", *first, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the weighted rounding: fails: %s\n", error.what());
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
    std::fprintf(stderr, "the weighted rounding: note: %s\n", note.c_str());
  }
  CHECK(face_holding(*made, "F2:fillet(" + hole_rim + ")") < 0);
  CHECK(face_holding(*made, "F3:fillet(" + outer_rim + ")") >= 0);

  // The ball in the section: its centre, its contacts on the hole's wall
  // and on the cone; the corner where the wall and the cone's line meet.
  const double length = std::sqrt(29.25);
  const double r = kRadius;
  const gp_Pnt2d centre(kHole + r, (31.5 - r * (3.0 + length)) / 4.5);
  const gp_Pnt2d on_wall(kHole, centre.Y());
  const gp_Pnt2d on_cone(centre.X() + r * 3.0 / length, centre.Y() + r * 4.5 / length);
  const double up_cone = (on_cone.X() - kHole) / 4.5; // the cone's line from the contact to r = kHole
  const gp_Pnt2d corner(kHole, on_cone.Y() + 3.0 * up_cone);
  const double phi = std::acos(((on_wall.X() - corner.X()) * (on_cone.X() - corner.X()) +
                                (on_wall.Y() - corner.Y()) * (on_cone.Y() - corner.Y())) /
                               (corner.Distance(on_wall) * corner.Distance(on_cone)));
  const double w = weight * std::sin(phi / 2.0);

  // The section taken away, round its boundary: up the hole's wall, the
  // earlier rounding's arc, the strip, down the cone, the conic back (and
  // for comparison the ball's arc).
  const gp_Pnt2d wall_top(kHole, kTop - kFirst);
  const gp_Pnt2d first_centre(kHole + kFirst, kTop - kFirst);
  const gp_Pnt2d strip_start(kHole + kFirst, kTop);
  const gp_Pnt2d strip_end(kRim, kTop);
  const double around = moment_along([&](double t) { return along(on_wall, wall_top, t); }) +
                        moment_along([&](double t) { return on_arc(first_centre, kFirst, kPi, 0.5 * kPi, t); }) +
                        moment_along([&](double t) { return along(strip_start, strip_end, t); }) +
                        moment_along([&](double t) { return along(strip_end, on_cone, t); });
  const double conic = moment_along([&](double t) { return on_conic(on_cone, corner, on_wall, w, t); });
  const double cone_angle = std::atan2(on_cone.Y() - centre.Y(), on_cone.X() - centre.X());
  const double arc = moment_along([&](double t) { return on_arc(centre, r, cone_angle, kPi, t); });
  const double before = volume_of(first->occt());
  const double after = volume_of(shape);
  const double exact = before - 2.0 * kPi * std::abs(around + conic);
  const double circular = before - 2.0 * kPi * std::abs(around + arc);
  std::printf("weighted rounding %g rolled past the strip: volume %.6f -> %.6f, exact %.6f (circular %.6f)\n",
              weight, before, after, exact, circular);
  // Above 1 the conic keeps nearer the corner and takes less away than the
  // circle, below 1 more.
  CHECK((weight > 1.0) == (exact > circular));
  CHECK_NEAR_TOL(after, exact, 1e-5);
}

void rounded_at_weight_1_5() { rounded_at_weight(1.5); }
void rounded_at_weight_0_5() { rounded_at_weight(0.5); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_weighted_rolled_past) {
  test::guarded("weighted 1.5 rounding rolled past the strip", test::rounded_at_weight_1_5);
  test::guarded("weighted 0.5 rounding rolled past the strip", test::rounded_at_weight_0_5);
  if (test::failures == 0) {
    std::puts("test_fillet_weighted_rolled_past: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
