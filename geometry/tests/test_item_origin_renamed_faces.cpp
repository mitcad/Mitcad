// SPDX-License-Identifier: MIT
// An edge of a feature's result whose faces the result named anew
// (mitcad#5463, cloud report #2085), and such a face and a vertex on it
// (mitcad#7820).
//
// A sheet body's Chamfer preview names the sheet's walls by the sheet's
// curves (`F3:sheet_side0(F67:sheet_curve(0))`) where the body before has
// the cut's own names (`F67:side(c9[c12,c10])`), so no face beside an edge
// of the preview is found by name on the body before. Here a plate 20 x 10
// x 2 is the body before, its faces named by their planes; the result is a
// new plate of the same size with one corner's thickness edge chamfered,
// every plane face named in another scheme and the chamfer's face its own.
// item_origin finds the other corner's thickness edge, left in place, and
// the front top edge, cut short by the chamfer, on the body before by where
// they lie (Modified, with those edges' names); an edge of the chamfer's
// face lies on no edge before and stays Made.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepBndLib.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <Bnd_Box.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/item_origin.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/shape.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kFlat = 1.0e-6;

// A face's plane ("x0", "y10", "z2"), empty for one in no axis plane (the
// chamfer's).
std::string plane_of(const TopoDS_Shape& face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  if (x1 - x0 < kFlat) {
    return "x" + std::to_string(static_cast<int>(std::lround(x0)));
  }
  if (y1 - y0 < kFlat) {
    return "y" + std::to_string(static_cast<int>(std::lround(y0)));
  }
  if (z1 - z0 < kFlat) {
    return "z" + std::to_string(static_cast<int>(std::lround(z0)));
  }
  return {};
}

// The body before's names: the cut's own.
std::string before_name(const std::string& plane) { return "F67:side(" + plane + ")"; }

// The result's names: the sheet's, by its curves.
std::string after_name(const std::string& plane) { return "F3:sheet_side0(F67:sheet_curve(" + plane + "))"; }

ShapePtr named(const TopoDS_Shape& shape, bool after) {
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
    const std::string plane = plane_of(face.Current());
    const std::string name = plane.empty() ? "F80:chamfer" : (after ? after_name(plane) : before_name(plane));
    faces.push_back({face.Current(), NameList{name}});
  }
  return std::make_shared<Shape>(shape, faces);
}

TopoDS_Shape plate() { return BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(20, 10, 2)).Shape(); }

// The plate's thickness edge at x 0, y 0.
TopoDS_Edge corner_edge(const TopoDS_Shape& shape) {
  for (TopExp_Explorer edge(shape, TopAbs_EDGE); edge.More(); edge.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(edge.Current(), box, false, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (x1 < kFlat && y1 < kFlat && z1 - z0 > 1.0) {
      return TopoDS::Edge(edge.Current());
    }
  }
  return {};
}

void test_edges_beside_renamed_faces() {
  const ShapePtr before = named(plate(), false);
  const TopoDS_Shape fresh = plate();
  const TopoDS_Edge corner = corner_edge(fresh);
  CHECK(!corner.IsNull());
  BRepFilletAPI_MakeChamfer chamfer(fresh);
  chamfer.Add(1.0, corner);
  chamfer.Build();
  CHECK(chamfer.IsDone());
  if (!chamfer.IsDone()) {
    return;
  }
  const ShapePtr after = named(chamfer.Shape(), true);
  CHECK(after->matching_faces("F80:chamfer").size() == 1);
  CHECK(after->matching_faces(before_name("y0")).empty());

  // The other corner's thickness edge, left in place: Modified, its name
  // before.
  const std::string other = make_edge_name(after_name("x20"), after_name("y0"));
  CHECK(after->find_edges(other).size() == 1);
  const std::vector<int> other_before = before->find_edges(make_edge_name(before_name("x20"), before_name("y0")));
  CHECK(other_before.size() == 1);
  const ItemOrigin left = item_origin(*before, after.get(), 'E', other);
  std::printf("  %s: %s\n", other.c_str(), left.name.c_str());
  CHECK(left.kind == ItemOrigin::Kind::Modified);
  CHECK(other_before.size() == 1 && left.name == before->edge_name(other_before.front()));

  // The front top edge, cut short by the chamfer: Modified, the whole
  // edge's name before.
  const std::string top = make_edge_name(after_name("y0"), after_name("z2"));
  CHECK(after->find_edges(top).size() == 1);
  const std::vector<int> top_before = before->find_edges(make_edge_name(before_name("y0"), before_name("z2")));
  CHECK(top_before.size() == 1);
  const ItemOrigin short_top = item_origin(*before, after.get(), 'E', top);
  std::printf("  %s: %s\n", top.c_str(), short_top.name.c_str());
  CHECK(short_top.kind == ItemOrigin::Kind::Modified);
  CHECK(top_before.size() == 1 && short_top.name == before->edge_name(top_before.front()));

  // The walls themselves (mitcad#7820, a sheet's side face picked over a
  // Flange's preview): the one left in place, the one cut short and the
  // vertex between two of them; the chamfer's own face and vertex are on
  // none before.
  for (const char* plane : {"x20", "y0"}) {
    const ItemOrigin wall = item_origin(*before, after.get(), 'F', after_name(plane));
    CHECK(wall.kind == ItemOrigin::Kind::Modified && wall.name == before_name(plane));
  }
  const auto corner_of = [](const std::string& x, const std::string& y, const std::string& z) {
    return make_vertex_name(NameList{x, y, z});
  };
  const ItemOrigin vertex =
      item_origin(*before, after.get(), 'V', corner_of(after_name("x20"), after_name("y0"), after_name("z2")));
  CHECK(vertex.kind == ItemOrigin::Kind::Modified);
  CHECK(before->find_vertices(vertex.name) ==
        before->find_vertices(corner_of(before_name("x20"), before_name("y0"), before_name("z2"))));
  CHECK(item_origin(*before, after.get(), 'F', "F80:chamfer").kind == ItemOrigin::Kind::Made);
  CHECK(item_origin(*before, after.get(), 'V', corner_of("F80:chamfer", after_name("y0"), after_name("z2"))).kind ==
        ItemOrigin::Kind::Made);

  // The chamfer face's top edge: on no edge before, the feature's own.
  const std::string made = make_edge_name("F80:chamfer", after_name("z2"));
  CHECK(after->find_edges(made).size() == 1);
  CHECK(item_origin(*before, after.get(), 'E', made).kind == ItemOrigin::Kind::Made);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(item_origin_renamed_faces) {
  test::guarded("edges beside faces the result named anew", test::test_edges_beside_renamed_faces);
  if (test::failures == 0) {
    std::puts("test_item_origin_renamed_faces: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
