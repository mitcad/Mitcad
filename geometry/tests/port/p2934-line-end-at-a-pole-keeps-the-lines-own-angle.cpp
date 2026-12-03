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

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <Geom2d_Curve.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BezierCurve.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Sequence.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt2d.hxx>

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

// The bowl's wall: its face of revolution.
TopoDS_Face wall(const TopoDS_Shape& body) {
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current()), false).GetType() == GeomAbs_SurfaceOfRevolution) {
      return TopoDS::Face(f.Current());
    }
  }
  return TopoDS_Face();
}

// Whether the curve stays within the face's surface's parameter ranges
// (to 1e-6) at 201 points.
bool inside_ranges(const occ::handle<Geom2d_Curve>& curve, const TopoDS_Face& face) {
  if (curve.IsNull()) {
    return false;
  }
  const BRepAdaptor_Surface surface(face, false);
  const double              tol   = 1e-6;
  const double              first = curve->FirstParameter();
  const double              last  = curve->LastParameter();
  for (int i = 0; i <= 200; ++i) {
    const gp_Pnt2d p = curve->Value(first + (last - first) * i / 200.0);
    if (p.X() < surface.FirstUParameter() - tol || p.X() > surface.LastUParameter() + tol ||
        p.Y() < surface.FirstVParameter() - tol || p.Y() > surface.LastVParameter() + tol) {
      std::fprintf(stderr, "curve point (%.6f, %.6f) outside the face's ranges\n", p.X(), p.Y());
      return false;
    }
  }
  return true;
}

// The walls' intersection: two lines from the origin to (0, 50, 50), each
// with its curves on both walls within their parameter ranges.
void test_walls_crossing_through_both_poles() {
  const TopoDS_Face first  = wall(bowl(true));
  const TopoDS_Face second = wall(bowl(false));
  CHECK(!first.IsNull() && !second.IsNull());
  if (first.IsNull() || second.IsNull()) {
    return;
  }
  IntTools_FaceFace intersection;
  intersection.SetParameters(true, true, true, 1e-7);
  intersection.Perform(first, second);
  CHECK(intersection.IsDone());
  if (!intersection.IsDone()) {
    return;
  }
  intersection.PrepareLines3D(false);
  const NCollection_Sequence<IntTools_Curve>& lines = intersection.Lines();
  CHECK(lines.Length() == 2);
  for (int i = 1; i <= lines.Length(); ++i) {
    CHECK(inside_ranges(lines(i).FirstCurve2d(), first));
    CHECK(inside_ranges(lines(i).SecondCurve2d(), second));
  }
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

MITCAD_PORT_TEST("2934", test_walls_crossing_through_both_poles);
MITCAD_PORT_TEST("2934", test_fuse_common_cut_of_the_bowls);
