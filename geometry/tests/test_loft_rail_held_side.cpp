// SPDX-License-Identifier: MIT
// Lofts along rails whose sections share two points, but not the edge
// between them (mitcad#7072): profiles turned about the X axis, each with
// its corners at (-4, 0, 0) and (4, 0, 0) and an arc of its own depth
// between those.
//
// The loft stays at the two points (mitcad#7061, mitcad#7066), and no rail
// bends the side between them. Each point of that side ran straight from
// section to section and turned a corner at the one between: a crease. Now
// the side runs through an inner section with one tangent plane, as the
// sides beside it do:
// - arcs 1, 2 and 1 mm deep, one rail, and the same with a straight edge in
//   the middle;
// - the points let go at the second section, along one rail (the rails go on
//   in one direction) and along two (in two);
// - a surface loft whose arcs stand out by 1, 2 and 1 mm. (Not a solid: the
//   first and the last profile would cross each other along the X axis, so
//   the solids' arcs run into the profiles.)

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
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/edge_continuity.hpp"
#include "mitcad/geometry/geometry_check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kTangent = 1.0e-5; // radians
constexpr double kHalf = 4.0;       // half the profiles' width
constexpr double kHeight = 30.0;    // the profiles' height from the X axis
constexpr double kNear = 6.0;       // the side between the points stays so near the X axis

// A quarter circle's Bezier poles (0.03 % off it, on it halfway).
constexpr double kQuarter = 0.5522847498;

using Poles = std::array<gp_Pnt, 4>;

g::PathCurve bend(const Poles& poles) {
  g::PathCurve piece;
  piece.name = "c90";
  piece.curve.kind = g::ModelCurveKind::BSpline;
  piece.curve.degree = 3;
  piece.curve.poles.assign(poles.begin(), poles.end());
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

// The way of the profiles' tops, a quarter turn from the base up.
const Poles kRail{gp_Pnt(0, -kHeight, 0), gp_Pnt(0, -kHeight, kQuarter * kHeight),
                  gp_Pnt(0, -kQuarter * kHeight, kHeight), gp_Pnt(0, 0, kHeight)};

g::Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

// From (x0, 0) to (x1, 0): a line, or an arc whose middle lies `depth` into
// the profile (negative: out of it).
g::Segment bottom(double depth, double x0, double x1) {
  if (depth == 0.0) {
    return line("c1", x0, 0, x1, 0);
  }
  const double half = (x1 - x0) / 2;
  const double deep = std::abs(depth);
  g::Segment s;
  s.name = "c1";
  s.kind = g::SegmentKind::Arc;
  s.radius = (half * half + deep * deep) / (2 * deep);
  const double off = s.radius - deep; // the centre's distance from the chord
  const double angle = std::atan2(off, half);
  if (depth > 0.0) {
    s.center = gp_Pnt2d((x0 + x1) / 2, -off);
    s.start_angle = angle;
    s.end_angle = kPi - angle;
  } else {
    s.center = gp_Pnt2d((x0 + x1) / 2, off);
    s.start_angle = kPi + angle;
    s.end_angle = 2 * kPi - angle;
  }
  return s;
}

gp_Dir up_at(double degrees) {
  const double angle = degrees * kPi / 180.0;
  return gp_Dir(0, -std::cos(angle), std::sin(angle));
}

// A profile turned `degrees` about the X axis from the base, moved by `move`.
g::LoftSection profile(const std::string& name, double depth, double degrees, const gp_Vec& move = gp_Vec(0, 0, 0),
                       double x1 = kHalf) {
  g::LoftSection section;
  section.region.name = name;
  section.region.loops.push_back(g::Loop{{bottom(depth, -kHalf, x1), line("c2", x1, 0, x1, kHeight),
                                          line("c3", x1, kHeight, -kHalf, kHeight),
                                          line("c4", -kHalf, kHeight, -kHalf, 0)}});
  section.frame.origin = gp_Pnt(0, 0, 0).Translated(move);
  section.frame.x_axis = gp_Dir(1, 0, 0);
  section.frame.y_axis = up_at(degrees);
  return section;
}

g::LoftSpec spec_of(const std::vector<g::LoftSection>& sections, const std::vector<g::Path>& rails) {
  g::LoftSpec spec;
  spec.feature = "F5";
  spec.sections = sections;
  spec.rails = rails;
  return spec;
}

// The base, the profile halfway up and the upright one, with these arcs.
g::LoftSpec turned(const std::array<double, 3>& depths) {
  return spec_of({profile("r{base}", depths[0], 0), profile("r{middle}", depths[1], 45),
                  profile("r{upright}", depths[2], 90)},
                 {g::Path{bend(kRail)}});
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

// The part of a surface along the loft from v0 to v1.
occ::handle<Geom_BSplineSurface> part_of(const occ::handle<Geom_BSplineSurface>& surface, double v0, double v1) {
  const occ::handle<Geom_BSplineSurface> part = Handle(Geom_BSplineSurface)::DownCast(surface->Copy());
  double u0 = 0.0;
  double u1 = 0.0;
  double first = 0.0;
  double last = 0.0;
  part->Bounds(u0, u1, first, last);
  part->Segment(u0, u1, v0, v1);
  return part;
}

// Every side face runs through the section turned by `degrees` with one
// tangent plane: its normals just before and just after it agree, taken on
// the parts of its surface that end and start there. One of the faces is the
// side between the two shared points.
void check_through_section(const g::Shape& body, double degrees, int sides) {
  const double angle = degrees * kPi / 180.0;
  const gp_Vec across(0, std::sin(angle), std::cos(angle));
  constexpr int kSteps = 20;
  int through = 0;
  int between = 0;
  for (int f = 0; f < body.face_count(); ++f) {
    const occ::handle<Geom_BSplineSurface> surface =
        Handle(Geom_BSplineSurface)::DownCast(BRep_Tool::Surface(body.face(f)));
    if (surface.IsNull()) {
      continue; // a cap
    }
    for (int k = surface->FirstVKnotIndex() + 1; k < surface->LastVKnotIndex(); ++k) {
      const double v = surface->VKnot(k);
      const double u0 = surface->UKnot(surface->FirstUKnotIndex());
      const double u1 = surface->UKnot(surface->LastUKnotIndex());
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
      const occ::handle<Geom_BSplineSurface> before =
          part_of(surface, surface->VKnot(surface->FirstVKnotIndex()), v);
      const occ::handle<Geom_BSplineSurface> after = part_of(surface, v, surface->VKnot(surface->LastVKnotIndex()));
      double worst = 0.0;
      // (Not at the ends: the side between the points is one point there.)
      for (int step = 1; step < kSteps; ++step) {
        gp_Pnt p;
        gp_Vec du;
        gp_Vec dv;
        before->D1(at(step), v, p, du, dv);
        const gp_Vec arriving = du.Crossed(dv);
        after->D1(at(step), v, p, du, dv);
        const gp_Vec leaving = du.Crossed(dv);
        CHECK(arriving.Magnitude() > 1.0e-9);
        CHECK(leaving.Magnitude() > 1.0e-9);
        if (arriving.Magnitude() > 1.0e-9 && leaving.Magnitude() > 1.0e-9) {
          worst = std::max(worst, arriving.Angle(leaving));
        }
      }
      std::printf("  face %d through the section, up to %.3g mm from the axis: %.3g rad\n", f, farthest, worst);
      CHECK(worst <= kTangent);
      ++through;
      between += farthest < kNear ? 1 : 0;
    }
  }
  CHECK(through == sides);
  CHECK(between == 1);
}

// Where the loft is cut at the upright section (the points let go there) the
// sides' parts are tangent, the one between the points among them (but for
// the points themselves, where that side's part before the section comes to a
// point and has no normal: the continuity analysis passes over them). `cuts`
// edges and no more: the parts' corners meet, no tiny edge between them.
void check_tangent_at_cut(const g::Shape& body, int cuts) {
  int found = 0;
  int between = 0;
  for (const g::EdgeContinuity& edge : g::edge_continuity(body, {}, 8)) {
    const bool on_section = std::all_of(edge.points.begin(), edge.points.end(),
                                        [](const gp_Pnt& p) { return std::abs(p.Y()) < 1.0e-5; });
    const bool above =
        std::any_of(edge.points.begin(), edge.points.end(), [](const gp_Pnt& p) { return p.Z() > 1.0; });
    if (!on_section || !above) {
      continue;
    }
    ++found;
    between += std::all_of(edge.points.begin(), edge.points.end(), [](const gp_Pnt& p) { return p.Z() < kNear; })
                   ? 1
                   : 0;
    std::printf("  an edge at the upright section: %.3g rad at (%.4f, %.4f, %.4f)\n", edge.angle, edge.angle_at.X(),
                edge.angle_at.Y(), edge.angle_at.Z());
    CHECK(edge.sides == g::EdgeSides::Shared);
    CHECK(edge.samples > 0);
    CHECK(edge.angle <= kTangent);
  }
  CHECK(found == cuts);
  CHECK(between == 1);
}

void test_arcs() {
  const ShapePtr body = g::loft(turned({1, 2, 1}));
  // The top's side in halves (the rail meets its middle), the two flat ones
  // and the one between the shared points.
  check_solid("arcs", *body, 5);
  check_through_section(*body, 45, 5);
  for (const double degrees : {10.0, 30.0, 45.0, 60.0, 80.0}) {
    CHECK(!solid_at(*body, degrees, 0.5));
    CHECK(solid_at(*body, degrees, 3.0));
  }
  CHECK(!solid_at(*body, 45, 1.9));
  CHECK(solid_at(*body, 45, 2.1));
}

void test_straight_middle() {
  // The middle profile's edge is the line through the points: the side
  // passes it as the profiles turn, not to it and back.
  const ShapePtr body = g::loft(turned({1, 0, 1}));
  check_solid("a straight middle", *body, 5);
  check_through_section(*body, 45, 5);
  CHECK(solid_at(*body, 45, 0.5));
}

void test_let_go() {
  // Two profiles that share the points and a third one moved on from them.
  const gp_Vec on(0, 20, 0);
  const g::LoftSpec spec =
      spec_of({profile("r{base}", 1, 0), profile("r{upright}", 2, 90), profile("r{third}", 2, 90, on)},
              {g::Path{bend(kRail), straight(kRail.back(), on)}});
  const ShapePtr body = g::loft(spec);
  check_solid("let go", *body, 10);
  check_tangent_at_cut(*body, 5);
}

void test_let_go_along_two_rails() {
  // The second rail runs at half the height along one side, and on to a
  // wider third profile: the rails cross the upright one in two directions.
  const gp_Vec on(0, 20, 0);
  const gp_Vec aside(1, 20, 0);
  const double half = kHeight / 2;
  const double reach = kQuarter * half;
  const Poles beside{gp_Pnt(kHalf, -half, 0), gp_Pnt(kHalf, -half, reach),
                     gp_Pnt(kHalf - reach / aside.Y(), -reach, half), gp_Pnt(kHalf, 0, half)};
  const g::LoftSpec spec =
      spec_of({profile("r{base}", 1, 0), profile("r{upright}", 2, 90), profile("r{third}", 2, 90, on, kHalf + 1)},
              {g::Path{bend(kRail), straight(kRail.back(), on)},
               g::Path{bend(beside), straight(beside.back(), aside)}});
  const ShapePtr body = g::loft(spec);
  // One flat side in halves too.
  check_solid("let go along two rails", *body, 12);
  check_tangent_at_cut(*body, 6);
}

void test_surface() {
  g::LoftSpec spec = turned({-1, -2, -1});
  spec.solid = false;
  const ShapePtr sheet = g::loft(spec);
  std::printf("arcs standing out, a surface: %d faces\n", sheet->face_count());
  CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
  CHECK(sheet->face_count() == 5);
  check_through_section(*sheet, 45, 5);
  const g::GeometryCheck found = g::check_geometry(*sheet);
  CHECK(found.counts[static_cast<std::size_t>(g::CheckKind::SelfIntersectingFace)] == 0);
  CHECK(found.counts[static_cast<std::size_t>(g::CheckKind::IntersectingFaces)] == 0);
  CHECK(found.counts[static_cast<std::size_t>(g::CheckKind::InvalidGeometry)] == 0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_rail_held_side) {
  test::guarded("arcs", test::test_arcs);
  test::guarded("a straight middle", test::test_straight_middle);
  test::guarded("let go", test::test_let_go);
  test::guarded("let go along two rails", test::test_let_go_along_two_rails);
  test::guarded("a surface", test::test_surface);
  if (test::failures == 0) {
    std::puts("test_loft_rail_held_side: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
