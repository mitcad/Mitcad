// SPDX-License-Identifier: MIT
// The integral of a face with many boundary curves (mitcad#6127): the curve
// that follows a boundary curve at its last vertex, to which a gap between
// the two is bridged (mitcad#325), is found by the vertex and not among all
// of the face's curves. The top of a plate round a dense drawing's regions
// (20 121 edges) took 7 s that way, twice in the raise. Counted, not timed.

#include <cmath>
#include <cstddef>
#include <cstdio>
#include <optional>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Line.hxx>
#include <Geom_Plane.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../analysis/src/face_integral.hpp"
#include "bundled_test.hpp"
#include "check.hpp"

namespace test {
namespace {

using mitcad::analysis::detail::integrate_face;
using mitcad::analysis::detail::Integral;
using mitcad::analysis::detail::IntegralCost;

// The areas are held to rounding, tighter than the tests' 1e-6 mm: the
// integral of a plane face over straight edges is exact but for rounding.
constexpr double kRounding = 1e-12;

double area_of(const TopoDS_Face& face, IntegralCost* cost = nullptr) {
  const std::optional<GProp_GProps> props = integrate_face(face, gp::Origin(), Integral::Surface, cost);
  return props ? props->Mass() : -1.0;
}

TopoDS_Wire polygon(double cx, double cy, double radius, int sides) {
  BRepBuilderAPI_MakePolygon outline;
  for (int k = 0; k < sides; ++k) {
    const double a = 2.0 * kPi * k / sides;
    outline.Add(gp_Pnt(cx + radius * std::cos(a), cy + radius * std::sin(a), 0.0));
  }
  outline.Close();
  return outline.Wire();
}

// A 100 x 100 plate round 10 x 10 holes of 60 edges: each of its 6 004
// curves looks at the one curve that begins at its end (36 million before).
void test_each_curve_looks_at_the_curves_at_its_end() {
  constexpr int kHoles = 10;
  constexpr int kSides = 60;
  constexpr double kRadius = 4.0;
  BRepBuilderAPI_MakeFace face(gp_Pln(), 0.0, 100.0, 0.0, 100.0);
  for (int i = 0; i < kHoles; ++i) {
    for (int j = 0; j < kHoles; ++j) {
      face.Add(TopoDS::Wire(polygon(10.0 * i + 5.0, 10.0 * j + 5.0, kRadius, kSides).Reversed()));
    }
  }
  IntegralCost cost;
  const double hole = 0.5 * kSides * kRadius * kRadius * std::sin(2.0 * kPi / kSides);
  CHECK_NEAR_TOL(area_of(face.Face(), &cost), 1.0e4 - kHoles * kHoles * hole, kRounding);
  const std::size_t edges = 4 + static_cast<std::size_t>(kHoles * kHoles * kSides);
  CHECK(cost.curves == edges);
  CHECK(cost.next_curves == edges);
}

TopoDS_Vertex vertex(double x, double y, double tolerance) {
  BRep_Builder builder;
  TopoDS_Vertex made;
  builder.MakeVertex(made, gp_Pnt(x, y, 0.0), tolerance);
  return made;
}

// The line from one vertex towards the other, `length` long.
TopoDS_Edge line(const TopoDS_Vertex& from, const TopoDS_Vertex& to, double length) {
  BRep_Builder builder;
  const gp_Pnt a = BRep_Tool::Pnt(from);
  const gp_Pnt b = BRep_Tool::Pnt(to);
  TopoDS_Edge edge;
  builder.MakeEdge(edge, new Geom_Line(a, gp_Dir(gp_Vec(a, b))), 1e-7);
  builder.Add(edge, from.Oriented(TopAbs_FORWARD));
  builder.Add(edge, to.Oriented(TopAbs_REVERSED));
  builder.Range(edge, 0.0, length);
  return edge;
}

// A closed wire through the corners, its side `shorter` ending 0.1 before
// its last corner.
TopoDS_Wire loop(const std::vector<TopoDS_Vertex>& corners, std::size_t shorter) {
  BRep_Builder builder;
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  for (std::size_t k = 0; k < corners.size(); ++k) {
    const TopoDS_Vertex& from = corners[k];
    const TopoDS_Vertex& to = corners[(k + 1) % corners.size()];
    const double whole = BRep_Tool::Pnt(from).Distance(BRep_Tool::Pnt(to));
    builder.Add(wire, line(from, to, k == shorter ? whole - 0.1 : whole));
  }
  return wire;
}

// A 10 x 10 square whose left side ends short of the corner at the origin,
// which its tolerance bridges, with a triangular hole that begins at that
// same corner: two curves begin there, and the area is the square's less
// the triangle's, whichever of the two each end is joined to.
void test_gap_at_a_corner_two_outlines_share() {
  const TopoDS_Vertex corner = vertex(0, 0, 0.2);
  const TopoDS_Wire outer = loop({corner, vertex(10, 0, 1e-7), vertex(10, 10, 1e-7), vertex(0, 10, 1e-7)}, 3);
  const TopoDS_Wire hole = loop({corner, vertex(3, 6, 1e-7), vertex(6, 3, 1e-7)}, 99);
  BRep_Builder builder;
  TopoDS_Face face;
  builder.MakeFace(face, new Geom_Plane(gp_Pln()), 1e-7);
  builder.Add(face, outer);
  builder.Add(face, hole);
  IntegralCost cost;
  CHECK_NEAR_TOL(area_of(face, &cost), 100.0 - 13.5, kRounding);
  // Seven curves, two of which end where two begin, and the gap's segment.
  CHECK(cost.next_curves == 7 + 2);
  CHECK(cost.curves == 7 + 1);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(face_integral_many_edges) {
  test::guarded("test_each_curve_looks_at_the_curves_at_its_end", test::test_each_curve_looks_at_the_curves_at_its_end);
  test::guarded("test_gap_at_a_corner_two_outlines_share", test::test_gap_at_a_corner_two_outlines_share);
  if (test::failures == 0) {
    std::puts("test_face_integral_many_edges: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
