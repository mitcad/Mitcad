// SPDX-License-Identifier: MIT
// Holes that come nearer than the wall to faces they do not meet, shelled
// 1.2 mm inside with no face removed (a closed void) (mitcad#2968, the CAD
// acid tests' acid-3 without its thread).
//
// A block 80 x 60 x 30 with a pad 3 x 3 x 2 on its top, a hole 2.5 across
// from 20 up through the top biting 0.75 into the pad's side; and the block
// with a notch 3 across and 4 deep at its top front edge, 0.00001 from its
// left side. The geometry kernel's offset of either body fails or comes back
// without the hole's wall (the hole's offset crosses the offsets of the
// pad's sides, and the notch's those of the block's left side, away from any
// edge they share). The cavity is now that of the block with the hole or
// the notch filled (the pad whole) less the hole's or the notch's cylinder
// grown by the wall: the wall is 1.2 round the hole and the notch, the
// bitten pad stays solid.
//
// The cavities: the block 2.4 smaller (123 365.376 mm3) less, for the hole,
// its cylinder grown to 2.45 from 18.8 up to the top of the cavity
// (188.574 mm3), and for the notch the part of its cylinder grown to 2.7
// from 24.8 up that is inside the smaller block (the kernel's own offset of
// the notch built further from the corner gives the same, 123 353 mm3).

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 1.2;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int solids_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

int shells_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SHELL); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

ShapePtr box(const std::string& feature, const gp_Pnt& corner, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = corner;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

// A cylinder standing on `base` along z.
ShapePtr cylinder(const std::string& feature, const gp_Pnt& base, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = base;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

// The one piece of a boolean, or null.
ShapePtr one_piece(BooleanOp op, const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(op, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// The body shelled with no face removed; null (and a failed check) where
// the shell fails.
ShapePtr closed_shell(const Shape& body) {
  ShellSpec spec;
  spec.inside = kWall;
  ShapePtr result;
  try {
    result = shell("F9", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
    return nullptr;
  }
  CHECK(result != nullptr);
  if (result) {
    for (const std::string& note : result->notes()) {
      std::fprintf(stderr, "note: %s\n", note.c_str());
    }
  }
  return result;
}

void test_hole_biting_into_a_pad() {
  ShapePtr body = one_piece(BooleanOp::Join, box("F1", gp_Pnt(0.0, 0.0, 0.0), 80.0, 60.0, 30.0),
                            box("F2", gp_Pnt(38.5, 38.5, 30.0), 3.0, 3.0, 2.0));
  body = one_piece(BooleanOp::Cut, body, cylinder("F3", gp_Pnt(40.0, 42.0, 20.0), 1.25, 12.0));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const ShapePtr result = closed_shell(*body);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  // The outside and the inside of the wall.
  CHECK(shells_of(wall) == 2);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // Hollow inside, the hole open, its wall 1.2 round it.
  CHECK(!in_solid(wall, gp_Pnt(40.0, 30.0, 15.0)));
  CHECK(!in_solid(wall, gp_Pnt(40.0, 42.0, 25.0)));
  CHECK(in_solid(wall, gp_Pnt(40.0, 44.2, 25.0)));
  CHECK(!in_solid(wall, gp_Pnt(40.0, 45.0, 25.0)));
  // Under the hole's bottom, 1 from it.
  CHECK(in_solid(wall, gp_Pnt(40.0, 42.0, 19.0)));
  // The bitten pad solid, the outer walls 1.2.
  CHECK(in_solid(wall, gp_Pnt(40.0, 39.9, 31.0)));
  CHECK(in_solid(wall, gp_Pnt(0.6, 10.0, 10.0)));
  CHECK(in_solid(wall, gp_Pnt(10.0, 10.0, 29.4)));
  const double cavity = volume_of(body->occt()) - volume_of(wall);
  std::printf("hole beside the pad: cavity %.3f mm3\n", cavity);
  CHECK(std::abs(cavity - (123365.376 - 188.574)) < 1.0);
}

void test_notch_beside_a_corner() {
  const ShapePtr body = one_piece(BooleanOp::Cut, box("F1", gp_Pnt(0.0, 0.0, 0.0), 80.0, 60.0, 30.0),
                                  cylinder("F2", gp_Pnt(1.50001, 0.0, 26.0), 1.5, 5.0));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const ShapePtr result = closed_shell(*body);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  CHECK(shells_of(wall) == 2);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // The notch open, its wall 1.2 round it, hollow beyond.
  CHECK(!in_solid(wall, gp_Pnt(1.5, 1.0, 28.0)));
  CHECK(in_solid(wall, gp_Pnt(2.0, 2.0, 27.0)));
  CHECK(!in_solid(wall, gp_Pnt(3.5, 2.5, 27.0)));
  // Under the notch's floor, 1 from it.
  CHECK(in_solid(wall, gp_Pnt(1.5, 1.0, 25.0)));
  CHECK(!in_solid(wall, gp_Pnt(40.0, 30.0, 15.0)));
  CHECK(in_solid(wall, gp_Pnt(0.6, 10.0, 10.0)));
  const double cavity = volume_of(body->occt()) - volume_of(wall);
  std::printf("notch beside the corner: cavity %.3f mm3\n", cavity);
  CHECK(cavity > 123350.0);
  CHECK(cavity < 123356.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_cut_beside_face) {
  test::guarded("test_hole_biting_into_a_pad", test::test_hole_biting_into_a_pad);
  test::guarded("test_notch_beside_a_corner", test::test_notch_beside_a_corner);
  if (test::failures == 0) {
    std::puts("test_shell_cut_beside_face: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
