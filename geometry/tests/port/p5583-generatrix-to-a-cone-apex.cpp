// SPDX-License-Identifier: MIT
// Port patch 5583: the p-curve of a curve that runs to a cone's apex. ProjLib
// approximates the projection of a curve that is not a line or a conic
// (ProjLib_ComputeApprox) from the cone's parameters of points along it; at
// the apex the cone's U is not defined, and ElSLib gave the angle of the
// point's offset from the apex, a rounding error's direction. A generatrix
// written as a B-spline that ended 1e-13 mm from the apex got a U 1.5 rad
// off there, and its approximated p-curve ran diagonally across the face,
// about a millimetre off the edge (mitcad#5583: on two bodies of a design
// 0.0001 mm apart, the p-curve of one body's generatrix on the other body's
// quarter cone; with its tolerance grown to 1.06 mm the two cones were not
// found the same face, and the exact cut gave pieces turned inside out).
// With the patch U at the apex is taken where the curve leaves it.
//
// The cone: a quarter of a cone of radius 4.263 at its base, its apex 4.973
// above (BRepPrimAPI_MakeCone); the generatrix: a Bezier curve of degree 1
// from the base circle in the middle of the quarter to the apex, exactly
// and 1e-13 mm beside it in three directions.

#include <algorithm>
#include <cmath>

#include <BOPTools_AlgoTools2D.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepTools.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <GeomProjLib.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_ConicalSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <Precision.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Cone.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

// The quarter cone's conical face; a null face when there is none.
TopoDS_Face quarter_cone_face() {
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(4.263, 0.0, 4.973, 0.5 * std::acos(-1.0)).Shape();
  for (TopExp_Explorer f(cone, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    if (GeomAdaptor_Surface(BRep_Tool::Surface(face)).GetType() == GeomAbs_Cone) {
      return face;
    }
  }
  return TopoDS_Face();
}

// The offsets of the generatrix's end from the apex (mm).
const double kOffsets[][3] = {{0.0, 0.0, 0.0}, {1e-13, 0.0, 0.0}, {0.0, -1e-13, 0.0}, {-7e-14, 7e-14, 0.0}};

// The generatrix from the base circle at the face's middle U to the apex
// moved by `offset`, as a Bezier curve; `u` is set to that U.
occ::handle<Geom_BezierCurve> generatrix(const TopoDS_Face& face, const double offset[3], double& u) {
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  const gp_Pnt apex = occ::down_cast<Geom_ConicalSurface>(surface)->Apex();
  u = 0.5 * (u1 + u2);
  // The base end: of the two ends of the V range, the one farther from the apex.
  const gp_Pnt end1 = surface->Value(u, v1);
  const gp_Pnt end2 = surface->Value(u, v2);
  const gp_Pnt base = end1.Distance(apex) > end2.Distance(apex) ? end1 : end2;
  NCollection_Array1<gp_Pnt> poles(1, 2);
  poles(1) = base;
  poles(2) = gp_Pnt(apex.X() + offset[0], apex.Y() + offset[1], apex.Z() + offset[2]);
  return new Geom_BezierCurve(poles);
}

// The largest distance of the p-curve, on the surface, from the curve at
// interior points.
double deviation(const occ::handle<Geom_Curve>& curve, const occ::handle<Geom2d_Curve>& pcurve,
                 const occ::handle<Geom_Surface>& surface) {
  double worst = 0.0;
  for (const double t : {0.1, 0.25, 0.5, 0.75, 0.9}) {
    const gp_Pnt2d uv = pcurve->Value(t);
    worst = std::max(worst, surface->Value(uv.X(), uv.Y()).Distance(curve->Value(t)));
  }
  return worst;
}

// ProjLib alone (GeomProjLib::Curve2d): the p-curve ends at the
// generatrix's U at the apex too and lies on the curve.
void test_generatrix_to_the_apex_projected_by_projlib() {
  const TopoDS_Face face = quarter_cone_face();
  CHECK(!face.IsNull());
  if (face.IsNull()) {
    return;
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  for (const auto& offset : kOffsets) {
    double u = 0.0;
    const occ::handle<Geom_BezierCurve> curve = generatrix(face, offset, u);
    double tolerance = Precision::Confusion();
    const occ::handle<Geom2d_Curve> pcurve =
        GeomProjLib::Curve2d(curve, surface, u1 - 1.0, u2 + 1.0, v1 - 1.0, v2 + 1.0, tolerance);
    CHECK(!pcurve.IsNull());
    if (pcurve.IsNull()) {
      continue;
    }
    CHECK(std::abs(pcurve->Value(0.0).X() - u) < 1e-6);
    CHECK(std::abs(pcurve->Value(1.0).X() - u) < 1e-6);
    CHECK(deviation(curve, pcurve, surface) < 1e-6);
  }
}

// The boolean's p-curve of an edge on a face
// (BOPTools_AlgoTools2D::MakePCurveOnFace, as the cut builds the p-curve of
// one body's edge on the other body's face): its tolerance stays that of a
// curve lying on the face.
void test_generatrix_to_the_apex_pcurve_on_the_face() {
  const TopoDS_Face face = quarter_cone_face();
  CHECK(!face.IsNull());
  if (face.IsNull()) {
    return;
  }
  for (const auto& offset : kOffsets) {
    double u = 0.0;
    const occ::handle<Geom_BezierCurve> curve = generatrix(face, offset, u);
    occ::handle<Geom2d_Curve> pcurve;
    double tolerance = 0.0;
    try {
      OCC_CATCH_SIGNALS
      BOPTools_AlgoTools2D::MakePCurveOnFace(face, curve, 0.0, 1.0, pcurve, tolerance);
    } catch (const Standard_Failure&) {
      pcurve.Nullify();
    }
    CHECK(!pcurve.IsNull());
    if (pcurve.IsNull()) {
      continue;
    }
    CHECK(tolerance < 1e-6);
    CHECK(std::abs(pcurve->Value(1.0).X() - u) < 1e-6);
  }
}

} // namespace

MITCAD_PORT_TEST("5583", test_generatrix_to_the_apex_projected_by_projlib);
MITCAD_PORT_TEST("5583", test_generatrix_to_the_apex_pcurve_on_the_face);
