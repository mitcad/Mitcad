// SPDX-License-Identifier: MIT
// Variable radius fillets with mid radii round a closed chain (mitcad#2972):
// the start and the end radius meet at the start, and the radius runs
// smoothly all round through the mid radii (a periodic law). On the top
// loop of a block whose vertical edges are rounded (eight edges, the start
// at a vertex given), the radius is checked by points just inside the side
// faces, which the rounding takes away only where it is large enough.

#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepClass3d_SolidClassifier.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Tool.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>

#include "../src/util.hpp"
#include "check.hpp"
#include "mitcad/geometry/dressup.hpp"
#include "mitcad/geometry/import.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

using mitcad::geometry::FilletSet;
using mitcad::geometry::FilletSize;
using mitcad::geometry::import_body;
using mitcad::geometry::Shape;
using mitcad::geometry::ShapePtr;

// Whether the point is inside the shape's material.
bool inside(const Shape& shape, const gp_Pnt& p) {
  BRepClass3d_SolidClassifier classifier(shape.occt(), p, 1e-7);
  return classifier.State() == TopAbs_IN;
}

// The name of the body's edge whose middle (by parameter) lies nearest to p.
std::string edge_near(const Shape& body, const gp_Pnt& p) {
  std::string best;
  double nearest = 1e100;
  for (int i = 0; i < body.edge_count(); ++i) {
    const BRepAdaptor_Curve curve(body.edge(i));
    const double distance = curve.Value(0.5 * (curve.FirstParameter() + curve.LastParameter())).Distance(p);
    if (distance < nearest) {
      nearest = distance;
      best = body.edge_name(i);
    }
  }
  return best;
}

// The name of the body's vertex at p.
std::string vertex_at(const Shape& body, const gp_Pnt& p) {
  for (int i = 0; i < body.vertex_count(); ++i) {
    if (BRep_Tool::Pnt(body.vertex(i)).Distance(p) < 1e-6) {
      return body.vertex_name(i);
    }
  }
  return std::string();
}

// Whether a rounding of radius r along a convex right-angled edge takes
// away the point `depth` inside one face and `height` below the other.
bool taken_by(double r, double depth, double height) {
  return height < r && std::hypot(r - depth, r - height) > r;
}

// A block 40 x 20 x 10 with its four vertical edges rounded 5: the top
// loop is one closed chain of four lines and four arcs, 80 + 10 pi long.
// From the vertex where the front line meets the arc at x = 5, the start,
// 1 there and 3 half way round, at the vertex (35, 20) opposite.
void test_top_loop_of_a_rounded_block() {
  const ShapePtr block = import_body(BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), gp_Pnt(40, 20, 10)).Shape(), "F1", 0);
  FilletSet vertical;
  vertical.edges = {edge_near(*block, gp_Pnt(0, 0, 5)), edge_near(*block, gp_Pnt(40, 0, 5)),
                    edge_near(*block, gp_Pnt(40, 20, 5)), edge_near(*block, gp_Pnt(0, 20, 5))};
  vertical.radius = 5;
  const ShapePtr body = mitcad::geometry::fillet("F2", *block, std::vector<FilletSet>{vertical});
  FilletSet set;
  set.edges = {edge_near(*body, gp_Pnt(20, 0, 10))};
  set.size = FilletSize::Variable;
  set.radius = 1;
  set.radius2 = 1;
  set.mid = {{0.5, 3.0}};
  set.start_vertex = vertex_at(*body, gp_Pnt(5, 0, 10));
  CHECK(!set.start_vertex.empty());
  ShapePtr rounded;
  try {
    rounded = mitcad::geometry::fillet("F3", *body, std::vector<FilletSet>{set});
  } catch (const std::exception& error) {
    std::fprintf(stderr, "the variable rounding of the top loop failed: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(mitcad::geometry::detail::is_valid(rounded->occt()));
  // 1.5 below the top, 0.01 inside the front and the back: kept at the
  // start (1), taken at the opposite vertex (3).
  const double depth = 0.01, height = 1.5;
  CHECK(!taken_by(1.0, depth, height) && taken_by(3.0, depth, height));
  CHECK(inside(*rounded, gp_Pnt(5, depth, 10 - height)));
  CHECK(!inside(*rounded, gp_Pnt(35, 20 - depth, 10 - height)));
  // Another start, the front line's other vertex (35, 0): kept there now.
  set.start_vertex = vertex_at(*body, gp_Pnt(35, 0, 10));
  const ShapePtr moved = mitcad::geometry::fillet("F3", *body, std::vector<FilletSet>{set});
  CHECK(inside(*moved, gp_Pnt(35, depth, 10 - height)));
  CHECK(!inside(*moved, gp_Pnt(5, 20 - depth, 10 - height)));
  // A vertex off the chain: refused in words.
  set.start_vertex = vertex_at(*body, gp_Pnt(5, 0, 0));
  CHECK(!set.start_vertex.empty());
  CHECK(throws_with([&] { mitcad::geometry::fillet("F3", *body, std::vector<FilletSet>{set}); },
                    "is not on the edges' chain"));
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_closed_variable) {
  test::guarded("test_top_loop_of_a_rounded_block", test::test_top_loop_of_a_rounded_block);
  if (test::failures == 0) {
    std::puts("test_fillet_closed_variable: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
