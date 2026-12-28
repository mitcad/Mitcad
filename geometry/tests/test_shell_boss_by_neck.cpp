// SPDX-License-Identifier: MIT
// A sharp closed shell of a block with a boss on its top that runs past one
// side of the block and passes 0.00001 inside another (mitcad#4522, the
// stress corpus's bosses whose side runs 0.00001 inside the tip of an
// extruded outline and past its sides).
//
// A block 40 x 30 x 20 (x from -20 to 20, y from -15 to 15, z from 0 to 20)
// with a cylinder of radius 2 and height 3 joined on its top, its axis at
// x = 19, y = 13 - 0.00001: the boss runs 1 past the side x = 20 (its
// underside faces down at z = 20 there) and passes 0.00001 inside the side
// y = 15, so that the block's top runs on between them as a neck 0.00001
// wide, one face with the rest of the top. The cylinder's seam is at 120
// degrees from +x, so that the edge of the boss's foot from where its rim
// crosses x = 20 to the seam has its middle at the neck (90 degrees). Where
// the rim crosses x = 20 (y = 13 -+ sqrt(3)), four faces meet: the block's
// top and side, the boss's side and its underside; moved into the material
// the top (z = 18.8) and the underside (z = 21.2) are parallel planes, so
// the inside of the wall has no corner to meet in there, while every edge's
// moved surfaces meet (the edges between planes, and the boss's rim on its
// planes): only the corner has none, and the boss stays solid (D at a
// vertex, mitcad#4467, the stress corpus's bosses standing near the tip of
// an extruded outline). The shell is one valid solid, the block hollowed
// exactly as the block alone would be, with a note that the wall does not
// fit under the boss.
//
// The part standing there is found across the edges where it turns away from
// the rest; the boss's foot at the neck is concave like the rest of it.
// Judged from a point classified 0.001 off the edge's middle (until
// mitcad#4522), that point lay beyond the neck, outside the body, the foot
// there read as convex, the part grown from the boss took the whole block,
// and the shell was refused.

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
constexpr double kRadius = 2.0;
// The boss's axis: 1 inside the side x = 20, its rim 0.00001 inside y = 15.
constexpr double kAxisX = 19.0;
constexpr double kAxisY = 15.0 - kRadius - 1.0e-5;

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int count_of(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
  int count = 0;
  for (TopExp_Explorer it(shape, kind); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The block with the boss joined on its top, or null.
ShapePtr block_with_boss_past_side_and_by_another() {
  PrimitiveSpec block;
  block.feature = "F1";
  block.kind = PrimitiveKind::Box;
  block.frame.origin = gp_Pnt(-20.0, -15.0, 0.0);
  block.a = 40.0;
  block.b = 30.0;
  block.c = 20.0;
  PrimitiveSpec boss;
  boss.feature = "F2";
  boss.kind = PrimitiveKind::Cylinder;
  boss.frame.origin = gp_Pnt(kAxisX, kAxisY, 20.0);
  // (The cylinder's seam at 120 degrees from +x, its normal +z.)
  const double seam = 2.0 * std::acos(-1.0) / 3.0;
  boss.frame.x_axis = gp_Dir(std::cos(seam), std::sin(seam), 0.0);
  boss.frame.y_axis = gp_Dir(-std::sin(seam), std::cos(seam), 0.0);
  boss.a = kRadius;
  boss.c = 3.0;
  const ShapePtr base = primitive(block);
  const ShapePtr tool = primitive(boss);
  if (!base || !tool) {
    return nullptr;
  }
  const BooleanResult joined = boolean(BooleanOp::Join, {base.get()}, *tool);
  return joined.pieces.size() == 1 ? joined.pieces.front().shape : nullptr;
}

void test_sharp_boss_by_a_neck_left_solid() {
  const ShapePtr body = block_with_boss_past_side_and_by_another();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = kWall;
  ShapePtr result;
  try {
    result = shell("F3", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the sharp shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  // Hollow at the block's middle and under the boss; the wall under the
  // bottom, the top and the sides beside the boss.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 10.0)));
  CHECK(!in_solid(wall, gp_Pnt(kAxisX - 0.5, kAxisY - 0.5, 18.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 0.6)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 19.4)));
  CHECK(in_solid(wall, gp_Pnt(19.4, 0.0, 10.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 14.4, 10.0)));
  CHECK(in_solid(wall, gp_Pnt(kAxisX, kAxisY, 19.4)));
  // The boss solid, over the block and past its side; nothing under its
  // foot past the side.
  CHECK(in_solid(wall, gp_Pnt(kAxisX, kAxisY, 21.5)));
  CHECK(in_solid(wall, gp_Pnt(kAxisX, 14.5, 22.5)));
  CHECK(in_solid(wall, gp_Pnt(20.5, kAxisY, 20.5)));
  CHECK(!in_solid(wall, gp_Pnt(20.5, kAxisY, 19.5)));
  // The cavity is the block's faces moved 1.2 in.
  const double expected = (40.0 - 2 * kWall) * (30.0 - 2 * kWall) * (20.0 - 2 * kWall);
  const double measured = volume_of(body->occt()) - volume_of(wall);
  std::printf("block with a boss by a neck of its top: cavity %.4f mm3, exact %.4f mm3\n", measured, expected);
  CHECK(std::abs(measured - expected) < 1e-4 * expected);
  bool noted = false;
  for (const std::string& note : result->notes()) {
    std::printf("note: %s\n", note.c_str());
    noted = noted || note.find("left solid") != std::string::npos;
  }
  CHECK(noted);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_boss_by_neck) {
  test::guarded("test_sharp_boss_by_a_neck_left_solid", test::test_sharp_boss_by_a_neck_left_solid);
  if (test::failures == 0) {
    std::puts("test_shell_boss_by_neck: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
