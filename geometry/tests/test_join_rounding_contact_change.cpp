// SPDX-License-Identifier: MIT
// The join of faces on one surface (join_same_surfaces, mitcad#1261) leaves
// two pieces of a rounding apart where, at an end of the edge between them,
// two other faces meet that do not lie on one surface (mitcad#4542): there
// the rounding's contact passes from one face of the body onto another, and
// the geometry kernel starts a new face of the rounding there, as the
// bodies the files store have it. A hook's rail ended with a rounding of
// its end face's arc, whose contact on the end face runs onto the wall the
// rail stands on: joined, the two pieces made one face where the file has
// two, and a later rounding along them one face where it has two, four
// times over (76 faces against the file's 84).
//
// Two boxes fused without merging their coplanar faces, [0, 10] and
// [10, 20] along x, the second only 8 deep: the tops, bottoms and fronts are
// each two faces on one plane that meet along an edge. The tops' edge ends
// at the front, where the two fronts (one plane) meet, and at the second
// box's back, where that back and the first box's side beyond it (two
// planes) meet. The fronts' edge ends at the bottoms and the tops, each
// pair on one plane.

#include <algorithm>
#include <cmath>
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

// The fused boxes, each face named B:f<k>, or with `rounding` the tops and
// the fronts named as two pieces of a rounding each (the second top named
// `second_top`).
ShapePtr two_boxes(bool rounding, const char* second_top = "F9:fillet(E{F1:top|F1:side})#1") {
  const TopoDS_Shape a = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 10)).Shape();
  const TopoDS_Shape b = BRepPrimAPI_MakeBox(gp_Pnt(10, 0, 0), gp_Pnt(20, 8, 10)).Shape();
  BRepAlgoAPI_Fuse fuse(a, b);
  CHECK(fuse.IsDone());
  const struct {
    gp_Pnt at;
    const char* name;
  } pieces[] = {
      {gp_Pnt(5, 5, 10), "F9:fillet(E{F1:top|F1:side})#0"},
      {gp_Pnt(15, 4, 10), second_top},
      {gp_Pnt(5, 0, 5), "F9:fillet(E{F1:front|F1:side})#0"},
      {gp_Pnt(15, 0, 5), "F9:fillet(E{F1:front|F1:side})#1"},
  };
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    std::string name = "B:f" + std::to_string(k++);
    for (const auto& piece : pieces) {
      if (rounding && centre(it.Current()).Distance(piece.at) < 1e-6) {
        name = piece.name;
      }
    }
    names.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(fuse.Shape(), names);
}

void test_faces_of_other_features_are_joined_as_before() {
  const ShapePtr body = two_boxes(false);
  CHECK(body->face_count() == 11);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join rounding contact change: plain faces: %d faces\n", joined->face_count());
  // The tops, the bottoms and the fronts each joined.
  CHECK(joined->face_count() == 8);
}

void test_rounding_pieces_stay_apart_where_the_contact_changes_face() {
  const ShapePtr body = two_boxes(true);
  CHECK(body->face_count() == 11);
  CHECK(face_at(*body, gp_Pnt(5, 5, 10)) >= 0 && face_at(*body, gp_Pnt(15, 4, 10)) >= 0);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join rounding contact change: rounding pieces: %d faces\n", joined->face_count());
  // The tops apart: their edge ends where the second box's back and the
  // first box's side beyond it meet.
  CHECK(joined->face_count() == 9);
  const int first = face_at(*joined, gp_Pnt(5, 5, 10));
  const int second = face_at(*joined, gp_Pnt(15, 4, 10));
  CHECK(first >= 0 && second >= 0);
  if (first >= 0 && second >= 0) {
    CHECK(joined->face_names(first).size() == 1 &&
          joined->face_names(first).front() == "F9:fillet(E{F1:top|F1:side})#0");
    CHECK(joined->face_names(second).size() == 1 &&
          joined->face_names(second).front() == "F9:fillet(E{F1:top|F1:side})#1");
  }
  // The fronts joined: at both ends of their edge the other faces lie on
  // one plane (the bottoms, the tops). Their joined face holds both names.
  const int front = face_at(*joined, gp_Pnt(10, 0, 5));
  CHECK(front >= 0);
  if (front >= 0) {
    CHECK(joined->face_names(front).size() == 2);
  }
  // The bottoms, plain faces, joined as before.
  CHECK(face_at(*joined, gp_Pnt(5, 5, 0)) < 0);
}

// Roundings of two features on one surface are joined as before, also
// where the contact changes face at an end of their edge (the keyhole
// design, mitcad#4317: a rim rounded by two features, kept apart at the
// stem's wall, left a vertex a later rounding up the wall could not end at).
void test_roundings_of_two_features_are_joined() {
  const ShapePtr body = two_boxes(true, "F12:fillet(E{F1:top|F1:end})");
  CHECK(body->face_count() == 11);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join rounding contact change: two features' roundings: %d faces\n", joined->face_count());
  // The tops, the bottoms and the fronts each joined.
  CHECK(joined->face_count() == 8);
  CHECK(face_at(*joined, gp_Pnt(5, 5, 10)) < 0 && face_at(*joined, gp_Pnt(15, 4, 10)) < 0);
  for (int i = 0; i < joined->face_count(); ++i) {
    const NameList& names = joined->face_names(i);
    if (std::find(names.begin(), names.end(), "F12:fillet(E{F1:top|F1:end})") != names.end()) {
      CHECK(std::find(names.begin(), names.end(), "F9:fillet(E{F1:top|F1:side})#0") != names.end());
    }
  }
}

} // namespace

MITCAD_BUNDLED_TEST(join_rounding_contact_change) {
  test::guarded("faces_of_other_features_are_joined_as_before", test_faces_of_other_features_are_joined_as_before);
  test::guarded("rounding_pieces_stay_apart_where_the_contact_changes_face",
                test_rounding_pieces_stay_apart_where_the_contact_changes_face);
  test::guarded("roundings_of_two_features_are_joined", test_roundings_of_two_features_are_joined);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("rounding pieces stay apart where their contact passes onto another face: ok\n");
  return 0;
}
