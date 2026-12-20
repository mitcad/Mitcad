// SPDX-License-Identifier: MIT
// A symmetric Thicken of a sheet whose B-spline has an inner knot of the
// degree less one although the surface is smooth across it (mitcad#5672,
// the red dev after its fix): a surface loft through smooth closed
// sections with four rails has faces of degree 9 across with one knot of
// multiplicity 8 there, continuous in the first derivative by its knots
// and in the second within 1e-7 mm. The half-way offset of a symmetric
// thicken is an offset of that B-spline and only C0, which the kernel's
// offset refuses (its error 3); the split of the half-way sheet at its
// creases removes such a knot from a copy of the offset's basis instead of
// cutting the face there and leaves the offset on the basis it had, so the
// symmetric thicken failed at once while the one-sided one thickened.
//
// Here a bicubic patch, 60 x 40 mm bulged 6 mm, with a knot inserted twice
// in the middle across (exactly as smooth as before: C1 by its knots):
// thickened 2 mm symmetric, and 2 mm to one side for comparison, each is
// one valid solid whose volume is the sheet's area times the thickness
// within 2 % (the bulge bends it gently, radii of 50 mm and more), and the
// sheet itself is left as it was.

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/surfaces.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

namespace g = mitcad::geometry;

// The bicubic patch with its knot in the middle across (u = 0.5) of
// multiplicity 2.
occ::handle<Geom_BSplineSurface> knotted_patch() {
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int i = 1; i <= 4; ++i) {
    for (int j = 1; j <= 4; ++j) {
      const bool inner = (i == 2 || i == 3) && (j == 2 || j == 3);
      poles.SetValue(i, j, gp_Pnt(20.0 * (i - 1), 40.0 / 3.0 * (j - 1), inner ? 6.0 : 0.0));
    }
  }
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 1.0);
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities.SetValue(1, 4);
  multiplicities.SetValue(2, 4);
  occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(poles, knots, knots, multiplicities, multiplicities, 3, 3);
  surface->InsertUKnot(0.5, 2, 1.0e-12);
  return surface;
}

int solids_of(const g::Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape.occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

void test_a_sheet_smooth_across_a_doubled_knot_thickens_symmetrically() {
  const occ::handle<Geom_BSplineSurface> surface = knotted_patch();
  // The patch as built: C1 by its knots (the knot of multiplicity 2 in a
  // cubic), so its offset is only C0.
  CHECK(surface->NbUKnots() == 3);
  CHECK(surface->UMultiplicity(2) == 2);
  CHECK(surface->Continuity() == GeomAbs_C1);
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(surface, 1.0e-7).Face();
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  builder.Add(shell, face);
  const g::Shape sheet(shell, {{face, {"F2:patch(k)"}}});
  const double area = g::mass_properties(sheet).area;
  std::printf("the knotted patch: area %.6f mm2\n", area);
  CHECK(area > 2400.0);

  for (const bool symmetric : {true, false}) {
    const char* what = symmetric ? "2 mm symmetric" : "2 mm to one side";
    g::ShapePtr thick;
    try {
      thick = g::thicken("F3", sheet, 2.0, symmetric);
    } catch (const std::exception& error) {
      std::fprintf(stderr, "%s: %s\n", what, error.what());
    }
    CHECK(thick != nullptr);
    if (!thick) {
      continue;
    }
    const double volume = g::volume(*thick);
    const bool valid = BRepCheck_Analyzer(thick->occt()).IsValid();
    std::printf("%s: %d solids, volume %.6f mm3 (the area times 2 mm: %.6f), %s\n", what, solids_of(*thick), volume,
                2.0 * area, valid ? "valid" : "not valid");
    CHECK(solids_of(*thick) == 1);
    CHECK(valid);
    CHECK(std::abs(volume - 2.0 * area) <= 0.02 * 2.0 * area);
  }

  // The sheet is left as it was: its surface still has the knot twice.
  const occ::handle<Geom_BSplineSurface> after =
      occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(TopoDS::Face(sheet.face(0))));
  CHECK(!after.IsNull() && after->NbUKnots() == 3 && after->UMultiplicity(2) == 2);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(thicken_offset_basis_knot) {
  test::guarded("test_a_sheet_smooth_across_a_doubled_knot_thickens_symmetrically",
                test::test_a_sheet_smooth_across_a_doubled_knot_thickens_symmetrically);
  if (test::failures == 0) {
    std::puts("test_thicken_offset_basis_knot: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
