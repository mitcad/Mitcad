// SPDX-License-Identifier: MIT
// Port patch 2971: the draft tilts a face on a surface of linear extrusion
// along the pull direction (an extruded spline's side) about its section by
// the neutral plane, each ruling turned in the plane of the direction and
// the face's normal until it makes the draft angle with the direction
// (mitcad#2971). Without the patch the draft refuses such a face (only
// planes, cylinders and cones are drafted).
//
// With OCCT alone: the closed C2 cubic spline through eight points (60, 0),
// (42, 30), (0, 40), (-42, 30), (-60, 0), (-42, -28), (0, -35), (42, -28),
// parameterised by chord length (a convex outline), extruded 25 up; its side
// drafted 3 degrees about the bottom plane, outward and inward. Each level z
// of the drafted body is the outline offset by z tan 3 outward (inward), whose
// area is the outline's plus (less) its length times the offset plus pi times
// the offset squared: the volume is 25 A + (-) L t 25^2 / 2 + pi t^2 25^3 / 3.

#include <cmath>

#include <BRepAdaptor_Curve.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <Geom_BSplineCurve.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <NCollection_HArray1.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Pln.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHeight = 25.0;

struct Prism {
  TopoDS_Shape solid;
  double area = 0.0;
  double length = 0.0;
};

Prism spline_prism() {
  const double xy[8][2] = {{60, 0}, {42, 30}, {0, 40}, {-42, 30}, {-60, 0}, {-42, -28}, {0, -35}, {42, -28}};
  occ::handle<NCollection_HArray1<gp_Pnt>> points = new NCollection_HArray1<gp_Pnt>(1, 8);
  // A periodic interpolation takes one parameter more than points: the
  // closing chord's end.
  occ::handle<NCollection_HArray1<double>> params = new NCollection_HArray1<double>(1, 9);
  double along = 0.0;
  for (int i = 0; i < 8; ++i) {
    points->SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
    if (i > 0) {
      along += points->Value(i + 1).Distance(points->Value(i));
    }
    params->SetValue(i + 1, along);
  }
  params->SetValue(9, along + points->Value(8).Distance(points->Value(1)));
  GeomAPI_Interpolate interpolate(points, params, true, 1.0e-9);
  interpolate.Perform();
  CHECK(interpolate.IsDone());
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(interpolate.Curve());
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(edge).Wire(), true);
  Prism prism;
  prism.solid = BRepPrimAPI_MakePrism(base, gp_Vec(0, 0, kHeight));
  prism.area = port::area_of(base);
  prism.length = GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge));
  return prism;
}

TopoDS_Face side_of(const TopoDS_Shape& solid) {
  for (TopExp_Explorer it(solid, TopAbs_FACE); it.More(); it.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_SurfaceOfExtrusion) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

void test_spline_side_drafted_both_ways() {
  const Prism prism = spline_prism();
  const TopoDS_Face side = side_of(prism.solid);
  CHECK(!side.IsNull());
  const double t = std::tan(3.0 * test::kPi / 180.0);
  // The volumes outward and inward; their difference, 2 L t 25^2 / 2, holds
  // neither the outline's area nor the pi term: OCCT's default integration
  // of the planar spline face's area is some 2e-5 off (3.45 mm3 in 25 A),
  // the drafted solids' volumes are integrated to 1e-9.
  double volumes[2] = {0.0, 0.0};
  for (const double sense : {1.0, -1.0}) {
    BRepOffsetAPI_DraftAngle draft(prism.solid);
    // A negative angle tilts the side outward (adds material) with the
    // pull direction +Z.
    draft.Add(side, gp::DZ(), -sense * 3.0 * test::kPi / 180.0, gp_Pln(gp::Origin(), gp::DZ()));
    CHECK(draft.AddDone());
    if (!draft.AddDone()) {
      continue;
    }
    const TopoDS_Shape drafted = port::built(draft, "draft");
    CHECK(port::valid(drafted));
    if (drafted.IsNull()) {
      continue;
    }
    const double expected = kHeight * prism.area + sense * prism.length * t * kHeight * kHeight / 2.0 +
                            test::kPi * t * t * kHeight * kHeight * kHeight / 3.0;
    const double volume = port::volume_of(drafted);
    CHECK_NEAR_TOL(volume, expected, 1e-4);
    CHECK(port::count_of(drafted, TopAbs_FACE) == 3);
    volumes[sense > 0.0 ? 0 : 1] = volume;
  }
  CHECK_NEAR_TOL(volumes[0] - volumes[1], prism.length * t * kHeight * kHeight, 1e-6);
}

} // namespace

MITCAD_PORT_TEST("2971", test_spline_side_drafted_both_ways);
