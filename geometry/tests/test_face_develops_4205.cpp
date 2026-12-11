// SPDX-License-Identifier: MIT
// Which faces face_development lays flat by their surface (mitcad#4205,
// what Export Face as DXF… offers besides a flat face): develops_flat of
// an oblique cone's side (a ruled loft between a circle of radius 60 about
// the origin at Z 0 and one of radius 30 about (20, 0) at Z 60, its apex
// at (40, 0, 120)), also asked again and of a moved copy, laid flat by
// face_development as an oblique cone; of a cylinder's and a cone's round
// faces; and not of a plane's, a sphere's, a torus's or the side of an
// extruded free-form curve (bent one way only, by face_bending, but on no
// cylinder or cone), nor a sphere's face bending two ways by the model's
// measure.
#include <cmath>
#include <cstdio>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GeomAPI_PointsToBSpline.hxx>
#include <Geom_BSplineCurve.hxx>
#include <NCollection_Array1.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Circ.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/datum.hpp"
#include "mitcad/geometry/primitive.hpp"
#include "mitcad/geometry/sheet_develop.hpp"
#include "bundled_test.hpp"

namespace {
using namespace mitcad::geometry;

// The model's measure of a face bending two ways (BENDS_TWO_WAYS in
// core/model-api's cut_sheets.rs, the application's faceDxfRefusal).
constexpr double kBendsTwoWays = 1e-6;

bool bends_two_ways(const Shape& shape, const std::string& face) {
  const FaceBending bending = face_bending(shape, face);
  return bending.gaussian * bending.size * bending.size > kBendsTwoWays;
}

// The faces of the shape that are no plane, one name.
Shape named(const TopoDS_Shape& shape, const std::string& name) {
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer e(shape, TopAbs_FACE); e.More(); e.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(e.Current())).GetType() == GeomAbs_Plane) continue;
    faces.push_back({e.Current(), {name}});
  }
  CHECK(faces.size() == 1);
  return Shape(shape, faces);
}

// The shape's one face that is no plane.
TopoDS_Face round_face(const TopoDS_Shape& shape) {
  TopoDS_Face found;
  for (TopExp_Explorer e(shape, TopAbs_FACE); e.More(); e.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(e.Current())).GetType() != GeomAbs_Plane) found = TopoDS::Face(e.Current());
  }
  CHECK(!found.IsNull());
  return found;
}

ShapePtr primitive_of(PrimitiveKind kind, double a, double b, double c) {
  PrimitiveSpec spec;
  spec.feature = "F1";
  spec.kind = kind;
  spec.a = a;
  spec.b = b;
  spec.c = c;
  return primitive(spec);
}

// The oblique cone's side: a ruled loft between the two circles, both
// starting at +X, so that each line of the loft runs through the apex.
TopoDS_Shape oblique_frustum() {
  BRepOffsetAPI_ThruSections loft(true, true);
  for (const auto& [centre, radius] : {std::pair{gp_Pnt(0, 0, 0), 60.0}, std::pair{gp_Pnt(20, 0, 60), 30.0}}) {
    const gp_Circ circle(gp_Ax2(centre, gp_Dir(0, 0, 1), gp_Dir(1, 0, 0)), radius);
    loft.AddWire(BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(circle).Edge()).Wire());
  }
  loft.Build();
  CHECK(loft.IsDone());
  return loft.IsDone() ? loft.Shape() : TopoDS_Shape();
}

void oblique_cone_taken() {
  const TopoDS_Shape frustum = oblique_frustum();
  if (frustum.IsNull()) return;
  const TopoDS_Face side = round_face(frustum);
  if (side.IsNull()) return;
  // No analytic surface: the pick names it `other`.
  CHECK(analytic_kind(side) == nullptr);
  CHECK(develops_flat(side));
  CHECK(develops_flat(side)); // the kept answer
  gp_Trsf moved;
  moved.SetTranslation(gp_Vec(100, -50, 30));
  CHECK(develops_flat(TopoDS::Face(side.Moved(TopLoc_Location(moved)))));
  // The model lays it flat as an oblique cone, about its own apex.
  const Shape shape = named(frustum, "L:side");
  CHECK(!bends_two_ways(shape, "L:side"));
  const SheetFaceDevelopment developed = face_development(shape, "L:side");
  CHECK(developed.oblique);
  CHECK(!developed.cone);
  CHECK(developed.origin.Distance(gp_Pnt(40, 0, 120)) < 1e-6);
  CHECK(developed.faces.size() == 1);
}

void cylinder_and_cone_taken() {
  for (const ShapePtr& shape :
       {primitive_of(PrimitiveKind::Cylinder, 20, 0, 50), primitive_of(PrimitiveKind::Cone, 30, 10, 40)}) {
    const std::vector<int> found = shape->find_faces("F1:side0");
    CHECK(found.size() == 1);
    if (found.size() == 1) CHECK(develops_flat(shape->face(found.front())));
  }
}

void others_refused() {
  const ShapePtr box = primitive_of(PrimitiveKind::Box, 10, 10, 10);
  const std::vector<int> top = box->find_faces("F1:top");
  CHECK(top.size() == 1);
  if (top.size() == 1) CHECK(!develops_flat(box->face(top.front())));
  // A sphere's and a torus's faces: curved two ways.
  for (const ShapePtr& shape :
       {primitive_of(PrimitiveKind::Sphere, 10, 0, 0), primitive_of(PrimitiveKind::Torus, 20, 5, 0)}) {
    const std::vector<int> found = shape->find_faces("F1:side0");
    CHECK(found.size() == 1);
    if (found.size() != 1) continue;
    CHECK(!develops_flat(shape->face(found.front())));
    CHECK(bends_two_ways(*shape, "F1:side0"));
  }
  // A wavy free-form curve extruded 30 along Z: one way only, on no
  // cylinder or cone.
  NCollection_Array1<gp_Pnt> points(1, 7);
  for (int i = 1; i <= 7; ++i) points(i) = gp_Pnt(10.0 * (i - 1), 6.0 * std::sin(i * 1.3), 0);
  const GeomAPI_PointsToBSpline curve(points);
  CHECK(curve.IsDone());
  if (!curve.IsDone()) return;
  const TopoDS_Shape wall =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeEdge(curve.Curve()).Edge(), gp_Vec(0, 0, 30)).Shape();
  const TopoDS_Face face = round_face(wall);
  if (face.IsNull()) return;
  CHECK(analytic_kind(face) == nullptr);
  CHECK(!develops_flat(face));
  CHECK(!bends_two_ways(named(wall, "W:side"), "W:side"));
  // A null face and nothing else: not taken, nothing thrown.
  CHECK(!develops_flat(TopoDS_Face()));
}
} // namespace

MITCAD_BUNDLED_TEST(face_develops_4205) {
  test::guarded("an oblique cone taken", oblique_cone_taken);
  test::guarded("a cylinder and a cone taken", cylinder_and_cone_taken);
  test::guarded("other faces refused", others_refused);
  if (test::failures == 0) std::puts("test_face_develops_4205: all checks passed");
  return test::failures == 0 ? 0 : 1;
}
