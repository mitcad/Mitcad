// SPDX-License-Identifier: MIT
// Shell, Rounded, of a body with a face that ends in an apex across which it
// is smooth within a fraction of a degree (mitcad#5056, OCCT port patch
// 5056). The geometry kernel's wall by arcs raised an exception without a
// message: the offset of the apex, a curve micrometres long, was taken for
// the circle of a cone's apex and given a sphere of the negative offset.
// The reported case is a body of the `.f3d` import whose rounding is
// trimmed with three-sided patches; here, without the design, a solid of
// revolution (made with OCCT, its faces named P1, P2, ...) whose top is the
// revolution of a Bezier profile leaving the axis 1e-4 and 1e-3 rad from
// square to it, the side a cylinder of radius 20, the bottom on z = 0.
// Each shelled by MitCad's shell 2 mm inside, Rounded, the bottom removed,
// with the cavity recovery refused (MITCAD_TEST_OCCT_REFUSES="shell
// cavity"), so that the wall is the kernel's offset:
// - one valid solid;
// - the inside of the top's and the side's wall named offset(<face>);
// - inside the wall on the axis 1.95 below the top, outside it 2.05 below
//   and in the cavity; inside the side's wall at radius 19.

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <memory>
#include <string>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeRevol.hxx>
#include <Bnd_Box.hxx>
#include <Geom_BezierCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/faceops.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kWall = 2.0;

// The solid of revolution about +Z (see the head of the file), faces named.
ShapePtr pole_body(double eps) {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles(1) = gp_Pnt(0.0, 0.0, 10.0);
  poles(2) = gp_Pnt(6.0, 0.0, 10.0 - 6.0 * std::tan(eps));
  poles(3) = gp_Pnt(14.0, 0.0, 9.0);
  poles(4) = gp_Pnt(20.0, 0.0, 7.0);
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(new Geom_BezierCurve(poles)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(20.0, 0.0, 7.0), gp_Pnt(20.0, 0.0, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(20.0, 0.0, 0.0), gp_Pnt(0.0, 0.0, 0.0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(0.0, 0.0, 10.0)).Edge());
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  const TopoDS_Shape body =
    BRepPrimAPI_MakeRevol(face, gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp::DZ()), 2.0 * kPi).Shape();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"P" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

// The index of the body's face on z = 0 (its box within 1e-6 of it).
int bottom_face(const Shape& body) {
  for (int i = 0; i < body.face_count(); ++i) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(body.face(i), box, false, false);
    double x0, y0, z0, x1, y1, z1;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (z1 < 1e-6) {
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

void check_shelled(double eps, const char* what) {
  const ShapePtr body = pole_body(eps);
  CHECK(BRepCheck_Analyzer(body->occt()).IsValid());
  const int bottom = bottom_face(*body);
  CHECK(bottom >= 0);
  if (bottom < 0) {
    return;
  }
  const std::string removed = body->face_names(bottom).front();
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
  CHECK(state_of(*wall, 0.0, 0.0, 8.05) == TopAbs_IN);
  CHECK(state_of(*wall, 0.0, 0.0, 7.95) == TopAbs_OUT);
  CHECK(state_of(*wall, 0.0, 0.0, 5.0) == TopAbs_OUT);
  CHECK(state_of(*wall, 19.0, 0.0, 3.0) == TopAbs_IN);
  CHECK(state_of(*wall, 17.0, 0.0, 3.0) == TopAbs_OUT);
}

void test_pole_smooth_within_1e4() {
  check_shelled(1e-4, "the pole smooth within 1e-4 rad, Rounded");
}

void test_pole_smooth_within_1e3() {
  check_shelled(1e-3, "the pole smooth within 1e-3 rad, Rounded");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shell_smooth_apex_rounded) {
  test::guarded("test_pole_smooth_within_1e4", test::test_pole_smooth_within_1e4);
  test::guarded("test_pole_smooth_within_1e3", test::test_pole_smooth_within_1e3);
  if (test::failures == 0) {
    std::puts("test_shell_smooth_apex_rounded: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
