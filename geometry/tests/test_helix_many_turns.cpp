// SPDX-License-Identifier: MIT
// Helices of many turns (mitcad#7887): a strand of rope, six arcs that meet
// in corners, turned about its middle. OCCT's pipe shell approximates each
// side in at most 100 pieces, and the sides of 33.3 turns of the 60 mm strand
// (and of 38.5 turns of the 12 mm one) need 128: the last piece took the
// turns that were left, the side's corners merged, and the helix failed with
// "the profile could not be swept along the path". The profile lies square to
// the axis, so the volume is its area times the length along the axis, and
// the end is the profile turned by the turns. A spring of rectangular wire,
// its profile on a plane through the axis, failed the same way at 74 turns.
// The same limit held for a surface helix of the strand's curves and for a
// sweep and a pipe along a Helix Curve (mitcad#7890).

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRep_Tool.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/surface_sweeps.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The strand of diameter d: its corners lie kCorner d from the middle, at 30
// degrees and every 60 from there, and the arcs' centers kCenter d from it,
// between them.
constexpr double kCorner = 0.359590;
constexpr double kCenter = 0.32;

gp_Pnt2d polar(double radius, double degrees) {
  const double a = degrees * kPi / 180.0;
  return {radius * std::cos(a), radius * std::sin(a)};
}

Region strand(double d) {
  Region region;
  region.name = "r{strand}";
  Loop loop;
  for (int k = 0; k < 6; ++k) {
    const gp_Pnt2d from = polar(kCorner * d, 60.0 * k - 30.0);
    const gp_Pnt2d to = polar(kCorner * d, 60.0 * k + 30.0);
    Segment arc;
    arc.name = "c" + std::to_string(k + 1);
    arc.kind = SegmentKind::Arc;
    arc.center = polar(kCenter * d, 60.0 * k);
    arc.radius = arc.center.Distance(from);
    arc.start_angle = std::atan2(from.Y() - arc.center.Y(), from.X() - arc.center.X());
    arc.end_angle = std::atan2(to.Y() - arc.center.Y(), to.X() - arc.center.X());
    loop.segments.push_back(arc);
  }
  region.loops.push_back(loop);
  return region;
}

// The hexagon of the corners and the six segments beyond its sides.
double strand_area(double d) {
  const double half = kCorner * d / 2.0;                                   // half a side
  const double inwards = kCenter * d - kCorner * d * std::sqrt(3.0) / 2.0; // the arc's center beyond the side
  const double radius = std::hypot(half, inwards);
  const double angle = 2.0 * (kPi - std::atan2(half, inwards));
  return 1.5 * std::sqrt(3.0) * kCorner * d * kCorner * d + 3.0 * radius * radius * (angle - std::sin(angle));
}

// The region with its curves named, as a sketch's are.
Region named(Region region) {
  region.name = "r{profile}";
  int number = 0;
  for (Segment& segment : region.loops.front().segments) {
    segment.name = "c" + std::to_string(++number);
  }
  return region;
}

bool has_vertex(const TopoDS_Shape& shape, const gp_Pnt& at, double within = 1.0e-4) {
  for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
    if (BRep_Tool::Pnt(TopoDS::Vertex(v.Current())).Distance(at) < within) {
      return true;
    }
  }
  return false;
}

void test_turns(double d, double length, bool cornered) {
  HelixSweepSpec spec;
  spec.feature = "F2";
  spec.regions = {cornered ? strand(d) : named(circle_region(0, 0, d / 2.0))};
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  spec.pitch = 6.5 * d;
  spec.revolutions = length / spec.pitch;
  const ShapePtr helix = helix_sweep(spec);
  CHECK(BRepCheck_Analyzer(helix->occt()).IsValid());
  int shells = 0;
  for (TopExp_Explorer s(helix->occt(), TopAbs_SHELL); s.More(); s.Next()) {
    ++shells;
    CHECK(BRep_Tool::IsClosed(s.Current()));
  }
  CHECK(shells == 1);
  const double area = cornered ? strand_area(d) : kPi * d * d / 4.0;
  CHECK_NEAR_TOL(volume(*helix), area * length, 1.0e-5);
  if (cornered) {
    CHECK(helix->face_count() == 8);
    for (int k = 0; k < 6; ++k) {
      const gp_Pnt2d corner = polar(kCorner * d, 60.0 * k + 30.0 + 360.0 * spec.revolutions);
      CHECK(has_vertex(helix->occt(), gp_Pnt(corner.X(), corner.Y(), length)));
    }
  }
}

void test_thick_strand() { test_turns(60, 13000, true); }
void test_thin_strand() { test_turns(12, 3000, true); }
void test_shorter_strand() { test_turns(12, 2600, true); }
void test_round_bar() { test_turns(12, 3000, false); }

// A steep helix of a circle close to the axis, in a plane 30 degrees off
// square to it: the body starts at the profile, and ends at the profile turned
// 3.25 times and raised by as many pitches (the path, wider than the
// profile's own, starts off the plane; the profile is placed at its start all
// the same, not where the path crosses the plane, further along the axis).
void test_tilted_profile() {
  constexpr double kRadius = 0.3;
  constexpr double kOut = 0.5;
  const double c = std::cos(kPi / 6.0);
  const double s = std::sin(kPi / 6.0);
  HelixSweepSpec spec;
  spec.feature = "F2";
  spec.frame.origin = gp_Pnt(kOut, 0, 0);
  spec.frame.x_axis = gp_Dir(0, 1, 0);
  spec.frame.y_axis = gp_Dir(-c, 0, s);
  spec.regions = {named(circle_region(0, 0, kRadius))};
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  spec.pitch = 100;
  spec.revolutions = 3.25;
  const ShapePtr helix = helix_sweep(spec);
  CHECK(BRepCheck_Analyzer(helix->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*helix), kPi * kRadius * kRadius * c * 325.0, 1.0e-5);
  // Where the circle starts, on the profile and at the end.
  CHECK(has_vertex(helix->occt(), gp_Pnt(kOut, kRadius, 0)));
  CHECK(has_vertex(helix->occt(), gp_Pnt(-kRadius, kOut, 325)));
}


// The reported spring: wire of 2.2 x 2.2 mm from 2.6 to 4.8 mm off the axis,
// 74 turns. Its section moves square to its plane only by turning, so the
// volume is its area times the way of its middle round the axis.
void test_spring() {
  constexpr double kSide = 2.2;
  constexpr double kInner = 2.6;
  constexpr double kLow = -3.3;
  HelixSweepSpec spec;
  spec.feature = "F2";
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 0, 1);
  spec.regions = {named(rectangle_region(kInner, kLow, kSide, kSide))};
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  spec.pitch = 4.062162162162163;
  spec.revolutions = 74;
  const ShapePtr helix = helix_sweep(spec);
  CHECK(BRepCheck_Analyzer(helix->occt()).IsValid());
  int shells = 0;
  for (TopExp_Explorer s(helix->occt(), TopAbs_SHELL); s.More(); s.Next()) {
    ++shells;
    CHECK(BRep_Tool::IsClosed(s.Current()));
  }
  CHECK(shells == 1);
  CHECK(helix->face_count() == 6);
  const double way = 2.0 * kPi * (kInner + kSide / 2.0) * spec.revolutions;
  CHECK_NEAR_TOL(volume(*helix), kSide * kSide * way, 1.0e-5);
  for (const double out : {kInner, kInner + kSide}) {
    for (const double up : {kLow, kLow + kSide}) {
      CHECK(has_vertex(helix->occt(), gp_Pnt(out, 0, up)));
      CHECK(has_vertex(helix->occt(), gp_Pnt(out, 0, up + spec.pitch * spec.revolutions)));
    }
  }
}

// (mitcad#7890) The strand's six arcs as curves, a closed chain.
Path strand_curves(double d) {
  Path chain;
  const Region region = strand(d);
  for (const Segment& arc : region.loops.front().segments) {
    PathCurve piece;
    piece.name = arc.name;
    piece.curve.kind = ModelCurveKind::Conic;
    piece.curve.center = gp_Pnt(arc.center.X(), arc.center.Y(), 0);
    piece.curve.normal = gp_Dir(0, 0, 1);
    piece.curve.x_axis = gp_Dir(1, 0, 0);
    piece.curve.major = arc.radius;
    piece.curve.minor = arc.radius;
    piece.curve.first = arc.start_angle;
    piece.curve.last = arc.end_angle > arc.start_angle ? arc.end_angle : arc.end_angle + 2.0 * kPi;
    chain.push_back(piece);
  }
  return chain;
}

// A surface helix of the 12 mm strand's curves, 38.5 turns: a side for each
// arc, the corners at the end turned by the turns.
void test_strand_sheet() {
  constexpr double kDiameter = 12;
  constexpr double kLength = 3000;
  constexpr double kPitch = 6.5 * kDiameter;
  const ShapePtr sheet = helix_sheet("F2", {strand_curves(kDiameter)}, gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)),
                                     kPitch, kLength / kPitch, false);
  CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
  CHECK(sheet->face_count() == 6);
  for (int k = 0; k < 6; ++k) {
    const gp_Pnt2d start = polar(kCorner * kDiameter, 60.0 * k + 30.0);
    const gp_Pnt2d end = polar(kCorner * kDiameter, 60.0 * k + 30.0 + 360.0 * kLength / kPitch);
    CHECK(has_vertex(sheet->occt(), gp_Pnt(start.X(), start.Y(), 0)));
    CHECK(has_vertex(sheet->occt(), gp_Pnt(end.X(), end.Y(), kLength)));
  }
}

// A straight line across the axis, its middle on it, 2.25 turns: the sheet
// starts at the line, not where a path beside it comes nearer to it.
void test_line_across_axis() {
  PathCurve line;
  line.name = "c1";
  line.curve.kind = ModelCurveKind::Line;
  line.curve.start = gp_Pnt(0, -15, 0);
  line.curve.end = gp_Pnt(0, 15, 0);
  const std::vector<Path> chains{Path{line}};
  const ShapePtr sheet = helix_sheet("F2", chains, gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 2.0, 2.25, false);
  CHECK(BRepCheck_Analyzer(sheet->occt()).IsValid());
  for (const double side : {-15.0, 15.0}) {
    CHECK(has_vertex(sheet->occt(), gp_Pnt(0, side, 0)));
    CHECK(has_vertex(sheet->occt(), gp_Pnt(-side, 0, 4.5)));
  }
}

// A Helix Curve of 120 turns, and how far it rises.
constexpr double kCurveRadius = 20;
constexpr double kCurvePitch = 12;
constexpr double kCurveTurns = 120;
constexpr double kCurveRise = kCurvePitch * kCurveTurns;

Path long_helix() {
  PathCurve piece;
  piece.name = "c1";
  piece.curve.kind = ModelCurveKind::Helix;
  piece.curve.center = gp_Pnt(0, 0, 0);
  piece.curve.normal = gp_Dir(0, 0, 1);
  piece.curve.x_axis = gp_Dir(1, 0, 0);
  piece.curve.major = kCurveRadius;
  piece.curve.minor = kCurvePitch;
  piece.curve.first = 0;
  piece.curve.last = 2.0 * kPi * kCurveTurns;
  return {piece};
}

// How far a sweep's sides may lie from the motion before it is refused, mm.
constexpr double kSweptWithin = 1.0e-3;

// A rectangle in the plane through the axis swept along it: the volume its
// area times the way of its middle round the axis, the corners at the end
// straight above those at the start.
void test_sweep_along_helix_curve() {
  constexpr double kWidth = 3;
  constexpr double kHeight = 2;
  SweepSpec spec;
  spec.feature = "F3";
  spec.frame.origin = gp_Pnt(kCurveRadius, 0, 0);
  spec.frame.x_axis = gp_Dir(1, 0, 0);
  spec.frame.y_axis = gp_Dir(0, 0, -1);
  spec.regions = {rectangle_region(-kWidth / 2.0, -kHeight / 2.0, kWidth, kHeight)};
  spec.path = long_helix();
  const ShapePtr swept = sweep(spec);
  CHECK(BRepCheck_Analyzer(swept->occt()).IsValid());
  CHECK_NEAR_TOL(volume(*swept), kWidth * kHeight * 2.0 * kPi * kCurveRadius * kCurveTurns, 1.0e-4);
  for (const double out : {-kWidth / 2.0, kWidth / 2.0}) {
    for (const double up : {-kHeight / 2.0, kHeight / 2.0}) {
      CHECK(has_vertex(swept->occt(), gp_Pnt(kCurveRadius + out, 0, up), kSweptWithin));
      CHECK(has_vertex(swept->occt(), gp_Pnt(kCurveRadius + out, 0, kCurveRise + up), kSweptWithin));
    }
  }
}

// A square pipe along it (its own way through the code): each of its corners
// at the start has one straight above it at the end.
void test_pipe_along_helix_curve() {
  constexpr double kSide = 2;
  PipeSpec spec;
  spec.feature = "F3";
  spec.path = long_helix();
  spec.section = PipeSection::Square;
  spec.size = kSide;
  const ShapePtr made = pipe(spec);
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  const double length = kCurveTurns * std::hypot(2.0 * kPi * kCurveRadius, kCurvePitch);
  CHECK_NEAR_TOL(volume(*made), kSide * kSide * length, 1.0e-4);
  std::vector<gp_Pnt> corners;
  for (TopExp_Explorer v(made->occt(), TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_Pnt at = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
    bool seen = at.Z() > kCurveRise / 2.0;
    for (const gp_Pnt& corner : corners) {
      seen = seen || corner.Distance(at) < kSweptWithin;
    }
    if (!seen) {
      corners.push_back(at);
    }
  }
  CHECK(corners.size() == 4);
  for (const gp_Pnt& corner : corners) {
    CHECK(has_vertex(made->occt(), gp_Pnt(corner.X(), corner.Y(), corner.Z() + kCurveRise), kSweptWithin));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(helix_many_turns) {
  test::guarded("a 60 mm strand, 33.3 turns", test::test_thick_strand);
  test::guarded("a 12 mm strand, 38.5 turns", test::test_thin_strand);
  test::guarded("a 12 mm strand, 33.3 turns", test::test_shorter_strand);
  test::guarded("a round bar, 38.5 turns", test::test_round_bar);
  test::guarded("a tilted profile starts where it lies", test::test_tilted_profile);
  test::guarded("a spring of rectangular wire, 74 turns", test::test_spring);
  test::guarded("a surface helix of the strand's curves, 38.5 turns", test::test_strand_sheet);
  test::guarded("a surface helix of a line across the axis", test::test_line_across_axis);
  test::guarded("a sweep along a Helix Curve of 120 turns", test::test_sweep_along_helix_curve);
  test::guarded("a square pipe along a Helix Curve of 120 turns", test::test_pipe_along_helix_curve);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("helix many turns: all checks passed\n");
  return 0;
}
