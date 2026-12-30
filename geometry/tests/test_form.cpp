// SPDX-License-Identifier: MIT
// Form bodies (mitcad#1757): bicubic patches made faces and sewn. Six
// patches over the sides of a 20 mm cube, each bulged out in its middle
// (its boundary poles on the cube's edges, so neighbours share their
// boundaries), close into a valid solid of the cube's volume and the six
// bulges' with each face named by its patch. A missing one leaves the solid
// open and is refused, as is a patch whose knots do not fit its poles. A bar
// with a lens section (mitcad#7254) has ends whose sides are points: asked
// for, they are plane faces; drawn in to a point it is a solid too.

#include <cstddef>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GProp_GProps.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/form.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace {

using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;
using mitcad::geometry::SurfacePatch;

constexpr double kHalf = 10.0;
constexpr double kBulge = 2.0;

// The bicubic Bezier patch over the cube's side square to `axis` (0, 1, 2)
// on its `sign` side, u and v along the side so that its normal points out,
// its four middle poles moved `kBulge` out.
SurfacePatch side(int axis, double sign, int id) {
  gp_Vec normal(0.0, 0.0, 0.0);
  normal.SetCoord(axis + 1, sign);
  gp_Vec u(0.0, 0.0, 0.0);
  u.SetCoord((axis + 1) % 3 + 1, 1.0);
  gp_Vec v = normal.Crossed(u);
  SurfacePatch patch;
  patch.name = "F1:cage(" + std::to_string(id) + ")#0";
  patch.nu = 4;
  patch.nv = 4;
  patch.u_knots = {0.0, 1.0};
  patch.u_mults = {4, 4};
  patch.v_knots = {0.0, 1.0};
  patch.v_mults = {4, 4};
  for (int i = 0; i < 4; ++i) {
    for (int j = 0; j < 4; ++j) {
      const double a = -kHalf + 2.0 * kHalf * i / 3.0;
      const double b = -kHalf + 2.0 * kHalf * j / 3.0;
      const bool middle = i > 0 && i < 3 && j > 0 && j < 3;
      const gp_Vec at = normal * (kHalf + (middle ? kBulge : 0.0)) + u * a + v * b;
      patch.poles.emplace_back(at.X(), at.Y(), at.Z());
    }
  }
  return patch;
}

std::vector<SurfacePatch> cube_sides() {
  std::vector<SurfacePatch> sides;
  int id = 1;
  for (int axis = 0; axis < 3; ++axis) {
    for (const double sign : {1.0, -1.0}) {
      sides.push_back(side(axis, sign, id++));
    }
  }
  return sides;
}

double solid_volume(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

int count(const Shape& shape, TopAbs_ShapeEnum kind) {
  int n = 0;
  for (TopExp_Explorer it(shape.occt(), kind); it.More(); it.Next()) {
    ++n;
  }
  return n;
}

void test_patches_close_into_a_named_solid() {
  const ShapePtr body = mitcad::geometry::patch_body(cube_sides(), true, 1e-6);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  CHECK(count(*body, TopAbs_SOLID) == 1);
  CHECK(body->face_count() == 6);
  CHECK(body->edge_count() == 12);
  for (int id = 1; id <= 6; ++id) {
    CHECK(body->find_faces("F1:cage(" + std::to_string(id) + ")").size() == 1);
  }
  // Larger than the cube by the six bulges, oriented with its material
  // inside. (A bicubic patch whose four middle heights of its 16 are kBulge
  // is 4 / 16 kBulge high in the mean: 200 on a side.)
  const double v = solid_volume(*body);
  std::printf("six bulged sides: volume %.9f\n", v);
  CHECK_NEAR(v, 8000.0 + 6.0 * 400.0 * kBulge * 4.0 / 16.0);
}

void test_open_and_broken_patches_are_refused() {
  std::vector<SurfacePatch> sides = cube_sides();
  sides.pop_back();
  CHECK(test::throws_with([&] { mitcad::geometry::patch_body(sides, true, 1e-6); }, "do not close"));
  std::vector<SurfacePatch> broken = cube_sides();
  broken.front().u_mults = {4, 3};
  CHECK(test::throws_with([&] { mitcad::geometry::patch_body(broken, true, 1e-6); }, "do not fit"));
  CHECK(test::throws_with([&] { mitcad::geometry::patch_body({}, true, 1e-6); }, "no patches"));
}

// A bicubic patch with the pole (i, j) at `at(i, j)`.
template <typename At> SurfacePatch patch_at(const char* name, const At& at) {
  SurfacePatch patch;
  patch.name = name;
  patch.nu = 4;
  patch.nv = 4;
  patch.u_knots = {0.0, 1.0};
  patch.u_mults = {4, 4};
  patch.v_knots = {0.0, 1.0};
  patch.v_mults = {4, 4};
  for (int i = 0; i < 4; ++i) {
    for (int j = 0; j < 4; ++j) {
      patch.poles.push_back(at(i, j));
    }
  }
  return patch;
}

// A bar 30 mm long whose section is a lens 20 mm wide with an area of
// 126 mm2, `top` times as large at its upper end: its two sides meet in
// sharp edges, so that both ends have two sides that are points.
std::vector<SurfacePatch> lens_bar(double top) {
  const auto point = [top](int i, double side, double up) {
    constexpr double kAlong[] = {-10.0, -5.0, 5.0, 10.0};
    constexpr double kAcross[] = {0.0, 6.0, 6.0, 0.0};
    const double scale = 1.0 + (top - 1.0) * up;
    return gp_Pnt(scale * kAlong[i], scale * side * kAcross[i], 30.0 * up);
  };
  std::vector<SurfacePatch> patches;
  patches.push_back(patch_at("F1:lower", [&](int i, int j) { return point(i, -1.0, j / 3.0); }));
  patches.push_back(patch_at("F1:upper", [&](int i, int j) { return point(i, 1.0, j / 3.0); }));
  const auto end = [&](double up) { return [&point, up](int i, int j) { return point(i, 2.0 * j / 3.0 - 1.0, up); }; };
  patches.push_back(patch_at("F1:root", end(0.0)));
  if (top > 0.0) {
    patches.push_back(patch_at("F1:tip", end(1.0)));
  }
  return patches;
}

int planes(const Shape& shape) {
  int n = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_Plane) {
      ++n;
    }
  }
  return n;
}

void test_flat_ends_are_plane_faces() {
  const ShapePtr bar = mitcad::geometry::patch_body(lens_bar(1.0), true, 1e-6, true);
  CHECK(BRepCheck_Analyzer(bar->occt()).IsValid());
  CHECK(count(*bar, TopAbs_SOLID) == 1);
  CHECK(bar->face_count() == 4);
  CHECK(bar->edge_count() == 6);
  CHECK(planes(*bar) == 2);
  for (const char* name : {"F1:lower", "F1:upper", "F1:root", "F1:tip"}) {
    CHECK(bar->find_faces(name).size() == 1);
  }
  CHECK_NEAR(solid_volume(*bar), 126.0 * 30.0);
  // Its ends keep their own surfaces when nobody asks for planes.
  const ShapePtr kept = mitcad::geometry::patch_body(lens_bar(1.0), true, 1e-6);
  CHECK(planes(*kept) == 0);
  CHECK_NEAR(solid_volume(*kept), 126.0 * 30.0);
}

void test_a_bar_drawn_in_to_a_point() {
  const ShapePtr bar = mitcad::geometry::patch_body(lens_bar(0.0), true, 1e-6, true);
  CHECK(BRepCheck_Analyzer(bar->occt()).IsValid());
  CHECK(count(*bar, TopAbs_SOLID) == 1);
  CHECK(bar->face_count() == 3);
  CHECK(planes(*bar) == 1);
  CHECK_NEAR(solid_volume(*bar), 126.0 * 30.0 / 3.0);
}

} // namespace

MITCAD_BUNDLED_TEST(form) {
  test::guarded("patches close into a named solid", test_patches_close_into_a_named_solid);
  test::guarded("open and broken patches are refused", test_open_and_broken_patches_are_refused);
  test::guarded("flat ends are plane faces", test_flat_ends_are_plane_faces);
  test::guarded("a bar drawn in to a point", test_a_bar_drawn_in_to_a_point);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("form: all checks passed\n");
  return 0;
}
