// SPDX-License-Identifier: MIT
// A plate extruded together with the text drawn on it (mitcad#6080): the
// plate's area round its letters, the letters and the letters' counters are
// all selected, each an area of the sketch of its own.
//
// - Regions that fill each other's holes are one region before the sweep
//   (filled_regions), so that the plate is swept as one plain solid instead
//   of the union of the letters' solids, whose spline walls lie on each
//   other in pairs. The body is the plate's, its caps named after every
//   region and none of the walls between them left.
// - What no region fills, or fills only nearly, stays a hole.
// - A side up to a plane parallel to its profile is the side by the distance
//   to it: the same faces, names and volume; one up to a slanted plane is
//   still cut off along it.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <set>
#include <string>
#include <utility>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "../src/profile_fill.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

const std::string kPlate = "r{c1,c2,c3,c4}";
const std::string kLetter = "r{t1.g0.c0}";
const std::string kCounter = "r{t1.g0.c1}";

Loop rectangle(double x, double y, double width, double height) {
  const gp_Pnt2d corners[4] = {{x, y}, {x + width, y}, {x + width, y + height}, {x, y + height}};
  Loop loop;
  for (int i = 0; i < 4; ++i) {
    Segment line;
    line.name = "c" + std::to_string(i + 1);
    line.kind = SegmentKind::Line;
    line.start = corners[i];
    line.end = corners[(i + 1) % 4];
    loop.segments.push_back(line);
  }
  return loop;
}

// A round contour of a letter as a font draws it: four cubic pieces, all of
// one curve's name.
Loop contour(const std::string& name, double cx, double cy, double rx, double ry) {
  constexpr double kHandle = 0.5522847498307936;
  const double x[4] = {1, 0, -1, 0};
  const double y[4] = {0, 1, 0, -1};
  Loop loop;
  for (int i = 0; i < 4; ++i) {
    const int j = (i + 1) % 4;
    Segment piece;
    piece.name = name;
    piece.kind = SegmentKind::BSpline;
    piece.degree = 3;
    piece.poles = {gp_Pnt2d(cx + rx * x[i], cy + ry * y[i]),
                   gp_Pnt2d(cx + rx * (x[i] + kHandle * x[j]), cy + ry * (y[i] + kHandle * y[j])),
                   gp_Pnt2d(cx + rx * (x[j] + kHandle * x[i]), cy + ry * (y[j] + kHandle * y[i])),
                   gp_Pnt2d(cx + rx * x[j], cy + ry * y[j])};
    piece.knots = {0.0, 1.0};
    piece.multiplicities = {4, 4};
    loop.segments.push_back(piece);
  }
  return loop;
}

// The loop as the area outside it has it: from another start and the other
// way round, each segment's own curve as it is.
Loop as_hole(Loop loop) {
  std::reverse(loop.segments.begin(), loop.segments.end());
  std::rotate(loop.segments.begin(), loop.segments.begin() + 1, loop.segments.end());
  return loop;
}

Loop letter_outline() { return contour("t1.g0.c0", 10, 5, 3, 4); }
Loop counter_outline() { return contour("t1.g0.c1", 10, 5, 1.5, 2.5); }

// The areas a letter O drawn on a plate 20 x 10 makes of it.
Region plate() { return {kPlate, {rectangle(0, 0, 20, 10), as_hole(letter_outline())}}; }
Region letter() { return {kLetter, {letter_outline(), as_hole(counter_outline())}}; }
Region counter() { return {kCounter, {counter_outline()}}; }

ExtrudeFeatureSpec spec_of(std::vector<Region> regions, double distance) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions = std::move(regions);
  spec.side1.distance = distance;
  return spec;
}

std::multiset<std::string> face_names(const Shape& shape) {
  std::multiset<std::string> names;
  for (int i = 0; i < shape.face_count(); ++i) {
    names.insert(shape.face_names(i).begin(), shape.face_names(i).end());
  }
  return names;
}

int faces_with(const Shape& shape, const std::string& text) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const NameList& names = shape.face_names(i);
    count += std::any_of(names.begin(), names.end(),
                         [&text](const std::string& name) { return name.find(text) != std::string::npos; })
                 ? 1
                 : 0;
  }
  return count;
}

void test_regions_filled() {
  // All three areas: the plate, without a hole.
  const detail::FilledRegions all = detail::filled_regions({counter(), plate(), letter()});
  CHECK(all.regions.size() == 1);
  CHECK(!all.regions.empty() && all.regions.front().name == kPlate && all.regions.front().loops.size() == 1);
  CHECK(all.names.size() == 1 && all.names.count(kPlate) == 1);
  if (all.names.count(kPlate) == 1) {
    // In the order they were given.
    CHECK((all.names.at(kPlate) == NameList{kCounter, kPlate, kLetter}));
  }
  // The counter not selected: it stays the plate's hole.
  const detail::FilledRegions open = detail::filled_regions({plate(), letter()});
  CHECK(open.regions.size() == 1 && open.regions.front().loops.size() == 2);
  // The letter not selected: the counter fills nothing of the plate's.
  const detail::FilledRegions apart = detail::filled_regions({plate(), counter()});
  CHECK(apart.regions.size() == 2 && apart.names.empty());
  // A letter a hair off the plate's hole does not fill it.
  Region off = letter();
  off.loops.front().segments.front().poles[1].SetX(off.loops.front().segments.front().poles[1].X() + 1e-9);
  const detail::FilledRegions nearly = detail::filled_regions({plate(), off});
  CHECK(nearly.regions.size() == 2 && nearly.names.empty());
}

void test_plate_with_its_text() {
  const ShapePtr whole = extrude_feature(spec_of({plate(), letter(), counter()}, 1.5));
  CHECK(BRepCheck_Analyzer(whole->occt()).IsValid());
  CHECK(solids(*whole).size() == 1);
  CHECK(whole->face_count() == 6 && whole->edge_count() == 12);
  CHECK_NEAR(volume(*whole), 20 * 10 * 1.5);
  for (const char* cap : {"start", "end"}) {
    std::set<int> faces;
    for (const std::string& region : {kPlate, kLetter, kCounter}) {
      const std::vector<int> found = whole->find_faces("F2:" + std::string(cap) + "(" + region + ")");
      CHECK(found.size() == 1);
      faces.insert(found.begin(), found.end());
    }
    CHECK(faces.size() == 1);
  }
  CHECK(faces_with(*whole, "side(c") == 4);
  CHECK(faces_with(*whole, "side(t1") == 0);

  // Without the counter: the plate with the letter's counter through it.
  const double hole = volume(*extrude_feature(spec_of({counter()}, 1.5)));
  const ShapePtr open = extrude_feature(spec_of({plate(), letter()}, 1.5));
  CHECK(BRepCheck_Analyzer(open->occt()).IsValid());
  CHECK(solids(*open).size() == 1);
  CHECK_NEAR(volume(*open), 20 * 10 * 1.5 - hole);
  CHECK(open->face_count() == 10);
  CHECK(faces_with(*open, "side(t1.g0.c1)") == 4);
  CHECK(faces_with(*open, "side(t1.g0.c0)") == 0);
}

void test_up_to_a_parallel_plane() {
  // The letter raised from the plate's top, 1.5 mm up, to z = 2.1.
  ExtrudeFeatureSpec by_distance = spec_of({letter()}, 0.6);
  by_distance.start_offset = 1.5;
  ExtrudeFeatureSpec up_to = by_distance;
  Target plane;
  plane.plane = gp_Pln(gp_Pnt(300, -200, 2.1), gp_Dir(0, 0, -1));
  up_to.side1.target = plane;
  const ShapePtr raised = extrude_feature(by_distance);
  const ShapePtr reached = extrude_feature(up_to);
  CHECK(BRepCheck_Analyzer(reached->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*reached), volume(*raised), 1e-9);
  CHECK(reached->face_count() == raised->face_count() && reached->edge_count() == raised->edge_count());
  CHECK(face_names(*reached) == face_names(*raised));

  // Along a direction off the sketch's normal, and past the plane by an
  // offset of the target.
  const double area = volume(*raised) / 0.6;
  up_to.direction = gp_Dir(0.3, 0, 1);
  CHECK_NEAR(volume(*extrude_feature(up_to)), area * 0.6);
  up_to.side1.target->offset = 0.4;
  CHECK_NEAR(volume(*extrude_feature(up_to)), area * 1.0);

  // A slanted plane, 0.6 mm up at the letter's middle: cut off along it.
  ExtrudeFeatureSpec slanted = by_distance;
  Target slope;
  slope.plane = gp_Pln(gp_Pnt(10, 5, 2.1), gp_Dir(-0.05, 0, 1));
  slanted.side1.target = slope;
  const ShapePtr cut = extrude_feature(slanted);
  CHECK(BRepCheck_Analyzer(cut->occt()).IsValid());
  CHECK_NEAR(volume(*cut), area * 0.6);
  CHECK(face_names(*cut) == face_names(*raised));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(extrude_filled_regions) {
  test::guarded("test_regions_filled", test::test_regions_filled);
  test::guarded("test_plate_with_its_text", test::test_plate_with_its_text);
  test::guarded("test_up_to_a_parallel_plane", test::test_up_to_a_parallel_plane);
  if (test::failures == 0) {
    std::puts("test_extrude_filled_regions: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
