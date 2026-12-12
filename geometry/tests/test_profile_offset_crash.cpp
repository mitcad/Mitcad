// SPDX-License-Identifier: MIT
// A crash inside the geometry kernel's offset of sketch profiles is the
// profile offset's error, and MitCad goes on (mitcad#4364, GitHub
// mitcad/Mitcad#1510: the offset of a small circle crashed OCCT's map of
// bisectors outside any operation, ending the application). Run with
// MITCAD_TEST_OCCT_CRASH="profile offset", which crashes the offset as a
// segmentation fault inside OCCT would, with OCCT's crash handlers
// installed as the application installs them.
//
// A 20 x 10 plate with a round hole of radius 2 in its middle, offset 1
// outward and 1 inward: each throws an error naming the profile offset
// instead of ending the process, also the second time; a distance of zero
// asks nothing of the kernel and keeps the plate.

#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/profile_offset.hpp"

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

Region plate() {
  Region region;
  region.name = "plate";
  Loop outline;
  outline.segments = {line("l0", 0, 0, 20, 0), line("l1", 20, 0, 20, 10), line("l2", 20, 10, 0, 10),
                      line("l3", 0, 10, 0, 0)};
  region.loops.push_back(outline);
  Segment hole;
  hole.name = "hole";
  hole.kind = SegmentKind::Circle;
  hole.center = gp_Pnt2d(10, 5);
  hole.radius = 2.0;
  region.loops.push_back(Loop{{hole}});
  return region;
}

// The error the offset by `distance` throws; empty when it threw none.
std::string offset_error(double distance) {
  try {
    const std::vector<Region> result = offset_regions(Frame(), {plate()}, distance);
    std::fprintf(stderr, "the offset by %g was made: %zu regions\n", distance, result.size());
    return std::string();
  } catch (const std::exception& error) {
    return error.what();
  }
}

void test_crash_is_the_offsets_error() {
  for (const double distance : {1.0, -1.0, 1.0}) {
    const std::string error = offset_error(distance);
    std::printf("offset by %g: %s\n", distance, error.c_str());
    CHECK(error.rfind("profile offset: ", 0) == 0);
  }
  // Zero is no offset: the kernel is not asked, and the plate stays.
  const std::vector<Region> same = offset_regions(Frame(), {plate()}, 0.0);
  CHECK(same.size() == 1 && same.front().loops.size() == 2);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(profile_offset_crash) {
  // OCCT's handlers, which turn the crash into an exception, as the
  // application installs them at its start.
  mitcad::geometry::catch_occt_crashes();
  test::guarded("test_crash_is_the_offsets_error", test::test_crash_is_the_offsets_error);
  if (test::failures == 0) {
    std::puts("test_profile_offset_crash: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
