// SPDX-License-Identifier: MIT
// Lofts along rails through three sections of which only neighbouring ones
// share an edge (mitcad#7066, after the wingtip of mitcad#7061, whose
// sections all share one): a base profile in the plane z = 0, a second one
// turned up about the base's edge at y = 100, and a third one moved on from
// there along the rail.
//
// The shared edge swung out along the rail's bend and back between the first
// two sections: a slit, the sides beside it folded over. Now the loft stays
// at that edge between them and moves on with the rail after the second: a
// valid solid, nothing found by Check Geometry, the side along the edge
// starting at the second section, the other sides cut there and tangent
// across it. With one rail every point runs along the rail's curve scaled
// from the shared edge, and then with the rail, so the volume is known:
// rectangles, free and with a Perpendicular start, either way round. Checked
// without a volume: rectangles along two rails that cross the second section
// in different directions. Unchanged, one side per edge: sections that share
// nothing, and those that all share the edge.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <TopAbs.hxx>
#include <TopoDS_Vertex.hxx>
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

constexpr double kOnRail = 1.0e-4;  // mm
constexpr double kTangent = 1.0e-5; // radians
constexpr double kEdge = 100.0;     // the shared edge: y = 100, z = 0
constexpr double kHeight = 60.0;    // the second section's

using Poles = std::array<gp_Pnt, 4>;

// The rail from the base's far edge up to the second section's top, leaving
// the base straight up and the second section along (0, 40, 4).
const Poles kRail{gp_Pnt(0, 0, 0), gp_Pnt(0, 0, 30), gp_Pnt(0, 60, 56), gp_Pnt(0, kEdge, kHeight)};
// The third section is the second one moved so.
const gp_Vec kMove(0, 40, 4);

g::PathCurve bend(const Poles& poles) {
  g::PathCurve piece;
  piece.name = "c90";
  piece.curve.kind = g::ModelCurveKind::BSpline;
  piece.curve.degree = 3;
  piece.curve.poles.assign(poles.begin(), poles.end());
  piece.curve.knots = {0, 0, 0, 0, 1, 1, 1, 1};
  return piece;
}

g::PathCurve straight(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// The bend, and on from its end by `move`.
g::Path rail_on(const Poles& poles, const gp_Vec& move) {
  return {bend(poles), straight("c91", poles.back(), poles.back().Translated(move))};
}

gp_Pnt bezier_point(const Poles& p, double t) {
  const double s = 1.0 - t;
  return gp_Pnt(p[0].XYZ() * (s * s * s) + p[1].XYZ() * (3 * s * s * t) + p[2].XYZ() * (3 * s * t * t) +
                p[3].XYZ() * (t * t * t));
}

gp_Vec bezier_velocity(const Poles& p, double t) {
  const double s = 1.0 - t;
  return gp_Vec(p[0], p[1]) * (3 * s * s) + gp_Vec(p[1], p[2]) * (6 * s * t) + gp_Vec(p[2], p[3]) * (3 * t * t);
}

// Points along a rail of a bend and, before or after it, straight pieces.
std::vector<gp_Pnt> along(const g::Path& rail) {
  std::vector<gp_Pnt> points;
  for (const g::PathCurve& piece : rail) {
    const bool curved = piece.curve.kind == g::ModelCurveKind::BSpline;
    for (int k = 0; k <= 8; ++k) {
      if (curved) {
        points.push_back(bezier_point({piece.curve.poles[0], piece.curve.poles[1], piece.curve.poles[2],
                                       piece.curve.poles[3]},
                                      k / 8.0));
      } else {
        points.push_back(
            piece.curve.start.Translated(gp_Vec(piece.curve.start, piece.curve.end) * (static_cast<double>(k) / 8)));
      }
    }
  }
  return points;
}

// The area the bend sweeps about the shared edge, by Simpson's rule.
double swept_area(const Poles& rail) {
  constexpr int kSteps = 200;
  double sum = 0.0;
  for (int k = 0; k <= kSteps; ++k) {
    const double t = static_cast<double>(k) / kSteps;
    const gp_Pnt p = bezier_point(rail, t);
    const gp_Vec d = bezier_velocity(rail, t);
    const double f = (p.Y() - kEdge) * d.Z() - p.Z() * d.Y();
    sum += (k == 0 || k == kSteps ? 1.0 : (k % 2 == 1 ? 4.0 : 2.0)) * f;
  }
  return std::abs(sum / (3.0 * kSteps)) / 2.0;
}

g::Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

g::LoftSection region_of(const std::string& name, const std::vector<g::Segment>& segments) {
  g::LoftSection section;
  section.region.name = name;
  section.region.loops.push_back(g::Loop{segments});
  return section;
}

// The section in the plane through `origin` with x along X and y along `up`.
g::LoftSection placed(g::LoftSection section, const gp_Pnt& origin, const gp_Dir& up) {
  section.frame.origin = origin;
  section.frame.x_axis = gp_Dir(1, 0, 0);
  section.frame.y_axis = up;
  return section;
}

const gp_Pnt kFoot(0, kEdge, 0); // the shared edge's middle

// A rectangle from x0 to x1 that stands on its first line.
g::LoftSection rectangle_of(const std::string& name, double height, double x0 = -2, double x1 = 2) {
  return region_of(name, {line("c1", x0, 0, x1, 0), line("c2", x1, 0, x1, height), line("c3", x1, height, x0, height),
                          line("c4", x0, height, x0, 0)});
}

// The base, lying down from the shared edge towards y = 0.
g::LoftSection base_rectangle() { return placed(rectangle_of("r{base}", kEdge), kFoot, gp_Dir(0, -1, 0)); }

g::LoftSection upright_rectangle(const std::string& name, const gp_Vec& move) {
  return placed(rectangle_of(name, kHeight), kFoot.Translated(move), gp_Dir(0, 0, 1));
}

g::LoftSpec spec_of(const std::vector<g::LoftSection>& sections, const std::vector<g::Path>& rails) {
  g::LoftSpec spec;
  spec.feature = "F5";
  spec.sections = sections;
  spec.rails = rails;
  return spec;
}

int sides_of(const g::Shape& body) {
  int sides = 0;
  for (int f = 0; f < body.face_count(); ++f) {
    for (const std::string& name : body.face_names(f)) {
      if (name.rfind("F5:side(", 0) == 0) {
        ++sides;
        break;
      }
    }
  }
  return sides;
}

// How far the rails' points lie off the body's faces at most.
double off_rails(const g::Shape& body, const std::vector<g::Path>& rails) {
  double worst = 0.0;
  for (const g::Path& rail : rails) {
    for (const gp_Pnt& p : along(rail)) {
      const TopoDS_Vertex vertex = BRepBuilderAPI_MakeVertex(p).Vertex();
      // The nearest face, not the solid: a point inside is not on it.
      double nearest = 1.0e9;
      for (int f = 0; f < body.face_count(); ++f) {
        BRepExtrema_DistShapeShape distance(vertex, body.face(f));
        if (distance.IsDone() && distance.NbSolution() > 0) {
          nearest = std::min(nearest, distance.Value());
        }
      }
      worst = std::max(worst, nearest);
    }
  }
  return worst;
}

// A closed, valid solid with its two caps, the rails on it and nothing found
// by Check Geometry.
void check_solid(const char* what, const g::LoftSpec& spec, const g::Shape& body) {
  const double off = off_rails(body, spec.rails);
  std::printf("%s: %d faces, %d sides, volume %.9g, the rails %.3g mm off\n", what, body.face_count(), sides_of(body),
              g::volume(body), off);
  CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
  CHECK(body.face_count() == sides_of(body) + 2);
  CHECK(body.find_faces(g::face_name(spec.feature, "start", spec.sections.front().region.name)).size() == 1);
  CHECK(body.find_faces(g::face_name(spec.feature, "end", spec.sections.back().region.name)).size() == 1);
  CHECK(off <= kOnRail);
  const g::GeometryCheck found = g::check_geometry(body);
  CHECK(found.valid);
  CHECK(!found.intersections_failed);
  for (const g::CheckFinding& finding : found.findings) {
    std::printf("  found: %s %s at (%.4f, %.4f, %.4f), %.3g\n", g::check_kind_word(finding.kind),
                finding.detail.c_str(), finding.at.X(), finding.at.Y(), finding.at.Z(), finding.value);
  }
  CHECK(found.findings.empty());
}

// Solid next to the shared edge's middle: between the first two sections,
// where the slit was, and after the second above the side that starts there.
void check_solid_at_edge(const g::Shape& body) {
  for (const double reach : {1.0, 5.0, 15.0}) {
    for (const double degrees : {10.0, 45.0, 80.0, 110.0, 160.0}) {
      const double angle = degrees * kPi / 180.0;
      const gp_Pnt p(0, kEdge - reach * std::cos(angle), reach * std::sin(angle));
      BRepClass3d_SolidClassifier classifier(body.occt(), p, 1.0e-7);
      CHECK(classifier.State() == TopAbs_IN);
    }
  }
}

// The side faces cut at the second section (y = 100, above the shared edge)
// run on with one tangent plane there (but for the shared corners, where the
// faces before it end in a point and have no normal). How many edges the cut
// has.
int check_tangent_at_cut(const g::Shape& body) {
  int cuts = 0;
  for (const g::EdgeContinuity& edge : g::edge_continuity(body, {}, 8)) {
    const bool on_section = std::all_of(edge.points.begin(), edge.points.end(),
                                        [](const gp_Pnt& p) { return std::abs(p.Y() - kEdge) < 1.0e-5; });
    const bool above =
        std::any_of(edge.points.begin(), edge.points.end(), [](const gp_Pnt& p) { return p.Z() > 1.0; });
    if (!on_section || !above) {
      continue;
    }
    ++cuts;
    std::printf("  an edge at the second section: %.3g rad at (%.4f, %.4f, %.4f)\n", edge.angle, edge.angle_at.X(),
                edge.angle_at.Y(), edge.angle_at.Z());
    CHECK(edge.sides == g::EdgeSides::Shared);
    CHECK(edge.samples > 0);
    CHECK(edge.angle <= kTangent);
  }
  return cuts;
}

void test_rectangles() {
  // The width times the area the rail sweeps about the edge, and the second
  // section's area times the way across it.
  const double expected = 4.0 * swept_area(kRail) + 4.0 * kHeight * kMove.Y();
  const std::vector<g::LoftSection> sections{base_rectangle(), upright_rectangle("r{second}", gp_Vec(0, 0, 0)),
                                             upright_rectangle("r{third}", kMove)};
  for (const bool perpendicular : {false, true}) {
    g::LoftSpec spec = spec_of(sections, {rail_on(kRail, kMove)});
    if (perpendicular) {
      spec.start.kind = g::LoftEnd::Kind::Perpendicular;
    }
    const ShapePtr body = g::loft(spec);
    check_solid(perpendicular ? "rectangles, perpendicular" : "rectangles", spec, *body);
    // Two halves of the outer edge's side and the two flat sides, and after
    // the second section the shared edge's side too.
    CHECK(sides_of(*body) == 9);
    check_solid_at_edge(*body);
    CHECK(check_tangent_at_cut(*body) == 4);
    std::printf("  volume expected %.9g\n", expected);
    CHECK_NEAR_TOL(g::volume(*body), expected, 1.0e-5);
  }
  // The last two sections share the edge, the rail drawn the other way.
  g::LoftSpec turned = spec_of(sections, {rail_on(kRail, kMove)});
  std::reverse(turned.sections.begin(), turned.sections.end());
  const ShapePtr back = g::loft(turned);
  check_solid("rectangles, the last two sharing", turned, *back);
  CHECK(sides_of(*back) == 9);
  CHECK_NEAR_TOL(g::volume(*back), expected, 1.0e-5);
}

void test_two_rails() {
  // One rail along the top's middle, the other at half its height on one
  // side, where the third section is wider: they cross the second section
  // in different directions.
  const g::LoftSection third =
      placed(rectangle_of("r{third}", kHeight, -2, 3), kFoot.Translated(kMove), gp_Dir(0, 0, 1));
  const Poles beside{gp_Pnt(2, 50, 0), gp_Pnt(2, 50, 15), gp_Pnt(1.5, 80, 28), gp_Pnt(2, kEdge, 30)};
  const g::LoftSpec spec = spec_of({base_rectangle(), upright_rectangle("r{second}", gp_Vec(0, 0, 0)), third},
                                   {rail_on(kRail, kMove), rail_on(beside, gp_Vec(1, 40, 4))});
  const ShapePtr body = g::loft(spec);
  check_solid("two rails", spec, *body);
  check_solid_at_edge(*body);
  CHECK(check_tangent_at_cut(*body) >= 5);
}

void test_unchanged() {
  // Sections that share nothing: one side per edge (the outer one's in
  // halves), the whole loft moved with the rail.
  const gp_Vec twice = kMove * 2.0;
  const g::LoftSpec apart = spec_of({upright_rectangle("r{second}", gp_Vec(0, 0, 0)), upright_rectangle("r{third}", kMove),
                               upright_rectangle("r{fourth}", twice)},
                              {g::Path{straight("c91", kRail.back(), kRail.back().Translated(twice))}});
  const ShapePtr prism = g::loft(apart);
  check_solid("sections apart", apart, *prism);
  CHECK(sides_of(*prism) == 5);
  CHECK_NEAR_TOL(g::volume(*prism), 4.0 * kHeight * twice.Y(), 1.0e-5);
  // All three on the edge: no side along it, none cut.
  const gp_Pnt middle = bezier_point(kRail, 0.5);
  const gp_Vec up(kFoot, middle);
  const g::LoftSpec fan =
      spec_of({base_rectangle(), placed(rectangle_of("r{middle}", up.Magnitude()), kFoot, gp_Dir(up)),
               upright_rectangle("r{second}", gp_Vec(0, 0, 0))},
              {g::Path{bend(kRail)}});
  const ShapePtr body = g::loft(fan);
  check_solid("all on the edge", fan, *body);
  CHECK(sides_of(*body) == 4);
  CHECK_NEAR_TOL(g::volume(*body), 4.0 * swept_area(kRail), 1.0e-5);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_rail_part_shared_edge) {
  test::guarded("rectangles", test::test_rectangles);
  test::guarded("two rails", test::test_two_rails);
  test::guarded("unchanged", test::test_unchanged);
  if (test::failures == 0) {
    std::puts("test_loft_rail_part_shared_edge: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
