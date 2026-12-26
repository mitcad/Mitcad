// SPDX-License-Identifier: MIT
// Symmetric extrusions up to an object (mitcad#6958, GitHub
// mitcad/Mitcad#1984): side two (ExtrudeSide::mirrored) goes as far behind
// the start as side one goes from it to the object, whichever side of the
// start the object lies on, moved by the object's offset. Up to a parallel
// plane it is the extrusion of a symmetric distance, up to a slanting
// plane, a curved face or a body each line of it is as long both ways. The
// same from a planar body face.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/face_extrude.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/target.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// A rectangle r{c1} of the lines c1 to c4.
Region block_region(double x, double y, double width, double height) {
  Region region = rectangle_region(x, y, width, height);
  region.name = "r{c1}";
  std::vector<Segment>& lines = region.loops[0].segments;
  for (std::size_t i = 0; i < lines.size(); ++i) {
    lines[i].name = "c" + std::to_string(i + 1);
  }
  return region;
}

Region disc(double x, double y, double radius) {
  Region region = circle_region(x, y, radius);
  region.name = "r{c1}";
  region.loops[0].segments[0].name = "c1";
  return region;
}

ShapePtr solid(const std::string& feature, const Region& region, double start, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = {region};
  spec.start = start;
  spec.end = end;
  return extrude(spec);
}

Target plane_at(const gp_Pnt& point, const gp_Dir& normal, double offset = 0.0) {
  Target target;
  target.plane = gp_Pln(point, normal);
  target.offset = offset;
  return target;
}

Target body_of(const ShapePtr& body) {
  Target target;
  target.kind = Target::Kind::Body;
  target.body = body;
  return target;
}

ExtrudeFeatureSpec both_ways(const Region& region, const Target& target) {
  ExtrudeFeatureSpec spec;
  spec.feature = "F9";
  spec.regions = {region};
  spec.side1.target = target;
  spec.side2 = ExtrudeSide{};
  spec.side2->mirrored = true;
  return spec;
}

// The volume, the box along Z and the number of faces.
void check_solid(const Shape& shape, double wanted, double low, double high, int faces, int line) {
  const BoundingBox box = bounding_box(shape);
  const double found = volume(shape);
  const bool right = near(found, wanted) && std::abs(box.min.Z() - low) < 1.0e-4 &&
                     std::abs(box.max.Z() - high) < 1.0e-4 && shape.face_count() == faces;
  if (!right) {
    std::fprintf(stderr, "line %d: volume %.9g (%.9g), z %.9g to %.9g (%.9g to %.9g), %d faces (%d)\n", line, found,
                 wanted, box.min.Z(), box.max.Z(), low, high, shape.face_count(), faces);
  }
  CHECK(right);
}

// Where the face with the name lies along Z (its box's middle); NaN when
// not one face has it.
double cap_z(const Shape& shape, const std::string& name) {
  const std::vector<int> found = shape.find_faces(name);
  if (found.size() != 1) {
    return std::nan("");
  }
  const BoundingBox box = face_bounding_boxes(shape, found).front();
  return (box.min.Z() + box.max.Z()) / 2.0;
}

void test_parallel_planes() {
  const Region region = block_region(0, 0, 60, 40);
  // 25 above the sketch: 25 each way, as a symmetric distance; the start
  // cap at the object.
  const ShapePtr ahead = extrude_feature(both_ways(region, plane_at(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1))));
  check_solid(*ahead, 60 * 40 * 50, -25, 25, 6, __LINE__);
  CHECK_NEAR(cap_z(*ahead, "F9:start(r{c1})"), 25);
  CHECK_NEAR(cap_z(*ahead, "F9:end(r{c1})"), -25);
  // The offset on both sides, longer and shorter.
  check_solid(*extrude_feature(both_ways(region, plane_at(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1), 2))), 60 * 40 * 54, -27,
              27, 6, __LINE__);
  check_solid(*extrude_feature(both_ways(region, plane_at(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1), -5))), 60 * 40 * 40, -20,
              20, 6, __LINE__);
  // The object on the side against the normal, its offset longer than the
  // way to it too.
  const ShapePtr behind = extrude_feature(both_ways(region, plane_at(gp_Pnt(0, 0, -25), gp_Dir(0, 0, 1))));
  check_solid(*behind, 60 * 40 * 50, -25, 25, 6, __LINE__);
  CHECK_NEAR(cap_z(*behind, "F9:start(r{c1})"), -25);
  check_solid(*extrude_feature(both_ways(region, plane_at(gp_Pnt(0, 0, -25), gp_Dir(0, 0, 1), 30))), 60 * 40 * 110,
              -55, 55, 6, __LINE__);
  // Measured from the start: 10 up, or a start object's plane.
  ExtrudeFeatureSpec raised = both_ways(region, plane_at(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1)));
  raised.start_offset = 10;
  check_solid(*extrude_feature(raised), 60 * 40 * 30, -5, 25, 6, __LINE__);
  raised.start_offset = 0;
  raised.start = plane_at(gp_Pnt(0, 0, 20), gp_Dir(0, 0, 1));
  check_solid(*extrude_feature(raised), 60 * 40 * 10, 15, 25, 6, __LINE__);
  // No length left.
  CHECK(throws_with([&] { extrude_feature(both_ways(region, plane_at(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)))); },
                    "where the sweep starts"));
  CHECK(throws_with([&] { extrude_feature(both_ways(region, plane_at(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1), -30))); },
                    "behind the start"));
  CHECK(throws_with([&] { extrude_feature(both_ways(region, plane_at(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)))); },
                    "parallel to the target plane"));
}

void test_tapers() {
  const Region region = block_region(0, 0, 60, 40);
  // As a symmetric distance's taper.
  const double angle = 5.0 * kPi / 180.0;
  ExtrudeFeatureSpec spec = both_ways(region, plane_at(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1)));
  spec.side1.taper = angle;
  spec.side2->taper = angle;
  ExtrudeFeatureSpec distances = spec;
  distances.side1.target.reset();
  distances.side1.distance = 25;
  distances.side2->mirrored = false;
  distances.side2->distance = 25;
  const ShapePtr leaned = extrude_feature(spec);
  const ShapePtr same = extrude_feature(distances);
  check_solid(*leaned, volume(*same), -25, 25, same->face_count(), __LINE__);
  // Up to a slanting plane: twice the one side.
  spec.side1.target = plane_at(gp_Pnt(0, 0, 20), gp_Dir(-0.25, 0, 1));
  ExtrudeFeatureSpec one = spec;
  one.side2.reset();
  const ShapePtr half = extrude_feature(one);
  const BoundingBox box = bounding_box(*half);
  // (Two caps and four walls bent at the start.)
  check_solid(*extrude_feature(spec), 2 * volume(*half), -box.max.Z(), box.max.Z(), 10, __LINE__);
}

void test_slanting_planes() {
  const Region region = block_region(0, 0, 60, 40);
  // z = 20 + x/4: 20 to 35 long at the ends, both ways; the walls whole.
  const Target slope = plane_at(gp_Pnt(0, 0, 20), gp_Dir(-0.25, 0, 1));
  const ShapePtr both = extrude_feature(both_ways(region, slope));
  check_solid(*both, 2 * 60 * 40 * 27.5, -35, 35, 6, __LINE__);
  CHECK_NEAR(cap_z(*both, "F9:start(r{c1})"), 27.5);
  CHECK_NEAR(cap_z(*both, "F9:end(r{c1})"), -27.5);
  // From a slanting start z = x/4 up to z = 40: 40 - x/4 each way.
  ExtrudeFeatureSpec from = both_ways(region, plane_at(gp_Pnt(0, 0, 40), gp_Dir(0, 0, 1)));
  from.start = plane_at(gp_Pnt(0, 0, 0), gp_Dir(-0.25, 0, 1));
  check_solid(*extrude_feature(from), 2 * 60 * 40 * 32.5, -40, 40, 6, __LINE__);
  // And up to a plane parallel to that start, 10 above it along Z, or 10
  // below it.
  for (const double z : {10.0, -10.0}) {
    from.side1.target = plane_at(gp_Pnt(0, 0, z), gp_Dir(-0.25, 0, 1));
    check_solid(*extrude_feature(from), 60 * 40 * 20, -10, 25, 6, __LINE__);
  }
}

void test_curved_faces_and_bodies() {
  // A 4 x 4 bar from x = -30 along x to a cylinder of radius 10 about Z
  // (on the side away from its seam): its other end the cylinder's mirror
  // image.
  const ShapePtr pillar = solid("F6", disc(0, 0, 10), 0, 20);
  Target wall;
  wall.kind = Target::Kind::Face;
  wall.body = pillar;
  wall.face = "F6:side(c1)";
  ExtrudeFeatureSpec bar = both_ways(block_region(-2, 8, 4, 4), wall);
  bar.frame.origin = gp_Pnt(-30, 0, 0);
  bar.frame.x_axis = gp_Dir(0, 1, 0);
  bar.frame.y_axis = gp_Dir(0, 0, 1);
  const double chord = 2 * std::sqrt(96.0) + 100 * std::asin(0.2);
  for (const double way : {1.0, -1.0}) {
    bar.direction = gp_Dir(way, 0, 0);
    const ShapePtr both = extrude_feature(bar);
    check_solid(*both, 2 * 4 * (4 * 30 - chord), 8, 12, 6, __LINE__);
    const BoundingBox box = bounding_box(*both);
    CHECK(std::abs(box.max.X() + std::sqrt(96.0)) < 1.0e-4);
    CHECK(std::abs(box.min.X() + (60 - std::sqrt(96.0))) < 1.0e-4);
    CHECK(both->find_faces("F9:start(r{c1})").size() == 1);
    CHECK(both->find_faces("F9:end(r{c1})").size() == 1);
  }

  // A stepped body under the profile, its tops at z = 20 (x to 30) and 30:
  // each part of the profile at z = 50 as long up as down to its own top.
  const ShapePtr low = solid("F2", block_region(0, 0, 60, 40), 0, 20);
  const ShapePtr step = solid("F3", block_region(30, 0, 30, 40), 20, 30);
  const ShapePtr stepped = boolean(BooleanOp::Join, {low.get()}, *step).pieces.at(0).shape;
  ExtrudeFeatureSpec over = both_ways(block_region(20, 10, 20, 20), body_of(stepped));
  over.frame.origin = gp_Pnt(0, 0, 50);
  const ShapePtr parts = extrude_feature(over);
  // (Four walls, two caps at each end and the wall between them there.)
  check_solid(*parts, 2 * (10 * 20 * 30 + 10 * 20 * 20), 20, 80, 10, __LINE__);

  // Along a direction of its own, at 45 degrees to the sketch: the profile
  // moves 20 one way up to the body at z = 20 and 20 the other way below.
  const ShapePtr lid = solid("F4", block_region(-50, -50, 200, 200), 20, 30);
  ExtrudeFeatureSpec slanted = both_ways(block_region(0, 0, 10, 10), body_of(lid));
  slanted.direction = gp_Dir(1, 0, 1);
  const ShapePtr leaning = extrude_feature(slanted);
  check_solid(*leaning, 10 * 10 * 40, -20, 20, 6, __LINE__);
  const BoundingBox box = bounding_box(*leaning);
  CHECK(std::abs(box.min.X() + 20) < 1.0e-4 && std::abs(box.max.X() - 30) < 1.0e-4);
  // A round one the same way.
  slanted.regions = {disc(0, 0, 5)};
  CHECK_NEAR_TOL(volume(*extrude_feature(slanted)), kPi * 25 * 40, 1.0e-5);
}

void test_faces() {
  // The top (z = 20) of a block.
  const ShapePtr block = solid("F2", block_region(0, 0, 60, 40), 0, 20);
  FaceExtrudeSpec spec;
  spec.feature = "F9";
  spec.face = "F2:end(r{c1})";
  spec.key = spec.face;
  spec.mirrored = true;
  // Up to z = 35, and to z = 5 on the other side of the face: 15 each way.
  for (const double z : {35.0, 5.0}) {
    spec.target1 = plane_at(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1));
    const ShapePtr both = extrude_face(*block, spec);
    check_solid(*both, 60 * 40 * 30, 5, 35, 6, __LINE__);
    CHECK_NEAR(cap_z(*both, "F9:start(F2:end(r{c1}))"), z);
  }
  // A slanting plane z = 40 + x/4, and the first face of a body above.
  spec.target1 = plane_at(gp_Pnt(0, 0, 40), gp_Dir(-0.25, 0, 1));
  check_solid(*extrude_face(*block, spec), 2 * 60 * 40 * 27.5, -15, 55, 6, __LINE__);
  spec.target1 = body_of(solid("F4", block_region(-10, -10, 80, 60), 45, 50));
  check_solid(*extrude_face(*block, spec), 60 * 40 * 50, -5, 45, 6, __LINE__);
}

void test_refusals() {
  const ShapePtr pillar = solid("F6", disc(0, 0, 10), 0, 20);
  ExtrudeFeatureSpec spec = both_ways(block_region(-2, -2, 4, 4), plane_at(gp_Pnt(0, 0, 25), gp_Dir(0, 0, 1)));
  Target wall;
  wall.kind = Target::Kind::Face;
  wall.body = pillar;
  wall.face = "F6:side(c1)";
  spec.start = wall;
  CHECK(throws_with([&] { extrude_feature(spec); }, "cannot start from a curved face"));
  spec.start.reset();
  spec.side1.target.reset();
  spec.side1.distance = 5;
  CHECK(throws_with([&] { extrude_feature(spec); }, "only a side up to an object"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(extrude_symmetric_to_object) {
  test::guarded("test_parallel_planes", test::test_parallel_planes);
  test::guarded("test_tapers", test::test_tapers);
  test::guarded("test_slanting_planes", test::test_slanting_planes);
  test::guarded("test_curved_faces_and_bodies", test::test_curved_faces_and_bodies);
  test::guarded("test_faces", test::test_faces);
  test::guarded("test_refusals", test::test_refusals);
  if (test::failures == 0) {
    std::puts("test_extrude_symmetric_to_object: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
