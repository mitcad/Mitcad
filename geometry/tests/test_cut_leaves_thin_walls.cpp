// SPDX-License-Identifier: MIT
// Cuts that leave a very thin wall or ring (mitcad#8038). Two checks of a
// cut's result (geometry/src/boolean.cpp) took such a body for a wrong one
// and made the cut again with a fuzzy value that swallowed the wall:
// bounds_no_material looked for material a fixed 1e-4 mm behind each new
// face, beyond a thinner wall, and keeps_inside_of_tool asked for a point
// inside a ring thinner than interior_point's step and got its centre of
// mass, on the axis, inside the tool. Each body is compared by its faces,
// area and volume with what the measures give, at 1/100, 1 and 1000 times
// its size. (A wall of no thickness still goes: test_cut_wall_between_pockets.)

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/contact.hpp"

namespace {

namespace g = mitcad::geometry;
using test::kPi;

constexpr double kThin = 2.0e-5; // the walls (mm at size 1)
constexpr double kRing = 1.0e-3; // how far the rings stand out of the bore

// A wall no thicker than this has no thickness: the distance within which
// shapes touch, 1e-6 mm, and both faces' tolerances, 1e-7 mm each (W-168).
constexpr double kCoincident = 1.2e-6;
constexpr double kThinnest = 3.0e-6; // a floor just above what goes

struct Expected {
  int faces;
  double area;
  double volume;
  double target; // the target's volume, which the integrals' noise goes by
};

gp_Ax2 upright(double x, double y, double z) { return gp_Ax2(gp_Pnt(x, y, z), gp_Dir(0.0, 0.0, 1.0)); }

// The plain cut: one valid piece with the expected faces, area and volume.
void check_cut(const char* what, double size, const TopoDS_Shape& body, const TopoDS_Shape& cutter,
               const Expected& expected) {
  const int failed = test::failures;
  const g::Shape target(body);
  const g::Shape tool(cutter);
  const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&target}, tool);
  CHECK(cut.touched == std::vector<bool>{true});
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() == 1) {
    const TopoDS_Shape& result = cut.pieces.front().shape->occt();
    CHECK(BRepCheck_Analyzer(result).IsValid());
    int faces = 0;
    for (TopExp_Explorer it(result, TopAbs_FACE); it.More(); it.Next()) {
      ++faces;
    }
    GProp_GProps volume;
    BRepGProp::VolumeProperties(result, volume);
    GProp_GProps area;
    BRepGProp::SurfaceProperties(result, area);
    std::printf("%s, size %g: %d faces of %d, area %.12g of %.12g, volume %.12g of %.12g\n", what, size, faces,
                expected.faces, area.Mass(), expected.area, volume.Mass(), expected.volume);
    CHECK(faces == expected.faces);
    CHECK(std::abs(area.Mass() - expected.area) < 1.0e-5 * expected.area);
    CHECK(std::abs(volume.Mass() - expected.volume) < 1.0e-9 * expected.target);
  }
  if (test::failures != failed) {
    std::fprintf(stderr, "%s, size %g: failed\n", what, size);
  }
}

// A block 60 x 40 x 25 with a hole and a pocket that leave a floor, and a
// pocket that leaves a side, kThin thick; a cylinder bored kThin smaller.
void test_walls() {
  for (const double s : {0.01, 1.0, 1000.0}) {
    const double thin = kThin * s;
    if (thin <= kCoincident) {
      continue; // the wall's faces touch
    }
    const TopoDS_Shape block = BRepPrimAPI_MakeBox(60.0 * s, 40.0 * s, 25.0 * s).Shape();
    const double volume = 60000.0 * s * s * s;
    const double area = 9800.0 * s * s;

    const double r = 5.0 * s;
    const double deep = 25.0 * s - thin;
    check_cut("a hole's floor", s, block,
              BRepPrimAPI_MakeCylinder(upright(30.0 * s, 20.0 * s, thin), r, 30.0 * s).Shape(),
              {8, area + 2.0 * kPi * r * deep, volume - kPi * r * r * deep, volume});
    check_cut("a pocket's floor", s, block,
              BRepPrimAPI_MakeBox(gp_Pnt(20.0 * s, 10.0 * s, thin), 20.0 * s, 15.0 * s, 30.0 * s).Shape(),
              {11, area + 70.0 * s * deep, volume - 300.0 * s * s * deep, volume});
    // 20 long less the wall, 15 wide, 12 deep.
    const double wide = 20.0 * s - thin;
    check_cut("a pocket's side", s, block,
              BRepPrimAPI_MakeBox(gp_Pnt(thin, 10.0 * s, 13.0 * s), wide, 15.0 * s, 30.0 * s).Shape(),
              {11, area + 2.0 * (wide + 15.0 * s) * 12.0 * s, volume - wide * 180.0 * s * s, volume});

    const double outer = 10.0 * s;
    const double bore = outer - thin;
    const double height = 25.0 * s;
    const double ends = kPi * thin * (outer + bore);
    check_cut("a bored cylinder", s, BRepPrimAPI_MakeCylinder(outer, height).Shape(),
              BRepPrimAPI_MakeCylinder(upright(0.0, 0.0, -s), bore, height + 2.0 * s).Shape(),
              {4, 2.0 * kPi * (outer + bore) * height + 2.0 * ends, ends * height, kPi * outer * outer * height});
  }
  const double deep = 25.0 - kThinnest;
  check_cut("a hole's thinnest floor", 1.0, BRepPrimAPI_MakeBox(60.0, 40.0, 25.0).Shape(),
            BRepPrimAPI_MakeCylinder(upright(30.0, 20.0, kThinnest), 5.0, 30.0).Shape(),
            {8, 9800.0 + 10.0 * kPi * deep, 60000.0 - 25.0 * kPi * deep, 60000.0});
}

// A ball and a cone of radius 10 bored through with radius 9.999.
void test_rings() {
  for (const double s : {0.01, 1.0, 1000.0}) {
    const double outer = 10.0 * s;
    const double out = kRing * s;
    const double bore = outer - out;
    const TopoDS_Shape cutter =
        BRepPrimAPI_MakeCylinder(upright(0.0, 0.0, -12.0 * s), bore, 24.0 * s).Shape();

    // The ring is as high, up and down, as the bore's rim on the ball.
    const double half = std::sqrt(out * (outer + bore));
    check_cut("a bored ball", s, BRepPrimAPI_MakeSphere(outer).Shape(), cutter,
              {2, 4.0 * kPi * half * (outer + bore), 4.0 / 3.0 * kPi * half * half * half,
               4.0 / 3.0 * kPi * outer * outer * outer});

    // The cone narrows by half its height: a ring with a triangular section,
    // `out` wide at the base and twice that high.
    const double top = 5.0 * s;
    const double height = 10.0 * s;
    const double cone = kPi * height * (outer * outer + outer * top + top * top) / 3.0;
    check_cut("a bored cone", s, BRepPrimAPI_MakeCone(outer, top, height).Shape(), cutter,
              {3, kPi * (outer + bore) * out * (1.0 + std::sqrt(5.0)) + 4.0 * kPi * bore * out,
               2.0 * kPi * out * out * (bore + out / 3.0), cone});
  }
}

// A thin tube pushed over a rod touches it: the tube's centre of mass lies in
// the rod, and was taken for a point of the tube (interior_point's other
// callers take none now where they have no proof).
void test_a_thin_tube_only_touches_its_rod() {
  const g::Shape rod(BRepPrimAPI_MakeCylinder(10.0, 20.0).Shape());
  const g::Shape filled(BRepPrimAPI_MakeCylinder(10.0 + kRing, 20.0).Shape());
  const g::BooleanResult tube = g::boolean(g::BooleanOp::Cut, {&filled}, rod);
  CHECK(tube.pieces.size() == 1);
  if (tube.pieces.size() == 1) {
    CHECK(g::tool_contacts(*tube.pieces.front().shape, {&rod}) ==
          std::vector<g::ToolContact>{g::ToolContact::Touches});
  }
}

} // namespace

MITCAD_BUNDLED_TEST(cut_leaves_thin_walls) {
  test::guarded("test_walls", test_walls);
  test::guarded("test_rings", test_rings);
  test::guarded("test_a_thin_tube_only_touches_its_rod", test_a_thin_tube_only_touches_its_rod);
  if (test::failures == 0) {
    std::puts("test_cut_leaves_thin_walls: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
