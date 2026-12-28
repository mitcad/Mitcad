// SPDX-License-Identifier: MIT
// Port patch 2934: an intersection line that ends at a pole lying on a
// seam keeps, on the other surface, the angle the line itself runs to there
// instead of the arbitrary one a projection onto that surface's own pole
// gives (mitcad#2934, GitHub mitcad/Mitcad#914).
//
// Two bowls with OCCT alone: one profile, a cubic Bezier from the axis at
// the origin (poles (0, 0), (50/3, 0), (100/3, 25), (50, 50) in radius and
// height, its tangent across the axis there), a line across the top and the
// axis, revolved a full turn about +Z in the XZ plane and about +Y in the
// XY plane. Their walls cross on a loop in the plane y = z through the
// origin, where both walls have their pole, and through (0, 50, 50), where
// the rims touch: two lines from the origin to (0, 50, 50). The line with
// x > 0 starts at the origin on the first wall's seam (angle 0); the
// boolean's line decomposition recomputed that end and took its second
// wall parameters from a projection onto the second wall, whose angle at
// its pole is arbitrary: 0.2036 (6.4868 in the line's period) instead of
// 2 pi. Its curve on the second wall crossed that wall's seam near the
// pole, the wall was split wrongly, and the fuse and the cut kept the first
// body as it was while the common part came out empty. Each body holds
// 56250 pi, the common part 15267.1139 (integrated in
// geometry.perpendicular_revolve_combine).

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>

#include "port_test.hpp"

namespace {

constexpr double kSize   = 50.0;
constexpr double kBody   = 56250.0 * test::kPi;
constexpr double kCommon = 15267.1139;

// The bowl about +Z (profile in the XZ plane) or about +Y (in the XY plane).
TopoDS_Shape bowl(bool about_z) {
  const auto at = [about_z](double r, double h) { return about_z ? gp_Pnt(r, 0.0, h) : gp_Pnt(r, h, 0.0); };
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = at(0.0, 0.0);
  poles(2) = at(kSize / 3.0, 0.0);
  poles(3) = at(2.0 * kSize / 3.0, kSize / 2.0);
  poles(4) = at(kSize, kSize);
  const TopoDS_Edge spline = BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)).Edge();
  const TopoDS_Edge top    = BRepBuilderAPI_MakeEdge(at(kSize, kSize), at(0.0, kSize)).Edge();
  const TopoDS_Edge axis   = BRepBuilderAPI_MakeEdge(at(0.0, kSize), at(0.0, 0.0)).Edge();
  const TopoDS_Face face   = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(spline, top, axis).Wire()).Face();
  return BRepPrimAPI_MakeRevol(face, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), about_z ? gp::DZ() : gp::DY()), 2.0 * test::kPi)
    .Shape();
}

// One valid solid of `expected` volume (relative 1e-5: the common volume's
// integration and the bodies' own volumes agree to that).
void check_solid(const char* what, const TopoDS_Shape& result, double expected) {
  const double volume = result.IsNull() ? 0.0 : port::volume_of(result);
  std::printf("%s: valid %d, %d solids, volume %.4f (expected %.4f)\n", what, port::valid(result) ? 1 : 0,
              result.IsNull() ? 0 : port::count_of(result, TopAbs_SOLID), volume, expected);
  CHECK(port::valid(result));
  CHECK(!result.IsNull() && port::count_of(result, TopAbs_SOLID) == 1);
  CHECK(std::abs(volume - expected) <= 1e-5 * expected);
}

// The fuse, the common part and the cut of the two bowls.
void test_fuse_common_cut_of_the_bowls() {
  const TopoDS_Shape a = bowl(true);
  const TopoDS_Shape b = bowl(false);
  CHECK(std::abs(port::volume_of(a) - kBody) <= 1e-6 * kBody);
  check_solid("fuse", BRepAlgoAPI_Fuse(a, b).Shape(), 2.0 * kBody - kCommon);
  check_solid("common", BRepAlgoAPI_Common(a, b).Shape(), kCommon);
  check_solid("cut", BRepAlgoAPI_Cut(a, b).Shape(), kBody - kCommon);
  check_solid("cut the other way", BRepAlgoAPI_Cut(b, a).Shape(), kBody - kCommon);
}

} // namespace

MITCAD_PORT_TEST("2934", test_fuse_common_cut_of_the_bowls);
