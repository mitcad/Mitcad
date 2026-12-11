// SPDX-License-Identifier: MIT
// A surface loft from a chain of curves to a point (mitcad#4290, GitHub
// #1479): an open half circle of radius 10 and a whole circle at z = 0, and
// a 3D polyline of three lines, each lofted to a point, first or last, free
// (smooth and ruled), Point Sharp and Point Tangent. Each is one valid
// sheet that ends in the point: a vertex there, an open chain's two ends
// joined to it by the side edges, the faces named after the chain's
// curves. The apex above the circles' centre makes a cone of revolution
// from the free and ruled lofts: its area pi r s (the half for the half
// circle). A point in the middle and a closed loft with a point are
// refused.

#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

// An arc (a circle when `closed`) about the Z axis at height z.
g::PathCurve arc(const std::string& name, double radius, double to, bool closed) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Conic;
  piece.curve.center = gp_Pnt(0, 0, 0);
  piece.curve.normal = gp_Dir(0, 0, 1);
  piece.curve.x_axis = gp_Dir(1, 0, 0);
  piece.curve.major = radius;
  piece.curve.minor = radius;
  piece.curve.first = 0.0;
  piece.curve.last = to;
  piece.curve.closed = closed;
  return piece;
}

g::PathCurve segment(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

g::LoftSection chain(const g::Path& curves, bool planar) {
  g::LoftSection section;
  section.kind = g::LoftSection::Kind::Chain;
  section.chain = curves;
  if (planar) {
    section.normal = gp_Dir(0, 0, 1);
  }
  return section;
}

g::LoftSection point(const gp_Pnt& p) {
  g::LoftSection section;
  section.kind = g::LoftSection::Kind::Point;
  section.point = p;
  return section;
}

g::LoftSpec surface(std::vector<g::LoftSection> sections, bool ruled = false) {
  g::LoftSpec spec;
  spec.feature = "F5";
  spec.sections = std::move(sections);
  spec.solid = false;
  spec.ruled = ruled;
  return spec;
}

double area_of(const g::Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.occt(), props);
  return props.Mass();
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// Whether the shape has a vertex within 1e-6 mm of p.
bool has_vertex_at(const g::Shape& shape, const gp_Pnt& p) {
  for (TopExp_Explorer it(shape.occt(), TopAbs_VERTEX); it.More(); it.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(it.Current())).Distance(p) <= 1.0e-6) {
      return true;
    }
  }
  return false;
}

bool has_face_named(const g::Shape& shape, const std::string& name) {
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& held : shape.face_names(i)) {
      if (held == name) {
        return true;
      }
    }
  }
  return false;
}

// One valid sheet (no solid) with a vertex at each of `points` and faces
// named after `curves`.
void check_sheet(const g::Shape& sheet, const std::vector<gp_Pnt>& points, const std::vector<std::string>& curves,
                 const char* what) {
  std::printf("%s: %d faces, area %.9g\n", what, sheet.face_count(), area_of(sheet));
  CHECK(BRepCheck_Analyzer(sheet.occt()).IsValid());
  CHECK(count_of(sheet.occt(), TopAbs_SOLID) == 0);
  CHECK(sheet.face_count() >= 1);
  for (const gp_Pnt& p : points) {
    CHECK(has_vertex_at(sheet, p));
  }
  for (const std::string& curve : curves) {
    CHECK(has_face_named(sheet, g::face_name("F5", "side", curve)));
  }
}

void test_open_half_circle() {
  const gp_Pnt apex(0, 0, 30);
  const g::LoftSection half = chain({arc("c1", 10, kPi, false)}, true);
  // The cone of revolution's half: pi r s / 2.
  const double half_cone = kPi * 10.0 * std::sqrt(100.0 + 900.0) / 2.0;
  for (const bool ruled : {false, true}) {
    const ShapePtr sheet = g::loft(surface({half, point(apex)}, ruled));
    check_sheet(*sheet, {apex, gp_Pnt(10, 0, 0), gp_Pnt(-10, 0, 0)}, {"c1"},
                ruled ? "half circle to a point, ruled" : "half circle to a point");
    CHECK_NEAR_TOL(area_of(*sheet), half_cone, 1e-5);
  }
  // The point first.
  const ShapePtr first = g::loft(surface({point(apex), half}));
  check_sheet(*first, {apex, gp_Pnt(10, 0, 0), gp_Pnt(-10, 0, 0)}, {"c1"}, "a point to a half circle");
  CHECK_NEAR_TOL(area_of(*first), half_cone, 1e-5);
  // Point Sharp imposes nothing; Point Tangent rounds the tip (another
  // surface than the cone, the same ends).
  g::LoftSpec sharp = surface({half, point(apex)});
  sharp.end.kind = g::LoftEnd::Kind::PointSharp;
  const ShapePtr sharp_sheet = g::loft(sharp);
  check_sheet(*sharp_sheet, {apex, gp_Pnt(10, 0, 0), gp_Pnt(-10, 0, 0)}, {"c1"}, "half circle, Point Sharp");
  CHECK_NEAR_TOL(area_of(*sharp_sheet), half_cone, 1e-5);
  g::LoftSpec rounded = surface({half, point(apex)});
  rounded.end.kind = g::LoftEnd::Kind::PointTangent;
  rounded.end.weight = 1.0;
  const ShapePtr rounded_sheet = g::loft(rounded);
  check_sheet(*rounded_sheet, {apex, gp_Pnt(10, 0, 0), gp_Pnt(-10, 0, 0)}, {"c1"}, "half circle, Point Tangent");
  CHECK(std::abs(area_of(*rounded_sheet) - half_cone) > 1.0e-3 * half_cone);
}

void test_closed_circle() {
  const gp_Pnt apex(0, 0, 30);
  const g::LoftSection circle = chain({arc("c2", 10, 2 * kPi, true)}, true);
  const double cone = kPi * 10.0 * std::sqrt(100.0 + 900.0);
  for (const bool ruled : {false, true}) {
    const ShapePtr sheet = g::loft(surface({circle, point(apex)}, ruled));
    check_sheet(*sheet, {apex}, {"c2"}, ruled ? "circle to a point, ruled" : "circle to a point");
    CHECK_NEAR_TOL(area_of(*sheet), cone, 1e-5);
  }
  g::LoftSpec rounded = surface({point(apex), circle});
  rounded.start.kind = g::LoftEnd::Kind::PointTangent;
  rounded.start.weight = 1.0;
  const ShapePtr rounded_sheet = g::loft(rounded);
  check_sheet(*rounded_sheet, {apex}, {"c2"}, "circle, Point Tangent at the start");
}

void test_polyline_in_space() {
  // Three lines out of any plane (a 3D sketch's), to a point beside them.
  const gp_Pnt a(0, 0, 0);
  const gp_Pnt b(20, 0, 5);
  const gp_Pnt c(20, 20, 10);
  const gp_Pnt d(0, 20, 0);
  const g::LoftSection lines =
      chain({segment("c3", a, b), segment("c4", b, c), segment("c5", c, d)}, false);
  const gp_Pnt tip(10, 10, 40);
  const ShapePtr sheet = g::loft(surface({lines, point(tip)}));
  check_sheet(*sheet, {tip, a, d}, {"c3", "c4", "c5"}, "3D polyline to a point");
  // Ruled to the point, each line makes a flat triangle.
  const ShapePtr ruled = g::loft(surface({lines, point(tip)}, true));
  check_sheet(*ruled, {tip, a, d}, {"c3", "c4", "c5"}, "3D polyline to a point, ruled");
  const auto triangle = [&tip](const gp_Pnt& p, const gp_Pnt& q) {
    return gp_Vec(p, q).Crossed(gp_Vec(p, tip)).Magnitude() / 2.0;
  };
  CHECK_NEAR_TOL(area_of(*ruled), triangle(a, b) + triangle(b, c) + triangle(c, d), 1e-6);
}

void test_refusals() {
  const g::LoftSection half = chain({arc("c1", 10, kPi, false)}, true);
  g::LoftSection higher = chain({arc("c6", 10, kPi, false)}, true);
  for (g::PathCurve& piece : higher.chain) {
    piece.curve.center = gp_Pnt(0, 0, 60);
  }
  CHECK(throws_with([&] { g::loft(surface({half, point(gp_Pnt(0, 0, 30)), higher})); },
                    "a point can only be the first or the last section"));
  g::LoftSpec closed = surface({point(gp_Pnt(0, 0, -30)), half, higher}, true);
  closed.closed = true;
  CHECK(throws_with([&] { g::loft(closed); }, "a closed loft has no point sections"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_point_chains) {
  test::guarded("open half circle", test::test_open_half_circle);
  test::guarded("closed circle", test::test_closed_circle);
  test::guarded("polyline in space", test::test_polyline_in_space);
  test::guarded("refusals", test::test_refusals);
  if (test::failures == 0) {
    std::puts("test_loft_point_chains: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
