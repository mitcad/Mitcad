// SPDX-License-Identifier: MIT
// Rails along open sections of a surface loft (mitcad#3822, GitHub
// mitcad/Mitcad#1321), on the reported design's figure: two lugs 12 mm
// thick, the second mirrored and stood a quarter turn up; their facing
// edges as the sections, (-40, -20, -6) to (-40, -20, 6) and (40, -18, -20)
// to (40, -6, -20), and on either side a cubic rail from end to end that
// leaves the first lug along +X and reaches the second along +X, as the
// design's tangent blend curves do. Rail 1 joins the edges' ends
// (-40, -20, -6) and (40, -6, -20), rail 2 the other ends.
//
// OCCT's matching of open wires turns the second section to start at its
// end nearer the first section's start: the two ways round differ by
// 0.03 mm in all, and the nearer one crosses the rails. The loft turns the
// section by the rails instead: one face, valid, both rails on its
// boundary (sampled within 1e-4 mm), and its normal turning smoothly over
// the face (never flipping between neighbouring samples of a 16 x 16
// grid), with the second section given either way round. A rail that misses
// a section is refused naming the rail and the section; one rail at the
// end of open half circles builds too.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kOnRail = 1.0e-4; // mm

g::PathCurve segment(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// A section of curves in space (a chain of a body's edges: no plane).
g::LoftSection chain(const g::Path& curves) {
  g::LoftSection section;
  section.kind = g::LoftSection::Kind::Chain;
  section.chain = curves;
  return section;
}

// A cubic Bezier rail through the four poles.
g::Path bezier_rail(const std::string& name, const gp_Pnt& a, const gp_Pnt& b, const gp_Pnt& c, const gp_Pnt& d) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::BSpline;
  piece.curve.degree = 3;
  piece.curve.poles = {a, b, c, d};
  piece.curve.knots = {0, 0, 0, 0, 1, 1, 1, 1};
  return {piece};
}

// The Bezier's point at t.
gp_Pnt bezier_point(const g::Path& rail, double t) {
  const std::vector<gp_Pnt>& p = rail.front().curve.poles;
  const double s = 1.0 - t;
  const double w[4] = {s * s * s, 3 * s * s * t, 3 * s * t * t, t * t * t};
  gp_XYZ sum(0, 0, 0);
  for (int k = 0; k < 4; ++k) {
    sum += p[static_cast<std::size_t>(k)].XYZ() * w[k];
  }
  return gp_Pnt(sum);
}

double distance(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(point).Vertex(), shape);
  return d.IsDone() && d.NbSolution() > 0 ? d.Value() : 1.0e9;
}

// The face's boundary edges as one compound of edges.
TopoDS_Shape boundary_of(const TopoDS_Face& face) {
  BRep_Builder builder;
  TopoDS_Compound edges;
  builder.MakeCompound(edges);
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    builder.Add(edges, it.Current());
  }
  return edges;
}

// The worst angle (radians) between the normals of neighbouring samples
// of a 16 x 16 grid over the face; pi when a normal vanishes.
double worst_turn(const TopoDS_Face& face) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  constexpr int n = 16;
  std::vector<gp_Vec> normals;
  for (int i = 0; i <= n; ++i) {
    for (int j = 0; j <= n; ++j) {
      gp_Pnt p;
      gp_Vec su;
      gp_Vec sv;
      surface->D1(u0 + (u1 - u0) * i / n, v0 + (v1 - v0) * j / n, p, su, sv);
      normals.push_back(su.Crossed(sv));
    }
  }
  double worst = 0.0;
  for (int i = 0; i <= n; ++i) {
    for (int j = 0; j <= n; ++j) {
      const gp_Vec& here = normals[static_cast<std::size_t>(i * (n + 1) + j)];
      if (here.Magnitude() <= 1.0e-9) {
        return kPi;
      }
      if (i < n) {
        worst = std::max(worst, here.Angle(normals[static_cast<std::size_t>((i + 1) * (n + 1) + j)]));
      }
      if (j < n) {
        worst = std::max(worst, here.Angle(normals[static_cast<std::size_t>(i * (n + 1) + j + 1)]));
      }
    }
  }
  return worst;
}

const gp_Pnt kFirstLow(-40, -20, -6);
const gp_Pnt kFirstHigh(-40, -20, 6);
const gp_Pnt kSecondNear(40, -6, -20);  // rail 1's end
const gp_Pnt kSecondFar(40, -18, -20);  // rail 2's end

g::Path rail_one() {
  return bezier_rail("c91", kFirstLow, gp_Pnt(-10, -20, -6), gp_Pnt(10, -6, -20), kSecondNear);
}

g::Path rail_two(const gp_Pnt& end = kSecondFar) {
  return bezier_rail("c92", kFirstHigh, gp_Pnt(-10, -20, 6), gp_Pnt(10, end.Y(), end.Z()), end);
}

g::LoftSpec lugs(bool second_from_far_end) {
  g::LoftSpec spec;
  spec.feature = "F8";
  spec.solid = false;
  spec.sections = {chain({segment("E1", kFirstLow, kFirstHigh)}),
                   chain({second_from_far_end ? segment("E2", kSecondFar, kSecondNear)
                                              : segment("E2", kSecondNear, kSecondFar)})};
  spec.rails = {rail_one(), rail_two()};
  return spec;
}

void test_lug_edges_between_two_rails() {
  for (const bool far_first : {false, true}) {
    std::printf("second section from its %s end\n", far_first ? "far" : "near");
    const g::LoftSpec spec = lugs(far_first);
    const ShapePtr loft = g::loft(spec);
    CHECK(BRepCheck_Analyzer(loft->occt()).IsValid());
    CHECK(loft->face_count() == 1);
    if (loft->face_count() != 1) {
      continue;
    }
    const TopoDS_Face& face = loft->face(0);
    const TopoDS_Shape boundary = boundary_of(face);
    // Both rails on the face's boundary, all along: no twist across them.
    double worst = 0.0;
    for (const g::Path& rail : spec.rails) {
      for (int k = 0; k <= 16; ++k) {
        worst = std::max(worst, distance(boundary, bezier_point(rail, k / 16.0)));
      }
    }
    std::printf("  the rails lie %.3g mm off the boundary at most\n", worst);
    CHECK(worst <= kOnRail);
    // Both sections on it too.
    for (const gp_Pnt& corner : {kFirstLow, kFirstHigh, kSecondNear, kSecondFar}) {
      CHECK(distance(face, corner) <= kOnRail);
    }
    const double turn = worst_turn(face);
    std::printf("  neighbouring normals at most %.3g rad apart\n", turn);
    CHECK(turn < 0.5);
  }
}

void test_rail_missing_a_section() {
  // Rail 2 ends 0.5 mm below the second lug's edge: refused, the rail and
  // the section named as the Surface Loft panel lists them.
  g::LoftSpec spec = lugs(false);
  spec.rails.back() = rail_two(gp_Pnt(40, -18, -20.5));
  CHECK(throws_with([&] { g::loft(spec); }, "rail 2 misses the second section by 0.5 mm"));
}

g::PathCurve half_circle(const std::string& name, double z) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Conic;
  piece.curve.center = gp_Pnt(0, 0, z);
  piece.curve.normal = gp_Dir(0, 0, 1);
  piece.curve.x_axis = gp_Dir(1, 0, 0);
  piece.curve.major = 10;
  piece.curve.minor = 10;
  piece.curve.first = 0;
  piece.curve.last = kPi;
  piece.curve.closed = false;
  return piece;
}

void test_one_rail_at_an_open_end() {
  // Two open half circles of radius 10, 30 apart, one rail bowing out
  // from the first's start (10, 0, 0) to the second's (10, 0, 30): the
  // side follows it.
  g::LoftSpec spec;
  spec.feature = "F9";
  spec.solid = false;
  spec.sections = {chain({half_circle("c1", 0)}), chain({half_circle("c2", 30)})};
  spec.rails = {
      bezier_rail("c93", gp_Pnt(10, 0, 0), gp_Pnt(14, 0, 10), gp_Pnt(14, 0, 20), gp_Pnt(10, 0, 30))};
  const ShapePtr loft = g::loft(spec);
  CHECK(BRepCheck_Analyzer(loft->occt()).IsValid());
  CHECK(loft->face_count() == 1);
  if (loft->face_count() != 1) {
    return;
  }
  double worst = 0.0;
  for (int k = 0; k <= 16; ++k) {
    worst = std::max(worst, distance(loft->face(0), bezier_point(spec.rails.front(), k / 16.0)));
  }
  std::printf("one rail: %.3g mm off the face at most\n", worst);
  CHECK(worst <= kOnRail);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_open_rails) {
  test::guarded("lug edges between two rails", test::test_lug_edges_between_two_rails);
  test::guarded("rail missing a section", test::test_rail_missing_a_section);
  test::guarded("one rail at an open end", test::test_one_rail_at_an_open_end);
  if (test::failures == 0) {
    std::puts("test_loft_open_rails: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
