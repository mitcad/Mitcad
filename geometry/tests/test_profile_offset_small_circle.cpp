// SPDX-License-Identifier: MIT
// The profile offset of a small circle (mitcad#4364, GitHub
// mitcad/Mitcad#1510): the reporter's sketch is one circle of diameter
// 1 mm, extruded with an inward Profile Offset. OCCT's offset of a face
// bounded by a lone circle of radius 1 or less computed the map of
// bisectors of that circle and crashed in it (OCCT port patch 4364); now
// the circle is offset as a circle, and an inward offset of its radius or
// more is refused in words. Run without OCCT's crash handlers: a crash
// ends the test.
//
// Circles of radius 0.5 (the reporter's) and 1 at the origin, and of
// radius 0.5 away from it; offsets inward and outward give one circle of
// the radius less or more the distance, named after the sketch circle; an
// inward offset of the radius or more leaves nothing.

#include <cstdio>
#include <string>
#include <vector>

#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/profile_offset.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

Region disc(double cx, double cy, double radius) {
  Segment circle;
  circle.name = "c2";
  circle.kind = SegmentKind::Circle;
  circle.center = gp_Pnt2d(cx, cy);
  circle.radius = radius;
  Region region;
  region.name = "r{c2}";
  region.loops.push_back(Loop{{circle}});
  return region;
}

// The region offset by `distance` is one circle about the same centre of
// radius `expected`, named as the sketch's.
void check_circle(double cx, double cy, double radius, double distance, double expected) {
  std::printf("radius %g at (%g, %g) offset by %g\n", radius, cx, cy, distance);
  const std::vector<Region> out = offset_regions(Frame(), {disc(cx, cy, radius)}, distance);
  CHECK(out.size() == 1);
  if (out.size() != 1) {
    return;
  }
  CHECK(out.front().name == "r{c2}");
  CHECK(out.front().loops.size() == 1);
  if (out.front().loops.size() != 1) {
    return;
  }
  const std::vector<Segment>& segments = out.front().loops.front().segments;
  CHECK(segments.size() == 1);
  if (segments.size() != 1) {
    return;
  }
  CHECK(segments.front().kind == SegmentKind::Circle);
  CHECK(segments.front().name == "c2");
  CHECK_NEAR(segments.front().radius, expected);
  CHECK_NEAR(segments.front().center.X(), cx);
  CHECK_NEAR(segments.front().center.Y(), cy);
}

void test_the_reported_circle_offset_inward_and_outward() {
  check_circle(0.0, 0.0, 0.5, -0.1, 0.4);
  check_circle(0.0, 0.0, 0.5, -0.25, 0.25);
  check_circle(0.0, 0.0, 0.5, -0.45, 0.05);
  check_circle(0.0, 0.0, 0.5, 0.1, 0.6);
  check_circle(0.0, 0.0, 0.5, 2.0, 2.5);
}

void test_circles_of_radius_one_and_away_from_the_origin() {
  check_circle(0.0, 0.0, 1.0, -0.5, 0.5);
  check_circle(0.0, 0.0, 1.0, 0.5, 1.5);
  check_circle(7.0, -3.0, 0.5, -0.2, 0.3);
  check_circle(7.0, -3.0, 0.5, 0.2, 0.7);
}

void test_an_inward_offset_of_the_radius_or_more_is_refused() {
  for (const double distance : {-0.5, -0.6, -3.0}) {
    std::printf("radius 0.5 offset by %g: refused\n", distance);
    CHECK(throws_with([&] { offset_regions(Frame(), {disc(0.0, 0.0, 0.5)}, distance); },
                      "nothing of it would be left"));
  }
  CHECK(throws_with([] { offset_regions(Frame(), {disc(0.0, 0.0, 1.0)}, -1.0); }, "nothing of it would be left"));
  // The same circle offset again afterwards: as before.
  check_circle(0.0, 0.0, 0.5, -0.1, 0.4);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(profile_offset_small_circle) {
  test::guarded("test_the_reported_circle_offset_inward_and_outward",
                test::test_the_reported_circle_offset_inward_and_outward);
  test::guarded("test_circles_of_radius_one_and_away_from_the_origin",
                test::test_circles_of_radius_one_and_away_from_the_origin);
  test::guarded("test_an_inward_offset_of_the_radius_or_more_is_refused",
                test::test_an_inward_offset_of_the_radius_or_more_is_refused);
  if (test::failures == 0) {
    std::puts("test_profile_offset_small_circle: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
