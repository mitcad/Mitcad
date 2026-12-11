// SPDX-License-Identifier: MIT
// Profile offsets (mitcad#3211): sketch regions offset in their plane for a
// solid Extrude or Revolve. A 20 x 10 plate with a 2 mm hole offset
// outward and inward (the area grows and the hole shrinks, or the other
// way), the hole an outward offset closes left out, a circle staying a
// circle, the segments named after their sources, on a tilted frame too;
// and the offsets that cannot be made said in words: an inward one that
// leaves nothing, one that splits a plate into two, one that grows a hole
// into the outline (mitcad#4079), a distance that is no number.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <limits>
#include <set>
#include <string>
#include <utility>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <Bnd_Box.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/face_extrude.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/profile_offset.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

Segment line(const std::string& name, double x0, double y0, double x1, double y1) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Line;
  s.start = gp_Pnt2d(x0, y0);
  s.end = gp_Pnt2d(x1, y1);
  return s;
}

Segment circle(const std::string& name, double cx, double cy, double radius) {
  Segment s;
  s.name = name;
  s.kind = SegmentKind::Circle;
  s.center = gp_Pnt2d(cx, cy);
  s.radius = radius;
  return s;
}

// A closed polygon of lines named l0, l1, ...
Loop polygon(const std::vector<gp_Pnt2d>& corners) {
  Loop loop;
  for (std::size_t i = 0; i < corners.size(); ++i) {
    const gp_Pnt2d& a = corners[i];
    const gp_Pnt2d& b = corners[(i + 1) % corners.size()];
    loop.segments.push_back(line("l" + std::to_string(i), a.X(), a.Y(), b.X(), b.Y()));
  }
  return loop;
}

// The 20 x 10 plate with a hole of radius 2 in its middle.
Region plate() {
  Region region;
  region.name = "plate";
  region.loops.push_back(polygon({{0, 0}, {20, 0}, {20, 10}, {0, 10}}));
  region.loops.push_back(Loop{{circle("hole", 10, 5, 2)}});
  return region;
}

double area_of(const std::vector<Region>& regions, const Frame& frame = Frame()) {
  return mass_properties(*profile_shape(frame, regions)).area;
}

bool names_all_from(const Region& region, const std::vector<std::string>& sources) {
  for (const Loop& loop : region.loops) {
    for (const Segment& segment : loop.segments) {
      bool found = false;
      for (const std::string& source : sources) {
        found = found || segment.name == source;
      }
      if (!found) {
        return false;
      }
    }
  }
  return true;
}

void test_outward_grows_the_plate_and_shrinks_its_hole() {
  const std::vector<Region> out = offset_regions(Frame(), {plate()}, 1.0);
  CHECK(out.size() == 1);
  CHECK(out.front().name == "plate");
  CHECK(out.front().loops.size() == 2);
  CHECK_NEAR(area_of(out), 22.0 * 12.0 - kPi * 1.0);
  CHECK(names_all_from(out.front(), {"l0", "l1", "l2", "l3", "hole"}));
  // The outline is four lines again (sharp corners), the hole a circle.
  CHECK(out.front().loops[0].segments.size() == 4);
  CHECK(out.front().loops[1].segments.size() == 1);
  CHECK(out.front().loops[1].segments[0].kind == SegmentKind::Circle);
  CHECK_NEAR(out.front().loops[1].segments[0].radius, 1.0);
}

void test_inward_shrinks_the_plate_and_grows_its_hole() {
  const std::vector<Region> in = offset_regions(Frame(), {plate()}, -1.0);
  CHECK(in.size() == 1);
  CHECK(in.front().loops.size() == 2);
  CHECK_NEAR(area_of(in), 18.0 * 8.0 - kPi * 9.0);
  CHECK(names_all_from(in.front(), {"l0", "l1", "l2", "l3", "hole"}));
}

void test_outward_offset_closes_the_hole() {
  const std::vector<Region> out = offset_regions(Frame(), {plate()}, 3.0);
  CHECK(out.front().loops.size() == 1);
  CHECK_NEAR(area_of(out), 26.0 * 16.0);
}

void test_zero_keeps_the_regions() {
  const std::vector<Region> same = offset_regions(Frame(), {plate()}, 0.0);
  CHECK(same.size() == 1);
  CHECK_NEAR(area_of(same), 200.0 - kPi * 4.0);
}

void test_offset_on_a_tilted_frame() {
  Frame frame;
  frame.origin = gp_Pnt(5, -3, 7);
  frame.x_axis = gp_Dir(0, 1, 0);
  frame.y_axis = gp_Dir(0, 0, 1);
  const std::vector<Region> out = offset_regions(frame, {plate()}, 0.5);
  CHECK_NEAR(area_of(out, frame), 21.0 * 11.0 - kPi * 1.5 * 1.5);
  // In sketch coordinates: the outline from -0.5 to 20.5 along x.
  double low = 1e9;
  double high = -1e9;
  for (const Segment& s : out.front().loops[0].segments) {
    low = std::min({low, s.start.X(), s.end.X()});
    high = std::max({high, s.start.X(), s.end.X()});
  }
  CHECK_NEAR(low, -0.5);
  CHECK_NEAR(high, 20.5);
}

void test_inward_offset_that_leaves_nothing_is_refused() {
  CHECK(throws_with([] { offset_regions(Frame(), {plate()}, -6.0); }, "nothing of it would be left"));
}

void test_inward_offset_that_splits_a_profile_is_refused() {
  // Two 10 x 10 squares joined by a neck 2 wide: 1.5 inward takes the neck.
  Region dumbbell;
  dumbbell.name = "dumbbell";
  dumbbell.loops.push_back(polygon({{0, 0},
                                    {10, 0},
                                    {10, 4},
                                    {20, 4},
                                    {20, 0},
                                    {30, 0},
                                    {30, 10},
                                    {20, 10},
                                    {20, 6},
                                    {10, 6},
                                    {10, 10},
                                    {0, 10}}));
  CHECK(throws_with([&] { offset_regions(Frame(), {dumbbell}, -1.5); }, "splits a profile"));
  // 0.5 inward keeps it whole.
  const std::vector<Region> in = offset_regions(Frame(), {dumbbell}, -0.5);
  CHECK_NEAR(area_of(in), 2.0 * 9.0 * 9.0 + 11.0 * 1.0);
}

void test_distance_that_is_no_number_is_refused() {
  CHECK(throws_with(
      [] { offset_regions(Frame(), {plate()}, std::numeric_limits<double>::quiet_NaN()); }, "not a number"));
}

// mitcad#4079: a 40 x 30 plate with a round hole of 10 mm diameter whose
// edge is 5 mm from the plate's left side (the other sides 10 mm and more
// away).
Region holed_plate() {
  Region region;
  region.name = "holed";
  region.loops.push_back(polygon({{0, 0}, {40, 0}, {40, 30}, {0, 30}}));
  region.loops.push_back(Loop{{circle("hole", 10, 15, 5)}});
  return region;
}

const char* const kHoleReachesProfile =
    "the inward profile offset makes a hole reach the profile's outline from 2.5 mm on, which would open up or "
    "split the profile: use a smaller offset";

// Inward the hole grows and the left side closes in on it: 2 mm still
// builds (the plate 36 x 26, the hole 14 across); from 2.5 mm the hole
// would reach the outline, refused in words with the size where it starts.
// An offset that leaves nothing of the outline itself is still said so.
void test_inward_offset_that_grows_a_hole_into_the_outline_is_refused() {
  const std::vector<Region> in = offset_regions(Frame(), {holed_plate()}, -2.0);
  CHECK(in.size() == 1);
  CHECK(in.front().loops.size() == 2);
  CHECK_NEAR(area_of(in), 36.0 * 26.0 - kPi * 49.0);
  CHECK(names_all_from(in.front(), {"l0", "l1", "l2", "l3", "hole"}));
  for (const double size : {2.5, 3.0, 4.0, 8.0}) {
    CHECK(throws_with([&] { offset_regions(Frame(), {holed_plate()}, -size); }, kHoleReachesProfile));
  }
  CHECK(throws_with([] { offset_regions(Frame(), {holed_plate()}, -16.0); }, "nothing of it would be left"));
}

// mitcad#3903: a planar body face's profile offset, made by extrude_face
// before the face is swept. The helpers below are this file's own: the
// bundle does not link the whole suite's helpers of test_main.cpp.

// Segment key i of a rectangle whose lines are c<first>..c<first + 3>, as
// the Rust sketch names it: the line, then the lines before and after it.
std::string rectangle_key(int first, int i) {
  const auto curve = [first](int k) { return "c" + std::to_string(first + (k + 4) % 4); };
  return curve(i) + "[" + curve(i - 1) + "," + curve(i + 1) + "]";
}

std::string rectangle_name(int first) {
  std::string name = "r{";
  for (int i = 0; i < 4; ++i) {
    name += (i == 0 ? "" : ",") + rectangle_key(first, i);
  }
  return name + "}";
}

// A rectangle with lines c<first>..c<first + 3> counter-clockwise from (x, y).
Region named_rectangle(int first, double x, double y, double width, double height) {
  Region region = rectangle_region(x, y, width, height);
  region.name = rectangle_name(first);
  for (int i = 0; i < 4; ++i) {
    region.loops[0].segments[static_cast<std::size_t>(i)].name = rectangle_key(first, i);
  }
  return region;
}

// A circle c<curve>.
Region named_disc(int curve, double cx, double cy, double radius) {
  Region region = circle_region(cx, cy, radius);
  region.loops[0].segments[0].name = "c" + std::to_string(curve);
  region.name = "r{c" + std::to_string(curve) + "}";
  return region;
}

// The regions on the XY plane extruded along +Z from z = start to z = end.
ShapePtr extruded(const std::string& feature, std::vector<Region> regions, double start, double end) {
  ExtrudeSpec spec;
  spec.feature = feature;
  spec.regions = std::move(regions);
  spec.start = start;
  spec.end = end;
  return mitcad::geometry::extrude(spec);
}

std::string rectangle_side(const std::string& feature, int first, int i) {
  return face_name(feature, "side", rectangle_key(first, i));
}

std::string rectangle_top(const std::string& feature, int first) {
  return face_name(feature, "end", rectangle_name(first));
}

// Number of faces that carry exactly this name.
int count_named(const Shape& shape, const std::string& name) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const NameList& names = shape.face_names(i);
    count += std::find(names.begin(), names.end(), name) != names.end() ? 1 : 0;
  }
  return count;
}

// Every edge between two named faces has a name, no two edges share one,
// and each name finds its own edge.
bool edges_named_once(const Shape& shape) {
  std::set<std::string> names;
  for (int i = 0; i < shape.edge_count(); ++i) {
    const auto faces = shape.edge_faces(i);
    const bool named_faces = faces[0] >= 0 && faces[1] >= 0 && !shape.face_names(faces[0]).empty() &&
                             !shape.face_names(faces[1]).empty();
    const std::string name = shape.edge_name(i);
    if (named_faces && name.empty()) {
      std::fprintf(stderr, "edge %d between named faces has no name\n", i);
      return false;
    }
    if (!name.empty() && !names.insert(name).second) {
      std::fprintf(stderr, "edge name used twice: %s\n", name.c_str());
      return false;
    }
    if (!name.empty() && shape.find_edges(name) != std::vector<int>{i}) {
      std::fprintf(stderr, "edge name does not find its edge: %s\n", name.c_str());
      return false;
    }
  }
  return true;
}

FaceExtrudeSpec face_spec(const std::string& face, double distance, double offset) {
  FaceExtrudeSpec spec;
  spec.feature = "F3";
  spec.face = face;
  spec.key = face;
  spec.distance1 = distance;
  spec.profile_offset = offset;
  return spec;
}

// The box of the shape, exact to its geometry.
void bounds(const TopoDS_Shape& shape, double& x0, double& y0, double& z0, double& x1, double& y1, double& z1) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(shape, box, false, false);
  box.Get(x0, y0, z0, x1, y1, z1);
}

// A 40 x 30 x 20 block's top swept 5 into the block 3 mm inward: a tool 34 x
// 24 x 5 that leaves a rim of 3 all around; its sides named after the top's
// edges, its caps after the top; the cut a recess of that size.
void test_face_inward_cuts_a_recess_with_a_uniform_rim() {
  const ShapePtr block = extruded("F2", {named_rectangle(1, 0, 0, 40, 30)}, 0, 20);
  const std::string top = rectangle_top("F2", 1);
  FaceExtrudeSpec spec = face_spec(top, 5.0, -3.0);
  spec.reversed = true;
  const ShapePtr tool = extrude_face(*block, spec);
  CHECK(BRepCheck_Analyzer(tool->occt()).IsValid());
  CHECK_NEAR(mass_properties(*tool).volume, 34.0 * 24.0 * 5.0);
  double x0, y0, z0, x1, y1, z1;
  bounds(tool->occt(), x0, y0, z0, x1, y1, z1);
  CHECK_NEAR_TOL(x0, 3.0, 1e-7);
  CHECK_NEAR_TOL(x1, 37.0, 1e-7);
  CHECK_NEAR_TOL(y0, 3.0, 1e-7);
  CHECK_NEAR_TOL(y1, 27.0, 1e-7);
  CHECK_NEAR_TOL(z0, 15.0, 1e-7);
  CHECK_NEAR_TOL(z1, 20.0, 1e-7);
  CHECK(tool->face_count() == 6);
  CHECK(count_named(*tool, face_name("F3", "start", top)) == 1);
  CHECK(count_named(*tool, face_name("F3", "end", top)) == 1);
  for (int i = 0; i < 4; ++i) {
    CHECK(count_named(*tool, face_name("F3", "side", make_edge_name(top, rectangle_side("F2", 1, i)))) == 1);
  }
  CHECK(edges_named_once(*tool));
  const BooleanResult cut = boolean(BooleanOp::Cut, {block.get()}, *tool);
  CHECK(cut.pieces.size() == 1);
  CHECK_NEAR(mass_properties(*cut.pieces.at(0).shape).volume, 40.0 * 30.0 * 20.0 - 34.0 * 24.0 * 5.0);
  // The block is left as it was.
  CHECK_NEAR(mass_properties(*block).volume, 40.0 * 30.0 * 20.0);
  // Zero is the face as it is.
  CHECK_NEAR(mass_properties(*extrude_face(*block, face_spec(top, 5.0, 0.0))).volume, 40.0 * 30.0 * 5.0);
}

// A disc's top (radius 10) swept 15 out of it, 2 mm outward and inward:
// shafts of radius 12 and 8, their side named after the disc's side.
void test_face_of_a_disc_makes_a_shaft_outward_and_inward() {
  const ShapePtr disc = extruded("F2", {named_disc(1, 0, 0, 10)}, 0, 10);
  const std::string top = face_name("F2", "end", "r{c1}");
  const std::string wall = face_name("F3", "side", make_edge_name(top, face_name("F2", "side", "c1")));
  for (const double offset : {2.0, -2.0}) {
    const ShapePtr shaft = extrude_face(*disc, face_spec(top, 15.0, offset));
    const double radius = 10.0 + offset;
    CHECK(BRepCheck_Analyzer(shaft->occt()).IsValid());
    CHECK_NEAR(mass_properties(*shaft).volume, kPi * radius * radius * 15.0);
    double x0, y0, z0, x1, y1, z1;
    bounds(shaft->occt(), x0, y0, z0, x1, y1, z1);
    CHECK_NEAR_TOL(x0, -radius, 1e-7);
    CHECK_NEAR_TOL(x1, radius, 1e-7);
    CHECK_NEAR_TOL(z0, 10.0, 1e-7);
    CHECK_NEAR_TOL(z1, 25.0, 1e-7);
    CHECK(count_named(*shaft, wall) == 1);
    const BooleanResult joined = boolean(BooleanOp::Join, {disc.get()}, *shaft);
    CHECK(joined.pieces.size() == 1);
    CHECK_NEAR(mass_properties(*joined.pieces.at(0).shape).volume,
               kPi * 100.0 * 10.0 + kPi * radius * radius * 15.0);
  }
}

// The 20 x 10 plate with its hole of radius 2, extruded, its top offset as
// its sketch region is: outward 1 the hole shrinks to radius 1, inward 1
// it grows to 3, outward 3 it closes and its side goes.
void test_face_with_a_hole_follows_the_sketch_profile() {
  const ShapePtr body = extruded("F2", {plate()}, 0, 5);
  const std::string top = face_name("F2", "end", "plate");
  const std::string hole = face_name("F3", "side", make_edge_name(top, face_name("F2", "side", "hole")));
  const ShapePtr out = extrude_face(*body, face_spec(top, 4.0, 1.0));
  CHECK(BRepCheck_Analyzer(out->occt()).IsValid());
  CHECK_NEAR(mass_properties(*out).volume, (22.0 * 12.0 - kPi * 1.0) * 4.0);
  CHECK(out->face_count() == 7);
  CHECK(count_named(*out, hole) == 1);
  const ShapePtr in = extrude_face(*body, face_spec(top, 4.0, -1.0));
  CHECK_NEAR(mass_properties(*in).volume, (18.0 * 8.0 - kPi * 9.0) * 4.0);
  CHECK(count_named(*in, hole) == 1);
  const ShapePtr closed = extrude_face(*body, face_spec(top, 4.0, 3.0));
  CHECK_NEAR(mass_properties(*closed).volume, 26.0 * 16.0 * 4.0);
  CHECK(closed->face_count() == 6);
  CHECK(count_named(*closed, hole) == 0);
}

// The offset face is what reaches a target: a 30 x 40 block's top (z = 20)
// 2 mm inward up to the top of a higher block beside it (z = 30).
void test_face_offset_up_to_a_face() {
  const ShapePtr lower = extruded("F2", {named_rectangle(1, 0, 0, 30, 40)}, 0, 20);
  const ShapePtr higher = extruded("F4", {named_rectangle(5, 30, 0, 30, 40)}, 0, 30);
  const std::string top = rectangle_top("F2", 1);
  Target target;
  target.kind = Target::Kind::Face;
  target.body = higher;
  target.face = rectangle_top("F4", 5);
  FaceExtrudeSpec spec = face_spec(top, 0.0, -2.0);
  spec.target1 = target;
  const ShapePtr prism = extrude_face(*lower, spec);
  CHECK(BRepCheck_Analyzer(prism->occt()).IsValid());
  CHECK_NEAR(mass_properties(*prism).volume, 26.0 * 36.0 * 10.0);
  double x0, y0, z0, x1, y1, z1;
  bounds(prism->occt(), x0, y0, z0, x1, y1, z1);
  CHECK_NEAR_TOL(x0, 2.0, 1e-7);
  CHECK_NEAR_TOL(x1, 28.0, 1e-7);
  CHECK_NEAR_TOL(z1, 30.0, 1e-7);
}

// A face offset inward until nothing is left, one split in two, a curved
// face: refused in words.
void test_face_offsets_that_cannot_be_made_are_refused() {
  const ShapePtr block = extruded("F2", {named_rectangle(1, 0, 0, 40, 30)}, 0, 20);
  CHECK(throws_with([&] { extrude_face(*block, face_spec(rectangle_top("F2", 1), 5.0, -16.0)); },
                    "nothing of it would be left"));
  Region dumbbell;
  dumbbell.name = "dumbbell";
  dumbbell.loops.push_back(polygon({{0, 0},
                                    {10, 0},
                                    {10, 4},
                                    {20, 4},
                                    {20, 0},
                                    {30, 0},
                                    {30, 10},
                                    {20, 10},
                                    {20, 6},
                                    {10, 6},
                                    {10, 10},
                                    {0, 10}}));
  const ShapePtr bar = extruded("F2", {dumbbell}, 0, 5);
  CHECK(throws_with([&] { extrude_face(*bar, face_spec(face_name("F2", "end", "dumbbell"), 5.0, -1.5)); },
                    "splits the face into separate pieces"));
  const ShapePtr rod = extruded("F2", {named_disc(1, 0, 0, 5)}, 0, 20);
  FaceExtrudeSpec curved = face_spec(face_name("F2", "side", "c1"), 5.0, 1.0);
  curved.direction = gp_Dir(1.0, 0.0, 0.0);
  CHECK(throws_with([&] { extrude_face(*rod, curved); }, "a profile offset takes a planar face"));
}

// mitcad#4079: the holed plate's top as a body face, offset inward as its
// sketch profile is: 2 mm builds, from 2.5 mm the grown hole would reach
// the face's outline, refused in words with that size.
void test_face_inward_offset_that_grows_a_hole_into_the_outline_is_refused() {
  const ShapePtr body = extruded("F2", {holed_plate()}, 0, 5);
  const std::string top = face_name("F2", "end", "holed");
  const ShapePtr in = extrude_face(*body, face_spec(top, 4.0, -2.0));
  CHECK(BRepCheck_Analyzer(in->occt()).IsValid());
  CHECK_NEAR(mass_properties(*in).volume, (36.0 * 26.0 - kPi * 49.0) * 4.0);
  for (const double size : {2.5, 3.0, 4.0, 8.0}) {
    CHECK(throws_with([&] { extrude_face(*body, face_spec(top, 4.0, -size)); },
                      "the inward profile offset makes a hole reach the face's outline from 2.5 mm on, which would "
                      "open up or split the face: use a smaller offset"));
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(profile_offset) {
  test::guarded("test_outward_grows_the_plate_and_shrinks_its_hole",
                test::test_outward_grows_the_plate_and_shrinks_its_hole);
  test::guarded("test_inward_shrinks_the_plate_and_grows_its_hole",
                test::test_inward_shrinks_the_plate_and_grows_its_hole);
  test::guarded("test_outward_offset_closes_the_hole", test::test_outward_offset_closes_the_hole);
  test::guarded("test_zero_keeps_the_regions", test::test_zero_keeps_the_regions);
  test::guarded("test_offset_on_a_tilted_frame", test::test_offset_on_a_tilted_frame);
  test::guarded("test_inward_offset_that_leaves_nothing_is_refused",
                test::test_inward_offset_that_leaves_nothing_is_refused);
  test::guarded("test_inward_offset_that_splits_a_profile_is_refused",
                test::test_inward_offset_that_splits_a_profile_is_refused);
  test::guarded("test_distance_that_is_no_number_is_refused", test::test_distance_that_is_no_number_is_refused);
  test::guarded("test_inward_offset_that_grows_a_hole_into_the_outline_is_refused",
                test::test_inward_offset_that_grows_a_hole_into_the_outline_is_refused);
  test::guarded("test_face_inward_cuts_a_recess_with_a_uniform_rim",
                test::test_face_inward_cuts_a_recess_with_a_uniform_rim);
  test::guarded("test_face_of_a_disc_makes_a_shaft_outward_and_inward",
                test::test_face_of_a_disc_makes_a_shaft_outward_and_inward);
  test::guarded("test_face_with_a_hole_follows_the_sketch_profile",
                test::test_face_with_a_hole_follows_the_sketch_profile);
  test::guarded("test_face_offset_up_to_a_face", test::test_face_offset_up_to_a_face);
  test::guarded("test_face_offsets_that_cannot_be_made_are_refused",
                test::test_face_offsets_that_cannot_be_made_are_refused);
  test::guarded("test_face_inward_offset_that_grows_a_hole_into_the_outline_is_refused",
                test::test_face_inward_offset_that_grows_a_hole_into_the_outline_is_refused);
  if (test::failures == 0) {
    std::puts("test_profile_offset: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
