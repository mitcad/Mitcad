// SPDX-License-Identifier: MIT
// Shell, Rounded, of a prism whose side is a surface of extrusion, notched
// at its top (mitcad#4260, follow-up of mitcad#4257; OCCT port patch 4260).
// The geometry kernel's wall by arcs, the top removed, was not done: the
// side's offset, extended to the removed top, is bounded there by its
// section with the top's plane, a closed curve cut in two by the notch, and
// one piece was bounded across the notch.
//
// The bodies as in test_shell_notched_extrusion.cpp (made with OCCT, their
// faces named N1, N2, ...): an ellipse 2400 x 1440.316 and the closed
// periodic spline of mitcad#4249 (2450 mm across) extruded 1000 up, a box
// notch 150 wide (x -75..75, y 645..795, z 500..1000) cut from the top. Each
// shelled by MitCad's shell 10 mm inside, Rounded, the top removed, with the
// cavity recovery refused (MITCAD_TEST_OCCT_REFUSES="shell cavity"), so that
// the wall is the kernel's offset:
// - one valid solid;
// - the inside of every kept face's wall named offset(<face>), the notch's
//   four faces among them;
// - the cavity (0, 0, 500), under the removed top (0, 0, 995) and the notch
//   (0, 700, 995) outside the wall; the bottom wall (0, 0, 5), the notch's
//   back wall (0, 640, 995) and beside the notch (-80, 700, 995) inside it.

#include <cstdio>
#include <cstdlib>
#include <memory>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Elips.hxx>
#include <gp_Pnt.hxx>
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

// The outline extruded 1000 up, the notch cut from its top, faces named.
ShapePtr notched(const TopoDS_Edge& outline) {
  const TopoDS_Face base = BRepBuilderAPI_MakeFace(BRepBuilderAPI_MakeWire(outline).Wire(), true);
  const TopoDS_Shape body = BRepPrimAPI_MakePrism(base, gp_Vec(0, 0, kHeight)).Shape();
  const TopoDS_Shape notch = BRepPrimAPI_MakeBox(gp_Pnt(-75.0, 645.0, 500.0), 150.0, 150.0, 500.0).Shape();
  BRepAlgoAPI_Cut cut(body, notch);
  CHECK(cut.IsDone() && !cut.HasErrors());
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(cut.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(cut.Shape(), faces);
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

// The shell with the cavity recovery refused: the kernel's own wall, or the
// failure in words.
ShapePtr kernels_wall(const Shape& body, const ShellSpec& spec, const char* what) {
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_OCCT_REFUSES", "shell cavity");
#else
  setenv("MITCAD_TEST_OCCT_REFUSES", "shell cavity", 1);
#endif
  ShapePtr wall;
  try {
    wall = shell("F9", body, spec);
  } catch (const std::exception& error) {
    std::fprintf(stderr, "%s: %s\n", what, error.what());
  }
#ifdef _WIN32
  _putenv_s("MITCAD_TEST_OCCT_REFUSES", "");
#else
  unsetenv("MITCAD_TEST_OCCT_REFUSES");
#endif
  return wall;
}

void check_shelled_rounded(const TopoDS_Edge& outline, const char* what) {
  const ShapePtr body = notched(outline);
  const int top = face_at_height(*body, kHeight);
  CHECK(top >= 0);
  if (top < 0) {
    return;
  }
  const std::string removed = body->face_names(top).front();
  ShellSpec spec;
  spec.faces = {removed};
  spec.inside = kWall;
  spec.rounded = true;
  spec.tangent_chain = false;
  const ShapePtr wall = kernels_wall(*body, spec, what);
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
  int faces = 0;
  for (TopExp_Explorer it(wall->occt(), TopAbs_FACE); it.More(); it.Next()) {
    ++faces;
  }
  std::printf("%s: %d faces\n", what, faces);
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

void test_elliptic_prism_rounded() {
  check_shelled_rounded(ellipse(), "the elliptic prism, Rounded");
}

void test_spline_extrusion_rounded() {
  check_shelled_rounded(spline(), "the spline extrusion, Rounded");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_notched_extrusion_rounded) {
  test::guarded("test_elliptic_prism_rounded", test::test_elliptic_prism_rounded);
  test::guarded("test_spline_extrusion_rounded", test::test_spline_extrusion_rounded);
  if (test::failures == 0) {
    std::puts("test_shell_notched_extrusion_rounded: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
