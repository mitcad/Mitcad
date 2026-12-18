// SPDX-License-Identifier: MIT
// The join of faces on one surface (join_same_surfaces, mitcad#1261) leaves
// apart the faces a body marks as kept apart (Shape::keep_apart): the pieces
// of one chamfer that the geometry kernel walked apart and the walked faces'
// conversion put on one cone (canonical_walked, mitcad#4927), each keeping
// the name the chamfer gave it. Unmarked pieces of one chamfer on one
// surface (the kernel's own exact bevels) are joined as before. The mark
// goes on with the body's notes, also into the join's result.
//
// Two boxes fused without merging their coplanar faces, [0, 10] and
// [10, 20] along x, the second only 8 deep: the tops, bottoms and fronts are
// each two faces on one plane that meet along an edge. The fronts are named
// as two pieces of one chamfer; at both ends of their edge the other faces
// lie on one plane (the bottoms, the tops), so nothing but the mark keeps
// them apart.

#include <cstdio>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <gp_Pnt.hxx>

#include "../src/face_join.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

using namespace mitcad::geometry;

namespace {

const char* const kFirst = "F9:chamfer(E{F1:front|F1:side})#0";
const char* const kSecond = "F9:chamfer(E{F1:front|F1:side})#1";

gp_Pnt centre(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.CentreOfMass();
}

// The face of `shape` whose centre lies at `at`, or -1.
int face_at(const Shape& shape, const gp_Pnt& at) {
  for (int i = 0; i < shape.face_count(); ++i) {
    if (centre(shape.face(i)).Distance(at) < 1e-6) {
      return i;
    }
  }
  return -1;
}

// The fused boxes, each face named B:f<k>, the fronts as two pieces of one
// chamfer.
ShapePtr two_boxes() {
  const TopoDS_Shape a = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 10)).Shape();
  const TopoDS_Shape b = BRepPrimAPI_MakeBox(gp_Pnt(10, 0, 0), gp_Pnt(20, 8, 10)).Shape();
  BRepAlgoAPI_Fuse fuse(a, b);
  CHECK(fuse.IsDone());
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    std::string name = "B:f" + std::to_string(k++);
    if (centre(it.Current()).Distance(gp_Pnt(5, 0, 5)) < 1e-6) {
      name = kFirst;
    } else if (centre(it.Current()).Distance(gp_Pnt(15, 0, 5)) < 1e-6) {
      name = kSecond;
    }
    names.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(fuse.Shape(), names);
}

void test_unmarked_chamfer_pieces_are_joined_as_before() {
  const ShapePtr body = two_boxes();
  CHECK(body->face_count() == 11);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join chamfer pieces: unmarked: %d faces\n", joined->face_count());
  // The tops, the bottoms and the fronts each joined; the fronts' face
  // holds both names.
  CHECK(joined->face_count() == 8);
  const int front = face_at(*joined, gp_Pnt(10, 0, 5));
  CHECK(front >= 0);
  if (front >= 0) {
    CHECK(joined->face_names(front).size() == 2);
  }
}

void test_marked_chamfer_pieces_stay_apart() {
  const ShapePtr body = two_boxes();
  body->keep_apart(kFirst, kSecond);
  const int a = face_at(*body, gp_Pnt(5, 0, 5));
  const int b = face_at(*body, gp_Pnt(15, 0, 5));
  CHECK(a >= 0 && b >= 0);
  CHECK(body->kept_apart(a, b) && body->kept_apart(b, a));
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join chamfer pieces: marked: %d faces\n", joined->face_count());
  // The fronts apart, each with its own name; the tops and the bottoms
  // joined as before.
  CHECK(joined->face_count() == 9);
  const int first = face_at(*joined, gp_Pnt(5, 0, 5));
  const int second = face_at(*joined, gp_Pnt(15, 0, 5));
  CHECK(first >= 0 && second >= 0);
  if (first < 0 || second < 0) {
    return;
  }
  CHECK(joined->face_names(first).size() == 1 && joined->face_names(first).front() == kFirst);
  CHECK(joined->face_names(second).size() == 1 && joined->face_names(second).front() == kSecond);
  // The mark goes on with the result: a second join leaves them apart too.
  CHECK(joined->kept_apart(first, second));
  const ShapePtr again = detail::join_same_surfaces(joined);
  CHECK(again != nullptr && again->face_count() == 9);
}

} // namespace

MITCAD_BUNDLED_TEST(join_chamfer_pieces_kept_apart) {
  test::guarded("unmarked_chamfer_pieces_are_joined_as_before", test_unmarked_chamfer_pieces_are_joined_as_before);
  test::guarded("marked_chamfer_pieces_stay_apart", test_marked_chamfer_pieces_stay_apart);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("pieces of one chamfer marked as kept apart stay apart in the join: ok\n");
  return 0;
}
