// SPDX-License-Identifier: MIT
// Drafts left refused without their cause by mitcad#3080 (mitcad#3115), on
// designs of the stress corpus rebuilt here from their dimensions. Each side
// is drafted 3 degrees about the bottom face, so that the body narrows
// toward the top.
//
// - A cylinder of radius 20, 60 high, with a 4.8 mm square pad, 4.8 high, on
//   its top, turned 45 degrees, its corner 1e-5 past the rim at the
//   cylinder's seam. The draft takes the pad away and joins it again; taking
//   it away left the rim's three pieces (two of 1e-5 either side of the seam)
//   merged on a circle through three points of the first piece, with a
//   tolerance of 0.23 (port patch 3115), and cutting the plain body out of
//   the body gave the whole body: refused. Now the pad stands on the drafted
//   top, hanging over its rim.
// - A cone frustum (radius 3 at z = 0, 0.5 at z = 1000) with three holes in
//   its top and a 0.12 mm pad 1e-6 past the rim at the seam: the absolute 3
//   degrees make the side narrow to a point below the top. Refused in those
//   words (before: "the neighbouring faces cannot follow the drafted faces").
// - A cylinder of radius 1.5, 4 high, hollowed to a 0.18 mm wall with a
//   closed hollow inside, two pads on its top: the side moves in by 0.21 at
//   the top, through the wall into the hollow. Refused in those words
//   (before: "the draft produced an invalid shape"); the same without the
//   pads.
// - A cylinder of radius 20, 60 high, with a closed hollow whose wall is 10
//   thick: the side moves in by 3.14 at most; drafted, the hollow kept.
// - A cone frustum (radius 1000 at z = 0, 400 at z = 2000) with a hole of
//   radius 48, 400 deep, breaking out 1e-5 past the top rim at the seam.
//   Taking the hole away left the seam split 3.3e-5 below the rim, where the
//   kernel's draft could not place the vertex (port patch 3115): "the draft
//   produced an invalid shape". Now the plain cone drafts, widening its top
//   out over the hole's mouth: refused as closing it.
// - A block with its top's edges rounded and a boss at the rim over the
//   rounding: the boss is taken away before the rounding, and joined to the
//   drafted body with its rounding made again.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <TopAbs_State.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/tool.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

double volume_of(const Shape& shape) { return mass_properties(shape).volume; }

bool inside(const Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), point, 1.0e-7);
  return classifier.State() == TopAbs_IN;
}

int solid_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

int shell_count(const Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SHELL); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The faces whose names begin with `prefix`.
int faces_from(const Shape& shape, const std::string& prefix) {
  int count = 0;
  for (int i = 0; i < shape.face_count(); ++i) {
    const NameList& names = shape.face_names(i);
    if (std::any_of(names.begin(), names.end(),
                    [&](const std::string& name) { return name.rfind(prefix, 0) == 0; })) {
      ++count;
    }
  }
  return count;
}

ShapePtr cut(const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(BooleanOp::Cut, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.front().shape;
}

ShapePtr joined(const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(BooleanOp::Join, {&target}, tool);
  CHECK(result.pieces.size() == 1);
  return result.pieces.front().shape;
}

ShapePtr cylinder(const std::string& feature, double x, double y, double z, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.frame.origin = gp_Pnt(x, y, z);
  spec.kind = PrimitiveKind::Cylinder;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

ShapePtr cone(const std::string& feature, double bottom, double top, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cone;
  spec.a = bottom;
  spec.b = top;
  spec.c = height;
  return primitive(spec);
}

// A square pad of side `size`, `size` high, standing at height z, turned 45
// degrees about the vertical axis, its corner toward +X at x = `corner`.
ShapePtr turned_pad(const std::string& feature, double corner, double z, double size) {
  const double half_diagonal = size / std::sqrt(2.0);
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  // The corner toward -Y; its sides run along (1, 1) and (-1, 1).
  spec.frame.origin = gp_Pnt(corner - half_diagonal, -half_diagonal, z);
  spec.frame.x_axis = gp_Dir(1.0, 1.0, 0.0);
  spec.frame.y_axis = gp_Dir(-1.0, 1.0, 0.0);
  spec.a = size;
  spec.b = size;
  spec.c = size;
  return primitive(spec);
}

// A pad of `size` by `size`, `height` high, centred at (x, y) at height z.
ShapePtr pad(const std::string& feature, double x, double y, double z, double size, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = gp_Pnt(x - 0.5 * size, y - 0.5 * size, z);
  spec.a = size;
  spec.b = size;
  spec.c = height;
  return primitive(spec);
}

// The side `side` of the body drafted 3 degrees about the face `bottom`.
ShapePtr drafted(const ShapePtr& body, const std::string& side, const std::string& bottom) {
  DraftSpec spec;
  spec.faces = {side};
  spec.plane = Tool::of_face(body, bottom);
  spec.angle = 3.0 * kPi / 180.0;
  return draft("F9", *body, spec);
}

// Whether the draft is refused with words containing `words`.
bool refused_with(const ShapePtr& body, const std::string& side, const std::string& bottom, const std::string& words) {
  try {
    drafted(body, side, bottom);
  } catch (const std::exception& error) {
    if (std::string(error.what()).find(words) != std::string::npos) {
      return true;
    }
    std::printf("  refused otherwise: %s\n", error.what());
    return false;
  }
  std::printf("  not refused\n");
  return false;
}

double frustum(double bottom, double top, double height) {
  return kPi * height / 3.0 * (bottom * bottom + bottom * top + top * top);
}

const double kSlope = std::tan(3.0 * kPi / 180.0);

void test_pad_over_a_cylinder_rim_at_the_seam() {
  const ShapePtr body = joined(*cylinder("F1", 0, 0, 0, 20, 60), *turned_pad("F2", 20.00001, 60, 4.8));
  const ShapePtr result = drafted(body, "F1:side0", "F1:bottom");
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solid_count(*result) == 1);
  const double top = 20.0 - 60.0 * kSlope;
  CHECK_NEAR_TOL(volume_of(*result), frustum(20.0, top, 60.0) + 4.8 * 4.8 * 4.8, 1e-6);
  // The top reaches out to 16.86 now; the pad stands on it and hangs over
  // its rim out to 20.00001.
  CHECK(inside(*result, gp_Pnt(15.0, 0, 59.9)));
  CHECK(!inside(*result, gp_Pnt(18.0, 0, 59.9)));
  CHECK(inside(*result, gp_Pnt(18.0, 0, 61)));
  CHECK(inside(*result, gp_Pnt(14.0, 0, 64)));
  CHECK(faces_from(*result, "F1:side0") == 1);
  CHECK(faces_from(*result, "F2:top") == 1);
}

void test_cone_narrowing_to_a_point_past_a_pad_and_holes() {
  ShapePtr body = cone("F1", 3, 0.5, 1000);
  for (const double y : {-0.15, 0.0, 0.15}) {
    body = cut(*body, *cylinder("F2", -0.4, y, 999.6, 0.05, 16));
  }
  body = joined(*body, *turned_pad("F3", 0.500001, 1000, 0.12));
  CHECK(refused_with(body, "F1:side0", "F1:bottom", "narrows to a point"));
}

// A cylinder of the radius and height with a closed hollow inside whose
// wall is `wall` thick all round.
ShapePtr hollow_cylinder(double radius, double height, double wall) {
  return cut(*cylinder("F1", 0, 0, 0, radius, height),
             *cylinder("F2", 0, 0, wall, radius - wall, height - 2.0 * wall));
}

void test_draft_through_a_thin_wall_into_the_hollow() {
  const ShapePtr hollow = hollow_cylinder(1.5, 4, 0.18);
  CHECK(shell_count(*hollow) == 2);
  CHECK(refused_with(hollow, "F1:side0", "F1:bottom", "closed hollow"));
  // Two pads on the top beside each other, the second 1e-5 lower.
  const ShapePtr padded =
      joined(*joined(*hollow, *pad("F3", 1.2, 0, 4, 0.36, 0.36)), *pad("F4", 1.2, 0.36, 4, 0.36, 0.35999));
  CHECK(refused_with(padded, "F1:side0", "F1:bottom", "closed hollow"));
}

void test_hole_at_a_cone_seam_closed_by_a_widening_draft() {
  // The cone's side leans 16.7 degrees in; drafted to 3 degrees it widens
  // the top from 400 to 895, out over the mouth of the hole that breaks out
  // 1e-5 past the rim.
  const ShapePtr body = cut(*cone("F1", 1000, 400, 2000), *cylinder("F2", 352.00001, 0, 1600, 48, 800));
  CHECK(refused_with(body, "F1:side0", "F1:bottom", "would close it"));
}

void test_boss_over_a_rounded_rim() {
  // A 4 x 3 x 2 block, its top's edges rounded with 0.15, a boss of 0.36 at
  // 1.81999 toward +X standing over the rounding (its side 1e-5 inside the
  // block's side). Made again with the boss joined back, the rounding along
  // the +X side crosses the boss ("the roundings of the drafted faces cannot
  // be made again at their radius" before); now the boss is taken away
  // first and joined to the drafted body with its rounding made again.
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = gp_Pnt(-2, -1.5, 0);
  spec.a = 4;
  spec.b = 3;
  spec.c = 2;
  const ShapePtr block = primitive(spec);
  const ShapePtr rounded =
      fillet("F2", *block, {"E{F1:side0|F1:top}", "E{F1:side1|F1:top}", "E{F1:side2|F1:top}", "E{F1:side3|F1:top}"},
             0.15);
  const ShapePtr body = joined(*rounded, *cylinder("F3", 1.81999, 0, 2, 0.18, 0.36));
  DraftSpec draft_spec;
  draft_spec.faces = {"F1:side0", "F1:side1", "F1:side2", "F1:side3"};
  draft_spec.plane = Tool::of_face(body, "F1:bottom");
  draft_spec.angle = 3.0 * kPi / 180.0;
  const ShapePtr result = draft("F9", *body, draft_spec);
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solid_count(*result) == 1);
  // The +X side leans in to 1.948 at z = 1; the boss stands on the top.
  CHECK(inside(*result, gp_Pnt(1.92, -1.0, 1.0)));
  CHECK(!inside(*result, gp_Pnt(1.97, -1.0, 1.0)));
  CHECK(inside(*result, gp_Pnt(1.75, 0, 2.2)));
  CHECK(faces_from(*result, "F3:top") == 1);
  CHECK(faces_from(*result, "F2:") >= 4);
}

void test_draft_keeping_a_thick_walled_hollow() {
  const ShapePtr hollow = hollow_cylinder(20, 60, 10);
  const ShapePtr result = drafted(hollow, "F1:side0", "F1:bottom");
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(solid_count(*result) == 1);
  CHECK(shell_count(*result) == 2);
  CHECK_NEAR_TOL(volume_of(*result), frustum(20.0, 20.0 - 60.0 * kSlope, 60.0) - kPi * 10.0 * 10.0 * 40.0, 1e-6);
  CHECK(!inside(*result, gp_Pnt(0, 0, 30)));
  CHECK(inside(*result, gp_Pnt(15, 0, 30)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(draft_hollows_and_seams) {
  test::guarded("pad over a cylinder's rim at the seam", test::test_pad_over_a_cylinder_rim_at_the_seam);
  test::guarded("cone narrowing to a point past a pad and holes",
                test::test_cone_narrowing_to_a_point_past_a_pad_and_holes);
  test::guarded("draft through a thin wall into the hollow", test::test_draft_through_a_thin_wall_into_the_hollow);
  test::guarded("draft keeping a thick-walled hollow", test::test_draft_keeping_a_thick_walled_hollow);
  test::guarded("hole at a cone's seam closed by a widening draft",
                test::test_hole_at_a_cone_seam_closed_by_a_widening_draft);
  test::guarded("boss over a rounded rim", test::test_boss_over_a_rounded_rim);
  if (test::failures == 0) {
    std::puts("test_draft_hollows_and_seams: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
