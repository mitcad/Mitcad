// SPDX-License-Identifier: MIT
// The shared union (unite: Combine Join) of bodies with a ring-shaped face
// over the line where a pipe's surface closes (mitcad#7449). The bead of a
// fillet weld round a pipe branch has such a face on the main pipe. OCCT's
// union of the branch and the bead was right, but its face merge moved the
// ring's outer outline by a turn, away from its inner one, on edges the union
// as made shares; the merged union was refused, and the one as made then too
// ("a face with wires that do not lie inside each other").
//
// A main pipe of radius 70 along x, a branch of radius 53 standing on it
// along y, and a collar of radius 57 round the branch, fitted to both. The
// main pipe's surface closes along its top line, y = 70 and z = 0, which runs
// across the branch's foot and the collar's. The branch and the collar stand
// on one axis, or 0.5 mm to either side of the line: the merge moves an
// outline by where its middle lies, so the ring's two outlines are then on
// different sides.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/query.hpp"

namespace {

namespace g = mitcad::geometry;

// A cylinder along x round the origin, 160 long.
g::ShapePtr main_pipe() {
  g::Frame frame;
  frame.origin = gp_Pnt(-80.0, 0.0, 0.0);
  frame.x_axis = gp_Dir(0.0, 1.0, 0.0);
  frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
  return g::primitive({"F1", frame, g::PrimitiveKind::Cylinder, 70.0, 0.0, 160.0});
}

// A cylinder along y from the main pipe's axis, its own axis at `z`.
g::ShapePtr standing(const char* feature, double radius, double z, double height) {
  g::Frame frame;
  frame.origin = gp_Pnt(0.0, 0.0, z);
  frame.x_axis = gp_Dir(0.0, 0.0, 1.0);
  frame.y_axis = gp_Dir(1.0, 0.0, 0.0);
  return g::primitive({feature, frame, g::PrimitiveKind::Cylinder, radius, 0.0, height});
}

// `body` less `tool`, one piece.
g::ShapePtr less(const g::Shape& body, const g::Shape& tool) {
  const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&body}, tool);
  CHECK(cut.pieces.size() == 1);
  return cut.pieces.size() == 1 ? cut.pieces.front().shape : nullptr;
}

int solidCount(const g::Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The bodies, which only touch, united: one valid solid of all their volumes.
void check_united(const char* what, const std::vector<const g::Shape*>& bodies) {
  double sum = 0.0;
  for (const g::Shape* body : bodies) {
    sum += g::volume(*body);
  }
  const g::ShapePtr united = g::unite(bodies);
  CHECK(united != nullptr);
  if (!united) {
    return;
  }
  const double volume = g::volume(*united);
  std::printf("union ring over seam: %s: %d solids, %d faces, %.6f mm3 of %.6f\n", what, solidCount(*united),
              united->face_count(), volume, sum);
  CHECK(solidCount(*united) == 1);
  CHECK(BRepCheck_Analyzer(united->occt()).IsValid());
  CHECK(std::abs(volume - sum) <= 1.0e-7 * sum);
}

void test_a_collar_round_a_branch(double branch_z, double collar_z) {
  std::printf("union ring over seam: the branch at z = %.1f, the collar at z = %.1f\n", branch_z, collar_z);
  const g::ShapePtr pipe = main_pipe();
  const g::ShapePtr branch = less(*standing("F2", 53.0, branch_z, 150.0), *pipe);
  if (!branch) {
    return;
  }
  // Cut by copies, as a weld's bead is.
  const g::ShapePtr round = less(*standing("F3", 57.0, collar_z, 75.0), *g::own_surfaces(*branch));
  const g::ShapePtr collar = round ? less(*round, *g::own_surfaces(*pipe)) : nullptr;
  if (!collar) {
    return;
  }
  check_united("branch and collar", {branch.get(), collar.get()});
  check_united("collar and branch", {collar.get(), branch.get()});
  check_united("main pipe and collar", {pipe.get(), collar.get()});
  check_united("all three", {pipe.get(), branch.get(), collar.get()});
}

} // namespace

MITCAD_BUNDLED_TEST(union_ring_over_seam) {
  test_a_collar_round_a_branch(0.0, 0.0);
  test_a_collar_round_a_branch(-0.5, 0.5);
  test_a_collar_round_a_branch(0.5, -0.5);
  return test::failures == 0 ? 0 : 1;
}
