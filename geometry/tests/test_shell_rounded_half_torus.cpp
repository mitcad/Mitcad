// SPDX-License-Identifier: MIT
// The Rounded closed shell of half a torus with a ball hanging below its flat
// face (mitcad#4448, follow-up of mitcad#4369; the geometry rebuilt here from
// the stress corpus items' description, not their files).
//
// Half a torus (centre circle 3000 across, tube 800, the part above z = 0)
// with a ball 160 across centred on its flat face on the centre circle, so
// that half the ball hangs below the flat, hollowed 48 inside with rounded
// joins. The flat face meets the torus along two circles apart (radius 1100
// and 1900); before port patch 4448 the kernel's arc-join offset gave the
// moved flat face only the outer one's piece, the moved torus ended at its
// old inner rim and the offset was invalid.
//
// The wall is one valid solid whose cavity is exactly the set of points 48
// or more inside the body:
// - above z = 48, the tube 704 across (Pappus: the circle's segment above
//   the chord 48 over its centre, turned round the z axis at radius 1500);
// - the ball 32 in radius below the flat (the ball's own cavity);
// - between, round the ball's vertical axis, the points 48 or more from the
//   circle where the ball meets the flat: the radius 80 - sqrt(48^2 - z^2)
//   at height z (the rolling ball's wall round the ball's foot).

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

void test_rounded_shell_of_a_half_torus_with_a_ball_below() {
  const double kPi = std::acos(-1.0);
  const double big = 1500.0;
  const double tube = 400.0;
  const double ball = 80.0;
  const double wall = 48.0;
  ShapePtr body = one_piece(BooleanOp::Cut, made("F1", PrimitiveKind::Torus, at(gp_Pnt(0, 0, 0)), big, tube, 0),
                            made("F2", PrimitiveKind::Box, at(gp_Pnt(-2000, -2000, -401)), 4000.0, 4000.0, 401.0));
  body = one_piece(BooleanOp::Join, body, made("F3", PrimitiveKind::Sphere, at(gp_Pnt(big, 0, 0)), ball, 0, 0));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const double body_volume = kPi * kPi * tube * tube * big + 2.0 / 3.0 * kPi * ball * ball * ball;
  CHECK(std::abs(volume_of(body->occt()) - body_volume) <= 1e-7 * body_volume);
  ShellSpec spec;
  spec.inside = wall;
  spec.rounded = true;
  ShapePtr result;
  try {
    result = shell("F4", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the rounded shell of the half torus with the ball failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& shelled = result->occt();
  CHECK(BRepCheck_Analyzer(shelled).IsValid());
  CHECK(count_of(shelled, TopAbs_SOLID) == 1);
  CHECK(count_of(shelled, TopAbs_SHELL) == 2);
  // The exact cavity (see the head of the file).
  const double a = tube - wall;
  const double segment = a * a * std::acos(wall / a) - wall * std::sqrt(a * a - wall * wall);
  const double inner = ball - wall;
  const double foot = ball * ball * wall + wall * wall * wall - wall * wall * wall / 3.0 -
                      2.0 * ball * (0.25 * kPi * wall * wall);
  const double cavity = 2.0 * kPi * big * segment + 2.0 / 3.0 * kPi * inner * inner * inner + kPi * foot;
  const double measured = volume_of(body->occt()) - volume_of(shelled);
  std::printf("rounded half torus with a ball below: cavity %.1f mm3, exact %.1f mm3\n", measured, cavity);
  // The ball's own cavity and the wall round its foot are about 2.3e-4 of
  // the cavity: a wall that left the ball solid is far off.
  CHECK(std::abs(measured - cavity) <= 1e-5 * cavity);
  // Hollow inside the ball and round its foot, the wall beside it; the wall
  // along the flat face away from the ball, under the torus, beside both
  // circles where the flat face meets the torus; hollow in the tube.
  CHECK(!in_solid(shelled, gp_Pnt(big, 0, -10)));
  CHECK(in_solid(shelled, gp_Pnt(big, 0, -50)));
  CHECK(!in_solid(shelled, gp_Pnt(big, 0, 24)));
  CHECK(in_solid(shelled, gp_Pnt(big + 60, 0, 24)));
  CHECK(in_solid(shelled, gp_Pnt(big - 300, 0, 30)));
  CHECK(in_solid(shelled, gp_Pnt(big, 0, 370)));
  CHECK(in_solid(shelled, gp_Pnt(big - 370, 0, 60)));
  CHECK(in_solid(shelled, gp_Pnt(big + 370, 0, 60)));
  CHECK(!in_solid(shelled, gp_Pnt(big - 330, 0, 60)));
  CHECK(!in_solid(shelled, gp_Pnt(big + 330, 0, 60)));
  CHECK(!in_solid(shelled, gp_Pnt(-big, 0, 200)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_rounded_half_torus) {
  test::guarded("test_rounded_shell_of_a_half_torus_with_a_ball_below",
                test::test_rounded_shell_of_a_half_torus_with_a_ball_below);
  if (test::failures == 0) {
    std::puts("test_shell_rounded_half_torus: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
