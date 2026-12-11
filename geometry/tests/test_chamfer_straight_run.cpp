// SPDX-License-Identifier: MIT
// MitCad's chamfer of a straight run of edges across a wedge (mitcad#4224,
// straight_run_dressup.hpp). A block 40 x 20 x 10 with a pocket 10 x 16 x 5
// in its top, 2 from its side y = 0, the pocket's rim along that side
// bevelled 2 earlier: the bevel reaches the side, so that along the pocket
// the side meets the bevel's face in a 45 degree wedge on the line of the
// side's top edge. The top edge's three pieces chamfered 2 at once (as
// the .f3d design of mitcad#4224 does) give one bevel in one plane along the
// whole line, cutting the earlier bevel's face where it crosses it. The
// geometry kernel could not: "the corner's computation gives no result".

#include <cmath>
#include <cstdio>
#include <exception>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GProp_GProps.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using mitcad::geometry::ChamferSet;
using mitcad::geometry::Shape;

double solid_volume(const Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape.occt(), props);
  return props.Mass();
}

double area(const TopoDS_Face& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// The block with the pocket and the wedge its rim's bevel left along the
// side (the triangle y 0..2, z 8..10 under the top, x 15..25); faces named.
Shape block_with_wedge() {
  TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 40, 20, 10).Shape();
  block = BRepAlgoAPI_Cut(block, BRepPrimAPI_MakeBox(gp_Pnt(15, 2, 5), 10, 16, 6).Shape()).Shape();
  BRepBuilderAPI_MakePolygon triangle(gp_Pnt(15, 0, 10), gp_Pnt(15, 2, 8), gp_Pnt(15, 2, 11), gp_Pnt(15, 0, 11),
                                      true);
  const TopoDS_Shape wedge =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(triangle.Wire(), true).Face(), gp_Vec(10, 0, 0)).Shape();
  block = BRepAlgoAPI_Cut(block, wedge).Shape();
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(block, TopAbs_FACE, faces);
  std::vector<Shape::NamedFace> named;
  for (int i = 1; i <= faces.Extent(); ++i) {
    named.push_back({faces(i), {"F1:f" + std::to_string(i)}});
  }
  return Shape(block, named);
}

// The names of the edges on the line y = 0, z = 10: the side's top edge's
// pieces.
std::vector<std::string> top_edge_pieces(const Shape& body) {
  std::vector<std::string> names;
  for (int e = 0; e < body.edge_count(); ++e) {
    const BRepAdaptor_Curve curve(body.edge(e));
    const gp_Pnt middle = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter()));
    if (curve.GetType() == GeomAbs_Line && std::abs(middle.Y()) < 1e-9 && std::abs(middle.Z() - 10.0) < 1e-9) {
      names.push_back(body.edge_name(e));
    }
  }
  return names;
}

void test_one_bevel_across_the_wedge() {
  const Shape body = block_with_wedge();
  ChamferSet set;
  set.edges = top_edge_pieces(body);
  set.spec.distance = 2.0;
  std::printf("top edge pieces: %d\n", static_cast<int>(set.edges.size()));
  CHECK(set.edges.size() == 3u);
  try {
    const auto result = mitcad::geometry::chamfer("F2", body, {set});
    const bool valid = BRepCheck_Analyzer(result->occt()).IsValid();
    // The bevel's triangle (legs 2) along the 30 of the top, and its part
    // between the side and the wedge's face (area 1) along the 10 of the
    // wedge.
    const double removed = solid_volume(body) - solid_volume(*result);
    std::printf("valid %d, removed %.9f (expected 70)\n", valid ? 1 : 0, removed);
    CHECK(valid);
    CHECK(std::abs(removed - 70.0) < 1e-6);
    // One bevel face, in the plane z = 8 + y: 2 sqrt 2 wide along the top,
    // sqrt 2 up to the wedge's face along the wedge.
    int bevels = 0;
    for (int f = 0; f < result->face_count(); ++f) {
      bool bevel = false;
      for (const std::string& name : result->face_names(f)) {
        bevel = bevel || name.rfind("F2:chamfer(", 0) == 0;
      }
      if (!bevel) {
        continue;
      }
      ++bevels;
      const BRepAdaptor_Surface surface(result->face(f));
      const double a = area(result->face(f));
      const double expected = 30.0 * 2.0 * std::sqrt(2.0) + 10.0 * std::sqrt(2.0);
      std::printf("bevel face: type %d, area %.9f (expected %.9f)\n", static_cast<int>(surface.GetType()), a,
                  expected);
      CHECK(surface.GetType() == GeomAbs_Plane);
      if (surface.GetType() == GeomAbs_Plane) {
        const gp_Dir n = surface.Plane().Axis().Direction();
        CHECK(std::abs(n.X()) < 1e-9 && std::abs(std::abs(n.Y()) - std::sqrt(0.5)) < 1e-9 &&
              std::abs(std::abs(n.Z()) - std::sqrt(0.5)) < 1e-9);
      }
      CHECK(std::abs(a - expected) < 1e-6);
    }
    CHECK(bevels == 1);
  } catch (const std::exception& error) {
    std::printf("chamfer: %s\n", error.what());
    CHECK(false);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(chamfer_straight_run) {
  test::guarded("test_one_bevel_across_the_wedge", test::test_one_bevel_across_the_wedge);
  if (test::failures == 0) {
    std::puts("test_chamfer_straight_run: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
