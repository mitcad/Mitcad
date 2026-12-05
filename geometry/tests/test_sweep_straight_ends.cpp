// SPDX-License-Identifier: MIT
// Sweeps and pipes along paths in no plane that run straight at a point
// (mitcad#3489, GitHub #1178): a Blend Curve between the ends of two skew
// lines, Curvature (or Tangent of degree 5) at its ends, starts and ends
// straight, where the Frenet frame is not defined; the corrected Frenet
// frame jumped beside such an end and a perpendicular Sweep at End Scale 1
// failed with "the profile could not be swept along the path", while 0.99
// (a varied sweep, along frames carried without twisting) built. Here the
// blend's poles are made as Blend Curve makes them (one Bezier span of
// degree 5, its legs a fifth of the gap, the first three and the last three
// poles in line), a square of side 6 turned 45 degrees about the path (a
// diamond) at its start: at End Scale 1 the sweep is a valid solid holding
// the square's area times the path's length within 0.1 %, its end cap the
// whole square square to the path's end; at 0.99 it tapers (the end cap
// 0.99^2 of the square). The same with a hole in the profile, with the
// profile in the middle of the path swept both ways, along a spline of
// several spans that starts straight, and as Pipe (square, hollow square,
// circle). Unchanged: a blend of degree 3 (Tangent ends, bent at its ends)
// and a blend in one plane keep their frames and build as before.

#include <cstddef>
#include <cstdio>
#include <exception>
#include <limits>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/spine.hpp"
#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kSide = 6.0;     // the square profile's side
constexpr double kVolume = 1e-3;  // relative

// One Bezier span of the poles as a path curve.
ModelCurve bezier(const std::vector<gp_Pnt>& poles) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = static_cast<int>(poles.size()) - 1;
  curve.poles = poles;
  for (std::size_t i = 0; i < 2 * poles.size(); ++i) {
    curve.knots.push_back(i < poles.size() ? 0.0 : 1.0);
  }
  return curve;
}

gp_Pnt along(const gp_Pnt& p, const gp_Vec& d, double s) { return p.Translated(d * s); }

// The ends a blend joins: the end of a line at `a` running along `a_dir`
// (outward from the line's end) and the end of one at `b` (`b_dir` outward
// from it, into the gap).
struct Gap {
  gp_Pnt a;
  gp_Vec a_dir;
  gp_Pnt b;
  gp_Vec b_dir;
};

// Blend Curve's poles: degree 5 for a Curvature end (a line's curvature
// is none, so its second pole lies on the tangent), degree 3 for Tangent at
// both ends.
ModelCurve blend(const Gap& gap, bool curvature) {
  const double length = gap.a.Distance(gap.b);
  if (!curvature) {
    const double s = length / 3.0;
    return bezier({gap.a, along(gap.a, gap.a_dir, s), along(gap.b, gap.b_dir, s), gap.b});
  }
  const double s = length / 5.0;
  return bezier({gap.a, along(gap.a, gap.a_dir, s), along(gap.a, gap.a_dir, 2.0 * s), along(gap.b, gap.b_dir, 2.0 * s),
                 along(gap.b, gap.b_dir, s), gap.b});
}

// Two skew lines: one coming down the Z axis to the origin, one ending at
// (70, 40, -50) whose run continues back along +X and a little down.
Gap skew_gap() {
  return {gp_Pnt(0, 0, 0), gp_Vec(0, 0, -1), gp_Pnt(70, 40, -50), gp_Vec(gp_Dir(-40, 0, 10))};
}

// The same in the XZ plane.
Gap planar_gap() {
  return {gp_Pnt(0, 0, 0), gp_Vec(0, 0, -1), gp_Pnt(70, 0, -50), gp_Vec(gp_Dir(-40, 0, 10))};
}

double length_of(const Path& path) {
  return mitcad::geometry::detail::Spine(mitcad::geometry::detail::path_wire(path)).length();
}

bool valid(const Shape& shape) { return BRepCheck_Analyzer(shape.occt()).IsValid(); }

double volume_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

// The planar face whose centre lies nearest to `near`: its area and its
// normal (none without a planar face).
struct Cap {
  double area = 0.0;
  double off = std::numeric_limits<double>::infinity();
  std::optional<gp_Dir> normal;
};

Cap cap_at(const Shape& shape, const gp_Pnt& near) {
  Cap best;
  for (TopExp_Explorer f(shape.occt(), TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    const double off = props.CentreOfMass().Distance(near);
    if (off < best.off) {
      best.off = off;
      best.area = props.Mass();
      best.normal = surface.Plane().Axis().Direction();
    }
  }
  return best;
}

// A square of side `side` about the frame's origin, turned 45 degrees (a
// diamond, as the reported profile), with a square hole of side `hole`
// when that is not 0.
Region diamond(double side, double hole) {
  Region region = rectangle_region(-side / 2.0, -side / 2.0, side, side);
  if (hole > 0.0) {
    region.loops.push_back(rectangle_region(-hole / 2.0, -hole / 2.0, hole, hole).loops.front());
  }
  region.name = "r1";
  int name = 10;
  for (Loop& loop : region.loops) {
    for (Segment& segment : loop.segments) {
      segment.name = "c" + std::to_string(name++);
    }
  }
  return region;
}

// The profile's frame at arc length `s` along the path: square to it, its
// x axis turned 45 degrees from any normal (a diamond about the path).
Frame frame_at(const Path& path, double s) {
  const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
  const gp_Dir t = spine.tangent(s);
  const gp_Dir n = mitcad::geometry::detail::any_normal(t);
  const gp_Dir m = t.Crossed(n);
  Frame frame;
  frame.origin = spine.point(s);
  frame.x_axis = gp_Dir(gp_Vec(n) + gp_Vec(m));
  frame.y_axis = t.Crossed(frame.x_axis);
  return frame;
}

SweepSpec sweep_along(const Path& path, double scale, double hole = 0.0, double at = 0.0) {
  SweepSpec spec;
  spec.feature = "F5";
  spec.frame = frame_at(path, at);
  spec.regions = {diamond(kSide, hole)};
  spec.path = path;
  spec.extent1 = 1.0;
  spec.extent2 = 1.0;
  spec.orientation = SweepOrientation::Perpendicular;
  spec.scale = scale;
  return spec;
}

// The path's end point and its tangent there.
std::pair<gp_Pnt, gp_Dir> end_of(const Path& path) {
  const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
  return {spine.point(spine.length()), spine.tangent(spine.length())};
}

// Swept at End Scale 1: a valid solid of the profile's area times the
// path's length, its end cap the whole profile square to the path.
void check_untapered(const char* what, const Path& path, double hole = 0.0, double at = 0.0) {
  ShapePtr swept;
  try {
    swept = sweep(sweep_along(path, 1.0, hole, at));
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  CHECK(swept != nullptr);
  if (!swept) {
    return;
  }
  const double area = kSide * kSide - hole * hole;
  const double length = length_of(path);
  CHECK(valid(*swept));
  CHECK_NEAR_TOL(volume_of(*swept), area * length, kVolume);
  const auto [end, tangent] = end_of(path);
  const Cap cap = cap_at(*swept, end);
  CHECK(cap.normal.has_value());
  CHECK(cap.off < 1e-3);
  CHECK_NEAR_TOL(cap.area, area, 1e-6);
  if (cap.normal) {
    CHECK(cap.normal->IsParallel(tangent, 1e-4));
  }
  std::printf("%s: volume %.4f of %.4f, end cap %.6f\n", what, volume_of(*swept), area * length, cap.area);
}

// The reported case: a Blend Curve of degree 5 between skew lines. Its
// Frenet frame is not defined at its ends; at End Scale 1 it builds,
// untapered, and at 0.99 it tapers.
void test_reported_blend() {
  const Path path{{"F3:curve1", blend(skew_gap(), true)}};
  const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
  CHECK(!spine.plane_normal());
  CHECK(mitcad::geometry::detail::frenet_undefined(spine));
  CHECK(mitcad::geometry::detail::carried_mode(spine).has_value());
  check_untapered("blend of degree 5, End Scale 1", path);
  // At 0.99 as before: tapered, the end cap 0.99^2 of the square.
  const ShapePtr tapered = sweep(sweep_along(path, 0.99));
  CHECK(valid(*tapered));
  const Cap cap = cap_at(*tapered, end_of(path).first);
  CHECK_NEAR_TOL(cap.area, kSide * kSide * 0.99 * 0.99, 1e-4);
  CHECK(volume_of(*tapered) < kSide * kSide * length_of(path));
  CHECK(volume_of(*tapered) > kSide * kSide * 0.99 * 0.99 * length_of(path));
}

// A hole in the profile, and the profile in the middle of the path swept
// both ways.
void test_hole_and_middle() {
  const Path path{{"F3:curve1", blend(skew_gap(), true)}};
  check_untapered("blend of degree 5, profile with a hole", path, 2.0);
  check_untapered("blend of degree 5, profile in the middle", path, 0.0, length_of(path) / 2.0);
}

// A spline of three spans in no plane whose first three poles lie in line
// so that its second derivative vanishes at its start (knots 0 0 0 0 1 2 3
// 3 3 3: the second leg twice the first).
void test_spline_starting_straight() {
  ModelCurve curve;
  curve.kind = ModelCurveKind::BSpline;
  curve.degree = 3;
  curve.poles = {gp_Pnt(0, 0, 0),    gp_Pnt(0, 0, -5),   gp_Pnt(0, 0, -15),
                 gp_Pnt(10, 20, -35), gp_Pnt(40, 25, -45), gp_Pnt(60, 10, -50)};
  curve.knots = {0, 0, 0, 0, 1, 2, 3, 3, 3, 3};
  const Path path{{"F3:c1", curve}};
  const mitcad::geometry::detail::Spine spine(mitcad::geometry::detail::path_wire(path));
  CHECK(!spine.plane_normal());
  CHECK(mitcad::geometry::detail::frenet_undefined(spine));
  check_untapered("spline starting straight, End Scale 1", path);
}

// Pipe along the reported blend: square, hollow square and circle.
void test_pipes() {
  const Path path{{"F3:curve1", blend(skew_gap(), true)}};
  const double length = length_of(path);
  const struct {
    const char* what;
    PipeSection section;
    double thickness;
    double area;
  } cases[] = {
      {"square pipe", PipeSection::Square, 0.0, kSide * kSide},
      {"hollow square pipe", PipeSection::Square, 1.0, kSide * kSide - (kSide - 2.0) * (kSide - 2.0)},
      {"round pipe", PipeSection::Circular, 0.0, kPi * kSide * kSide / 4.0},
  };
  for (const auto& c : cases) {
    PipeSpec spec;
    spec.feature = "F6";
    spec.path = path;
    spec.section = c.section;
    spec.size = kSide;
    spec.thickness = c.thickness;
    ShapePtr piped;
    try {
      piped = pipe(spec);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "%s: %s\n", c.what, error.what());
    }
    CHECK(piped != nullptr);
    if (piped) {
      CHECK(valid(*piped));
      CHECK_NEAR_TOL(volume_of(*piped), c.area * length, kVolume);
    }
  }
}

// Unchanged: a blend of degree 3 bends at its ends (the corrected Frenet
// frame as before), and a blend in one plane keeps the plane's normal as
// its binormal; both build at End Scale 1.
void test_unchanged() {
  const Path tangent{{"F3:curve1", blend(skew_gap(), false)}};
  const mitcad::geometry::detail::Spine bent(mitcad::geometry::detail::path_wire(tangent));
  CHECK(!mitcad::geometry::detail::frenet_undefined(bent));
  CHECK(!mitcad::geometry::detail::carried_mode(bent).has_value());
  check_untapered("blend of degree 3, End Scale 1", tangent);
  const Path planar{{"F3:curve1", blend(planar_gap(), true)}};
  const mitcad::geometry::detail::Spine flat(mitcad::geometry::detail::path_wire(planar));
  CHECK(flat.plane_normal().has_value());
  CHECK(!mitcad::geometry::detail::carried_mode(flat).has_value());
  check_untapered("blend of degree 5 in one plane, End Scale 1", planar);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sweep_straight_ends) {
  test::guarded("reported blend", test::test_reported_blend);
  test::guarded("hole and middle", test::test_hole_and_middle);
  test::guarded("spline starting straight", test::test_spline_starting_straight);
  test::guarded("pipes", test::test_pipes);
  test::guarded("unchanged", test::test_unchanged);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("sweep straight ends: all checks passed\n");
  return 0;
}
