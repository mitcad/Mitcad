// SPDX-License-Identifier: MIT
// Port patch 4257 (mitcad#4257, follow-up of mitcad#4249): the thick solid
// of a prism whose side is a surface of linear extrusion, with a box notch
// cut into the side at the top, the top removed. The plane of the top meets
// the offset of the side all round, the section closed where the outline
// closes, and the notch cuts it in two pieces on the top. TrimEdge took the
// vertex at the closure at the curve's start for the piece lying at the
// curve's end, and trimmed that piece from the start to the notch's wall,
// across the notch: the side's offset ran over the opening, the top came
// back across it, and the wall had no inside along the notch (9 faces, a
// point under the removed top inside the solid, the hollow outside it).
//
// The body: an ellipse 2400 x 1440.316 (semi-axes 1200 and 720.158) extruded
// 1000 up; a box notch 150 wide (x -75..75, y 645..795) cut from the top down
// to z 500. The thick solid (BRepOffsetAPI_MakeThickSolid, wall 10 inside,
// sharp joins, Skin, tolerance 1e-6), the top removed:
// - done, valid, one solid of 13 faces (the bottom, the side, the notch's 4
//   and their 6 offsets, the wall's end on the top), the same solid as the
//   wall by construction, the body less the cavity (the outline offset 10
//   inside in its plane, extruded from z 10 to the top, less the notch
//   grown by 10): every face of either within 0.01 mm of the other's faces
//   (compared by points: the volumes integrated over these faces of offset
//   and spline surfaces scatter by up to 2e-4 with the integration's
//   precision). The comparison with the construction is held here, not by the
//   tests of MitCad's Shell on the same bodies;
// - the cavity (0, 0, 500), under the removed top (0, 0, 995) and the notch
//   (0, 700, 995) outside it; the bottom wall (0, 0, 5), the notch's back
//   wall (0, 640, 995) and beside the notch (-80, 700, 995) inside it.
// The spline of mitcad#4249 with the same notch:
// geometry.shell_notched_extrusion.

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "on_faces_of.hpp"
#include "port_test.hpp"

namespace {

constexpr double kWall = 10.0;
constexpr double kHeight = 1000.0;

// The ellipse in the plane z = 0.
TopoDS_Edge ellipse() {
  return BRepBuilderAPI_MakeEdge(gp_Elips(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 1200.0, 720.158));
}

TopoDS_Face face_of(const TopoDS_Edge& outline) {
  return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(outline).Wire(), true);
}

// The outline extruded 1000 up, the notch (x -75..75, y 645..795, z z0..1000)
// cut from it; null where the cut fails.
TopoDS_Shape notched(const TopoDS_Edge& outline, double z0) {
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(face_of(outline), gp_Vec(0, 0, kHeight)).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-75.0, 645.0, z0), 150.0, 150.0, kHeight - z0).Shape();
  BRepAlgoAPI_Cut cut(body, notch);
  CHECK(cut.IsDone() && !cut.HasErrors());
  if (!cut.IsDone() || cut.HasErrors()) {
    return TopoDS_Shape();
  }
  CHECK(port::count_of(cut.Shape(), TopAbs_FACE) == 7);
  return cut.Shape();
}

// The wall by construction: the body less the cavity (the outline offset 10
// inside in its plane, extruded from z 10 to the top, less the notch grown
// by 10); null where it cannot be built.
TopoDS_Shape wall_by_construction(const TopoDS_Edge& outline, const TopoDS_Shape& body, double z0) {
  BRepOffsetAPI_MakeOffset inner(face_of(outline), GeomAbs_Arc);
  inner.Perform(-kWall);
  CHECK(inner.IsDone());
  if (!inner.IsDone()) {
    return TopoDS_Shape();
  }
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0, 0, kWall));
  const TopoDS_Shape floor =
      BRepBuilderAPI_Transform(BRepBuilderAPI_MakeFace(TopoDS::Wire(inner.Shape()), true).Face(), up, true).Shape();
  const TopoDS_Shape hollow = BRepPrimAPI_MakePrism(floor, gp_Vec(0, 0, kHeight - kWall)).Shape();
  const TopoDS_Shape grown =
      BRepPrimAPI_MakeBox(gp_Pnt(-75.0 - kWall, 645.0 - kWall, z0 - kWall), 150.0 + 2 * kWall, 300.0, 1100.0).Shape();
  BRepAlgoAPI_Cut cavity(hollow, grown);
  CHECK(cavity.IsDone() && !cavity.HasErrors());
  if (!cavity.IsDone() || cavity.HasErrors()) {
    return TopoDS_Shape();
  }
  BRepAlgoAPI_Cut wall(body, cavity.Shape());
  CHECK(wall.IsDone() && !wall.HasErrors());
  if (!wall.IsDone() || wall.HasErrors()) {
    return TopoDS_Shape();
  }
  return wall.Shape();
}

TopAbs_State state_at(const TopoDS_Shape& solid, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(solid, gp_Pnt(x, y, z), 1e-7);
  return classifier.State();
}

void check_thick_solid(const TopoDS_Edge& outline, double z0, const char* what) {
  const TopoDS_Shape body = notched(outline, z0);
  if (body.IsNull()) {
    return;
  }
  NCollection_List<TopoDS_Shape> removed;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(f.Current(), box, false, false);
    double x0, y0, zmin, x1, y1, zmax;
    box.Get(x0, y0, zmin, x1, y1, zmax);
    if (zmin > kHeight - 1e-3) {
      removed.Append(f.Current());
    }
  }
  CHECK(removed.Extent() == 1);
  BRepOffsetAPI_MakeThickSolid maker;
  try {
    OCC_CATCH_SIGNALS
    maker.MakeThickSolidByJoin(body, removed, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Intersection);
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "%s: the thick solid raised '%s'\n", what, failure.what());
    CHECK(false);
    return;
  }
  CHECK(maker.IsDone());
  if (!maker.IsDone()) {
    std::printf("%s: not done\n", what);
    return;
  }
  const TopoDS_Shape& result = maker.Shape();
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == 1);
  const int faces = port::count_of(result, TopAbs_FACE);
  std::printf("%s: %d faces\n", what, faces);
  CHECK(faces == 13);
  // The wall is the construction's, both ways. Not by booleans: the thick
  // solid's offset surfaces and the construction's extruded offset curves
  // coincide only within their approximation, and the cut of the spline's
  // construction less its thick solid failed in bundle checks of
  // mitcad#4257.
  const TopoDS_Shape expected = wall_by_construction(outline, body, z0);
  CHECK(!expected.IsNull());
  if (!expected.IsNull()) {
    CHECK(port::on_faces_of(result, expected, "the thick solid on the construction"));
    CHECK(port::on_faces_of(expected, result, "the construction on the thick solid"));
  }
  CHECK(state_at(result, 0, 0, 500) == TopAbs_OUT);
  CHECK(state_at(result, 0, 0, 995) == TopAbs_OUT);
  CHECK(state_at(result, 0, 700, 995) == TopAbs_OUT);
  CHECK(state_at(result, 0, 0, 5) == TopAbs_IN);
  CHECK(state_at(result, 0, 640, 995) == TopAbs_IN);
  CHECK(state_at(result, -80, 700, 995) == TopAbs_IN);
}

void test_elliptic_prism_notch_flush_with_the_top() {
  check_thick_solid(ellipse(), 500.0, "the elliptic prism, the notch flush with the top");
}

} // namespace

MITCAD_PORT_TEST("4257", test_elliptic_prism_notch_flush_with_the_top);
