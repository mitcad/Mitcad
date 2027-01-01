// SPDX-License-Identifier: MIT
// Shapes with their names as bytes (P7d): a shape read back has the same
// faces, face, edge and vertex names, notes and infos, volume and what it had measured, and
// later operations find their references on it; damaged bytes are refused.

#include <array>
#include <cstddef>
#include <cstdint>
#include <map>
#include <set>
#include <string>
#include <vector>

#include <BRep_Tool.hxx>
#include <TopExp.hxx>
#include <gp_Pnt.hxx>

#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/pattern.hpp"
#include "mitcad/geometry/persist.hpp"
#include "mitcad/geometry/query.hpp"
#include "../src/util.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// A block with a boss joined onto it and one edge filleted.
ShapePtr part() {
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  const ShapePtr boss = extrude("F4", {circle(5, 30, 20, 8)}, 20, 35);
  const BooleanResult joined = boolean(BooleanOp::Join, {block.get()}, *boss);
  const ShapePtr body = joined.pieces.at(0).shape;
  return fillet("F5", *body, std::vector<std::string>{edge(side("F2", 1, 0), side("F2", 1, 1))}, 3.0);
}

void check_same(const Shape& a, const Shape& b) {
  CHECK(a.face_count() == b.face_count());
  CHECK(a.edge_count() == b.edge_count());
  CHECK(a.vertex_count() == b.vertex_count());
  if (a.face_count() != b.face_count() || a.edge_count() != b.edge_count()) {
    return;
  }
  for (int i = 0; i < a.face_count(); ++i) {
    CHECK(a.face_names(i) == b.face_names(i));
  }
  for (int i = 0; i < a.edge_count(); ++i) {
    CHECK(a.edge_name(i) == b.edge_name(i));
    CHECK(a.edge_faces(i) == b.edge_faces(i));
  }
  for (int i = 0; i < a.vertex_count(); ++i) {
    CHECK(a.vertex_name(i) == b.vertex_name(i));
    CHECK(a.vertex_faces(i) == b.vertex_faces(i));
  }
}

// The faces of a shape with their names, as a Shape is made from.
std::vector<Shape::NamedFace> named_faces(const Shape& shape) {
  std::vector<Shape::NamedFace> named;
  for (int i = 0; i < shape.face_count(); ++i) {
    named.push_back({shape.face(i), shape.face_names(i)});
  }
  return named;
}

// mitcad#841: a stored shape keeps its edges' and vertices' names, which
// are those the shape works out from its faces' names; names given that
// do not fit the shape are worked out instead.
void test_derived_names_are_kept() {
  const ShapePtr original = part();
  const std::string bytes = serialize_shape(*original);
  const ShapePtr copy = deserialize_shape(bytes);
  // Worked out anew from the B-rep read back and the faces' names.
  const Shape derived(copy->occt(), named_faces(*copy));
  check_same(derived, *copy);
  check_same(*original, *copy);
  // The names given are the ones it has, on it and stored and read back:
  // names that no faces give tell them from names worked out.
  Shape::DerivedNames marked = copy->derived_names();
  marked.edge_names.at(0) = "E{kept|kept}";
  marked.vertex_names.at(0) = "V{kept|kept|kept}";
  const Shape told(copy->occt(), named_faces(*copy), marked);
  const ShapePtr told_again = deserialize_shape(serialize_shape(told));
  for (const Shape* shape : {&told, static_cast<const Shape*>(told_again.get())}) {
    CHECK(shape->edge_name(0) == "E{kept|kept}");
    CHECK(shape->vertex_name(0) == "V{kept|kept|kept}");
  }
  // Too few edges and vertices: worked out.
  Shape::DerivedNames short_names;
  short_names.edge_names.push_back("E{nothing|here}");
  const Shape fitted(copy->occt(), named_faces(*copy), short_names);
  check_same(*original, fitted);
  // A face index past the faces: worked out.
  Shape::DerivedNames wrong;
  for (int i = 0; i < original->edge_count(); ++i) {
    wrong.edge_faces.push_back(std::array<int, 2>{{original->face_count(), 0}});
    wrong.edge_names.push_back("");
  }
  for (int i = 0; i < original->vertex_count(); ++i) {
    wrong.vertex_faces.push_back(original->vertex_faces(i));
    wrong.vertex_names.push_back("");
  }
  const Shape checked(copy->occt(), named_faces(*copy), wrong);
  check_same(*original, checked);
  // mitcad#887: made of the shape's maps and its faces' names by index (as
  // a stored shape is read), the same shape; the maps are taken. Names of
  // another count than the faces name none.
  const auto maps = [&copy](ShapeMap& faces, ShapeMap& edges, ShapeMap& vertices) {
    TopExp::MapShapes(copy->occt(), TopAbs_FACE, faces);
    TopExp::MapShapes(copy->occt(), TopAbs_EDGE, edges);
    TopExp::MapShapes(copy->occt(), TopAbs_VERTEX, vertices);
  };
  ShapeMap faces;
  ShapeMap edges;
  ShapeMap vertices;
  maps(faces, edges, vertices);
  std::vector<NameList> names;
  for (int i = 0; i < copy->face_count(); ++i) {
    names.push_back(copy->face_names(i));
  }
  const Shape mapped(copy->occt(), faces, edges, vertices, names, Shape::DerivedNames{});
  check_same(*original, mapped);
  CHECK(faces.IsEmpty() && edges.IsEmpty() && vertices.IsEmpty());
  maps(faces, edges, vertices);
  const Shape unnamed(copy->occt(), faces, edges, vertices, std::vector<NameList>(1), Shape::DerivedNames{});
  CHECK(unnamed.face_count() == original->face_count());
  for (int i = 0; i < unnamed.face_count(); ++i) {
    CHECK(unnamed.face_names(i).empty());
  }
}

void test_round_trip_keeps_names_and_measures() {
  const ShapePtr original = part();
  CHECK(edge_names_unique(*original));
  // Not measured yet: the copy is not either, and measures the same.
  const ShapePtr fresh = deserialize_shape(serialize_shape(*original));
  check_same(*original, *fresh);
  CHECK(!fresh->measured() && !fresh->bounds());
  const MassProperties props = mass_properties(*original);
  CHECK_NEAR(mass_properties(*fresh).volume, props.volume);
  // Measured: the copy has the same values without measuring.
  bounding_box(*original);
  const ShapePtr copy = deserialize_shape(serialize_shape(*original));
  CHECK(copy->measured() == original->measured());
  CHECK(copy->bounds() == original->bounds());
  check_same(*original, *copy);
  CHECK(faces_named(*copy, "F5:fillet(" + edge(side("F2", 1, 0), side("F2", 1, 1)) + ")") == 1);
  CHECK(edge_names_unique(*copy));
  // A later operation finds its edge on the copy and builds the same.
  const std::string top = edge(side("F2", 1, 2), end_cap("F2", 1));
  const ShapePtr again = fillet("F6", *copy, std::vector<std::string>{top}, 2.0);
  const ShapePtr direct = fillet("F6", *original, std::vector<std::string>{top}, 2.0);
  CHECK_NEAR(mass_properties(*again).volume, mass_properties(*direct).volume);
  check_same(*direct, *again);
}

// mitcad#8151 (W-663): a join that merges faces of two bodies keeps what its
// vertices were called before the merge, also stored. Two flush blocks, the
// second narrower and 1 mm in the first: their tops are three pieces before the
// merge (the first's, the shared, the second's) and one face after it.
void test_names_before_a_merge_are_kept() {
  const ShapePtr first = extrude("F2", {rectangle(1, 0, 0, 10, 10)}, 0, 5);
  const ShapePtr second = extrude("F4", {rectangle(5, 9, 2, 11, 8)}, 0, 5);
  const ShapePtr joined = boolean(BooleanOp::Join, {first.get()}, *second).pieces.at(0).shape;
  const std::string top = end_cap("F2", 1);
  const std::string other = end_cap("F4", 5);
  // The corner at (10, 2, 5), which stays: a piece of the name's is no face now.
  const std::string stays = make_vertex_name({top + "#0", top + "#1", other + "#1", side("F2", 1, 1), side("F4", 5, 0)});
  // The point at (9, 2, 5) between the first two pieces, gone with the merge.
  const std::string gone = make_vertex_name({top + "#0", top + "#1"});
  // The first corner by a piece of a side that was whole before the merge too
  // (the reported name), and by one of the top, which was in other pieces.
  const std::string numbered =
      make_vertex_name({top + "#0", top + "#1", other + "#1", side("F2", 1, 1), side("F4", 5, 0) + "#1"});
  const std::string renumbered =
      make_vertex_name({top + "#0", top + "#7", other + "#1", side("F2", 1, 1), side("F4", 5, 0)});
  const ShapePtr stored = deserialize_shape(serialize_shape(*joined));
  Shape anew(joined->occt(), named_faces(*joined));
  CHECK(anew.former_vertex(stays) == -1);
  anew.take_former_names(*joined);
  for (const Shape* shape : {static_cast<const Shape*>(joined.get()), static_cast<const Shape*>(stored.get()),
                             static_cast<const Shape*>(&anew)}) {
    CHECK(shape->find_vertices(stays).empty());
    const int found = shape->former_vertex(stays);
    CHECK(found >= 0);
    if (found >= 0) {
      const gp_Pnt at = BRep_Tool::Pnt(shape->vertex(found));
      CHECK(at.Distance(gp_Pnt(10.0, 2.0, 5.0)) < 1.0e-6);
      CHECK(shape->find_vertices(shape->vertex_name(found)) == std::vector<int>{found});
    }
    CHECK(shape->former_vertex(gone) == -1);
    CHECK(shape->former_vertex(numbered) == -1);
    CHECK(shape->former_vertex(numbered, {side("F4", 5, 0) + "#1"}) == found);
    CHECK(shape->former_vertex(renumbered, {top + "#7"}) == -1);
  }
}

// The names of `base` and its pieces "#0" to "#2".
NameList with_pieces(const std::string& base) { return {base, base + "#0", base + "#1", base + "#2"}; }

// What the edges between pieces of the faces `a` and of the faces `b` meant
// before the merge: each part of the edge they are now, with that edge.
std::map<int, std::set<int>> parts_of_edges(const Shape& shape, const NameList& a, const NameList& b, int parts) {
  std::map<int, std::set<int>> found;
  for (const std::string& first : a) {
    for (const std::string& second : b) {
      for (const std::string& one : with_pieces(first)) {
        for (const std::string& other : with_pieces(second)) {
          const Shape::FormerFound edge_then = shape.former_edge(edge(one, other));
          if (edge_then.index >= 0) {
            CHECK(edge_then.parts == parts);
            found[edge_then.index].insert(edge_then.part);
          }
        }
      }
    }
  }
  return found;
}

// W-768: the same two blocks, flush at the back too. The back edge of the top
// was three edges before the merge and is one: each is known as a part of it.
// The top's edge at the far end is the one it was. So the pieces of the top
// themselves, after a join and after a union of bodies, stored, and after a
// later cut; a cut through the edge or its face ends that.
void test_edges_and_faces_before_a_merge_are_kept() {
  const ShapePtr first = extrude("F2", {rectangle(1, 0, 0, 10, 10)}, 0, 5);
  const ShapePtr second = extrude("F4", {rectangle(5, 9, 2, 11, 8)}, 0, 5);
  const NameList tops = {end_cap("F2", 1), end_cap("F4", 5)};
  const NameList backs = {side("F2", 1, 2), side("F4", 5, 2)};
  const ShapePtr joined = boolean(BooleanOp::Join, {first.get()}, *second).pieces.at(0).shape;
  const ShapePtr united = unite({first.get(), second.get()});
  const ShapePtr stored = deserialize_shape(serialize_shape(*joined));
  const ShapePtr pocket = extrude("F6", {rectangle(20, 4, 4, 1, 1)}, 4, 6);
  const ShapePtr later = boolean(BooleanOp::Cut, {joined.get()}, *pocket).pieces.at(0).shape;
  for (const ShapePtr& shape : {joined, united, stored, later}) {
    const std::map<int, std::set<int>> back = parts_of_edges(*shape, tops, backs, 3);
    CHECK(back.size() == 1);
    for (const auto& [index, parts] : back) {
      CHECK(parts == std::set<int>({0, 1, 2}));
      CHECK_NEAR(detail::shape_place(shape->edge(index)).size, 20.0);
    }
    const std::string end = edge(tops[1], side("F4", 5, 1));
    const Shape::FormerFound same = shape->former_edge(end);
    CHECK(same.parts == 1);
    CHECK(shape->find_edges(end) == std::vector<int>{same.index});
    std::set<int> pieces;
    for (const std::string& top : tops) {
      CHECK(shape->former_face(top).index == -1);
      for (const std::string& piece : with_pieces(top)) {
        const Shape::FormerFound found = shape->former_face(piece);
        if (found.index >= 0) {
          CHECK(found.parts == 3);
          CHECK(shape->matching_faces(top) == std::vector<int>{found.index});
          pieces.insert(found.part);
        }
      }
    }
    CHECK(pieces == std::set<int>({0, 1, 2}));
  }
  const ShapePtr notch = extrude("F7", {rectangle(30, 4, 9, 1, 2)}, 4, 6);
  const ShapePtr notched = boolean(BooleanOp::Cut, {joined.get()}, *notch).pieces.at(0).shape;
  CHECK(parts_of_edges(*notched, tops, backs, 3).empty());
}

void test_notes_and_unnamed_faces() {
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 10, 10)}, 0, 5);
  // Faces without names stay without; notes and infos come back.
  Shape plain(block->occt());
  plain.add_note("built as rings");
  plain.add_info("built 0.1 % smaller");
  const ShapePtr copy = deserialize_shape(serialize_shape(plain));
  CHECK(copy->notes() == plain.notes());
  CHECK(copy->infos() == plain.infos());
  for (int i = 0; i < copy->face_count(); ++i) {
    CHECK(copy->face_names(i).empty());
  }
}

void test_damaged_bytes_are_refused() {
  const std::string bytes = serialize_shape(*part());
  CHECK(throws_with([&] { deserialize_shape(bytes.substr(0, bytes.size() / 2)); }, "stored shape"));
  CHECK(throws_with([&] { deserialize_shape(bytes + "x"); }, "data after the shape"));
  std::string magic = bytes;
  magic[0] = 'X';
  CHECK(throws_with([&] { deserialize_shape(magic); }, "not a shape"));
  std::string format = bytes;
  format[4] = 9;
  CHECK(throws_with([&] { deserialize_shape(format); }, "format 9"));
  CHECK(throws_with([&] { serialize_shape(Shape(TopoDS_Shape())); }, "empty"));
  // The counts after the B-rep data: one face more than the B-rep has.
  std::string faces = bytes;
  std::uint64_t brep = 0;
  for (std::size_t i = 0; i < 8; ++i) {
    brep |= static_cast<std::uint64_t>(static_cast<unsigned char>(faces[8 + i])) << (8 * i);
  }
  const std::size_t count = 16 + static_cast<std::size_t>(brep);
  faces[count] = static_cast<char>(faces[count] + 1);
  CHECK(throws_with([&] { deserialize_shape(faces); }, "do not match their names"));
}

void test_build_id() {
  const std::string id = kernel_build_id();
  CHECK(id.find("occt ") != std::string::npos);
  CHECK(id.find("program unknown") == std::string::npos);
  CHECK(id == kernel_build_id());
}

} // namespace

void persist_tests() {
  guarded("round trip", test_round_trip_keeps_names_and_measures);
  guarded("names before a merge", test_names_before_a_merge_are_kept);
  guarded("edges and faces before a merge", test_edges_and_faces_before_a_merge_are_kept);
  guarded("derived names", test_derived_names_are_kept);
  guarded("notes", test_notes_and_unnamed_faces);
  guarded("damaged", test_damaged_bytes_are_refused);
  guarded("build id", test_build_id);
}

} // namespace test
