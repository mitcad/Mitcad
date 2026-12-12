// SPDX-License-Identifier: MIT
// Port patch 4457: the draft tilts a side stored as a B-spline surface that
// is linear along a direction (an extruded spline's side as a file stores
// it) as the extrusion it is, as patch 2971 tilts a surface of linear
// extrusion and patch 3597 one extruded within 45 degrees of the pull
// direction (mitcad#4457). Without the patch the draft refuses such a face
// (only planes, cylinders, cones and surfaces of linear extrusion are
// drafted).
//
// With OCCT alone: the closed C2 cubic spline of p2971 (through eight
// points, a convex outline) extruded 25 up, its side converted to a B-spline
// surface (cubic along the outline, degree 1 with two poles up):
// - only the side converted (ShapeCustom::ConvertToBSpline, the planes and
//   the seam's line kept), and every face and edge converted
//   (BRepBuilderAPI_NurbsConvert, the seam a B-spline curve of degree 1):
//   the side drafted 3 degrees outward and inward about the bottom plane,
//   valid, three faces, the volume of the drafted extrusion (25 A +- L t
//   25^2 / 2 + pi t^2 25^3 / 3, as p2971);
// - the side converted, its top rim rounded with 3, the rounding taken away
//   (Defeaturing, the side grown back along its own surface), the side
//   drafted 3 degrees outward and the top rim rounded again with 3: each
//   step valid, the drafted volume as above;
// - the outline extruded 25 along a direction 15 degrees off the pull,
//   converted, drafted 3 degrees about the bottom: valid (patch 3597's
//   rule); 46 degrees off: refused;
// - refused as before: the side of a ruled loft between the outline and a
//   smaller copy of it shifted 25 up (linear up, its rulings not parallel),
//   and of a smooth loft through three such sections (doubly curved).

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_HArray1.hxx>
#include <ShapeCustom.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHeight = 25.0;

struct Outline {
  TopoDS_Wire wire;
  TopoDS_Face face;
  double area = 0.0;
  double length = 0.0;
};

// p2971's outline: the closed C2 cubic spline through the eight points,
// parameterised by chord length.
Outline outline() {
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
  Outline result;
  result.wire = BRepBuilderAPI_MakeWire(edge).Wire();
  result.face = BRepBuilderAPI_MakeFace(result.wire, true).Face();
  result.area = port::area_of(result.face);
  result.length = GCPnts_AbscissaPoint::Length(BRepAdaptor_Curve(edge));
  return result;
}

// The faces of the shape whose surface is of the type.
std::vector<TopoDS_Face> faces_of(const TopoDS_Shape& shape, GeomAbs_SurfaceType type) {
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == type) {
      faces.push_back(TopoDS::Face(f.Current()));
    }
  }
  return faces;
}

// The face that runs from the bottom (z = 0) to `top`: the side.
TopoDS_Face side_of(const TopoDS_Shape& shape, double top) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(f.Current(), box, false, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0) < 0.5 && std::abs(z1 - top) < 0.5 && x1 - x0 > 50.0) {
      return TopoDS::Face(f.Current());
    }
  }
  return TopoDS_Face();
}

// Whether the face's surface is a B-spline surface linear along v, as a
// file stores an extruded side.
bool linear_bspline(const TopoDS_Face& face) {
  const occ::handle<Geom_BSplineSurface> surface = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(face));
  return !surface.IsNull() && surface->VDegree() == 1 && surface->NbVPoles() == 2;
}

// The side drafted by `angle` (radians; negative: outward) about the bottom
// plane, the pull +Z; a null shape where the draft refuses the side or
// fails.
TopoDS_Shape drafted(const TopoDS_Shape& body, const TopoDS_Face& side, double angle) {
  if (side.IsNull()) {
    return TopoDS_Shape();
  }
  try {
    OCC_CATCH_SIGNALS
    BRepOffsetAPI_DraftAngle draft(body);
    draft.Add(side, gp::DZ(), angle, gp_Pln(gp::Origin(), gp::DZ()));
    if (!draft.AddDone()) {
      return TopoDS_Shape();
    }
    draft.Build();
    return draft.IsDone() ? draft.Shape() : TopoDS_Shape();
  } catch (const Standard_Failure& failure) {
    std::printf("draft: %s\n", failure.what());
    return TopoDS_Shape();
  }
}

// The volume of the outline extruded 25 up with its side drafted by t =
// tan(angle) outward (sense 1) or inward (-1).
double drafted_volume(const Outline& base, double sense) {
  const double t = std::tan(3.0 * test::kPi / 180.0);
  return kHeight * base.area + sense * base.length * t * kHeight * kHeight / 2.0 +
         test::kPi * t * t * kHeight * kHeight * kHeight / 3.0;
}

void check_drafted_both_ways(const char* what, const TopoDS_Shape& body, const Outline& base) {
  const TopoDS_Face side = side_of(body, kHeight);
  CHECK(linear_bspline(side));
  for (const double sense : {1.0, -1.0}) {
    const TopoDS_Shape result = drafted(body, side, -sense * 3.0 * test::kPi / 180.0);
    std::printf("%s, drafted %s: valid %d, volume %.6g (expected %.6g)\n", what, sense > 0.0 ? "outward" : "inward",
                port::valid(result) ? 1 : 0, result.IsNull() ? 0.0 : port::volume_of(result),
                drafted_volume(base, sense));
    CHECK(port::valid(result));
    if (result.IsNull()) {
      continue;
    }
    CHECK(port::count_of(result, TopAbs_SOLID) == 1);
    CHECK(port::count_of(result, TopAbs_FACE) == 3);
    CHECK_NEAR_TOL(port::volume_of(result), drafted_volume(base, sense), 1e-4);
  }
}

void test_bspline_side_drafted_both_ways() {
  const Outline base = outline();
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(base.face, gp_Vec(0, 0, kHeight));
  // Only the side converted: the planes and the seam's line kept.
  const TopoDS_Shape side_only = ShapeCustom::ConvertToBSpline(prism, true, false, false, false);
  CHECK(faces_of(side_only, GeomAbs_Plane).size() == 2);
  CHECK(faces_of(side_only, GeomAbs_BSplineSurface).size() == 1);
  check_drafted_both_ways("the side converted", side_only, base);
  // Every face and edge converted: the seam a B-spline curve of degree 1.
  const TopoDS_Shape all = BRepBuilderAPI_NurbsConvert(prism, true).Shape();
  CHECK(faces_of(all, GeomAbs_BSplineSurface).size() == 3);
  check_drafted_both_ways("everything converted", all, base);
}

void test_bspline_side_rounding_taken_away_and_made_again() {
  const Outline base = outline();
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(base.face, gp_Vec(0, 0, kHeight));
  const TopoDS_Shape converted = ShapeCustom::ConvertToBSpline(prism, true, false, false, false);
  const auto at_top = [](const gp_Pnt& p) { return std::abs(p.Z() - kHeight) < 1e-6; };
  const std::vector<TopoDS_Edge> rim = port::edges_where(converted, at_top);
  CHECK(rim.size() == 1);
  const TopoDS_Shape rounded = port::rounded(converted, rim, 3.0);
  CHECK(port::valid(rounded));
  if (rounded.IsNull()) {
    return;
  }
  // The rounding: the face between the side and the top.
  std::vector<TopoDS_Face> rounding;
  for (const TopoDS_Face& face : faces_of(rounded, GeomAbs_BSplineSurface)) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(face, box, false, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > 20.0) {
      rounding.push_back(face);
    }
  }
  CHECK(rounding.size() == 1);
  BRepAlgoAPI_Defeaturing remover;
  remover.SetShape(rounded);
  for (const TopoDS_Face& face : rounding) {
    remover.AddFaceToRemove(face);
  }
  remover.SetRunParallel(false);
  remover.Build();
  CHECK(remover.IsDone() && !remover.HasErrors());
  if (!remover.IsDone() || remover.HasErrors()) {
    return;
  }
  const TopoDS_Shape sharp = remover.Shape();
  CHECK(port::valid(sharp));
  const TopoDS_Face side = side_of(sharp, kHeight);
  CHECK(!side.IsNull() && BRepAdaptor_Surface(side).GetType() == GeomAbs_BSplineSurface);
  const TopoDS_Shape result = drafted(sharp, side, -3.0 * test::kPi / 180.0);
  std::printf("the rounding taken away, drafted outward: valid %d, volume %.6g (expected %.6g)\n",
              port::valid(result) ? 1 : 0, result.IsNull() ? 0.0 : port::volume_of(result),
              drafted_volume(base, 1.0));
  CHECK(port::valid(result));
  if (result.IsNull()) {
    return;
  }
  CHECK_NEAR_TOL(port::volume_of(result), drafted_volume(base, 1.0), 1e-4);
  const std::vector<TopoDS_Edge> new_rim = port::edges_where(result, at_top);
  CHECK(new_rim.size() == 1);
  const TopoDS_Shape again = port::rounded(result, new_rim, 3.0);
  std::printf("the drafted rim rounded again: valid %d\n", port::valid(again) ? 1 : 0);
  CHECK(port::valid(again));
  CHECK(port::count_of(again, TopAbs_FACE) == 4);
}

void test_bspline_side_extruded_off_the_pull() {
  const Outline base = outline();
  for (const double degrees : {15.0, 46.0}) {
    const double off = degrees * test::kPi / 180.0;
    const TopoDS_Shape prism =
        BRepPrimAPI_MakePrism(base.face, gp_Vec(0.0, kHeight * std::sin(off), kHeight * std::cos(off)));
    const TopoDS_Shape converted = ShapeCustom::ConvertToBSpline(prism, true, false, false, false);
    const TopoDS_Face side = side_of(converted, kHeight * std::cos(off));
    CHECK(linear_bspline(side));
    const TopoDS_Shape result = drafted(converted, side, 3.0 * test::kPi / 180.0);
    std::printf("extruded %.0f degrees off the pull, drafted: done %d, valid %d\n", degrees, result.IsNull() ? 0 : 1,
                port::valid(result) ? 1 : 0);
    if (degrees < 45.0) {
      CHECK(port::valid(result));
      CHECK(port::count_of(result, TopAbs_SOLID) == 1);
      // Drafted inward from the bottom up: less than the slanted prism.
      CHECK(!result.IsNull() && port::volume_of(result) < port::volume_of(prism));
    } else {
      CHECK(result.IsNull());
    }
  }
}

void test_lofts_still_refused() {
  const Outline base = outline();
  const auto moved = [&](double scale, double dx, double dy, double dz) {
    gp_Trsf scaling;
    scaling.SetScale(gp::Origin(), scale);
    gp_Trsf shift;
    shift.SetTranslation(gp_Vec(dx, dy, dz));
    return TopoDS::Wire(BRepBuilderAPI_Transform(base.wire, shift * scaling, true).Shape());
  };
  const TopoDS_Wire low = base.wire;
  const TopoDS_Wire mid = moved(0.9, 2.0, 1.0, 12.5);
  const TopoDS_Wire high = moved(0.8, 5.0, 3.0, kHeight);
  for (const bool ruled : {true, false}) {
    BRepOffsetAPI_ThruSections loft(true, ruled);
    loft.AddWire(low);
    if (!ruled) {
      loft.AddWire(mid);
    }
    loft.AddWire(high);
    loft.Build();
    CHECK(loft.IsDone());
    if (!loft.IsDone()) {
      continue;
    }
    const std::vector<TopoDS_Face> sides = faces_of(loft.Shape(), GeomAbs_BSplineSurface);
    CHECK(sides.size() == 1);
    if (sides.size() != 1) {
      continue;
    }
    const TopoDS_Shape result = drafted(loft.Shape(), sides.front(), 3.0 * test::kPi / 180.0);
    std::printf("the %s loft's side drafted: done %d\n", ruled ? "ruled" : "smooth", result.IsNull() ? 0 : 1);
    CHECK(result.IsNull());
  }
}

MITCAD_PORT_TEST("4457", test_bspline_side_drafted_both_ways);
MITCAD_PORT_TEST("4457", test_bspline_side_rounding_taken_away_and_made_again);
MITCAD_PORT_TEST("4457", test_bspline_side_extruded_off_the_pull);
MITCAD_PORT_TEST("4457", test_lofts_still_refused);

} // namespace
