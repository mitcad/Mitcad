// SPDX-License-Identifier: MIT
// A drum with a ring of radial bores and small bosses on its top, shelled
// 2 mm inside with no face removed (a closed void) (mitcad#2968).
//
// The drum is 100 across and 120 high; 24 bores 6 across run radially from
// radius 30 out through its side at height 60, so that near their inner
// ends neighbouring bores are only about 1.85 mm apart, less than twice the
// wall; 7 bosses 3 across and 4 high stand on its top at radius 30, a
// quarter turn apart in all, thinner than twice the wall. The kernel's
// offset gives each bore its own tube of wall, 2 mm round it, and the
// tubes of neighbouring bores cross near their inner ends; the body less
// that offset was solid at the drum's centre, 30 mm from every bore (a
// wrong result passed with a note). The cavity is now the part of the
// crossing offset on the inside of all its faces: the walls of neighbouring
// bores merge where they cross, the bosses stay solid, and the centre is
// hollow. With one ring of bores the kernel's offset of the whole body
// succeeds, its faces crossing; the wall built on it lost the bosses: such
// an offset is now taken apart by the cavity as well.
//
// The shell: one valid solid, the centre hollow, the wall between two
// neighbouring bores near their inner ends solid, the bosses solid, the top
// and bottom walls 2 mm thick, and the cavity's volume that of the drum 4 mm
// smaller less the 24 tubes 10 across round the bores (each from 2 mm
// before the bore's end), less their overlaps.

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

constexpr double kPi = 3.14159265358979323846;
constexpr double kWall = 2.0;

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return std::abs(props.Mass());
}

int solids_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

bool in_solid(const TopoDS_Shape& shape, const gp_Pnt& point) {
  BRepClass3d_SolidClassifier classifier(shape, point, 1e-7);
  return classifier.State() == TopAbs_IN;
}

ShapePtr cylinder(const std::string& feature, const Frame& frame, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame = frame;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

// The one piece of a boolean, or null.
ShapePtr one_piece(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// The drum with its bores and bosses; null where a step gives other than
// one piece.
ShapePtr drum() {
  ShapePtr body = cylinder("F1", Frame(), 50.0, 120.0);
  for (int i = 0; i < 24 && body; ++i) {
    const double angle = i * kPi / 12.0;
    Frame frame;
    frame.origin = gp_Pnt(30.0 * std::cos(angle), 30.0 * std::sin(angle), 60.0);
    // The normal x_axis x y_axis runs out radially.
    frame.x_axis = gp_Dir(-std::sin(angle), std::cos(angle), 0.0);
    frame.y_axis = gp_Dir(0.0, 0.0, 1.0);
    body = one_piece(BooleanOp::Cut, *body, *cylinder("F" + std::to_string(2 + i), frame, 3.0, 25.0));
  }
  for (int i = 0; i < 7 && body; ++i) {
    const double angle = i * kPi / 12.0;
    Frame frame;
    frame.origin = gp_Pnt(30.0 * std::cos(angle), 30.0 * std::sin(angle), 120.0);
    body = one_piece(BooleanOp::Join, *body, *cylinder("F" + std::to_string(30 + i), frame, 1.5, 4.0));
  }
  return body;
}

void test_bored_drum_hollow_at_its_centre() {
  const ShapePtr body = drum();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = kWall;
  ShapePtr result;
  try {
    result = shell("F40", *body, spec);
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
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // The centre hollow, and the cavity up to 2 mm from the top and bottom.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 60.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 3.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 117.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 1.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 119.0)));
  // Between two neighbouring bores near their inner ends (0.92 mm from
  // each), where their walls merge.
  const double half = kPi / 24.0;
  CHECK(in_solid(wall, gp_Pnt(30.0 * std::cos(half), 30.0 * std::sin(half), 60.0)));
  // Further out, where the bores are more than twice the wall apart, the
  // cavity runs between them.
  CHECK(!in_solid(wall, gp_Pnt(45.0 * std::cos(half), 45.0 * std::sin(half), 60.0)));
  // In a bore, outside.
  CHECK(!in_solid(wall, gp_Pnt(40.0, 0.0, 60.0)));
  // The bosses solid.
  CHECK(in_solid(wall, gp_Pnt(30.0, 0.0, 122.0)));
  CHECK(in_solid(wall, gp_Pnt(30.0 * std::cos(6 * kPi / 12.0), 30.0 * std::sin(6 * kPi / 12.0), 122.0)));
  // The cavity: the drum 4 mm smaller (839 628 mm3) less the tubes round
  // the bores, each about 1 565 mm3, less the lens where two neighbouring
  // tubes overlap, each about 49 mm3: about 803 240 mm3. A wall built on
  // the kernel's crossing offset counts the 24 lenses against the cavity
  // (about 802 060 mm3), and its bosses come out wrong.
  const double cavity = volume_of(body->occt()) - volume_of(wall);
  std::printf("cavity %.1f mm3\n", cavity);
  CHECK(cavity > 802700.0);
  CHECK(cavity < 806000.0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_bored_drum) {
  test::guarded("test_bored_drum_hollow_at_its_centre", test::test_bored_drum_hollow_at_its_centre);
  if (test::failures == 0) {
    std::puts("test_shell_bored_drum: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
