// SPDX-License-Identifier: MIT
// The middle of a flat face (mitcad#5642): flat_face_middle gives the
// centre of a planar face's area on its plane, for a face stored as a
// plane and for the same face stored as a spline (which picks call a
// plane), so that the marks of Move/Copy's points show the Face center the
// model takes of either. An L-shaped face at z = 5 (x 0..40 by y 0..10 and
// x 0..10 by y 10..30, area 600) has its middle at (15, 10, 5), not at its
// box's middle (20, 15, 5); turned and moved by a location, the middle
// follows. A cylinder's side has none.

#include <cmath>
#include <cstdio>
#include <optional>
#include <utility>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_NurbsConvert.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Standard_Failure.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/datum.hpp"

namespace {

using mitcad::geometry::flat_face_middle;

bool at(const std::optional<gp_Pnt>& p, const gp_Pnt& expected) {
  if (!p) {
    std::fprintf(stderr, "no middle, expected (%g, %g, %g)\n", expected.X(), expected.Y(), expected.Z());
    return false;
  }
  if (p->Distance(expected) > 1e-6) {
    std::fprintf(stderr, "middle (%.9g, %.9g, %.9g), expected (%g, %g, %g)\n", p->X(), p->Y(), p->Z(),
                 expected.X(), expected.Y(), expected.Z());
    return false;
  }
  return true;
}

// The L-shaped face at z = 5.
TopoDS_Face l_face() {
  BRepBuilderAPI_MakePolygon outline;
  for (const auto& [x, y] : {std::pair{0.0, 0.0}, std::pair{40.0, 0.0}, std::pair{40.0, 10.0},
                             std::pair{10.0, 10.0}, std::pair{10.0, 30.0}, std::pair{0.0, 30.0}}) {
    outline.Add(gp_Pnt(x, y, 5.0));
  }
  outline.Close();
  return BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
}

// The face with its surface and edges stored as splines.
TopoDS_Face as_spline(const TopoDS_Face& face) {
  const TopoDS_Shape converted = BRepBuilderAPI_NurbsConvert(face, true).Shape();
  TopExp_Explorer faces(converted, TopAbs_FACE);
  return TopoDS::Face(faces.Current());
}

void plane_and_spline_faces() {
  const TopoDS_Face plane = l_face();
  CHECK(BRepAdaptor_Surface(plane).GetType() == GeomAbs_Plane);
  CHECK(at(flat_face_middle(plane), gp_Pnt(15, 10, 5)));

  const TopoDS_Face spline = as_spline(plane);
  CHECK(BRepAdaptor_Surface(spline).GetType() == GeomAbs_BSplineSurface);
  CHECK(at(flat_face_middle(spline), gp_Pnt(15, 10, 5)));

  // Turned a quarter about x and moved by (100, 0, 0) as a location: the
  // middle (15, 10, 5) goes to (115, -5, 10).
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), std::acos(0.0));
  gp_Trsf move;
  move.SetTranslation(gp_Vec(100, 0, 0));
  const TopLoc_Location placed(move * turn);
  CHECK(at(flat_face_middle(TopoDS::Face(plane.Moved(placed))), gp_Pnt(115, -5, 10)));
  CHECK(at(flat_face_middle(TopoDS::Face(spline.Moved(placed))), gp_Pnt(115, -5, 10)));
}

void curved_face() {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(5.0, 10.0).Shape();
  int sides = 0;
  for (TopExp_Explorer faces(cylinder, TopAbs_FACE); faces.More(); faces.Next()) {
    const TopoDS_Face& face = TopoDS::Face(faces.Current());
    if (BRepAdaptor_Surface(face).GetType() == GeomAbs_Cylinder) {
      ++sides;
      CHECK(!flat_face_middle(face));
      CHECK(!flat_face_middle(as_spline(face)));
    }
  }
  CHECK(sides == 1);
}

} // namespace

MITCAD_BUNDLED_TEST(flat_face_middle) {
  try {
    plane_and_spline_faces();
    curved_face();
  } catch (const Standard_Failure& e) {
    std::fprintf(stderr, "flat face middle threw: %s\n", e.what());
    ++test::failures;
  }
  return test::failures == 0 ? 0 : 1;
}
