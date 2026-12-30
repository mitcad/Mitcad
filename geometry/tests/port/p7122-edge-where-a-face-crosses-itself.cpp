// SPDX-License-Identifier: MIT
// Port patch 7122 (mitcad#7122), its projection of an edge on a spline face:
// an edge that starts where the face passes through itself gets a 2D curve on
// the fold it lies on.
//
// The reported joint of two lofts was slow to shell: faces extended past the
// body fold through themselves, and a neighbour's border that runs along one
// of them was split at such a fold. The 2D curve of a piece started on the
// other fold, up to 68 mm beside itself, and the edge's tolerance became up
// to 26.6 mm.
//
// Here a face whose section is a loop, 1 mm across and 10 mm wide, and
// pieces of that section at mid width that start or end where the loop
// closes. They lie exactly on the face, so no tolerance may grow.

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <BOPTools_AlgoTools2D.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRep_Tool.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <IntTools_Context.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <Precision.hxx>
#include <Standard_Handle.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHalfWidth = 5.0; // mm

// The loop's poles: x = 0.5 + 22 s^3 - 4.5 s with s = u - 0.5, symmetric about
// x = 0.5, so that it closes at s = -sqrt(4.5 / 22) and sqrt(4.5 / 22).
constexpr double kLoop[4][2] = {{0.0, 0.0}, {4.0, 3.0}, {-3.0, 3.0}, {1.0, 0.0}};

occ::handle<Geom_BSplineCurve> loop() {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  for (int i = 0; i < 4; ++i) {
    poles(i + 1) = gp_Pnt(kLoop[i][0], 0.0, kLoop[i][1]);
  }
  NCollection_Array1<double> knots(1, 2);
  knots(1) = 0.0;
  knots(2) = 1.0;
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities.Init(4);
  return new Geom_BSplineCurve(poles, knots, multiplicities, 3);
}

TopoDS_Face looped_face() {
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 2);
  for (int i = 0; i < 4; ++i) {
    poles(i + 1, 1) = gp_Pnt(kLoop[i][0], -kHalfWidth, kLoop[i][1]);
    poles(i + 1, 2) = gp_Pnt(kLoop[i][0], kHalfWidth, kLoop[i][1]);
  }
  NCollection_Array1<double> along(1, 2), across(1, 2);
  along(1)  = 0.0;
  along(2)  = 1.0;
  across(1) = -kHalfWidth;
  across(2) = kHalfWidth;
  NCollection_Array1<int> of_along(1, 2), of_across(1, 2);
  of_along.Init(4);
  of_across.Init(2);
  const occ::handle<Geom_Surface> surface =
      new Geom_BSplineSurface(poles, along, across, of_along, of_across, 3, 1);
  return BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Face();
}

// The piece of the loop from one parameter to another, projected on the face.
void check_piece(const char* what, const TopoDS_Face& face, double from, double to, bool is_turned) {
  occ::handle<Geom_BSplineCurve> curve = loop();
  if (is_turned) {
    curve->Reverse(); // over 0 to 1 again
    const double first = 1.0 - to;
    to                 = 1.0 - from;
    from               = first;
  }
  const TopoDS_Edge edge = BRepBuilderAPI_MakeEdge(curve, from, to).Edge();
  CHECK(!edge.IsNull());
  if (edge.IsNull()) {
    return;
  }
  BOPTools_AlgoTools2D::BuildPCurveForEdgeOnFace(edge, face, new IntTools_Context());
  double                          first = 0.0, last = 0.0;
  const occ::handle<Geom2d_Curve> flat = BRep_Tool::CurveOnSurface(edge, face, first, last);
  CHECK(!flat.IsNull());
  if (flat.IsNull()) {
    return;
  }
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(face);
  double                          off = 0.0, beside = 0.0;
  for (int i = 0; i <= 50; ++i) {
    const double   at = from + (to - from) * i / 50.0;
    const gp_Pnt2d uv = flat->Value(at);
    off               = std::max(off, surface->Value(uv.X(), uv.Y()).Distance(curve->Value(at)));
    // the face's u is the loop's own parameter
    beside = std::max(beside, std::abs(uv.X() - (is_turned ? 1.0 - at : at)));
  }
  std::printf("%s%s, %.3f to %.3f: tolerance %.3g, off by %.3g, beside in u by %.3g\n", what,
              is_turned ? ", turned" : "", from, to, BRep_Tool::Tolerance(edge), off, beside);
  CHECK(BRep_Tool::Tolerance(edge) <= 2.0e-7);
  CHECK(off <= 2.0e-7);
  CHECK(beside <= 1.0e-6);
}

void test_edge_starts_on_its_own_fold() {
  const TopoDS_Face face = looped_face();
  CHECK(!face.IsNull());
  if (face.IsNull()) {
    return;
  }
  const double half   = std::sqrt(4.5 / 22.0);
  const double first  = 0.5 - half; // where the loop closes, on its two folds
  const double second = 0.5 + half;
  for (const double part : {0.05, 0.3, 1.0}) {
    for (const bool is_turned : {false, true}) {
      check_piece("on from the second fold", face, second, second + part * (1.0 - second), is_turned);
      check_piece("up to the first fold", face, first - part * first, first, is_turned);
      check_piece("into the loop", face, first, first + 0.9 * part * (second - first), is_turned);
      check_piece("out of the loop", face, second - 0.9 * part * (second - first), second, is_turned);
    }
  }
}

} // namespace

MITCAD_PORT_TEST("7122", test_edge_starts_on_its_own_fold);
