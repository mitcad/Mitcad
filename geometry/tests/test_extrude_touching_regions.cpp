// SPDX-License-Identifier: MIT
// Extrusions of regions that share pieces of the sketch's curves
// (mitcad#7819, MitCad Cloud report #2703), in the extents that sweep every
// region on its own: up to an object, from a curved face, from a slanting
// plane, two sides.
//
// The report's sketch: an outline of a 125 mm line, two sides at 15 degrees
// and an arc of radius 75, and its offset by 15 mm to the inside, which ends
// on the line. The areas between the outline and the offset and inside the
// offset, extruded together up to a ball of diameter 320 whose pole lies on
// the outline's line, made a body whose sides could not be drafted, where the
// body of the outline alone could.
//
// - Both areas give the outline's body: the same faces and edges, volume and
//   area, one face for the line's three pieces and one for each cap, under
//   all their names; and the same body drafted.
// - An object that ends one region's extrusion before the other's (a clamp's
//   arm over that region only, a block with a step along the regions' common
//   curve or beside it) ends each region where it did, and each end face is
//   named after the regions that end there; the side of the common curve
//   that the step leaves open keeps its name.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/profile.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/target.hpp"
#include "mitcad/geometry/tool.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

Segment line(const std::string& name, const gp_Pnt2d& from, const gp_Pnt2d& to) {
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Line;
  segment.start = from;
  segment.end = to;
  return segment;
}

// The arc about the sketch's arc centre (0, -25), below it, between the
// points at (-x, y) and (x, y).
Segment arc_below(const std::string& name, double x, double y) {
  const double slope = std::atan2(-25.0 - y, x);
  Segment segment;
  segment.name = name;
  segment.kind = SegmentKind::Arc;
  segment.center = gp_Pnt2d(0.0, -25.0);
  segment.radius = std::hypot(x, -25.0 - y);
  segment.start_angle = kPi + slope;
  segment.end_angle = 2.0 * kPi - slope;
  return segment;
}

// The report's sketch, its points as the design has them.
const gp_Pnt2d kLeft(-62.5, 0.0);
const gp_Pnt2d kRight(62.5, 0.0);
const gp_Pnt2d kLowLeft(-38.56543506823334, -89.32501238242455);
const gp_Pnt2d kLowRight(38.56543506823334, -89.32501238242455);
const gp_Pnt2d kInLowLeft(-25.75116633269843, -79.19296478793816);
const gp_Pnt2d kInLowRight(25.75116633269843, -79.19296478793816);
// Where the offset's sides, drawn on to y = 3.88..., cross the line.
const double kAbove = 3.882285676522727;
const double kCross =
    48.01111260566397 - (48.01111260566397 - 25.75116633269843) * kAbove / (kAbove + 79.19296478793816);
const gp_Pnt2d kInLeft(-kCross, 0.0);
const gp_Pnt2d kInRight(kCross, 0.0);

const std::string kBetween = "r{between}";
const std::string kInside = "r{inside}";
const std::string kOutline = "r{outline}";
const std::vector<std::string> kLinePieces = {"c1[c11,c20]", "c1[c20,c18]", "c1[c18,c7]"};
const std::vector<std::string> kSides = {"c7[c1,c16]", "c16[c11,c7]", "c11[c16,c1]"};

Region between() {
  return {kBetween,
          {Loop{{line(kSides[2], kLeft, kLowLeft), arc_below(kSides[1], kLowRight.X(), kLowRight.Y()),
                 line(kSides[0], kLowRight, kRight), line(kLinePieces[2], kRight, kInRight),
                 line("c18[c1,c19]", kInRight, kInLowRight),
                 arc_below("c19[c20,c18]", kInLowRight.X(), kInLowRight.Y()),
                 line("c20[c19,c1]", kInLowLeft, kInLeft), line(kLinePieces[0], kInLeft, kLeft)}}}};
}

Region inside() {
  return {kInside,
          {Loop{{line("c20[c19,c1]", kInLeft, kInLowLeft), arc_below("c19[c20,c18]", kInLowRight.X(), kInLowRight.Y()),
                 line("c18[c1,c19]", kInLowRight, kInRight), line(kLinePieces[1], kInRight, kInLeft)}}}};
}

Region outline() {
  return {kOutline,
          {Loop{{line(kSides[2], kLeft, kLowLeft), arc_below(kSides[1], kLowRight.X(), kLowRight.Y()),
                 line(kSides[0], kLowRight, kRight), line("c1[c11,c7]", kRight, kLeft)}}}};
}

ShapePtr ball() {
  PrimitiveSpec spec;
  spec.feature = "F2";
  spec.frame.origin = gp_Pnt(0.0, 0.0, -120.0);
  spec.kind = PrimitiveKind::Sphere;
  spec.a = 160.0;
  return primitive(spec);
}

Target up_to(const ShapePtr& body) {
  Target target;
  target.kind = Target::Kind::Body;
  target.body = body;
  return target;
}

// The solid of both regions is the one of their outline.
void check_same(const char* what, const Shape& two, const Shape& one) {
  const MassProperties a = mass_properties(two);
  const MassProperties b = mass_properties(one);
  const bool same = two.face_count() == one.face_count() && two.edge_count() == one.edge_count() &&
                    near(a.volume, b.volume) && near(a.area, b.area) && BRepCheck_Analyzer(two.occt()).IsValid();
  if (!same) {
    std::fprintf(stderr, "%s: %d faces (%d), %d edges (%d), volume %.9g (%.9g), area %.9g (%.9g)\n", what,
                 two.face_count(), one.face_count(), two.edge_count(), one.edge_count(), a.volume, b.volume, a.area,
                 b.area);
    for (int i = 0; i < two.face_count(); ++i) {
      const NameList& names = two.face_names(i);
      std::fprintf(stderr, "  face %d:", i);
      for (const std::string& name : names) {
        std::fprintf(stderr, " %s", name.c_str());
      }
      std::fprintf(stderr, "\n");
    }
  }
  CHECK(same);
}

// All the names are those of one face.
void check_one_face(const Shape& shape, const std::vector<std::string>& names) {
  const std::vector<int> first = shape.find_faces(names.front());
  CHECK(first.size() == 1);
  for (const std::string& name : names) {
    CHECK(shape.find_faces(name) == first);
  }
}

void test_as_their_outline() {
  const ShapePtr sphere = ball();
  std::vector<std::pair<const char*, ExtrudeFeatureSpec>> extents(4);
  extents[0].first = "up to a ball";
  extents[0].second.side1.target = up_to(sphere);
  extents[1].first = "from the ball's face";
  extents[1].second.frame.origin = gp_Pnt(0.0, 0.0, 60.0);
  extents[1].second.start = Target{};
  extents[1].second.start->kind = Target::Kind::Face;
  extents[1].second.start->body = sphere;
  extents[1].second.start->face = "F2:side0";
  extents[1].second.side1.distance = 30.0;
  extents[2].first = "from a slanting plane";
  extents[2].second.start = Target{};
  extents[2].second.start->plane = gp_Pln(gp_Pnt(0.0, 0.0, -5.0), gp_Dir(0.0, 0.2, 1.0));
  extents[2].second.side1.distance = 20.0;
  extents[3].first = "up to the ball and down";
  extents[3].second.side1.target = up_to(sphere);
  extents[3].second.side2 = ExtrudeSide{};
  extents[3].second.side2->distance = 10.0;
  for (auto& [what, spec] : extents) {
    spec.feature = "F3";
    spec.regions = {between(), inside()};
    const ShapePtr two = extrude_feature(spec);
    spec.regions = {outline()};
    const ShapePtr one = extrude_feature(spec);
    check_same(what, *two, *one);
    check_one_face(*two, {"F3:side(" + kLinePieces[0] + ")", "F3:side(" + kLinePieces[1] + ")",
                          "F3:side(" + kLinePieces[2] + ")"});
    for (const char* cap : {"start", "end"}) {
      const std::string role = "F3:" + std::string(cap) + "(";
      check_one_face(*two, {role + kBetween + ")", role + kInside + ")"});
    }
    CHECK(two->find_faces("F3:side(c19[c20,c18])").empty());
    if (what != extents[0].first) {
      continue;
    }
    // The report's draft.
    DraftSpec draft_spec;
    for (const std::string& side : kSides) {
      draft_spec.faces.push_back("F3:side(" + side + ")");
    }
    draft_spec.plane = Tool::of_plane(gp_Pln(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)));
    draft_spec.angle = kPi / 12.0;
    const ShapePtr drafted = draft("F7", *two, draft_spec);
    check_same("drafted", *drafted, *draft("F7", *one, draft_spec));
    CHECK(volume(*drafted) < 0.99 * volume(*two));
  }
}

// Two squares of 20 that meet at x = 20, extruded up to an object with the
// outline `corners` (x and z), whose underside is 10 up as far as x = `step`
// and 30 up from there on.
void check_step(const char* what, const std::vector<gp_Pnt2d>& corners, double step) {
  const int failed = test::failures;
  Region profile{"r{object}", {Loop{}}};
  for (std::size_t i = 0; i < corners.size(); ++i) {
    profile.loops[0].segments.push_back(
        line("c" + std::to_string(i + 1), corners[i], corners[(i + 1) % corners.size()]));
  }
  ExtrudeSpec object;
  object.feature = "F1";
  object.frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  object.direction = object.frame.normal(); // -y
  object.regions = {profile};
  object.start = -25.0;
  object.end = 5.0;

  const auto square = [](const std::string& name, double x, const std::string& left, const std::string& right) {
    return Region{name,
                  {Loop{{line("c1[" + name + "]", {x, 0}, {x + 20, 0}), line(right, {x + 20, 0}, {x + 20, 20}),
                         line("c3[" + name + "]", {x + 20, 20}, {x, 20}), line(left, {x, 20}, {x, 0})}}}};
  };
  ExtrudeFeatureSpec spec;
  spec.feature = "F3";
  spec.regions = {square("r{a}", 0.0, "c4", "c5"), square("r{b}", 20.0, "c5", "c6")};
  spec.side1.target = up_to(extrude(object));
  const ShapePtr made = extrude_feature(spec);
  CHECK(BRepCheck_Analyzer(made->occt()).IsValid());
  CHECK_NEAR(volume(*made), 20.0 * (step * 10.0 + (40.0 - step) * 30.0));
  CHECK(made->face_count() == 8);

  // The first region ends at the lower face alone; the second at the upper
  // one, and at the lower one only where that lies over it too.
  const std::vector<int> first = made->find_faces("F3:end(r{a})");
  const std::vector<int> second = made->find_faces("F3:end(r{b})");
  const auto level = [&made](int face) {
    const BoundingBox box = face_bounding_boxes(*made, {face}).front();
    return box.max.Z() - box.min.Z() < 1.0e-3 ? box.max.Z() : std::nan("");
  };
  CHECK(first.size() == 1);
  CHECK(first.size() == 1 && near(level(first.front()), 10.0));
  CHECK(std::count_if(second.begin(), second.end(), [&](int face) { return near(level(face), 30.0); }) == 1);
  const bool shared = std::any_of(second.begin(), second.end(), [&](int face) { return near(level(face), 10.0); });
  CHECK(shared == (step > 20.0));
  // The common curve's side: open above the first region where the step lies
  // along it, gone where the step is beside it.
  const std::vector<int> common = made->find_faces("F3:side(c5)");
  CHECK(common.size() == (step > 20.0 ? 0U : 1U));
  if (test::failures > failed) {
    std::fprintf(stderr, "  up to %s:\n", what);
    for (int i = 0; i < made->face_count(); ++i) {
      std::fprintf(stderr, "  face %d:", i);
      for (const std::string& name : made->face_names(i)) {
        std::fprintf(stderr, " %s", name.c_str());
      }
      std::fprintf(stderr, "\n");
    }
  }
}

void test_ends_of_their_own() {
  // Open towards +x: the outline's sweep would pass round the lower arm.
  check_step("a clamp", {{-10, 10}, {20, 10}, {20, 12}, {-5, 12}, {-5, 30}, {45, 30}, {45, 32}, {-10, 32}}, 20.0);
  check_step("a step along the common curve", {{-10, 10}, {20, 10}, {20, 30}, {45, 30}, {45, 40}, {-10, 40}}, 20.0);
  check_step("a step beside it", {{-10, 10}, {25, 10}, {25, 30}, {45, 30}, {45, 40}, {-10, 40}}, 25.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(extrude_touching_regions) {
  test::guarded("test_as_their_outline", test::test_as_their_outline);
  test::guarded("test_ends_of_their_own", test::test_ends_of_their_own);
  if (test::failures == 0) {
    std::puts("test_extrude_touching_regions: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
