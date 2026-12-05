// SPDX-License-Identifier: MIT
// A shell whose inside the geometry kernel's offset cannot build, failing
// with a text of its own (a map lookup that found nothing), and whose cavity
// cannot be built either, is refused in words, the kernel's text only in the
// detail (mitcad#2968: "shell: NCollection_DataMap::Find" reached the user).
//
// The stress corpus's peg (item S0085, its geometry rebuilt here): a
// cylinder of diameter 3, 4 tall, with a 0.36 square pad on its top turned
// 45 degrees, its outer corner 0.00001 inside the top's rim, and three holes
// of diameter 0.3, 1.2 deep, 0.45 apart along y through the top; hollowed
// 0.18 inside, no face removed. Where the shell builds (a kernel that can),
// it is one valid solid; where it fails, the error starts "shell failed; ".
// A second case below: a cavity that hollows nothing in a thick body.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepCheck_Analyzer.hxx>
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

ShapePtr only_piece(const BooleanResult& result) {
  CHECK(result.pieces.size() == 1);
  return result.pieces.empty() ? nullptr : result.pieces.front().shape;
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

void test_kernel_failure_in_words() {
  const ShapePtr body = peg();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = 0.18;
  try {
    const ShapePtr wall = shell("F9", *body, spec);
    CHECK(wall != nullptr);
    if (!wall) {
      return;
    }
    CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
    int solids = 0;
    for (TopExp_Explorer it(wall->occt(), TopAbs_SOLID); it.More(); it.Next()) {
      ++solids;
    }
    CHECK(solids == 1);
    std::puts("the shell built");
  } catch (const std::exception& error) {
    const std::string said = error.what();
    std::printf("refused: %s\n", said.c_str());
    CHECK(said.rfind("shell failed; ", 0) == 0);
    CHECK(said.find("NCollection") == std::string::npos || said.find("NCollection") > said.find("; "));
  }
}

// The stress corpus's tall cylinder (item S6722, rebuilt): 1200 across and
// 2400 tall, a 140 x 140 notch 600 deep centred on the top's rim at +y and
// three holes of diameter 120, 480 deep, 180 apart along y through the top,
// hollowed 72 inside, no face removed. Its cavity came out empty after thin
// parts were split off wrongly, and the shell said the wall fits under no
// face, which is false (the body is 1200 thick): where it fails, it says
// that the kernel cannot join the offsets, not that nothing can be hollowed.
void test_empty_cavity_of_a_thick_body() {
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
  ShellSpec spec;
  spec.inside = 72.0;
  try {
    const ShapePtr wall = shell("F9", *body, spec);
    CHECK(wall != nullptr && BRepCheck_Analyzer(wall->occt()).IsValid());
    std::puts("the shell built");
  } catch (const std::exception& error) {
    const std::string said = error.what();
    std::printf("refused: %s\n", said.c_str());
    CHECK(said.rfind("shell failed; ", 0) == 0);
    CHECK(said.find("nothing can be hollowed") == std::string::npos);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_kernel_text_in_words) {
  test::guarded("test_kernel_failure_in_words", test::test_kernel_failure_in_words);
  test::guarded("test_empty_cavity_of_a_thick_body", test::test_empty_cavity_of_a_thick_body);
  if (test::failures == 0) {
    std::puts("test_shell_kernel_text_in_words: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
