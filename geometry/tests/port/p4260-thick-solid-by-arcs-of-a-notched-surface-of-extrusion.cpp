// SPDX-License-Identifier: MIT
// Port patch 4260 (mitcad#4260, follow-up of mitcad#4257): the thick solid
// by arcs of a prism whose side is a surface of linear extrusion, with a box
// notch cut into the side at the top, the top removed. The side's offset is
// extended to the removed top (BRepOffset_Tool::ExtentFace), and its section
// with the top's plane, a closed curve closed where the outline closes,
// stands for the side's two edges on the top (the outline's top edge split
// at its closure and cut by the notch). The vertex at the closure, found
// where the two sections (one curve twice) meet at their ends, came out at
// the same end of the curve for both, and the piece that ends there at the
// curve's other end was bounded from the curve's start to the notch's wall,
// across the notch: the side's offset was built over the opening and the
// thick solid was not done (3 shells).
//
// The bodies as in the test of patch 4257
// (p4257-thick-solid-of-a-notched-surface-of-extrusion.cpp): an ellipse
// 2400 x 1440.316 and the closed periodic spline of mitcad#4249 extruded 1000
// up, a box notch 150 wide (x -75..75, y 645..795, z 500..1000) cut from the
// top. The thick solid (BRepOffsetAPI_MakeThickSolid, wall 10 inside, arc
// joins, Skin, tolerance 1e-6), the top removed:
// - done, valid, one solid of 20 faces (the bottom, the side, the notch's 4
//   and their 6 offsets, 5 tubes round the notch's inner edges, 2 spheres at
//   its inner corners, the wall's end on the top);
// - the cavity (0, 0, 500), under the removed top (0, 0, 995) and the notch
//   (0, 700, 995) outside it; the bottom wall (0, 0, 5), the notch's back
//   wall (0, 640, 995) and beside the notch (-80, 700, 995) inside it.

#include <cstdio>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepOffsetAPI_MakeThickSolid.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kWall = 10.0;
constexpr double kHeight = 1000.0;

// The ellipse in the plane z = 0.
TopoDS_Edge ellipse() {
  return BRepBuilderAPI_MakeEdge(gp_Elips(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 1200.0, 720.158));
}

// The closed periodic outline of mitcad#4249 in the plane z = 0.
TopoDS_Edge spline() {
  const double xy[8][2] = {{1329.42857143, -60.0},  {1031.14285714, 747.428571429},  {0.0, 706.285714286},
                           {-1031.14285714, 747.428571429}, {-1329.42857143, -60.0}, {-851.142857143, -507.428571429},
                           {0.0, -1066.28571429}, {851.142857143, -507.428571429}};
  NCollection_Array1<gp_Pnt> poles(1, 8);
  for (int i = 0; i < 8; ++i) {
    poles.SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  NCollection_Array1<double> knots(1, 9);
  NCollection_Array1<int> mults(1, 9);
  for (int i = 1; i <= 9; ++i) {
    knots.SetValue(i, i - 1.0);
    mults.SetValue(i, 1);
  }
  return BRepBuilderAPI_MakeEdge(occ::handle<Geom_BSplineCurve>(new Geom_BSplineCurve(poles, knots, mults, 3, true)));
}

// The outline extruded 1000 up, the notch (x -75..75, y 645..795, z 500..1000)
// cut from it; null where the cut fails.
TopoDS_Shape notched(const TopoDS_Edge& outline) {
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(outline).Wire(), true);
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(base, gp_Vec(0, 0, kHeight)).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-75.0, 645.0, 500.0), 150.0, 150.0, 500.0).Shape();
  BRepAlgoAPI_Cut cut(body, notch);
  CHECK(cut.IsDone() && !cut.HasErrors());
  if (!cut.IsDone() || cut.HasErrors()) {
    return TopoDS_Shape();
  }
  CHECK(port::count_of(cut.Shape(), TopAbs_FACE) == 7);
  return cut.Shape();
}

TopAbs_State state_at(const TopoDS_Shape& solid, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(solid, gp_Pnt(x, y, z), 1e-7);
  return classifier.State();
}

void check_thick_solid_by_arcs(const TopoDS_Edge& outline, const char* what) {
  const TopoDS_Shape body = notched(outline);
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
    maker.MakeThickSolidByJoin(body, removed, -kWall, 1e-6, BRepOffset_Skin, false, false, GeomAbs_Arc);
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
  CHECK(faces == 20);
  CHECK(state_at(result, 0, 0, 500) == TopAbs_OUT);
  CHECK(state_at(result, 0, 0, 995) == TopAbs_OUT);
  CHECK(state_at(result, 0, 700, 995) == TopAbs_OUT);
  CHECK(state_at(result, 0, 0, 5) == TopAbs_IN);
  CHECK(state_at(result, 0, 640, 995) == TopAbs_IN);
  CHECK(state_at(result, -80, 700, 995) == TopAbs_IN);
}

void test_elliptic_prism_by_arcs() {
  check_thick_solid_by_arcs(ellipse(), "the elliptic prism by arcs");
}

void test_spline_extrusion_by_arcs() {
  check_thick_solid_by_arcs(spline(), "the spline extrusion by arcs");
}

} // namespace

MITCAD_PORT_TEST("4260", test_elliptic_prism_by_arcs);
MITCAD_PORT_TEST("4260", test_spline_extrusion_by_arcs);
