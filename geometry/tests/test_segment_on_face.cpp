// SPDX-License-Identifier: MIT
// Whether a segment lies on a face (mitcad#8106): on a plate's top with a
// hole, a segment beside the hole and one that ends on the boundary do; one
// across the hole, one that runs past the boundary, and one that only meets
// the face do not. On a cylinder's side the line along the axis does, the
// chord between two of its points does not. The hole is what the ends alone
// do not show.

#include <cmath>
#include <cstdio>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/segment_on_face.hpp"

namespace {

using mitcad::geometry::segment_on_face;

// A 100 x 60 x 10 plate with a hole of 10 mm radius through its middle.
TopoDS_Shape plate() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(100.0, 60.0, 10.0).Shape();
  const TopoDS_Shape hole = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(50, 30, -5), gp_Dir(0, 0, 1)), 10.0, 20.0).Shape();
  return BRepAlgoAPI_Cut(box, hole).Shape();
}

TopoDS_Face face_of(const TopoDS_Shape& shape, GeomAbs_SurfaceType type, double z) {
  for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face face = TopoDS::Face(faces.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != type) {
      continue;
    }
    if (type != GeomAbs_Plane || (surface.Plane().Axis().Direction().IsParallel(gp_Dir(0, 0, 1), 1e-9) &&
                                  std::abs(surface.Plane().Location().Z() - z) < 1e-9)) {
      return face;
    }
  }
  return TopoDS_Face();
}

void test_segments() {
  const TopoDS_Shape body = plate();
  const TopoDS_Face top = face_of(body, GeomAbs_Plane, 10.0);
  CHECK(!top.IsNull());
  const auto on = [&top](const gp_Pnt& a, const gp_Pnt& b) { return segment_on_face(top, a, b); };
  CHECK(on({10, 10, 10}, {90, 10, 10}) == true);
  CHECK(on({0, 10, 10}, {100, 15, 10}) == true);    // from boundary to boundary
  CHECK(on({10, 30, 10}, {90, 30, 10}) == false);   // across the hole
  CHECK(on({10, 10, 10}, {101, 10, 10}) == false);  // past the edge
  CHECK(on({10, 10, 10}, {10, 10, 15}) == false);   // meets it only
  CHECK(on({10, 10, 10}, {10, 10, 10}) == true);
  CHECK(on({50, 30, 10}, {50, 30, 10}) == false);   // in the hole

  const TopoDS_Face side = face_of(body, GeomAbs_Cylinder, 0.0);
  CHECK(!side.IsNull());
  CHECK(segment_on_face(side, {60, 30, 1}, {60, 30, 9}) == true);
  CHECK(segment_on_face(side, {60, 30, 5}, {50, 40, 5}) == false);
}

} // namespace

MITCAD_BUNDLED_TEST(segment_on_face) {
  test::guarded("segments on a plate and on a cylinder", test_segments);
  if (test::failures != 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("segments on faces: all checks passed\n");
  return 0;
}
