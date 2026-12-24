// SPDX-License-Identifier: MIT
// When a point counts as inside a body (mitcad#6097): the points that tell
// whether an empty interference result is right. Farther from the boundary
// than the depth asked, on its inner side, beside faces, seams and inner
// corners; and that the slow questions are asked of few of them.

#include "../src/shared_room.hpp"

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "test_points_inside.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::analysis::detail::PointsInside;

constexpr double kDepth = 2.0e-3;

void test_under_a_flat_face() {
  PointsInside inside(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 10, 10, 10).Shape());
  CHECK(inside.holds(gp_Pnt(3, 4, 5), kDepth));
  CHECK(inside.holds(gp_Pnt(3, 4, 9.995), kDepth));
  // Nearer the face than the depth, whichever way a line leaves the point.
  CHECK(!inside.holds(gp_Pnt(3, 4, 9.999), kDepth));
  CHECK(!inside.holds(gp_Pnt(0.001, 4, 5), kDepth));
  CHECK(!inside.holds(gp_Pnt(3, 4, 10.005), kDepth));
  CHECK(!inside.holds(gp_Pnt(3, 4, 20), kDepth));
  // The nearest place alone tells the side too.
  CHECK(inside.well_inside(0, gp_Pnt(3, 4, 9.995), kDepth));
  CHECK(!inside.well_inside(0, gp_Pnt(3, 4, 10.005), kDepth));
}

// An L: the nearest place of a point beside its inner corner is an edge.
void test_beside_an_inner_corner() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 10, 10, 10).Shape();
  const TopoDS_Shape corner = BRepPrimAPI_MakeBox(gp_Pnt(5, 5, -1), 10, 10, 12).Shape();
  PointsInside inside(BRepAlgoAPI_Cut(block, corner).Shape());
  CHECK(inside.holds(gp_Pnt(4.9, 4.9, 5), kDepth));
  CHECK(!inside.holds(gp_Pnt(5.1, 5.1, 5), kDepth));
  CHECK(!inside.well_inside(0, gp_Pnt(5.1, 5.1, 5), kDepth));
  // Outside, nearest to an outer edge.
  CHECK(!inside.well_inside(0, gp_Pnt(-0.1, -0.1, 5), kDepth));
}

// Under a ring's seam: the nearest place is the seam, an edge with the one
// face on both of its sides.
void test_under_a_seam() {
  PointsInside inside(BRepPrimAPI_MakeTorus(17.5, 5.0).Shape());
  const auto at = [](double radius) { return gp_Pnt(radius * std::cos(1.0), radius * std::sin(1.0), 0.0); };
  CHECK(inside.holds(at(22.496), kDepth));
  CHECK(inside.holds(at(12.504), kDepth));
  CHECK(!inside.holds(at(22.504), kDepth));
  CHECK(!inside.holds(at(12.496), kDepth));
}

// A ring whose face is a B-spline: points just outside it are told by lines
// alone, without the two slow questions (a weld's bead round a pipe has them
// at hundreds of places beside its free-form faces), and points just inside
// ask for the nearest place once each.
void test_beside_a_free_form_face() {
  const TopoDS_Shape ring = BRepPrimAPI_MakeTorus(17.5, 5.0).Shape();
  PointsInside inside(BRepBuilderAPI_NurbsConvert(ring, true).Shape());
  constexpr int kAround = 12;
  constexpr int kAcross = 4;
  const auto at = [](int i, int j, double radius) {
    const double around = 0.3 + 6.283185307179586 * i / kAround;
    const double across = 0.4 + 6.283185307179586 * j / kAcross;
    const double out = 17.5 + radius * std::cos(across);
    return gp_Pnt(out * std::cos(around), out * std::sin(around), radius * std::sin(across));
  };
  for (int i = 0; i < kAround; ++i) {
    for (int j = 0; j < kAcross; ++j) {
      CHECK(!inside.holds(at(i, j, 5.004), kDepth));
    }
  }
  CHECK(inside.measured() == 0);
  for (int i = 0; i < kAround; ++i) {
    for (int j = 0; j < kAcross; ++j) {
      CHECK(inside.holds(at(i, j, 4.99), kDepth));
    }
  }
  CHECK(inside.measured() == kAround * kAcross);
  // Nearer the face than the depth.
  for (int i = 0; i < kAround; ++i) {
    for (int j = 0; j < kAcross; ++j) {
      CHECK(!inside.holds(at(i, j, 4.999), kDepth));
    }
  }
  CHECK(inside.classified() == 0);
}

} // namespace

MITCAD_BUNDLED_TEST(points_inside) {
  test_under_a_flat_face();
  test_beside_an_inner_corner();
  test_under_a_seam();
  test_beside_a_free_form_face();
  if (failures == 0) {
    std::printf("all points inside tests passed\n");
  }
  return failures == 0 ? 0 : 1;
}
