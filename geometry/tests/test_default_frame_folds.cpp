// SPDX-License-Identifier: MIT
// Two folds in a bend of the path in the frame every sweep and loft follows by
// default (mitcad#7069): where the kernel's check takes such a solid as valid,
// it was given without a word.
//
// - A loft along a center line between two bars on the straight legs beside an
//   arc of radius 20, which reach 25 towards its center: no section lies in
//   the bend, and the loft says what one whose section does says: a note with
//   the reach, the radius and the place on a sound solid of positive volume,
//   or its refusal where the kernel makes none; also along a center line in no
//   plane, and with bars that reach 60. With bars that reach 15: built without
//   a note, its volume by Pappus.
//   A circle that grows from 5 to 25 round the arc and on along a leg is past
//   the center only between its sections: told likewise.
// - A loft between two circles of 21 on the straight parts beside a blend that
//   bends with a radius of 17.81 near its one end: told likewise, with the
//   reach, the radius and the place. With circles of 10, clear of the bend: one
//   sound solid without a note, round and 10 wide all along (mitcad#7407). Both
//   start on their X axis, 27 degrees apart in the frame along the path; the
//   kernel blended them turned so, narrower between, made the legs cylinders of
//   the first and called the solid invalid. Where it does not make them at all
//   (on request, MITCAD_TEST_OCCT_REFUSES), the first is refused in the same
//   words, the second without them.
// - A sweep of a bar that leans to the path in the plane of the bend runs
//   backwards past the foot of the perpendicular from the bend's axis to the
//   bar's plane. Leaning by 30 degrees either way round an arc of radius 20 that
//   foot lies 17.32 along the bar: one of 20 reaches 17.32 towards the center,
//   short of it, and folds: a note on a sound solid, or refused, between legs,
//   along the arc alone and narrowed to a point. One of 15 is built, its volume
//   exact. Likewise round the end of an ellipse. Where the kernel does not make
//   the sweep (on request), a folding one is refused with its fold, one clear of
//   the fold without.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <functional>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/spine.hpp"
#include "check.hpp"
#include "mitcad/geometry/loft.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 20.0; // the arc's
constexpr double kLeg = 30.0;
constexpr double kLean = kPi / 6.0;
constexpr const char* kCrosses =
    "the sweep passes through itself along its path and could not be built in pieces there";

ModelCurve leg(const gp_Pnt& a, const gp_Pnt& b) {
  ModelCurve line;
  line.kind = ModelCurveKind::Line;
  line.start = a;
  line.end = b;
  return line;
}

// An arc of an ellipse about `center` from angle `first` to `last`.
ModelCurve arc_of(const gp_Pnt& center, const gp_Dir& normal, const gp_Dir& x_axis, double major, double minor,
                  double first, double last) {
  ModelCurve arc;
  arc.kind = ModelCurveKind::Conic;
  arc.center = center;
  arc.normal = normal;
  arc.x_axis = x_axis;
  arc.major = major;
  arc.minor = minor;
  arc.first = first;
  arc.last = last;
  return arc;
}

// A quarter circle from the X axis to the Y axis, alone and between two legs.
Path quarter() {
  return {{"c1", arc_of(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), kRadius, kRadius, 0.0, kPi / 2.0)}};
}

Path bent() {
  return {{"c1", leg(gp_Pnt(kRadius, -kLeg, 0), gp_Pnt(kRadius, 0, 0))},
          {"c2", quarter().front().curve},
          {"c3", leg(gp_Pnt(0, kRadius, 0), gp_Pnt(-kLeg, kRadius, 0))}};
}

// The same, then on round an arc of radius 60 out of its plane by 30 degrees.
constexpr double kUpRadius = 60.0;
Path bent_in_no_plane() {
  Path path = bent();
  path.push_back({"c4", arc_of(gp_Pnt(-kLeg, kRadius, kUpRadius), gp_Dir(0, 1, 0), gp_Dir(0, 0, -1), kUpRadius,
                               kUpRadius, 0.0, kPi / 6.0)});
  return path;
}

// Half an ellipse of 20 by 8 round its long end, where it bends with radius
// 8^2 / 20 = 3.2.
Path half_ellipse() {
  return {{"c1", arc_of(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0), 20.0, 8.0, -kPi / 2.0, kPi / 2.0)}};
}

// A bar 2 high from `x` on, `width` wide.
Region bar(double x, double width) {
  Region region = rectangle_region(x, -1, width, 2);
  region.name = "r1";
  int next = 1;
  for (Segment& segment : region.loops.front().segments) {
    segment.name = "c" + std::to_string(next++);
  }
  return region;
}

// The frame at one of the path's ends, square to it, or leaning by `lean` in the
// XY plane; its x axis points away from the bends' centers.
Frame frame_at(const Path& path, bool at_end, double lean) {
  const detail::Spine spine(detail::path_wire(path));
  const double s = at_end ? spine.length() : 0.0;
  const gp_Dir t = spine.tangent(s);
  const gp_Dir out = t.Crossed(gp_Dir(0, 0, 1));
  Frame frame;
  frame.origin = spine.point(s);
  frame.y_axis = t.Crossed(out);
  frame.x_axis = gp_Dir(gp_Vec(out) * std::cos(lean) + gp_Vec(t) * std::sin(lean));
  return frame;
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

void check_built(const std::string& what, const std::function<ShapePtr()>& build, double volume) {
  std::fprintf(stderr, "-- %s\n", what.c_str());
  try {
    const ShapePtr built = build();
    std::printf("%s: %.6f mm3, expected %.6f\n", what.c_str(), held(*built), volume);
    CHECK(one_valid_solid(*built));
    CHECK_NEAR_TOL(held(*built), volume, 1e-3);
    CHECK(built->infos().empty());
    CHECK(built->notes().empty());
    CHECK(built->find_faces("F5:start(r1)").size() == 1 && built->find_faces("F5:end(r1)").size() == 1);
  } catch (const std::exception& error) {
    std::printf("%s: %s\n", what.c_str(), error.what());
    CHECK(false);
  }
}

// Refused with the words and a point as its place.
void check_refused(const std::string& what, const std::function<ShapePtr()>& build, const std::string& words) {
  std::fprintf(stderr, "-- %s\n", what.c_str());
  try {
    const ShapePtr built = build();
    std::printf("%s: built, %.6f mm3\n", what.c_str(), held(*built));
    CHECK(false);
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    std::printf("%s: %s\n", what.c_str(), text.c_str());
    CHECK(text.find(words) != std::string::npos);
    CHECK(text.find("\"places\":[{\"kind\":\"point\"") != std::string::npos);
  }
}

Region disc(double radius) {
  Region region = circle_region(0, 0, radius);
  region.name = "r1";
  region.loops.front().segments.front().name = "c1";
  return region;
}

// A loft along the path from one region at its start to another at its end.
std::function<ShapePtr()> lofted(const Path& path, const Region& from, const Region& to) {
  LoftSpec spec;
  spec.feature = "F5";
  LoftSection first;
  first.frame = frame_at(path, false, 0.0);
  first.region = from;
  LoftSection last;
  last.frame = frame_at(path, true, 0.0);
  last.region = to;
  spec.sections = {first, last};
  spec.centerline = path;
  return [spec] { return loft(spec); };
}

// The same region at both ends.
std::function<ShapePtr()> lofted(const Path& path, const Region& region) { return lofted(path, region, region); }

// What a loft says whose sections reach so far past the center of the arc:
// where it is built, and where it is not.
std::string noted(const std::string& reach) {
  return "the loft passes through itself: a section reaches " + reach +
         "\xC2\xA0mm towards the center of a bend of the path with radius 20\xC2\xA0mm";
}

std::string refused(const std::string& reach) {
  return "the loft could not be built: a section reaches " + reach +
         "\xC2\xA0mm towards the center of a bend of the path with radius 20\xC2\xA0mm";
}

void test_lofts_between_their_sections() {
  // The bars' middle runs 5 inside the center line round the first arc, and
  // beside it, square to its bend, round the second.
  const double plane = 2.0 * 20 * (2 * kLeg + (kRadius - 5) * kPi / 2.0);
  check_folded("loft past the center between its sections", lofted(bent(), bar(-25, 30)), noted("25"), refused("25"));
  check_built("loft clear of the center between its sections", lofted(bent(), bar(-15, 20)), plane);
  check_folded("loft past the center along a center line in no plane", lofted(bent_in_no_plane(), bar(-25, 30)),
               noted("25"), refused("25"));
  check_built("loft clear of the center along a center line in no plane", lofted(bent_in_no_plane(), bar(-15, 20)),
              plane + 2.0 * 20 * kUpRadius * kPi / 6.0);
  check_folded("loft far past the center", lofted(bent(), bar(-60, 61)), noted("60"), refused("60"));
  // The circle has grown to 22.25 where the arc ends.
  const Path arc_and_leg = {quarter().front(), {"c2", leg(gp_Pnt(0, kRadius, 0), gp_Pnt(-5, kRadius, 0))}};
  check_folded("loft growing past the center before its last section", lofted(arc_and_leg, disc(5), disc(25)),
               "the loft passes through itself: a section reaches 22.",
               "the loft could not be built: a section reaches 22.");
}

// The kernel does not make what `operation` names while this lives.
struct KernelRefuses {
  explicit KernelRefuses(const char* operation) { set(operation); }
  ~KernelRefuses() { set(""); }
  KernelRefuses(const KernelRefuses&) = delete;
  KernelRefuses& operator=(const KernelRefuses&) = delete;

  static void set(const char* operation) {
#ifdef _WIN32
    _putenv_s("MITCAD_TEST_OCCT_REFUSES", operation);
#else
    setenv("MITCAD_TEST_OCCT_REFUSES", operation, 1);
#endif
  }
};

// A line, a blend and a line, all tangent; the blend bends with a radius of
// 17.81 near the last line, and with 23.96 where it leaves the first.
Path blend_between_legs() {
  ModelCurve blend;
  blend.kind = ModelCurveKind::BSpline;
  blend.degree = 3;
  blend.poles = {gp_Pnt(0, -5, 0), gp_Pnt(0, -24.8, 0), gp_Pnt(-21, -50, 12.7), gp_Pnt(-21, -50, 32.5)};
  blend.knots = {0, 0, 0, 0, 1, 1, 1, 1};
  return {{"c1", leg(gp_Pnt(0, 0, 0), gp_Pnt(0, -5, 0))},
          {"c2", blend},
          {"c3", leg(gp_Pnt(-21, -50, 32.5), gp_Pnt(-21, -50, 37.5))}};
}

// Between two circles of `radius` along it.
std::function<ShapePtr()> beside_a_blend(double radius) {
  LoftSpec spec;
  spec.feature = "F5";
  LoftSection first;
  first.frame.origin = gp_Pnt(0, 0, 0);
  first.frame.x_axis = gp_Dir(1, 0, 0);
  first.frame.y_axis = gp_Dir(0, 0, 1);
  first.region = disc(radius);
  LoftSection last;
  last.frame.origin = gp_Pnt(-21, -50, 37.5);
  last.frame.x_axis = gp_Dir(1, 0, 0);
  last.frame.y_axis = gp_Dir(0, 1, 0);
  last.region = disc(radius);
  spec.sections = {first, last};
  spec.centerline = blend_between_legs();
  return [spec] { return loft(spec); };
}

double length_of(const Path& path) { return detail::Spine(detail::path_wire(path)).length(); }

void test_lofts_beside_a_blend() {
  const std::string reaches = "a section reaches 21\xC2\xA0mm towards the center of a bend of the path with radius "
                              "17.81\xC2\xA0mm";
  const std::string past = "the loft could not be built: " + reaches;
  check_folded("loft of circles of 21 beside a blend", beside_a_blend(21.0),
               "the loft passes through itself: " + reaches, past);

  // Clear of the bends: a sound solid without a note, what a disc of 10 sweeps
  // along the path, its legs cylinders.
  std::fprintf(stderr, "-- loft of circles of 10 beside a blend\n");
  const ShapePtr built = beside_a_blend(10.0)();
  const double swept = 100.0 * kPi * length_of(blend_between_legs());
  double widest = 0.0;
  int cylinders = 0;
  for (TopExp_Explorer e(built->occt(), TopAbs_EDGE); e.More(); e.Next()) {
    widest = std::max(widest, BRep_Tool::Tolerance(TopoDS::Edge(e.Current())));
  }
  for (TopExp_Explorer f(built->occt(), TopAbs_FACE); f.More(); f.Next()) {
    cylinders += BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == GeomAbs_Cylinder ? 1 : 0;
  }
  std::printf("loft of circles of 10 beside a blend: %.6f mm3, expected %.6f, %d cylinders, widest edge %.2e\n",
              held(*built), swept, cylinders, widest);
  CHECK(one_valid_solid(*built));
  CHECK_NEAR_TOL(held(*built), swept, 1e-4);
  CHECK(widest < 0.001);
  CHECK(cylinders == 2);
  CHECK(built->notes().empty());
  CHECK(built->infos().empty());

  const KernelRefuses lofts("loft along a center line");
  check_refused("loft of circles of 21 beside a blend, not made", beside_a_blend(21.0), past);
  try {
    beside_a_blend(10.0)();
    CHECK(false);
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    std::printf("loft of circles of 10 beside a blend, not made: %s\n", text.c_str());
    CHECK(text.find("reaches") == std::string::npos);
  }
}

SweepSpec leaning_sweep(const Path& path, double lean, const Region& region) {
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame = frame_at(path, false, lean);
  spec.regions = {region};
  spec.path = path;
  spec.extent1 = 1.0;
  spec.extent2 = 1.0;
  spec.orientation = SweepOrientation::Perpendicular;
  return spec;
}

// What a bar 2 high from x0 to x1 that leans sweeps along a path of such a
// length that turns by `turn` in all: a point at x goes through the bar's plane
// by cos(lean) for each length, and by x more for each radian.
double swept_volume(double x0, double x1, double lean, double length, double turn) {
  return 2.0 * ((x1 - x0) * std::cos(lean) * length + (x1 * x1 - x0 * x0) / 2.0 * turn);
}

// A sweep that folds without reaching a bend's center.
void check_crosses(const std::string& what, const std::function<ShapePtr()>& build) {
  check_folded(what, build, kCrosses, kCrosses);
}

void test_sweeps_of_a_leaning_profile() {
  const auto swept = [](const Path& path, double lean, const Region& region) {
    const SweepSpec spec = leaning_sweep(path, lean, region);
    return [spec] { return sweep(spec); };
  };
  for (const double lean : {kLean, -kLean}) {
    const std::string which = lean > 0.0 ? "bar leaning back" : "bar leaning ahead";
    check_crosses(which + ", past the foot between legs", swept(bent(), lean, bar(-20, 25)));
    check_built(which + ", clear of the foot between legs", swept(bent(), lean, bar(-15, 20)),
                swept_volume(-15, 5, lean, length_of(bent()), kPi / 2.0));
    check_crosses(which + ", past the foot along the arc alone", swept(quarter(), lean, bar(-20, 25)));
  }
  check_built("bar leaning back, clear of the foot along the arc alone", swept(quarter(), kLean, bar(-15, 20)),
              swept_volume(-15, 5, kLean, length_of(quarter()), kPi / 2.0));

  SweepSpec narrowed = leaning_sweep(quarter(), kLean, bar(-20, 25));
  narrowed.end_tip = gp_Pnt(0, kRadius, 0);
  check_crosses("bar leaning back, past the foot, narrowed to a point", [&] { return sweep(narrowed); });

  // Leaning by 60 degrees, the foot at the ellipse's end lies 1.6 along the bar.
  const double steep = kPi / 3.0;
  check_crosses("bar leaning past the foot at an ellipse's end", swept(half_ellipse(), steep, bar(-3, 4)));
  check_built("bar leaning clear of the foot at an ellipse's end", swept(half_ellipse(), steep, bar(-1.2, 2.2)),
              swept_volume(-1.2, 1.0, steep, length_of(half_ellipse()), kPi));
}

void test_sweeps_not_made() {
  const auto swept = [](const Path& path, double lean, const Region& region) {
    const SweepSpec spec = leaning_sweep(path, lean, region);
    return [spec] { return sweep(spec); };
  };
  const KernelRefuses sweeps("sweep in one piece");
  check_refused("bar leaning past the foot, not made", swept(quarter(), kLean, bar(-20, 25)), kCrosses);
  check_refused("bar past the center of an ellipse's end, not made", swept(half_ellipse(), 0.0, bar(-5, 6)),
                "the sweep could not be built: the profile reaches 5\xC2\xA0mm towards the center of a bend of the "
                "path with radius 3.2\xC2\xA0mm");
  try {
    swept(quarter(), kLean, bar(-15, 20))();
    CHECK(false);
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    std::printf("bar leaning clear of the foot, not made: %s\n", text.c_str());
    CHECK(text.find("reaches") == std::string::npos && text.find("passes through itself") == std::string::npos);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(default_frame_folds) {
  test::guarded("lofts between their sections", test::test_lofts_between_their_sections);
  test::guarded("lofts beside a blend", test::test_lofts_beside_a_blend);
  test::guarded("sweeps of a leaning profile", test::test_sweeps_of_a_leaning_profile);
  test::guarded("sweeps not made", test::test_sweeps_not_made);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("default frame folds: all checks passed\n");
  return 0;
}
