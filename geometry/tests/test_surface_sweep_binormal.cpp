// SPDX-License-Identifier: MIT
// Surface Sweep of curves with a fixed binormal (mitcad#6994), after the solid
// sweep's (mitcad#397, test_sweeps.cpp test_fixed_binormal): along an arc of
// radius 50 in a plane tilted 20 degrees about X, an open chain whose first
// line is level stays level all along with the binormal up, and a closed
// chain sweeps the walls of the same profile's solid sweep, from the path's
// start, along a sloped line on into the arc, and both ways from the middle
// of the path. Refused at a corner (also one at the curves), along the
// binormal and in the parallel orientation. Without a binormal the level
// line leans with the arc's plane, as before.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/input_check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kRadius = 50.0;
constexpr double kTilt = kPi / 9.0;
// Ten times what the swept sides are approximated within (mm).
constexpr double kNear = 1.0e-3;

const gp_Pnt kStart(kRadius, 0, 0);
const gp_Dir kUp(0, 0, 1);
// The arc's axis, and the way the path runs at kStart.
const gp_Dir kNormal(0, -std::sin(kTilt), std::cos(kTilt));
const gp_Dir kAhead(0, std::cos(kTilt), std::sin(kTilt));

PathCurve line(const std::string& name, const gp_Pnt& a, const gp_Pnt& b) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::Line;
  piece.curve.start = a;
  piece.curve.end = b;
  return piece;
}

PathCurve arc(const std::string& name, const gp_Pnt& center, const gp_Dir& normal, const gp_Dir& x, double radius,
              double first, double last) {
  PathCurve piece;
  piece.name = name;
  piece.curve.kind = ModelCurveKind::Conic;
  piece.curve.center = center;
  piece.curve.normal = normal;
  piece.curve.x_axis = x;
  piece.curve.major = radius;
  piece.curve.minor = radius;
  piece.curve.first = first;
  piece.curve.last = last;
  return piece;
}

// The sloped arc from one angle to another; kStart is at 0.
PathCurve sloped(double first, double last) {
  return arc("c30", gp_Pnt(0, 0, 0), kNormal, gp_Dir(1, 0, 0), kRadius, first, last);
}

gp_Pnt ahead(const gp_Pnt& p, double s) { return p.Translated(gp_Vec(kAhead) * s); }

// The sketch square to the path at `origin`, its x level.
Frame frame_at(const gp_Pnt& origin) {
  Frame frame;
  frame.origin = origin;
  frame.x_axis = gp_Dir(1, 0, 0);
  frame.y_axis = kAhead.Crossed(gp_Dir(1, 0, 0));
  return frame;
}

gp_Pln plane_of(const Frame& frame) { return gp_Pln(frame.origin, frame.normal()); }

// The region's outline as a closed chain, its curves named as its segments.
Path outline(const Frame& frame, const Region& region) {
  Path chain;
  for (const Segment& segment : region.loops.front().segments) {
    chain.push_back(line(segment.name, frame.point(segment.start), frame.point(segment.end)));
  }
  return chain;
}

// An open chain: a level line across the path, 20 long, and one square to it
// from its end.
Path open_chain(const Frame& frame) {
  return {line("c21", frame.point(gp_Pnt2d(-10, 0)), frame.point(gp_Pnt2d(10, 0))),
          line("c22", frame.point(gp_Pnt2d(10, 0)), frame.point(gp_Pnt2d(10, 3)))};
}

double area_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape, props);
  return props.Mass();
}

// How many faces have the name (its pieces "#k" among them).
int named(const Shape& shape, const std::string& name) { return static_cast<int>(shape.find_faces(name).size()); }

// The faces of one name.
TopoDS_Compound faces_of(const Shape& shape, const std::string& name) {
  BRep_Builder builder;
  TopoDS_Compound all;
  builder.MakeCompound(all);
  for (const int i : shape.find_faces(name)) {
    builder.Add(all, shape.face(i));
  }
  return all;
}

// Points spread over the faces of one name, their edges' among them (a swept
// side covers its surface's whole parameter range).
std::vector<gp_Pnt> points_on(const Shape& shape, const std::string& name) {
  constexpr int kSteps = 5;
  std::vector<gp_Pnt> points;
  for (const int i : shape.find_faces(name)) {
    const BRepAdaptor_Surface surface(TopoDS::Face(shape.face(i)));
    const double u0 = surface.FirstUParameter();
    const double u1 = surface.LastUParameter();
    const double v0 = surface.FirstVParameter();
    const double v1 = surface.LastVParameter();
    for (int j = 0; j <= kSteps; ++j) {
      for (int k = 0; k <= kSteps; ++k) {
        points.push_back(surface.Value(u0 + (u1 - u0) * j / kSteps, v0 + (v1 - v0) * k / kSteps));
      }
    }
  }
  return points;
}

// How far above or below the path at most the level line's wall lies, each
// point against the arc's point it is swept with (the one nearest to it).
double off_level(const Shape& sheet) {
  double off = 0.0;
  for (const gp_Pnt& p : points_on(sheet, "F7:side(c21)")) {
    const double angle = std::atan2(gp_Vec(p.XYZ()).Dot(gp_Vec(kAhead)), p.X());
    off = std::max(off, std::abs(p.Z() - kRadius * std::sin(angle) * std::sin(kTilt)));
  }
  return off;
}

void test_open_chain_stays_level() {
  const Frame frame = frame_at(kStart);
  // From the path's start, and both ways from its middle.
  const std::vector<std::pair<Path, int>> cases = {{{sloped(0.0, kPi / 2)}, 1}, {{sloped(-kPi / 4, kPi / 4)}, 2}};
  for (const auto& [path, pieces] : cases) {
    const ShapePtr level = sweep_sheet("F7", {open_chain(frame)}, path, plane_of(frame), 1.0, 1.0,
                                       SweepOrientation::Perpendicular, kUp);
    CHECK(named(*level, "F7:side(c21)") == pieces);
    CHECK(named(*level, "F7:side(c22)") == pieces);
    CHECK_NEAR_TOL(off_level(*level), 0.0, kNear);

    // Without a binormal, as before: the line stays in the arc's plane, a
    // flat strip along it, and so leans up to 10 sin 20 degrees.
    const ShapePtr leaning =
        sweep_sheet("F7", {open_chain(frame)}, path, plane_of(frame), 1.0, 1.0, SweepOrientation::Perpendicular);
    CHECK(named(*leaning, "F7:side(c21)") == pieces);
    double out = 0.0;
    for (const gp_Pnt& p : points_on(*leaning, "F7:side(c21)")) {
      out = std::max(out, std::abs(gp_Vec(p.XYZ()).Dot(gp_Vec(kNormal))));
    }
    CHECK_NEAR_TOL(out, 0.0, kNear);
    CHECK_NEAR_TOL(area_of(faces_of(*leaning, "F7:side(c21)")), 20.0 * kRadius * kPi / 2, 1e-5);
    CHECK(off_level(*leaning) > 2.0);
  }
}

// The lines c1..c4 of a sketched rectangle, each named with its neighbours.
const char* const kSides[4] = {"c1[c4,c2]", "c2[c1,c3]", "c3[c2,c4]", "c4[c3,c1]"};

// The closed profile: 20 by 2 about the frame's origin.
Region profile() {
  Region region = rectangle_region(-10, -1, 20, 2);
  region.name = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
  for (std::size_t i = 0; i < 4; ++i) {
    region.loops.front().segments[i].name = kSides[i];
  }
  return region;
}

// The closed chain's walls are the solid sweep's of the same profile.
void same_walls(const char* what, const Path& path, const gp_Pnt& origin) {
  const Frame frame = frame_at(origin);
  const Region region = profile();
  SweepSpec spec;
  spec.feature = "F7";
  spec.frame = frame;
  spec.regions = {region};
  spec.path = path;
  spec.binormal = kUp;
  const ShapePtr solid = sweep(spec);
  const ShapePtr sheet = sweep_sheet("F7", {outline(frame, region)}, path, plane_of(frame), 1.0, 1.0,
                                     SweepOrientation::Perpendicular, kUp);
  for (int i = 0; i < 4; ++i) {
    const std::string name = face_name("F7", "side", kSides[i]);
    CHECK(named(*solid, name) >= 1);
    CHECK(named(*sheet, name) >= 1);
    const TopoDS_Compound wall = faces_of(*sheet, name);
    CHECK_NEAR_TOL(area_of(wall), area_of(faces_of(*solid, name)), 1e-4);
    double off = 0.0;
    for (const gp_Pnt& p : points_on(*solid, name)) {
      const BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), wall);
      CHECK(distance.IsDone());
      off = std::max(off, distance.IsDone() ? distance.Value() : 1.0);
    }
    if (off > kNear) {
      std::fprintf(stderr, "%s, side %d: %.6g mm off the solid sweep's\n", what, i, off);
      ++failures;
    }
  }
}

void test_closed_chain_as_the_solid() {
  same_walls("from the start of the arc", {sloped(0.0, kPi / 2)}, kStart);
  const gp_Pnt before = ahead(kStart, -30);
  same_walls("along a line into the arc", {line("c31", before, kStart), sloped(0.0, kPi / 2)}, before);
  same_walls("both ways from the middle", {sloped(-kPi / 4, kPi / 4)}, kStart);
}

void test_refused() {
  const Frame frame = frame_at(kStart);
  const auto swept = [&](const Path& path, const Frame& at, SweepOrientation orientation) {
    sweep_sheet("F7", {open_chain(at)}, path, plane_of(at), 1.0, 1.0, orientation, kUp);
  };
  const auto perpendicular = [&](const Path& path, const Frame& at) {
    swept(path, at, SweepOrientation::Perpendicular);
  };
  // A corner on the way, and one where the curves are.
  const gp_Pnt before = ahead(kStart, -30);
  const Path corner = {line("c31", before, kStart), line("c32", kStart, gp_Pnt(20, 0, 0))};
  CHECK(throws_with([&] { perpendicular(corner, frame_at(before)); },
                    "a fixed binormal along a path with corners"));
  const Path at_curves = {line("c31", before, kStart), line("c32", kStart, gp_Pnt(kRadius, 30, 0))};
  CHECK(throws_with([&] { perpendicular(at_curves, frame); }, "a fixed binormal along a path with corners"));
  // An arc that ends running straight up, along the binormal.
  Frame level;
  level.origin = kStart;
  level.x_axis = gp_Dir(1, 0, 0);
  level.y_axis = gp_Dir(0, 0, -1);
  const Path rising = {arc("c33", gp_Pnt(kRadius, 0, 30), gp_Dir(1, 0, 0), gp_Dir(0, 0, -1), 30, 0, kPi / 2)};
  CHECK(throws_with([&] { perpendicular(rising, level); }, "runs along the sweep's binormal"));
  CHECK(throws_with([&] { swept({sloped(0.0, kPi / 2)}, frame, SweepOrientation::Parallel); },
                    "a fixed binormal with parallel orientation"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(surface_sweep_binormal) {
  mitcad::geometry::enable_input_checks(true);
  test::guarded("open chain stays level", test::test_open_chain_stays_level);
  test::guarded("closed chain as the solid", test::test_closed_chain_as_the_solid);
  test::guarded("refused", test::test_refused);
  for (const std::string& change : mitcad::geometry::input_changes()) {
    std::fprintf(stderr, "an input changed: %s\n", change.c_str());
    ++test::failures;
  }
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("surface sweep binormal: all checks passed\n");
  return 0;
}
