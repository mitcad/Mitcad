// SPDX-License-Identifier: MIT
// A tiny real cut is a cut (mitcad#2969). A sphere 1000 mm across whose
// cap, 0.00025 mm high, a box cuts off, leaving a flat 1 mm across: the
// cut removes about 1e-4 mm3, 2e-13 of the sphere's volume, far under the
// billionth of the body that a cut's volume had to change by. It was taken
// for no change, and the box for a tool that does not reach the body
// ("the box does not cut into any participant body"). Whether a cut
// changed its target is now decided by the faces it added or modified:
// a point of them off the target's faces (geometry/src/boolean.cpp,
// target_changed). A tool that only stands on the flat, or misses the
// sphere inside its box, still leaves it alone.

#include <cmath>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;
constexpr double kRadius = 500.0;
constexpr double kCap = 0.00025;              // the cap's height
constexpr double kFlat = kRadius - kCap;      // the flat's height
constexpr double kFlatArea = kPi * (2.0 * kRadius * kCap - kCap * kCap); // a circle 1 mm across

// The horizontal planar faces at `height` and their total area.
double flat_area(const TopoDS_Shape& shape, double height, int& count) {
  count = 0;
  double total = 0.0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() != GeomAbs_Plane ||
        std::abs(std::abs(surface.Plane().Axis().Direction().Z()) - 1.0) > 1e-12 ||
        std::abs(surface.Plane().Location().Z() - height) > 1e-9) {
      continue;
    }
    GProp_GProps area;
    BRepGProp::SurfaceProperties(face, area);
    total += area.Mass();
    ++count;
  }
  return total;
}

g::ShapePtr flattened_sphere() {
  const g::Shape sphere(BRepPrimAPI_MakeSphere(gp_Pnt(0.0, 0.0, 0.0), kRadius).Shape());
  const g::Shape box(BRepPrimAPI_MakeBox(gp_Pnt(-501.0, -501.0, kFlat), 1002.0, 1002.0, 500.0).Shape());
  const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&sphere}, box);
  CHECK(cut.touched == std::vector<bool>{true});
  CHECK(cut.pieces.size() == 1);
  return cut.pieces.size() == 1 ? cut.pieces.front().shape : nullptr;
}

// The box cuts the cap off: one valid piece with the flat 1 mm across.
void test_cap_cut_off() {
  const g::ShapePtr flattened = flattened_sphere();
  if (!flattened) {
    return;
  }
  CHECK(BRepCheck_Analyzer(flattened->occt()).IsValid());
  int flats = 0;
  const double area = flat_area(flattened->occt(), kFlat, flats);
  CHECK(flats == 1);
  CHECK(std::abs(area - kFlatArea) < 1e-6 * kFlatArea);
}

// On the flat: a block standing on it removes nothing; a pin dipping
// 0.0001 mm into it is a cut, its floor 0.2 x 0.2 mm; a block in the
// corner of the sphere's box, outside the sphere, misses it.
void test_tools_on_the_flat() {
  const g::ShapePtr flattened = flattened_sphere();
  if (!flattened) {
    return;
  }
  const g::Shape standing(BRepPrimAPI_MakeBox(gp_Pnt(-5.0, -5.0, kFlat), 10.0, 10.0, 1.0).Shape());
  const g::BooleanResult stood = g::boolean(g::BooleanOp::Cut, {flattened.get()}, standing);
  CHECK(stood.touched == std::vector<bool>{false} && stood.pieces.empty());

  const g::Shape pin(BRepPrimAPI_MakeBox(gp_Pnt(-0.1, -0.1, kFlat - 0.0001), 0.2, 0.2, 1.0).Shape());
  const g::BooleanResult dipped = g::boolean(g::BooleanOp::Cut, {flattened.get()}, pin);
  CHECK(dipped.touched == std::vector<bool>{true});
  CHECK(dipped.pieces.size() == 1);
  if (dipped.pieces.size() == 1) {
    const TopoDS_Shape& pocketed = dipped.pieces.front().shape->occt();
    CHECK(BRepCheck_Analyzer(pocketed).IsValid());
    int floors = 0;
    const double floor = flat_area(pocketed, kFlat - 0.0001, floors);
    CHECK(floors == 1);
    CHECK(std::abs(floor - 0.04) < 1e-9);
  }

  const g::Shape corner(BRepPrimAPI_MakeBox(gp_Pnt(480.0, 480.0, 480.0), 10.0, 10.0, 10.0).Shape());
  const g::BooleanResult missed = g::boolean(g::BooleanOp::Cut, {flattened.get()}, corner);
  CHECK(missed.touched == std::vector<bool>{false} && missed.pieces.empty());
}

} // namespace

MITCAD_BUNDLED_TEST(tiny_cut) {
  test::guarded("test_cap_cut_off", test_cap_cut_off);
  test::guarded("test_tools_on_the_flat", test_tools_on_the_flat);
  if (test::failures == 0) {
    std::puts("test_tiny_cut: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
