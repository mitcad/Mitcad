// SPDX-License-Identifier: MIT
// A clip never gives back what it was to remove (mitcad#6830).
//
// Reported: Section Analysis at the origin's YZ plane showed a hollow body
// whole whichever side Flip cut away, without a warning. A boolean may lose
// a crossing without an error and give the whole body back; clip now looks
// for material beyond the plane in what the boolean gave, and takes such a
// cut as failed.
//
//   1. left_beyond on whole bodies, which it finds on both sides of the
//      plane (a sphere only by the inside of its face on one of them), and
//      on what a right clip leaves, which it lets through.
//   2. The reported cut: a closed hollow box and an open cup, each placed
//      by a move, cut at x = 0 both ways: each half's volume and extent.

#include <cmath>
#include <cstdio>
#include <exception>
#include <initializer_list>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../analysis/src/left_beyond.hpp"
#include "bundled_test.hpp"
#include "mitcad/analysis/common.hpp"
#include "mitcad/analysis/properties.hpp"
#include "mitcad/analysis/section.hpp"

namespace {

using mitcad::analysis::Bounds;
using mitcad::analysis::Plane;
using mitcad::analysis::detail::left_beyond;

constexpr double kPi = 3.14159265358979323846;
constexpr double kMargin = 1e-6;

int failures = 0;

void check(bool ok, const char* expression, int line) {
  if (!ok) {
    std::fprintf(stderr, "test_section_left_beyond.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const Plane kYz{{0, 0, 0}, {1, 0, 0}};
const Plane kYzFlipped{{0, 0, 0}, {-1, 0, 0}};

// The shape 50 mm back along X, placed by a location as Move places it.
TopoDS_Shape moved_back(const TopoDS_Shape& shape) {
  gp_Trsf back;
  back.SetTranslation(gp_Vec(-50.0, 0.0, 0.0));
  return shape.Moved(TopLoc_Location(back));
}

// A box of 40 x 30 x 20 mm about the Z axis with a closed cavity, its walls
// 2 mm.
TopoDS_Shape hollow_box() {
  const TopoDS_Shape outer = BRepPrimAPI_MakeBox(gp_Pnt(30, -15, 0), 40.0, 30.0, 20.0).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeBox(gp_Pnt(32, -13, 2), 36.0, 26.0, 16.0).Shape();
  return moved_back(BRepAlgoAPI_Cut(outer, inner).Shape());
}

// A cup about the Z axis: 20 mm across and high, its walls 2 mm, open at
// the top.
TopoDS_Shape cup() {
  const gp_Dir up(0, 0, 1);
  const TopoDS_Shape outer = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(50, 0, 0), up), 10.0, 20.0).Shape();
  const TopoDS_Shape inner = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(50, 0, 2), up), 8.0, 20.0).Shape();
  return moved_back(BRepAlgoAPI_Cut(outer, inner).Shape());
}

void test_left_beyond() {
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(10.0).Shape();
  for (const Plane& plane : {kYz, kYzFlipped}) {
    for (const TopoDS_Shape& whole : {hollow_box(), cup()}) {
      CHECK(left_beyond(whole, plane, kMargin));
      CHECK(!left_beyond(mitcad::analysis::clip(whole, plane), plane, kMargin));
    }
    // Its one edge, the seam, lies at x >= 0: before the flipped plane only
    // the inside of its face tells.
    CHECK(left_beyond(sphere, plane, kMargin));
  }
  // Slanted: the boxes of the faces left reach past the plane, the faces
  // themselves do not.
  const Plane slanted{{1, 2, 9}, {1, 1, 1}};
  for (const TopoDS_Shape& whole : {hollow_box(), cup(), sphere}) {
    CHECK(left_beyond(whole, slanted, kMargin));
    CHECK(!left_beyond(mitcad::analysis::clip(whole, slanted), slanted, kMargin));
  }
  // A body that ends at the plane, and one that reaches past it by less and
  // by more than the margin.
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(-10, 0, 0), 10.0, 10.0, 10.0).Shape();
  const Plane within{{-0.001, 0, 0}, {1, 0, 0}};
  const Plane past{{-0.1, 0, 0}, {1, 0, 0}};
  CHECK(!left_beyond(box, kYz, kMargin));
  CHECK(!left_beyond(box, within, 0.01));
  CHECK(left_beyond(box, past, 0.01));
  CHECK(!left_beyond(TopoDS_Shape(), kYz, kMargin));
}

// The body cut at the plane leaves `half` mm³ from x = `from` to x = `to`.
void check_half(const char* what, const TopoDS_Shape& body, const Plane& plane, double half, double from, double to) {
  mitcad::analysis::ClipReport report;
  const TopoDS_Shape left = mitcad::analysis::clip(body, plane, nullptr, &report);
  const double volume = mitcad::analysis::physical_properties(left, 1.0).volume;
  const Bounds box = mitcad::analysis::bounds(left);
  std::printf("%s: attempt %d, %.6f mm3 from x = %.6f to %.6f\n", what, static_cast<int>(report.attempt), volume,
              box.min.x, box.max.x);
  CHECK(std::abs(volume - half) <= 1e-6 * half);
  CHECK(!box.empty && std::abs(box.min.x - from) <= 1e-5 && std::abs(box.max.x - to) <= 1e-5);
}

void test_hollow_bodies() {
  // 40 x 30 x 20 less 36 x 26 x 16, halved.
  check_half("the hollow box", hollow_box(), kYz, 4512.0, -20.0, 0.0);
  check_half("the hollow box, flipped", hollow_box(), kYzFlipped, 4512.0, 0.0, 20.0);
  // pi (10² x 20 - 8² x 18), halved.
  check_half("the cup", cup(), kYz, 424.0 * kPi, -10.0, 0.0);
  check_half("the cup, flipped", cup(), kYzFlipped, 424.0 * kPi, 0.0, 10.0);
}

} // namespace

MITCAD_BUNDLED_TEST(section_left_beyond) {
  try {
    test_left_beyond();
    test_hollow_bodies();
  } catch (const std::exception& error) {
    std::fprintf(stderr, "unexpected exception: %s\n", error.what());
    return 1;
  }
  if (failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("ok\n");
  return 0;
}
