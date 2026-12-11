// SPDX-License-Identifier: MIT
// Closed shells (no face removed) of two kinds of body that fail most often
// among the shell items of the stress corpus (mitcad#2968, round 10; the
// geometry rebuilt here from the items' descriptions, not their files).
//
// A ball 50 across cut flat at z = 15 with a groove 8 across along y, its
// axis 2 below the flat, 32 long (blind at both ends), hollowed 2.4 inside:
// the groove's ends come 2.8 from the ball's surface, nearer than twice the
// wall to faces they share no edge with, and the kernel's offset came back
// invalid. The shell is one valid solid whose cavity is exactly the ball
// 2.4 smaller, cut 2.4 below the flat, less the groove's cylinder grown by
// the wall (radius 6.4, ends at y = +-18.4).
//
// Half a torus (centre circle 3000 across, tube 800, the part above z = 0)
// with a ball 160 across centred on its flat face on the centre circle, so
// that half the ball hangs below the flat, hollowed 48 inside with sharp
// joins: moved into the material, the ball's surface (radius 32) never
// reaches the flat face moved up by 48, so a sharp inside wall has no edge to
// meet in round the ball's foot. The shell is refused in words saying so;
// its message never says "the shell produced no solid" (only its detail
// keeps the kernel's own failure).

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/user_error.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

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

ShapePtr made(const std::string& feature, PrimitiveKind kind, const Frame& frame, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = kind;
  spec.frame = frame;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

Frame at(const gp_Pnt& origin) {
  Frame frame;
  frame.origin = origin;
  return frame;
}

// The one piece of a boolean, or null.
ShapePtr one_piece(BooleanOp op, const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(op, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

void test_grooved_ball() {
  ShapePtr body = one_piece(BooleanOp::Cut, made("F1", PrimitiveKind::Sphere, at(gp_Pnt(0, 0, 0)), 25.0, 0, 0),
                            made("F2", PrimitiveKind::Box, at(gp_Pnt(-26, -26, 15)), 52.0, 52.0, 25.0));
  // The groove along y: the frame's normal (x_axis x y_axis) is +y.
  Frame along_y;
  along_y.origin = gp_Pnt(0, -16, 13);
  along_y.x_axis = gp_Dir(0, 0, 1);
  along_y.y_axis = gp_Dir(1, 0, 0);
  body = one_piece(BooleanOp::Cut, body, made("F3", PrimitiveKind::Cylinder, along_y, 4.0, 0, 32.0));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = 2.4;
  ShapePtr result;
  try {
    result = shell("F4", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell of the grooved ball failed: %s\n", error.what());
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
  // Hollow at the middle and under the groove, the wall under the groove's
  // bottom (z = 9) down to 6.6, the bottom of the ball's wall.
  CHECK(!in_solid(wall, gp_Pnt(0, 0, 0)));
  CHECK(!in_solid(wall, gp_Pnt(0, 0, 6.0)));
  CHECK(in_solid(wall, gp_Pnt(0, 0, 7.5)));
  CHECK(!in_solid(wall, gp_Pnt(0, 0, 10.0)));
  CHECK(in_solid(wall, gp_Pnt(0, 0, -24.0)));
  CHECK(in_solid(wall, gp_Pnt(10, 0, 14.0)));
  // The exact cavity: the ball 2.4 smaller below z = 12.6, less the groove
  // grown by the wall.
  const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(22.6).Shape();
  const TopoDS_Shape above = BRepPrimAPI_MakeBox(gp_Pnt(-30, -30, 12.6), gp_Pnt(30, 30, 30)).Shape();
  const TopoDS_Shape grown =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, -18.4, 13), gp_Dir(0, 1, 0)), 6.4, 36.8).Shape();
  const TopoDS_Shape cavity = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(ball, above).Shape(), grown).Shape();
  const double expected = volume_of(cavity);
  const double measured = volume_of(body->occt()) - volume_of(wall);
  std::printf("grooved ball: cavity %.3f mm3, exact %.3f mm3\n", measured, expected);
  CHECK(expected > 0.0);
  CHECK(std::abs(measured - expected) < 1e-4 * expected);
}

void test_ball_hanging_below_a_half_torus() {
  ShapePtr body = one_piece(BooleanOp::Cut, made("F1", PrimitiveKind::Torus, at(gp_Pnt(0, 0, 0)), 1500.0, 400.0, 0),
                            made("F2", PrimitiveKind::Box, at(gp_Pnt(-2000, -2000, -401)), 4000.0, 4000.0, 401.0));
  body = one_piece(BooleanOp::Join, body, made("F3", PrimitiveKind::Sphere, at(gp_Pnt(1500, 0, 0)), 80.0, 0, 0));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = 48.0;
  std::string refusal;
  try {
    shell("F4", *body, spec);
  } catch (const std::exception& error) {
    refusal = error.what();
  }
  std::printf("ball below the half torus: %s\n", refusal.c_str());
  // The message the user reads; the placed error's detail after it also keeps
  // the kernel's own failure, by design.
  const std::string message = refusal.substr(0, refusal.find(kPlacedTail));
  CHECK(message.find("the faces that meet at an edge have inside walls that do not meet there at this "
                     "thickness, so the wall cannot keep that edge sharp") != std::string::npos);
  CHECK(message.find("produced no solid") == std::string::npos);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_stress_constructions) {
  test::guarded("test_grooved_ball", test::test_grooved_ball);
  test::guarded("test_ball_hanging_below_a_half_torus", test::test_ball_hanging_below_a_half_torus);
  if (test::failures == 0) {
    std::puts("test_shell_stress_constructions: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
