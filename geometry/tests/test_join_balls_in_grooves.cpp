// SPDX-License-Identifier: MIT
// The balls of a bearing joined to its rings (mitcad#6209). A ball of radius
// 2.21 runs in the groove of an inner and an outer ring, a torus of the same
// minor radius about the bearing's axis (major radius 11.75), and touches
// each along an arc: no material in common, no face shared. The kernel's
// join worked the arc out as a section of two surfaces tangent along it;
// for a ball turned 45 degrees about the axis it joined the corners of the
// two arcs into one, and the pattern of eight balls failed.
//
// The rings as in the reported part, rebuilt here: 9 wide, from 7.5 to
// 10.271 and from 13.229 to 16 about the x axis, the groove at x = 4.5.
// Joined with eight balls, at one place and all at once: the rings as they
// were, their faces and names, and eight balls. A ball that reaches 0.5 mm
// into a ring is the kernel's join as before, and a ball that touches
// nothing leaves the rings untouched.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <GProp_GProps.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"

using namespace mitcad::geometry;

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr double kBall = 2.21;
constexpr double kMiddle = 11.75; // the groove's middle circle
constexpr double kGroove = 4.5;   // its place along the axis
constexpr double kWidth = 9.0;
constexpr int kBalls = 8;

const gp_Dir kAlong(1.0, 0.0, 0.0);

double volume(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

ShapePtr named(const TopoDS_Shape& shape, const std::string& prefix) {
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    names.push_back({it.Current(), {prefix + ":f" + std::to_string(k++)}});
  }
  return std::make_shared<Shape>(shape, names);
}

// A ring about the x axis from radius `inner` to `outer` with the groove.
ShapePtr ring(double inner, double outer, const std::string& prefix) {
  const gp_Ax2 start(gp_Pnt(0.0, 0.0, 0.0), kAlong);
  const TopoDS_Shape bore = BRepPrimAPI_MakeCylinder(start, inner, kWidth).Shape();
  const TopoDS_Shape disc = BRepPrimAPI_MakeCylinder(start, outer, kWidth).Shape();
  const TopoDS_Shape torus =
      BRepPrimAPI_MakeTorus(gp_Ax2(gp_Pnt(kGroove, 0.0, 0.0), kAlong), kMiddle, kBall).Shape();
  const TopoDS_Shape tube = BRepAlgoAPI_Cut(disc, bore).Shape();
  TopExp_Explorer solid(BRepAlgoAPI_Cut(tube, torus).Shape(), TopAbs_SOLID);
  CHECK(solid.More());
  return named(solid.Current(), prefix);
}

// The ball `k` eighths of a turn round the axis, of `radius`, `out` farther
// from the axis than the groove's middle.
TopoDS_Shape ball(int k, double radius = kBall, double out = 0.0) {
  const TopoDS_Shape first =
      BRepPrimAPI_MakeSphere(gp_Ax2(gp_Pnt(kGroove, kMiddle + out, 0.0), kAlong), radius).Shape();
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), kAlong), 2.0 * kPi * k / kBalls);
  return BRepBuilderAPI_Transform(first, turn, true).Shape();
}

ShapePtr balls(int from, int to) {
  BRep_Builder builder;
  TopoDS_Compound all;
  builder.MakeCompound(all);
  for (int k = from; k < to; ++k) {
    builder.Add(all, ball(k));
  }
  return named(all, "B" + std::to_string(from));
}

// The rings as they were and `count` whole balls.
void check_apart(const char* what, const BooleanResult& result, const std::vector<ShapePtr>& rings, std::size_t count) {
  std::printf("balls in grooves: %s: %zu pieces\n", what, result.pieces.size());
  CHECK(result.touched == std::vector<bool>(rings.size(), true));
  CHECK(result.pieces.size() == rings.size() + count);
  std::size_t apart = 0;
  std::vector<bool> kept(rings.size(), false);
  for (const BooleanPiece& piece : result.pieces) {
    if (piece.sources.empty()) {
      ++apart;
      CHECK(piece.shape->face_count() == 1);
      CHECK_NEAR_TOL(volume(piece.shape->occt()), 4.0 / 3.0 * kPi * kBall * kBall * kBall, 1.0e-9);
      continue;
    }
    CHECK(piece.sources.size() == 1);
    const std::size_t at = piece.sources.front();
    const Shape& before = *rings[at];
    kept[at] = true;
    CHECK(piece.shape->face_count() == before.face_count());
    CHECK_NEAR_TOL(volume(piece.shape->occt()), volume(before.occt()), 1.0e-12);
    for (int f = 0; f < before.face_count(); ++f) {
      CHECK(piece.shape->find_faces(before.face_names(f).front()).size() == 1);
    }
  }
  CHECK(apart == count);
  CHECK(kept == std::vector<bool>(rings.size(), true));
}

void test_balls_stay_beside_the_rings() {
  const std::vector<ShapePtr> rings{ring(7.5, 10.271, "I"), ring(13.229, 16.0, "O")};
  const std::vector<const Shape*> targets{rings[0].get(), rings[1].get()};
  for (int k = 0; k < kBalls; ++k) {
    const ShapePtr one = named(ball(k), "B");
    check_apart(("the ball at " + std::to_string(k) + "/8 turn").c_str(), boolean(BooleanOp::Join, targets, *one),
                rings, 1);
  }
  check_apart("seven at once", boolean(BooleanOp::Join, targets, *balls(1, kBalls)), rings, kBalls - 1);
  check_apart("seven at once within 0.01 mm", boolean(BooleanOp::Join, targets, *balls(1, kBalls), 0.01), rings,
              kBalls - 1);
}

void test_other_balls_are_the_kernels_join() {
  const ShapePtr outer = ring(13.229, 16.0, "O");
  // 0.5 mm into the outer ring: one body with it.
  const ShapePtr deeper = named(ball(0, kBall, 0.5), "B");
  const BooleanResult joined = boolean(BooleanOp::Join, {outer.get()}, *deeper);
  CHECK(joined.touched == std::vector<bool>{true});
  CHECK(joined.pieces.size() == 1);
  if (joined.pieces.size() == 1) {
    CHECK(joined.pieces.front().sources.size() == 1);
    CHECK(volume(joined.pieces.front().shape->occt()) > volume(outer->occt()) + 1.0);
  }
  // Half as thick as the groove: it touches nothing.
  const ShapePtr loose = named(ball(0, 0.5 * kBall), "B");
  CHECK(boolean(BooleanOp::Join, {outer.get()}, *loose).touched == std::vector<bool>{false});
}

} // namespace

MITCAD_BUNDLED_TEST(join_balls_in_grooves) {
  test::guarded("test_balls_stay_beside_the_rings", test_balls_stay_beside_the_rings);
  test::guarded("test_other_balls_are_the_kernels_join", test_other_balls_are_the_kernels_join);
  return test::failures == 0 ? 0 : 1;
}
