// SPDX-License-Identifier: MIT
// A narrowing taper that came back as the untapered prism (mitcad#3000,
// GitHub mitcad/Mitcad#1008). A plate 18.8 x 14 with a rounded lug 4.9
// wide on one side (19 lines) and a hole of 24 lines in the lug, extruded
// with a taper of -1 degree: the ring round the hole opens about 21 mm up,
// the lug's walls meet 140.38 mm up and the plate goes on. Up to 139 mm the
// taper was right; from 139.5 mm on, the cut of the walls' bands from the
// prism (geometry/src/taper_events.cpp, resolved_taper) gave back the prism
// unchanged, a valid solid reaching the far end, and the feature reported
// success with the volume and the straight walls of the prism.
//
// Each case must now be the tapered solid (its volume the profile's offset
// integrated over the height, worked out apart from MitCad for the report)
// or a taper error in words, never the prism. The same profile without a
// taper is the prism.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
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

namespace test {
namespace {

using namespace mitcad::geometry;

using Points = std::vector<std::pair<double, double>>;

// The plate with its lug, as the reported sketch draws it.
const Points kOutline{{0.0, 0.0},       {18.8136, 0.0},    {18.8136, 14.0},   {11.8572, 14.0},   {11.8572, 18.9007},
                      {11.7737, 19.5349}, {11.5289, 20.1259}, {11.1395, 20.6333}, {10.632, 21.0227}, {10.041, 21.2675},
                      {9.4068, 21.351},  {8.7726, 21.2675},  {8.1816, 21.0227},  {7.6742, 20.6333},  {7.2848, 20.1259},
                      {7.04, 19.5349},   {6.9565, 18.9007},  {6.9565, 14.0},     {0.0, 14.0}};

// The hole in the lug: a 24-gon about (9.40682, 18.90069), radius 1.71524.
Points hole_points() {
  Points points;
  const double cx = 9.406820641961774;
  const double cy = 18.900687359342932;
  const double r = 11.1220612177318 - cx;
  for (int i = 0; i < 24; ++i) {
    const double a = 2.0 * kPi * i / 24.0;
    points.emplace_back(cx + r * std::cos(a), cy + r * std::sin(a));
  }
  return points;
}

// A closed loop of lines c<first>.. through the points.
Loop loop_of(const Points& points, int first) {
  Loop loop;
  const int count = static_cast<int>(points.size());
  for (int i = 0; i < count; ++i) {
    Segment line;
    line.kind = SegmentKind::Line;
    line.name = "c" + std::to_string(first + i);
    const auto& [x0, y0] = points[static_cast<std::size_t>(i)];
    const auto& [x1, y1] = points[static_cast<std::size_t>((i + 1) % count)];
    line.start = gp_Pnt2d(x0, y0);
    line.end = gp_Pnt2d(x1, y1);
    loop.segments.push_back(line);
  }
  return loop;
}

// The area a loop of points encloses (the shoelace formula).
double area_of(const Points& points) {
  double twice = 0.0;
  for (std::size_t i = 0; i < points.size(); ++i) {
    const auto& [x0, y0] = points[i];
    const auto& [x1, y1] = points[(i + 1) % points.size()];
    twice += x0 * y1 - x1 * y0;
  }
  return 0.5 * std::abs(twice);
}

ExtrudeFeatureSpec lug_plate(double length, double degrees) {
  Region region;
  region.name = "r{c1,c19}";
  region.loops.push_back(loop_of(kOutline, 1));
  region.loops.push_back(loop_of(hole_points(), 20));
  ExtrudeFeatureSpec spec;
  spec.feature = "F2";
  spec.regions.push_back(region);
  spec.side1.distance = length;
  spec.side1.taper = degrees * kPi / 180.0;
  return spec;
}

// The extrusion, or null with the error's message in `error`.
ShapePtr extruded(const char* what, const ExtrudeFeatureSpec& spec, std::string& error) {
  try {
    return extrude_feature(spec);
  } catch (const std::exception& failure) {
    error = error_message(failure.what());
    std::printf("%s: %s\n", what, error.c_str());
    return nullptr;
  }
}

double prism_volume(double length) { return (area_of(kOutline) - area_of(hole_points())) * length; }

// A tapered case: a valid solid of a volume within [low, high], reaching
// the far end, or (where `may_fail`) a taper error; never the prism.
void check_tapered(const char* what, double length, double low, double high, bool may_fail) {
  std::string error;
  const ShapePtr shape = extruded(what, lug_plate(length, -1.0), error);
  if (!shape) {
    CHECK(may_fail);
    CHECK(error.find("taper") != std::string::npos);
    return;
  }
  const double got = volume(*shape);
  const bool valid = BRepCheck_Analyzer(shape->occt()).IsValid();
  std::printf("%s: volume %.3f (expected %.3f to %.3f, the prism %.3f)%s\n", what, got, low, high,
              prism_volume(length), valid ? "" : ", INVALID");
  CHECK(valid);
  CHECK(got > low && got < high);
  CHECK(got < prism_volume(length) - 1000.0);
  const BoundingBox box = bounding_box(*shape);
  CHECK(near(box.max.Z(), length, 1e-7) && near(box.min.Z(), 0.0));
}

void test_tapered_below_the_lug_closing() {
  // 139 mm: the lug's walls 0.048 mm apart at the far end. The report's
  // volume 27,886.27 mm3, MitCad's 27,886.26 before the fix.
  check_tapered("139 mm", 139.0, 27886.27 - 0.5, 27886.27 + 0.5, false);
}

void test_tapered_at_the_lug_closing() {
  // 139.5 mm, which gave the prism (40,119.30 mm3): between the volumes at
  // 139 and 140 mm (27,886.27 and 28,013.66), about halfway, the section's
  // area shrinking by little over the millimetre.
  const double middle = 0.5 * (27886.27 + 28013.66);
  check_tapered("139.5 mm", 139.5, middle - 2.0, middle + 2.0, true);
}

void test_tapered_past_the_lug_closing() {
  // The reported design's 147.399 mm, which gave the prism (42,391.03
  // mm3): the lug ends 140.38 mm up, the plate goes on; 28,930.8 mm3.
  check_tapered("147.399 mm", 147.39910016007974, 28930.8 - 1.0, 28930.8 + 1.0, true);
}

void test_no_taper_is_the_prism() {
  std::string error;
  const double length = 147.39910016007974;
  const ShapePtr shape = extruded("no taper", lug_plate(length, 0.0), error);
  CHECK(shape != nullptr);
  if (!shape) {
    return;
  }
  CHECK(BRepCheck_Analyzer(shape->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*shape), prism_volume(length), 1e-7);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(taper_unchanged_prism) {
  test::guarded("test_tapered_below_the_lug_closing", test::test_tapered_below_the_lug_closing);
  test::guarded("test_tapered_at_the_lug_closing", test::test_tapered_at_the_lug_closing);
  test::guarded("test_tapered_past_the_lug_closing", test::test_tapered_past_the_lug_closing);
  test::guarded("test_no_taper_is_the_prism", test::test_no_taper_is_the_prism);
  if (test::failures == 0) {
    std::puts("test_taper_unchanged_prism: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
