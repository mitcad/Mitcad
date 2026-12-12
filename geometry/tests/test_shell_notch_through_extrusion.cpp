// SPDX-License-Identifier: MIT
// Shell of a prism whose side is a surface of extrusion, with a notch cut
// through its whole height (mitcad#4259, follow-up of mitcad#4257; OCCT port
// patch 4259). The cut splits the side into two faces on one surface,
// meeting along the outline's closure; the geometry kernel's wall, the top
// removed, came back invalid with about the whole body's volume (the bottom's
// offset met the two faces' coincident offsets at hundreds of points), and
// MitCad's Shell refused it.
//
// The bodies are made with OCCT as in the port's test of the patch
// (geometry/tests/port/p4259-thick-solid-of-a-side-split-at-its-closure.cpp),
// their faces named N1, N2, ...: an ellipse 2400 x 1440.316 and the closed
// periodic spline of mitcad#4249 (2450 mm across) extruded 1000 up, a box
// notch 150 wide (x -75..75, y 645..795) cut through the whole height. Each
// shelled by MitCad's shell 10 mm inside, Sharp, the top removed:
// - one valid solid, the wall by construction within 0.01 mm: the body less
//   the cavity (the outline offset inside in its plane, extruded from that
//   height to the top, less the notch grown by as much); nothing left of
//   the wall less the construction 10.01 thick, nor of the construction
//   9.99 thick less the wall (compared by booleans: the volumes integrated
//   over these faces scatter with the integration's precision, and a cut
//   against the construction of the wall's own thickness fails on the
//   spline, its inside an offset surface nearly on the construction's
//   extruded approximated offset curve);
// - the inside of every kept face's wall named offset(<face>): the side's
//   two faces and the notch's three among them;
// - the cavity (0, 0, 500), under the removed top (0, 0, 995) and the notch
//   (0, 700, 995) outside the wall; the bottom wall (0, 0, 5), the notch's
//   back wall (0, 640, 995) and beside the notch (-80, 700, 995) inside it.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakeOffset.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 10.0;
constexpr double kHeight = 1000.0;
// The comparison's band, 0.01 mm (the default geometric tolerance).
constexpr double kBand = 0.01;

TopoDS_Edge ellipse() {
  return BRepBuilderAPI_MakeEdge(gp_Elips(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), 1200.0, 720.158));
}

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

ShapePtr named(const TopoDS_Shape& solid) {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(solid, faces);
}

int faces_of(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// The outline extruded 1000 up, the notch cut through its whole height,
// faces named.
ShapePtr notched_through(const TopoDS_Edge& outline) {
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(face_of(outline), gp_Vec(0, 0, kHeight)).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-75.0, 645.0, -1.0), 150.0, 150.0, kHeight + 2.0).Shape();
  BRepAlgoAPI_Cut cut(body, notch);
  CHECK(cut.IsDone() && !cut.HasErrors());
  // The bottom, the top, the side's two faces and the notch's three.
  CHECK(faces_of(cut.Shape()) == 7);
  return named(cut.Shape());
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return std::abs(props.Mass());
}

// The body less the cavity of a wall `thickness` thick (see the header);
// null where it cannot be built.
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

// Whether `a` less `b` leaves nothing: no face, or (a sliver along a
// common face) under 1e-6 of the bodies' box, 2400 x 1640 x 1000.
bool nothing_left(const TopoDS_Shape& a, const TopoDS_Shape& b, const char* what) {
  BRepAlgoAPI_Cut cut(a, b);
  if (!cut.IsDone() || cut.HasErrors()) {
    std::printf("%s: the cut failed\n", what);
    return false;
  }
  const int faces = faces_of(cut.Shape());
  const double v = faces == 0 ? 0.0 : volume_of(cut.Shape());
  std::printf("%s: %d faces, %.6g mm3\n", what, faces, v);
  return faces == 0 || v < 1e-6 * 2400.0 * 1640.0 * 1000.0;
}

// The index of the body's face lying at z = `z` (its box within 1e-3 of it).
int face_at_height(const Shape& body, double z) {
  for (int i = 0; i < body.face_count(); ++i) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(body.face(i), box, false, false);
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z0 > z - 1e-3 && z1 < z + 1e-3) {
      return i;
    }
  }
  return -1;
}

TopAbs_State state_of(const Shape& solid, double x, double y, double z) {
  BRepClass3d_SolidClassifier classifier(solid.occt(), gp_Pnt(x, y, z), 1e-7);
  return classifier.State();
}

void check_shelled(const TopoDS_Edge& outline, const char* what) {
  const ShapePtr body = notched_through(outline);
  const int top = face_at_height(*body, kHeight);
  CHECK(top >= 0);
  if (top < 0) {
    return;
  }
  const std::string removed = body->face_names(top).front();
  ShellSpec spec;
  spec.faces = {removed};
  spec.inside = kWall;
  spec.rounded = false;
  spec.tangent_chain = false;
  ShapePtr wall;
  try {
    wall = shell("F9", *body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
  CHECK(wall != nullptr);
  if (!wall) {
    return;
  }
  CHECK(BRepCheck_Analyzer(wall->occt()).IsValid());
  int solids = 0;
  for (TopExp_Explorer it(wall->occt(), TopAbs_SOLID); it.More(); it.Next()) {
    ++solids;
  }
  CHECK(solids == 1);
  std::printf("%s: %d faces\n", what, faces_of(wall->occt()));
  // The wall is the construction's within the band: inside the thicker one,
  // the thinner one inside it.
  const TopoDS_Shape thicker = wall_by_construction(outline, body->occt(), kWall + kBand);
  const TopoDS_Shape thinner = wall_by_construction(outline, body->occt(), kWall - kBand);
  CHECK(!thicker.IsNull() && !thinner.IsNull());
  if (!thicker.IsNull() && !thinner.IsNull()) {
    CHECK(nothing_left(wall->occt(), thicker, "the wall less the construction 0.01 thicker"));
    CHECK(nothing_left(thinner, wall->occt(), "the construction 0.01 thinner less the wall"));
  }
  for (int i = 0; i < body->face_count(); ++i) {
    const std::string& name = body->face_names(i).front();
    if (name == removed) {
      continue;
    }
    const bool inside = !wall->find_faces("F9:offset(" + name + ")").empty();
    if (!inside) {
      std::fprintf(stderr, "%s: no inside of the wall along %s\n", what, name.c_str());
    }
    CHECK(inside);
  }
  CHECK(state_of(*wall, 0, 0, 500) == TopAbs_OUT);
  CHECK(state_of(*wall, 0, 0, 995) == TopAbs_OUT);
  CHECK(state_of(*wall, 0, 700, 995) == TopAbs_OUT);
  CHECK(state_of(*wall, 0, 0, 5) == TopAbs_IN);
  CHECK(state_of(*wall, 0, 640, 995) == TopAbs_IN);
  CHECK(state_of(*wall, -80, 700, 995) == TopAbs_IN);
}

void test_elliptic_prism() {
  check_shelled(ellipse(), "the elliptic prism, the notch through the whole height");
}

void test_spline_extrusion() {
  check_shelled(spline(), "the spline extrusion, the notch through the whole height");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_notch_through_extrusion) {
  test::guarded("test_elliptic_prism", test::test_elliptic_prism);
  test::guarded("test_spline_extrusion", test::test_spline_extrusion);
  if (test::failures == 0) {
    std::puts("test_shell_notch_through_extrusion: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
