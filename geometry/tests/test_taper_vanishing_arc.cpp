// SPDX-License-Identifier: MIT
// A narrowing taper whose walls run past their meeting next to a short arc
// (mitcad#4778, the reported tapered Extrude Cut of GitHub
// mitcad/Mitcad#1625). The profile: inside a circle of radius 4.5 about
// (10.5, -0.6), outside a circle of radius 1 about (8, 3) and one of
// radius 6.8 about the origin, above the line y = -5 (which cuts the first
// circle 0.1 deep): one loop of a line and five arcs. Leaning in, the
// walls of the two cut-out circles grow towards each other and squeeze out
// the first circle's arc between them (12.5 degrees, 0.98 mm long) where
// the profile is offset by 0.637 mm. The draft leaned those walls past
// their meeting and did not return (a 5 mm Cut at 30 degrees ran for over
// 40 minutes); the taper is now resolved before the draft
// (geometry/src/sweep.cpp, edge_vanishes_on_the_way).
//
// The section at height h is the profile offset in by h tan(angle): the
// common part of the smaller circle, the outsides of the larger ones and
// the raised line (each moved by the same distance). Its area comes from
// the boundary's arcs (Green's theorem) and the volumes below integrate it
// over the height between its changes (Gauss-Legendre, worked out apart
// from MitCad): 5 degrees no change (the draft, as before), 10 degrees the
// arc gone 3.613 mm up, 30 degrees 1.104 mm up; at 45 degrees the whole
// profile closes 3.941 mm up, before the end, and the taper says so. Each
// computes within the normal time.
//
// The reporter's region also had a hole, a circle of radius 2.25 about the
// first circle's centre: its offset grows towards the notch's and the
// bite's, so the loops' walls meet on the way up, and the draft of that
// holed profile did not return either (the holed cases below:
// loops_meet_on_the_way). At the reported angle the ring closes 1.949 mm
// up and ends there in its ridge.

#include <chrono>
#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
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

struct Circle {
  double x;
  double y;
  double r;
};

constexpr Circle kOuter{10.5, -0.6, 4.5}; // the material inside
constexpr Circle kNotch{8.0, 3.0, 1.0};   // the material outside
constexpr Circle kBite{0.0, 0.0, 6.8};    // the material outside
constexpr double kLine = -5.0;            // the material above
constexpr Circle kHole{10.5, -0.6, 2.25}; // the reported region's hole

// Where two circles cross: the point on the left of the line from a's
// centre to b's (`left`), else on its right.
gp_Pnt2d crossing(const Circle& a, const Circle& b, bool left) {
  const double dx = b.x - a.x;
  const double dy = b.y - a.y;
  const double distance = std::hypot(dx, dy);
  const double along = (a.r * a.r - b.r * b.r + distance * distance) / (2.0 * distance);
  const double h = std::sqrt(a.r * a.r - along * along) * (left ? 1.0 : -1.0);
  const double mx = a.x + along * dx / distance;
  const double my = a.y + along * dy / distance;
  return gp_Pnt2d(mx - h * dy / distance, my + h * dx / distance);
}

double angle_at(const Circle& c, const gp_Pnt2d& p) { return std::atan2(p.Y() - c.y, p.X() - c.x); }

// The arc of `c` anticlockwise from `from` to `to`.
Segment arc(const char* name, const Circle& c, const gp_Pnt2d& from, const gp_Pnt2d& to) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Arc;
  segment.center = gp_Pnt2d(c.x, c.y);
  segment.radius = c.r;
  segment.start_angle = angle_at(c, from);
  segment.end_angle = angle_at(c, to);
  if (segment.end_angle <= segment.start_angle) {
    segment.end_angle += 2.0 * kPi;
  }
  return segment;
}

// The profile, with the hole (kHole) where `holed`.
Region profile(bool holed) {
  const double half = std::sqrt(kOuter.r * kOuter.r - (kLine - kOuter.y) * (kLine - kOuter.y));
  const gp_Pnt2d line_left(kOuter.x - half, kLine);
  const gp_Pnt2d line_right(kOuter.x + half, kLine);
  // The notch's crossings: (8.82, 3.57) on the right, (7.18, 2.43) on the
  // left; the bite's: (6.60, 1.64) above, (6.37, -2.38) below.
  const gp_Pnt2d notch_right = crossing(kOuter, kNotch, false);
  const gp_Pnt2d notch_left = crossing(kOuter, kNotch, true);
  const gp_Pnt2d bite_high = crossing(kOuter, kBite, false);
  const gp_Pnt2d bite_low = crossing(kOuter, kBite, true);
  Loop loop;
  Segment line;
  line.name = "c1[c6,c2]";
  line.kind = SegmentKind::Line;
  line.start = line_left;
  line.end = line_right;
  loop.segments.push_back(line);
  loop.segments.push_back(arc("c2[c1,c3]", kOuter, line_right, notch_right));
  loop.segments.push_back(arc("c3[c2,c4]", kNotch, notch_left, notch_right)); // the notch, inside kOuter
  loop.segments.push_back(arc("c4[c3,c5]", kOuter, notch_left, bite_high));  // the short arc
  loop.segments.push_back(arc("c5[c4,c6]", kBite, bite_low, bite_high));
  loop.segments.push_back(arc("c6[c5,c1]", kOuter, bite_low, line_left));
  Region region;
  region.name = "r{c1[c6,c2],c2[c1,c3],c3[c2,c4],c4[c3,c5],c5[c4,c6],c6[c5,c1]}";
  region.loops.push_back(loop);
  if (holed) {
    Segment hole;
    hole.name = "c7";
    hole.kind = SegmentKind::Circle;
    hole.center = gp_Pnt2d(kHole.x, kHole.y);
    hole.radius = kHole.r;
    region.name = "r{c1[c6,c2],c2[c1,c3],c3[c2,c4],c4[c3,c5],c5[c4,c6],c6[c5,c1],c7}";
    region.loops.push_back(Loop{{hole}});
  }
  return region;
}

ExtrudeFeatureSpec spec_of(double degrees, bool holed) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions.push_back(profile(holed));
  spec.side1.distance = 5.0;
  spec.side1.taper = degrees * kPi / 180.0;
  return spec;
}

// The extrusion and how long it took, or null with the error's text.
ShapePtr extruded(const char* what, double degrees, std::string& error, double& seconds, bool holed = false) {
  const auto start = std::chrono::steady_clock::now();
  ShapePtr shape;
  try {
    shape = extrude_feature(spec_of(degrees, holed));
  } catch (const std::exception& failure) {
    error = failure.what();
  }
  seconds = std::chrono::duration<double>(std::chrono::steady_clock::now() - start).count();
  std::printf("%s: %.2f s%s%s\n", what, seconds, error.empty() ? "" : ", ", error_message(error).c_str());
  return shape;
}

// A valid solid of the expected volume from the sketch plane to `top`
// (5 mm, the end, unless a ring ends in its ridge below), built within the
// normal time.
void check_tapered(const char* what, double degrees, double expected, bool holed = false, double top = 5.0) {
  std::string error;
  double seconds = 0.0;
  const ShapePtr shape = extruded(what, degrees, error, seconds, holed);
  CHECK(mitcad::test_time::within(seconds, 60.0, what));
  CHECK(shape != nullptr);
  if (!shape) {
    return;
  }
  const bool valid = BRepCheck_Analyzer(shape->occt()).IsValid();
  const double got = volume(*shape);
  std::printf("%s: volume %.9f (expected %.9f)%s\n", what, got, expected, valid ? "" : ", INVALID");
  CHECK(valid);
  CHECK_NEAR_TOL(got, expected, 1e-6);
  const BoundingBox box = bounding_box(*shape);
  // (A ridge's height as the ring test's, mitcad#235, to 1e-6.)
  CHECK(near(box.max.Z(), top, top < 5.0 ? 1e-6 : 1e-7) && near(box.min.Z(), 0.0));
}

void test_untapered_prism() {
  // The profile's area 59.638093775 mm2, 5 mm up.
  check_tapered("no taper", 0.0, 59.638093774994 * 5.0);
}

void test_no_change_on_the_way() {
  // 5 degrees: offset 0.437 mm at the top, short of the arc's 0.637.
  check_tapered("5 degrees in", -5.0, 267.344933497);
}

void test_arc_vanishing_high_up() {
  check_tapered("10 degrees in", -10.0, 238.408212510);
}

void test_arc_vanishing_low_down() {
  // The reported angle.
  check_tapered("30 degrees in", -30.0, 137.614928584);
}

void check_closing(const char* what, double degrees, bool holed) {
  std::string error;
  double seconds = 0.0;
  const ShapePtr shape = extruded(what, degrees, error, seconds, holed);
  CHECK(mitcad::test_time::within(seconds, 60.0, what));
  CHECK(shape == nullptr);
  CHECK(error_message(error) == "the taper closes the whole profile before the end of the extrusion; "
                                "make the angle or the distance smaller");
}

void test_whole_profile_closing() {
  // 45 degrees: the profile closes 3.941 mm up, before the end.
  check_closing("45 degrees in", -45.0, false);
}

// The region as the reporter's sketch has it: with the hole, a ring
// 2.25 mm wide less the notch and the bites (59.638093775 - 15.904312809 =
// 43.733780966 mm2). Leaning in, the hole's wall meets the notch's at an
// offset of 0.567 mm (the gap between them 1.133 mm), before the arc
// vanishes (0.637), then the bite's (0.733); the ring closes along a
// whole arc where the offset is 1.125 mm, half its width.
void test_holed_untapered_prism() { check_tapered("holed, no taper", 0.0, 43.733780966196 * 5.0, true); }

void test_holed_no_change_on_the_way() {
  // 5 degrees: offset 0.437 mm at the top, short of the 0.567 (the draft,
  // as before).
  check_tapered("holed, 5 degrees in", -5.0, 171.360905323, true);
}

void test_holed_loops_meeting() {
  // 10 degrees: the hole meets the notch 3.213 mm up, the arc vanishes
  // 3.613 mm up, the hole meets the bite 4.160 mm up.
  check_tapered("holed, 10 degrees in", -10.0, 124.510949832, true);
}

void test_holed_closing() {
  // The reported angle: the ring closes 1.125 sqrt(3) = 1.949 mm up, before
  // the end, along a whole arc of its middle circle, and ends in that
  // ridge, as a ring whose walls meet does (mitcad#235; the outline's taper
  // less the hole's): its offset's area integrated up to there.
  check_tapered("holed, 30 degrees in", -30.0, 39.517904771, true, 1.125 * std::sqrt(3.0));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(taper_vanishing_arc) {
  test::guarded("test_untapered_prism", test::test_untapered_prism);
  test::guarded("test_no_change_on_the_way", test::test_no_change_on_the_way);
  test::guarded("test_arc_vanishing_high_up", test::test_arc_vanishing_high_up);
  test::guarded("test_arc_vanishing_low_down", test::test_arc_vanishing_low_down);
  test::guarded("test_whole_profile_closing", test::test_whole_profile_closing);
  test::guarded("test_holed_untapered_prism", test::test_holed_untapered_prism);
  test::guarded("test_holed_no_change_on_the_way", test::test_holed_no_change_on_the_way);
  test::guarded("test_holed_loops_meeting", test::test_holed_loops_meeting);
  test::guarded("test_holed_closing", test::test_holed_closing);
  if (test::failures == 0) {
    std::puts("test_taper_vanishing_arc: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
