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
//
// No change of the contact where the other face at right angles goes on
// tangentially from one of the faces the rounding was made between
// (mitcad#5070): three prisms (a square and two triangles) whose tops meet
// at a vertex of the front, see three_prisms.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <initializer_list>
#include <string>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <GC_MakeArcOfCircle.hxx>
#include <GProp_GProps.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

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

// (mitcad#5334) A block [0, 10]^3 fused with one beside it whose front
// starts with a quarter round of 3, tangent to the first block's front at
// x 10 (a prism of the outline (10, 0), the arc about (10, 3) to (13, 3),
// (13, 10), (10, 10)): the tops are two pieces of a rounding on one plane,
// their edge ending at the front where the first block's front plane and
// the quarter round meet tangentially, at the back where the backs (one
// plane) meet. The quarter round named `round`.
ShapePtr block_and_round(const char* round) {
  const TopoDS_Shape a = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(10, 10, 10)).Shape();
  const double h = 3.0 / std::sqrt(2.0);
  const occ::handle<Geom_TrimmedCurve> arc =
      GC_MakeArcOfCircle(gp_Pnt(10, 0, 0), gp_Pnt(10 + h, 3 - h, 0), gp_Pnt(13, 3, 0)).Value();
  BRepBuilderAPI_MakeWire wire;
  wire.Add(BRepBuilderAPI_MakeEdge(arc).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(13, 3, 0), gp_Pnt(13, 10, 0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(13, 10, 0), gp_Pnt(10, 10, 0)).Edge());
  wire.Add(BRepBuilderAPI_MakeEdge(gp_Pnt(10, 10, 0), gp_Pnt(10, 0, 0)).Edge());
  CHECK(wire.IsDone());
  const TopoDS_Shape b = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire()).Face(), gp_Vec(0, 0, 10)).Shape();
  BRepAlgoAPI_Fuse fuse(a, b);
  CHECK(fuse.IsDone());
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    const gp_Pnt at = centre(it.Current());
    std::string name = "B:f" + std::to_string(k++);
    if (at.Distance(gp_Pnt(5, 5, 10)) < 1e-6) {
      name = "F9:fillet(E{F1:top|F1:side})#0";
    } else if (std::abs(at.Z() - 10.0) < 1e-6 && at.X() > 10.0) {
      name = "F9:fillet(E{F1:top|F1:side})#1";
    } else if (BRepAdaptor_Surface(TopoDS::Face(it.Current())).GetType() == GeomAbs_Cylinder) {
      name = round;
    }
    names.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(fuse.Shape(), names);
}

// A prism of the polygon `points` (at z = 0, anticlockwise seen from
// above) up to z = 10.
TopoDS_Shape prism(std::initializer_list<gp_Pnt> points) {
  BRepBuilderAPI_MakePolygon polygon;
  for (const gp_Pnt& point : points) {
    polygon.Add(point);
  }
  polygon.Close();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(polygon.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 10)).Shape();
}

// Three prisms fused without merging their coplanar faces: a square
// [0, 10] x [0, 10] and two triangles that fill [10, 20] x [0, 10], parted
// by the diagonal from (10, 0) to (20, 10). Their tops are three faces on
// one plane: the square's and the back triangle's meet along the edge
// x = 10, which ends at the front at (10, 0, 10), where the front
// triangle's top and the two fronts (y = 0, the square's and the front
// triangle's) meet: the front triangle's top on the tops' plane (the face
// the rounding touches there), the fronts at right angles to it, going on
// from one another tangentially along their edge x = 10. The square's and
// the back triangle's tops are named as two pieces of a rounding made
// between `F1:wall` and `F1:floor`, the fronts `front`#0 and #1, the other
// faces B:f<k>.
ShapePtr three_prisms(const std::string& front) {
  const TopoDS_Shape square = prism({gp_Pnt(0, 0, 0), gp_Pnt(10, 0, 0), gp_Pnt(10, 10, 0), gp_Pnt(0, 10, 0)});
  const TopoDS_Shape back = prism({gp_Pnt(10, 0, 0), gp_Pnt(20, 10, 0), gp_Pnt(10, 10, 0)});
  const TopoDS_Shape fore = prism({gp_Pnt(10, 0, 0), gp_Pnt(20, 0, 0), gp_Pnt(20, 10, 0)});
  BRepAlgoAPI_Fuse first(square, back);
  CHECK(first.IsDone());
  BRepAlgoAPI_Fuse fuse(first.Shape(), fore);
  CHECK(fuse.IsDone());
  const struct {
    gp_Pnt at;
    std::string name;
  } named[] = {
      {gp_Pnt(5, 5, 10), "F9:fillet(E{F1:wall|F1:floor})#0"},
      {gp_Pnt(40.0 / 3.0, 20.0 / 3.0, 10), "F9:fillet(E{F1:wall|F1:floor})#1"},
      {gp_Pnt(5, 0, 5), front + "#0"},
      {gp_Pnt(15, 0, 5), front + "#1"},
  };
  std::vector<Shape::NamedFace> names;
  int k = 0;
  for (TopExp_Explorer it(fuse.Shape(), TopAbs_FACE); it.More(); it.Next()) {
    std::string name = "B:f" + std::to_string(k++);
    for (const auto& face : named) {
      if (centre(it.Current()).Distance(face.at) < 1e-6) {
        name = face.name;
      }
    }
    names.push_back({it.Current(), {name}});
  }
  return std::make_shared<Shape>(fuse.Shape(), names);
}

void test_pieces_joined_where_the_contact_goes_on_over_the_same_rounding() {
  const ShapePtr body = block_and_round("F9:fillet(E{F1:front|F1:end})");
  CHECK(body->face_count() == 10);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join rounding contact change: over the same rounding: %d faces\n", joined->face_count());
  // The tops joined (both names on one face), the bottoms and the backs
  // too; the fronts (a plane and the quarter round) stay.
  CHECK(joined->face_count() == 7);
  CHECK(face_at(*joined, gp_Pnt(5, 5, 10)) < 0);
  int tops = 0;
  for (int i = 0; i < joined->face_count(); ++i) {
    const NameList& names = joined->face_names(i);
    if (std::find(names.begin(), names.end(), "F9:fillet(E{F1:top|F1:side})#0") != names.end()) {
      ++tops;
      CHECK(std::find(names.begin(), names.end(), "F9:fillet(E{F1:top|F1:side})#1") != names.end());
    }
  }
  CHECK(tops == 1);
}

void test_pieces_apart_where_the_contact_goes_on_over_an_earlier_rounding() {
  const ShapePtr body = block_and_round("F4:fillet(E{F1:front|F1:end})");
  CHECK(body->face_count() == 10);
  const ShapePtr joined = detail::join_same_surfaces(body);
  CHECK(joined != nullptr);
  if (joined == nullptr) {
    return;
  }
  std::printf("join rounding contact change: over an earlier rounding: %d faces\n", joined->face_count());
  // The rule of mitcad#4542 as before: the tops apart.
  CHECK(joined->face_count() == 8);
  CHECK(face_at(*joined, gp_Pnt(5, 5, 10)) >= 0);
}

// The rounding's pieces are joined where the face at right angles at the
// vertex goes on tangentially from one of the faces the rounding was made
// between (`F1:wall`): the rounding meets its own face's continuation
// there, not another face (a plate's rounding along a boss's side ending
// where the boss's corner rounding stands on the plate, mitcad#5070). Where
// that face goes on from other faces only, they stay apart (mitcad#4542).
void test_rounding_pieces_joined_where_the_face_goes_on_from_their_own() {
  for (const bool own : {true, false}) {
    const ShapePtr body = three_prisms(own ? "F1:wall" : "B:front");
    CHECK(body->face_count() == 12);
    CHECK(face_at(*body, gp_Pnt(5, 5, 10)) >= 0 && face_at(*body, gp_Pnt(40.0 / 3.0, 20.0 / 3.0, 10)) >= 0);
    CHECK(face_at(*body, gp_Pnt(5, 0, 5)) >= 0 && face_at(*body, gp_Pnt(15, 0, 5)) >= 0);
    const ShapePtr joined = detail::join_same_surfaces(body);
    CHECK(joined != nullptr);
    if (joined == nullptr) {
      continue;
    }
    std::printf("join rounding contact change: the front %s: %d faces\n",
                own ? "named as the rounding's own face" : "of another name", joined->face_count());
    // The tops, bottoms, fronts and backs each one face; the square's top
    // apart where the front is not the rounding's own face.
    CHECK(joined->face_count() == (own ? 6 : 7));
    CHECK((face_at(*joined, gp_Pnt(5, 5, 10)) >= 0) == !own);
    if (own) {
      for (int i = 0; i < joined->face_count(); ++i) {
        const NameList& names = joined->face_names(i);
        if (std::find(names.begin(), names.end(), "F9:fillet(E{F1:wall|F1:floor})#0") != names.end()) {
          CHECK(std::find(names.begin(), names.end(), "F9:fillet(E{F1:wall|F1:floor})#1") != names.end());
        }
      }
    }
  }
}

} // namespace

MITCAD_BUNDLED_TEST(join_rounding_contact_change) {
  test::guarded("faces_of_other_features_are_joined_as_before", test_faces_of_other_features_are_joined_as_before);
  test::guarded("rounding_pieces_stay_apart_where_the_contact_changes_face",
                test_rounding_pieces_stay_apart_where_the_contact_changes_face);
  test::guarded("roundings_of_two_features_are_joined", test_roundings_of_two_features_are_joined);
  test::guarded("pieces_joined_where_the_contact_goes_on_over_the_same_rounding",
                test_pieces_joined_where_the_contact_goes_on_over_the_same_rounding);
  test::guarded("pieces_apart_where_the_contact_goes_on_over_an_earlier_rounding",
                test_pieces_apart_where_the_contact_goes_on_over_an_earlier_rounding);
  test::guarded("rounding_pieces_joined_where_the_face_goes_on_from_their_own",
                test_rounding_pieces_joined_where_the_face_goes_on_from_their_own);
  if (test::failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", test::failures);
    return 1;
  }
  std::printf("rounding pieces stay apart where their contact passes onto another face: ok\n");
  return 0;
}
