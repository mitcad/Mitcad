// SPDX-License-Identifier: MIT
// Sweeps that turn or size their curves along a spline that bends more tightly
// than the curves reach (mitcad#8093, GitHub mitcad/Mitcad#2140). The loft through
// the copies of the curves swung between them: where the path's curvature jumps
// at a fit point with a tangent of its own, and at counts of copies for which
// the kernel takes a spline of a high degree (27 at 130 degrees, but not 25 at
// 120). Such a surface was up to a tenth too large, with no word.
//
// The reported path with a handle on its second fit point (tightest radius
// 35.6) and without it (66.3); an arc of radius 60 and a line of 120 about its
// start. What a surface must be is sampled: the curves' exact copies along the
// path, turned and sized in proportion to the length run.
//
// - Twisted, and narrowed by an end scale: the area within 0.1 %, the lowest
//   point within 0.1 mm, and past the center of the bend the solid sweep's
//   warning. Along the gentler path within 0.02 % (0.1 % narrowed), one wall and
//   no warning.
// - The line without a twist: refused with the reach and the bend's radius.
// - A square swept solid: its area along the path, clear of the bend's center
//   without a warning, past it with one (its two runs in one solid).
// - A line along a path that crosses itself: a warning, and none where the
//   path's branches pass clear of each other.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <limits>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <gp_XY.hxx>

#include "../src/spine.hpp"
#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kReach = 60.0;
constexpr const char* kFolds = "the sweep passes through itself: the profile reaches ";
constexpr const char* kCrosses = "the sweep passes through itself along its path";

double degrees(double angle) { return angle * kPi / 180.0; }

// The reported path in the XZ plane: the cubic through its fit points by the
// length of their chords, its tangents there those given or, at the inner ones,
// those that keep its curvature.
Path fit_point_path(bool handled) {
  const std::array<gp_XY, 4> points{gp_XY(0, 0), gp_XY(10, 75), gp_XY(-8, 150), gp_XY(0, 220)};
  std::array<double, 3> chord{};
  std::array<gp_XY, 3> rise;
  for (std::size_t i = 0; i < 3; ++i) {
    chord[i] = (points[i + 1] - points[i]).Modulus();
    rise[i] = (points[i + 1] - points[i]) * (3.0 / (chord[i] * chord[i]));
  }
  std::array<gp_XY, 4> tangents{gp_XY(0, 1.2), gp_XY(-0.56, 1.12), gp_XY(0, 0), gp_XY(0, 1.2)};
  // a t1 + b t2 = r and b t1 + c t2 = q for the inner ones.
  const double a = 2.0 / chord[0] + 2.0 / chord[1];
  const double b = 1.0 / chord[1];
  const double c = 2.0 / chord[1] + 2.0 / chord[2];
  const gp_XY r = rise[0] + rise[1] - tangents[0] / chord[0];
  const gp_XY q = rise[1] + rise[2] - tangents[3] / chord[2];
  if (!handled) {
    tangents[1] = (r * c - q * b) / (a * c - b * b);
  }
  tangents[2] = (q - tangents[1] * b) / c;
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = 3;
  const auto pole = [&curve](const gp_XY& p) { curve.poles.emplace_back(p.X(), 0.0, p.Y()); };
  pole(points[0]);
  double knot = 0.0;
  curve.knots = {0.0, 0.0, 0.0, 0.0};
  for (std::size_t i = 0; i < 3; ++i) {
    pole(points[i] + tangents[i] * (chord[i] / 3.0));
    pole(points[i + 1] - tangents[i + 1] * (chord[i] / 3.0));
    knot += chord[i];
    curve.knots.insert(curve.knots.end(), i < 2 ? 2U : 4U, knot);
  }
  pole(points[3]);
  return {{"p1", curve}};
}

// The curves about the path's start in the XY plane: half a circle over the X
// axis, or a line along it.
Path chain(bool arc) {
  PathCurve piece;
  piece.name = "c1";
  if (arc) {
    piece.curve.kind = ModelCurveKind::Conic;
    piece.curve.center = gp_Pnt(0, 0, 0);
    piece.curve.normal = gp_Dir(0, 0, 1);
    piece.curve.x_axis = gp_Dir(1, 0, 0);
    piece.curve.major = piece.curve.minor = kReach;
    piece.curve.first = 0.0;
    piece.curve.last = kPi;
  } else {
    piece.curve.kind = ModelCurveKind::Line;
    piece.curve.start = gp_Pnt(kReach, 0, 0);
    piece.curve.end = gp_Pnt(-kReach, 0, 0);
  }
  return {piece};
}

SweepSpec along(const Path& path, double twist, double scale) {
  SweepSpec spec;
  spec.feature = "F3";
  spec.frame.origin = gp_Pnt(0, 0, 0);
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 1, 0);
  spec.path = path;
  spec.extent1 = 1.0;
  spec.extent2 = 1.0;
  spec.orientation = SweepOrientation::Perpendicular;
  spec.twist = degrees(twist);
  spec.scale = scale;
  return spec;
}

struct Measured {
  double area = 0.0;
  double lowest = std::numeric_limits<double>::infinity();
};

// The surface by the curves' exact copies, sampled (the path in the XZ plane).
Measured sampled(const Path& path, bool arc, double twist, double scale) {
  constexpr int kAlong = 1500;
  constexpr int kAcross = 200;
  const detail::Spine spine(detail::path_wire(path));
  Measured out;
  std::vector<gp_Pnt> before;
  for (int i = 0; i <= kAlong; ++i) {
    const double share = static_cast<double>(i) / kAlong;
    const gp_Pnt at = spine.point(share * spine.length());
    const gp_Vec t(spine.tangent(share * spine.length()));
    const gp_Vec x(t.Z(), 0.0, -t.X());
    const gp_Vec y(0.0, 1.0, 0.0);
    const double angle = degrees(twist) * share;
    const double size = kReach * (1.0 + (scale - 1.0) * share);
    std::vector<gp_Pnt> here;
    for (int k = 0; k <= kAcross; ++k) {
      const double u = static_cast<double>(k) / kAcross;
      const double px = size * (arc ? std::cos(kPi * u) : 1.0 - 2.0 * u);
      const double py = arc ? size * std::sin(kPi * u) : 0.0;
      here.push_back(at.Translated(x * (px * std::cos(angle) - py * std::sin(angle)) +
                                   y * (px * std::sin(angle) + py * std::cos(angle))));
      out.lowest = std::min(out.lowest, here.back().Z());
    }
    for (std::size_t k = 0; i > 0 && k + 1 < here.size(); ++k) {
      out.area += (gp_Vec(before[k], before[k + 1]).Crossed(gp_Vec(before[k], here[k])).Magnitude() +
                   gp_Vec(here[k + 1], here[k]).Crossed(gp_Vec(here[k + 1], before[k + 1])).Magnitude()) /
                  2.0;
    }
    before = std::move(here);
  }
  return out;
}

Measured measured(const Shape& sheet) {
  Measured out;
  GProp_GProps props;
  BRepGProp::SurfaceProperties(sheet.occt(), props, 1.0e-6);
  out.area = props.Mass();
  constexpr int kSamples = 200;
  for (int f = 0; f < sheet.face_count(); ++f) {
    const BRepAdaptor_Surface wall(TopoDS::Face(sheet.face(f)));
    for (int i = 0; i <= kSamples; ++i) {
      for (int k = 0; k <= kSamples; ++k) {
        const double u = wall.FirstUParameter() + (wall.LastUParameter() - wall.FirstUParameter()) * i / kSamples;
        const double v = wall.FirstVParameter() + (wall.LastVParameter() - wall.FirstVParameter()) * k / kSamples;
        out.lowest = std::min(out.lowest, wall.Value(u, v).Z());
      }
    }
  }
  return out;
}

// One note of the words with a place, or none.
void check_notes(const Shape& shape, const char* words) {
  for (const std::string& note : shape.notes()) {
    std::printf("  note: %s\n", note.c_str());
  }
  CHECK(shape.notes().size() == (words != nullptr ? 1U : 0U));
  if (words != nullptr && shape.notes().size() == 1) {
    CHECK(shape.notes().front().find(words) != std::string::npos);
    CHECK(shape.note_places().front().size() == 1);
  }
}

void check_sheet(const Path& path, bool arc, double twist, double scale, double within, bool folds, int walls) {
  const ShapePtr sheet = sweep_sheet(along(path, twist, scale), {chain(arc)});
  const Measured expected = sampled(path, arc, twist, scale);
  const Measured found = measured(*sheet);
  std::printf("%s, twist %g, end scale %g: area %.3f, expected %.3f (%+.4f %%); lowest %.4f, expected %.4f; %d walls\n",
              arc ? "arc" : "line", twist, scale, found.area, expected.area,
              100.0 * (found.area / expected.area - 1.0), found.lowest, expected.lowest, sheet->face_count());
  CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
  CHECK_NEAR_TOL(found.area, expected.area, within);
  CHECK(std::abs(found.lowest - expected.lowest) <= 0.1);
  CHECK(sheet->face_count() == walls);
  // The wall's name without a number finds its pieces.
  CHECK(static_cast<int>(sheet->find_faces("F3:side(c1)").size()) == walls);
  check_notes(*sheet, folds ? kFolds : nullptr);
}

void test_past_the_center() {
  const Path path = fit_point_path(true);
  for (const double twist : {100.0, 120.0, 130.0, 150.0}) {
    check_sheet(path, true, twist, 1.0, 1.0e-3, true, 2);
  }
  for (const double twist : {130.0, 180.0}) {
    check_sheet(path, false, twist, 1.0, 1.0e-3, true, 2);
  }
  check_sheet(path, true, 0.0, 0.7, 1.0e-3, true, 2);
}

void test_clear_of_the_center() {
  const Path path = fit_point_path(false);
  for (const double twist : {0.0, 90.0, 130.0, 180.0, 240.0}) {
    check_sheet(path, true, twist, 1.0, 2.0e-4, false, 1);
  }
  check_sheet(path, true, 0.0, 0.7, 1.0e-3, false, 1);
}

void test_line_without_a_twist() {
  try {
    const ShapePtr sheet = sweep_sheet(along(fit_point_path(true), 0.0, 1.0), {chain(false)});
    std::printf("line without a twist: built, %d walls\n", sheet->face_count());
    CHECK(false);
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    std::printf("line without a twist: %s\n", text.c_str());
    CHECK(text.find("the sweep could not be built: the profile reaches 60\xC2\xA0mm towards the center of a bend of the "
                    "path with radius 35.6") != std::string::npos);
    CHECK(text.find("\"places\":[{\"kind\":\"point\"") != std::string::npos);
  }
}

// A square of side `width` about the path; its middle is on the path, so it
// holds its area times the path's length.
void check_solid(double width, bool folds) {
  const Path path = fit_point_path(true);
  SweepSpec spec = along(path, 130.0, 1.0);
  Region square = rectangle_region(-width / 2.0, -width / 2.0, width, width);
  square.name = "r1";
  int next = 1;
  for (Segment& segment : square.loops.front().segments) {
    segment.name = "c" + std::to_string(next++);
  }
  spec.regions = {square};
  const ShapePtr body = sweep(spec);
  const double expected = width * width * detail::Spine(detail::path_wire(path)).length();
  std::printf("square of %g: %.3f mm3, expected %.3f\n", width, volume(*body), expected);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer s(body->occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  CHECK_NEAR_TOL(volume(*body), expected, 1.0e-3);
  CHECK(body->find_faces("F3:start(r1)").size() == 1 && body->find_faces("F3:end(r1)").size() == 1);
  CHECK(body->find_faces("F3:side(c1)").size() == 2);
  check_notes(*body, folds ? kFolds : nullptr);
}

void test_solids() {
  check_solid(40.0, false);
  check_solid(80.0, true);
}

// A line of 4 across a loop of the path, whose branches cross or, lifted, pass
// 39 mm apart.
void test_path_across_itself() {
  for (const double lift : {0.0, 60.0}) {
    ModelCurve curve;
    curve.kind = ModelCurveKind::BSpline;
    curve.degree = 3;
    curve.poles = {gp_Pnt(0, 0, 0), gp_Pnt(120, 100, lift / 3), gp_Pnt(-40, 100, 2 * lift / 3), gp_Pnt(80, 0, lift)};
    curve.knots = {0, 0, 0, 0, 1, 1, 1, 1};
    const Path path{{"p1", curve}};
    const detail::Spine spine(detail::path_wire(path));
    const gp_Dir t = spine.tangent(0.0);
    SweepSpec spec = along(path, 90.0, 1.0);
    spec.frame.x_axis = t.Crossed(gp_Dir(0, 0, 1));
    spec.frame.y_axis = t.Crossed(spec.frame.x_axis);
    PathCurve across;
    across.name = "c1";
    across.curve.kind = ModelCurveKind::Line;
    across.curve.start = gp_Pnt(0, 0, 0).Translated(gp_Vec(spec.frame.y_axis) * -2.0);
    across.curve.end = gp_Pnt(0, 0, 0).Translated(gp_Vec(spec.frame.y_axis) * 2.0);
    const ShapePtr sheet = sweep_sheet(spec, {Path{across}});
    std::printf("line along a path %s\n", lift > 0.0 ? "clear of itself" : "across itself");
    check_notes(*sheet, lift > 0.0 ? nullptr : kCrosses);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sweep_tight_bends) {
  test::guarded("past the center", test::test_past_the_center);
  test::guarded("clear of the center", test::test_clear_of_the_center);
  test::guarded("line without a twist", test::test_line_without_a_twist);
  test::guarded("solids", test::test_solids);
  test::guarded("path across itself", test::test_path_across_itself);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("sweep tight bends: all checks passed\n");
  return 0;
}
