// SPDX-License-Identifier: MIT
// Port patch 4259 (mitcad#4259, follow-up of mitcad#4257): the thick solid
// of a prism whose side is a surface of linear extrusion, with a box notch
// cut through its whole height, the top removed. The cut splits the side
// (one periodic face before) into two faces on one surface, meeting along
// the outline's closure, a smooth edge that keeps both curves of the former
// seam on the surface. BRepOffset_Inter2d's MeetAlongTangentEdge took that
// edge for a seam (BRep_Tool::IsClosed looks at the surface only), so the
// meeting of the bottom's two edges there along a tangential edge was not
// found, and their images on the bottom's offset (the sections of the two
// side faces' offsets, both enlarged over the whole period: two coincident
// curves) were intersected: about 490 vertices on each, the extreme ones
// kept, and the thick solid came back with 10 faces, invalid, of about the
// whole body's volume.
//
// The bodies: an ellipse 2400 x 1440.316 (semi-axes 1200 and 720.158), and
// the closed periodic cubic B-spline of mitcad#4249 (8 poles, 2450 mm
// across), extruded 1000 up; a box notch 150 wide (x -75..75, y 645..795)
// cut through the whole height (z -1..1001). The thick solid
// (BRepOffsetAPI_MakeThickSolid, wall 10 inside, sharp joins, Skin,
// tolerance 1e-6), the top removed:
// - done, valid, one solid of 13 faces (the bottom, the side's two faces,
//   the notch's 3 and their 6 offsets, the wall's end on the top), the
//   wall by construction within 0.01 mm: the body less the cavity (the
//   outline offset inside in its plane, extruded from that height to the
//   top, less the notch grown by as much). The volumes integrated over these
//   faces scatter with the integration's precision, so the ellipse is
//   compared by points, every face of either solid on the other's; the
//   spline, on which points cost as much, by booleans: no face left of the
//   thick solid less the construction 10.01 thick, nor of the construction
//   9.99 thick less the thick solid (a cut of the construction of the wall's
//   own thickness less the thick solid fails, "building 2D curve of edge on
//   face has failed": the thick solid's inside, an offset surface, lies
//   nearly on the construction's extruded approximated offset curve). The
//   comparison with the construction is held here, not by the tests of
//   MitCad's Shell on the same bodies;
// - the cavity (0, 0, 500), under the removed top (0, 0, 995) and the notch
//   (0, 700, 995) outside it; the bottom wall (0, 0, 5), the notch's back
//   wall (0, 640, 995) and beside the notch (-80, 700, 995) inside it.
// The spline's cut needs port patch 4249, its thick solid port patch 4257.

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
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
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
// The comparison's band, 0.01 mm (the default geometric tolerance).
constexpr double kBand = 0.01;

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

TopoDS_Face face_of(const TopoDS_Edge& outline) {
  return BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(outline).Wire(), true);
}

// The outline extruded 1000 up, the notch (x -75..75, y 645..795) cut through
// its whole height; null where the cut fails.
TopoDS_Shape notched_through(const TopoDS_Edge& outline) {
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(face_of(outline), gp_Vec(0, 0, kHeight)).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-75.0, 645.0, -1.0), 150.0, 150.0, kHeight + 2.0).Shape();
  BRepAlgoAPI_Cut cut(body, notch);
  CHECK(cut.IsDone() && !cut.HasErrors());
  if (!cut.IsDone() || cut.HasErrors()) {
    return TopoDS_Shape();
  }
  // The bottom, the top, the side's two faces and the notch's three.
  CHECK(port::count_of(cut.Shape(), TopAbs_FACE) == 7);
  return cut.Shape();
}

// The wall `thickness` thick by construction: the body less the cavity (the
// outline offset inside in its plane, extruded from that height to the top,
// less the notch grown by as much); null where it cannot be built.
TopoDS_Shape wall_by_construction(const TopoDS_Edge& outline, const TopoDS_Shape& body, double thickness) {
  BRepOffsetAPI_MakeOffset inner(face_of(outline), GeomAbs_Arc);
  inner.Perform(-thickness);
  CHECK(inner.IsDone());
  if (!inner.IsDone()) {
    return TopoDS_Shape();
  }
  gp_Trsf up;
  up.SetTranslation(gp_Vec(0, 0, thickness));
  const TopoDS_Shape floor =
      BRepBuilderAPI_Transform(BRepBuilderAPI_MakeFace(TopoDS::Wire(inner.Shape()), true).Face(), up, true).Shape();
  const TopoDS_Shape hollow = BRepPrimAPI_MakePrism(floor, gp_Vec(0, 0, kHeight - thickness)).Shape();
  const TopoDS_Shape grown = BRepPrimAPI_MakeBox(gp_Pnt(-75.0 - thickness, 645.0 - thickness, -50.0),
                                                 150.0 + 2 * thickness, 300.0, 1100.0)
                                 .Shape();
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

// Whether `a` less `b` leaves nothing: no face.
bool nothing_left(const TopoDS_Shape& a, const TopoDS_Shape& b, const char* what) {
  BRepAlgoAPI_Cut cut(a, b);
  if (!cut.IsDone() || cut.HasErrors()) {
    std::printf("%s: the cut failed\n", what);
    return false;
  }
  const int faces = port::count_of(cut.Shape(), TopAbs_FACE);
  const double v = faces == 0 ? 0.0 : std::abs(port::volume_of(cut.Shape()));
  std::printf("%s: %d faces, %.6g mm3\n", what, faces, v);
  return faces == 0;
}

TopAbs_State state_at(const TopoDS_Shape& solid, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(solid, gp_Pnt(x, y, z), 1e-7);
  return classifier.State();
}

// How the wall is compared with the construction.
enum class Compare { Points, Booleans };

void check_thick_solid(const TopoDS_Edge& outline, Compare compare, const char* what) {
  const TopoDS_Shape body = notched_through(outline);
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
  if (compare == Compare::Points) {
    const TopoDS_Shape expected = wall_by_construction(outline, body, kWall);
    CHECK(!expected.IsNull());
    if (!expected.IsNull()) {
      CHECK(port::on_faces_of(result, expected, "the thick solid on the construction"));
      CHECK(port::on_faces_of(expected, result, "the construction on the thick solid"));
    }
  } else {
    // The wall is the construction's within the band: inside the thicker one,
    // the thinner one inside it.
    const TopoDS_Shape thicker = wall_by_construction(outline, body, kWall + kBand);
    const TopoDS_Shape thinner = wall_by_construction(outline, body, kWall - kBand);
    CHECK(!thicker.IsNull() && !thinner.IsNull());
    if (!thicker.IsNull() && !thinner.IsNull()) {
      CHECK(nothing_left(result, thicker, "the thick solid less the construction 0.01 thicker"));
      CHECK(nothing_left(thinner, result, "the construction 0.01 thinner less the thick solid"));
    }
  }
  CHECK(state_at(result, 0, 0, 500) == TopAbs_OUT);
  CHECK(state_at(result, 0, 0, 995) == TopAbs_OUT);
  CHECK(state_at(result, 0, 700, 995) == TopAbs_OUT);
  CHECK(state_at(result, 0, 0, 5) == TopAbs_IN);
  CHECK(state_at(result, 0, 640, 995) == TopAbs_IN);
  CHECK(state_at(result, -80, 700, 995) == TopAbs_IN);
}

void test_elliptic_prism_notch_through_the_height() {
  check_thick_solid(ellipse(), Compare::Points, "the elliptic prism, the notch through the whole height");
}

void test_spline_notch_through_the_height() {
  check_thick_solid(spline(), Compare::Booleans, "the spline extrusion, the notch through the whole height");
}

} // namespace

MITCAD_PORT_TEST("4259", test_elliptic_prism_notch_through_the_height);
MITCAD_PORT_TEST("4259", test_spline_notch_through_the_height);
