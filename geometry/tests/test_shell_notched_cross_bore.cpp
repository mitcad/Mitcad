// SPDX-License-Identifier: MIT
// A cylinder with a notch on its top edge and a cross bore just under its
// top, shelled 2.4 mm inside with no face removed (a closed void)
// (mitcad#4441, a Shell stress item of mitcad#4320).
//
// The cylinder is 40 across and 60 tall; a 4.8 mm square notch 20 deep is
// centred on the outer edge of its top at +Y (x -2.4..2.4, y 17.6..22.4,
// z 40..60); a bore 8 across runs along Y from y -16 to 16, its axis 2 mm
// under the top, so that it opens through the top. Between each end of the
// bore and the side there is 4 mm of material at x = 0, less than two walls:
// the offsets of the bore's ends (y = +-18.4) lie wholly outside the
// offset of the side (radius 17.6), and the geometry kernel's offset of the
// body is not done. Between the bore's end at +Y and the notch there is a
// plate 1.6 mm thick. The bore alone hollowed (its ends split off at the
// bore's cylinder), the notch alone too; together the shell was refused.
//
// The bore's ends are floors of a cut along a cylinder. Filled with their
// cut, they need no wall of their own: the cavity is that of the cylinder
// with its notch, less the bore's cylinder grown by the wall (radius 6.4,
// its ends at y = +-18.4, past the side's offset). Before, the end 4 mm
// from the side counted as a thin part of the body, the bore beside it was
// not filled, and no cavity was left to build.
//
// The test compares the wall with the body less that construction, built
// here from primitives: the cylinder 2.4 smaller all round, less the notch
// grown by the wall (x -4.8..4.8, y from 15.2, z from 37.6) and the bore
// grown by the wall. It checks points of the cavity and of the wall: the
// void stays 2.4 from the bore's ends and from the side.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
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

constexpr double kWall = 2.4;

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

// The one piece of a boolean, or null.
ShapePtr one_piece(BooleanOp op, const Shape& target, const Shape& tool) {
  const BooleanResult result = boolean(op, {&target}, tool);
  return result.pieces.size() == 1 ? result.pieces.front().shape : nullptr;
}

// The cylinder with its notch and its cross bore; null where a step fails.
ShapePtr notched_bored_cylinder() {
  PrimitiveSpec drum;
  drum.feature = "F1";
  drum.kind = PrimitiveKind::Cylinder;
  drum.a = 20.0;
  drum.c = 60.0;
  PrimitiveSpec notch;
  notch.feature = "F2";
  notch.kind = PrimitiveKind::Box;
  notch.frame.origin = gp_Pnt(-2.4, 17.6, 40.0);
  notch.a = 4.8;
  notch.b = 4.8;
  notch.c = 20.0;
  PrimitiveSpec bore;
  bore.feature = "F3";
  bore.kind = PrimitiveKind::Cylinder;
  // Along +Y (x_axis x y_axis), from y = -16.
  bore.frame.origin = gp_Pnt(0.0, -16.0, 58.0);
  bore.frame.x_axis = gp_Dir(1.0, 0.0, 0.0);
  bore.frame.y_axis = gp_Dir(0.0, 0.0, -1.0);
  bore.a = 4.0;
  bore.c = 32.0;
  ShapePtr body = primitive(drum);
  const ShapePtr notch_tool = primitive(notch);
  const ShapePtr bore_tool = primitive(bore);
  if (!body || !notch_tool || !bore_tool) {
    return nullptr;
  }
  body = one_piece(BooleanOp::Cut, *body, *notch_tool);
  return body ? one_piece(BooleanOp::Cut, *body, *bore_tool) : nullptr;
}

// The cavity the wall leaves: the cylinder 2.4 smaller all round less the
// notch and the bore grown by the wall (sharp joins).
TopoDS_Shape expected_cavity() {
  const TopoDS_Shape inner =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, kWall), gp_Dir(0.0, 0.0, 1.0)), 20.0 - kWall, 60.0 - 2 * kWall)
          .Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-4.8, 15.2, 37.6), gp_Pnt(4.8, 30.0, 70.0)).Shape();
  const TopoDS_Shape bore =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, -18.4, 58.0), gp_Dir(0.0, 1.0, 0.0)), 4.0 + kWall, 36.8).Shape();
  BRepAlgoAPI_Cut cut;
  NCollection_List<TopoDS_Shape> arguments;
  arguments.Append(inner);
  NCollection_List<TopoDS_Shape> tools;
  tools.Append(notch);
  tools.Append(bore);
  cut.SetArguments(arguments);
  cut.SetTools(tools);
  cut.Build();
  return cut.IsDone() && !cut.HasErrors() ? cut.Shape() : TopoDS_Shape();
}

void test_notched_cross_bore() {
  const ShapePtr body = notched_bored_cylinder();
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  ShellSpec spec;
  spec.inside = kWall;
  ShapePtr result;
  try {
    result = shell("F9", *body, spec);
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
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  // The outside and the inside of the wall.
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  CHECK(BRepCheck_Analyzer(wall).IsValid());

  const TopoDS_Shape cavity = expected_cavity();
  CHECK(!cavity.IsNull());
  if (cavity.IsNull()) {
    return;
  }
  const double wanted = volume_of(body->occt()) - volume_of(cavity);
  const double volume = volume_of(wall);
  std::printf("notched cylinder with a cross bore: wall %.4f mm3 (%.4f wanted)\n", volume, wanted);
  CHECK(std::abs(volume - wanted) < 0.01);

  const auto hollow = [&](double x, double y, double z) { return !in_solid(wall, gp_Pnt(x, y, z)); };
  const auto solid = [&](double x, double y, double z) { return in_solid(wall, gp_Pnt(x, y, z)); };
  // The cavity: at the centre, under the bore's wall, beside it and towards
  // the side at -Y, where no notch is.
  CHECK(hollow(0.0, 0.0, 30.0));
  CHECK(hollow(0.0, 0.0, 50.0));
  CHECK(hollow(10.0, 0.0, 30.0));
  CHECK(hollow(8.0, 0.0, 56.0));
  CHECK(hollow(7.0, 10.0, 55.0));
  CHECK(hollow(0.0, -17.0, 50.0));
  CHECK(hollow(6.0, 14.0, 45.0));
  // The bore's wall: under it and beside it, within 2.4 of it.
  CHECK(solid(0.0, 0.0, 52.0));
  CHECK(solid(5.0, 0.0, 55.0));
  // Between each end of the bore and the side (4 mm of material), and the
  // plate between the bore's end at +Y and the notch: solid.
  CHECK(solid(0.0, -17.0, 53.0));
  CHECK(solid(0.0, -18.0, 57.0));
  CHECK(solid(0.0, 17.0, 53.0));
  CHECK(solid(0.0, 17.0, 57.0));
  // The notch's wall, the side's, the top's and the bottom's.
  CHECK(solid(0.0, 16.5, 45.0));
  CHECK(solid(3.5, 18.5, 45.0));
  CHECK(solid(0.0, -18.5, 45.0));
  CHECK(solid(10.0, 0.0, 59.0));
  CHECK(solid(0.0, 0.0, 1.0));
  // In the bore and in the notch: outside.
  CHECK(hollow(0.0, 0.0, 58.0));
  CHECK(hollow(0.0, 19.0, 50.0));
  // The inside of the bore's wall is the bore's cylinder grown by the wall,
  // named as the inside of the wall of the bore's faces.
  int round_bore = 0;
  for (int f = 0; f < result->face_count(); ++f) {
    const BRepAdaptor_Surface surface(result->face(f), false);
    if (surface.GetType() != GeomAbs_Cylinder || std::abs(surface.Cylinder().Radius() - (4.0 + kWall)) > 1e-6) {
      continue;
    }
    ++round_bore;
    const auto& names = result->face_names(f);
    CHECK(!names.empty());
    for (const std::string& name : names) {
      CHECK(name.rfind("F9:offset(", 0) == 0);
    }
  }
  CHECK(round_bore > 0);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_notched_cross_bore) {
  test::guarded("test_notched_cross_bore", test::test_notched_cross_bore);
  if (test::failures == 0) {
    std::puts("test_shell_notched_cross_bore: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
