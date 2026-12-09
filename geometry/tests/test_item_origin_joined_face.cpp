// SPDX-License-Identifier: MIT
// An edge of a feature's result next to a face the result joined with
// another on its surface (mitcad#3827, from GitHub mitcad/Mitcad#1334).
//
// A step block: a block 10 x 10 x 10 with a lower one 10 x 10 x 5 beside
// it, their fronts (y = 0) in one plane. Before, the two fronts are faces
// of their own; in the result they are one face, named as the taller
// block's front. The lower block's top edge on the front is the same edge
// in both, but its name in the result runs between the joined front and
// the top, two faces that share no edge before. item_origin finds it on
// the body before by where it lies: the edge between the lower block's
// own front and its top (Modified, with that name). An edge whose faces
// were not renamed keeps its name (Same); a name between two faces that
// meet nowhere stays Lost.

#include <cmath>
#include <cstdio>
#include <memory>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <Bnd_Box.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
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

// A face named by its plane and the block it lies on: "a" the taller
// block (x from 0 to 10), "b" the lower one (x from 10 to 20); a face
// across both, joined, carries the taller block's name.
std::string face_label(const TopoDS_Shape& face) {
  Bnd_Box box;
  BRepBndLib::AddOptimal(face, box, false, false);
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  constexpr double kFlat = 1.0e-6;
  std::string plane;
  if (x1 - x0 < kFlat) {
    plane = "x" + std::to_string(static_cast<int>(std::lround(x0)));
  } else if (y1 - y0 < kFlat) {
    plane = "y" + std::to_string(static_cast<int>(std::lround(y0)));
  } else {
    plane = "z" + std::to_string(static_cast<int>(std::lround(z0)));
  }
  const char* block = x0 >= 10.0 - kFlat ? "b" : "a";
  return "F1:side(" + plane + block + ")";
}

// The step block, its fronts apart (`joined` false) or one face.
ShapePtr step_block(bool joined) {
  const TopoDS_Shape tall = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 10)).Shape();
  const TopoDS_Shape low = BRepPrimAPI_MakeBox(gp_Pnt(10, 0, 0), gp_Pnt(20, 10, 5)).Shape();
  BRepAlgoAPI_Fuse fused(tall, low);
  CHECK(fused.IsDone());
  if (joined) {
    fused.SimplifyResult();
  }
  std::vector<Shape::NamedFace> faces;
  for (TopExp_Explorer face(fused.Shape(), TopAbs_FACE); face.More(); face.Next()) {
    faces.push_back({face.Current(), NameList{face_label(face.Current())}});
  }
  return std::make_shared<Shape>(fused.Shape(), faces);
}

void test_edge_beside_joined_face() {
  const ShapePtr before = step_block(false);
  const ShapePtr after = step_block(true);
  const std::string front_a = "F1:side(y0a)";
  const std::string front_b = "F1:side(y0b)";
  const std::string top_b = "F1:side(z5b)";
  const std::string left_a = "F1:side(x0a)";
  // The fronts apart before, one face after.
  CHECK(before->matching_faces(front_b).size() == 1);
  CHECK(after->matching_faces(front_b).empty());
  CHECK(after->matching_faces(front_a).size() == 1);

  // The lower block's top front edge: between the joined front and the
  // top in the result, between its own front and the top before.
  const std::string joined_name = make_edge_name(front_a, top_b);
  CHECK(after->find_edges(joined_name).size() == 1);
  CHECK(before->find_edges(joined_name).empty());
  const std::vector<int> own = before->find_edges(make_edge_name(front_b, top_b));
  CHECK(own.size() == 1);
  const ItemOrigin origin = item_origin(*before, after.get(), 'E', joined_name);
  std::printf("  %s: %s\n", joined_name.c_str(), origin.name.c_str());
  CHECK(origin.kind == ItemOrigin::Kind::Modified);
  CHECK(own.size() == 1 && origin.name == before->edge_name(own.front()));

  // An edge between faces the result did not rename: the same.
  const std::string corner = make_edge_name(left_a, front_a);
  CHECK(after->find_edges(corner).size() == 1);
  const ItemOrigin same = item_origin(*before, after.get(), 'E', corner);
  CHECK(same.kind == ItemOrigin::Kind::Same);
  CHECK(same.name == corner);

  // Two faces that meet nowhere: no edge, before or after.
  const ItemOrigin lost = item_origin(*before, after.get(), 'E', make_edge_name(left_a, top_b));
  CHECK(lost.kind == ItemOrigin::Kind::Lost);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(item_origin_joined_face) {
  test::guarded("edge beside a joined face", test::test_edge_beside_joined_face);
  if (test::failures == 0) {
    std::puts("test_item_origin_joined_face: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
