// SPDX-License-Identifier: MIT
// Sweeps and pipes whose profile reaches exactly to the axis of a circular
// bend of their path (mitcad#6957). An edge of the profile on the axis stays
// put while the rest turns, a side of zero radius, and the sweep in one piece
// failed with "the profile could not be swept along the path". The profile is
// turned about the arc's axis instead, as Revolve turns one that touches its
// axis:
//
// - A disc of radius 16.85 cut by a chord 15.762 from its center (the
//   reported tube's end), the chord on the axis of an arc of 66.7922 degrees
//   that starts at the disc's farthest point; a rectangle with an edge on the
//   axis; a triangle with a corner on it: each one sound solid with the
//   volume, area, center and faces of Revolve's of the same profile about
//   the axis, its start and end named one face each (they share an edge on
//   the axis), and it does not say that it passes through itself.
// - The rectangle's edge 5e-7 mm short of the axis and 5e-7 mm past it: the
//   same solid, without a sliver beyond the axis.
// - Pipes of size 10 (round, square, hollow) along a leg, a quarter arc of
//   radius 5 and a leg: the legs' volume and the section's turned about the
//   axis, by Pappus. The square one along the arc alone, its two ends named
//   one face each.
// - The refusal: how far a profile reaches in a bend is measured exactly, and
//   the refusal gives the reach and the bend's radius with the bend as its
//   place. A sweep of the reported profile that grows five times along the
//   arc and turns by 1 degree (as its design was saved) reaches far past the
//   center: it was given as a body turned inside out of -323190 mm3
//   (mitcad#7054), and is one sound solid or refused in those words.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "../src/bend_reach.hpp"
#include "../src/spine.hpp"
#include "check.hpp"
#include "mitcad/geometry/path_sweep.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/revolve.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// The reported arc's angle, and the reported tube's end: its radius and how
// far the chord lies from its center.
constexpr double kAngle = 66.7922 * kPi / 180.0;
constexpr double kDisc = 16.85;
constexpr double kChord = 15.762;

// The profiles' plane holds the axis (Z) and the path's start: x along the
// axis, y the distance from it.
Frame across_axis() {
  Frame frame;
  frame.origin = gp_Pnt(0, 0, 0);
  frame.x_axis = gp_Dir(0, 0, 1);
  frame.y_axis = gp_Dir(1, 0, 0);
  return frame;
}

// An arc about Z in the XY plane from the X axis on, counter-clockwise.
ModelCurve arc(double radius, double angle) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Conic;
  curve.center = gp_Pnt(0, 0, 0);
  curve.normal = gp_Dir(0, 0, 1);
  curve.x_axis = gp_Dir(1, 0, 0);
  curve.major = curve.minor = radius;
  curve.first = 0.0;
  curve.last = angle;
  curve.closed = angle >= 2 * kPi - 1e-12;
  return curve;
}

ModelCurve leg(const gp_Pnt& a, const gp_Pnt& b) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Line;
  curve.start = a;
  curve.end = b;
  return curve;
}

Region named(Region region) {
  region.name = "r1";
  int next = 1;
  for (Loop& loop : region.loops) {
    for (Segment& segment : loop.segments) {
      segment.name = "c" + std::to_string(next++);
    }
  }
  return region;
}

// A polygon of the points; its side i, from point i on, is c<i + 1>.
Region polygon(const std::vector<gp_Pnt2d>& points) {
  Region region;
  region.loops.emplace_back();
  for (std::size_t i = 0; i < points.size(); ++i) {
    Segment side;
    side.kind = SegmentKind::Line;
    side.start = points[i];
    side.end = points[(i + 1) % points.size()];
    region.loops.front().segments.push_back(side);
  }
  return named(region);
}

// A rectangle 10 wide along the axis, from `near_side` to 30 away from it;
// c1 is its edge at the axis.
Region block(double near_side) {
  return polygon({gp_Pnt2d(-5, near_side), gp_Pnt2d(5, near_side), gp_Pnt2d(5, 30), gp_Pnt2d(-5, 30)});
}

// The reported profile: the disc's part away from the axis (c1) and the
// chord on the axis (c2).
Region cut_disc() {
  const double half = std::sqrt(kDisc * kDisc - kChord * kChord);
  Region region;
  region.loops.emplace_back();
  Segment rim;
  rim.kind = SegmentKind::Arc;
  rim.center = gp_Pnt2d(0, kChord);
  rim.radius = kDisc;
  rim.start_angle = std::atan2(-kChord, half);
  rim.end_angle = std::atan2(-kChord, -half) + 2 * kPi;
  Segment chord;
  chord.kind = SegmentKind::Line;
  chord.start = gp_Pnt2d(-half, 0);
  chord.end = gp_Pnt2d(half, 0);
  region.loops.front().segments = {rim, chord};
  return named(region);
}

// A circle of radius 5 that touches the axis with its side, starting 0.3
// radians round (so that no evenly spaced point of it lies on the axis),
// with a hole of radius `hole` when it is not 0.
Region touching_circle(double hole) {
  Region region;
  for (const double radius : {5.0, hole}) {
    if (radius <= 0.0) {
      continue;
    }
    Segment circle;
    circle.kind = SegmentKind::Circle;
    circle.center = gp_Pnt2d(0, 5);
    circle.radius = radius;
    circle.rotation = 0.3;
    Loop loop;
    loop.segments = {circle};
    region.loops.push_back(loop);
  }
  return named(region);
}

SweepSpec sweep_spec(const Region& region, double radius, double angle) {
  SweepSpec spec;
  spec.feature = "F3";
  spec.frame = across_axis();
  spec.regions = {region};
  spec.path = {{"c9", arc(radius, angle)}};
  return spec;
}

ShapePtr revolved(const Region& region, double angle) {
  RevolveSpec spec;
  spec.feature = "F3";
  spec.frame = across_axis();
  spec.regions = {region};
  spec.axis = gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1));
  spec.angle1 = angle;
  return revolve(spec);
}

GProp_GProps volume_props(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props;
}

double area_of(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.occt(), props);
  return props.Mass();
}

gp_Pnt face_center(const Shape& shape, int face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(shape.face(face), props);
  return props.CentreOfMass();
}

int solids_of(const Shape& shape) {
  int solids = 0;
  for (TopExp_Explorer s(shape.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    ++solids;
  }
  return solids;
}

bool says_pieces(const Shape& shape) {
  for (const std::string& info : shape.infos()) {
    if (info.find("built in pieces") != std::string::npos) {
      return true;
    }
  }
  return false;
}

// One valid solid of `expected` mm3.
void check_sound(const ShapePtr& shape, double expected, const char* what) {
  const double volume = volume_props(*shape).Mass();
  const bool valid = BRepCheck_Analyzer(shape->occt()).IsValid();
  std::printf("%s: %d solid(s), %d faces, valid %d, %.9f mm3, expected %.9f\n", what, solids_of(*shape),
              shape->face_count(), valid ? 1 : 0, volume, expected);
  CHECK(solids_of(*shape) == 1);
  CHECK(valid);
  CHECK_NEAR_TOL(volume, expected, 1e-6);
}

// The sweep along the arc is Revolve's solid of the same profile.
void check_as_revolved(const Region& region, double radius, const char* what) {
  const ShapePtr swept = sweep(sweep_spec(region, radius, kAngle));
  const ShapePtr turned = revolved(region, kAngle);
  const GProp_GProps expected = volume_props(*turned);
  check_sound(swept, expected.Mass(), what);
  CHECK_NEAR_TOL(area_of(*swept), area_of(*turned), 1e-6);
  const double off = volume_props(*swept).CentreOfMass().Distance(expected.CentreOfMass());
  std::printf("  centers %.3g mm apart\n", off);
  CHECK(off < 1e-5);
  CHECK(!says_pieces(*swept));
  // Each cap has its own name, also where both share an edge on the axis: one
  // face each, where Revolve's of that name lies.
  for (const char* cap : {"F3:start(r1)", "F3:end(r1)"}) {
    const std::vector<int> own = swept->find_faces(cap);
    const std::vector<int> theirs = turned->find_faces(cap);
    std::printf("  %s: %zu face(s), Revolve's %zu\n", cap, own.size(), theirs.size());
    CHECK(own.size() == 1 && theirs.size() == 1);
    if (own.size() == 1 && theirs.size() == 1) {
      CHECK(face_center(*swept, own.front()).Distance(face_center(*turned, theirs.front())) < 1e-6);
    }
  }
}

void test_as_revolve() {
  check_as_revolved(cut_disc(), kChord + kDisc, "disc cut on the axis");
  check_as_revolved(block(0.0), 30, "edge on the axis");
  check_as_revolved(polygon({gp_Pnt2d(0, 0), gp_Pnt2d(6, 30), gp_Pnt2d(-6, 30)}), 30, "corner on the axis");
}

void test_within_tolerance() {
  for (const double near_side : {5e-7, -5e-7}) {
    const ShapePtr swept = sweep(sweep_spec(block(near_side), 30, kAngle));
    check_sound(swept, 10.0 * 30 * 30 / 2 * kAngle, near_side > 0 ? "edge just short of the axis" : "edge just past it");
    CHECK(swept->face_count() == 5);
    CHECK(!says_pieces(*swept));
  }
}

void test_pipes() {
  // A leg of 40, a quarter arc of radius 5 to the left and a leg of 40.
  ModelCurve bend = arc(5, kPi / 2);
  bend.center = gp_Pnt(0, 5, 0);
  bend.first = -kPi / 2;
  bend.last = 0.0;
  const Path path{{"c1", leg(gp_Pnt(-40, 0, 0), gp_Pnt(0, 0, 0))},
                  {"c2", bend},
                  {"c3", leg(gp_Pnt(5, 5, 0), gp_Pnt(5, 45, 0))}};
  const double way = 80 + kPi / 2 * 5;
  struct Case {
    PipeSection section;
    double thickness;
    double area;
    const char* what;
  };
  for (const Case& c : {Case{PipeSection::Circular, 0.0, 25 * kPi, "round pipe"},
                        Case{PipeSection::Square, 0.0, 100, "square pipe"},
                        Case{PipeSection::Circular, 1.0, 9 * kPi, "hollow round pipe"}}) {
    PipeSpec spec;
    spec.feature = "F2";
    spec.path = path;
    spec.section = c.section;
    spec.size = 10;
    spec.thickness = c.thickness;
    const ShapePtr built = pipe(spec);
    check_sound(built, c.area * way, c.what);
    CHECK(!says_pieces(*built));
    CHECK(!built->find_faces("F2:start").empty() && !built->find_faces("F2:end").empty());
  }
  // The arc alone: the square's side on the axis bounds both ends, each with
  // its own name.
  PipeSpec alone;
  alone.feature = "F2";
  alone.path = {{"c1", arc(5, kAngle)}};
  alone.section = PipeSection::Square;
  alone.size = 10;
  const ShapePtr built = pipe(alone);
  check_sound(built, 100 * 5 * kAngle, "square pipe along the arc alone");
  CHECK(built->find_faces("F2:start").size() == 1);
  CHECK(built->find_faces("F2:end").size() == 1);
}

void test_reach_and_refusal() {
  const detail::Spine spine(detail::path_wire({{"c9", arc(5, kAngle)}}));
  const ProfileFace face = make_profile(across_axis(), touching_circle(0.0));
  detail::NamedWire loop;
  for (TopExp_Explorer w(face.face, TopAbs_WIRE); w.More(); w.Next()) {
    loop.wire = TopoDS::Wire(w.Current());
  }
  std::vector<detail::SectionInBend> sections;
  detail::add_section(sections, spine, 0.0, {loop});
  CHECK(sections.size() == 1);
  const std::optional<detail::BendReach> bend = detail::reached_bend(sections);
  CHECK(bend.has_value());
  if (!bend) {
    return;
  }
  // (The circle's side toward the axis, between its evenly spaced points.)
  std::printf("reach %.12f mm of radius %.12f mm\n", bend->reach, bend->radius);
  CHECK(std::abs(bend->radius - 5.0) < 1e-9);
  CHECK(std::abs(bend->reach - bend->radius) < 1e-9);
  // A bend half a millimeter wider is not reached.
  std::vector<detail::SectionInBend> wider = sections;
  wider.front().radius = 5.5;
  CHECK(!detail::reached_bend(wider).has_value());

  const std::string text = detail::bend_refusal("the sweep", "the profile", *bend, "it failed");
  std::printf("%s\n", text.c_str());
  CHECK(text.find("the sweep could not be built: the profile reaches 5\xC2\xA0mm towards the center of a bend of the "
                  "path with radius 5\xC2\xA0mm\n[placed: ") == 0);
  CHECK(text.find("\"places\":[{\"kind\":\"point\"") != std::string::npos);
}

void test_growing_profile() {
  // The settings the design was saved with: a turn of 1 degree and five
  // times the size at the end, where the profile reaches far past the axis:
  // more of it runs back past the center than on before it, the solid is
  // turned inside out (-323190 mm3) and is refused, not kept with a note
  // (mitcad#7054).
  SweepSpec spec = sweep_spec(cut_disc(), kChord + kDisc, kAngle);
  spec.twist = kPi / 180;
  spec.scale = 5;
  try {
    const ShapePtr built = sweep(spec);
    std::printf("growing profile: built, %.6f mm3\n", volume_props(*built).Mass());
    CHECK(false);
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    std::printf("growing profile: %s\n", text.c_str());
    // (Five times the chord's end 5.957 mm across and 32.612 mm in, turned.)
    CHECK(text.find("the sweep could not be built: the profile reaches 163.5") == 0);
    CHECK(text.find(" towards the center of a bend of the path with radius 32.61\xC2\xA0mm") != std::string::npos);
    CHECK(text.find("\"places\":[{\"kind\":\"point\"") != std::string::npos);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(sweep_profile_on_bend_axis) {
  test::guarded("as Revolve", test::test_as_revolve);
  test::guarded("within the tolerance", test::test_within_tolerance);
  test::guarded("pipes", test::test_pipes);
  test::guarded("reach and refusal", test::test_reach_and_refusal);
  test::guarded("growing profile", test::test_growing_profile);
  if (test::failures == 0) {
    std::puts("test_sweep_profile_on_bend_axis: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
