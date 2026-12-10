// SPDX-License-Identifier: MIT
// The measures MitCad reports for a sheet that is one face outside any
// shell (mitcad#3912): a surface loft of two rings with Tangent Edges Merge
// is such a face, and geometry::mass_properties counted it as a closed
// shell, so a tube of radius 10 and height 40 had a volume of 8377.6 mm3
// (two thirds of the cylinder's) and that volume's centre, 1.25 mm off the
// axis, instead of its area's. The `.f3d` import pairs surface bodies by
// area and centre, so the replayed loft no longer matched the file's.
//
// Checked: the free face, the same face in an open shell, both with no
// volume and the centre on the axis at mid height; a box's closed shell
// without a solid still has the box's volume, and so do a mesh face and a
// sphere's face (closed on itself) outside any shell.

#include <cmath>
#include <cstdio>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRep_Builder.hxx>
#include <Poly_Triangle.hxx>
#include <Poly_Triangulation.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <gp_Ax3.hxx>
#include <gp_Cylinder.hxx>

#include "check.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/shape.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

constexpr double kRadius = 10.0;
constexpr double kHeight = 40.0;

// A whole turn of a cylinder about z, from z = 0 to kHeight: one face, its
// seam and two circles.
TopoDS_Face tube_face() {
  const gp_Cylinder cylinder(gp_Ax3(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), kRadius);
  BRepBuilderAPI_MakeFace maker(cylinder, 0.0, 2.0 * kPi, 0.0, kHeight);
  CHECK(maker.IsDone());
  return maker.Face();
}

void check_tube(const char* what, const TopoDS_Shape& occt) {
  const mitcad::geometry::MassProperties m = mitcad::geometry::mass_properties(mitcad::geometry::Shape(occt));
  std::printf("%s: volume %.6f, area %.6f, centre (%.6f, %.6f, %.6f)\n", what, m.volume, m.area, m.center.X(),
              m.center.Y(), m.center.Z());
  CHECK(std::abs(m.volume) < 1e-9);
  CHECK_NEAR(m.area, 2.0 * kPi * kRadius * kHeight);
  CHECK(std::abs(m.center.X()) < 1e-6);
  CHECK(std::abs(m.center.Y()) < 1e-6);
  CHECK(std::abs(m.center.Z() - kHeight / 2.0) < 1e-6);
}

void test_free_face() { check_tube("free face", tube_face()); }

void test_open_shell() {
  TopoDS_Shell shell;
  BRep_Builder builder;
  builder.MakeShell(shell);
  builder.Add(shell, tube_face());
  check_tube("open shell", shell);
}

void test_closed_shell() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(10.0, 20.0, 30.0).Shape();
  TopExp_Explorer it(box, TopAbs_SHELL);
  CHECK(it.More());
  if (!it.More()) {
    return;
  }
  const mitcad::geometry::MassProperties m =
      mitcad::geometry::mass_properties(mitcad::geometry::Shape(TopoDS::Shell(it.Current())));
  std::printf("closed shell: volume %.6f, area %.6f\n", m.volume, m.area);
  CHECK_NEAR(m.volume, 6000.0);
  CHECK_NEAR(m.area, 2.0 * (200.0 + 300.0 + 600.0));
  CHECK(std::abs(m.center.X() - 5.0) < 1e-6);
  CHECK(std::abs(m.center.Y() - 10.0) < 1e-6);
  CHECK(std::abs(m.center.Z() - 15.0) < 1e-6);
}

// A mesh body as the mesh imports make it: one face without a surface (and
// without edges) carrying the 12 triangles of the box 0..60 x 0..40 x 0..20,
// outside any shell. It is not a sheet: it keeps the box's volume.
void test_mesh_face() {
  occ::handle<Poly_Triangulation> mesh = new Poly_Triangulation(8, 12, false);
  for (int i = 0; i < 8; ++i) {
    mesh->SetNode(i + 1, gp_Pnt((i & 1) ? 60 : 0, (i & 2) ? 40 : 0, (i & 4) ? 20 : 0));
  }
  const int triangles[12][3] = {{1, 3, 4}, {1, 4, 2}, {5, 6, 8}, {5, 8, 7}, {1, 2, 6}, {1, 6, 5},
                                {3, 7, 8}, {3, 8, 4}, {1, 5, 7}, {1, 7, 3}, {2, 4, 8}, {2, 8, 6}};
  for (int t = 0; t < 12; ++t) {
    mesh->SetTriangle(t + 1, Poly_Triangle(triangles[t][0], triangles[t][1], triangles[t][2]));
  }
  TopoDS_Face face;
  BRep_Builder().MakeFace(face, mesh);
  const mitcad::geometry::MassProperties m = mitcad::geometry::mass_properties(mitcad::geometry::Shape(face));
  std::printf("mesh face: volume %.6f, area %.6f\n", m.volume, m.area);
  CHECK_NEAR(m.volume, 48000.0);
  CHECK(std::abs(m.center.X() - 30.0) < 1e-6);
  CHECK(std::abs(m.center.Y() - 20.0) < 1e-6);
  CHECK(std::abs(m.center.Z() - 10.0) < 1e-6);
}

// A sphere is one face closed on itself (its seam used twice, its poles
// degenerate): outside any shell it still encloses the ball.
void test_closed_free_face() {
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(gp_Pnt(1.0, 2.0, 3.0), 5.0).Shape();
  TopExp_Explorer it(sphere, TopAbs_FACE);
  CHECK(it.More());
  if (!it.More()) {
    return;
  }
  const mitcad::geometry::MassProperties m =
      mitcad::geometry::mass_properties(mitcad::geometry::Shape(TopoDS::Face(it.Current())));
  std::printf("sphere face: volume %.6f, area %.6f\n", m.volume, m.area);
  CHECK(std::abs(std::abs(m.volume) - 4.0 / 3.0 * kPi * 125.0) < 1e-2);
  CHECK(std::abs(m.center.X() - 1.0) < 1e-6);
  CHECK(std::abs(m.center.Y() - 2.0) < 1e-6);
  CHECK(std::abs(m.center.Z() - 3.0) < 1e-6);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(free_face_sheet_properties) {
  test::guarded("test_free_face", test::test_free_face);
  test::guarded("test_open_shell", test::test_open_shell);
  test::guarded("test_closed_shell", test::test_closed_shell);
  test::guarded("test_mesh_face", test::test_mesh_face);
  test::guarded("test_closed_free_face", test::test_closed_free_face);
  if (test::failures == 0) {
    std::puts("test_free_face_sheet_properties: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
