// SPDX-License-Identifier: MIT
// Sweeps along part of a closed path that run on over the path's start point
// (mitcad#6993). The swept part is measured from before the start there, and
// the profile's place with it; the profile was taken to stand at the wrong
// end of the part instead, so a varied sweep covered another part of the path
// and the start and end faces swapped names. The path is a circle of four
// quarter arcs; each sweep is built twice, along the circle begun where the
// swept part runs over its start and along the same circle begun half a turn
// on, where it does not. Both have the volume the law gives, the caps where
// the profile's copies are, and the same face names.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kTurn = 2.0 * kPi;
constexpr double kRadius = 30.0;     // the path's
constexpr double kRailRadius = 45.0; // the guide rail's, its centre
constexpr double kRailShift = 5.0;   // this far along x from the path's
// The profile: a rectangle beside the path, kInner to kOuter outwards and
// kHalf up and down.
constexpr double kInner = 2.0;
constexpr double kOuter = 8.0;
constexpr double kHalf = 2.0;
constexpr double kArea = (kOuter - kInner) * 2.0 * kHalf;
constexpr double kOut = (kInner + kOuter) / 2.0; // its middle from the path

gp_Pnt on_path(double angle) { return gp_Pnt(kRadius * std::cos(angle), kRadius * std::sin(angle), 0.0); }

ModelCurve arc(const gp_Pnt& center, double radius, double from, double turn) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Conic;
  curve.center = center;
  curve.normal = gp_Dir(0.0, 0.0, 1.0);
  curve.x_axis = gp_Dir(std::cos(from), std::sin(from), 0.0);
  curve.major = radius;
  curve.minor = radius;
  curve.first = 0.0;
  curve.last = turn;
  return curve;
}

// The circle counter-clockwise in four quarters, begun at quarter `first`.
Path ring(int first) {
  Path path;
  for (int i = 0; i < 4; ++i) {
    const int quarter = (first + i) % 4;
    path.push_back(
        {"c" + std::to_string(quarter + 1), arc(gp_Pnt(0.0, 0.0, 0.0), kRadius, quarter * kTurn / 4.0, kTurn / 4.0)});
  }
  return path;
}

// The guide rail, a circle about (kRailShift, 0, 0) begun at the same turn as
// the path, so that the same fraction of both lies at the same angle.
Path rail(int first) {
  return {{"r1", arc(gp_Pnt(kRailShift, 0.0, 0.0), kRailRadius, first * kTurn / 4.0, kTurn)}};
}

// The profile's plane square to the path at `angle`: x outwards, y down, the
// normal along the path.
Frame frame_at(double angle) {
  Frame frame;
  frame.origin = on_path(angle);
  frame.x_axis = gp_Dir(std::cos(angle), std::sin(angle), 0.0);
  frame.y_axis = gp_Dir(0.0, 0.0, -1.0);
  return frame;
}

std::vector<gp_Pnt2d> corners() {
  return {gp_Pnt2d(kInner, -kHalf), gp_Pnt2d(kOuter, -kHalf), gp_Pnt2d(kOuter, kHalf), gp_Pnt2d(kInner, kHalf)};
}

Region profile() {
  const std::vector<gp_Pnt2d> points = corners();
  Loop loop;
  for (std::size_t i = 0; i < points.size(); ++i) {
    Segment segment;
    segment.name = "s" + std::to_string(i + 1);
    segment.kind = SegmentKind::Line;
    segment.start = points[i];
    segment.end = points[(i + 1) % points.size()];
    loop.segments.push_back(segment);
  }
  Region region;
  region.name = "r1";
  region.loops.push_back(loop);
  return region;
}

// A sweep from the profile at `place` (of the circle's turn, from the first
// quarter's start), `onwards` and `back` of the turn. `size` and `turned`:
// the profile's size and its turn about the path at an angle of the path.
struct Case {
  double place = 0.9;
  double onwards = 0.0;
  double back = 0.0;
  double twist = 0.0;
  double scale = 1.0;
  bool guided = false;
  bool parallel = false;

  double at() const { return place * kTurn; }
  bool both() const { return onwards > 0.0 && back > 0.0; }
  double size(double angle) const {
    if (guided) {
      const auto reach = [](double a) { return kRailRadius - kRadius + kRailShift * std::cos(a); };
      return reach(angle) / reach(at());
    }
    const double run = angle - at();
    const double side = (run >= 0.0 ? onwards : back) * kTurn;
    return side > 0.0 ? 1.0 + (scale - 1.0) * std::abs(run) / side : 1.0;
  }
  double turned(double angle) const { return twist * (angle - at()) / ((onwards + back) * kTurn); }
  // The middle of the profile's copy at an angle of the path.
  gp_Pnt middle(double angle) const {
    if (parallel) {
      const gp_Vec moved(on_path(at()), on_path(angle));
      return frame_at(at()).point(gp_Pnt2d(kOut, 0.0)).Translated(moved);
    }
    const double out = size(angle) * kOut;
    return frame_at(angle).point(gp_Pnt2d(out * std::cos(turned(angle)), out * std::sin(turned(angle))));
  }
  // The solid's volume: the copies' areas times the way of their middles
  // (Pappus; Simpson's rule), in the parallel orientation the area times the
  // way along the profile's normal.
  double volume() const {
    if (parallel) {
      return kArea * kRadius * (std::sin(onwards * kTurn) + std::sin(back * kTurn));
    }
    const auto integral = [this](double from, double to) {
      constexpr int kSteps = 200;
      const double step = (to - from) / kSteps;
      double sum = 0.0;
      for (int i = 0; i <= kSteps; ++i) {
        const double angle = from + step * i;
        const double k = size(angle);
        const double weight = i == 0 || i == kSteps ? 1.0 : (i % 2 == 1 ? 4.0 : 2.0);
        sum += weight * kArea * k * k * (kRadius + k * kOut * std::cos(turned(angle)));
      }
      return sum * step / 3.0;
    };
    return integral(at() - back * kTurn, at()) + integral(at(), at() + onwards * kTurn);
  }
};

ShapePtr swept(const Case& c, int first) {
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame = frame_at(c.at());
  spec.regions = {profile()};
  spec.path = ring(first);
  spec.extent1 = c.onwards;
  spec.extent2 = c.back;
  spec.twist = c.twist;
  spec.scale = c.scale;
  if (c.guided) {
    spec.rail = rail(first);
  }
  if (c.parallel) {
    spec.orientation = SweepOrientation::Parallel;
  }
  return sweep(spec);
}

// The one face with the name has its middle at `middle`.
void cap_at(const Shape& body, const std::string& name, const gp_Pnt& middle, const char* what) {
  const std::vector<int> found = body.find_faces(name);
  if (found.size() != 1) {
    std::fprintf(stderr, "%s: %d faces %s, expected one\n", what, static_cast<int>(found.size()), name.c_str());
    ++failures;
    return;
  }
  GProp_GProps properties;
  BRepGProp::SurfaceProperties(body.face(found.front()), properties);
  const double off = properties.CentreOfMass().Distance(middle);
  if (off > 1.0e-4) {
    std::fprintf(stderr, "%s: the middle of %s is %.6f mm from its place\n", what, name.c_str(), off);
    ++failures;
  }
}

// The profile's corners lie in the start face.
void profile_in_start(const Shape& body, const Case& c, const char* what) {
  const std::vector<int> found = body.find_faces("F5:start(r1)");
  if (found.size() != 1) {
    return; // (cap_at said so)
  }
  for (const gp_Pnt2d& corner : corners()) {
    const gp_Pnt point = frame_at(c.at()).point(corner);
    BRepExtrema_DistShapeShape gap(BRepBuilderAPI_MakeVertex(point).Vertex(), body.face(found.front()));
    if (!gap.IsDone() || gap.NbSolution() < 1 || gap.Value() > 1.0e-6) {
      std::fprintf(stderr, "%s: a corner of the profile is not in the start face\n", what);
      ++failures;
    }
  }
}

std::vector<std::string> face_names_of(const Shape& body) {
  std::vector<std::string> names;
  for (int i = 0; i < body.face_count(); ++i) {
    for (const std::string& name : body.face_names(i)) {
      names.push_back(name);
    }
  }
  std::sort(names.begin(), names.end());
  return names;
}

void check_body(const Shape& body, const Case& c, const char* what) {
  CHECK(BRepCheck_Analyzer(body.occt()).IsValid());
  const double expected = c.volume();
  const double found = volume(body);
  if (!near(found, expected, 1.0e-3)) {
    std::fprintf(stderr, "%s: volume %.6f, expected %.6f\n", what, found, expected);
    ++failures;
  }
  const double beyond = c.at() + c.onwards * kTurn;
  const double before = c.at() - c.back * kTurn;
  // Both ways start ends side one and end side two; one way start is at the
  // profile.
  cap_at(body, "F5:start(r1)", c.middle(c.both() ? beyond : c.at()), what);
  cap_at(body, "F5:end(r1)", c.middle(c.both() || c.onwards <= 0.0 ? before : beyond), what);
  if (!c.both()) {
    profile_in_start(body, c, what);
  }
}

// Along the circle begun at its first quarter, over whose start the part
// runs, and begun at its third.
void check_case(const char* name, const Case& c) {
  guarded(name, [&] {
    const ShapePtr over = swept(c, 0);
    const ShapePtr elsewhere = swept(c, 2);
    check_body(*elsewhere, c, (std::string(name) + ", path begun elsewhere").c_str());
    check_body(*over, c, (std::string(name) + ", over the path's start").c_str());
    CHECK_NEAR_TOL(volume(*over), volume(*elsewhere), 1.0e-6);
    CHECK(face_names_of(*over) == face_names_of(*elsewhere));
  });
}

void run_cases() {
  Case plain;
  plain.onwards = 0.3;
  check_case("plain", plain);

  Case twisted = plain;
  twisted.twist = kPi / 2.0;
  check_case("twist", twisted);

  Case guided = plain;
  guided.guided = true;
  check_case("guide rail", guided);

  Case parallel;
  parallel.onwards = 0.2;
  parallel.parallel = true;
  check_case("parallel", parallel);

  // Both ways from a profile before the start: with an end scale each side is
  // swept on its own, the one behind the profile all before the start.
  Case both;
  both.onwards = 0.3;
  both.back = 0.1;
  check_case("both ways", both);
  both.scale = 0.5;
  check_case("both ways with an end scale", both);

  // Backwards over the start, from a profile after it.
  Case back;
  back.place = 0.1;
  back.back = 0.3;
  check_case("backwards", back);

  // A profile at the path's start, before it by less than the modelling
  // tolerance (5e-8 mm): at the path's end, and swept on from its start.
  Case start;
  start.place = 1.0 - 5.0e-8 / (kRadius * kTurn);
  start.onwards = 0.3;
  check_case("from the start", start);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sweep_over_path_start) {
  test::run_cases();
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("sweep over the path's start: all checks passed\n");
  return 0;
}
