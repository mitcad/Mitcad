// SPDX-License-Identifier: MIT
// Surface Loft between edges of two lugs (mitcad#4438, GitHub
// mitcad/Mitcad#1517).
//
// Reverse Edge Pairing: two lugs 12 mm thick, the second stood a quarter
// turn up (the lug figure of GitHub #1321), each lug's edge at its end face
// as a section, (-40, -20, -6) to (-40, -20, 6) and (40, -6, -20) to
// (40, -18, -20), Perpendicular to Face at both ends (the lugs' end faces),
// no rails. OCCT's matching of straight open sections pairs the ends whose
// distances are smaller in all: the first section's low end with the
// second's end at y = -18 (166.52 mm against 166.56), the way the earlier
// report's rails showed to be the wrong one. With Reverse Edge Pairing the
// low end meets the end at y = -6: one valid face, a side edge joining
// those ends, its normal turning smoothly over the face (never flipping
// between neighbouring samples of a 16 x 16 grid), as
// geometry.loft_open_rails checks with rails. Given the second section
// either way round, the same. Reverse Edge Pairing with closed sections is
// refused in words.
//
// Tangent to Face at a chain of edges: a block's top edge to a lower
// block's top edge, each end continuing its block's top across the edge:
// at both sections the surface's tangent plane is the top's (within 1e-6
// rad, 65 points along the section) and the surface leaves the edge out of
// the face; a cylinder's top rim continuing its round wall upwards (a
// curved face: the surface's normal radial there); a chain off the face's
// edges is refused in words.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

constexpr double kOnEnd = 1.0e-4;    // mm
constexpr double kTangent = 1.0e-6;  // radians

g::Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  g::Segment s;
  s.name = name;
  s.kind = g::SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

// A rectangle from (x0, y0) to (x1, y1), lines c1..c4 counter-clockwise
// from its side at y0: c1 at y = y0, c2 at x = x1, c3 at y = y1, c4 at
// x = x0.
Region rectangle(double x0, double y0, double x1, double y1) {
  Region region;
  region.loops.push_back(g::Loop{{line("c1", x0, y0, x1, y0), line("c2", x1, y0, x1, y1),
                                  line("c3", x1, y1, x0, y1), line("c4", x0, y1, x0, y0)}});
  region.name = "r{c1,c2,c3,c4}";
  return region;
}

ShapePtr extruded(const std::string& feature, const Region& region, double start, double end) {
  g::ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = {region};
  spec.start = start;
  spec.end = end;
  return g::extrude(spec);
}

g::PathCurve segment(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

// A circle about the Z axis at height z.
g::PathCurve circle(const std::string& name, double z, double radius) {
  g::PathCurve piece;
  piece.name = name;
  piece.curve.kind = g::ModelCurveKind::Conic;
  piece.curve.center = gp_Pnt(0, 0, z);
  piece.curve.normal = gp_Dir(0, 0, 1);
  piece.curve.x_axis = gp_Dir(1, 0, 0);
  piece.curve.major = radius;
  piece.curve.minor = radius;
  piece.curve.first = 0;
  piece.curve.last = 2 * kPi;
  piece.curve.closed = true;
  return piece;
}

// A chain of curves in space (a chain of a body's edges has no plane), or
// with `planar` in a plane of constant Z.
g::LoftSection chain(const g::Path& curves, bool planar = false) {
  g::LoftSection section;
  section.kind = g::LoftSection::Kind::Chain;
  section.chain = curves;
  if (planar) {
    section.normal = gp_Dir(0, 0, 1);
  }
  return section;
}

g::LoftEnd end_on(g::LoftEnd::Kind kind, const ShapePtr& body, const std::string& face) {
  g::LoftEnd end;
  end.kind = kind;
  end.body = body;
  end.face = face;
  return end;
}

// Whether one of the face's edges runs from a to b (either way).
bool joins(const TopoDS_Face& face, const gp_Pnt& a, const gp_Pnt& b) {
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(TopoDS::Edge(it.Current()), first, last);
    if (first.IsNull() || last.IsNull()) {
      continue;
    }
    const gp_Pnt p = BRep_Tool::Pnt(first);
    const gp_Pnt q = BRep_Tool::Pnt(last);
    if ((p.Distance(a) <= kOnEnd && q.Distance(b) <= kOnEnd) || (p.Distance(b) <= kOnEnd && q.Distance(a) <= kOnEnd)) {
      return true;
    }
  }
  return false;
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
const gp_Pnt kSecondNear(40, -6, -20);
const gp_Pnt kSecondFar(40, -18, -20);

// The two lugs: the first 40 wide along Y and 12 thick (z -6 to 6), its
// end face at x = -40; the second stood a quarter turn up, 12 thick along
// Y (y -18 to -6) and 40 wide (z -20 to 20), its end face at x = 40.
struct Lugs {
  ShapePtr first = extruded("F2", rectangle(-80, -20, -40, 20), -6, 6);
  ShapePtr second = extruded("F3", rectangle(40, -18, 80, -6), -20, 20);
  std::string first_end = g::face_name("F2", "side", "c2");
  std::string second_end = g::face_name("F3", "side", "c4");
};

g::LoftSpec lug_loft(const Lugs& lugs, bool second_from_far_end, bool reverse) {
  g::LoftSpec spec;
  spec.feature = "F8";
  spec.solid = false;
  spec.sections = {chain({segment("E1", kFirstLow, kFirstHigh)}),
                   chain({second_from_far_end ? segment("E2", kSecondFar, kSecondNear)
                                              : segment("E2", kSecondNear, kSecondFar)})};
  spec.start = end_on(g::LoftEnd::Kind::Perpendicular, lugs.first, lugs.first_end);
  spec.end = end_on(g::LoftEnd::Kind::Perpendicular, lugs.second, lugs.second_end);
  spec.reverse_pairing = reverse;
  return spec;
}

void test_reverse_edge_pairing_of_two_lugs() {
  const Lugs lugs;
  for (const bool far_first : {false, true}) {
    for (const bool reverse : {false, true}) {
      std::printf("second section from its %s end, %s\n", far_first ? "far" : "near",
                  reverse ? "pairing reversed" : "pairing as matched");
      const ShapePtr loft = g::loft(lug_loft(lugs, far_first, reverse));
      CHECK(BRepCheck_Analyzer(loft->occt()).IsValid());
      CHECK(loft->face_count() == 1);
      if (loft->face_count() != 1) {
        continue;
      }
      const TopoDS_Face& face = loft->face(0);
      // As matched: the low end with the end at y = -18; reversed: with
      // the end at y = -6, whichever way the second section was given.
      const gp_Pnt& low_meets = reverse ? kSecondNear : kSecondFar;
      const gp_Pnt& high_meets = reverse ? kSecondFar : kSecondNear;
      CHECK(joins(face, kFirstLow, low_meets));
      CHECK(joins(face, kFirstHigh, high_meets));
      const double turn = worst_turn(face);
      std::printf("  neighbouring normals at most %.3g rad apart\n", turn);
      CHECK(turn < 0.5);
    }
  }
}

void test_reverse_edge_pairing_of_closed_sections() {
  g::LoftSpec spec;
  spec.feature = "F9";
  spec.solid = false;
  spec.sections = {chain({circle("c1", 0, 10)}, true), chain({circle("c2", 30, 15)}, true)};
  spec.reverse_pairing = true;
  CHECK(throws_with([&] { g::loft(spec); },
                    "Reverse Edge Pairing turns open sections round, and the sections are closed"));
}

// The largest angle between the loft's tangent plane and the plane of
// normal `normal(p)` along the section at the face's v end `at_v0`, 65
// points; and whether every point a hundredth of the way in lies on the
// side `outside(p)` says.
template <class Normal, class Outside>
double worst_tangent(const TopoDS_Face& face, bool at_v0, Normal normal, Outside outside, bool& leaves) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  const double v = at_v0 ? v0 : v1;
  const double in = at_v0 ? v0 + (v1 - v0) / 100 : v1 - (v1 - v0) / 100;
  double worst = 0.0;
  leaves = true;
  for (int k = 0; k <= 64; ++k) {
    const double u = u0 + (u1 - u0) * k / 64;
    gp_Pnt p;
    gp_Vec su;
    gp_Vec sv;
    surface->D1(u, v, p, su, sv);
    const gp_Vec m = su.Crossed(sv);
    if (m.Magnitude() <= 1.0e-12) {
      return kPi;
    }
    const gp_Vec n = normal(p);
    worst = std::max(worst, std::asin(std::min(1.0, m.Normalized().Crossed(n.Normalized()).Magnitude())));
    leaves = leaves && outside(surface->Value(u, in));
  }
  return worst;
}

// Whether the face's v0 end lies at the point's height.
bool starts_at(const TopoDS_Face& face, double z) {
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double u0 = 0.0;
  double u1 = 0.0;
  double v0 = 0.0;
  double v1 = 0.0;
  BRepTools::UVBounds(face, u0, u1, v0, v1);
  return std::abs(surface->Value((u0 + u1) / 2, v0).Z() - z) <= kOnEnd;
}

gp_Vec up(const gp_Pnt&) { return gp_Vec(0, 0, 1); }

void test_tangent_to_face_at_a_chain_of_edges() {
  // A 40 x 40 block (z -20 to 0) and a lower one 20 further along -Y
  // (y -80 to -40, z -30 to -10): the first's top edge at y = -20 to the
  // second's at y = -40, each end continuing its block's top.
  const Region upper = rectangle(-20, -20, 20, 20);
  const Region lower = rectangle(-20, -80, 20, -40);
  const ShapePtr first = extruded("F2", upper, -20, 0);
  const ShapePtr second = extruded("F3", lower, -30, -10);
  g::LoftSpec spec;
  spec.feature = "F10";
  spec.solid = false;
  spec.sections = {chain({segment("E1", gp_Pnt(-20, -20, 0), gp_Pnt(20, -20, 0))}),
                   chain({segment("E2", gp_Pnt(-20, -40, -10), gp_Pnt(20, -40, -10))})};
  spec.start = end_on(g::LoftEnd::Kind::Tangent, first, g::face_name("F2", "end", upper.name));
  spec.end = end_on(g::LoftEnd::Kind::Tangent, second, g::face_name("F3", "end", lower.name));
  const ShapePtr loft = g::loft(spec);
  CHECK(BRepCheck_Analyzer(loft->occt()).IsValid());
  CHECK(loft->face_count() == 1);
  if (loft->face_count() != 1) {
    return;
  }
  const TopoDS_Face& face = loft->face(0);
  const bool v0_first = starts_at(face, 0.0);
  bool leaves_first = false;
  bool leaves_second = false;
  // Out of the first top (y < -20), and out of the second (y > -40).
  const double at_first = worst_tangent(face, v0_first, up, [](const gp_Pnt& p) { return p.Y() < -20; }, leaves_first);
  const double at_second =
      worst_tangent(face, !v0_first, up, [](const gp_Pnt& p) { return p.Y() > -40; }, leaves_second);
  std::printf("two blocks' tops: %.3g and %.3g rad off their tangent planes\n", at_first, at_second);
  CHECK(at_first <= kTangent);
  CHECK(at_second <= kTangent);
  CHECK(leaves_first);
  CHECK(leaves_second);

  // A post of radius 10 (z 0 to 20): its top rim, a closed chain, to a
  // circle of radius 15 at z = 40, continuing the round wall upwards: the
  // surface's normal radial along the rim.
  Region disc;
  g::Segment rim;
  rim.name = "c1";
  rim.kind = g::SegmentKind::Circle;
  rim.center = gp_Pnt2d(0, 0);
  rim.radius = 10;
  disc.loops.push_back(g::Loop{{rim}});
  disc.name = "r{c1}";
  const ShapePtr post = extruded("F4", disc, 0, 20);
  g::LoftSpec wall;
  wall.feature = "F11";
  wall.solid = false;
  wall.sections = {chain({circle("E3", 20, 10)}), chain({circle("c5", 40, 15)}, true)};
  wall.start = end_on(g::LoftEnd::Kind::Tangent, post, g::face_name("F4", "side", "c1"));
  const ShapePtr from_post = g::loft(wall);
  CHECK(BRepCheck_Analyzer(from_post->occt()).IsValid());
  CHECK(from_post->face_count() >= 1);
  if (from_post->face_count() < 1) {
    return;
  }
  const TopoDS_Face& side = from_post->face(0);
  bool upwards = false;
  const double radial = worst_tangent(side, starts_at(side, 20.0),
                                      [](const gp_Pnt& p) { return gp_Vec(p.X(), p.Y(), 0); },
                                      [](const gp_Pnt& p) { return p.Z() > 20; }, upwards);
  std::printf("a post's rim: %.3g rad off the wall's tangent plane\n", radial);
  CHECK(radial <= kTangent);
  CHECK(upwards);

  // The first block's top edge with its bottom as the face: the chain does
  // not run along the bottom's edges.
  spec.start = end_on(g::LoftEnd::Kind::Tangent, first, g::face_name("F2", "start", upper.name));
  spec.end = g::LoftEnd();
  CHECK(throws_with([&] { g::loft(spec); },
                    "the start section does not run along the edges of the face it is to continue tangentially"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_edge_pairing) {
  test::guarded("reverse edge pairing of two lugs", test::test_reverse_edge_pairing_of_two_lugs);
  test::guarded("reverse edge pairing of closed sections", test::test_reverse_edge_pairing_of_closed_sections);
  test::guarded("tangent to face at a chain of edges", test::test_tangent_to_face_at_a_chain_of_edges);
  if (test::failures == 0) {
    std::puts("test_loft_edge_pairing: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
