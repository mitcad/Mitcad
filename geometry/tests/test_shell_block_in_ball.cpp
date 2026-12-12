// SPDX-License-Identifier: MIT
// A block kept only where it meets a ball centred on it, shelled 0.18 mm
// inside with no face removed (a closed void) (mitcad#4426, a Shell stress
// item of mitcad#4320).
//
// The block is 4 x 3 x 2 mm, the ball 4.92 mm across at the block's centre.
// The ball (radius 2.46) takes the block's four vertical edges away
// entirely (they are 2.5 from the centre): its sides and ends do not meet, a
// strip of the ball runs between them at each corner. 0.18 inside, the sides
// moved in are 2.248 from the centre and the ball's radius is 2.28: the moved
// sides meet again along a vertical edge and each strip is cut in two. The
// geometry kernel's offset keeps the body's topology, so its wires crossed
// themselves and the shell was refused as invalid. The cavity is now that of
// the block (the body without its faces on the ball) kept inside the ball
// shrunk by the wall: the inside of the wall of a common part of two solids
// is the common part of the insides of their walls.
//
// The volumes, integrated over the height (the area of the rectangle kept
// inside the disc at each height): the body 23.861988 mm3, the cavity (the
// block 3.64 x 2.64 x 1.64 kept inside a ball of radius 2.28) 15.744674 mm3,
// the wall 8.117314 mm3. The same body turned as the stress item turns it
// (17 degrees about X, then 31 about Z) gives the same.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 0.18;
constexpr double kBody = 23.861988;
constexpr double kWallVolume = 8.117314;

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

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The turn of the stress item (17 degrees about X, then 31 about Z), or
// none.
gp_Trsf turn(bool turned) {
  gp_Trsf about_x;
  gp_Trsf about_z;
  if (turned) {
    const double degree = 3.14159265358979323846 / 180.0;
    about_x.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(1.0, 0.0, 0.0)), 17.0 * degree);
    about_z.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), 31.0 * degree);
  }
  return about_z.Multiplied(about_x);
}

// The block kept inside the ball, turned by `t`; null where a step fails.
ShapePtr block_in_ball(const gp_Trsf& t) {
  PrimitiveSpec block;
  block.feature = "F1";
  block.kind = PrimitiveKind::Box;
  block.frame.origin = gp_Pnt(-2.0, -1.5, 0.0).Transformed(t);
  block.frame.x_axis = gp_Dir(1.0, 0.0, 0.0).Transformed(t);
  block.frame.y_axis = gp_Dir(0.0, 1.0, 0.0).Transformed(t);
  block.a = 4.0;
  block.b = 3.0;
  block.c = 2.0;
  PrimitiveSpec ball;
  ball.feature = "F2";
  ball.kind = PrimitiveKind::Sphere;
  ball.frame.origin = gp_Pnt(0.0, 0.0, 1.0).Transformed(t);
  ball.frame.x_axis = gp_Dir(1.0, 0.0, 0.0).Transformed(t);
  ball.frame.y_axis = gp_Dir(0.0, 1.0, 0.0).Transformed(t);
  ball.a = 2.46;
  const ShapePtr target = primitive(block);
  const ShapePtr tool = primitive(ball);
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(BooleanOp::Intersect, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

void check_block_in_ball(bool turned) {
  const gp_Trsf t = turn(turned);
  const ShapePtr body = block_in_ball(t);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  CHECK(std::abs(volume_of(body->occt()) - kBody) < 1e-4);
  ShellSpec spec;
  spec.inside = kWall;
  ShapePtr result;
  try {
    result = shell("F9", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "note: %s\n", note.c_str());
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  // The outside and the inside of the wall.
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  const double volume = volume_of(wall);
  std::printf("block in a ball%s: wall %.6f mm3 (%.6f wanted)\n", turned ? ", turned" : "", volume, kWallVolume);
  CHECK(std::abs(volume - kWallVolume) < 1e-3);
  const auto at = [&](double x, double y, double z) { return gp_Pnt(x, y, z).Transformed(t); };
  // Hollow at the centre and towards a corner, 0.4 inside the ball.
  CHECK(!in_solid(wall, at(0.0, 0.0, 1.0)));
  CHECK(!in_solid(wall, at(1.6, 1.2, 1.0)));
  // Beside the edge where the sides moved in meet again: 0.2 from both
  // sides hollow, 0.16 from the end in the wall.
  CHECK(!in_solid(wall, at(1.8, 1.3, 1.0)));
  CHECK(in_solid(wall, at(1.84, 1.3, 1.0)));
  // The wall under the bottom, the top, the sides and the ball's strip.
  CHECK(in_solid(wall, at(0.0, 0.0, 0.09)));
  CHECK(in_solid(wall, at(0.0, 0.0, 1.91)));
  CHECK(in_solid(wall, at(1.91, 0.0, 1.0)));
  CHECK(in_solid(wall, at(0.0, 1.41, 1.0)));
  CHECK(in_solid(wall, at(1.896, 1.422, 1.0)));
  // The inside of the wall on the ball's strips is the ball shrunk by the
  // wall, named as the inside of the wall of the body's faces on the ball.
  int on_ball = 0;
  for (int f = 0; f < result->face_count(); ++f) {
    const BRepAdaptor_Surface surface(result->face(f), false);
    if (surface.GetType() != GeomAbs_Sphere || std::abs(surface.Sphere().Radius() - (2.46 - kWall)) > 1e-6) {
      continue;
    }
    ++on_ball;
    const auto& names = result->face_names(f);
    CHECK(!names.empty());
    for (const std::string& name : names) {
      CHECK(name.rfind("F9:offset(", 0) == 0);
    }
  }
  CHECK(on_ball > 0);
}

void test_block_in_ball() { check_block_in_ball(false); }

void test_block_in_ball_turned() { check_block_in_ball(true); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_block_in_ball) {
  test::guarded("test_block_in_ball", test::test_block_in_ball);
  test::guarded("test_block_in_ball_turned", test::test_block_in_ball_turned);
  if (test::failures == 0) {
    std::puts("test_shell_block_in_ball: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
