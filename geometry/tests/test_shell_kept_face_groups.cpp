// SPDX-License-Identifier: MIT
// Shell with faces removed whose faces left fall apart into groups once the
// removed faces are gone (mitcad#2968; the stress corpus's commonest shell
// refusal, "the body's faces are not connected"): blind holes cut into the
// removed top share no edge with the block's sides. The geometry kernel
// refuses such a wall as a whole; Shell builds each group's wall on its own
// (the other groups' faces put aside, port patch 3991), joins the walls and
// keeps them within the body.
//
// - A block 60 x 40 x 25 with a blind hole 4.8 across, 12.5 deep, its side
//   0.00001 from the block's side, shelled 2 inside with the top removed:
//   one valid solid, the block's walls 2 and a wall 2 round the hole and
//   under its floor, merged with the side wall. Its volume is the exact
//   construction's: the body's part within the block's walls (the block less
//   the box 2 inside its sides and bottom) or within 2 of the hole (the
//   cylinder 2 wider than the hole from 2 under its floor up).
// - A block 2400 x 1600 x 1000 with three blind holes 160 across, 400 deep,
//   their axes 1040 from the top's centre toward -x and 240 apart, shelled 80
//   inside with the top removed (the stress corpus's item): the holes' walls
//   reach each other and the block's side wall; one valid solid, the exact
//   construction's volume.
// - A block with a blind hole in the middle of its top, shelled so with the
//   cavity's recovery refused (MITCAD_TEST_OCCT_REFUSES=shell cavity): the
//   hole's wall hangs from the opening without meeting the block's walls,
//   and the shell refuses in words, the body would come apart into separate
//   pieces.
// - Bosses standing on the removed face (mitcad#3991): the boss's wall ends
//   on the removed face's plane inside the boss's rim, a hole of that face
//   (port patch 3991 builds that end). A pin 4.8 across, 10 tall on the
//   block's removed top beside its side: one valid solid, the exact
//   construction's volume (the block's walls and the pin less the cylinder
//   2 narrower up to 2 under its top). A pin in the middle of the top: its
//   wall meets no other, refused in words as separate pieces. The upper half
//   of a torus with a boss hanging from its removed flat face beside the
//   face's outer edge (the stress corpus's item): one valid solid, the
//   exact volume of the two walls.
// - Blind holes and a square notch across the removed top's edge
//   (mitcad#4139, the stress corpus's items): one valid solid, the exact
//   construction's volume, the block's wall following the notch.

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <string>
#include <utility>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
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

ShapePtr box(const std::string& feature, const gp_Pnt& corner, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Box;
  spec.frame.origin = corner;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

// A cylinder standing on `base` along z.
ShapePtr cylinder(const std::string& feature, const gp_Pnt& base, double radius, double height) {
  PrimitiveSpec spec;
  spec.feature = feature;
  spec.kind = PrimitiveKind::Cylinder;
  spec.frame.origin = base;
  spec.a = radius;
  spec.c = height;
  return primitive(spec);
}

// The one piece of a boolean, or null.
ShapePtr one_piece(BooleanOp op, const ShapePtr& target, const ShapePtr& tool) {
  if (!target || !tool) {
    return nullptr;
  }
  const BooleanResult result = boolean(op, {target.get()}, *tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// A block (corner, sizes) less blind holes of `radius`, `depth` deep, from
// its top at the given (x, y).
ShapePtr block_with_holes(const gp_Pnt& corner, double dx, double dy, double dz, double radius, double depth,
                          const std::vector<std::pair<double, double>>& holes) {
  ShapePtr body = box("F1", corner, dx, dy, dz);
  int n = 2;
  for (const auto& [x, y] : holes) {
    body = one_piece(BooleanOp::Cut, body,
                     cylinder("F" + std::to_string(n++), gp_Pnt(x, y, corner.Z() + dz - depth), radius, depth));
  }
  return body;
}

// The name of the body's face whose middle lies at height z and spans the
// body (its area at least `area`).
std::string top_of(const Shape& body, double z, double area) {
  for (int f = 0; f < body.face_count(); ++f) {
    GProp_GProps props;
    BRepGProp::SurfaceProperties(body.face(f), props);
    if (std::abs(props.CentreOfMass().Z() - z) < 1e-6 && props.Mass() >= area && !body.face_names(f).empty()) {
      return body.face_names(f).front();
    }
  }
  return std::string();
}

// The exact wall (OCCT alone): the body's part within the block's walls
// (the block less the box `wall` inside its sides and bottom, open at the
// top) or within `wall` of a hole (the cylinder `wall` wider than the hole
// from `wall` under its floor up past the top).
TopoDS_Shape exact_wall(const Shape& body, const gp_Pnt& corner, double dx, double dy, double dz, double radius,
                        double depth, const std::vector<std::pair<double, double>>& holes, double wall) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(corner, dx, dy, dz).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeBox(gp_Pnt(corner.X() + wall, corner.Y() + wall, corner.Z() + wall),
                                                 dx - 2.0 * wall, dy - 2.0 * wall, dz)
                                 .Shape();
  TopoDS_Shape walls = BRepAlgoAPI_Cut(block, inner).Shape();
  const double floor = corner.Z() + dz - depth - wall;
  for (const auto& [x, y] : holes) {
    const TopoDS_Shape grown =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, floor), gp::DZ()), radius + wall, depth + 2.0 * wall).Shape();
    walls = BRepAlgoAPI_Fuse(walls, grown).Shape();
  }
  return BRepAlgoAPI_Common(walls, body.occt()).Shape();
}

// The body shelled `wall` inside with its top removed; null (and a failed
// check) where the shell fails.
ShapePtr open_shell(const Shape& body, const std::string& top, double wall) {
  ShellSpec spec;
  spec.faces = {top};
  spec.inside = wall;
  ShapePtr result;
  try {
    result = shell("F9", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the shell failed: %s\n", error.what());
    CHECK(false);
    return nullptr;
  }
  CHECK(result != nullptr);
  return result;
}

void test_hole_beside_the_side() {
  const gp_Pnt corner(-30.0, -20.0, 0.0);
  const std::vector<std::pair<double, double>> holes{{27.59999, 0.0}};
  const ShapePtr body = block_with_holes(corner, 60.0, 40.0, 25.0, 2.4, 12.5, holes);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string top = top_of(*body, 25.0, 2000.0);
  CHECK(!top.empty());
  const ShapePtr result = open_shell(*body, top, 2.0);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // Hollow, the hole open, its wall 2 round it and under its floor.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 10.0)));
  CHECK(!in_solid(wall, gp_Pnt(27.6, 0.0, 20.0)));
  CHECK(in_solid(wall, gp_Pnt(24.0, 0.0, 20.0)));
  CHECK(!in_solid(wall, gp_Pnt(22.5, 0.0, 20.0)));
  CHECK(in_solid(wall, gp_Pnt(27.6, 0.0, 11.0)));
  CHECK(!in_solid(wall, gp_Pnt(27.6, 0.0, 9.5)));
  // The block's walls 2.
  CHECK(in_solid(wall, gp_Pnt(-29.0, 0.0, 10.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 1.0)));
  const double volume = volume_of(wall);
  const double expected = volume_of(exact_wall(*body, corner, 60.0, 40.0, 25.0, 2.4, 12.5, holes, 2.0));
  std::printf("a hole beside the side: %.4f mm3 (exact %.4f)\n", volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

void test_three_holes_reaching_the_side() {
  const gp_Pnt corner(-1200.0, -800.0, 0.0);
  const std::vector<std::pair<double, double>> holes{{-1040.0, -240.0}, {-1040.0, 0.0}, {-1040.0, 240.0}};
  const ShapePtr body = block_with_holes(corner, 2400.0, 1600.0, 1000.0, 80.0, 400.0, holes);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string top = top_of(*body, 1000.0, 3.0e6);
  CHECK(!top.empty());
  const ShapePtr result = open_shell(*body, top, 80.0);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 500.0)));
  CHECK(!in_solid(wall, gp_Pnt(-1040.0, 0.0, 800.0)));
  CHECK(in_solid(wall, gp_Pnt(-1040.0, 0.0, 560.0)));
  CHECK(in_solid(wall, gp_Pnt(-1040.0, 120.0, 800.0)));
  CHECK(!in_solid(wall, gp_Pnt(-850.0, 0.0, 800.0)));
  const double volume = volume_of(wall);
  const double expected = volume_of(exact_wall(*body, corner, 2400.0, 1600.0, 1000.0, 80.0, 400.0, holes, 80.0));
  std::printf("three holes reaching the side: %.1f mm3 (exact %.1f)\n", volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

void test_hole_wall_meeting_no_other() {
  const std::vector<std::pair<double, double>> holes{{0.0, 0.0}};
  const ShapePtr body = block_with_holes(gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0, 2.4, 12.5, holes);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string top = top_of(*body, 25.0, 2000.0);
  CHECK(!top.empty());
  ShellSpec spec;
  spec.faces = {top};
  spec.inside = 2.0;
  std::string refused;
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_OCCT_REFUSES", "shell cavity");
#else
  setenv("MITCAD_TEST_OCCT_REFUSES", "shell cavity", 1);
#endif
  try {
    shell("F9", *body, spec);
  } catch (const std::exception& error) {
    refused = error.what();
  }
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_OCCT_REFUSES", "");
#else
  unsetenv("MITCAD_TEST_OCCT_REFUSES");
#endif
  std::printf("a hole's wall meeting no other: %s\n", refused.c_str());
  CHECK(refused.find("come apart into separate pieces") != std::string::npos);
}

// A block (corner, sizes) with pins of `radius` and `height` standing on
// its top at the given (x, y).
ShapePtr block_with_pins(const gp_Pnt& corner, double dx, double dy, double dz, double radius, double height,
                         const std::vector<std::pair<double, double>>& pins) {
  ShapePtr body = box("F1", corner, dx, dy, dz);
  int n = 2;
  for (const auto& [x, y] : pins) {
    body = one_piece(BooleanOp::Join, body,
                     cylinder("F" + std::to_string(n++), gp_Pnt(x, y, corner.Z() + dz), radius, height));
  }
  return body;
}

// The exact wall of a block with pins on its removed top (OCCT alone): the
// body's part within the block's walls (the block less the box `wall`
// inside its sides and bottom, open at the top) or within a pin's walls
// (the pin less the cylinder `wall` narrower from the top's plane up to
// `wall` under the pin's top).
TopoDS_Shape exact_pin_wall(const Shape& body, const gp_Pnt& corner, double dx, double dy, double dz, double radius,
                            double height, const std::vector<std::pair<double, double>>& pins, double wall) {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(corner, dx, dy, dz).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeBox(gp_Pnt(corner.X() + wall, corner.Y() + wall, corner.Z() + wall),
                                                 dx - 2.0 * wall, dy - 2.0 * wall, dz)
                                 .Shape();
  TopoDS_Shape walls = BRepAlgoAPI_Cut(block, inner).Shape();
  const double top = corner.Z() + dz;
  for (const auto& [x, y] : pins) {
    const TopoDS_Shape pin = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, top), gp::DZ()), radius, height).Shape();
    const TopoDS_Shape hollow =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, top), gp::DZ()), radius - wall, height - wall).Shape();
    walls = BRepAlgoAPI_Fuse(walls, BRepAlgoAPI_Cut(pin, hollow).Shape()).Shape();
  }
  return BRepAlgoAPI_Common(walls, body.occt()).Shape();
}

// A pin standing on the removed top beside the block's side (mitcad#3991):
// the pin's wall ends on the top's plane inside the pin's rim (a hole of the
// removed top), where it meets the end of the side's wall.
void test_pin_beside_the_side() {
  const gp_Pnt corner(-30.0, -20.0, 0.0);
  const std::vector<std::pair<double, double>> pins{{27.59999, 0.0}};
  const ShapePtr body = block_with_pins(corner, 60.0, 40.0, 25.0, 2.4, 10.0, pins);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string top = top_of(*body, 25.0, 2000.0);
  CHECK(!top.empty());
  const ShapePtr result = open_shell(*body, top, 2.0);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // Hollow, the pin's walls 2 round it and under its top, open below.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 10.0)));
  CHECK(!in_solid(wall, gp_Pnt(27.6, 0.0, 30.0)));
  CHECK(in_solid(wall, gp_Pnt(26.0, 0.0, 30.0)));
  CHECK(in_solid(wall, gp_Pnt(27.6, 0.0, 34.0)));
  CHECK(!in_solid(wall, gp_Pnt(27.6, 0.0, 24.0)));
  CHECK(in_solid(wall, gp_Pnt(-29.0, 0.0, 10.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 1.0)));
  const double volume = volume_of(wall);
  const double expected = volume_of(exact_pin_wall(*body, corner, 60.0, 40.0, 25.0, 2.4, 10.0, pins, 2.0));
  std::printf("a pin beside the side: %.4f mm3 (exact %.4f)\n", volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

// A pin in the middle of the removed top: its wall stands over the opening
// without meeting the block's walls, and the shell refuses in words.
void test_pin_wall_meeting_no_other() {
  const std::vector<std::pair<double, double>> pins{{0.0, 0.0}};
  const ShapePtr body = block_with_pins(gp_Pnt(-30.0, -20.0, 0.0), 60.0, 40.0, 25.0, 2.4, 10.0, pins);
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string top = top_of(*body, 25.0, 2000.0);
  CHECK(!top.empty());
  ShellSpec spec;
  spec.faces = {top};
  spec.inside = 2.0;
  std::string refused;
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_OCCT_REFUSES", "shell cavity");
#else
  setenv("MITCAD_TEST_OCCT_REFUSES", "shell cavity", 1);
#endif
  try {
    shell("F9", *body, spec);
  } catch (const std::exception& error) {
    refused = error.what();
  }
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_OCCT_REFUSES", "");
#else
  unsetenv("MITCAD_TEST_OCCT_REFUSES");
#endif
  std::printf("a pin's wall meeting no other: %s\n", refused.c_str());
  CHECK(refused.find("come apart into separate pieces") != std::string::npos);
}

// The upper half of a torus 3000 across its centre circle, tube 800 across,
// with a boss 96 across, 96 tall, hanging from its flat face 0.0001 inside
// the face's outer edge, shelled 40 inside with the flat face removed (the
// stress corpus's item): one valid solid, the half torus's wall
// pi^2 1500 (400^2 - 360^2) and the boss's pi (48^2 96 - 8^2 56), which
// meet on the flat face's plane.
void test_half_torus_with_boss() {
  PrimitiveSpec ring;
  ring.feature = "F1";
  ring.kind = PrimitiveKind::Torus;
  ring.a = 1500.0;
  ring.b = 400.0;
  ShapePtr body = one_piece(BooleanOp::Cut, primitive(ring), box("F2", gp_Pnt(-1901.0, -1901.0, -401.0), 3802.0,
                                                                  3802.0, 401.0));
  body = one_piece(BooleanOp::Join, body, cylinder("F3", gp_Pnt(1851.9999, 0.0, -96.0), 48.0, 96.0));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string flat = top_of(*body, 0.0, 5.0e6);
  CHECK(!flat.empty());
  const ShapePtr result = open_shell(*body, flat, 40.0);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  CHECK(!in_solid(wall, gp_Pnt(1500.0, 0.0, 200.0)));
  CHECK(in_solid(wall, gp_Pnt(1500.0, 0.0, 380.0)));
  CHECK(!in_solid(wall, gp_Pnt(1851.9999, 0.0, -30.0)));
  CHECK(in_solid(wall, gp_Pnt(1851.9999, 0.0, -80.0)));
  CHECK(in_solid(wall, gp_Pnt(1851.9999 - 30.0, 0.0, -30.0)));
  const double volume = volume_of(wall);
  const double expected =
      kPi * kPi * 1500.0 * (400.0 * 400.0 - 360.0 * 360.0) + kPi * (48.0 * 48.0 * 96.0 - 8.0 * 8.0 * 56.0);
  std::printf("a half torus with a boss: %.1f mm3 (exact %.1f)\n", volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

// Blind holes and a square notch across the removed top's edge (mitcad#4139,
// the stress corpus's "holes and a notch" items): a block 60 x 40 x 25,
// holes 4 across, 10 deep at x -26, y -6 0 6, a notch 4.8 x 4.8, 12.5 deep
// centred on the top's edge at y 20, shelled 2 inside with the top removed.
// The block's group's wall (the holes put aside) follows the notch (port
// patch 3991 keeps the top's outer bound there); one valid solid, the exact
// construction's volume: the body's part outside the void (the box 2 inside
// the block's sides and bottom less the notch grown by 2) or within 2 of a
// hole (the cylinder 2 wider from 2 under its floor up).
void test_holes_and_notch_across_the_edge() {
  const gp_Pnt corner(-30.0, -20.0, 0.0);
  const std::vector<std::pair<double, double>> holes{{-26.0, -6.0}, {-26.0, 0.0}, {-26.0, 6.0}};
  ShapePtr body = block_with_holes(corner, 60.0, 40.0, 25.0, 2.0, 10.0, holes);
  body = one_piece(BooleanOp::Cut, body, box("F5", gp_Pnt(-2.4, 17.6, 12.5), 4.8, 4.8, 12.5));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  const std::string top = top_of(*body, 25.0, 2000.0);
  CHECK(!top.empty());
  const ShapePtr result = open_shell(*body, top, 2.0);
  if (!result) {
    return;
  }
  const TopoDS_Shape& wall = result->occt();
  CHECK(solids_of(wall) == 1);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // Hollow; the notch open, its walls 2 round it and under its floor.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 10.0)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 18.8, 20.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 16.6, 20.0)));
  CHECK(in_solid(wall, gp_Pnt(3.4, 18.8, 20.0)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 18.8, 11.5)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 14.6, 20.0)));
  // The holes open, their walls 2 round them and under their floors.
  CHECK(!in_solid(wall, gp_Pnt(-26.0, 0.0, 20.0)));
  CHECK(in_solid(wall, gp_Pnt(-26.0, 3.0, 20.0)));
  CHECK(in_solid(wall, gp_Pnt(-26.0, 0.0, 14.0)));
  CHECK(!in_solid(wall, gp_Pnt(-20.0, 0.0, 20.0)));
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(corner, 60.0, 40.0, 25.0).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeBox(gp_Pnt(-28.0, -18.0, 2.0), 56.0, 36.0, 25.0).Shape();
  const TopoDS_Shape grown_notch = BRepPrimAPI_MakeBox(gp_Pnt(-4.4, 15.6, 10.5), 8.8, 10.0, 20.0).Shape();
  TopoDS_Shape walls = BRepAlgoAPI_Cut(block, BRepAlgoAPI_Cut(inner, grown_notch).Shape()).Shape();
  for (const auto& [x, y] : holes) {
    const TopoDS_Shape grown = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, 13.0), gp::DZ()), 4.0, 14.0).Shape();
    walls = BRepAlgoAPI_Fuse(walls, grown).Shape();
  }
  const double volume = volume_of(wall);
  const double expected = volume_of(BRepAlgoAPI_Common(walls, body->occt()).Shape());
  std::printf("holes and a notch across the edge: %.4f mm3 (exact %.4f)\n", volume, expected);
  CHECK(std::abs(volume - expected) <= 1e-6 * expected);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_kept_face_groups) {
  test::guarded("test_hole_beside_the_side", test::test_hole_beside_the_side);
  test::guarded("test_three_holes_reaching_the_side", test::test_three_holes_reaching_the_side);
  test::guarded("test_hole_wall_meeting_no_other", test::test_hole_wall_meeting_no_other);
  test::guarded("test_pin_beside_the_side", test::test_pin_beside_the_side);
  test::guarded("test_pin_wall_meeting_no_other", test::test_pin_wall_meeting_no_other);
  test::guarded("test_half_torus_with_boss", test::test_half_torus_with_boss);
  test::guarded("test_holes_and_notch_across_the_edge", test::test_holes_and_notch_across_the_edge);
  if (test::failures == 0) {
    std::puts("test_shell_kept_face_groups: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
