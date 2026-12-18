// SPDX-License-Identifier: MIT
// Tapers whose walls meet across the profile, not next to each other
// (mitcad#4825, a follow-up of mitcad#4778): a ring narrowing until its
// thin side's walls meet, and a neck between two arcs that a narrowing
// taper closes. Both are seen before OCCT's draft, which leans such walls
// through each other and may not return there (geometry/src/sweep.cpp):
// the ring's loops meeting (loops_meet_on_the_way, mitcad#4778) and built
// as its outline's taper less its hole's (holed_taper), the neck's walls
// meeting across it (walls_meet_across, then the offset check) and built
// with its events resolved (resolved_taper).
//
// The ring: inside a circle of radius 5 about the origin, outside one of
// radius 2 about (2, 0); its wall is 1 mm thick on the right. Leaning in,
// the outline shrinks to 5 - d and the hole grows to 2 + d at the offset
// d = h tan(angle): the walls meet at d = 0.5, and above that the section
// is a crescent, the disc less the hole's disc (their lens).
//
// The neck: a 30 x 10 rectangle less two discs of radius 5 about
// (15, 10.5) and (15, -0.5), which leave a neck 1 mm wide between their
// arcs. Leaning in, the rectangle shrinks by d on each side and the discs
// grow to 5 + d: the arcs meet at d = 0.5, and above that the profile is
// two pieces (the solid stays one, joined below).
//
// The volumes integrate the section's area over the 5 mm height
// (Gauss-Legendre, the height above the event taken as its square root so
// that the lens's half powers integrate exactly; worked out apart from
// MitCad): 5 degrees in no change (the far end's offset 0.437 mm, the draft
// as before), 10 and 20 degrees the walls meeting 2.836 and 1.374 mm up.
// Each computes within the normal time.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "test_time_scale.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

Segment circle(const char* name, double x, double y, double r) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Circle;
  segment.center = gp_Pnt2d(x, y);
  segment.radius = r;
  return segment;
}

Segment line(const char* name, double x1, double y1, double x2, double y2) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Line;
  segment.start = gp_Pnt2d(x1, y1);
  segment.end = gp_Pnt2d(x2, y2);
  return segment;
}

// The arc of the circle of radius r about (x, y) anticlockwise from the
// angle `from` to `to` (radians).
Segment arc(const char* name, double x, double y, double r, double from, double to) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Arc;
  segment.center = gp_Pnt2d(x, y);
  segment.radius = r;
  segment.start_angle = from;
  segment.end_angle = to;
  return segment;
}

Region ring() {
  Region region;
  region.name = "r{c1,c2}";
  region.loops.push_back(Loop{{circle("c1", 0.0, 0.0, 5.0)}});
  region.loops.push_back(Loop{{circle("c2", 2.0, 0.0, 2.0)}});
  return region;
}

Region neck() {
  // Where the discs' circles cross the rectangle's long sides: 4.975 to
  // either side of x = 15, 0.5 from their centres.
  const double half = std::sqrt(25.0 - 0.25);
  const double tilt = std::atan2(0.5, half); // the crossings' angle above or below the centres
  Region region;
  region.name = "r{c1[c8,c2],c2[c1,c3],c3[c2,c4],c4[c3,c5],c5[c4,c6],c6[c5,c7],c7[c6,c8],c8[c7,c1]}";
  Loop loop;
  loop.segments.push_back(line("c1[c8,c2]", 0.0, 0.0, 15.0 - half, 0.0));
  // The lower disc's arc over its top, from the right crossing to the left.
  loop.segments.push_back(arc("c2[c1,c3]", 15.0, -0.5, 5.0, tilt, kPi - tilt));
  loop.segments.push_back(line("c3[c2,c4]", 15.0 + half, 0.0, 30.0, 0.0));
  loop.segments.push_back(line("c4[c3,c5]", 30.0, 0.0, 30.0, 10.0));
  loop.segments.push_back(line("c5[c4,c6]", 30.0, 10.0, 15.0 + half, 10.0));
  // The upper disc's arc under its bottom, from the left crossing to the
  // right.
  loop.segments.push_back(arc("c6[c5,c7]", 15.0, 10.5, 5.0, kPi + tilt, 2.0 * kPi - tilt));
  loop.segments.push_back(line("c7[c6,c8]", 15.0 - half, 10.0, 0.0, 10.0));
  loop.segments.push_back(line("c8[c7,c1]", 0.0, 10.0, 0.0, 0.0));
  region.loops.push_back(loop);
  return region;
}

ExtrudeFeatureSpec spec_of(const Region& region, double degrees) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions.push_back(region);
  spec.side1.distance = 5.0;
  spec.side1.taper = degrees * kPi / 180.0;
  return spec;
}

int solids_of(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  return solids;
}

// A valid solid of the expected volume from the sketch plane to 5 mm,
// built within the normal time.
void check_tapered(const char* what, const Region& region, double degrees, double expected) {
  const auto start = std::chrono::steady_clock::now();
  ShapePtr shape;
  std::string error;
  try {
    shape = extrude_feature(spec_of(region, degrees));
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  const double seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("%s: %.2f s%s%s\n", what, seconds, error.empty() ? "" : ", ", error_message(error).c_str());
  CHECK(mitcad::test_time::within(seconds, 60.0, what));
  CHECK(shape != nullptr);
  if (!shape) {
    return;
  }
  const bool valid = BRepCheck_Analyzer(shape->occt()).IsValid();
  const double got = volume(*shape);
  std::printf("%s: volume %.9f (expected %.9f), %d solid(s)%s\n", what, got, expected, solids_of(*shape),
              valid ? "" : ", INVALID");
  CHECK(valid);
  CHECK(solids_of(*shape) == 1);
  CHECK_NEAR_TOL(got, expected, 1e-6);
  const BoundingBox box = bounding_box(*shape);
  CHECK(near(box.max.Z(), 5.0, 1e-7) && near(box.min.Z(), 0.0));
}

void test_untapered() {
  // The ring's area 21 pi, the neck's 231.443491904.
  check_tapered("ring, no taper", ring(), 0.0, 21.0 * kPi * 5.0);
  check_tapered("neck, no taper", neck(), 0.0, 231.443491903866 * 5.0);
}

void test_ring_no_meeting() {
  // 5 degrees: the far end's offset 0.437 mm, short of the 0.5 where the
  // thin side's walls meet: pi (105 - 175 tan 5).
  check_tapered("ring, 5 degrees in", ring(), -5.0, 281.767823670978);
}

void test_ring_walls_meeting() {
  check_tapered("ring, 10 degrees in", ring(), -10.0, 235.569249887497);
  check_tapered("ring, 20 degrees in", ring(), -20.0, 160.000068950134);
}

void test_neck_no_closing() {
  check_tapered("neck, 5 degrees in", neck(), -5.0, 1060.807373504610);
}

void test_neck_closing() {
  check_tapered("neck, 10 degrees in", neck(), -10.0, 967.743436182665);
  check_tapered("neck, 20 degrees in", neck(), -20.0, 795.775350700521);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(taper_walls_across) {
  test::guarded("test_untapered", test::test_untapered);
  test::guarded("test_ring_no_meeting", test::test_ring_no_meeting);
  test::guarded("test_ring_walls_meeting", test::test_ring_walls_meeting);
  test::guarded("test_neck_no_closing", test::test_neck_no_closing);
  test::guarded("test_neck_closing", test::test_neck_closing);
  if (test::failures == 0) {
    std::puts("test_taper_walls_across: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
