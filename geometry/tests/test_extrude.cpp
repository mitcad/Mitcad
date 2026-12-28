// SPDX-License-Identifier: MIT
// Extrusion: face names from the profile and derived edge names.

#include <BRep_Tool.hxx>
#include <TopExp.hxx>

#include "check.hpp"
#include "mitcad/geometry/extrude.hpp"
#include "mitcad/geometry/query.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

// True when the edge is a straight vertical segment standing at (x, y).
bool vertical_at(const TopoDS_Edge& e, double x, double y) {
  const gp_Pnt a = BRep_Tool::Pnt(TopExp::FirstVertex(e));
  const gp_Pnt b = BRep_Tool::Pnt(TopExp::LastVertex(e));
  return near(a.X(), x) && near(a.Y(), y) && near(b.X(), x) && near(b.Y(), y) && !near(a.Z(), b.Z());
}

// The single edge a reference resolves to must stand vertically at (x, y).
bool named_vertical_edge_at(const Shape& shape, const std::string& name, double x, double y) {
  const std::vector<int> found = shape.find_edges(name);
  return found.size() == 1 && vertical_at(shape.edge(found[0]), x, y);
}

void test_block_faces_and_edges_are_named() {
  const ShapePtr block = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  CHECK(near(volume(*block), 60.0 * 40.0 * 20.0));
  CHECK(block->face_count() == 6 && block->edge_count() == 12 && block->vertex_count() == 8);
  for (int i = 0; i < 4; ++i) {
    CHECK(faces_named(*block, side("F2", 1, i)) == 1);
  }
  CHECK(faces_named(*block, start_cap("F2", 1)) == 1);
  CHECK(faces_named(*block, end_cap("F2", 1)) == 1);
  for (int i = 0; i < block->face_count(); ++i) {
    CHECK(block->face_names(i).size() == 1);
  }
  CHECK(edge_names_unique(*block));
  for (int i = 0; i < block->vertex_count(); ++i) {
    CHECK(block->find_vertices(block->vertex_name(i)) == std::vector<int>{i});
  }

  // The start cap lies on the sketch plane, the end cap at the far end.
  const std::vector<int> start = block->find_faces(start_cap("F2", 1));
  const std::vector<int> end = block->find_faces(end_cap("F2", 1));
  CHECK(start.size() == 1 && end.size() == 1);
  if (start.size() == 1 && end.size() == 1) {
    CHECK(near(bounding_box(Shape(block->face(start[0]))).max.Z(), 0.0));
    CHECK(near(bounding_box(Shape(block->face(end[0]))).min.Z(), 20.0));
  }

  // Line 0 runs along y = 0 and line 1 along x = 60: the vertical edge
  // between their side faces stands at corner (60, 0).
  const std::string corner = edge(side("F2", 1, 0), side("F2", 1, 1));
  CHECK(named_vertical_edge_at(*block, corner, 60, 0));
  CHECK(block->name_of_edge(block->edge(block->find_edges(corner).at(0))) == corner);
  const std::string top_front = edge(end_cap("F2", 1), side("F2", 1, 0));
  CHECK(block->find_edges(top_front).size() == 1);
  CHECK(block->find_edges(edge(side("F2", 1, 0), side("F2", 1, 2))).empty());
  CHECK(block->find_edges("not an edge").empty());
}

void test_names_survive_a_dimension_change() {
  const std::string corner = edge(side("F2", 1, 0), side("F2", 1, 1));
  const std::string back_left = edge(side("F2", 1, 2), side("F2", 1, 3));
  const ShapePtr narrow = extrude("F2", {rectangle(1, 0, 0, 60, 40)}, 0, 20);
  const ShapePtr wide = extrude("F2", {rectangle(1, 0, 0, 80, 50)}, 0, 35);
  CHECK(named_vertical_edge_at(*narrow, corner, 60, 0));
  CHECK(named_vertical_edge_at(*wide, corner, 80, 0));
  CHECK(named_vertical_edge_at(*narrow, back_left, 0, 40));
  CHECK(named_vertical_edge_at(*wide, back_left, 0, 50));
  // The feature is part of the name.
  CHECK(wide->find_edges(edge(side("F3", 1, 0), side("F3", 1, 1))).empty());
}

} // namespace

void extrude_tests() {
  test_block_faces_and_edges_are_named();
  test_names_survive_a_dimension_change();
}

} // namespace test
