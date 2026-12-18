// SPDX-License-Identifier: MIT
// Tapers whose walls meet only at a corner's mitre (mitcad#5144, a
// follow-up of mitcad#4825): the tips of two notches that point at each
// other across a neck, and a notch's tip pointing at the wall across.
// Leaning in, a notch's tip moves into the material along its bisector,
// by the offset over the sine of half the notch's angle, faster than its
// walls; where it reaches the facing tip or wall, the profile parts in
// two. Seen before OCCT's draft, which leans such walls through each
// other and may not return there (geometry/src/sweep.cpp
// walls_meet_across, its corners' part, then the offset check), and built
// with its events resolved (resolved_taper).
//
// The tips: a 40 x 10 rectangle less two V-notches 24 mm wide at x = 20,
// one from each long side, 4.5 mm deep, which leave a neck 1 mm wide
// between their tips (20, 4.5) and (20, 5.5). Each tip moves at 1.068
// times the offset: they meet at the offset 0.468164588784523, and above
// that the profile is two pentagons, (0, 0), (8, 0), (21.333, 5), (8, 10),
// (0, 10) and its mirror, each offset with mitred corners.
//
// The tip and the wall: a 50 x 10 rectangle less one V-notch 32 mm wide at
// x = 25 from the lower long side, 9 mm deep, its tip 1 mm below the
// upper side. The tip moves at 1.147 times the offset and the upper side
// at the offset: they meet at 0.465690814950285, and above that the
// profile is two quadrilaterals, (0, 0), (9, 0), (26.778, 10), (0, 10) and
// its mirror.
//
// The volumes integrate the section's area over the 5 mm height (a
// quadratic in the offset before and after the parting, Simpson's rule on
// each; worked out apart from MitCad, the area at the parting the same
// both ways): 5 degrees in no change (the far end's offset 0.437 mm, the
// draft as before), 10 and 20 degrees the profile parting 2.655 and
// 1.286 mm up (the tips) and 2.641 and 1.279 mm up (the tip and the wall).
// The solid stays one, joined below. Each computes within the normal time.

#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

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

// A closed polygon of lines c1.. in the order of its points,
// counter-clockwise; each line's key names the lines before and after it
// as the sketch does.
Region polygon(const std::vector<std::array<double, 2>>& points) {
  const int count = static_cast<int>(points.size());
  const auto curve = [count](int k) { return "c" + std::to_string(1 + (k + count) % count); };
  Region region;
  std::string key = "r{";
  Loop loop;
  for (int i = 0; i < count; ++i) {
    Segment segment;
    segment.kind = SegmentKind::Line;
    const auto& [x0, y0] = points[static_cast<std::size_t>(i)];
    const auto& [x1, y1] = points[static_cast<std::size_t>((i + 1) % count)];
    segment.start = gp_Pnt2d(x0, y0);
    segment.end = gp_Pnt2d(x1, y1);
    segment.name = curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
    key += (i > 0 ? "," : "") + segment.name;
    loop.segments.push_back(segment);
  }
  region.loops.push_back(loop);
  region.name = key + "}";
  return region;
}

// Two notches whose tips leave a neck 1 mm wide.
Region tips() {
  return polygon({{{0.0, 0.0}},
                  {{8.0, 0.0}},
                  {{20.0, 4.5}},
                  {{32.0, 0.0}},
                  {{40.0, 0.0}},
                  {{40.0, 10.0}},
                  {{32.0, 10.0}},
                  {{20.0, 5.5}},
                  {{8.0, 10.0}},
                  {{0.0, 10.0}}});
}

// A notch whose tip lies 1 mm below the wall across.
Region tip_and_wall() {
  return polygon({{{0.0, 0.0}},
                  {{9.0, 0.0}},
                  {{25.0, 9.0}},
                  {{41.0, 0.0}},
                  {{50.0, 0.0}},
                  {{50.0, 10.0}},
                  {{0.0, 10.0}}});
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
  // The areas 292 and 356.
  check_tapered("tips, no taper", tips(), 0.0, 1460.0);
  check_tapered("tip and wall, no taper", tip_and_wall(), 0.0, 1780.0);
}

void test_no_meeting() {
  // 5 degrees: the far end's offset 0.437 mm, short of the 0.468 and
  // 0.466 where the profiles part.
  check_tapered("tips, 5 degrees in", tips(), -5.0, 1348.337454294096);
  check_tapered("tip and wall, 5 degrees in", tip_and_wall(), -5.0, 1644.873912037303);
}

void test_tips_meeting() {
  check_tapered("tips, 10 degrees in", tips(), -10.0, 1238.359898008554);
  check_tapered("tips, 20 degrees in", tips(), -20.0, 1025.888909519074);
}

void test_tip_meeting_wall() {
  check_tapered("tip and wall, 10 degrees in", tip_and_wall(), -10.0, 1511.364044398356);
  check_tapered("tip and wall, 20 degrees in", tip_and_wall(), -20.0, 1253.101162508408);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(taper_mitres_across) {
  test::guarded("test_untapered", test::test_untapered);
  test::guarded("test_no_meeting", test::test_no_meeting);
  test::guarded("test_tips_meeting", test::test_tips_meeting);
  test::guarded("test_tip_meeting_wall", test::test_tip_meeting_wall);
  if (test::failures == 0) {
    std::puts("test_taper_mitres_across: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
