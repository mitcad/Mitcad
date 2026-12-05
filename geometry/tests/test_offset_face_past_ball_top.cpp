// SPDX-License-Identifier: MIT
// Offset Face of a ball's flat cap moved out past the ball's top
// (mitcad#2968).
//
// A ball 50 across about the origin with its top cut away at Z = 15 (a flat
// 40 across). The flat moved out 16 mm would lie at Z = 31, 6 mm past the
// ball's top (Z = 25): the ball cannot be extended to meet it there, and the
// geometry kernel's offset built no solid. Refused in words, saying so. The
// flat moved out 8 mm (Z = 23, below the top) is built: the flat there, the
// ball under it.

#include <cstdio>
#include <exception>
#include <string>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

ShapePtr cut_ball() {
  PrimitiveSpec ball;
  ball.feature = "F1";
  ball.kind = PrimitiveKind::Sphere;
  ball.a = 25.0;
  PrimitiveSpec cutter;
  cutter.feature = "F2";
  cutter.kind = PrimitiveKind::Box;
  cutter.frame.origin = gp_Pnt(-26.0, -26.0, 15.0);
  cutter.a = 52.0;
  cutter.b = 52.0;
  cutter.c = 25.0;
  const BooleanResult cut = boolean(BooleanOp::Cut, {primitive(ball).get()}, *primitive(cutter));
  return cut.pieces.size() == 1 ? cut.pieces.front().shape : nullptr;
}

void test_past_the_top_refused_in_words() {
  const ShapePtr body = cut_ball();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  std::string refusal;
  try {
    offset_faces("F3", *body, {"F2:bottom"}, 16.0);
  } catch (const std::exception& error) {
    refusal = error.what();
  }
  std::printf("refused: %s\n", refusal.c_str());
  CHECK(refusal.find("moved that far, the face would lie beyond the end of the round face beside it, which "
                     "cannot be extended to meet it there") != std::string::npos);
}

void test_below_the_top_built() {
  const ShapePtr body = cut_ball();
  if (!body) {
    return;
  }
  ShapePtr moved;
  try {
    moved = offset_faces("F3", *body, {"F2:bottom"}, 8.0);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the offset failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(moved != nullptr);
  if (!moved) {
    return;
  }
  const TopoDS_Shape& solid = moved->occt();
  CHECK(BRepCheck_Analyzer(solid).IsValid());
  CHECK(in_solid(solid, gp_Pnt(0.0, 0.0, 22.9)));
  CHECK(!in_solid(solid, gp_Pnt(0.0, 0.0, 23.1)));
  CHECK(in_solid(solid, gp_Pnt(0.0, 0.0, -24.0)));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(offset_face_past_ball_top) {
  test::guarded("test_past_the_top_refused_in_words", test::test_past_the_top_refused_in_words);
  test::guarded("test_below_the_top_built", test::test_below_the_top_built);
  if (test::failures == 0) {
    std::puts("test_offset_face_past_ball_top: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
