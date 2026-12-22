// SPDX-License-Identifier: MIT
// Port patch 5788 (mitcad#5788): a section line's end that lies where a
// surface closes without being periodic takes the end of the surface's
// range nearer the line's next point.
//
// A reported funnel's spout, a 40 mm extrusion downwards of the bottom face
// of a loft that widens from radius 9 at z = 0 to radius 40 at z = 50, was
// joined onto the loft; the two sides meet only along the bottom circle,
// where both end. The face/face section of the loft's side and the spout's
// side gave a curve with a reached tolerance of 18 mm (the circle's
// diameter), and the exact join widened the vertex at the seam to 13.9 mm.
// The test rebuilds that with OCCT alone: a ruled or smooth loft between
// two periodic B-spline circles and the extrusion of a separate,
// non-periodic copy of the bottom circle (closed, not periodic), the
// circles exact rational conversions or non-rational approximations of
// degree 9. The walking line from the seam point ran at the extrusion's U
// at the end of its range, but its recomputed end was projected to U = 0,
// the other end; the line's approximation ran across the whole surface
// (17.6 mm and 17.8 mm reached tolerances without the patch). Expected:
// every section curve within the import's geometric tolerance (0.01 mm),
// and the join one valid solid of 4 faces whose tolerances stay within it.

#include <algorithm>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomConvert.hxx>
#include <GeomConvert_ApproxCurve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Circle.hxx>
#include <IntTools_Curve.hxx>
#include <IntTools_FaceFace.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Sequence.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kTolerance = 0.01; // the import's geometric tolerance, mm

// A circle of radius r at height z as a non-periodic B-spline: the exact
// rational conversion, or a non-rational approximation of degree 9.
occ::handle<Geom_BSplineCurve> circle(double r, double z, bool rational) {
  const occ::handle<Geom_Circle> exact = new Geom_Circle(gp_Ax2(gp_Pnt(0.0, 0.0, z), gp::DZ()), r);
  occ::handle<Geom_BSplineCurve> spline;
  if (rational) {
    spline = GeomConvert::CurveToBSplineCurve(exact, Convert_TgtThetaOver2);
  } else {
    GeomConvert_ApproxCurve approx(exact, 1e-7, GeomAbs_C2, 40, 9);
    if (approx.HasResult()) {
      spline = approx.Curve();
    }
  }
  if (!spline.IsNull() && spline->IsPeriodic()) {
    spline->SetNotPeriodic();
  }
  return spline;
}

occ::handle<Geom_BSplineCurve> periodic_copy(const occ::handle<Geom_BSplineCurve>& curve) {
  occ::handle<Geom_BSplineCurve> copy = occ::down_cast<Geom_BSplineCurve>(curve->Copy());
  copy->SetPeriodic();
  return copy;
}

TopoDS_Wire wire_of(const occ::handle<Geom_BSplineCurve>& curve) {
  return BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(curve).Edge()).Wire();
}

// The face of a body that is not planar.
TopoDS_Face side_of(const TopoDS_Shape& body) {
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
      return face;
    }
  }
  return TopoDS_Face();
}

void check_spout_join(bool rational, bool ruled) {
  const char* what = rational ? (ruled ? "rational, ruled" : "rational, smooth")
                              : (ruled ? "approximated, ruled" : "approximated, smooth");
  const occ::handle<Geom_BSplineCurve> bottom = circle(9.0, 0.0, rational);
  const occ::handle<Geom_BSplineCurve> top = circle(40.0, 50.0, rational);
  CHECK(!bottom.IsNull() && !top.IsNull());
  if (bottom.IsNull() || top.IsNull()) {
    return;
  }

  BRepOffsetAPI_ThruSections loft_maker(true, ruled);
  loft_maker.AddWire(wire_of(periodic_copy(bottom)));
  loft_maker.AddWire(wire_of(periodic_copy(top)));
  loft_maker.Build();
  CHECK(loft_maker.IsDone());
  if (!loft_maker.IsDone()) {
    return;
  }
  const TopoDS_Shape loft = loft_maker.Shape();

  // The spout from a separate copy of the bottom circle, closed but not
  // periodic: its side is an extrusion closed in U without being periodic.
  const occ::handle<Geom_BSplineCurve> spout_circle = occ::down_cast<Geom_BSplineCurve>(bottom->Copy());
  const TopoDS_Face spout_top = BRepBuilderAPI_MakeFace(wire_of(spout_circle)).Face();
  const TopoDS_Shape spout = BRepPrimAPI_MakePrism(spout_top, gp_Vec(0.0, 0.0, -40.0)).Shape();

  const TopoDS_Face loft_side = side_of(loft);
  const TopoDS_Face spout_side = side_of(spout);
  CHECK(!loft_side.IsNull() && !spout_side.IsNull());
  if (loft_side.IsNull() || spout_side.IsNull()) {
    return;
  }
  CHECK(BRepAdaptor_Surface(spout_side).GetType() == GeomAbs_SurfaceOfExtrusion);

  IntTools_FaceFace section;
  section.SetParameters(true, true, true, 1e-7);
  section.Perform(loft_side, spout_side);
  section.PrepareLines3D(false);
  CHECK(section.IsDone());
  const NCollection_Sequence<IntTools_Curve>& lines = section.Lines();
  CHECK(lines.Length() > 0);
  double widest = 0.0;
  for (int i = 1; i <= lines.Length(); ++i) {
    widest = std::max(widest, lines(i).Tolerance());
  }
  std::printf("%s: %d section curves, largest reached tolerance %.3g\n", what, lines.Length(), widest);
  CHECK(widest <= kTolerance);

  // The exact join as MitCad's Join runs it.
  BRepAlgoAPI_Fuse fuse;
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(loft);
  tools.Append(spout);
  fuse.SetArguments(objects);
  fuse.SetTools(tools);
  fuse.SetNonDestructive(true);
  fuse.SetRunParallel(true);
  fuse.SetCheckInverted(false);
  fuse.Build();
  CHECK(fuse.IsDone());
  if (!fuse.IsDone()) {
    return;
  }
  fuse.SimplifyResult();
  const TopoDS_Shape joined = fuse.Shape();
  std::printf("%s: join of %d solids, %d faces, largest tolerance %.3g\n", what,
              port::count_of(joined, TopAbs_SOLID), port::count_of(joined, TopAbs_FACE),
              port::max_tolerance(joined));
  CHECK(port::valid(joined));
  CHECK(port::count_of(joined, TopAbs_SOLID) == 1);
  CHECK(port::count_of(joined, TopAbs_FACE) == 4);
  CHECK(port::max_tolerance(joined) <= kTolerance);
}

void test_spout_on_a_ruled_loft_of_rational_circles() { check_spout_join(true, true); }
void test_spout_on_a_smooth_loft_of_rational_circles() { check_spout_join(true, false); }
void test_spout_on_a_ruled_loft_of_approximated_circles() { check_spout_join(false, true); }
void test_spout_on_a_smooth_loft_of_approximated_circles() { check_spout_join(false, false); }

} // namespace

MITCAD_PORT_TEST("5788", test_spout_on_a_ruled_loft_of_rational_circles);
MITCAD_PORT_TEST("5788", test_spout_on_a_smooth_loft_of_rational_circles);
MITCAD_PORT_TEST("5788", test_spout_on_a_ruled_loft_of_approximated_circles);
MITCAD_PORT_TEST("5788", test_spout_on_a_smooth_loft_of_approximated_circles);
