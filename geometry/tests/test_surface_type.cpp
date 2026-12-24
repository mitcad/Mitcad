// SPDX-License-Identifier: MIT
// The types of faces' surfaces (mitcad#5960, surface_type.hpp): what
// Measure's titles and Surface Type Analysis tell of a face.
//
// A box's faces are planes; a cylinder's, cone's, sphere's and torus'
// curved faces those surfaces, their ends planes; none of them is a spline
// on an analytic surface. A half cylinder converted to B-splines
// (BRepBuilderAPI_NurbsConvert: its side a rational B-spline exactly on
// the cylinder, its flat faces degree-one B-splines) has its side stored as
// a spline with the cylinder as its analytic type, its flat faces planes so.
// A free-form B-spline patch (a bump in its middle) stays a spline; a
// surface of revolution of a Bezier curve, a linear extrusion of one and an
// offset of the free-form patch keep their stored types. face_surface_types
// lists a body's faces in its face order, and surface_type_name gives the
// kernel's words.

#include <cstddef>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_BezierCurve.hxx>
#include <Geom_OffsetSurface.hxx>
#include <Geom_SurfaceOfLinearExtrusion.hxx>
#include <Geom_SurfaceOfRevolution.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/surface_type.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

// The faces of a shape, in TopExp order.
std::vector<TopoDS_Face> faces_of(const TopoDS_Shape& shape) {
  std::vector<TopoDS_Face> faces;
  for (TopExp_Explorer explorer(shape, TopAbs_FACE); explorer.More(); explorer.Next()) {
    faces.push_back(TopoDS::Face(explorer.Current()));
  }
  return faces;
}

// How many faces of the shape have the stored and analytic types.
int count(const TopoDS_Shape& shape, SurfaceType stored, SurfaceType analytic) {
  int found = 0;
  for (const TopoDS_Face& face : faces_of(shape)) {
    const FaceSurfaceType type = face_surface_type(face);
    found += type.stored == stored && type.analytic == analytic ? 1 : 0;
  }
  return found;
}

// A 4 x 4 pole B-spline patch over 0..30 in x and y with its middle poles
// raised: a bump that lies on no analytic surface.
occ::handle<Geom_BSplineSurface> bump() {
  NCollection_Array2<gp_Pnt> poles(1, 4, 1, 4);
  for (int i = 1; i <= 4; ++i) {
    for (int j = 1; j <= 4; ++j) {
      const bool middle = (i == 2 || i == 3) && (j == 2 || j == 3);
      poles.SetValue(i, j, gp_Pnt(10.0 * (i - 1), 10.0 * (j - 1), middle ? 6.0 + i - j : 0.0));
    }
  }
  NCollection_Array1<double> knots(1, 2);
  knots.SetValue(1, 0.0);
  knots.SetValue(2, 1.0);
  NCollection_Array1<int> multiplicities(1, 2);
  multiplicities.SetValue(1, 4);
  multiplicities.SetValue(2, 4);
  return new Geom_BSplineSurface(poles, knots, knots, multiplicities, multiplicities, 3, 3);
}

// A cubic Bezier curve in the XZ plane, away from the Z axis.
occ::handle<Geom_BezierCurve> profile() {
  NCollection_Array1<gp_Pnt> poles(1, 4);
  poles.SetValue(1, gp_Pnt(10, 0, 0));
  poles.SetValue(2, gp_Pnt(14, 0, 4));
  poles.SetValue(3, gp_Pnt(9, 0, 8));
  poles.SetValue(4, gp_Pnt(12, 0, 12));
  return new Geom_BezierCurve(poles);
}

void test_analytic_faces() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(10, 20, 30).Shape();
  CHECK(count(box, SurfaceType::Plane, SurfaceType::Plane) == 6);
  for (const TopoDS_Face& face : faces_of(box)) {
    CHECK(!face_surface_type(face).onAnalytic());
  }
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(5, 10).Shape();
  CHECK(count(cylinder, SurfaceType::Cylinder, SurfaceType::Cylinder) == 1);
  CHECK(count(cylinder, SurfaceType::Plane, SurfaceType::Plane) == 2);
  const TopoDS_Shape cone = BRepPrimAPI_MakeCone(5, 2, 10).Shape();
  CHECK(count(cone, SurfaceType::Cone, SurfaceType::Cone) == 1);
  CHECK(count(cone, SurfaceType::Plane, SurfaceType::Plane) == 2);
  const TopoDS_Shape sphere = BRepPrimAPI_MakeSphere(8).Shape();
  CHECK(count(sphere, SurfaceType::Sphere, SurfaceType::Sphere) == 1);
  const TopoDS_Shape torus = BRepPrimAPI_MakeTorus(10, 2).Shape();
  CHECK(count(torus, SurfaceType::Torus, SurfaceType::Torus) == 1);
}

void test_spline_on_a_cylinder() {
  const TopoDS_Shape half = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 5, 12, kPi).Shape();
  const TopoDS_Shape spline = BRepBuilderAPI_NurbsConvert(half).Shape();
  // Its side, a rational B-spline exactly on the cylinder.
  CHECK(count(spline, SurfaceType::Spline, SurfaceType::Cylinder) == 1);
  // Its two ends and the flat cut, degree-one B-splines on their planes.
  CHECK(count(spline, SurfaceType::Spline, SurfaceType::Plane) == 4);
  for (const TopoDS_Face& face : faces_of(spline)) {
    CHECK(face_surface_type(face).onAnalytic());
  }
}

void test_other_surfaces() {
  const TopoDS_Face free = BRepBuilderAPI_MakeFace(bump(), 1e-7).Face();
  const FaceSurfaceType spline = face_surface_type(free);
  CHECK(spline.stored == SurfaceType::Spline);
  CHECK(spline.analytic == SurfaceType::Spline);
  CHECK(!spline.onAnalytic());

  const occ::handle<Geom_SurfaceOfRevolution> revolution =
      new Geom_SurfaceOfRevolution(profile(), gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)));
  const FaceSurfaceType revolved =
      face_surface_type(BRepBuilderAPI_MakeFace(revolution, 0.0, kPi, 0.0, 1.0, 1e-7).Face());
  CHECK(revolved.stored == SurfaceType::Revolution);
  CHECK(revolved.analytic == SurfaceType::Revolution);

  const occ::handle<Geom_SurfaceOfLinearExtrusion> extrusion =
      new Geom_SurfaceOfLinearExtrusion(profile(), gp_Dir(0, 1, 0));
  const FaceSurfaceType extruded =
      face_surface_type(BRepBuilderAPI_MakeFace(extrusion, 0.0, 1.0, 0.0, 10.0, 1e-7).Face());
  CHECK(extruded.stored == SurfaceType::Extrusion);
  CHECK(extruded.analytic == SurfaceType::Extrusion);

  const occ::handle<Geom_OffsetSurface> offset = new Geom_OffsetSurface(bump(), 1.0);
  const FaceSurfaceType offsetType = face_surface_type(BRepBuilderAPI_MakeFace(offset, 1e-7).Face());
  CHECK(offsetType.stored == SurfaceType::Offset);
  CHECK(offsetType.analytic == SurfaceType::Offset);

  // No face: no surface.
  CHECK(face_surface_type(TopoDS_Face()).stored == SurfaceType::None);
}

void test_a_body_in_its_face_order() {
  const Shape cylinder(BRepPrimAPI_MakeCylinder(5, 10).Shape());
  const std::vector<FaceSurfaceType> types = face_surface_types(cylinder);
  CHECK(static_cast<int>(types.size()) == cylinder.face_count());
  for (int i = 0; i < cylinder.face_count(); ++i) {
    const FaceSurfaceType& type = types[static_cast<std::size_t>(i)];
    CHECK(type.stored == face_surface_type(cylinder.face(i)).stored);
  }
}

void test_names() {
  CHECK(std::string(surface_type_name(SurfaceType::Plane)) == "plane");
  CHECK(std::string(surface_type_name(SurfaceType::Cylinder)) == "cylinder");
  CHECK(std::string(surface_type_name(SurfaceType::Cone)) == "cone");
  CHECK(std::string(surface_type_name(SurfaceType::Sphere)) == "sphere");
  CHECK(std::string(surface_type_name(SurfaceType::Torus)) == "torus");
  CHECK(std::string(surface_type_name(SurfaceType::Spline)) == "spline");
  CHECK(std::string(surface_type_name(SurfaceType::Revolution)) == "revolution");
  CHECK(std::string(surface_type_name(SurfaceType::Extrusion)) == "extrusion");
  CHECK(std::string(surface_type_name(SurfaceType::Offset)) == "offset");
  CHECK(std::string(surface_type_name(SurfaceType::Other)) == "other");
  CHECK(std::string(surface_type_name(SurfaceType::None)) == "mesh");
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(surface_type) {
  test::guarded("test_analytic_faces", test::test_analytic_faces);
  test::guarded("test_spline_on_a_cylinder", test::test_spline_on_a_cylinder);
  test::guarded("test_other_surfaces", test::test_other_surfaces);
  test::guarded("test_a_body_in_its_face_order", test::test_a_body_in_its_face_order);
  test::guarded("test_names", test::test_names);
  if (test::failures == 0) {
    std::puts("test_surface_type: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
