// SPDX-License-Identifier: MIT
// Perpendicular ends of lofts along a rail whose sections share two points,
// but not the edge between them (mitcad#7078): profiles turned about the X
// axis, each with its corners at (-4, 0, 0) and (4, 0, 0) and an edge of its
// own depth between those (as in test_loft_rail_held_side.cpp, whose free
// ends stay as they are).
//
// The rail leaves the section at right angles, and the sides beside it do.
// The side between the two points took its speed from the points alone, which
// stay still: it left the section with none, at any angle. Now it leaves at
// right angles all along the section between the points, turning with the
// rail about the line through them, so its speed fades out towards them:
// - arcs 1, 2 and 1 mm deep, a Perpendicular start, and a Perpendicular end;
// - a straight edge on the section that is left, on the X axis itself, where
//   only the next section's arc is off the line;
// - two profiles, the far end free (it follows the start's takeoff);
// - two profiles, both ends Perpendicular, the start to a picked face;
// - a notch of two lines, whose two sides leave their common corner alike;
// - the points let go at the second section;
// - a surface loft whose arcs stand out: they turn the other way.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineSurface.hxx>
#include <TopAbs.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/geometry_check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kRightAngle = 1.0e-5; // radians
constexpr double kHalf = 4.0;          // half the profiles' width
constexpr double kHeight = 30.0;       // the profiles' height from the X axis
constexpr double kNear = 6.0;          // the side between the points stays so near the X axis

// A quarter circle's Bezier poles (0.03 % off it, on it halfway).
constexpr double kQuarter = 0.5522847498;

// The way of the profiles' tops, a quarter turn from the base up: at right
// angles to the base and to the upright profile.
g::PathCurve quarter_turn() {
  g::PathCurve piece;
  piece.name = "c90";
  piece.curve.kind = g::ModelCurveKind::BSpline;
  piece.curve.degree = 3;
  piece.curve.poles = {gp_Pnt(0, -kHeight, 0), gp_Pnt(0, -kHeight, kQuarter * kHeight),
                       gp_Pnt(0, -kQuarter * kHeight, kHeight), gp_Pnt(0, 0, kHeight)};
  piece.curve.knots = {0, 0, 0, 0, 1, 1, 1, 1};
  return piece;
}

g::PathCurve straight(const gp_Pnt& a, const gp_Vec& way) {
  g::PathCurve piece;
  piece.name = "c91";
  piece.curve.kind = g::ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = a.Translated(way);
  return piece;
}

g::Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

// From (-kHalf, 0) to (kHalf, 0): a line, or an arc whose middle lies `depth`
// into the profile (negative: out of it).
g::Segment bottom(double depth) {
  if (depth == 0.0) {
    return line("c1", -kHalf, 0, kHalf, 0);
  }
  const double deep = std::abs(depth);
  g::Segment s;
  s.name = "c1";
  s.kind = g::SegmentKind::Arc;
  s.radius = (kHalf * kHalf + deep * deep) / (2 * deep);
  const double off = s.radius - deep; // the centre's distance from the chord
  const double angle = std::atan2(off, kHalf);
  if (depth > 0.0) {
    s.center = gp_Pnt2d(0, -off);
    s.start_angle = angle;
    s.end_angle = kPi - angle;
  } else {
    s.center = gp_Pnt2d(0, off);
    s.start_angle = kPi + angle;
    s.end_angle = 2 * kPi - angle;
  }
  return s;
}

gp_Dir up_at(double degrees) {
  const double angle = degrees * kPi / 180.0;
  return gp_Dir(0, -std::cos(angle), std::sin(angle));
}

// At right angles to the profile turned so far, the way the loft runs.
gp_Vec across_at(double degrees) {
  const double angle = degrees * kPi / 180.0;
  return gp_Vec(0, std::sin(angle), std::cos(angle));
}

// A profile above the edges `lowest`, turned `degrees` about the X axis from
// the base, moved by `move`.
g::LoftSection profile(const std::string& name, const std::vector<g::Segment>& lowest, double degrees,
                       const gp_Vec& move = gp_Vec(0, 0, 0)) {
  g::Loop loop{lowest};
  loop.segments.push_back(line("c2", kHalf, 0, kHalf, kHeight));
  loop.segments.push_back(line("c3", kHalf, kHeight, -kHalf, kHeight));
  loop.segments.push_back(line("c4", -kHalf, kHeight, -kHalf, 0));
  g::LoftSection section;
  section.region.name = name;
  section.region.loops.push_back(loop);
  section.frame.origin = gp_Pnt(0, 0, 0).Translated(move);
  section.frame.x_axis = gp_Dir(1, 0, 0);
  section.frame.y_axis = up_at(degrees);
  return section;
}

g::LoftSpec spec_of(const std::vector<g::LoftSection>& sections) {
  g::LoftSpec spec;
  spec.feature = "F5";
  spec.sections = sections;
  spec.rails = {g::Path{quarter_turn()}};
  return spec;
}

// The base, the profile halfway up and the upright one, with these arcs.
g::LoftSpec turned(const std::array<double, 3>& depths) {
  return spec_of({profile("r{base}", {bottom(depths[0])}, 0), profile("r{middle}", {bottom(depths[1])}, 45),
                  profile("r{upright}", {bottom(depths[2])}, 90)});
}

int sides_of(const g::Shape& body) {
  int sides = 0;
  for (int f = 0; f < body.face_count(); ++f) {
    const std::vector<std::string> names = body.face_names(f);
    sides += std::any_of(names.begin(), names.end(),
                         [](const std::string& name) { return name.rfind("F5:side(", 0) == 0; })
                 ? 1
                 : 0;
  }
  return sides;
}

// A closed, valid solid with its two caps and nothing found by Check
// Geometry.
void check_solid(const char* what, const g::Shape& body, int sides) {
  std::printf("%s: %d faces, %d sides, volume %.9g\n", what, body.face_count(), sides_of(body), g::volume(body));
  CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
  CHECK(sides_of(body) == sides);
  CHECK(body.face_count() == sides + 2);
  CHECK(g::volume(body) > 0.0);
  const g::GeometryCheck found = g::check_geometry(body);
  CHECK(found.valid);
  CHECK(!found.intersections_failed);
  for (const g::CheckFinding& finding : found.findings) {
    std::printf("  found: %s %s at (%.4f, %.4f, %.4f), %.3g\n", g::check_kind_word(finding.kind),
                finding.detail.c_str(), finding.at.X(), finding.at.Y(), finding.at.Z(), finding.value);
  }
  CHECK(found.findings.empty());
}

// Whether the body is solid `reach` from the X axis's middle, in the plane
// of a profile turned so far.
bool solid_at(const g::Shape& body, double degrees, double reach) {
  const gp_Pnt p = gp_Pnt(0, 0, 0).Translated(gp_Vec(up_at(degrees)) * reach);
  BRepClass3d_SolidClassifier classifier(body.occt(), p, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

// Every side face meets the profile turned by `degrees` (the loft's first or
// last one) at right angles: its normal along the profile is at right angles
// to the profile's plane's. `between` of the `sides` faces there lie between
// the two shared points; those run on the way the loft does, or with
// `backwards` against it, and slower towards the points.
void check_right_angles(const g::Shape& body, double degrees, int sides, int between, bool backwards = false) {
  const gp_Vec across = across_at(degrees);
  constexpr int kSteps = 20;
  int found = 0;
  int held = 0;
  for (int f = 0; f < body.face_count(); ++f) {
    const occ::handle<Geom_BSplineSurface> surface =
        Handle(Geom_BSplineSurface)::DownCast(BRep_Tool::Surface(body.face(f)));
    if (surface.IsNull()) {
      continue; // a cap
    }
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    surface->Bounds(u0, u1, v0, v1);
    for (const double v : {v0, v1}) {
      const auto at = [&](int step) { return u0 + (u1 - u0) * step / kSteps; };
      bool on_section = true;
      double farthest = 0.0; // from the X axis
      for (int step = 0; step <= kSteps; ++step) {
        const gp_Vec p(gp_Pnt(0, 0, 0), surface->Value(at(step), v));
        on_section = on_section && std::abs(p.Dot(across)) < 1.0e-5;
        farthest = std::max(farthest, std::hypot(p.Y(), p.Z()));
      }
      if (!on_section) {
        continue;
      }
      const bool is_held = farthest < kNear;
      double worst = 0.0;
      double slowest = 1.0e100;
      double fastest = 0.0;
      // (Not at the ends: the side between the points is one point there.)
      for (int step = 1; step < kSteps; ++step) {
        gp_Pnt p;
        gp_Vec du;
        gp_Vec dv;
        surface->D1(at(step), v, p, du, dv);
        const gp_Vec normal = du.Crossed(dv);
        const double speed = dv.Magnitude();
        slowest = std::min(slowest, speed);
        fastest = std::max(fastest, speed);
        CHECK(speed > 1.0e-4);
        CHECK(normal.Magnitude() > 1.0e-9);
        if (normal.Magnitude() > 1.0e-9) {
          worst = std::max(worst, std::asin(std::min(1.0, std::abs(normal.Normalized().Dot(across)))));
        }
        if (is_held) {
          CHECK(backwards ? dv.Dot(across) < 0.0 : dv.Dot(across) > 0.0);
        }
      }
      std::printf("  face %d at the profile at %g degrees, up to %.3g mm from the axis: %.3g rad off a right angle, "
                  "speeds %.3g to %.3g\n",
                  f, degrees, farthest, worst, slowest, fastest);
      CHECK(worst <= kRightAngle);
      ++found;
      held += is_held ? 1 : 0;
    }
  }
  CHECK(found == sides);
  CHECK(held == between);
}

void test_start() {
  g::LoftSpec spec = turned({1, 2, 1});
  spec.start.kind = g::LoftEnd::Kind::Perpendicular;
  const ShapePtr body = g::loft(spec);
  // The top's side in halves (the rail meets its middle), the two flat ones
  // and the one between the shared points.
  check_solid("a perpendicular start", *body, 5);
  check_right_angles(*body, 0, 5, 1);
  // Through the middle profile still.
  CHECK(!solid_at(*body, 45, 1.9));
  CHECK(solid_at(*body, 45, 2.1));
}

void test_end() {
  g::LoftSpec spec = turned({1, 2, 1});
  spec.end.kind = g::LoftEnd::Kind::Perpendicular;
  const ShapePtr body = g::loft(spec);
  check_solid("a perpendicular end", *body, 5);
  check_right_angles(*body, 90, 5, 1);
  CHECK(!solid_at(*body, 45, 1.9));
  CHECK(solid_at(*body, 45, 2.1));
}

void test_straight_start() {
  // The base's own edge is the line through the points.
  g::LoftSpec spec = turned({0, 2, 1});
  spec.start.kind = g::LoftEnd::Kind::Perpendicular;
  const ShapePtr body = g::loft(spec);
  check_solid("a straight edge at the start", *body, 5);
  check_right_angles(*body, 0, 5, 1);
}

void test_two_profiles() {
  g::LoftSpec spec = spec_of({profile("r{base}", {bottom(1)}, 0), profile("r{upright}", {bottom(2)}, 90)});
  spec.start.kind = g::LoftEnd::Kind::Perpendicular;
  const ShapePtr body = g::loft(spec);
  check_solid("two profiles", *body, 5);
  check_right_angles(*body, 0, 5, 1);
}

void test_both_ends() {
  // The base on a block's top, picked as the face the start leaves.
  g::Region square;
  square.name = "r{top}";
  square.loops.push_back(g::Loop{{line("c11", -50, -50, 50, -50), line("c12", 50, -50, 50, 50),
                                  line("c13", 50, 50, -50, 50), line("c14", -50, 50, -50, -50)}});
  g::ExtrudeSpec block;
  block.feature = "F2";
  block.regions = {square};
  block.start = -10;
  block.end = 0;
  g::LoftSpec spec = spec_of({profile("r{base}", {bottom(1)}, 0), profile("r{upright}", {bottom(2)}, 90)});
  spec.start.kind = g::LoftEnd::Kind::Perpendicular;
  spec.start.body = g::extrude(block);
  spec.start.face = g::face_name("F2", "end", square.name);
  spec.end.kind = g::LoftEnd::Kind::Perpendicular;
  const ShapePtr body = g::loft(spec);
  check_solid("two profiles, both ends", *body, 5);
  check_right_angles(*body, 0, 5, 1);
  check_right_angles(*body, 90, 5, 1);
}

void test_notch() {
  // Two lines between the points: two sides, one corner between them.
  const auto notch = [](double depth) {
    return std::vector<g::Segment>{line("c1", -kHalf, 0, 0, depth), line("c5", 0, depth, kHalf, 0)};
  };
  g::LoftSpec spec = spec_of(
      {profile("r{base}", notch(1), 0), profile("r{middle}", notch(2), 45), profile("r{upright}", notch(1), 90)});
  spec.start.kind = g::LoftEnd::Kind::Perpendicular;
  const ShapePtr body = g::loft(spec);
  check_solid("a notch", *body, 6);
  check_right_angles(*body, 0, 6, 2);
}

void test_let_go() {
  // Two profiles that share the points and a third one moved on from them.
  const gp_Vec on(0, 20, 0);
  g::LoftSpec spec = spec_of({profile("r{base}", {bottom(1)}, 0), profile("r{upright}", {bottom(2)}, 90),
                              profile("r{third}", {bottom(2)}, 90, on)});
  spec.rails = {g::Path{quarter_turn(), straight(gp_Pnt(0, 0, kHeight), on)}};
  spec.start.kind = g::LoftEnd::Kind::Perpendicular;
  const ShapePtr body = g::loft(spec);
  check_solid("let go", *body, 10);
  check_right_angles(*body, 0, 5, 1);
}

void test_surface() {
  g::LoftSpec spec = turned({-1, -2, -1});
  spec.solid = false;
  spec.start.kind = g::LoftEnd::Kind::Perpendicular;
  const ShapePtr sheet = g::loft(spec);
  std::printf("arcs standing out, a surface: %d faces\n", sheet->face_count());
  CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
  CHECK(sheet->face_count() == 5);
  check_right_angles(*sheet, 0, 5, 1, true);
  const g::GeometryCheck found = g::check_geometry(*sheet);
  CHECK(found.counts[static_cast<std::size_t>(g::CheckKind::SelfIntersectingFace)] == 0);
  CHECK(found.counts[static_cast<std::size_t>(g::CheckKind::IntersectingFaces)] == 0);
  CHECK(found.counts[static_cast<std::size_t>(g::CheckKind::InvalidGeometry)] == 0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_rail_held_perpendicular) {
  test::guarded("a perpendicular start", test::test_start);
  test::guarded("a perpendicular end", test::test_end);
  test::guarded("a straight edge at the start", test::test_straight_start);
  test::guarded("two profiles", test::test_two_profiles);
  test::guarded("both ends", test::test_both_ends);
  test::guarded("a notch", test::test_notch);
  test::guarded("let go", test::test_let_go);
  test::guarded("a surface", test::test_surface);
  if (test::failures == 0) {
    std::puts("test_loft_rail_held_perpendicular: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
