// SPDX-License-Identifier: MIT
// Points as a sweep's profiles (mitcad#4115): a 10 mm circle at the middle
// of a 100 mm arc swept with a point at each end of the arc is one valid
// closed solid whose tips lie on the arc's ends within 0.01 mm, about a
// third of the cylinder's volume (each side narrows from the profile to its
// point); the same with the profile at the arc's start and the point at its
// end; a square twisted a quarter turn over the arc. A point 0.1 mm off the arc's end, a point at the end where the
// profile lies and a profile with a hole are refused in words. The
// reproduction of the report as a loft: the arc's start point, the circle
// and its end point along the arc as the centre line build one valid solid
// with a tip at each point.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <exception>
#include <limits>
#include <stdexcept>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kLength = 100.0;           // the arc's length
constexpr double kRadius = 200.0 / kPi;     // a quarter turn 100 mm long
constexpr double kProfileRadius = 5.0;      // the 10 mm circle
constexpr double kTip = 0.01;               // mm, a tip off the arc's end
const double kRoot = std::sqrt(0.5);

// A quarter of a circle in the XY plane about (0, -R, 0) from 45 to 135
// degrees, counter-clockwise: from (R/sqrt2, R/sqrt2 - R) through the
// origin, where it runs along -X, to (-R/sqrt2, R/sqrt2 - R).
Path arc_path() {
  ModelCurve arc;
  arc.kind = ModelCurveKind::Conic;
  arc.center = gp_Pnt(0.0, -kRadius, 0.0);
  arc.normal = gp_Dir(0.0, 0.0, 1.0);
  arc.x_axis = gp_Dir(1.0, 0.0, 0.0);
  arc.major = kRadius;
  arc.minor = kRadius;
  arc.first = kPi / 4.0;
  arc.last = 3.0 * kPi / 4.0;
  return {{"c1", arc}};
}

gp_Pnt arc_start() { return gp_Pnt(kRadius * kRoot, kRadius * kRoot - kRadius, 0.0); }
gp_Pnt arc_end() { return gp_Pnt(-kRadius * kRoot, kRadius * kRoot - kRadius, 0.0); }

// The YZ plane through the arc's middle (the origin), square to the arc.
Frame middle_frame() {
  Frame frame;
  frame.origin = gp_Pnt(0.0, 0.0, 0.0);
  frame.x_axis = gp_Dir(0.0, 1.0, 0.0);
  frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  return frame;
}

// The plane square to the arc at its start.
Frame start_frame() {
  Frame frame;
  frame.origin = arc_start();
  frame.x_axis = gp_Dir(kRoot, kRoot, 0.0); // the radius out from the centre
  frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  return frame;
}

Region named(Region region) {
  region.name = "r1";
  int name = 10;
  for (Loop& loop : region.loops) {
    for (Segment& segment : loop.segments) {
      segment.name = "c" + std::to_string(name++);
    }
  }
  return region;
}

Region circle() { return named(circle_region(0.0, 0.0, kProfileRadius)); }

Region square() { return named(rectangle_region(-3.0, -3.0, 6.0, 6.0)); }

SweepSpec tipped(const Region& region, bool start, bool end) {
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame = middle_frame();
  spec.regions = {region};
  spec.path = arc_path();
  spec.extent1 = 1.0;
  spec.extent2 = 1.0;
  if (start) {
    spec.start_tip = arc_start();
  }
  if (end) {
    spec.end_tip = arc_end();
  }
  return spec;
}

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

int solid_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++count;
  }
  return count;
}

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

// How far the shape's vertex nearest to `point` lies from it.
double nearest_vertex(const Shape& shape, const gp_Pnt& point) {
  double best = std::numeric_limits<double>::infinity();
  for (TopExp_Explorer v(shape.occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    best = std::min(best, BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(point));
  }
  return best;
}

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

bool has_face(const Shape& shape, const std::string& name) { return !shape.find_faces(name).empty(); }

ShapePtr built(const char* what, const SweepSpec& spec) {
  try {
    return sweep(spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  return nullptr;
}

// One valid closed solid, a tip within 0.01 mm of each end asked for, its
// volume `share` of the profile's area times `length` (each side narrowing
// to a point holds about a third of its prism; 20 % either way).
void check_tipped(const char* what, const ShapePtr& swept, bool start, bool end, double area, double whole,
                  double share) {
  CHECK(swept != nullptr);
  if (!swept) {
    return;
  }
  CHECK(valid(*swept));
  CHECK(solid_count(*swept) == 1);
  const double volume = volume_of(*swept);
  CHECK(volume > 0.8 * share * area * whole);
  CHECK(volume < 1.2 * share * area * whole);
  if (start) {
    CHECK(nearest_vertex(*swept, arc_start()) <= kTip);
  }
  if (end) {
    CHECK(nearest_vertex(*swept, arc_end()) <= kTip);
  }
  std::printf("%s: volume %.4f (%.4f of the prism), tips %.6f %.6f\n", what, volume, volume / (area * whole),
              start ? nearest_vertex(*swept, arc_start()) : 0.0, end ? nearest_vertex(*swept, arc_end()) : 0.0);
}

// The ticket's case: the circle at the middle, a point at each end.
void test_circle_both_ends() {
  const double area = kPi * kProfileRadius * kProfileRadius;
  const ShapePtr swept = built("circle to both ends", tipped(circle(), true, true));
  check_tipped("circle to both ends", swept, true, true, area, kLength, 1.0 / 3.0);
  if (swept) {
    // No caps: both ends are tips; the sides keep the circle's name.
    CHECK(!has_face(*swept, "F5:start(r1)"));
    CHECK(!has_face(*swept, "F5:end(r1)"));
    CHECK(has_face(*swept, "F5:side(c10)"));
  }
}

// A twist turns the square as it narrows (its copies lofted to the points):
// by 90 degrees over the whole arc, so 25 mm past the profile (112.5 degrees
// round the arc) the square, its side 3 there, half of the profile's, is
// turned 22.5 degrees right-handed about the path. Its corners, 2.12 from
// the path, then lie 22.5 degrees from the arc's radius towards Z (and every
// 90 from there), not 45: a point 1.9 from the path at 22.5 degrees is
// inside. Without the twist that point would lie 1.755 out along a side's
// normal and turned the other way 1.9, past the side at 1.5, as the point at
// 67.5 degrees does here.
void test_twisted_square() {
  SweepSpec spec = tipped(square(), true, true);
  spec.twist = kPi / 2.0;
  const ShapePtr swept = built("twisted square to both ends", spec);
  check_tipped("twisted square to both ends", swept, true, true, 36.0, kLength, 1.0 / 3.0);
  if (swept) {
    const double along = 5.0 * kPi / 8.0; // 112.5 degrees
    const gp_Vec radial(std::cos(along), std::sin(along), 0.0);
    const gp_Pnt middle = gp_Pnt(0.0, -kRadius, 0.0).Translated(radial * kRadius);
    const auto off = [&](double angle) {
      const gp_Vec up(0.0, 0.0, 1.0);
      return middle.Translated(radial * (1.9 * std::cos(angle)) + up * (1.9 * std::sin(angle)));
    };
    CHECK(inside(*swept, off(kPi / 8.0)));
    CHECK(!inside(*swept, off(3.0 * kPi / 8.0)));
  }
}

// The profile at the arc's start, the point at its end: one side, the cap
// at the profile is start.
void test_profile_at_start() {
  SweepSpec spec = tipped(circle(), false, true);
  spec.frame = start_frame();
  const double area = kPi * kProfileRadius * kProfileRadius;
  const ShapePtr swept = built("circle at the start to the end", spec);
  check_tipped("circle at the start to the end", swept, false, true, area, kLength, 1.0 / 3.0);
  if (swept) {
    CHECK(has_face(*swept, "F5:start(r1)"));
    CHECK(!has_face(*swept, "F5:end(r1)"));
  }
}

// Refused in words.
void test_refused() {
  const auto refusal = [](const SweepSpec& spec) {
    try {
      sweep(spec);
    } catch (const std::invalid_argument& error) {
      return std::string(error.what());
    } catch (const std::exception& error) {
      return std::string("not in words: ") + error.what();
    }
    return std::string("built");
  };
  SweepSpec off = tipped(circle(), false, true);
  off.end_tip = arc_end().Translated(gp_Vec(0.0, 0.0, 0.1));
  CHECK(refusal(off).find("a point can only be a profile at an end of the path") != std::string::npos);
  SweepSpec at_profile = tipped(circle(), true, false);
  at_profile.frame = start_frame();
  CHECK(refusal(at_profile).find("away from the profile") != std::string::npos);
  SweepSpec holed = tipped(circle(), true, true);
  holed.regions.front().loops.push_back(circle_region(0.0, 0.0, 2.0).loops.front());
  CHECK(refusal(holed).find("without holes") != std::string::npos);
  SweepSpec tapered = tipped(circle(), true, true);
  tapered.taper = 0.1;
  CHECK(refusal(tapered).find("the point sizes the profile") != std::string::npos);
}

// The reproduction as a loft (Wanted 1): the arc's start point, the circle
// at its middle and its end point, along the arc as the centre line.
void test_loft_along_centre_line() {
  LoftSpec spec;
  spec.feature = "F6";
  LoftSection first;
  first.kind = LoftSection::Kind::Point;
  first.point = arc_start();
  LoftSection middle;
  middle.kind = LoftSection::Kind::Region;
  middle.frame = middle_frame();
  middle.region = circle();
  LoftSection last;
  last.kind = LoftSection::Kind::Point;
  last.point = arc_end();
  spec.sections = {first, middle, last};
  spec.centerline = arc_path();
  spec.start.kind = LoftEnd::Kind::PointSharp;
  spec.end.kind = LoftEnd::Kind::PointSharp;
  ShapePtr lofted;
  try {
    lofted = loft(spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "loft point, circle, point along the arc: %s\n", error.what());
  }
  CHECK(lofted != nullptr);
  if (!lofted) {
    return;
  }
  CHECK(valid(*lofted));
  CHECK(solid_count(*lofted) == 1);
  CHECK(volume_of(*lofted) > 0.0);
  CHECK(volume_of(*lofted) < kPi * kProfileRadius * kProfileRadius * kLength);
  CHECK(nearest_vertex(*lofted, arc_start()) <= kTip);
  CHECK(nearest_vertex(*lofted, arc_end()) <= kTip);
  std::printf("loft point, circle, point along the arc: volume %.4f, tips %.6f %.6f\n", volume_of(*lofted),
              nearest_vertex(*lofted, arc_start()), nearest_vertex(*lofted, arc_end()));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sweep_point_tips) {
  test::guarded("circle to both ends", test::test_circle_both_ends);
  test::guarded("twisted square", test::test_twisted_square);
  test::guarded("profile at the start", test::test_profile_at_start);
  test::guarded("refused", test::test_refused);
  test::guarded("loft along the centre line", test::test_loft_along_centre_line);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("sweep point tips: all checks passed\n");
  return 0;
}
