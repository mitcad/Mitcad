// SPDX-License-Identifier: MIT
// A hollow loft (mitcad#3207): two sketch regions of one hole each, 30 mm
// apart, with different gaps between the outlines at the two ends. Rings of
// circles (R20 round R15 at z = 0, R12 round R10 at z = 30) and of squares
// (40 round 30, 24 round 20), edges merged and kept: one valid solid, its
// volume the outside's frustum less the opening's, the outer sides and the
// opening's sides named after their segments, each cap a ring of two loops
// (the outer outline and the hole's) of the area between them, the axis
// outside the solid all the way through (open at both ends). Holes that
// cannot make one are left out (mitcad#5245): a ring paired with a filled
// region either way round, a region of two holes beside a ring, and a
// surface loft (of two rings or of a ring and a filled region) loft the
// outer outlines, solid across the axis. End conditions and three rings
// are refused in words naming the sections with the holes; the outlines
// alone still loft as before.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/query.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

// A circle c<curve> round the origin, keyed as the sketch keys it.
Region round_region(int curve, double radius) {
  Region region = g::circle_region(0, 0, radius);
  region.loops[0].segments[0].name = "c" + std::to_string(curve);
  region.name = "r{c" + std::to_string(curve) + "}";
  return region;
}

// Line i of a square whose lines are c<first>..c<first + 3>, keyed as the
// sketch keys it: its own curve, then the curves before and after it.
std::string square_segment(int first, int i) {
  const auto curve = [first](int k) { return "c" + std::to_string(first + (k + 4) % 4); };
  return curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
}

std::string square_key(int first) {
  std::string key = "r{";
  for (int i = 0; i < 4; ++i) {
    key += (i == 0 ? "" : ",") + square_segment(first, i);
  }
  return key + "}";
}

// A square of side `side` round the origin, lines c<first>..c<first + 3>
// counter-clockwise from its lower left corner.
Region square_region(int first, double side) {
  Region region = g::rectangle_region(-side / 2, -side / 2, side, side);
  region.name = square_key(first);
  for (int i = 0; i < 4; ++i) {
    region.loops[0].segments[static_cast<std::size_t>(i)].name = square_segment(first, i);
  }
  return region;
}

int faces_called(const g::Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    for (const std::string& held : shape.face_names(i)) {
      count += held == name ? 1 : 0;
    }
  }
  return count;
}

// The region `outer` with the outer loop of `hole` as its hole.
Region ring(Region outer, const Region& hole) {
  outer.loops.push_back(hole.loops.front());
  return outer;
}

g::LoftSection region_at(double z, const Region& region) {
  g::LoftSection section;
  section.frame.origin = gp_Pnt(0, 0, z);
  section.region = region;
  return section;
}

g::LoftSpec spec_of(const Region& bottom, const Region& top, bool merge) {
  g::LoftSpec spec;
  spec.feature = "F5";
  spec.sections = {region_at(0, bottom), region_at(30, top)};
  spec.merge_tangent = merge;
  return spec;
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// A frustum's volume between areas a and b, h apart.
double frustum(double a, double b, double h) { return h / 3.0 * (a + b + std::sqrt(a * b)); }

// The hollow loft's checks: valid, one solid, the volume, the named faces,
// each cap a ring of `start_area` and `end_area`, the axis outside.
void check_hollow(const g::Shape& body, double volume, double volume_tolerance, const std::vector<std::string>& sides,
                  const std::string& key, double start_area, double end_area, const char* what) {
  std::printf("%s: %d faces, volume %.9g (expected %.9g)\n", what, body.face_count(), g::volume(body), volume);
  CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
  CHECK(count_of(body.occt(), TopAbs_SOLID) == 1);
  CHECK_NEAR_TOL(g::volume(body), volume, volume_tolerance);
  CHECK(body.face_count() == static_cast<int>(sides.size()) + 2);
  for (const std::string& side : sides) {
    CHECK(faces_called(body, g::face_name("F5", "side", side)) == 1);
  }
  const std::pair<const char*, double> caps[] = {{"start", start_area}, {"end", end_area}};
  for (const auto& [role, area] : caps) {
    const std::vector<int> found = body.find_faces(g::face_name("F5", role, key));
    CHECK(found.size() == 1);
    if (found.size() != 1) {
      continue;
    }
    const TopoDS_Face cap = body.face(found.front());
    // The rim follows both outlines: the outer one and the hole's.
    CHECK(count_of(cap, TopAbs_WIRE) == 2);
    CHECK_NEAR_TOL(g::faces_area({cap}), area, 1e-6);
  }
  // The opening runs through: the axis is outside the solid at both ends
  // and in between.
  for (const double z : {0.0, 0.01, 15.0, 29.99, 30.0}) {
    BRepClass3d_SolidClassifier inside(body.occt(), gp_Pnt(0, 0, z), 1e-7);
    CHECK(inside.State() == TopAbs_OUT);
  }
}

void test_circles() {
  const Region bottom = ring(round_region(1, 20), round_region(2, 15));
  const Region top = ring(round_region(1, 12), round_region(2, 10));
  // The outer frustum less the opening's, pi h / 3 (R^2 + R r + r^2).
  const double volume = kPi * 10.0 * ((400 + 240 + 144) - (225 + 150 + 100));
  for (const bool merge : {true, false}) {
    const ShapePtr body = g::loft(spec_of(bottom, top, merge));
    check_hollow(*body, volume, 1e-4, {"c1", "c2"}, "r{c1}", kPi * (400 - 225), kPi * (144 - 100),
                 merge ? "circle rings, merged" : "circle rings, kept");
  }
}

void test_squares() {
  const Region bottom = ring(square_region(1, 40), square_region(5, 30));
  const Region top = ring(square_region(1, 24), square_region(5, 20));
  const double volume = frustum(1600, 576, 30) - frustum(900, 400, 30);
  std::vector<std::string> sides;
  for (int i = 0; i < 4; ++i) {
    sides.push_back(square_segment(1, i));
    sides.push_back(square_segment(5, i));
  }
  for (const bool merge : {true, false}) {
    const ShapePtr body = g::loft(spec_of(bottom, top, merge));
    check_hollow(*body, volume, 1e-6, sides, square_key(1), 1600 - 900, 576 - 400,
                 merge ? "square rings, merged" : "square rings, kept");
  }
}

// The loft of the outer outlines R20 at z = 0 and R12 at z = 30 alone
// (mitcad#5245): one valid solid, the outer frustum, solid across the axis,
// its side and caps named after the outer circle, no opening's side.
void check_outlines(const g::Shape& body, const char* what) {
  const double volume = kPi * 10.0 * (400 + 240 + 144);
  std::printf("%s: %d faces, volume %.9g (expected %.9g)\n", what, body.face_count(), g::volume(body), volume);
  CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
  CHECK(count_of(body.occt(), TopAbs_SOLID) == 1);
  CHECK_NEAR_TOL(g::volume(body), volume, 1e-4);
  CHECK(body.face_count() == 3);
  CHECK(faces_called(body, g::face_name("F5", "side", "c1")) == 1);
  CHECK(faces_called(body, g::face_name("F5", "side", "c2")) == 0);
  for (const char* role : {"start", "end"}) {
    const std::vector<int> found = body.find_faces(g::face_name("F5", role, "r{c1}"));
    CHECK(found.size() == 1);
    if (found.size() == 1) {
      CHECK(count_of(body.face(found.front()), TopAbs_WIRE) == 1);
    }
  }
  BRepClass3d_SolidClassifier inside(body.occt(), gp_Pnt(0, 0, 15), 1e-7);
  CHECK(inside.State() == TopAbs_IN);
}

// Holes that cannot make a hollow loft are left out (mitcad#5245): each
// region lofts its outer outline.
void test_holes_left_out() {
  const Region bottom = ring(round_region(1, 20), round_region(2, 15));
  const Region top = ring(round_region(1, 12), round_region(2, 10));
  // A ring paired with a filled region, either way round.
  for (const bool merge : {true, false}) {
    check_outlines(*g::loft(spec_of(bottom, round_region(1, 12), merge)), "ring to a filled circle");
    check_outlines(*g::loft(spec_of(round_region(1, 20), top, merge)), "filled circle to a ring");
  }
  // A region of two holes beside a ring.
  Region holes = ring(ring(round_region(1, 20), round_region(2, 15)), round_region(3, 1));
  holes.loops[1].segments[0].center = gp_Pnt2d(17, 0);
  holes.loops[1].segments[0].radius = 1;
  holes.loops[2].segments[0].center = gp_Pnt2d(-17, 0);
  check_outlines(*g::loft(spec_of(holes, top, false)), "two holes to a ring");
  // A surface: the side through the outer outlines alone, for two rings
  // and for a ring with a filled circle; pi (R + r) times the slant.
  const double side = kPi * 32.0 * std::sqrt(900.0 + 64.0);
  for (const bool filled : {false, true}) {
    g::LoftSpec sheet = spec_of(bottom, filled ? round_region(1, 12) : top, false);
    sheet.solid = false;
    const ShapePtr surface = g::loft(sheet);
    std::printf("surface, %s: %d faces, area %.9g (expected %.9g)\n", filled ? "ring to a filled circle" : "two rings",
                surface->face_count(), g::mass_properties(*surface).area, side);
    CHECK(BRepCheck_Analyzer(surface->occt()).IsValid());
    CHECK(count_of(surface->occt(), TopAbs_SOLID) == 0);
    CHECK(surface->face_count() == 1);
    CHECK(faces_called(*surface, g::face_name("F5", "side", "c1")) == 1);
    CHECK_NEAR_TOL(g::mass_properties(*surface).area, side, 1e-5);
  }
}

void test_refusals() {
  const Region bottom = ring(round_region(1, 20), round_region(2, 15));
  const Region top = ring(round_region(1, 12), round_region(2, 10));
  // End conditions, naming both sections, which have the holes.
  g::LoftSpec directed = spec_of(bottom, top, false);
  directed.start.kind = g::LoftEnd::Kind::Direction;
  CHECK(throws_with([&] { g::loft(directed); }, "sections 1 and 2: unsupported: end conditions of a hollow loft"));
  // Three rings.
  g::LoftSpec three = spec_of(bottom, top, false);
  three.sections.push_back(region_at(60, ring(round_region(1, 15), round_region(2, 5))));
  CHECK(throws_with([&] { g::loft(three); },
                    "sections 1, 2 and 3: unsupported: a hollow loft through more than two sections"));
  // The outlines alone loft as before: the outer frustum.
  const ShapePtr solid = g::loft(spec_of(round_region(1, 20), round_region(1, 12), false));
  check_outlines(*solid, "outlines alone");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(loft_hollow) {
  test::guarded("circle rings", test::test_circles);
  test::guarded("square rings", test::test_squares);
  test::guarded("holes left out", test::test_holes_left_out);
  test::guarded("refusals", test::test_refusals);
  if (test::failures == 0) {
    std::puts("test_loft_hollow: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
