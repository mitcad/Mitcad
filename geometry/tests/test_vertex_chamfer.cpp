// SPDX-License-Identifier: MIT
// Vertex chamfers (mitcad#3943): corners of a solid cut off by the triangle
// through points on their three edges, the rest of the edges left sharp.
// The box 40 x 30 x 20 from the origin, its corner V at (40, 30, 20) with
// edges along -x (40), -y (30) and -z (20): Equal Distance and Three
// Distances, two corners in either order, two corners at the ends of one
// edge, a through-hole beside V; refusals that name the vertex and change
// nothing: a pyramid's apex, an L block's inside top corner, a pocket's
// bottom corner, a quarter cylinder's corner, distances of 0, -1 and the
// edge's length, a vertex of another body, an edge not at the vertex, an
// edge or a vertex given twice. Coordinates within 1e-6 mm, areas 1e-5
// mm2, volumes 1e-4 mm3.

#include <cmath>
#include <cstdio>
#include <exception>
#include <memory>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeWedge.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Ax2.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "check.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "mitcad/geometry/vertex_chamfer.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

constexpr double kCoordinate = 1e-6;
constexpr double kArea = 1e-5;
constexpr double kVolume = 1e-4;
const std::string kFeature = "F9";

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return props.Mass();
}

double area_of(const TopoDS_Shape& face) {
  GProp_GProps props;
  BRepGProp::SurfaceProperties(face, props);
  return props.Mass();
}

// The body with its faces named <prefix>1, <prefix>2, ... in TopExp order.
ShapePtr named(const TopoDS_Shape& body, const std::string& prefix = "B") {
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {prefix + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

TopoDS_Shape box() { return BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 40.0, 30.0, 20.0).Shape(); }

// The name of the vertex at p (empty when none is there).
std::string vertex_at(const Shape& shape, const gp_Pnt& p) {
  for (int i = 0; i < shape.vertex_count(); ++i) {
    if (BRep_Tool::Pnt(shape.vertex(i)).Distance(p) < kCoordinate) {
      return shape.vertex_name(i);
    }
  }
  return std::string();
}

// The name of the straight edge from a to b (either way round).
std::string edge_between(const Shape& shape, const gp_Pnt& a, const gp_Pnt& b) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(shape.edge(i));
    const gp_Pnt p = curve.Value(curve.FirstParameter());
    const gp_Pnt q = curve.Value(curve.LastParameter());
    if ((p.Distance(a) < kCoordinate && q.Distance(b) < kCoordinate) ||
        (p.Distance(b) < kCoordinate && q.Distance(a) < kCoordinate)) {
      return shape.edge_name(i);
    }
  }
  return std::string();
}

// The length of the named edge (-1 when the shape has none of that name).
double edge_length(const Shape& shape, const std::string& name) {
  for (int i = 0; i < shape.edge_count(); ++i) {
    if (shape.edge_name(i) == name) {
      const BRepAdaptor_Curve curve(shape.edge(i));
      return curve.Value(curve.FirstParameter()).Distance(curve.Value(curve.LastParameter()));
    }
  }
  return -1.0;
}

VertexChamferCorner equal(const std::string& vertex, double distance) {
  VertexChamferCorner corner;
  corner.vertex = vertex;
  corner.distance = distance;
  return corner;
}

VertexChamferCorner by_edge(const std::string& vertex, const std::vector<VertexChamferEdge>& edges) {
  VertexChamferCorner corner;
  corner.vertex = vertex;
  corner.edges = edges;
  return corner;
}

// The faces of the result named after a corner's vertex.
std::vector<int> vertex_faces(const Shape& result, const std::string& vertex) {
  return result.find_faces(face_name(kFeature, "vertex", vertex));
}

// Whether the face's corners are exactly these points (in any order).
bool face_corners(const Shape& result, int face, const std::vector<gp_Pnt>& expected) {
  std::vector<gp_Pnt> found;
  for (TopExp_Explorer v(result.face(face), TopAbs_VERTEX); v.More(); v.Next()) {
    const gp_Pnt p = BRep_Tool::Pnt(TopoDS::Vertex(v.Current()));
    bool known = false;
    for (const gp_Pnt& q : found) {
      known = known || q.Distance(p) < kCoordinate;
    }
    if (!known) {
      found.push_back(p);
    }
  }
  if (found.size() != expected.size()) {
    return false;
  }
  for (const gp_Pnt& e : expected) {
    bool there = false;
    for (const gp_Pnt& p : found) {
      there = there || p.Distance(e) < kCoordinate;
    }
    if (!there) {
      return false;
    }
  }
  return true;
}

// The error of a vertex chamfer that must be refused; empty when it was
// not. The body's volume must stay as it was.
std::string refused(const Shape& body, const std::vector<VertexChamferCorner>& corners) {
  const double before = volume_of(body.occt());
  std::string text;
  try {
    vertex_chamfer(kFeature, body, corners);
  } catch (const std::exception& e) {
    text = e.what();
  }
  CHECK(std::abs(volume_of(body.occt()) - before) < kVolume);
  if (text.empty()) {
    std::fprintf(stderr, "  not refused\n");
  }
  return text;
}

// A refusal whose message names nothing and whose detail or places name
// each of `names`.
void check_refusal(const std::string& text, const std::vector<std::string>& names) {
  CHECK(!text.empty());
  const std::string message = error_message(text);
  CHECK(message.find("V{") == std::string::npos);
  CHECK(message.find("E{") == std::string::npos);
  for (const std::string& name : names) {
    if (text.find(name) == std::string::npos) {
      std::fprintf(stderr, "  %s not named in: %s\n", name.c_str(), text.c_str());
      CHECK(text.find(name) != std::string::npos);
    }
  }
}

void test_equal_distance() {
  const ShapePtr body = named(box());
  const std::string v = vertex_at(*body, gp_Pnt(40, 30, 20));
  CHECK(!v.empty());
  // Its edges along -x, -y and -z, and the other nine with their lengths.
  const std::string x = edge_between(*body, gp_Pnt(0, 30, 20), gp_Pnt(40, 30, 20));
  const std::string y = edge_between(*body, gp_Pnt(40, 0, 20), gp_Pnt(40, 30, 20));
  const std::string z = edge_between(*body, gp_Pnt(40, 30, 0), gp_Pnt(40, 30, 20));
  std::vector<std::pair<std::string, double>> others;
  for (int i = 0; i < body->edge_count(); ++i) {
    const std::string& name = body->edge_name(i);
    if (name != x && name != y && name != z) {
      others.emplace_back(name, edge_length(*body, name));
    }
  }
  CHECK(others.size() == 9);
  const ShapePtr result = vertex_chamfer(kFeature, *body, {equal(v, 5.0)});
  CHECK(BRepCheck_Analyzer(result->occt()).IsValid());
  CHECK(std::abs(volume_of(result->occt()) - (24000.0 - 125.0 / 6.0)) < kVolume);
  CHECK(result->face_count() == 7);
  CHECK(result->edge_count() == 15);
  const std::vector<int> faces = vertex_faces(*result, v);
  CHECK(faces.size() == 1);
  if (faces.size() == 1) {
    CHECK(std::abs(area_of(result->face(faces[0])) - 25.0 * std::sqrt(3.0) / 2.0) < kArea);
    CHECK(face_corners(*result, faces[0], {gp_Pnt(35, 30, 20), gp_Pnt(40, 25, 20), gp_Pnt(40, 30, 15)}));
  }
  // Only V's edges shortened, each by 5, keeping its name and straight.
  CHECK_NEAR(edge_length(*result, x), 35.0);
  CHECK_NEAR(edge_length(*result, y), 25.0);
  CHECK_NEAR(edge_length(*result, z), 15.0);
  for (const auto& [name, length] : others) {
    CHECK_NEAR(edge_length(*result, name), length);
  }
  // The body is not modified.
  CHECK(std::abs(volume_of(body->occt()) - 24000.0) < kVolume);
}

void test_three_distances() {
  const ShapePtr body = named(box());
  const std::string v = vertex_at(*body, gp_Pnt(40, 30, 20));
  const std::string x = edge_between(*body, gp_Pnt(0, 30, 20), gp_Pnt(40, 30, 20));
  const std::string y = edge_between(*body, gp_Pnt(40, 0, 20), gp_Pnt(40, 30, 20));
  const std::string z = edge_between(*body, gp_Pnt(40, 30, 0), gp_Pnt(40, 30, 20));
  // Listed in another order than the edges'.
  const ShapePtr result = vertex_chamfer(kFeature, *body, {by_edge(v, {{z, 6.0}, {x, 2.0}, {y, 4.0}})});
  CHECK(std::abs(volume_of(result->occt()) - 23992.0) < kVolume);
  const std::vector<int> faces = vertex_faces(*result, v);
  CHECK(faces.size() == 1);
  if (faces.size() == 1) {
    CHECK(std::abs(area_of(result->face(faces[0])) - 14.0) < kArea);
    CHECK(face_corners(*result, faces[0], {gp_Pnt(38, 30, 20), gp_Pnt(40, 26, 20), gp_Pnt(40, 30, 14)}));
  }
}

void test_two_corners_in_either_order() {
  const ShapePtr body = named(box());
  const std::string v = vertex_at(*body, gp_Pnt(40, 30, 20));
  const std::string o = vertex_at(*body, gp_Pnt(0, 0, 0));
  const ShapePtr one = vertex_chamfer(kFeature, *body, {equal(v, 5.0), equal(o, 5.0)});
  const ShapePtr other = vertex_chamfer(kFeature, *body, {equal(o, 5.0), equal(v, 5.0)});
  for (const ShapePtr& result : {one, other}) {
    CHECK(std::abs(volume_of(result->occt()) - (24000.0 - 125.0 / 3.0)) < kVolume);
    CHECK(vertex_faces(*result, v).size() == 1);
    CHECK(vertex_faces(*result, o).size() == 1);
    CHECK(result->face_count() == 8);
  }
  // The same names on the same faces: each face of one at the place of the
  // face of that name in the other.
  CHECK(one->face_count() == other->face_count());
  for (int i = 0; i < one->face_count(); ++i) {
    const std::vector<int> there = other->find_faces(one->face_names(i).front());
    CHECK(there.size() == 1);
    if (there.size() == 1) {
      CHECK(std::abs(area_of(one->face(i)) - area_of(other->face(there[0]))) < kArea);
    }
  }
}

void test_corners_at_both_ends_of_an_edge() {
  const ShapePtr body = named(box());
  const std::string v = vertex_at(*body, gp_Pnt(40, 30, 20));
  const std::string w = vertex_at(*body, gp_Pnt(40, 30, 0));
  const std::string z = edge_between(*body, gp_Pnt(40, 30, 0), gp_Pnt(40, 30, 20));
  check_refusal(refused(*body, {equal(v, 10.0), equal(w, 10.0)}), {v, w, z});
  const ShapePtr result = vertex_chamfer(kFeature, *body, {equal(v, 9.0), equal(w, 9.0)});
  CHECK(std::abs(volume_of(result->occt()) - 23757.0) < kVolume);
  CHECK_NEAR(edge_length(*result, z), 2.0);
}

void test_beside_a_hole() {
  const TopoDS_Shape hole = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(35, 25, -1), gp_Dir(0, 0, 1)), 2.0, 22.0).Shape();
  const ShapePtr body = named(BRepAlgoAPI_Cut(box(), hole).Shape());
  const std::string v = vertex_at(*body, gp_Pnt(40, 30, 20));
  CHECK(!v.empty());
  const ShapePtr result = vertex_chamfer(kFeature, *body, {equal(v, 5.0)});
  CHECK(std::abs(volume_of(result->occt()) - (24000.0 - 80.0 * kPi - 125.0 / 6.0)) < kVolume);
  CHECK(std::abs(volume_of(result->occt()) - 23727.839254) < kVolume);
  // The hole's face named in the refusal of 10.
  std::string wall;
  for (int i = 0; i < body->face_count(); ++i) {
    if (wall.empty() && BRepAdaptor_Surface(body->face(i)).GetType() == GeomAbs_Cylinder) {
      wall = body->face_names(i).front();
    }
  }
  CHECK(!wall.empty());
  const std::string text = refused(*body, {equal(v, 10.0)});
  check_refusal(text, {v, wall});
  CHECK(error_message(text).find("reaches past the faces at the corner") != std::string::npos);
}

void test_corners_refused() {
  // A square pyramid's apex: four edges.
  {
    const ShapePtr pyramid = named(BRepPrimAPI_MakeWedge(20.0, 15.0, 20.0, 10.0, 10.0, 10.0, 10.0).Shape(), "P");
    const std::string apex = vertex_at(*pyramid, gp_Pnt(10, 15, 10));
    CHECK(!apex.empty());
    const std::string text = refused(*pyramid, {equal(apex, 2.0)});
    check_refusal(text, {apex});
    CHECK(error_message(text).find("exactly three edges") != std::string::npos);
  }
  // An L block's inside top corner: one inside edge, two outside.
  {
    BRepBuilderAPI_MakePolygon outline;
    for (const auto& [px, py] : std::vector<std::pair<double, double>>{
             {0, 0}, {40, 0}, {40, 10}, {10, 10}, {10, 30}, {0, 30}}) {
      outline.Add(gp_Pnt(px, py, 0));
    }
    outline.Close();
    const TopoDS_Face profile = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
    const ShapePtr block = named(BRepPrimAPI_MakePrism(profile, gp_Vec(0, 0, 20)).Shape(), "L");
    const std::string inside = vertex_at(*block, gp_Pnt(10, 10, 20));
    CHECK(!inside.empty());
    const std::string text = refused(*block, {equal(inside, 2.0)});
    check_refusal(text, {inside, edge_between(*block, gp_Pnt(10, 10, 0), gp_Pnt(10, 10, 20))});
    CHECK(error_message(text).find("outside corner") != std::string::npos);
  }
  // A pocket's bottom corner: three inside edges.
  {
    const TopoDS_Shape pocket = BRepPrimAPI_MakeBox(gp_Pnt(10, 10, 10), gp_Pnt(30, 20, 20)).Shape();
    const ShapePtr body = named(BRepAlgoAPI_Cut(box(), pocket).Shape());
    const std::string bottom = vertex_at(*body, gp_Pnt(10, 10, 10));
    CHECK(!bottom.empty());
    const std::string text = refused(*body, {equal(bottom, 2.0)});
    check_refusal(text, {bottom});
    CHECK(error_message(text).find("inside corner") != std::string::npos);
  }
  // A quarter cylinder's corner where its top arc meets two straight edges.
  {
    const ShapePtr quarter = named(BRepPrimAPI_MakeCylinder(20.0, 10.0, kPi / 2.0).Shape(), "Q");
    const std::string corner = vertex_at(*quarter, gp_Pnt(20, 0, 10));
    CHECK(!corner.empty());
    const std::string text = refused(*quarter, {equal(corner, 2.0)});
    check_refusal(text, {corner});
    CHECK(error_message(text).find("curved") != std::string::npos);
  }
}

void test_distances_refused() {
  const ShapePtr body = named(box());
  const std::string v = vertex_at(*body, gp_Pnt(40, 30, 20));
  const std::string x = edge_between(*body, gp_Pnt(0, 30, 20), gp_Pnt(40, 30, 20));
  const std::string y = edge_between(*body, gp_Pnt(40, 0, 20), gp_Pnt(40, 30, 20));
  const std::string z = edge_between(*body, gp_Pnt(40, 30, 0), gp_Pnt(40, 30, 20));
  // 0, -1 and the edge's whole 20 mm along V's 20 mm edge.
  for (const double d : {0.0, -1.0, 20.0}) {
    check_refusal(refused(*body, {by_edge(v, {{x, 5.0}, {y, 5.0}, {z, d}})}), {v, z});
  }
  check_refusal(refused(*body, {equal(v, 20.0)}), {v, z});
  // A vertex of another body.
  const ShapePtr other = named(box(), "C");
  check_refusal(refused(*body, {equal(vertex_at(*other, gp_Pnt(40, 30, 20)), 2.0)}),
                {vertex_at(*other, gp_Pnt(40, 30, 20))});
  // An edge not at the vertex, the same edge twice, two distances only.
  const std::string far = edge_between(*body, gp_Pnt(0, 0, 0), gp_Pnt(40, 0, 0));
  check_refusal(refused(*body, {by_edge(v, {{x, 1.0}, {y, 1.0}, {far, 1.0}})}), {v, far});
  check_refusal(refused(*body, {by_edge(v, {{x, 1.0}, {y, 1.0}, {y, 2.0}})}), {v, y});
  check_refusal(refused(*body, {by_edge(v, {{x, 1.0}, {y, 1.0}})}), {v});
  // A vertex given twice.
  check_refusal(refused(*body, {equal(v, 1.0), equal(v, 2.0)}), {v});
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(vertex_chamfer) {
  test::guarded("equal distance", test::test_equal_distance);
  test::guarded("three distances", test::test_three_distances);
  test::guarded("two corners in either order", test::test_two_corners_in_either_order);
  test::guarded("corners at both ends of an edge", test::test_corners_at_both_ends_of_an_edge);
  test::guarded("beside a hole", test::test_beside_a_hole);
  test::guarded("corners refused", test::test_corners_refused);
  test::guarded("distances refused", test::test_distances_refused);
  if (test::failures == 0) {
    std::puts("test_vertex_chamfer: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
