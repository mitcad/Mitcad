// SPDX-License-Identifier: MIT
// Lofts along a center line in a frame of their own, and sweeps along a tight
// spline, an ellipse or a helix, that pass through themselves in a bend
// (mitcad#7065): the kernel's check takes such a solid as valid, and it was
// given with no error.
//
// - Lofts in the Frenet frame, along an auxiliary curve and about a constant
//   binormal: from a circle of 5 to one of 25 round an arc of radius 20, and
//   between two bars on the legs beside the arc that reach 25 towards its
//   center: a sound solid of positive volume with a note of the reach, the
//   radius and the place, or refused with them where the kernel makes none
//   (mitcad#7069). To a circle of 15, and with bars that reach 15: built
//   without a note, the bars' volume by Pappus.
// - A bar swept past the center of the tightest bend of an ellipse and of a
//   spline: told in the same way; clear of it built without a note, its volume
//   by Pappus.
// - Along a helix a bar in a plane through the helix's axis runs backwards from
//   the axis on: told past it, also narrowed to a point; short of it built, its
//   volume by Pappus. One square to the path does so only from the center of
//   the helix's bend on, twice as far here: past the axis it is a sound solid
//   still. A level disc does so nowhere: a twisted column wider than the bend is
//   built.
// - A surface sweep of a closed curve that grows past the center: its walls have
//   the solid's note; clear of the center none.

#include <cmath>
#include <cstdio>
#include <functional>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "../src/spine.hpp"
#include "check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 20.0; // the arc's
constexpr double kLeg = 30.0;
constexpr const char* kCrosses = "the sweep passes through itself along its path";

std::string reaches(const std::string& what, const std::string& reach, const std::string& radius) {
  return what + " reaches " + reach + "\xC2\xA0mm towards the center of a bend of the path with radius " + radius +
         "\xC2\xA0mm";
}

ModelCurve leg(const gp_Pnt& a, const gp_Pnt& b) {
  ModelCurve line;
  line.kind = ModelCurveKind::Line;
  line.start = a;
  line.end = b;
  return line;
}

// An arc of an ellipse about the origin in the XY plane, from angle `first`
// to `last`.
ModelCurve ellipse_arc(double major, double minor, double first, double last) {
  ModelCurve arc;
  arc.kind = ModelCurveKind::Conic;
  arc.center = gp_Pnt(0, 0, 0);
  arc.normal = gp_Dir(0, 0, 1);
  arc.x_axis = gp_Dir(1, 0, 0);
  arc.major = major;
  arc.minor = minor;
  arc.first = first;
  arc.last = last;
  return arc;
}

// A quarter circle from the X axis to the Y axis, alone and between two legs.
Path quarter(double radius = kRadius) { return {{"c1", ellipse_arc(radius, radius, 0.0, kPi / 2.0)}}; }

Path bent(double radius = kRadius) {
  return {{"c1", leg(gp_Pnt(radius, -kLeg, 0), gp_Pnt(radius, 0, 0))},
          {"c2", ellipse_arc(radius, radius, 0.0, kPi / 2.0)},
          {"c3", leg(gp_Pnt(0, radius, 0), gp_Pnt(-kLeg, radius, 0))}};
}

// Half an ellipse of 20 by 8 round its long end, where it bends with radius
// 8^2 / 20 = 3.2.
Path half_ellipse() { return {{"c1", ellipse_arc(20.0, 8.0, -kPi / 2.0, kPi / 2.0)}}; }

// A spline that turns right round in one plane, tightest in its middle, where
// it bends with radius 5.
Path hairpin() {
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = 3;
  curve.poles = {gp_Pnt(0, 0, 0), gp_Pnt(30, 0, 0), gp_Pnt(30, 20, 0), gp_Pnt(0, 20, 0)};
  curve.knots = {0, 0, 0, 0, 1, 1, 1, 1};
  return {{"c1", curve}};
}

// A turn of a helix about the Z axis that climbs as steeply as it turns: it
// bends with twice its radius.
Path helix(double radius) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Helix;
  curve.center = gp_Pnt(0, 0, 0);
  curve.normal = gp_Dir(0, 0, 1);
  curve.x_axis = gp_Dir(1, 0, 0);
  curve.major = radius;
  curve.minor = 2.0 * kPi * radius;
  curve.first = 0.0;
  curve.last = 2.0 * kPi;
  return {{"c1", curve}};
}

Region named(Region region) {
  region.name = "r1";
  int next = 1;
  for (Segment& segment : region.loops.front().segments) {
    segment.name = "c" + std::to_string(next++);
  }
  return region;
}

Region bar(double x, double width) { return named(rectangle_region(x, -1, width, 2)); }

Region disc(double radius) { return named(circle_region(0, 0, radius)); }

double length_of(const Path& path) { return detail::Spine(detail::path_wire(path)).length(); }

// The frame square to the path at one of its ends; its x axis points away from
// the bends' centers.
Frame square_frame(const Path& path, bool at_end = false) {
  const detail::Spine spine(detail::path_wire(path));
  const double s = at_end ? spine.length() : 0.0;
  const gp_Dir t = spine.tangent(s);
  Frame frame;
  frame.origin = spine.point(s);
  frame.x_axis = t.Crossed(gp_Dir(0, 0, 1));
  frame.y_axis = t.Crossed(frame.x_axis);
  return frame;
}

SweepSpec sweep_of(const Path& path, const Frame& frame, const Region& region) {
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame = frame;
  spec.regions = {region};
  spec.path = path;
  spec.extent1 = 1.0;
  spec.extent2 = 1.0;
  spec.orientation = SweepOrientation::Perpendicular;
  return spec;
}

double held(const Shape& shape) { return volume(shape); }

bool one_valid_solid(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  return solids == 1 && BRepCheck_Analyzer(shape.occt()).IsValid();
}

// A sweep or loft that folds: a sound solid of positive volume with a note of
// the words `noted`, or, where the kernel makes no such solid, refused with the
// words `refused`; a point as its place either way. Never without a word.
void check_folded(const std::string& what, const std::function<ShapePtr()>& build, const std::string& noted,
                  const std::string& refused) {
  std::fprintf(stderr, "-- %s\n", what.c_str());
  ShapePtr built;
  try {
    built = build();
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    std::printf("%s: refused: %s\n", what.c_str(), text.c_str());
    CHECK(text.find(refused) != std::string::npos);
    CHECK(text.find("\"places\":[{\"kind\":\"point\"") != std::string::npos);
    return;
  }
  std::printf("%s: built, %.6f mm3\n", what.c_str(), held(*built));
  CHECK(one_valid_solid(*built));
  CHECK(held(*built) > 0.0);
  CHECK(built->notes().size() == 1 && built->note_places().size() == 1);
  if (built->notes().size() == 1 && built->note_places().size() == 1) {
    std::printf("  note: %s\n", built->notes().front().c_str());
    CHECK(built->notes().front().compare(0, noted.size(), noted) == 0);
    CHECK(built->note_places().front().size() == 1 &&
          built->note_places().front().front().kind == Shape::NotePlace::Kind::Point);
  }
}

void check_built(const std::string& what, const std::function<ShapePtr()>& build, std::optional<double> volume) {
  std::fprintf(stderr, "-- %s\n", what.c_str());
  try {
    const ShapePtr built = build();
    std::printf("%s: %.6f mm3, expected %.6f\n", what.c_str(), held(*built), volume.value_or(-1.0));
    CHECK(one_valid_solid(*built));
    CHECK(held(*built) > 0.0);
    if (volume) {
      CHECK_NEAR_TOL(held(*built), *volume, 1e-3);
    }
    CHECK(built->notes().empty());
    CHECK(built->find_faces("F5:start(r1)").size() == 1 && built->find_faces("F5:end(r1)").size() == 1);
  } catch (const std::exception& error) {
    std::printf("%s: %s\n", what.c_str(), error.what());
    CHECK(false);
  }
}

// A loft along the path from the one region at its start to the other at its
// end.
LoftSpec loft_of(const Path& path, const Region& from, const Region& to) {
  LoftSpec spec;
  spec.feature = "F5";
  LoftSection first;
  first.frame = square_frame(path);
  first.region = from;
  LoftSection last;
  last.frame = square_frame(path, true);
  last.region = to;
  spec.sections = {first, last};
  spec.centerline = path;
  return spec;
}

void test_lofts_in_a_frame() {
  struct Framed {
    std::string name;
    std::function<void(LoftSpec&, const Path& beside)> set;
  };
  const std::vector<Framed> frames = {
      {"Frenet frame", [](LoftSpec& spec, const Path&) { spec.frenet = true; }},
      {"auxiliary curve", [](LoftSpec& spec, const Path& beside) { spec.auxiliary = beside; }},
      {"constant binormal", [](LoftSpec& spec, const Path&) { spec.constant_binormal = gp_Dir(0, 0, 1); }},
  };
  const std::string noted = "the loft passes through itself: " + reaches("a section", "25", "20");
  const std::string refused = "the loft could not be built: " + reaches("a section", "25", "20");
  for (const Framed& framed : frames) {
    const auto lofted = [&](const Path& path, const Path& beside, const Region& from, const Region& to) {
      LoftSpec spec = loft_of(path, from, to);
      framed.set(spec, beside);
      return [spec] { return loft(spec); };
    };
    check_folded(framed.name + ", loft to a circle past the center", lofted(quarter(), quarter(30), disc(5), disc(25)),
                 noted, refused);
    check_built(framed.name + ", loft to a circle clear of the center",
                lofted(quarter(), quarter(30), disc(5), disc(15)), std::nullopt);
    // The sections lie on the legs: only between them does the loft fold.
    check_folded(framed.name + ", loft past the center between its sections",
                 lofted(bent(), bent(30), bar(-25, 30), bar(-25, 30)), noted, refused);
    check_built(framed.name + ", loft clear of the center between its sections",
                lofted(bent(), bent(30), bar(-15, 20), bar(-15, 20)),
                2.0 * 20 * (2 * kLeg + (kRadius - 5) * kPi / 2.0));
  }
}

// A sweep past the center of a bend.
void check_past(const std::string& what, const std::function<ShapePtr()>& build, const std::string& reached) {
  check_folded(what, build, "the sweep passes through itself: " + reached, "the sweep could not be built: " + reached);
}

// One that folds without reaching a bend's center.
void check_crosses(const std::string& what, const std::function<ShapePtr()>& build) {
  check_folded(what, build, kCrosses, kCrosses);
}

void test_sweeps_round_a_tight_curve() {
  const auto swept = [](const Path& path, const Region& region) {
    const SweepSpec spec = sweep_of(path, square_frame(path), region);
    return [spec] { return sweep(spec); };
  };
  check_past("bar far past the center of an ellipse's end", swept(half_ellipse(), bar(-5, 6)),
             reaches("the profile", "5", "3.2"));
  check_past("bar just past the center of an ellipse's end", swept(half_ellipse(), bar(-3.5, 4.5)),
             reaches("the profile", "3.5", "3.2"));
  check_built("bar clear of the center of an ellipse's end", swept(half_ellipse(), bar(-2.5, 3.5)),
              7.0 * (length_of(half_ellipse()) - 0.75 * kPi));
  check_past("bar past the center of a spline's bend", swept(hairpin(), bar(-6, 7)),
             reaches("the profile", "6", "5"));
  check_built("bar clear of the center of a spline's bend", swept(hairpin(), bar(-4, 5)),
              10.0 * (length_of(hairpin()) - 1.5 * kPi));
}

void test_sweeps_along_a_helix() {
  // In the plane through the axis, x out from it: from -1 to 7 and from 1 to 7
  // of the axis.
  Frame axial;
  axial.origin = gp_Pnt(5, 0, 0);
  axial.x_axis = gp_Dir(1, 0, 0);
  axial.y_axis = gp_Dir(0, 0, 1);
  const SweepSpec past = sweep_of(helix(5), axial, bar(-6, 8));
  check_crosses("bar past the axis of a helix", [&] { return sweep(past); });
  SweepSpec narrowed = past;
  narrowed.end_tip = gp_Pnt(5, 0, 10.0 * kPi);
  check_crosses("bar past the axis of a helix, narrowed to a point", [&] { return sweep(narrowed); });
  const SweepSpec clear = sweep_of(helix(5), axial, bar(-4, 6));
  check_built("bar clear of the axis of a helix", [&] { return sweep(clear); }, 2.0 * kPi * (49 - 1));

  // Square to the path, which bends with radius 10: its middle lies 2 inside.
  const Frame square = square_frame(helix(5));
  const SweepSpec between = sweep_of(helix(5), square, bar(-6, 8));
  check_built("square bar past the axis, clear of the bend's center", [&] { return sweep(between); },
              16.0 * length_of(helix(5)) * (1.0 - 2.0 / 10.0));
  const SweepSpec beyond = sweep_of(helix(5), square, bar(-12, 14));
  check_past("square bar past the center of a helix's bend", [&] { return sweep(beyond); },
             reaches("the profile", "12", "10"));

  // Level, a disc of 5 on a helix that bends with radius 4 and rises 4 pi.
  Frame level;
  level.origin = gp_Pnt(2, 0, 0);
  level.x_axis = gp_Dir(1, 0, 0);
  level.y_axis = gp_Dir(0, 1, 0);
  const SweepSpec column = sweep_of(helix(2), level, disc(5));
  check_built("twisted column", [&] { return sweep(column); }, 25.0 * kPi * 4.0 * kPi);
}

void test_surface_sweep_of_a_closed_curve() {
  SweepSpec spec = sweep_of(quarter(), square_frame(quarter()), disc(5));
  spec.regions.clear();
  ModelCurve ring;
  ring.kind = ModelCurveKind::Conic;
  ring.center = spec.frame.origin;
  ring.normal = gp_Dir(0, 1, 0);
  ring.x_axis = gp_Dir(1, 0, 0);
  ring.major = ring.minor = 5.0;
  ring.closed = true;
  for (const double scale : {5.0, 2.0}) {
    spec.scale = scale;
    const ShapePtr sheet = sweep_sheet(spec, {Path{{"c1", ring}}});
    std::printf("closed curve grown %g times: %zu notes\n", scale, sheet->notes().size());
    CHECK(sheet->face_count() > 0);
    CHECK(sheet->notes().size() == (scale > 4.0 ? 1U : 0U));
    CHECK(sheet->note_places().size() == sheet->notes().size());
    if (!sheet->notes().empty()) {
      std::printf("  note: %s\n", sheet->notes().front().c_str());
      CHECK(sheet->notes().front() == "the sweep passes through itself: " + reaches("the profile", "25", "20"));
      CHECK(sheet->note_places().front().size() == 1);
    }
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(framed_loft_folds) {
  test::guarded("lofts in a frame", test::test_lofts_in_a_frame);
  test::guarded("sweeps round a tight curve", test::test_sweeps_round_a_tight_curve);
  test::guarded("sweeps along a helix", test::test_sweeps_along_a_helix);
  test::guarded("surface sweep of a closed curve", test::test_surface_sweep_of_a_closed_curve);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("framed loft folds: all checks passed\n");
  return 0;
}
