// SPDX-License-Identifier: MIT
// Profile offsets (mitcad#3211): sketch regions offset in their plane for a
// solid Extrude or Revolve. A 20 x 10 plate with a 2 mm hole offset
// outward and inward (the area grows and the hole shrinks, or the other
// way), the hole an outward offset closes left out, a circle staying a
// circle, the segments named after their sources, on a tilted frame too;
// and the offsets that cannot be made said in words: an inward one that
// leaves nothing, one that splits a plate into two, a distance that is no
// number.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <limits>
#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/profile_offset.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

Segment circle(const std::string& name, double cx, double cy, double radius) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Circle;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  return s;
}

// A closed polygon of lines named l0, l1, ...
Loop polygon(const std::vector<gp_Pnt2d>& corners) {
  Loop loop;
  for (std::size_t i = 0; i < corners.size(); ++i) {
    const gp_Pnt2d& a = corners[i];
    const gp_Pnt2d& b = corners[(i + 1) % corners.size()];
    loop.segments.push_back(line("l" + std::to_string(i), a.X(), a.Y(), b.X(), b.Y()));
  }
  return loop;
}

// The 20 x 10 plate with a hole of radius 2 in its middle.
Region plate() {
  Region region;
  region.name = "plate";
  region.loops.push_back(polygon({{0, 0}, {20, 0}, {20, 10}, {0, 10}}));
  region.loops.push_back(Loop{{circle("hole", 10, 5, 2)}});
  return region;
}

double area_of(const std::vector<Region>& regions, const Frame& frame = Frame()) {
  return mass_properties(*profile_shape(frame, regions)).area;
}

bool names_all_from(const Region& region, const std::vector<std::string>& sources) {
  for (const Loop& loop : region.loops) {
    for (const Segment& segment : loop.segments) {
      bool found = false;
      for (const std::string& source : sources) {
        found = found || segment.name == source;
      }
      if (!found) {
        return false;
      }
    }
  }
  return true;
}

void test_outward_grows_the_plate_and_shrinks_its_hole() {
  const std::vector<Region> out = offset_regions(Frame(), {plate()}, 1.0);
  CHECK(out.size() == 1);
  CHECK(out.front().name == "plate");
  CHECK(out.front().loops.size() == 2);
  CHECK_NEAR(area_of(out), 22.0 * 12.0 - kPi * 1.0);
  CHECK(names_all_from(out.front(), {"l0", "l1", "l2", "l3", "hole"}));
  // The outline is four lines again (sharp corners), the hole a circle.
  CHECK(out.front().loops[0].segments.size() == 4);
  CHECK(out.front().loops[1].segments.size() == 1);
  CHECK(out.front().loops[1].segments[0].kind == SegmentKind::Circle);
  CHECK_NEAR(out.front().loops[1].segments[0].radius, 1.0);
}

void test_inward_shrinks_the_plate_and_grows_its_hole() {
  const std::vector<Region> in = offset_regions(Frame(), {plate()}, -1.0);
  CHECK(in.size() == 1);
  CHECK(in.front().loops.size() == 2);
  CHECK_NEAR(area_of(in), 18.0 * 8.0 - kPi * 9.0);
  CHECK(names_all_from(in.front(), {"l0", "l1", "l2", "l3", "hole"}));
}

void test_outward_offset_closes_the_hole() {
  const std::vector<Region> out = offset_regions(Frame(), {plate()}, 3.0);
  CHECK(out.front().loops.size() == 1);
  CHECK_NEAR(area_of(out), 26.0 * 16.0);
}

void test_zero_keeps_the_regions() {
  const std::vector<Region> same = offset_regions(Frame(), {plate()}, 0.0);
  CHECK(same.size() == 1);
  CHECK_NEAR(area_of(same), 200.0 - kPi * 4.0);
}

void test_offset_on_a_tilted_frame() {
  Frame frame;
  frame.origin = gp_Pnt(5, -3, 7);
  frame.x_axis = gp_Dir(0, 1, 0);
  frame.y_axis = gp_Dir(0, 0, 1);
  const std::vector<Region> out = offset_regions(frame, {plate()}, 0.5);
  CHECK_NEAR(area_of(out, frame), 21.0 * 11.0 - kPi * 1.5 * 1.5);
  // In sketch coordinates: the outline from -0.5 to 20.5 along x.
  double low = 1e9;
  double high = -1e9;
  for (const Segment& s : out.front().loops[0].segments) {
    low = std::min({low, s.start.X(), s.end.X()});
    high = std::max({high, s.start.X(), s.end.X()});
  }
  CHECK_NEAR(low, -0.5);
  CHECK_NEAR(high, 20.5);
}

void test_inward_offset_that_leaves_nothing_is_refused() {
  CHECK(throws_with([] { offset_regions(Frame(), {plate()}, -6.0); }, "nothing of it would be left"));
}

void test_inward_offset_that_splits_a_profile_is_refused() {
  // Two 10 x 10 squares joined by a neck 2 wide: 1.5 inward takes the neck.
  Region dumbbell;
  dumbbell.name = "dumbbell";
  dumbbell.loops.push_back(polygon({{0, 0},
                                    {10, 0},
                                    {10, 4},
                                    {20, 4},
                                    {20, 0},
                                    {30, 0},
                                    {30, 10},
                                    {20, 10},
                                    {20, 6},
                                    {10, 6},
                                    {10, 10},
                                    {0, 10}}));
  CHECK(throws_with([&] { offset_regions(Frame(), {dumbbell}, -1.5); }, "splits a profile"));
  // 0.5 inward keeps it whole.
  const std::vector<Region> in = offset_regions(Frame(), {dumbbell}, -0.5);
  CHECK_NEAR(area_of(in), 2.0 * 9.0 * 9.0 + 11.0 * 1.0);
}

void test_distance_that_is_no_number_is_refused() {
  CHECK(throws_with(
      [] { offset_regions(Frame(), {plate()}, std::numeric_limits<double>::quiet_NaN()); }, "not a number"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(profile_offset) {
  test::guarded("test_outward_grows_the_plate_and_shrinks_its_hole",
                test::test_outward_grows_the_plate_and_shrinks_its_hole);
  test::guarded("test_inward_shrinks_the_plate_and_grows_its_hole",
                test::test_inward_shrinks_the_plate_and_grows_its_hole);
  test::guarded("test_outward_offset_closes_the_hole", test::test_outward_offset_closes_the_hole);
  test::guarded("test_zero_keeps_the_regions", test::test_zero_keeps_the_regions);
  test::guarded("test_offset_on_a_tilted_frame", test::test_offset_on_a_tilted_frame);
  test::guarded("test_inward_offset_that_leaves_nothing_is_refused",
                test::test_inward_offset_that_leaves_nothing_is_refused);
  test::guarded("test_inward_offset_that_splits_a_profile_is_refused",
                test::test_inward_offset_that_splits_a_profile_is_refused);
  test::guarded("test_distance_that_is_no_number_is_refused", test::test_distance_that_is_no_number_is_refused);
  if (test::failures == 0) {
    std::puts("test_profile_offset: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
