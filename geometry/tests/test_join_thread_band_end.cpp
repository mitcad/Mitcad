// SPDX-License-Identifier: MIT
// A plane joined from a face of the body and a modelled thread's piece
// keeps the body face's names only (mitcad#3554). Where a thread's face
// lies inside its crest (a hole wider than the thread's minor diameter),
// the thread fills the band between them, and the band's flat end lies on
// the body's end face; the next join (a rounding's) made them one face that
// held the thread's names too, which sort first (`F11:…` before `F2:…`), so
// that its edges were named after the thread's piece and a vise's chamfer
// and rounding found no edge of the base's end face.
//
// Two boxes side by side, fused without merging their coplanar faces: the
// top of one is a face of the body, the top of the other a thread's piece;
// their fronts are both faces of the body.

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

const std::string kBodyTop = "F2:end(r{c1})";
const std::string kThreadEnd = "F11:low_thread(F9:side(c13))#0";
const std::string kBodyFront = "F2:side(c2)";
const std::string kOtherFront = "F3:side(c2)";

// The fused boxes, [0, 10] and [10, 20] along x, 10 deep and high, named.
ShapePtr two_boxes() {
  const TopoDS_Shape a = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 10)).Shape();
  const TopoDS_Shape b = BRepPrimAPI_MakeBox(gp_Pnt(10, 0, 0), gp_Pnt(20, 10, 10)).Shape();
  BRepAlgoAPI_Fuse fuse(a, b);
  CHECK(fuse.IsDone());
  std::vector<Shape::NamedFace> names;
  int other = 3;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    const gp_Pnt c = centre(it.Current());
    const bool first = c.X() < 10.0;
    std::string name;
    if (std::abs(c.Z() - 10.0) < 1e-9) {
      name = first ? kBodyTop : kThreadEnd;
    } else if (std::abs(c.Y()) < 1e-9) {
      name = first ? kBodyFront : kOtherFront;
    } else {
      name = std::string(first ? "F2" : "F3") + ":side(c" + std::to_string(other++) + ")";
    }
    names.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(fuse.Shape(), names);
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

bool holds(const Shape& shape, int face, const std::string& name) {
  for (const std::string& n : shape.face_names(face)) {
    if (n == name) {
      return true;
    }
  }
  return false;
}

void test_a_joined_plane_over_a_threads_end_keeps_the_body_faces_names() {
  const ShapePtr body = two_boxes();
  CHECK(face_at(*body, gp_Pnt(5, 5, 10)) >= 0 && face_at(*body, gp_Pnt(15, 5, 10)) >= 0);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  // One top, the body's: the thread's piece's name is gone, and so from
  // the names of the top's edges.
  const int top = face_at(*joined, gp_Pnt(10, 5, 10));
  CHECK(top >= 0);
  if (top >= 0) {
    CHECK(holds(*joined, top, kBodyTop));
    CHECK(!holds(*joined, top, kThreadEnd));
    CHECK(joined->face_names(top).size() == 1);
  }
  for (int e = 0; e < joined->edge_count(); ++e) {
    CHECK(joined->edge_name(e).find("low_thread") == std::string::npos);
  }
  // Two faces of the body joined keep both their names, as before.
  const int front = face_at(*joined, gp_Pnt(10, 0, 5));
  CHECK(front >= 0);
  if (front >= 0) {
    CHECK(holds(*joined, front, kBodyFront));
    CHECK(holds(*joined, front, kOtherFront));
  }
}

} // namespace

MITCAD_BUNDLED_TEST(join_thread_band_end) {
  test::guarded("a_joined_plane_over_a_threads_end_keeps_the_body_faces_names",
                test_a_joined_plane_over_a_threads_end_keeps_the_body_faces_names);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("a joined plane over a thread's end keeps the body face's names: ok\n");
  return 0;
}
