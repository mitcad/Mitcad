// SPDX-License-Identifier: MIT
// Two pipes of one plane joined, shelled 2 mm inside with their three ends
// open, Sharp (mitcad#2770, GitHub mitcad/Mitcad#829).
//
// The body, as the reported design builds it: a pipe of 25.4 mm along a line
// of the XY plane (Pipe1), and a second pipe along a line that ends on the
// first's axis (Pipe2), joined to it; the lines meet at about 88 degrees.
// With equal sizes the two cylinders touch each other at two points of
// their intersection, above and below the plane of the axes, where the end
// of the branch's cylinder meets the first one too: the crease between them
// is two half ellipses joined at those points, concave between them and
// fading to tangent at both ends. Its inside of the wall is the same
// construction 2 mm smaller, whose cylinders touch at two points again.
// Before port patch 2770 the kernel's offset left the wall open there (the
// shell failed: the offset faces do not close up), and the cavity could not
// be built either. With the branch 25.146 mm (the reporter's control) the
// crease is one closed curve, concave all round, and the shell was built.
//
// Each wall: one valid solid with one shell (the bore connected through the
// junction), the three ends open, the outside of both pipes as it was
// (25.4 mm across, nothing beyond it), 2 mm thick (a point 1 mm under the
// outside in the wall, one 3 mm under it in the bore, along both pipes and
// above and below the junction where the cylinders touch), and its volume
// that of the body less the bore: the same two pipes 4 mm narrower joined.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/path_sweep.hpp"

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

// One valid solid whose shells are closed.
bool closed_solid(const TopoDS_Shape& shape) {
  for (TopExp_Explorer shell(shape, TopAbs_SHELL); shell.More(); shell.Next()) {
    if (!BRep_Tool::IsClosed(shell.Current())) {
      return false;
    }
  }
  return count_of(shape, TopAbs_SOLID) == 1 && BRepCheck_Analyzer(shape).IsValid();
}

bool holds_face_starting(const Shape& shape, const std::string& start) {
  for (int f = 0; f < shape.face_count(); ++f) {
    for (const std::string& name : shape.face_names(f)) {
      if (name.compare(0, start.size(), start) == 0) {
        return true;
      }
    }
  }
  return false;
}

constexpr double kSize = 25.4;
constexpr double kWall = 2.0;

// The reported sketch's lines: Pipe1 from a to b, Pipe2 from c to d, d on
// the line from a to b.
const gp_Pnt kA(-25.90136263869708, -48.18697185973326, 0.0);
const gp_Pnt kB(50.674343499648, 44.227877227911804, 0.0);
const gp_Pnt kC(68.77622115599087, -44.256958947500934, 0.0);
const gp_Pnt kD(16.09684492836695, 2.4982677546394996, 0.0);

ModelCurve line(const gp_Pnt& from, const gp_Pnt& to) {
  ModelCurve curve;
  curve.kind = ModelCurveKind::Line;
  curve.start = from;
  curve.end = to;
  return curve;
}

ShapePtr pipe_along(const std::string& feature, const char* curve, const gp_Pnt& from, const gp_Pnt& to,
                    double size) {
  PipeSpec spec;
  spec.feature = feature;
  spec.path = {{curve, line(from, to)}};
  spec.size = size;
  return pipe(spec);
}

// Pipe1 of `size1` joined with Pipe2 of `size2`; null where the join gives
// other than one piece.
ShapePtr joined(double size1, double size2) {
  const ShapePtr first = pipe_along("F2", "c1", kA, kB, size1);
  const ShapePtr second = pipe_along("F3", "c4", kC, kD, size2);
  const BooleanResult result = boolean(BooleanOp::Join, {first.get()}, *second);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The point `along` mm from `from` towards `to`, `up` mm above the plane.
gp_Pnt at(const gp_Pnt& from, const gp_Pnt& to, double along, double up) {
  const gp_Vec direction = gp_Vec(from, to).Normalized();
  return from.Translated(direction * along + gp_Vec(0.0, 0.0, up));
}

void check_wall(const char* label, double size2, bool rounded = false) {
  const ShapePtr body = joined(kSize, size2);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.faces = {"F2:start", "F2:end", "F3:start"};
  spec.inside = kWall;
  spec.rounded = rounded;
  spec.tangent_chain = true;
  ShapePtr result;
  try {
    result = shell("F4", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: the shell failed: %s\n", label, error.what());
    CHECK(false);
    return;
  }
  CHECK(result != nullptr);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(closed_solid(wall));
  // The bore connected through the junction: the wall is one shell.
  CHECK(count_of(wall, TopAbs_SHELL) == 1);
  CHECK(holds_face_starting(*result, "F4:offset("));
  for (const std::string& note : result->notes()) {
    std::fprintf(stderr, "%s: note: %s\n", label, note.c_str());
  }
  // The outside as it was: 25.4 mm across the plane of the axes.
  Bnd_Box box;
  BRepBndLib::AddOptimal(wall, box, false, false);
  double x0, y0, z0, x1, y1, z1;
  box.Get(x0, y0, z0, x1, y1, z1);
  CHECK_NEAR_TOL(z0, -kSize / 2.0, 1e-6);
  CHECK_NEAR_TOL(z1, kSize / 2.0, 1e-6);
  // The three ends open, the bore through the junction.
  CHECK(!in_solid(wall, at(kA, kB, 0.5, 0.0)));
  CHECK(!in_solid(wall, at(kB, kA, 0.5, 0.0)));
  CHECK(!in_solid(wall, at(kC, kD, 0.5, 0.0)));
  CHECK(!in_solid(wall, kD));
  // 2 mm thick: along both pipes, and above and below the junction, where
  // the cylinders touch (the branch's top and bottom line ends there).
  const double top1 = kSize / 2.0;
  const double top2 = size2 / 2.0;
  for (const double sign : {1.0, -1.0}) {
    CHECK(in_solid(wall, at(kA, kB, 30.0, sign * (top1 - 1.0))));
    CHECK(!in_solid(wall, at(kA, kB, 30.0, sign * (top1 - 3.0))));
    CHECK(!in_solid(wall, at(kA, kB, 30.0, sign * (top1 + 0.01))));
    CHECK(in_solid(wall, at(kA, kB, 100.0, sign * (top1 - 1.0))));
    CHECK(!in_solid(wall, at(kA, kB, 100.0, sign * (top1 - 3.0))));
    CHECK(in_solid(wall, at(kC, kD, 20.0, sign * (top2 - 1.0))));
    CHECK(!in_solid(wall, at(kC, kD, 20.0, sign * (top2 - 3.0))));
    CHECK(!in_solid(wall, at(kC, kD, 20.0, sign * (top2 + 0.01))));
    CHECK(in_solid(wall, kD.Translated(gp_Vec(0.0, 0.0, sign * (top1 - 1.0)))));
    CHECK(!in_solid(wall, kD.Translated(gp_Vec(0.0, 0.0, sign * (top1 - 3.0)))));
    CHECK(!in_solid(wall, kD.Translated(gp_Vec(0.0, 0.0, sign * (top1 + 0.01)))));
  }
  // The body less the bore: the same pipes 4 mm narrower, joined.
  const ShapePtr bore = joined(kSize - 2.0 * kWall, size2 - 2.0 * kWall);
  CHECK(bore != nullptr);
  if (bore) {
    const double expected = volume_of(body->occt()) - volume_of(bore->occt());
    const double built = volume_of(wall);
    std::printf("%s: wall %.6f, body less the bore %.6f\n", label, built, expected);
    if (!rounded) {
      CHECK_NEAR_TOL(built, expected, 1e-5);
    } else {
      // Rounded: the inside corner along the crease (its two halves about
      // 49 mm each) rounded to the wall's thickness, less than the sharp
      // corner by at most 1 mm3 per mm of the crease.
      CHECK(built < expected - 1.0);
      CHECK(built > expected - 100.0);
    }
  }
}

void test_equal_pipes_shelled_sharp_inside() { check_wall("equal sizes", kSize); }

void test_smaller_branch_shelled_sharp_inside() { check_wall("smaller branch", 25.146); }

// Rounded (mitcad#2850): the offset cylinders touch at the two points where
// the pipes touch, and each rounding along the crease ends there in a point
// (port patch 2850); before, the offset shell was left open there and the
// shell failed.
void test_equal_pipes_shelled_rounded_inside() { check_wall("equal sizes, rounded", kSize, true); }

void test_smaller_branch_shelled_rounded_inside() { check_wall("smaller branch, rounded", 25.146, true); }

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_equal_pipes_joined) {
  test::guarded("test_equal_pipes_shelled_sharp_inside", test::test_equal_pipes_shelled_sharp_inside);
  test::guarded("test_smaller_branch_shelled_sharp_inside", test::test_smaller_branch_shelled_sharp_inside);
  test::guarded("test_equal_pipes_shelled_rounded_inside", test::test_equal_pipes_shelled_rounded_inside);
  test::guarded("test_smaller_branch_shelled_rounded_inside", test::test_smaller_branch_shelled_rounded_inside);
  if (test::failures == 0) {
    std::puts("test_shell_equal_pipes_joined: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
