// SPDX-License-Identifier: MIT
// Closed Sharp shells of cylinders with three holes nearer each other than
// twice the wall, so that the holes' inside walls cross (mitcad#2968). The
// geometry kernel's own offset failed on both bodies ("shell:
// NCollection_DataMap::Find" reached the user), and their cavity could not
// be built or came out empty ("nothing can be hollowed", of a body 1200
// thick); both shells build since. Each must be one valid solid with one
// void of the exact volume: a shell that is refused, one without a void and
// one of another wall fail.
//
// The stress corpus's peg (item S0085, its geometry rebuilt here): a
// cylinder of diameter 3, 4 tall, with a 0.36 square pad on its top turned
// 45 degrees, its outer corner 0.00001 inside the top's rim, and three holes
// of diameter 0.3, 1.2 deep, 0.45 apart along y through the top; hollowed
// 0.18 inside, no face removed. The pad, twice the wall wide, stays solid.
//
// The stress corpus's tall cylinder (item S6722, rebuilt): 1200 across and
// 2400 tall, a 140 x 140 notch 600 deep centred on the top's rim at +y and
// three holes of diameter 120, 480 deep, 180 apart along y through the top,
// hollowed 72 inside, no face removed.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

ShapePtr only_piece(const BooleanResult& result) {
  CHECK(result.pieces.size() == 1);
  return result.pieces.empty() ? nullptr : result.pieces.front().shape;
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

// The area of three discs of `radius` in a row, `apart` between the
// neighbours' centres: neighbours overlap, the outer two do not.
double three_discs(double radius, double apart) {
  const double lens = 2.0 * radius * radius * std::acos(apart / (2.0 * radius)) -
                      0.5 * apart * std::sqrt(4.0 * radius * radius - apart * apart);
  return 3.0 * kPi * radius * radius - 2.0 * lens;
}

// The body shelled `wall` inside, no face removed: one valid solid with one
// void of the volume `cavity`, hollow at the first points, solid at the
// second ones.
void check_closed(const char* what, const Shape& body, double wall, double cavity, const std::vector<gp_Pnt>& hollow,
                  const std::vector<gp_Pnt>& solid) {
  ShellSpec spec;
  spec.inside = wall;
  ShapePtr shelled;
  try {
    shelled = shell("F9", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: refused: %s\n", what, error.what());
  }
  CHECK(shelled != nullptr);
  if (!shelled) {
    return;
  }
  const TopoDS_Shape& made = shelled->occt();
  CHECK(BRepCheck_Analyzer(made).IsValid());
  CHECK(count_of(made, TopAbs_SOLID) == 1);
  CHECK(count_of(made, TopAbs_SHELL) == 2);
  const double taken = volume(body) - volume(*shelled);
  std::printf("%s: cavity %.9g mm3, exact %.9g mm3\n", what, taken, cavity);
  for (const std::string& note : shelled->notes()) {
    std::printf("%s: note: %s\n", what, note.c_str());
  }
  CHECK_NEAR_TOL(taken, cavity, 1e-5);
  for (const gp_Pnt& point : hollow) {
    CHECK(!in_solid(made, point));
  }
  for (const gp_Pnt& point : solid) {
    CHECK(in_solid(made, point));
  }
}

ShapePtr peg() {
  PrimitiveSpec body;
  body.feature = "F1";
  body.kind = PrimitiveKind::Cylinder;
  body.a = 1.5;
  body.c = 4.0;
  ShapePtr peg = primitive(body);
  // The pad: a square 0.36 wide centred at (1.5 - 0.00001 - 0.18 sqrt 2, 0)
  // on the top, turned 45 degrees, so that its +x corner lies 0.00001
  // inside the rim.
  const double half_diagonal = 0.18 * std::sqrt(2.0);
  const double centre = 1.5 - 0.00001 - half_diagonal;
  PrimitiveSpec pad;
  pad.feature = "F2";
  pad.kind = PrimitiveKind::Box;
  pad.frame.origin = gp_Pnt(centre, -half_diagonal, 4.0);
  pad.frame.x_axis = gp_Dir(1.0, 1.0, 0.0);
  pad.frame.y_axis = gp_Dir(-1.0, 1.0, 0.0);
  pad.a = 0.36;
  pad.b = 0.36;
  pad.c = 0.36;
  const ShapePtr square = primitive(pad);
  peg = only_piece(boolean(BooleanOp::Join, {peg.get()}, *square));
  for (int k = 0; k < 3 && peg; ++k) {
    PrimitiveSpec hole;
    hole.feature = "F" + std::to_string(5 + k);
    hole.kind = PrimitiveKind::Cylinder;
    hole.frame.origin = gp_Pnt(0.0, -0.45 + 0.45 * k, 2.8);
    hole.a = 0.15;
    hole.c = 1.2;
    const ShapePtr tool = primitive(hole);
    peg = only_piece(boolean(BooleanOp::Cut, {peg.get()}, *tool));
  }
  return peg;
}

void test_peg_with_a_pad_and_three_holes() {
  const ShapePtr body = peg();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  // The cylinder of 1.32 from z = 0.18 to 3.82 less the holes grown to 0.33
  // from z = 2.62 up.
  const double cavity = kPi * 1.32 * 1.32 * 3.64 - three_discs(0.33, 0.45) * 1.2;
  check_closed("the peg", *body, 0.18, cavity,
               {gp_Pnt(0.0, 0.0, 1.0), gp_Pnt(-0.9, 0.0, 3.7), gp_Pnt(1.0, 0.0, 3.7)},
               // The bottom, the side, under a hole, beside it, between two,
               // the top and the pad.
               {gp_Pnt(0.0, 0.0, 0.09), gp_Pnt(0.0, 1.41, 2.0), gp_Pnt(0.0, 0.0, 2.7), gp_Pnt(0.24, 0.0, 3.3),
                gp_Pnt(0.0, 0.225, 3.3), gp_Pnt(-0.9, 0.0, 3.91), gp_Pnt(1.245, 0.0, 4.18)});
}

void test_thick_drum_with_a_notch_and_three_holes() {
  PrimitiveSpec drum;
  drum.feature = "F1";
  drum.kind = PrimitiveKind::Cylinder;
  drum.a = 600.0;
  drum.c = 2400.0;
  ShapePtr body = primitive(drum);
  PrimitiveSpec notch;
  notch.feature = "F2";
  notch.kind = PrimitiveKind::Box;
  notch.frame.origin = gp_Pnt(-70.0, 530.0, 1800.0);
  notch.a = 140.0;
  notch.b = 140.0;
  notch.c = 600.0;
  body = only_piece(boolean(BooleanOp::Cut, {body.get()}, *primitive(notch)));
  for (int k = 0; k < 3 && body; ++k) {
    PrimitiveSpec hole;
    hole.feature = "F" + std::to_string(3 + k);
    hole.kind = PrimitiveKind::Cylinder;
    hole.frame.origin = gp_Pnt(0.0, -180.0 + 180.0 * k, 1920.0);
    hole.a = 60.0;
    hole.c = 480.0;
    body = only_piece(boolean(BooleanOp::Cut, {body.get()}, *primitive(hole)));
  }
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  // The cylinder of 528 from z = 72 to 2328 less the holes grown to 132
  // from z = 1848 up, less the notch grown to |x| < 142, y > 458 from
  // z = 1728 up.
  const double beside_notch =
      142.0 * std::sqrt(528.0 * 528.0 - 142.0 * 142.0) + 528.0 * 528.0 * std::asin(142.0 / 528.0) - 284.0 * 458.0;
  const double cavity =
      kPi * 528.0 * 528.0 * 2256.0 - three_discs(132.0, 180.0) * 480.0 - beside_notch * 600.0;
  check_closed("the drum", *body, 72.0, cavity,
               {gp_Pnt(0.0, 0.0, 1000.0), gp_Pnt(-300.0, 0.0, 2300.0), gp_Pnt(0.0, 400.0, 2300.0)},
               // The bottom, the side, under a hole, beside it, between two,
               // behind the notch, under it and the top.
               {gp_Pnt(0.0, 0.0, 36.0), gp_Pnt(564.0, 0.0, 1000.0), gp_Pnt(0.0, 0.0, 1884.0),
                gp_Pnt(96.0, 0.0, 2100.0), gp_Pnt(0.0, 90.0, 2100.0), gp_Pnt(0.0, 494.0, 2100.0),
                gp_Pnt(0.0, 510.0, 1764.0), gp_Pnt(-300.0, 0.0, 2364.0)});
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_hole_walls_crossing_closed) {
  test::guarded("test_peg_with_a_pad_and_three_holes", test::test_peg_with_a_pad_and_three_holes);
  test::guarded("test_thick_drum_with_a_notch_and_three_holes", test::test_thick_drum_with_a_notch_and_three_holes);
  if (test::failures == 0) {
    std::puts("test_shell_hole_walls_crossing_closed: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
