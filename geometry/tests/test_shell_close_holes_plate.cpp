// SPDX-License-Identifier: MIT
// A plate 1000 x 200 x 1 mm with three holes 0.4 across and 0.4 deep, 0.6
// apart at its centre, shelled 0.24 mm inside with no face removed (a
// closed void) (mitcad#4370, the stress items of a plate with close holes).
//
// The walls round neighbouring holes (radius 0.44) overlap, and the inward
// offset of the body came apart; the cavity of the body as it was hollowed
// nothing, and the shell was refused as "nothing can be hollowed": the body
// was judged by points further than twice the wall from every face, which a
// plate 1 mm thick has none of. Any point further than the wall (and a
// margin) from every face lies in the void, so the cavity of the plate with
// its holes filled, less the holes' cylinders grown by the wall, is built:
// one solid with one void 0.52 thick.
//
// The void: the plate 0.48 smaller each way (999.52 x 199.52 x 0.52) less,
// 0.4 high from the holes' floors (0.6 up) moved down by the wall to its top,
// the union of three discs of radius 0.44 whose centres are 0.6 apart (three
// discs less two lenses: 1.575446 mm2), 103 699.969630 mm3; the plate with
// its holes 199 999.849204 mm3, the shell 96 299.879574 mm3.

//
// The same with a spline outline (mitcad#4370, stress item S4415): a 1 mm
// extrusion of the closed periodic spline through (500, 0), (379, 75.7),
// (0, 90), (-379, 75.7), (-500, 0), (-329, -65.7), (0, -110) and
// (329, -65.7), with six such holes on a circle of radius 0.6 round the
// origin. The volumes the shell compares to see whether a hole fills
// exactly were integrated with a fixed order, off by several mm3 on this
// body (and by a different amount after each boolean); five holes were
// taken for ones that do not fill exactly, and the shell was refused. The
// wall is measured in sections (the kernel's volume of this body is far
// off): at 0.3 up the rim between the outline and the outline 0.24 in (its
// area A - 0.24 P + pi 0.24^2, the outline's curvature everywhere far
// gentler than 1 / 0.24), at 0.5 also the union of six discs of radius 0.44
// whose centres are 0.6 apart round a circle (six discs less six lenses),
// the walls round the holes. The geometry kernel's inward
// offset of this body crashes (a segmentation fault inside it); with OCCT's
// crash handlers installed, as the application installs them at its start,
// that is the offset's failure and the shell goes on to the cavity.

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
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
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 0.24;

// A line on stderr per step (unbuffered: it shows where a crash was).
void step(const char* what) { std::fprintf(stderr, "step: %s\n", what); }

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

void test_plate_with_close_holes() {
  // The plate centred on the origin, resting on z = 0; the holes from 0.6
  // up through its top at y = -0.6, 0 and 0.6.
  ShapePtr body = box("F1", gp_Pnt(-500.0, -100.0, 0.0), 1000.0, 200.0, 1.0);
  body = one_piece(BooleanOp::Cut, body, cylinder("F2", gp_Pnt(0.0, -0.6, 0.6), 0.2, 0.5));
  body = one_piece(BooleanOp::Cut, body, cylinder("F3", gp_Pnt(0.0, 0.0, 0.6), 0.2, 0.5));
  body = one_piece(BooleanOp::Cut, body, cylinder("F4", gp_Pnt(0.0, 0.6, 0.6), 0.2, 0.5));
  CHECK(body != nullptr);
  if (!body) {
    return;
  }
  step("the box plate built");
  CHECK(std::abs(volume_of(body->occt()) - 199999.849204) < 1e-3);
  step("the box plate measured; its shell");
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
  step("the box plate shelled; its checks");
  const TopoDS_Shape& wall = result->occt();
  CHECK(count_of(wall, TopAbs_SOLID) == 1);
  // The outside and the inside of the wall: one void.
  CHECK(count_of(wall, TopAbs_SHELL) == 2);
  CHECK(BRepCheck_Analyzer(wall).IsValid());
  // Hollow 0.24 in from the top and the bottom, away from the holes.
  CHECK(!in_solid(wall, gp_Pnt(100.0, 50.0, 0.5)));
  CHECK(!in_solid(wall, gp_Pnt(100.0, 50.0, 0.26)));
  CHECK(!in_solid(wall, gp_Pnt(100.0, 50.0, 0.74)));
  CHECK(in_solid(wall, gp_Pnt(100.0, 50.0, 0.12)));
  CHECK(in_solid(wall, gp_Pnt(100.0, 50.0, 0.88)));
  CHECK(in_solid(wall, gp_Pnt(499.88, 50.0, 0.5)));
  // The holes open, their walls merged between them (0.2 apart), the void
  // under their floors (0.36 down to 0.24) and 0.24 round them.
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 0.8)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.3, 0.8)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 0.0, 0.45)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 0.0, 0.3)));
  CHECK(in_solid(wall, gp_Pnt(0.0, 1.0, 0.5)));
  CHECK(!in_solid(wall, gp_Pnt(0.0, 1.1, 0.5)));
  CHECK(in_solid(wall, gp_Pnt(0.42, 0.0, 0.5)));
  CHECK(!in_solid(wall, gp_Pnt(0.5, 0.0, 0.5)));
  const double shelled = volume_of(wall);
  std::printf("plate with close holes: shell %.6f mm3, void %.6f mm3\n", shelled,
              volume_of(body->occt()) - shelled);
  CHECK(std::abs(shelled - 96299.879574) < 5e-3);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_close_holes_plate) {
  // OCCT's handlers, which turn a crash inside the kernel's offset into its
  // failure, as the application installs them at its start.
  mitcad::geometry::catch_occt_crashes();
  test::guarded("test_plate_with_close_holes", test::test_plate_with_close_holes);
  if (test::failures == 0) {
    std::puts("test_shell_close_holes_plate: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
