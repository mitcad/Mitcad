// SPDX-License-Identifier: MIT
// Port patch 5018: the defeaturing (BOPAlgo_RemoveFeatures) grows each face
// next to a removed feature with BRepLib::ExtendFace and trims it back by the
// gap's other faces. Stock it grew the face across all four sides of its
// parameter range, also across a side along which the face runs on
// tangentially into a face that stays (a rounding's edge on the floor it is
// tangent to): the growth lies on that face, the two trims end at places
// apart, and the gap is closed with a vertex of its size or not at all. With
// the patch such a side is not grown (mitcad#5018: on a reported plate the
// removal of a pocket's foot roundings left corner vertices of 2.4 to
// 2.9 mm at the far walls' B-spline foot patches).
//
// The pocket: a block 60 x 40 x 20 with a pocket 40 x 20 down to z = 4, its
// vertical corners rounded 3 and then its floor edges 2. The side wall
// y = 10's foot rounding and its two corner pieces removed: the far walls'
// foot roundings, tangent to the floor and to the far walls along their
// edges, grow to the side wall, and the corner becomes sharp (33.7 mm3
// taken). With the analytic faces the removal is right with and without the
// patch; with every face a B-spline surface (as the reported patches are)
// stock it was refused ("unable to remove the feature").

#include <cmath>

#include <BOPAlgo_Alerts.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Defeaturing.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_List.hxx>

#include "port_test.hpp"

namespace {

// The pocket with its rounded corners and floor; a null shape when a
// rounding fails.
TopoDS_Shape rounded_pocket() {
  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(60, 40, 20)).Shape();
  const TopoDS_Shape pocket = BRepPrimAPI_MakeBox(gp_Pnt(10, 10, 4), gp_Pnt(50, 30, 20)).Shape();
  const TopoDS_Shape cut = BRepAlgoAPI_Cut(block, pocket).Shape();
  const TopoDS_Shape corners = port::rounded(
      cut, port::edges_where(cut, [](const gp_Pnt& p) {
        return std::abs(p.Z() - 12.0) < 1e-6 && (std::abs(p.X() - 10.0) < 1e-6 || std::abs(p.X() - 50.0) < 1e-6) &&
               (std::abs(p.Y() - 10.0) < 1e-6 || std::abs(p.Y() - 30.0) < 1e-6);
      }),
      3.0);
  if (corners.IsNull()) {
    return corners;
  }
  return port::rounded(
      corners, port::edges_where(corners, [](const gp_Pnt& p) { return std::abs(p.Z() - 4.0) < 1e-6; }), 2.0);
}

// The side wall y = 10's foot rounding and its pieces at the two corners:
// the faces within x 10..50, y 10..13, z 4..6 that rise more than 1.
NCollection_List<TopoDS_Shape> side_wall_foot(const TopoDS_Shape& body) {
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(f.Current(), box, false, false);
    double x0 = 0, y0 = 0, z0 = 0, x1 = 0, y1 = 0, z1 = 0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (x0 > 10.0 - 1e-3 && x1 < 50.0 + 1e-3 && y0 > 10.0 - 1e-3 && y1 < 13.0 + 1e-3 && z0 > 4.0 - 1e-3 &&
        z1 < 6.0 + 1e-3 && z1 - z0 > 1.0) {
      faces.Append(f.Current());
    }
  }
  return faces;
}

// The removal from `body` with the faces next to the gap grown by at most
// `reach` (0: the kernel's own): not refused, valid, the faces gone and no
// tolerance of 1e-3 or more. Returns the volume taken (-1 when refused).
double foot_removed(const TopoDS_Shape& body, double reach) {
  const NCollection_List<TopoDS_Shape> faces = side_wall_foot(body);
  CHECK(faces.Extent() == 3);
  BRepAlgoAPI_Defeaturing maker;
  maker.SetShape(body);
  maker.AddFacesToRemove(faces);
  maker.SetRunParallel(false);
  maker.SetToFillHistory(true);
  maker.SetMaximumFaceExtension(reach);
  maker.Build();
  CHECK(maker.IsDone());
  CHECK(!maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature)));
  if (!maker.IsDone() || maker.HasWarning(STANDARD_TYPE(BOPAlgo_AlertUnableToRemoveTheFeature))) {
    return -1.0;
  }
  const TopoDS_Shape shape = maker.Shape();
  CHECK(port::valid(shape));
  for (NCollection_List<TopoDS_Shape>::Iterator it(faces); it.More(); it.Next()) {
    CHECK(maker.IsDeleted(it.Value()));
  }
  CHECK(port::max_tolerance(shape) < 1e-3);
  return port::volume_of(body) - port::volume_of(shape);
}

// The analytic pocket's removal takes the foot rounding's 34 mm of
// (4 - pi) mm2 and the two corners: about 33.7 mm3.
void test_analytic_pocket_foot_removed() {
  const TopoDS_Shape body = rounded_pocket();
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  const double taken = foot_removed(body, 0.0);
  CHECK(taken > 33.5 && taken < 33.9);
}

// The pocket with every face a B-spline surface, its removal at `reach`
// taking what the analytic pocket's takes (within 0.05 mm3).
void bspline_pocket_foot_removed(double reach) {
  const TopoDS_Shape analytic = rounded_pocket();
  CHECK(!analytic.IsNull());
  if (analytic.IsNull()) {
    return;
  }
  BRepBuilderAPI_NurbsConvert convert(analytic, true);
  const TopoDS_Shape body = convert.Shape();
  CHECK(port::valid(body));
  CHECK_NEAR_TOL(port::volume_of(body), port::volume_of(analytic), 1e-7);
  const double expected = foot_removed(analytic, 0.0);
  const double taken = foot_removed(body, reach);
  CHECK(std::abs(taken - expected) < 0.05);
}

void test_bspline_pocket_foot_removed_at_the_kernels_reach() {
  bspline_pocket_foot_removed(0.0);
}

void test_bspline_pocket_foot_removed_with_a_reach_of_4() {
  bspline_pocket_foot_removed(4.0);
}

} // namespace

MITCAD_PORT_TEST("5018", test_analytic_pocket_foot_removed);
MITCAD_PORT_TEST("5018", test_bspline_pocket_foot_removed_at_the_kernels_reach);
MITCAD_PORT_TEST("5018", test_bspline_pocket_foot_removed_with_a_reach_of_4);
